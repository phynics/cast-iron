import { createHash } from "node:crypto";
import { readFileSync } from "node:fs";
import path from "node:path";
import { gzipSync } from "node:zlib";
import { DIST, GENERATED, expect, loadCorpus, test, type Page } from "./fixtures";
import { activeLibrary, buildUpdatedLibrary, corpusEntry, installLibrary, storedMeta, waitControlled, waitReady } from "./helpers";

const manifestBytes = readFileSync(path.join(DIST, "content/manifest.json"));
const english = JSON.parse(manifestBytes.toString());
const servedManifest = manifestBytes.toString().replace('"schema_version":', '"schema_version": ');

const notice = "Original test wording by the Cast Iron fixture authors.";
const spell = corpusEntry("spell", "Fireball");
const draft = corpusEntry("spell", "Magic Missile");
const stale = corpusEntry("spell", "Light");
const title = "Prüflicht, erstes Beispiel";
const secondTitle = "Prüflicht, zweites Beispiel";

const sha = (bytes: Buffer | string) => createHash("sha256").update(bytes).digest("hex");
const json = (value: unknown) => Buffer.from(JSON.stringify(value));
type File = { name: string; mimeType: string; buffer: Buffer };
const file = (name: string, buffer: Buffer): File => ({
  name, mimeType: name.endsWith(".gz") ? "application/gzip" : "application/json", buffer,
});

function englishDigest(entry: typeof spell) {
  const stub = loadCorpus().catalog.entries.find((row) => row.id === entry.id)!;
  const bytes = readFileSync(path.join(GENERATED, english.content_version, stub.shard));
  const serialized = json(entry);
  expect(bytes.includes(serialized)).toBe(true);
  return sha(serialized);
}

// The fixture writes only original names, notice and provenance. The installed library supplies
// the English identity and exact base. Keep the sidecars in the compiler's canonical form.
function pack(
  revision: string,
  localized: string,
  fail: "base" | "link" | "lookup" | "gzip" | null = null,
  base = servedManifest,
): File[] {
  const record = (entry: typeof spell, label: string, review: string, digest: string, body: unknown = null) => ({
    metadata: {
      target: entry.id, source_locator: "original/test", source_revision: revision, edition: "fixture",
      rights_basis: "original", notice: "original", review, english_sha256: digest,
    },
    content: { title: label, body, sections: {}, display: {} },
  });
  const records = [
    record(spell, localized, "reviewed", englishDigest(spell), fail === "link" ? [{
      type: "paragraph", content: [{ type: "link", target: "ref/missing-fixture", anchor: null, label: "Anker" }],
    }] : null),
    record(draft, "Eigenes Entwurfswort", "draft", englishDigest(draft)),
    record(stale, "Eigenes veraltetes Wort", "reviewed", "0".repeat(64)),
  ].sort((a, b) => a.metadata.target < b.metadata.target ? -1 : 1);
  const decoded = json(records);
  const chunk = gzipSync(decoded, { level: 6 });
  if (fail === "gzip") chunk[chunk.length - 8] ^= 1;
  const lookup = Object.fromEntries([spell.title.toLowerCase(), localized.toLowerCase()].sort()
    .map((key) => [key, [fail === "lookup" ? draft.id : spell.id]]));
  const files = [
    file("entries-000000.json.gz", chunk),
    file("lookup.json", json(lookup)),
    file("notices.json", json({ original: notice })),
    file("titles.json", json([{ target: spell.id, english: spell.title, localized }])),
  ];
  files.push(file("manifest.json", json({
    format_version: 2, scope: "local-pilot", locale: "de", revision,
    base: {
      schema_version: english.schema_version, content_version: english.content_version,
      manifest_sha256: fail === "base" ? "0".repeat(64) : sha(base),
    },
    coverage: {
      english_entries: english.entry_count, translated_entries: 1, titles: 1,
      bodies: Number(fail === "link"), sections: 0, display_fields: 0, stale: 1, draft: 1,
    },
    record_count: records.length,
    files: files.map(({ name, buffer }) => ({
      path: name, bytes: buffer.length, sha256: sha(buffer),
      ...(name.endsWith(".gz") && { gzip: { bytes: decoded.length, sha256: sha(decoded) } }),
    })),
  })));
  return files;
}

const picker = (page: Page) => page.getByLabel("Choose language pack files");
const language = (page: Page) => page.getByRole("combobox", { name: "Rules language" });
const preview = (page: Page) => page.getByRole("region", { name: "Language pack preview" });
const alert = (page: Page) => page.getByRole("alert").filter({ hasText: "Couldn’t" });

