import { test, expect, DIST, distManifest, type ManifestFile } from "./fixtures";
import {
  activeLibrary,
  cacheContents,
  contentCaches,
  corpusEntry,
  installLibrary,
  readLibraryFile,
  waitControlled,
  waitReady,
} from "./helpers";
import crypto from "node:crypto";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import zlib from "node:zlib";

/**
 * A library update copies the files that did not change from the installed library (#1134).
 * `buildUpdatedLibrary` of the helpers packs every file again, so no file of its library is the
 * same as before. This spec builds a next version that keeps the stored bytes of all files but
 * three.
 */

const sha256 = (bytes: Buffer) => crypto.createHash("sha256").update(bytes).digest("hex");
const manifest = distManifest();
const v1 = manifest.content_version;
const name = (file: ManifestFile) => file.path.slice(file.path.indexOf("/") + 1);

/** The next version: `legal.json` says something new, and two entry shards are packed again. */
function buildPartlyChangedLibrary(marker: string) {
  const shards = manifest.files.map(name).filter((n) => /^entries\/.+\.json\.gz$/.test(n)).slice(0, 2);
  const changed = ["legal.json.gz", ...shards];
  const files = manifest.files.map((file) => {
    let stored = fs.readFileSync(path.join(DIST, "content", file.path));
    let gzip = file.gzip;
    if (changed.includes(name(file))) {
      let decoded = readLibraryFile(file);
      if (name(file) === "legal.json.gz") {
        const legal = JSON.parse(decoded.toString());
        legal.community_use_notice += ` ${marker}`;
        decoded = Buffer.from(JSON.stringify(legal));
      }
      stored = zlib.gzipSync(decoded, { level: 1 });
      gzip = { sha256: sha256(decoded), bytes: decoded.length };
      expect(sha256(stored), file.path).not.toBe(file.sha256);
    }
    return { name: name(file), stored, gzip };
  });
  const version = `v${sha256(Buffer.from(files.map((f) => `${f.name}:${sha256(f.stored)}\n`).join(""))).slice(0, 16)}`;
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "cast-iron-e2e-reuse-"));
  for (const file of files) {
    const target = path.join(dir, "content", version, file.name);
    fs.mkdirSync(path.dirname(target), { recursive: true });
    fs.writeFileSync(target, file.stored);
  }
  const next = {
    ...manifest,
    content_version: version,
    total_bytes: files.reduce((sum, f) => sum + f.stored.length, 0),
    files: files.map((f): ManifestFile => ({
      path: `${version}/${f.name}`,
      sha256: sha256(f.stored),
      bytes: f.stored.length,
      ...(f.gzip ? { gzip: f.gzip } : {}),
    })),
  };
  fs.writeFileSync(path.join(dir, "content/manifest.json"), JSON.stringify(next));
  return {
    dir,
    version,
    manifest: next,
    changed: next.files.filter((f) => changed.includes(name(f))),
    cleanup: () => fs.rmSync(dir, { recursive: true, force: true }),
  };
}

/** A size as the app writes it (`fmt::bytes`). */
function size(bytes: number) {
  let value = bytes;
  let unit = 0;
  while (value >= 1024 && unit < 3) {
    value /= 1024;
    unit += 1;
  }
  return unit === 0 ? `${bytes} B` : `${value.toFixed(value >= 100 ? 0 : 1)} ${["B", "KB", "MB", "GB"][unit]}`;
}

test("A library update downloads only the files that changed or are damaged, and goes on after a stop", async ({ page, server, guard }) => {
  test.setTimeout(300_000);
  // One file is aborted on purpose.
  guard.allow(/Failed to load resource|net::ERR|NetworkError|Load failed/);
  const marker = "REUSED-LIBRARY-MARKER";
  const next = buildPartlyChangedLibrary(marker);
  try {
    await installLibrary(page);
    await waitControlled(page);

    // An unchanged file of the installed library goes bad. No screen of this test reads it.
    const damaged = manifest.files.find((f) => /\/backlinks\/\d+\.json\.gz$/.test(f.path))!;
    await page.evaluate(
      async ({ cache, url }) => (await caches.open(cache)).put(url, new Response("damaged")),
      { cache: `cast-iron-content-${v1}`, url: `content/${damaged.path}` },
    );

    const expected = [...next.changed.map((f) => f.path), `${next.version}/${name(damaged)}`].sort();
    const blocked = next.changed[next.changed.length - 1].path;
    await server.overlay(next.dir);
    await server.hook(`content/${blocked}`, "abort");
    await server.clearLog();
    const downloads = async () =>
      (await server.requests())
        .filter((p) => p.startsWith(`content/${next.version}/`))
        .map((p) => p.slice("content/".length));

    // Settings offers the size of what changed, not the size of the library.
    await page.goto("#/settings");
    await page.getByRole("button", { name: "Check now", exact: true }).click();
    const offer = page.getByTestId("library-update");
    const download = size(next.changed.reduce((sum, f) => sum + f.bytes, 0));
    await expect(offer).toContainText(`· ${download}`);
    await expect(offer).not.toContainText(size(next.manifest.total_bytes));

    // The download stops. The installed library stays active, complete and readable.
    await offer.getByRole("button", { name: "Download library update" }).click();
    await expect(offer.locator(".error")).toBeVisible({ timeout: 60_000 });
    expect((await activeLibrary(page)).content_version).toBe(v1);
    const caches = await cacheContents(page);
    expect(manifest.files.every((f) => caches[`cast-iron-content-${v1}`].includes(`content/${f.path}`))).toBe(true);
    const fireball = corpusEntry("spell", "Fireball");
    await page.goto(`#/entry/${fireball.id}`);
    await expect(page.getByRole("heading", { level: 1, name: fireball.title })).toBeVisible();

    // Later, after a reload, it goes on. The offer keeps its size.
    const kept = new Set((await cacheContents(page))[`cast-iron-content-${next.version}`]);
    await server.unhook(`content/${blocked}`);
    const first = await downloads();
    await server.clearLog();
    await page.reload();
    await waitReady(page);
    await page.goto("#/settings");
    await expect(offer.getByTestId("update-paused")).toContainText(`of ${next.manifest.files.length} files`);
    await expect(offer).toContainText(`· ${download}`);
    await offer.getByRole("button", { name: "Resume", exact: true }).click();
    await expect
      .poll(async () => (await activeLibrary(page))?.content_version, { timeout: 120_000 })
      .toBe(next.version);
    await expect.poll(async () => contentCaches(await cacheContents(page))).toEqual([`cast-iron-content-${next.version}`]);

    // Over both attempts only the changed files and the damaged one were asked for, and the
    // second attempt asked only for those that the first one did not store.
    const second = await downloads();
    expect([...new Set([...first, ...second])].sort()).toEqual(expected);
    expect(second.sort()).toEqual(expected.filter((p) => !kept.has(`content/${p}`)));
    const stored = new Set((await cacheContents(page))[`cast-iron-content-${next.version}`]);
    expect(next.manifest.files.every((f) => stored.has(`content/${f.path}`))).toBe(true);
    await page.goto("#/legal");
    await expect(page.locator("#community-use + .legal-text")).toContainText(marker);
  } finally {
    next.cleanup();
  }
});
