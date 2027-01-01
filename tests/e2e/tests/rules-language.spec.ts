import { createHash } from "node:crypto";
import { readFileSync } from "node:fs";
import path from "node:path";
import { gzipSync } from "node:zlib";
import { DIST, GENERATED, expect, loadCorpus, test, type Page } from "./fixtures";
import {
  activeLibrary, afterRouteFrame, bookSources, buildUpdatedLibrary, corpusEntry, installLibrary,
  storedMeta, waitControlled, waitHomeIdle, waitReady, waitResults, writeMeta,
} from "./helpers";

const manifestBytes = readFileSync(path.join(DIST, "content/manifest.json"));
const english = JSON.parse(manifestBytes.toString());
const servedManifest = manifestBytes.toString().replace('"schema_version":', '"schema_version": ');

const notice = "Original test wording by the Cast Iron fixture authors.";
const spell = corpusEntry("spell", "Fireball");
const draft = corpusEntry("spell", "Magic Missile");
const stale = corpusEntry("spell", "Light");
const title = "Prüflicht, Flammenentfaltungsversuchsbezeichnung";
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
  fail: "base" | "link" | "lookup" | "gzip" | "provisional-lookup" | null = null,
  base = servedManifest,
  provisionalTitle: string | null = null,
  primary = spell,
  attribution: "machine" | "mixed-notice" | "mixed-locator" | null = null,
): File[] {
  const record = (
    entry: typeof spell, label: string, review: string, digest: string,
    body: unknown = null, sections: Record<string, { title: string }> = {},
    display: Record<string, string> = {},
  ) => ({
    metadata: {
      target: entry.id, source_locator: "original/test", source_revision: revision, edition: "fixture",
      rights_basis: "original", notice: "original", review, english_sha256: digest,
    },
    content: { title: label, body, sections, display },
  });
  const records = [
    record(primary, localized, "reviewed", englishDigest(primary), fail === "link" ? [{
      type: "paragraph", content: [{ type: "link", target: "ref/missing-fixture", anchor: null, label: "Anker" }],
    }] : null),
    record(draft, "Eigenes Entwurfswort", "draft", englishDigest(draft)),
    record(stale, "Eigenes veraltetes Wort", provisionalTitle ? "provisional" : "reviewed", "0".repeat(64)),
  ];
  const provisionalTitles: { target: string; english: string; localized: string }[] = [];
  if (provisionalTitle) {
    const burning = corpusEntry("spell", "Burning Hands");
    const actions = loadCorpus().entries.get("ref/rule/actions-in-combat")!;
    records.push(record(burning, provisionalTitle, "provisional", englishDigest(burning), [{
      type: "paragraph", content: [{ type: "text", text: "Eine feurige Probe leuchtet kurz." }],
    }], {}, { spell_resistance: "Ja, Zauberresistenz gilt." }));
    records.push(record(actions, "Übungsregel im Kampf", "provisional", englishDigest(actions), null, {
      "sec-action-types": { title: "Arten von Übungsschritten" },
    }));
    for (const [entry, label] of [[actions, "Übungsregel im Kampf"], [burning, provisionalTitle]] as const) {
      provisionalTitles.push({ target: entry.id, english: entry.title, localized: label });
    }
  }
  if (primary !== spell) {
    Object.assign(records[0].content, { paragraphs: {
      "0": [{ type: "paragraph", content: [{ type: "text", text: "Ein schwebendes Augenknäuel." }] }],
    } });
  }
  const notices: Record<string, string> = { original: notice };
  if (attribution === "machine") {
    for (const { metadata } of records) {
      metadata.notice = "machine";
      metadata.source_locator = `machine/${metadata.target}`;
    }
    delete notices.original;
    notices.machine = "Local provisional machine translation. Rights pending.";
  } else if (attribution === "mixed-notice") {
    records[0].metadata.notice = "composed";
    notices.composed = `${notice} Maschinell übersetzt (Machine translation). Englisch bleibt maßgeblich.`;
  } else if (attribution === "mixed-locator") {
    const { metadata } = records[1]; // Drafts count even though the reader would hide them.
    metadata.source_locator += ` | machine/${metadata.target}`;
  }
  records.sort((a, b) => a.metadata.target < b.metadata.target ? -1 : 1);
  const decoded = json(records);
  const chunk = gzipSync(decoded, { level: 6 });
  if (fail === "gzip") chunk[chunk.length - 8] ^= 1;
  const lookup = Object.fromEntries([primary.title.toLowerCase(), localized.toLowerCase()].sort()
    .map((key) => [key, [fail === "lookup" ? draft.id : primary.id]]));
  const files = [
    file("entries-000000.json.gz", chunk),
    file("lookup.json", json(lookup)),
    file("notices.json", json(notices)),
    file("titles.json", json([{ target: primary.id, english: primary.title, localized }])),
  ];
  if (provisionalTitle) {
    const pairs = provisionalTitles.flatMap(({ target, english, localized }) =>
      [english, localized].map((name) => [name.toLowerCase(), [target]] as const),
    ).sort(([a], [b]) => a < b ? -1 : a > b ? 1 : 0);
    files.splice(3, 0,
      file("provisional-lookup.json", json(fail === "provisional-lookup" ? lookup : Object.fromEntries(pairs))),
      file("provisional-titles.json", json(provisionalTitles)),
    );
  }
  files.push(file("manifest.json", json({
    format_version: provisionalTitle ? 3 : 2,
    scope: provisionalTitle ? "local-provisional" : "local-pilot", locale: "de", revision,
    base: {
      schema_version: english.schema_version, content_version: english.content_version,
      manifest_sha256: fail === "base" ? "0".repeat(64) : sha(base),
    },
    coverage: {
      english_entries: english.entry_count, translated_entries: 1, titles: 1,
      bodies: Number(fail === "link"), sections: 0, display_fields: 0, stale: 1, draft: 1,
    },
    ...(provisionalTitle && { provisional_coverage: {
      english_entries: english.entry_count, translated_entries: 2, titles: 2,
      bodies: 1, sections: 1, display_fields: 1, stale: 0, draft: 0,
    } }),
    record_count: records.length,
    files: files.map(({ name, buffer }) => ({
      path: name, bytes: buffer.length, sha256: sha(buffer),
      ...(name.endsWith(".gz") && { gzip: { bytes: decoded.length, sha256: sha(decoded) } }),
    })),
  })));
  return files;
}