test("Local rules packs install, switch, update, recover and remove offline", async ({ page, context, server }) => {
  await server.hook("content/manifest.json", "rewrite", {
    from: '"schema_version":', to: '"schema_version": ',
  });
  await installLibrary(page);
  await waitControlled(page);
  await page.evaluate(() => navigator.serviceWorker.ready);
  await page.goto(`#/entry/${spell.id}`);
  await page.locator(".bookmark-toggle").click();
  await expect(page.locator(".bookmark-toggle")).toHaveAttribute("aria-pressed", "true");
  await server.clearLog();
  await context.setOffline(true);
  await page.goto("#/settings");
  await expect(language(page)).toHaveValue("english");

  const first = pack("fixture-1", title);
  const second = pack("fixture-2", secondTitle);
  await picker(page).setInputFiles(first);
  await expect(preview(page)).toContainText("1 of " + english.entry_count);
  await expect(preview(page)).toContainText(first.reduce((sum, item) => sum + item.buffer.length, 0) + " bytes");
  await preview(page).getByText("Source and notices").click();
  await expect(preview(page).getByText(notice)).toBeVisible();
  await expect(language(page)).toHaveValue("english");
  await page.getByRole("button", { name: "Install language pack", exact: true }).click();
  await expect(language(page)).toHaveValue("pack");

  await page.reload();
  await expect(language(page)).toHaveValue("pack");
  const installedNotices = page.getByText("Source and notices", { exact: true });
  await installedNotices.click();
  await language(page).focus();
  await language(page).selectOption("english");
  await expect(page.getByText("English selected.", { exact: true })).toBeVisible();
  await expect(language(page)).toBeFocused();
  await expect(page.getByText(notice)).toBeVisible();
  await page.reload();
  await expect(language(page)).toHaveValue("english");
  await language(page).selectOption("pack");
  await expect(page.getByText("Language pack selected.", { exact: true })).toBeVisible();

  const corrupted = first.map((item) => item.name.endsWith(".gz")
    ? file(item.name, Buffer.from(item.buffer).fill(0)) : item);
  for (const [files, message] of [
    [first.slice(1), "select all files"],
    [[...first, file("extra.json", json({}))], "select all files"],
    [corrupted, "size or hash mismatch"],
    [pack("bad-base", secondTitle, "base"), "different English manifest"],
    [pack("bad-link", secondTitle, "link"), "unknown permanent English ID"],
    [pack("bad-lookup", secondTitle, "lookup"), "do not match eligible records"],
    [pack("bad-gzip", secondTitle, "gzip"), "invalid gzip checksum"],
  ] as const) {
    await picker(page).setInputFiles(files);
    await expect(alert(page)).toContainText(message);
    await expect(language(page)).toHaveValue("pack");
    await expect(preview(page)).toHaveCount(0);
  }

  await picker(page).setInputFiles(second);
  await expect(preview(page)).toContainText("fixture-2");
  await page.getByRole("button", { name: "Cancel pack selection" }).click();
  await expect(preview(page)).toHaveCount(0);
  await expect(page.getByText(/Deutsch · revision fixture-1/)).toBeVisible();

  await picker(page).setInputFiles(second);
  await expect(preview(page)).toContainText("fixture-2");
  await page.evaluate(() => {
    const put = IDBObjectStore.prototype.put;
    IDBObjectStore.prototype.put = function (value: unknown, key?: IDBValidKey) {
      if (key === "rules_language") {
        IDBObjectStore.prototype.put = put;
        throw new DOMException("Test storage pressure", "QuotaExceededError");
      }
      return put.call(this, value, key);
    };
  });
  await page.getByRole("button", { name: "Update language pack" }).click();
  await expect(alert(page)).toContainText("Couldn’t save");
  await expect(page.getByText(/Deutsch · revision fixture-1/)).toBeVisible();
  await page.reload();
  await expect(language(page)).toHaveValue("pack");
  await expect(page.getByText(/Deutsch · revision fixture-1/)).toBeVisible();

  await picker(page).setInputFiles(second);
  await page.getByRole("button", { name: "Update language pack" }).click();
  await expect(page.getByText("Language pack updated.", { exact: true })).toBeVisible();
  await page.reload();
  await expect(page.getByText(/Deutsch · revision fixture-2/)).toBeVisible();
  await page.getByRole("button", { name: "Remove language pack" }).click();
  await expect(page.getByText("Language pack removed. Using English.", { exact: true })).toBeVisible();
  await page.reload();
  await expect(language(page)).toHaveValue("english");
  await expect(language(page).locator("option")).toHaveCount(1);

  // Simulate the pack being evicted independently of the reader's stored library and stars.
  await picker(page).setInputFiles(first);
  await page.getByRole("button", { name: "Install language pack", exact: true }).click();
  await expect(language(page)).toHaveValue("pack");
  await page.evaluate(() => new Promise<void>((resolve, reject) => {
    const open = indexedDB.open("cast-iron");
    open.onerror = () => reject(open.error);
    open.onsuccess = () => {
      const db = open.result;
      const tx = db.transaction("meta", "readwrite");
      tx.objectStore("meta").delete("rules_language");
      tx.oncomplete = () => { db.close(); resolve(); };
      tx.onerror = () => { db.close(); reject(tx.error); };
    };
  }));
  await page.reload();
  await expect(language(page)).toHaveValue("english");
  await expect(language(page).locator("option")).toHaveCount(1);
  await page.goto(`#/entry/${spell.id}`);
  await waitReady(page);
  await expect(page.getByRole("heading", { name: spell.title, level: 1 })).toBeVisible();
  await expect(page.locator(".bookmark-toggle")).toHaveAttribute("aria-pressed", "true");
  expect((await server.requests()).filter((name) => name !== "sw.js")).toEqual([]);
});

