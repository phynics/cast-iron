import { createHash } from "node:crypto";
import { readFileSync } from "node:fs";
import path from "node:path";
import { gzipSync } from "node:zlib";
import { DIST, GENERATED, expect, loadCorpus, test, type Page } from "./fixtures";
import {
  bookSources, corpusEntry, installLibrary, openManagedGroup, waitControlled,
  waitHomeIdle, waitResults, writeMeta,
} from "./helpers";

const spell = corpusEntry("spell", "Fireball");
const collision = corpusEntry("spell", "Burning Hands");
const draft = corpusEntry("spell", "Magic Missile");
const stale = corpusEntry("spell", "Light");
const title = "Prüflicht, Flammenentfaltungsversuchsbezeichnung";
const machineTitle = "Prüfstrahlversuch";
const machineNotice = "Maschinell übersetzt (Machine translation). Englisch bleibt maßgeblich.";
const staleTitle = "Eigenes veraltetes Wort";
const revision = "bilingual";
const dodge = loadCorpus().entries.get("ref/feat/dodge")!;
const dodgeRevision = loadCorpus().entries.get("ref/feat/dodge/teitr")!;
const dodgeTitle = "Geprüfter Ausweichschritt";

const sha = (bytes: Buffer) => createHash("sha256").update(bytes).digest("hex");
const json = (value: unknown) => Buffer.from(JSON.stringify(value));

const greekTitle = "Ίριδα Κρυστάλλου";
const greekStaleTitle = "Ανενεργό Φανάρι";
const greekLink = "Προς το φανάρι";