const picker = (page: Page) => page.getByLabel(/^(?:Choose language pack files|Dateien des Sprachpakets auswählen)$/);
const language = (page: Page) => page.getByRole("combobox", { name: /^(?:Rules language|Regelsprache)$/ });
const preview = (page: Page) => page.getByRole("region", { name: /^(?:Language pack preview|Sprachpaket-Vorschau)$/ });
const alert = (page: Page) => page.locator(".rules-language-setting").getByRole("alert");

test("Historical machine packs are rejected on offline install and restore", async ({ page, context, server }) => {
  await installLibrary(page);
  await waitControlled(page);
  await server.clearLog();
  await context.setOffline(true);
  await page.goto("#/settings");

  await expect(picker(page)).toBeEnabled();
  await picker(page).setInputFiles(pack("source-only", title, null, manifestBytes.toString()));
  await page.getByRole("button", { name: "Install language pack", exact: true }).click();
  await expect(language(page)).toHaveValue("pack");
  const sourceToken = (await storedMeta(page, "rules_language"))[0];
  const rejected = "This pack contains machine translations. Choose a source-only pack.";
  const historicalPacks = (["machine", "mixed-notice", "mixed-locator"] as const).map((attribution) => ({
    attribution,
    files: pack(attribution, secondTitle, null, manifestBytes.toString(),
      attribution === "machine" ? null : "Eigenes Vorschauwort", spell, attribution),
  }));
  for (const { files } of historicalPacks) {
    await expect(picker(page)).toBeEnabled();
    await picker(page).setInputFiles(files);
    await expect(alert(page)).toContainText(rejected);
    await expect(preview(page)).toHaveCount(0);
    await expect(language(page)).toHaveValue("pack");
    expect((await storedMeta(page, "rules_language"))[0]).toBe(sourceToken);
  }
  await page.reload();
  await expect(language(page)).toHaveValue("pack");
  await page.goto(`#/entry/${spell.id}`);
  await expect(page.getByTestId("entry-title").locator('[lang="de"]')).toHaveText(title);

  for (const { attribution, files } of historicalPacks) {
    // Seed the selected and preview-enabled record that an older reader could save.
    await writeMeta(page, "rules_language", [
      attribution, true, files.map(({ name, buffer }) => [name, Uint8Array.from(buffer)]), true,
    ]);
    await page.reload();
    await expect(page.getByTestId("entry-title")).toHaveText(spell.title);
    await page.goto("#/settings");
    await expect(page.getByText(/Saved pack unavailable. Using English./)).toContainText(rejected);
    await expect(language(page)).toHaveValue("english");
    await expect(language(page).locator("option")).toHaveCount(1);
    await page.goto(`#/entry/${spell.id}`);
  }

  await page.goto("#/settings");
  await page.getByRole("button", { name: "Remove language pack", exact: true }).click();
  await expect(page.getByRole("status").filter({ hasText: "Language pack removed. Using English." })).toBeVisible();
  expect(await storedMeta(page, "rules_language")).toBeNull();
  expect((await server.requests()).filter((name) => name.startsWith("content/"))).toEqual([]);
});

