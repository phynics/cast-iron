import { createHash } from "node:crypto";
import { readFileSync } from "node:fs";
import path from "node:path";
import { gzipSync } from "node:zlib";
import { DIST, GENERATED, expect, loadCorpus, test, type Page } from "./fixtures";
import { corpusEntry, installLibrary, openManagedGroup, waitControlled, waitResults } from "./helpers";

const spell = corpusEntry("spell", "Fireball");
const collision = corpusEntry("spell", "Burning Hands");
const draft = corpusEntry("spell", "Magic Missile");
const stale = corpusEntry("spell", "Light");
const title = "Prüflicht, Flammenentfaltungsversuchsbezeichnung";
const draftTitle = "Eigenes Entwurfswort";
const staleTitle = "Eigenes veraltetes Wort";
const revision = "bilingual";

const sha = (bytes: Buffer) => createHash("sha256").update(bytes).digest("hex");
const json = (value: unknown) => Buffer.from(JSON.stringify(value));

function pack() {
  const manifestBytes = readFileSync(path.join(DIST, "content/manifest.json"));
  const english = JSON.parse(manifestBytes.toString());
  const catalog = loadCorpus().catalog;
  const record = (entry: typeof spell, label: string, review: string, stale = false) => {
    const stub = catalog.entries.find((row) => row.id === entry.id)!;
    const bytes = readFileSync(path.join(GENERATED, english.content_version, stub.shard));
    const serialized = json(entry);
    expect(bytes.includes(serialized)).toBe(true);
    return {
      metadata: {
        target: entry.id, source_locator: "original/test", source_revision: revision, edition: "fixture",
        rights_basis: "original", notice: "original", review,
        english_sha256: stale ? "0".repeat(64) : sha(serialized),
      },
      content: { title: label, body: null, sections: {}, display: {} },
    };
  };
  const records = [
    record(collision, title, "reviewed"), record(spell, title, "reviewed"),
    record(stale, staleTitle, "reviewed", true), record(draft, draftTitle, "draft"),
  ].sort((a, b) => a.metadata.target < b.metadata.target ? -1 : 1);
  const titles = [collision, spell].map(({ id, title: english }) => ({ target: id, english, localized: title }));
  const decoded = json(records);
  const chunk = gzipSync(decoded, { level: 6 });
  const lookup = {
    [collision.title.toLowerCase()]: [collision.id],
    [spell.title.toLowerCase()]: [spell.id],
    [title.toLowerCase()]: [collision.id, spell.id],
  };
  const payloads = new Map([
    ["entries-000000.json.gz", chunk],
    ["lookup.json", json(lookup)],
    ["notices.json", json({ original: "Original wording for the Cast Iron search test." })],
    ["titles.json", json(titles)],
  ]);
  payloads.set("manifest.json", json({
    format_version: 2, scope: "local-pilot", locale: "de", revision,
    base: {
      schema_version: english.schema_version,
      content_version: english.content_version,
      manifest_sha256: sha(manifestBytes),
    },
    coverage: {
      english_entries: english.entry_count, translated_entries: 2, titles: 2,
      bodies: 0, sections: 0, display_fields: 0, stale: 1, draft: 1,
    },
    record_count: records.length,
    files: [...payloads].map(([name, buffer]) => ({
      path: name, bytes: buffer.length, sha256: sha(buffer),
      ...(name.endsWith(".gz") && { gzip: { bytes: decoded.length, sha256: sha(decoded) } }),
    })),
  }));
  return [...payloads].map(([name, buffer]) => ({
    name, mimeType: name.endsWith(".gz") ? "application/gzip" : "application/json", buffer,
  }));
}

const language = (page: Page) => page.getByRole("combobox", { name: "Rules language" });

test("Bilingual title lookup and list name filters use the verified pack offline", async ({ page, context }) => {
  await installLibrary(page);
  await waitControlled(page);
  await context.setOffline(true);
  const search = async (words: string, filter = "") => {
    await page.goto(`#/search?q=${encodeURIComponent(words)}${filter}`);
    await waitResults(page, words);
  };
  const result = (entry: typeof spell) => page.locator(`.results a[href="#/entry/${entry.id}"]`);
  const resultIds = () => page.locator(".results > .hit .hit-link[id]").evaluateAll((links) => links.map((link) => link.id));

  await search("fire", "&kind=spell");
  const englishRanking = await resultIds();
  expect(englishRanking.length).toBeGreaterThan(5);

  await page.goto("#/settings");
  await page.getByLabel("Choose language pack files").setInputFiles(pack());
  await page.getByRole("button", { name: "Install language pack", exact: true }).click();
  await expect(language(page)).toHaveValue("pack");

  await search(title);
  for (const entry of [spell, collision]) {
    await expect(result(entry)).toHaveCount(1);
    await expect(result(entry).locator(".hit-title > [lang=de]")).toHaveText(title);
    await expect(result(entry).locator(".hit-other-name")).toHaveText(entry.title);
  }
  await search(spell.title, "&kind=spell");
  await expect(result(spell)).toHaveCount(1);
  await search(title, "&kind=feat");
  await expect(result(spell)).toHaveCount(0);
  await expect(result(collision)).toHaveCount(0);
  await search(stale.title, "&kind=spell");
  await expect(result(stale).getByText("English fallback", { exact: true })).toBeVisible();
  for (const blocked of [draftTitle, staleTitle]) {
    await search(blocked);
    await expect(page.locator(".results > .hit")).toHaveCount(0);
  }

  await page.goto("#/settings");
  await language(page).selectOption("english");
  await expect(page.getByText("English selected.", { exact: true })).toBeVisible();
  await search("fire", "&kind=spell");
  expect(await resultIds()).toEqual(englishRanking);
  await search(title);
  await page.reload();
  await expect(result(spell).locator(".hit-other-name[lang=de]")).toHaveText(title);
  await expect(result(collision)).toBeVisible();

  await page.goto("#/spells/Wizard/3");
  const field = page.getByRole("searchbox", { name: "Find by name" });
  await field.fill("prüflicht");
  const listed = page.locator(`main a[href^="#/entry/${spell.id}"]`);
  await expect(listed).toBeVisible();
  await expect(page.locator(".spell-row")).toHaveCount(1);
  await expect(field).toBeFocused();

  const book = spell.source_ids[0];
  const source = loadCorpus().catalog.sources.find((source) => source.id === book)!;
  await openManagedGroup(page, book);
  const toggle = page.locator(`.book-directory-item[data-book-id="${book}"]`)
    .getByRole("checkbox", { name: `Active ${source.title}`, exact: true });
  await toggle.uncheck();
  await expect(toggle).not.toBeChecked();
  await search(title);
  await expect(result(spell)).toHaveCount(0);
  await page.locator("#inactive-matches").click();
  await expect(result(spell)).toContainText("Inactive");

  await page.goto("#/settings");
  await page.getByRole("button", { name: "Remove language pack" }).click();
  await expect(page.getByText("Language pack removed. Using English.", { exact: true })).toBeVisible();
  await search(title);
  await expect(result(spell)).toHaveCount(0);
  await expect(page.locator("#inactive-matches")).toHaveCount(0);
});
