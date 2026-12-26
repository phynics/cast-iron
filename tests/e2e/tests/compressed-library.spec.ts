import { test, expect, distManifest } from "./fixtures";
import {
  activeLibrary,
  buildGzippedLibrary,
  cacheContents,
  contentCaches,
  corpusEntry,
  hitTitles,
  installLibrary,
  searchFor,
  waitControlled,
  waitReady,
} from "./helpers";

// Exercise the compiler's actual gzip members in both readers. Only the update
// needs a second library with different stored bytes, made with Node's zlib.
const entry = corpusEntry("spell", "Fireball");
const manifest = distManifest();
const v1 = manifest.content_version;
let lib: ReturnType<typeof buildGzippedLibrary>;

test.beforeAll(() => {
  test.setTimeout(300_000);
  lib = buildGzippedLibrary();
});
test.afterAll(() => lib?.cleanup());

const shardPath = () =>
  lib.manifest.files.map((f) => f.path).find((p) => /\/entries\/[a-z_]+-\d+\.json\.gz$/.test(p))!;

async function expectEntryAndSearch(page: import("./fixtures").Page) {
  await page.goto(`#/entry/${entry.id}`);
  await expect(page.getByRole("heading", { level: 1, name: entry.title })).toBeVisible();
  await searchFor(page, entry.title);
  expect((await hitTitles(page))[0]).toBe(entry.title);
}

test("A gzip library installs, opens an entry, searches and reloads offline", async ({ openProfile, server }) => {
  test.setTimeout(300_000);
  let context = await openProfile();
  let page = await context.newPage();
  await installLibrary(page);
  await waitControlled(page);
  await page.evaluate(() => navigator.serviceWorker.ready);

  // The stored files are the .gz files, under the manifest's own paths.
  expect((await activeLibrary(page)).content_version).toBe(v1);
  const cached = (await cacheContents(page))[`cast-iron-content-${v1}`];
  expect(cached).toContain(`content/${v1}/search.bin.gz`);
  expect(cached).not.toContain(`content/${v1}/search.bin`);
  expect(cached.filter((p) => p.endsWith(".gz")).length).toBe(manifest.files.length);
  const stored = (await server.requests()).filter((p) => p.endsWith(".gz"));
  expect(stored.length).toBeGreaterThan(0);

  // Check every member with the browser decoder, including shards the search won't open.
  await page.evaluate(async ({ content_version, files }) => {
    const cache = await caches.open(`cast-iron-content-${content_version}`);
    for (const file of files) {
      const stored = await cache.match(`content/${file.path}`);
      if (!stored?.body || !file.gzip) throw new Error(`Missing gzip member: ${file.path}`);
      const decoded = await new Response(stored.body.pipeThrough(new DecompressionStream("gzip"))).arrayBuffer();
      const digest = new Uint8Array(await crypto.subtle.digest("SHA-256", decoded));
      const hash = Array.from(digest, (byte) => byte.toString(16).padStart(2, "0")).join("");
      if (decoded.byteLength !== file.gzip.bytes || hash !== file.gzip.sha256) {
        throw new Error(`Decoded bytes differ: ${file.path}`);
      }
    }
  }, manifest);

  await expectEntryAndSearch(page);

  // Diagnostics records the stored size beside the decoded one.
  await page.goto("#/settings/diagnostics");
  await expect(page.getByRole("main")).toContainText(/search index: read .*stored size [\d.]+ MB/);
  await context.close();

  // A new session with no network: the same reads decode from the cache.
  await server.clearLog();
  context = await openProfile({ offline: true });
  page = await context.newPage();
  await page.goto("./");
  await waitReady(page);
  await expectEntryAndSearch(page);
  expect((await server.requests()).filter((p) => !p.startsWith("sw.js"))).toEqual([]);
});