test("Interface language is independent of rules language and persists offline", async ({ page, context, server, guard, browserName }, testInfo) => {
  const errors: string[] = [];
  page.on("pageerror", (error) => errors.push(error.message));
  const ui = page.locator("#ui-language");
  const doc = page.locator("html");
  await installLibrary(page);
  await waitControlled(page);
  await page.goto("#/settings");
  await expect(ui).toHaveAccessibleName("Interface language");
  await expect(ui).toHaveValue("en");
  await expect(language(page)).toHaveValue("english");

  await ui.focus();
  await ui.selectOption("de");
  await expect(ui).toBeFocused();
  await expect(doc).toHaveAttribute("lang", "de");
  await expect(page).toHaveTitle(/Einstellungen/);
  const nav = page.getByRole("navigation", { name: "Hauptnavigation" });
  await expect(nav.getByRole("link", { name: "Einstellungen" })).toHaveAttribute("aria-current", "page");
  for (const name of ["Start", "Bücher", "Werkzeuge"]) {
    await expect(nav.getByRole("link", { name, exact: true })).toBeVisible();
  }
  await expect(language(page)).toHaveValue("english");
  await expect(language(page)).toHaveAccessibleName("Regelsprache");
  await page.goto("#/settings/about");
  await expect(page.getByRole("heading", { name: "Über Cast Iron" })).toBeVisible();
  guard.allow(/500 \(Internal Server Error\)|status of 500/);
  await server.hook("content/manifest.json", "status", { status: 500 });
  await page.getByRole("button", { name: "Jetzt prüfen", exact: true }).click();
  await expect(page.getByTestId("update-status")).toContainText("Die Bibliothek konnte wegen eines Serverproblems nicht geprüft werden.");
  await server.unhook("content/manifest.json");

  await server.clearLog();
  await context.setOffline(true);
  await page.goto("#/settings");
  await page.reload();
  await expect(ui).toHaveValue("de");
  await expect(doc).toHaveAttribute("lang", "de");
  await expect(language(page)).toHaveValue("english");
  await expect(page.locator(".offline-mark")).toContainText("Alles hier funktioniert weiterhin.");
  await page.goto("#/entry/ref/rule/interface-language-missing-test-entry");
  await expect(page.getByRole("heading", { name: "Eintrag nicht verfügbar" })).toBeVisible();
  await expect(page.getByRole("alert")).toContainText("Dieser Eintrag ist nicht in deiner Bibliothek.");
  await expect(page.getByRole("link", { name: "Unter „Über Cast Iron“ nach Updates suchen" })).toBeVisible();
  await page.goto("#/settings");

  const viewport = page.viewportSize()!;
  for (const width of [390, 1280]) {
    await page.setViewportSize({ ...viewport, width });
    for (const scheme of ["light", "dark"] as const) {
      await page.emulateMedia({ colorScheme: scheme });
      await expect(ui).toHaveAccessibleName("Sprache der Oberfläche");
      expect(await doc.evaluate((root) => root.scrollWidth)).toBeLessThanOrEqual(width);
      if (browserName !== "webkit") {
        await page.screenshot({ path: testInfo.outputPath(`interface-language-${width}-${scheme}.png`) });
      }
    }
  }
  await page.setViewportSize(viewport);

  await picker(page).setInputFiles(pack("independent-ui", title, null, manifestBytes.toString()));
  await page.getByRole("button", { name: "Sprachpaket installieren", exact: true }).click();
  await expect(language(page)).toHaveValue("pack");
  await ui.selectOption("en");
  await expect(language(page)).toHaveAccessibleName("Rules language");
  await expect(language(page)).toHaveValue("pack");
  await expect(doc).toHaveAttribute("lang", "en");
  await page.goto(`#/entry/${spell.id}`);
  await expect(page.getByTestId("entry-title").locator('[lang="de"]')).toHaveText(title);
  await expect(page.getByTestId("entry-title").locator('[lang="en"]')).toHaveCount(0);
  await page.getByRole("button", { name: "Englisches Original", exact: true }).click();
  await expect(page.getByTestId("entry-title")).toHaveText(spell.title);
  await page.goto("#/settings");
  await page.reload();
  await expect(ui).toHaveValue("en");
  await expect(language(page)).toHaveValue("pack");
  expect((await server.requests()).filter((path) => path.startsWith("content/"))).toEqual([]);
  expect(errors).toEqual([]);
});

test("Interface language is available before installation and translates failures", async ({ page, server, guard }) => {
  guard.allow(/500 \(Internal Server Error\)|status of 500/);
  await server.hook("content/manifest.json", "status", { status: 500 });
  await page.goto("./");
  await expect(page.getByRole("heading", { name: "Install the rules library" })).toBeVisible();
  await expect(page.getByRole("alert")).toContainText("The server can’t send the library right now.");
  await page.getByRole("combobox", { name: "Interface language" }).selectOption("de");
  await expect(page.getByRole("heading", { name: "Regelbibliothek installieren" })).toBeVisible();
  await expect(page.getByRole("alert")).toContainText("Der Server kann die Bibliothek gerade nicht bereitstellen.");
  await page.reload();
  await expect(page.getByRole("combobox", { name: "Sprache der Oberfläche" })).toHaveValue("de");
  await server.unhook("content/manifest.json");
  await page.getByRole("button", { name: "Erneut prüfen" }).click();
  await expect(page.getByRole("button", { name: "Herunterladen" })).toBeVisible();
});