function pack(locale = "de") {
  const greek = locale === "el";
  const localized = greek ? greekTitle : title;
  const staleName = greek ? greekStaleTitle : staleTitle;
  const body = greek ? [{
    type: "paragraph", content: [{ type: "link", target: stale.id, anchor: null, label: greekLink }],
  }] : null;
  const manifestBytes = readFileSync(path.join(DIST, "content/manifest.json"));
  const english = JSON.parse(manifestBytes.toString());
  const catalog = loadCorpus().catalog;
  const record = (entry: typeof spell, label: string, review: string, stale = false, body: unknown = null) => {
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
      content: { title: label, body, sections: {}, display: {} },
    };
  };
  const machine = record(draft, machineTitle, "provisional");
  machine.metadata.notice = "composed-fixture";
  const records = [
    record(collision, localized, "reviewed"), record(spell, localized, "reviewed", false, body),
    ...(!greek ? [record(dodgeRevision, dodgeTitle, "reviewed"), machine] : []),
    record(stale, staleName, "reviewed", true),
  ].sort((a, b) => a.metadata.target < b.metadata.target ? -1 : 1);
  const titles = [
    ...(!greek ? [{ target: dodgeRevision.id, english: dodgeRevision.title, localized: dodgeTitle }] : []),
    ...[collision, spell].map(({ id, title: english }) => ({ target: id, english, localized })),
  ];
  const decoded = json(records);
  const chunk = gzipSync(decoded, { level: 6 });
  const lookup = (titles: { target: string; english: string; localized: string }[]) => {
    const names = new Map<string, Set<string>>();
    for (const { target, english, localized } of titles) {
      for (const name of [english, localized]) {
        const key = name.trim().split(/\s+/u).map((word) => word.toLowerCase()).join(" ");
        if (!names.has(key)) names.set(key, new Set());
        names.get(key)!.add(target);
      }
    }
    return Object.fromEntries([...names.keys()].sort()
      .map((key) => [key, [...names.get(key)!].sort()]));
  };
  const provisionalTitles = [{ target: draft.id, english: draft.title, localized: machineTitle }];
  const payloads = new Map([
    ["entries-000000.json.gz", chunk],
    ["lookup.json", json(lookup(titles))],
    ["notices.json", json({
      original: "Original wording for the Cast Iron search test.",
      ...(!greek && { "composed-fixture": `${machineNotice} Original fixture attribution.` }),
    })],
    ...(!greek ? [
      ["provisional-lookup.json", json(lookup(provisionalTitles))],
      ["provisional-titles.json", json(provisionalTitles)],
    ] as [string, Buffer][] : []),
    ["titles.json", json(titles)],
  ]);
  payloads.set("manifest.json", json({
    format_version: greek ? 2 : 3, scope: greek ? "local-pilot" : "local-provisional", locale, revision,
    base: {
      schema_version: english.schema_version,
      content_version: english.content_version,
      manifest_sha256: sha(manifestBytes),
    },
    coverage: {
      english_entries: english.entry_count, translated_entries: titles.length, titles: titles.length,
      bodies: Number(greek), sections: 0, display_fields: 0, stale: 1, draft: 0,
    },
    ...(!greek && { provisional_coverage: {
      english_entries: english.entry_count, translated_entries: 1, titles: 1,
      bodies: 0, sections: 0, display_fields: 0, stale: 0, draft: 0,
    } }),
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

const language = (page: Page) => page.getByRole("combobox", { name: /^(?:Rules language|Regelsprache)$/ });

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
  await search("PRÜFLICHT, Flammenentfaltungs-Versuchsbezeichnung");
  for (const entry of [spell, collision]) {
    await expect(result(entry)).toHaveCount(1);
  }
  await search(spell.title, "&kind=spell");
  await expect(result(spell)).toHaveCount(1);
  await search("fire", "&kind=spell");
  expect(await resultIds()).toEqual(englishRanking);
  await search(title, "&kind=feat");
  await expect(result(spell)).toHaveCount(0);
  await expect(result(collision)).toHaveCount(0);
  await search(stale.title, "&kind=spell");
  await expect(result(stale).getByText("Englischer Originaltext", { exact: true })).toBeVisible();
  for (const blocked of ["Prüfstrahl Versuch", staleTitle]) {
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
  for (const entry of [spell, collision]) {
    await expect(page.locator(`main a[href="#/entry/${entry.id}"]`)).toBeVisible();
  }
  await expect(page.locator(".spell-row:not(.mythic-row)")).toHaveCount(2);
  await expect(field).toBeFocused();

  const revisionBook = dodgeRevision.source_ids[0];
  const baseBook = dodge.source_ids[0];
  await page.goto("#/");
  await waitHomeIdle(page);
  await writeMeta(page, "disabled_books", bookSources().filter((id) => id !== baseBook && id !== revisionBook));
  await page.reload();
  await waitHomeIdle(page);

  const featList = "#/browse/kind/feat";
  const typedTitle = encodeURIComponent(dodgeTitle);
  await page.goto(`${featList}?name=${typedTitle}`);
  const entryLink = (entry: typeof dodge) => page.locator(`main .entry-list a[href="#/entry/${entry.id}"]`);
  await expect(entryLink(dodge)).toBeVisible();
  await expect(entryLink(dodgeRevision)).toHaveCount(0);

  await page.goto(`${featList}?source=${baseBook}&name=${typedTitle}`);
  await expect(page.getByText(`No feats match "${dodgeTitle}".`, { exact: true })).toBeVisible();
  await expect(entryLink(dodge)).toHaveCount(0);
  await page.goto(`${featList}?source=${revisionBook}&name=${typedTitle}`);
  await expect(entryLink(dodgeRevision)).toBeVisible();

  await search(dodgeTitle, "&kind=feat");
  await expect(result(dodge).locator(".hit-other-name")).toHaveText(dodgeTitle);
  await expect(result(dodgeRevision)).toHaveCount(0);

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

test("German reader switches to the original and labels machine text offline", async ({ page, context, server }, testInfo) => {
  const errors: string[] = [];
  page.on("pageerror", (error) => errors.push(error.message));
  await installLibrary(page);
  await waitControlled(page);
  await server.clearLog();
  await context.setOffline(true);
  await page.goto("#/settings");
  await page.getByLabel("Choose language pack files").setInputFiles(pack());
  await page.getByRole("button", { name: "Install language pack", exact: true }).click();
  await expect(language(page)).toHaveValue("pack");
  const preview = page.getByRole("button", { name: /^(?:Preview provisional translations|Vorläufige Übersetzungen anzeigen)$/ });
  await preview.click();
  await expect(preview).toHaveAttribute("aria-pressed", "true");

  const query = "Prüfstrahl Versuch";
  await page.goto(`#/search?q=${encodeURIComponent(query)}`);
  await waitResults(page, query);
  const hit = page.locator(`.results a[href="#/entry/${draft.id}"]`);
  await expect(hit).toContainText("Maschinell übersetzt");
  await hit.click();

  const heading = page.getByTestId("entry-title");
  const original = page.getByRole("button", { name: "Englisches Original", exact: true });
  await expect(heading).toHaveText(machineTitle);
  await expect(original.locator("svg")).toBeVisible();
  await expect(original).toHaveText("");
  expect((await original.boundingBox())!.width).toBeGreaterThanOrEqual(44);
  const status = page.locator("article.entry .rule-language-provisional");
  await expect(status).toHaveText("Maschinell übersetzt");
  await expect(status).toHaveCount(1);
  await expect(page.getByTitle("Englischer Regeltext").first()).toBeVisible();

  for (const width of [390, 1280]) {
    await page.setViewportSize({ width, height: 844 });
    expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(width);
    const badges = await page.locator("article.entry .rule-language-fallback")
      .evaluateAll((elements) => elements.map((badge) => badge.getBoundingClientRect().width));
    expect(badges.length).toBeGreaterThan(0);
    expect(Math.max(...badges)).toBeLessThan(44);
    for (const colorScheme of ["light", "dark"] as const) {
      await page.emulateMedia({ colorScheme });
      await page.screenshot({ path: testInfo.outputPath(`machine-reader-${width}-${colorScheme}.png`) });
    }
  }
  await original.focus();
  await page.keyboard.press("Space");
  await expect(heading).toHaveText(draft.title);
  await expect(status).toHaveCount(0);
  const translation = page.getByRole("button", { name: "Übersetzung", exact: true });
  await expect(translation).toBeFocused();
  await page.keyboard.press("Enter");
  await expect(heading).toHaveText(machineTitle);
  await page.reload();
  await expect(heading).toHaveText(machineTitle);
  await expect(status).toHaveText("Maschinell übersetzt");
  await page.goto(`#/entry/${spell.id}`);
  await expect(heading).toHaveText(title);
  await expect(status).toHaveCount(0);
  expect(errors).toEqual([]);
  expect((await server.requests()).filter((name) => name !== "sw.js")).toEqual([]);
});

test("Greek title collisions and typed links keep English IDs offline", async ({ page, context, server }) => {
  await installLibrary(page);
  await waitControlled(page);
  await server.clearLog();
  await context.setOffline(true);
  await page.goto("#/settings");
  await page.getByLabel("Choose language pack files").setInputFiles(pack("el"));
  await page.getByRole("button", { name: "Install language pack", exact: true }).click();
  await expect(language(page)).toHaveValue("pack");

  const query = greekTitle.toUpperCase();
  await page.goto(`#/search?q=${encodeURIComponent(query)}`);
  await waitResults(page, query);
  const result = (id: string) => page.locator(`.results a[href="#/entry/${id}"]`);
  for (const entry of [spell, collision]) {
    await expect(result(entry.id)).toHaveCount(1);
    await expect(result(entry.id).locator(".hit-title > [lang=el]")).toHaveText(greekTitle);
    await expect(result(entry.id).locator(".hit-other-name")).toHaveText(entry.title);
  }
  await result(spell.id).click();
  const heading = page.getByTestId("entry-title");
  await expect(heading.locator("[lang=el]")).toHaveText(greekTitle);
  const link = page.getByRole("link", { name: greekLink, exact: true });
  await expect(link).toHaveAttribute("href", `#/entry/${stale.id}`);
  await link.click();
  await expect(heading).toHaveText(stale.title);
  await expect(page.getByTitle("English fallback · No translation available", { exact: true })).toBeVisible();

  await page.goto(`#/search?q=${encodeURIComponent(greekStaleTitle)}`);
  await waitResults(page, greekStaleTitle);
  await expect(result(stale.id)).toHaveCount(0);

  await page.goto("#/settings");
  await language(page).selectOption("english");
  await expect(page.getByText("English selected.", { exact: true })).toBeVisible();
  await page.goto(`#/entry/${spell.id}`);
  await expect(heading).toHaveText(spell.title);
  await expect(link).toHaveCount(0);

  await page.goto("#/settings");
  await language(page).selectOption("pack");
  await expect(page.getByText("Language pack selected.", { exact: true })).toBeVisible();
  await page.goto(`#/entry/${spell.id}`);
  await page.reload();
  await expect(heading.locator("[lang=el]")).toHaveText(greekTitle);
  await expect(link).toBeVisible();
  expect((await server.requests()).filter((name) => name !== "sw.js")).toEqual([]);
});