test("Refreshing English details is explicit and rolls back if manifest readback fails", async ({ page, context, server }) => {
  test.setTimeout(240_000);
  await server.hook("content/manifest.json", "rewrite", {
    from: '"schema_version":', to: '"schema_version": ',
  });
  await installLibrary(page);
  await waitControlled(page);
  await page.goto("#/settings");
  await picker(page).setInputFiles(pack("old-manifest", title));
  await page.getByRole("button", { name: "Install language pack", exact: true }).click();
  await expect(language(page)).toHaveValue("pack");

  // The server now supplies different bytes for the same library version and file inventory.
  await server.unhook("content/manifest.json");
  await page.goto("#/settings/about");
  await page.getByRole("button", { name: "Check now", exact: true }).click();
  await expect(page.getByTestId("update-status")).toHaveText("Up to date today");
  await page.goto("#/settings");
  await expect(language(page)).toHaveValue("pack");
  const fresh = pack("current-manifest", secondTitle, null, manifestBytes.toString());
  await picker(page).setInputFiles(fresh);
  await expect(alert(page)).toContainText("different English manifest");

  await page.evaluate(() => {
    const put = Cache.prototype.put;
    Cache.prototype.put = function (request: RequestInfo | URL, response: Response) {
      if (String(request).includes("/manifest-for-")) {
        Cache.prototype.put = put;
        return put.call(this, request, new Response("{}"));
      }
      return put.call(this, request, response);
    };
  });
  const refresh = page.getByRole("button", { name: "Refresh English library details" });
  await refresh.click();
  await expect(alert(page)).toContainText("did not match its downloaded bytes");
  await expect(language(page)).toHaveValue("pack");
  await page.reload();
  await expect(language(page)).toHaveValue("pack");

  const staleTab = await context.newPage();
  await staleTab.goto(new URL("#/settings", page.url()).href);
  await expect(language(staleTab)).toHaveValue("pack");
  await picker(staleTab).setInputFiles(pack("stale-tab-preview", secondTitle));
  await expect(preview(staleTab)).toContainText("stale-tab-preview");
  const previousToken = (await storedMeta(page, "rules_language"))[0];

  await server.clearLog();
  await refresh.click();
  await expect(page.getByText(/Saved pack unavailable. Using English./)).toBeVisible({ timeout: 60_000 });
  await expect(language(page)).toHaveValue("english");
  expect((await server.requests()).filter((name) => name.startsWith("content/")))
    .toEqual(["content/manifest.json"]);
  expect((await activeLibrary(page)).content_version).toBe(english.content_version);

  await staleTab.getByRole("button", { name: "Update language pack" }).click();
  await expect(staleTab.getByText("The English library changed in another tab. Choose the pack files again.")).toBeVisible();
  await expect(preview(staleTab)).toHaveCount(0);
  await expect(language(staleTab)).toHaveValue("english");
  expect((await storedMeta(page, "rules_language"))[0]).toBe(previousToken);
  await staleTab.close();

  await context.setOffline(true);
  await page.reload();
  await expect(page.getByText(/Saved pack unavailable. Using English./)).toBeVisible();
  await picker(page).setInputFiles(fresh);
  await page.getByRole("button", { name: "Install language pack", exact: true }).click();
  await expect(language(page)).toHaveValue("pack");
  await page.reload();
  await expect(language(page)).toHaveValue("pack");

  const next = buildUpdatedLibrary("RULES-LANGUAGE-UPGRADE");
  try {
    await context.setOffline(false);
    await server.overlay(next.dir);
    await page.goto("#/settings/about");
    await page.getByRole("button", { name: "Check now", exact: true }).click();
    await page.getByRole("button", { name: "Download library update" }).click();
    await expect.poll(async () => (await activeLibrary(page)).content_version, { timeout: 120_000 }).toBe(next.version);
    await context.setOffline(true);
    await page.goto("#/settings");
    await expect(page.getByText(/Saved pack unavailable. Using English./)).toBeVisible();
    await expect(language(page)).toHaveValue("english");
    await page.goto(`#/entry/${spell.id}`);
    await expect(page.getByRole("heading", { name: spell.title, level: 1 })).toBeVisible();
  } finally {
    await server.overlay(null);
    next.cleanup();
  }
});