test("Translated entry text, previews and saved IDs work offline", async ({ page, context, server, browserName }, testInfo) => {
  test.setTimeout(180_000);
  const sample = process.env.GERMAN_READER_SAMPLE;
  test.skip(!sample, "Set GERMAN_READER_SAMPLE to the initial folder from scripts/german-reader-sample.py.");
  const burning = "ref/spell/burning-hands";
  const saves = "ref/rule/saving-throws";
  const heading = page.getByTestId("entry-title");
  const errors: string[] = [];
  page.on("pageerror", (error) => errors.push(error.message));

  await installLibrary(page);
  await waitControlled(page);
  await server.clearLog();
  await context.setOffline(true);
  await page.goto("#/settings");
  await picker(page).setInputFiles([
    "manifest.json", "entries-000000.json.gz", "titles.json", "lookup.json", "notices.json",
  ].map((name) => path.join(sample!, name)));
  await page.getByRole("button", { name: "Install language pack", exact: true }).click();
  await expect(language(page)).toHaveValue("pack");
  await page.goto("#/entry/ref/eq-reagent/alchemists-fire");
  const borrowed = page.locator(".rich").getByRole("link", { name: "Burning Hands", exact: true });
  await borrowed.hover();
  const tip = page.locator("#rule-link-preview");
  await expect(tip.locator("strong")).toContainText("Flammenfächer");
  await expect(tip.locator('#preview-text [lang="de"]')).toContainText("Aus den Fingerspitzen");
  await borrowed.click();
  await expect(page).toHaveURL(new RegExp(burning));
  await expect(heading.locator('[lang="de"]')).toHaveText("Flammenfächer");
  await expect(heading.locator('[lang="en"]')).toHaveCount(0);
  await expect(page.getByText("1 Standardaktion", { exact: true })).toHaveAttribute("lang", "de");
  await expect(page.locator(".stat-block .rule-language-fallback")).toHaveCount(1);
  await expect(page.locator(".stat-row .rule-language-fallback")).toHaveCSS("text-indent", "0px");
  await expect(page.locator(".stat-block").getByTitle("Englischer Regelwert").first()).toBeVisible();
  await expect(page.locator(".translated-fields")).toHaveCount(0);
  await expect(page.locator(".stat-block")).not.toContainText("1 standard action");
  await expect(page.getByText("Zeitaufwand", { exact: true })).toHaveCount(1);
  await expect(page.getByRole("button", { name: "Englisches Original" }).locator("svg")).toBeVisible();
  await expect(page.locator(".rich").getByText("Zeitaufwand", { exact: true })).toBeVisible();
  const link = page.getByRole("link", { name: "Reflexwurf", exact: true });
  await expect(link).toBeVisible();
  await expect(page.locator("article.entry > .rich > p[lang=de]").first()).toContainText("Aus den Fingerspitzen");
  // The preview dismisses on scroll, so settle the viewport before moving the pointer.
  await link.evaluate((node) => node.scrollIntoView({ block: "center" }));
  await afterRouteFrame(page);
  await page.mouse.move(0, 0);
  await link.hover();
  await expect(page.locator("#rule-link-preview")).toContainText("Englischer Originaltext");
  await link.click();
  await expect(page).toHaveURL(new RegExp(saves));
  await expect(page.getByTitle("Englischer Text · Keine Übersetzung verfügbar", { exact: true })).toBeVisible();
  await page.goBack();
  await expect(heading).toContainText("Flammenfächer");
  await page.getByRole("button", { name: "Englisches Original", exact: true }).click();
  await expect(heading).toHaveText("Burning Hands");
  await expect(page.locator(".stat-block")).toContainText("1 standard action");
  await expect(page.locator(".stat-block .rule-language-fallback")).toHaveCount(0);
  await expect(page.locator("article.entry > .rich > p").first()).toContainText("A cone of searing flame");
  await expect(link).toBeHidden();
  await page.getByRole("button", { name: "Übersetzung", exact: true }).click();
  await expect(link).toBeVisible();

  await page.locator(".bookmark-toggle").click();
  await expect(page.locator(".bookmark-toggle")).toHaveAttribute("aria-pressed", "true");
  await page.goto("#/entry/ref/spell/detect-magic");
  await expect(heading).toHaveText("Detect Magic");
  await expect(page.getByTitle("Englischer Text · Keine Übersetzung verfügbar", { exact: true })).toBeVisible();
  await page.goto("#/entry/ref/spell/light");
  await expect(heading.locator('[lang="de"]')).toHaveText("Lichtschein");
  await expect(page.getByTitle("Englische Regelwerte", { exact: true })).toBeVisible();
  await expect(page.getByTitle("Englischer Regeltext", { exact: true })).toBeVisible();

  await page.goto("#/entry/ref/feat/improved-initiative");
  await expect(heading.locator('[lang="de"]')).toHaveText("Schneller kampfbereit");
  const benefit = page.locator(".translated-fields dd");
  await expect(benefit).toBeHidden();
  await page.getByText("Übersetzte Regelwerte", { exact: true }).click();
  await expect(benefit).toBeVisible();
  await expect(benefit).toHaveText("Du erhältst +4 auf Initiativewürfe.");

  const drain = "ref/rule/ability-damage-drain";
  const drainInBook = `#/entry/${drain}?book=core-rulebook`;
  await page.setViewportSize({ width: 390, height: 844 });
  await page.goto(drainInBook);
  await expect(page.getByTitle("Englischer Name", { exact: true })).toBeVisible();
  await expect(page.locator("#h-sec-ability-drain")).toHaveText("Ability Drain");
  await expect(page.getByTitle("Englischer Abschnittstitel", { exact: true })).toBeVisible();
  const drainText = page.locator("article.entry > .rich > p[lang=de]");
  await expect(drainText).toContainText("Ein Attributsentzug");
  await expect(drainText.getByRole("link", { name: "Genesung" })).toHaveAttribute("href", "#/entry/ref/spell/restoration");
  await drainText.scrollIntoViewIfNeeded();
  await afterRouteFrame(page);
  const beforeContinue = await page.evaluate(() => scrollY);
  expect(beforeContinue).toBeGreaterThan(0);
  await page.goto("#/");
  await expect.poll(async () => {
    const points = (await storedMeta(page, "continue_points")) as { entry_id: string; place?: unknown }[] | undefined;
    return points?.find((point) => point.entry_id === drain)?.place;
  }).toBeTruthy();
  await page.locator(".home-continue").locator(`a[href="${drainInBook}"]`).click();
  await expect(drainText).toBeVisible();
  await expect.poll(async () => Math.abs(await page.evaluate(() => scrollY) - beforeContinue)).toBeLessThan(20);

  const actions = "ref/rule/actions-in-combat";
  await page.goto(`#/entry/${actions}`);
  await expect(page.locator('#h-sec-action-types [lang="de"]')).toHaveText("Handlungen im Kampf");
  await page.getByRole("button", { name: "Star a heading" }).click();
  await page.getByRole("combobox", { name: "Heading to star" }).selectOption("sec-action-types");
  const headingStar = page.locator(".heading-star").getByRole("button", { name: /Star .*Action Types/ });
  await headingStar.click();
  await expect(headingStar).toHaveAttribute("aria-pressed", "true");
  await page.goto("#/");
  const savedHeading = page.getByRole("region", { name: "Starred" }).getByRole("link", { name: /Handlungen im Kampf.*Action Types/ });
  await expect(savedHeading).toHaveAttribute("href", `#/entry/${actions}?a=sec-action-types`);
  await savedHeading.click();
  await expect(page).toHaveURL(/a=sec-action-types/);
  await expect(page.locator("#h-sec-action-types")).toHaveText("Handlungen im Kampf");

  await page.goto("#/entry/ref/spell/magic-missile");
  await expect(heading.locator('[lang="de"]')).toHaveText("Arkanes Geschoss");
  await expect(page.locator(".stat-block")).toContainText("Mittel (100 Fuß + 10 Fuß pro Zauberstufe)");
  await expect(page.locator(".stat-block")).not.toContainText("100 ft.");
  await expect(page.locator(".stat-under")).toContainText("Zauberresistenz");
  await expect(page.getByTitle("Englischer Regeltext", { exact: true })).toBeVisible();
  await page.goto("#/settings");
  await language(page).selectOption("english");
  await expect(page.getByText("English selected.", { exact: true })).toBeVisible();
  await page.goto(`#/entry/${burning}`);
  await expect(heading).toHaveText("Burning Hands");
  await expect(page.locator(".stat-block")).toContainText("1 standard action");
  await expect(page.locator(".stat-block .rule-language-fallback")).toHaveCount(0);
  await expect(page.locator(".bookmark-toggle")).toHaveAttribute("aria-pressed", "true");
  await page.goto("#/settings");
  await language(page).selectOption("pack");
  await expect(page.getByText("Language pack selected.", { exact: true })).toBeVisible();
  await page.goto("#/");
  const star = page.getByRole("region", { name: "Starred" }).getByRole("link", { name: /Flammenfächer.*Burning Hands/ });
  await expect(star).toHaveAttribute("href", `#/entry/${burning}`);
  await star.click();

  for (const width of [320, 390, 1280]) {
    await page.setViewportSize({ width, height: 844 });
    for (const colorScheme of ["light", "dark"] as const) {
      await page.emulateMedia({ colorScheme });
      await expect(heading).toContainText("Flammenfächer");
      expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(width);
      // Playwright's screenshot stylesheet trips WebKit's real CSP guard.
      if (browserName === "chromium") {
        await page.screenshot({ path: testInfo.outputPath(`reader-${width}-${colorScheme}.png`) });
      }
    }
  }

  await page.reload();
  await expect(heading).toContainText("Flammenfächer");
  await expect(page.locator(".bookmark-toggle")).toHaveAttribute("aria-pressed", "true");
  const dodge = loadCorpus().entries.get("ref/feat/dodge")!;
  const revisedDodge = loadCorpus().entries.get("ref/feat/dodge/teitr")!;
  const baseBook = dodge.source_ids[0];
  const revisionBook = revisedDodge.source_ids[0];
  await page.goto("#/");
  await waitHomeIdle(page);
  await writeMeta(page, "disabled_books", bookSources().filter((id) => id !== baseBook && id !== revisionBook));
  await page.reload();
  await waitHomeIdle(page);

  const dodgeRoute = `#/entry/${dodge.id}`;
  const translatedName = "Geprüfter Ausweichschritt";
  await page.goto(`#/search?q=${encodeURIComponent(translatedName)}&kind=feat`);
  await waitResults(page, translatedName);
  const result = page.locator(`.results a[href="${dodgeRoute}"]`);
  await expect(result.locator(".hit-title > [lang=de]")).toHaveText(translatedName);
  await expect(page.locator(`.results a[href="#/entry/${revisedDodge.id}"]`)).toHaveCount(0);
  await result.click();
  await expect(page).toHaveURL(new RegExp(`${dodgeRoute}$`));
  await expect(heading.locator('[lang="de"]')).toHaveText("Geprüfter Ausweichschritt");
  await expect(page.locator("article.entry > .rich > p[lang=de]")).toContainText("Aufmerksam weichst du Angriffen aus.");
  const original = page.locator(".rel-original");
  await original.getByText(/Originaltext/).click();
  await expect(original).toContainText("You gain a +1 dodge bonus");
  await expect(original.locator('[lang="de"]')).toHaveCount(0);
  await expect(page).toHaveURL(new RegExp(`#/entry/${dodge.id}$`));
  await page.locator(".bookmark-toggle").click();
  await expect(page.locator(".bookmark-toggle")).toHaveAttribute("aria-pressed", "true");

  await page.goto("#/");
  await waitHomeIdle(page);
  await expect(page.getByRole("region", { name: "Starred" }).getByRole("link", { name: /Geprüfter Ausweichschritt.*Dodge/ })).toHaveAttribute("href", dodgeRoute);
  await writeMeta(page, "disabled_books", bookSources().filter((id) => id !== baseBook));
  await page.reload();
  await waitHomeIdle(page);
  await page.goto(dodgeRoute);
  await expect(heading).toHaveText("Dodge");
  await expect(page.getByTitle("Englischer Text · Keine Übersetzung verfügbar", { exact: true })).toBeVisible();
  await expect(page.locator(".bookmark-toggle")).toHaveAttribute("aria-pressed", "true");
  await page.goto("#/");
  const baseStar = page.getByRole("region", { name: "Starred" }).getByRole("link", { name: "Dodge", exact: true });
  await expect(baseStar).toHaveAttribute("href", dodgeRoute);

  expect(errors).toEqual([]);
  expect((await server.requests()).filter((name) => name !== "sw.js")).toEqual([]);
});