test("A corrupted gzip file stops the update and the old library stays active", async ({ page, server, guard }) => {
  test.setTimeout(300_000);
  guard.allow(/Failed to load resource|status of 5\d\d/);
  await installLibrary(page);
  await waitControlled(page);
  expect((await activeLibrary(page)).content_version).toBe(v1);

  const bad = shardPath();
  await server.overlay(lib.dir);
  await server.hook(`content/${bad}`, "corrupt");
  await page.goto("#/settings/about");
  await page.getByRole("button", { name: "Check now", exact: true }).click();
  await page.getByRole("button", { name: "Download library update" }).click();
  await expect(page.getByRole("alert").filter({ hasText: "Part of the library is damaged." })).toBeVisible({ timeout: 120_000 });
  const details = page.getByTestId("library-update").locator("details.recovery-details");
  await expect(details).toContainText(bad.split("/").pop()!);
  await expect(details).toContainText(/checksum/);

  // The stored file failed its hash three times, nothing was activated, and the old library reads.
  expect((await server.requests()).filter((p) => p === `content/${bad}`).length).toBe(3);
  expect((await activeLibrary(page)).content_version).toBe(v1);
  expect(contentCaches(await cacheContents(page))).toContain(`cast-iron-content-${v1}`);
  expect((await cacheContents(page))[`cast-iron-content-${lib.version}`] ?? []).not.toContain(`content/${bad}`);
  await expectEntryAndSearch(page);
});

test("A stored search index that is damaged or cut is reported, and gives no results", async ({ page, guard }) => {
  test.setTimeout(300_000);
  guard.allow(/search\.bin/);
  await installLibrary(page);
  await waitControlled(page);

  // Each change is one that only the read can find: the installer has checked the file already.
  const change = (how: "checksum" | "cut" | "restore") =>
    page.evaluate(async ({ name, path, how }) => {
      const cache = await caches.open(name);
      const kept = await caches.open("test-kept-index");
      if (!(await kept.match(path))) await kept.put(path, (await cache.match(path))!);
      let bytes = new Uint8Array(await (await kept.match(path))!.arrayBuffer());
      // A gzip file ends with its checksum (4 bytes) and its decoded size (4 bytes).
      if (how === "checksum") bytes[bytes.length - 8] ^= 0xff;
      if (how === "cut") bytes = bytes.slice(0, bytes.length >> 1);
      await cache.put(path, new Response(bytes));
    }, { name: `cast-iron-content-${v1}`, path: `content/${v1}/search.bin.gz`, how });

  await page.goto("#/search?q=fireball");
  await expect.poll(async () => (await hitTitles(page))[0]).toBe(entry.title);
  const main = page.getByRole("main");
  const alert = main.getByRole("alert");
  const verify = main.getByRole("link", { name: "Verify library in About", exact: true });
  const details = main.locator("details.recovery-details");
  for (const how of ["checksum", "cut"] as const) {
    await change(how);
    await page.reload();
    await expect(alert, how).toBeVisible({ timeout: 60_000 });
    await expect(alert, how).toHaveText("Part of the library can't be read on this device.");
    await expect(verify, how).toBeVisible();
    await expect(verify, how).toHaveAttribute("href", "#/settings/about");
    await details.locator("summary").click();
    await expect(details.locator("code"), how).toBeVisible();
    await expect(details.locator("code"), how).toContainText(`${v1}/search.bin is damaged:`);
    expect(await hitTitles(page), how).toEqual([]);
  }
  await change("restore");
  await page.reload();
  await expect.poll(async () => (await hitTitles(page))[0]).toBe(entry.title);
  await expect(alert).toHaveCount(0);
});

test("A browser without DecompressionStream reads a gzip library through the Rust fallback", async ({ page, context }) => {
  test.setTimeout(300_000);
  await context.addInitScript(() => {
    Object.defineProperty(window, "DecompressionStream", { value: undefined, configurable: true });
  });
  await installLibrary(page);
  expect(await page.evaluate(() => typeof (window as any).DecompressionStream)).toBe("undefined");
  expect((await activeLibrary(page)).content_version).toBe(v1);
  await expect(page.getByRole("navigation", { name: "Primary" })).toBeVisible();

  await expectEntryAndSearch(page);
  await page.goto("#/settings/about");
  await expect(page.getByTestId("library-version")).toHaveAttribute("data-build", v1);
});