test("Mixed prose keeps creature statistics intact offline", async ({ page, context, server }) => {
  const creature = loadCorpus().entries.get("ref/monster/aatheriexa")!;
  const route = `#/entry/${creature.id}`;
  const intro = page.getByText("Ein schwebendes Augenknäuel.");
  const original = page.getByText(/A tangle of thin, tentacle-like eyestalks/);
  const stats = page.locator(".stat-block");
  await installLibrary(page);
  await waitControlled(page);
  await page.goto(route);
  await expect(original).toBeVisible();
  await expect(stats.first()).toBeVisible();
  const count = await stats.count();
  await page.goto("#/settings");
  await context.setOffline(true);
  await server.refuse(true);
  await picker(page).setInputFiles(pack("mixed", "Augenprobe", null, manifestBytes.toString(), null, creature));
  await page.getByRole("button", { name: "Install language pack", exact: true }).click();
  await expect(language(page)).toHaveValue("pack");
  await page.goto(route);
  await expect(intro).toBeVisible();
  await expect(original).toHaveCount(0);
  await expect(stats).toHaveCount(count);
  await expect(stats.first()).toBeVisible();
  await page.getByRole("button", { name: /Englisches Original/ }).click();
  await expect(original).toBeVisible();
  await expect(intro).toHaveCount(0);
  await expect(stats).toHaveCount(count);
});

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

  const initialViewport = page.viewportSize()!;
  await page.setViewportSize({ width: 320, height: 844 });
  await page.goto(`#/entry/${spell.id}`);
  await expect(page.getByTestId("entry-title").locator('[lang="de"]')).toHaveText(title);
  expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(320);
  await page.goto(`#/entry/${stale.id}`);
  await expect(page.getByTestId("entry-title")).toHaveText(stale.title);
  await expect(page.getByTitle("Englischer Text · Keine Übersetzung verfügbar", { exact: true })).toBeVisible();
  await page.setViewportSize(initialViewport);
  const feat = "#/entry/ref/feat/artful-dodge";
  const creature = "#/entry/ref/monster/akhlut";
  const notes = page.locator(".stat-block");
  await page.goto(feat);
  await expect(page.getByRole("heading", { name: "Vorteil", exact: true })).toBeVisible();
  await expect(page.getByText("Voraussetzungen:", { exact: true })).toHaveAttribute("title", "Prerequisites:");
  await page.goto(creature);
  const armor = notes.getByRole("button", { name: "RK", exact: true });
  await expect(armor).toBeVisible();
  await expect(armor.getByTitle("AC", { exact: true })).toBeVisible();
  await expect(notes.locator(".term-note:popover-open")).toHaveCount(0);
  await armor.press("Enter");
  await expect(notes.locator(".term-note:popover-open").getByRole("link", { name: "Touch and flat-footed" })).toBeVisible();
  await page.goto("#/settings");

  await page.reload();
  await expect(language(page)).toHaveValue("pack");
  const installedNotices = page.getByText("Source and notices", { exact: true });
  await installedNotices.click();
  await language(page).focus();
  await language(page).selectOption("english");
  await expect(page.getByText("English selected.", { exact: true })).toBeVisible();
  await expect(language(page)).toBeFocused();
  await expect(page.getByText(notice)).toBeVisible();
  await page.goto(feat);
  await expect(page.getByRole("heading", { name: "Benefit", exact: true })).toBeVisible();
  await expect(page.getByText("Prerequisites:", { exact: true })).toBeVisible();
  await page.goto(creature);
  await expect(notes.getByRole("button", { name: "AC", exact: true })).toBeVisible();
  await page.goto("#/settings");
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
  await page.getByRole("button", { name: /^(?:Update language pack|Sprachpaket aktualisieren)$/ }).click();
  await expect(alert(page)).toContainText("Couldn’t save rules language:");
  await expect(page.getByText(/Deutsch · revision fixture-1/)).toBeVisible();
  await page.reload();
  await expect(language(page)).toHaveValue("pack");
  await expect(page.getByText(/Deutsch · revision fixture-1/)).toBeVisible();

  // Interrupt the replacement after queuing the write, before the transaction commits.
  await picker(page).setInputFiles(second);
  await expect(preview(page)).toContainText("fixture-2");
  await page.evaluate(() => {
    const put = IDBObjectStore.prototype.put;
    IDBObjectStore.prototype.put = function (value: unknown, key?: IDBValidKey) {
      const request = put.call(this, value, key);
      if (key === "rules_language") {
        IDBObjectStore.prototype.put = put;
        this.transaction.abort();
      }
      return request;
    };
  });
  await page.getByRole("button", { name: /^(?:Update language pack|Sprachpaket aktualisieren)$/ }).click();
  await expect(alert(page)).toContainText("Couldn’t save rules language:");
  await page.reload();
  await expect(language(page)).toHaveValue("pack");
  await expect(page.getByText(/Deutsch · revision fixture-1/)).toBeVisible();

  await picker(page).setInputFiles(second);
  await page.getByRole("button", { name: /^(?:Update language pack|Sprachpaket aktualisieren)$/ }).click();
  await expect(page.getByText("Language pack updated.", { exact: true })).toBeVisible();
  await page.reload();
  await expect(page.getByText(/Deutsch · revision fixture-2/)).toBeVisible();
  await page.getByRole("button", { name: /^(?:Remove language pack|Sprachpaket entfernen)$/ }).click();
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

test("Provisional preview is opt-in, stays offline and resets on pack replacement", async ({ page, context, server, browserName }, testInfo) => {
  test.setTimeout(180_000);
  await server.hook("content/manifest.json", "rewrite", {
    from: '"schema_version":', to: '"schema_version": ',
  });
  await installLibrary(page);
  await waitControlled(page);
  await server.clearLog();
  await context.setOffline(true);

  const localized = title;
  const replacement = "Zweite Prüfflammenhand";
  const burning = "#/entry/ref/spell/burning-hands";
  const actions = "#/entry/ref/rule/actions-in-combat";
  const heading = page.getByTestId("entry-title");
  const toggle = page.getByRole("button", { name: /^(?:Preview provisional translations|Vorläufige Übersetzungen anzeigen)$/ });
  const choose = (revision: string, label: string, fail: "provisional-lookup" | null = null) =>
    picker(page).setInputFiles(pack(revision, title, fail, servedManifest, label));
  const search = (name: string) => page.goto(`#/search?q=${encodeURIComponent(name)}&kind=spell`);
  // The reviewed Fireball ID sorts after the provisional Burning Hands ID.
  const result = page.locator(`.results a[href="${burning}"]`);
  const reviewedResult = page.locator(`.results a[href="#/entry/${spell.id}"]`);
  const settings = async () => { await page.goto("#/settings"); await expect(language(page)).toHaveValue("pack"); };
  const viewport = page.viewportSize()!;
  const expectNarrowPreview = async (label: "On" | "Off") => {
    const badge = toggle.locator(".rules-language-preview-state");
    for (const width of [320, 390]) {
      await page.setViewportSize({ ...viewport, width });
      await expect(badge).toHaveText(label);
      expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(width);
      const layout = await badge.evaluate((node) => {
        const text = document.createRange();
        text.selectNodeContents(node);
        const button = node.closest("button")!.getBoundingClientRect();
        const container = node.closest(".rules-language-preview")!.getBoundingClientRect();
        const fits = button.left >= container.left - 0.5 && button.right <= container.right + 0.5;
        return { lines: text.getClientRects().length, fits };
      });
      expect(layout, `${label} at ${width}px`).toEqual({ lines: 1, fits: true });
    }
    await page.setViewportSize(viewport);
  };

  await page.goto("#/settings");
  await expect(page.getByRole("combobox", { name: "Rules language", exact: true })).toHaveValue("english");
  await choose("provisional-1", localized);
  await expect(preview(page)).toContainText("2 entries available for provisional preview.");
  await page.getByRole("button", { name: "Install language pack", exact: true }).click();
  await expect(toggle).toHaveAttribute("aria-pressed", "false");
  await expect(page.getByRole("combobox", { name: "Rules language", exact: true })).toHaveValue("pack");
  await expect(language(page).getByRole("option", { name: "English", exact: true })).toBeAttached();
  await expectNarrowPreview("Off");
  await page.goto(burning);
  await expect(heading).toHaveText("Burning Hands");
  await expect(page.locator(".stat-block").getByText("15 Fuß", { exact: true })).toBeVisible();
  await expect(page.getByTitle("Englischer Text · Keine Übersetzung verfügbar", { exact: true })).toBeVisible();
  await search(localized);
  await waitResults(page, localized);
  await expect(reviewedResult).toHaveCount(1);
  await expect(result).toHaveCount(0);

  await settings();
  await toggle.click();
  await expect(toggle).toHaveAttribute("aria-pressed", "true");
  await expectNarrowPreview("On");
  await page.reload();
  await expect(toggle).toHaveAttribute("aria-pressed", "true");
  await search(localized);
  await waitResults(page, localized);
  await expect(reviewedResult).toHaveCount(1);
  await expect(reviewedResult).not.toContainText("Vorläufige Übersetzung");
  await expect(result).toHaveCount(1);
  await expect(result).toContainText("Vorläufige Übersetzung");
  await result.click();
  await expect(heading.locator('[lang="de"]')).toHaveText(localized);
  await expect(heading.locator('[lang="en"]')).toHaveCount(0);
  await expect(page.locator("article.entry .rule-language-provisional")).toHaveCount(1);
  const stats = page.locator(".stat-block");
  await expect(stats.getByText("Hervorrufung [Feuer]", { exact: true })).toHaveAttribute("lang", "de");
  await expect(stats.getByText(/Hexenmeister, Hexe, Magier/)).toBeVisible();
  await expect(stats.getByText("1 Standardaktion", { exact: true })).toHaveCount(1);
  await expect(stats.getByText("15 Fuß", { exact: true })).toHaveAttribute("title", "15 ft.");
  await expect(stats.getByText("Augenblicklich", { exact: true })).toBeVisible();
  await expect(stats.getByText("Reflex, halbiert", { exact: true })).toBeVisible();
  await expect(stats.getByText("Ja, Zauberresistenz gilt.", { exact: true })).toHaveCount(1);
  await expect(stats.getByText("Ja", { exact: true })).toHaveCount(0);
  await expect(stats.getByTitle("Englischer Regelwert", { exact: true })).toHaveCount(1);
  const casting = page.locator(".stat-block").getByText("Zeitaufwand", { exact: true });
  await expect(casting).toHaveCount(1);
  await expect(casting).toHaveAttribute("title", "Casting time");
  await expect(casting).toHaveAttribute("lang", "de");
  await expect(page.getByRole("button", { name: "Englisches Original", exact: true })).toHaveAttribute("title", "Englisches Original");
  for (const width of [390, 1280]) {
    await page.setViewportSize({ width, height: 844 });
    expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(width);
    if (browserName === "chromium") {
      for (const colorScheme of ["light", "dark"] as const) {
        await page.emulateMedia({ colorScheme });
        await page.screenshot({ path: testInfo.outputPath(`localized-reader-${width}-${colorScheme}.png`) });
      }
    }
  }
  await page.setViewportSize(viewport);
  await expect(page.locator("article.entry > .rich > p[lang=de]")).toHaveText("Eine feurige Probe leuchtet kurz.");
  await page.getByRole("button", { name: "Englisches Original", exact: true }).click();
  await expect(heading).toHaveText("Burning Hands");
  await expect(page.locator("article.entry .rule-language-provisional")).toHaveCount(0);
  await expect(stats.getByText("15 ft.", { exact: true })).toBeVisible();
  await expect(stats.getByText("15 Fuß", { exact: true })).toHaveCount(0);
  await expect(page.locator(".stat-block").getByText("Casting time", { exact: true })).toBeVisible();
  await page.getByRole("button", { name: "Übersetzung", exact: true }).click();
  await page.locator(".bookmark-toggle").click();
  await expect(page.locator(".bookmark-toggle")).toHaveAttribute("aria-pressed", "true");
  await page.goto("#/");
  const saved = page.getByRole("region", { name: "Starred" }).locator(`a[href="${burning}"]`);
  await expect(saved.locator('[lang="de"]')).toHaveText(localized);
  await page.goto(actions);
  await expect(page.locator('#h-sec-action-types [lang="de"]')).toHaveText("Arten von Übungsschritten");
  await page.goto(`#/entry/${draft.id}`);
  await expect(heading).toHaveText(draft.title);
  await page.goto(`#/entry/${stale.id}`);
  await expect(heading).toHaveText(stale.title);
  await page.goto("#/entry/ref/eq-reagent/alchemists-fire");
  const link = page.locator(".rich").getByRole("link", { name: "Burning Hands", exact: true });
  await link.hover();
  await expect(page.locator("#rule-link-preview")).toContainText(localized);
  await expect(page.locator("#rule-link-preview")).toContainText("Vorläufige Übersetzung");

  await settings();
  await toggle.click();
  await expect(toggle).toHaveAttribute("aria-pressed", "false");
  await page.goto(`#/entry/${spell.id}`);
  await expect(heading.locator('[lang="de"]')).toHaveText(title);
  await page.goto(burning);
  await expect(heading).toHaveText("Burning Hands");

  await settings();
  await toggle.click();
  await expect(toggle).toHaveAttribute("aria-pressed", "true");
  await language(page).selectOption("english");
  await expect(toggle).toBeDisabled();
  await search(localized);
  await waitResults(page, localized);
  await expect(result).toHaveCount(0);
  await page.goto("#/settings");
  await language(page).selectOption("pack");
  await expect(toggle).toHaveAttribute("aria-pressed", "true");

  await choose("corrupt", replacement, "provisional-lookup");
  await expect(alert(page)).toContainText("do not match eligible records");
  await expect(toggle).toHaveAttribute("aria-pressed", "true");
  await choose("provisional-2", replacement);
  await expect(preview(page)).toContainText("provisional-2");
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
  const update = page.getByRole("button", { name: /^(?:Update language pack|Sprachpaket aktualisieren)$/, exact: true });
  await update.click();
  await expect(alert(page)).toContainText("Couldn’t save rules language:");
  await page.reload();
  await expect(toggle).toHaveAttribute("aria-pressed", "true");
  await page.goto(burning);
  await expect(heading.locator('[lang="de"]')).toHaveText(localized);
  await settings();
  await choose("provisional-2", replacement);
  await update.click();
  await expect(page.getByText("Language pack updated.", { exact: true })).toBeVisible();
  await expect(toggle).toHaveAttribute("aria-pressed", "false");
  await page.goto(burning);
  await expect(heading).toHaveText("Burning Hands");
  await settings();
  await toggle.click();
  await expect(toggle).toHaveAttribute("aria-pressed", "true");
  await page.goto(burning);
  await expect(heading.locator('[lang="de"]')).toHaveText(replacement);
  await settings();
  await page.getByRole("button", { name: /^(?:Remove language pack|Sprachpaket entfernen)$/, exact: true }).click();
  await expect(toggle).toHaveCount(0);
  await page.reload();
  await expect(language(page)).toHaveValue("english");
  await page.goto(burning);
  await expect(heading).toHaveText("Burning Hands");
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
  await server.clearLog();
  await page.goto("#/settings/about");
  await page.getByRole("button", { name: "Check now", exact: true }).click();
  await expect(page.getByTestId("update-status")).toHaveText("Up to date today");
  expect((await server.requests()).filter((name) => name !== "sw.js")).toEqual(["content/manifest.json"]);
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
  const refresh = page.getByRole("button", { name: /^(?:Refresh English library details|Daten der englischen Bibliothek aktualisieren)$/ });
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

  await staleTab.getByRole("button", { name: /^(?:Update language pack|Sprachpaket aktualisieren)$/ }).click();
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
