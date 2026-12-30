import fs from "node:fs";
import path from "node:path";
import { test, installedTest, expect, GENERATED, loadCorpus, loadBacklinks, type Page } from "./fixtures";
import { aliasOf, bodyLinks, buildLibraryWithoutBacklinks, count, installLibrary, openSearchFilter, searchKind, searchStrip, storedMeta, waitControlled, waitReady, writeMeta } from "./helpers";

const corpus = loadCorpus();
const backlinks = loadBacklinks();

/**
 * A source entry whose body links to a target, where the compiler kept a reverse row.
 * Prefer a target with a short list: a long kind has no name on the page.
 */
function choosePair() {
  const candidates = [...backlinks.entries()].filter(
    ([target, sources]) => corpus.entries.has(target) && sources.length > 0 && sources.length <= 3,
  );
  const pools = candidates.length > 0 ? [candidates, [...backlinks.entries()]] : [[...backlinks.entries()]];
  for (const pool of pools) {
    for (const [targetId, sources] of pool) {
      const target = corpus.entries.get(targetId);
      if (!target) continue;
      for (const row of sources) {
        const source = corpus.entries.get(row.source);
        if (!source || source.id === targetId) continue;
        if ((source.relations ?? []).some((relation) => relation.target === targetId)) continue;
        const link = bodyLinks(source.body).find(
          (candidate) => candidate.target === targetId && candidate.text.trim().length > 0,
        );
        if (link) return { target, source, link };
      }
    }
  }
  return undefined;
}

const CRAFT = "ref/feat/craft-wondrous-item";
const LISTED = 12;

// The optional printing index distinguishes unrelated entries even if their titles match.
// Entries outside the index still fold by title within each kind.
const printings = path.join(GENERATED, corpus.version, "printings.json");
const families = new Map<string, number>();
if (fs.existsSync(printings)) {
  for (const [entry, family] of JSON.parse(fs.readFileSync(printings, "utf8"))) {
    families.set(corpus.catalog.entries[entry].id, family);
  }
}
const resultKey = (entry: { id: string; title: string }) =>
  families.get(entry.id) ?? entry.title.trim().replace(/\s+/g, " ").toLowerCase();

/** The distinct search results of each kind that refer to the target, in active books. */
async function mentionsOf(page: Page, target: string) {
  const off = new Set<string>((await storedMeta(page, "disabled_books")) ?? []);
  const kinds = new Map<string, Set<string | number>>();
  for (const { source } of backlinks.get(target) ?? []) {
    const entry = corpus.entries.get(source)!;
    if (entry.source_ids.every((book) => off.has(book))) continue;
    const titles = kinds.get(entry.kind) ?? new Set<string | number>();
    titles.add(resultKey(entry));
    kinds.set(entry.kind, titles);
  }
  return kinds;
}

const sum = (kinds: Map<string, Set<string | number>>) => [...kinds.values()].reduce((n, titles) => n + titles.size, 0);

const number = (text: string | null) => Number(/[\d,]+/.exec(text ?? "")?.[0].replace(/,/g, "") ?? "0");

/** The number of rows that the count line states: `2,625 results`. */
async function results(page: Page) {
  const line = page.locator(".result-count");
  // The button beside the number adds its own words: `231 resultsHide inactive books`.
  await expect(line).toHaveText(/^(No|[\d,]+) result/);
  const text = (await line.textContent())!;
  return text.startsWith("No results") ? 0 : number(text);
}

/** The entry whose references are searched, as the button that ends the limit names it. */
const limit = (page: Page) => page.locator(".search-limit");
const current = (page: Page) => searchStrip(page).locator('[aria-current="true"] > span:first-child');

async function openPanel(page: Page, id: string) {
  const panel = page.locator(`#${id}`);
  await expect(panel).toBeVisible();
  if (!(await panel.evaluate((el) => (el as HTMLDetailsElement).open))) {
    await panel.locator("> summary").click();
  }
  await expect(panel).toHaveJSProperty("open", true);
  return panel;
}

async function resultIds(page: Page) {
  await expect(page.locator(".results .hit-link").first()).toBeVisible();
  return page.locator(".results .hit-link").evaluateAll((links) =>
    links.map((link) => decodeURIComponent(link.getAttribute("href")!.replace("#/entry/", "").split("?")[0])),
  );
}

installedTest("Mentioned in opens only the counted printings offline and keeps the open choices on Back", async ({ page, context }) => {
  await page.setViewportSize({ width: 390, height: 844 });
  await installLibrary(page);
  await waitControlled(page);
  await context.setOffline(true);
  for (const [id, title, others] of [
    ["ref/eq-weapon/bill", "Weapons", ["Weapon Groups"]],
    ["ref/eq-armor/hide", "Armor", ["Random Masterwork Armor and Weapons"]],
  ] as const) {
    const rules = backlinks.get(id)!.map(({ source }) => corpus.entries.get(source)!).filter(entry => entry.kind === "rule");
    const matches = rules.filter(entry => entry.title === title);
    expect(matches).toHaveLength(2);
    expect(rules.map(entry => entry.title)).toEqual(expect.arrayContaining([...others]));

    const address = `#/entry/${id}`;
    await page.goto(address);
    const panel = page.locator("#entry-backlinks");
    await panel.locator("> summary").click();
    const list = panel.getByRole("list", { name: "Rules", exact: true });
    for (const other of others) await expect(list.getByRole("link", { name: other, exact: true })).toBeVisible();
    const choices = list.locator("details").filter({ hasText: `${title} (2)` });
    await choices.locator("summary").click();
    await expect(choices.getByRole("link")).toHaveCount(matches.length);
    for (const entry of matches) {
      const href = `#/entry/${entry.id}`;
      const book = corpus.catalog.sources.find(source => source.id === entry.source_ids[0])!.title;
      const link = choices.locator(`a[href="${href}"]`);
      await expect(link).toHaveText(book);
      await link.evaluate(el => el.scrollIntoView({ block: "center" }));
      const offset = () => page.evaluate(() => Math.round(scrollY));
      const left = await offset();
      await link.click();
      await expect(page.getByTestId("entry-title")).toHaveText(title);
      expect(new URL(page.url()).hash).toBe(href);
      await page.goBack();
      await expect.poll(() => new URL(page.url()).hash).toBe(address);
      await expect(link).toBeInViewport();
      await expect.poll(offset).toBe(left);
    }

    // A typed query among these references still matches other titles and body text.
    await page.goto(`#/search?q=${title}&kind=rule&mentions=${id}`);
    await expect.poll(() => results(page)).toBe(1 + others.length);
  }

  await writeMeta(page, "disabled_books", ["ultimate-equipment"]);
  await page.reload();
  await waitReady(page);
  const bill = "ref/eq-weapon/bill";
  const only = backlinks.get(bill)!.map(({ source }) => corpus.entries.get(source)!)
    .find(entry => entry.title === "Weapons" && entry.source_ids.includes("advanced-players-guide"))!;
  await page.goto(`#/entry/${bill}`);
  const panel = page.locator("#entry-backlinks");
  await panel.locator("> summary").click();
  await expect(panel.getByRole("link", { name: "Weapons", exact: true })).toHaveAttribute("href", `#/entry/${only.id}`);
  await expect(panel.locator("details")).toHaveCount(0);
});

installedTest("Refers to distinguishes entries from the same book and keeps a single heading link", async ({ page, context }) => {
  const id = "ref/arc-fighter/polearm-master";
  const targets = new Set(bodyLinks(corpus.entries.get(id)!.body).map(link => link.target));
  const trip = [...targets].map(target => corpus.entries.get(target)!).filter(entry => entry.title === "Trip");
  expect(trip).toHaveLength(2);
  expect(trip[0].source_ids).toEqual(trip[1].source_ids);
  await page.setViewportSize({ width: 390, height: 844 });
  await installLibrary(page);
  await waitControlled(page);
  await context.setOffline(true);
  await page.goto(`#/entry/${id}`);
  const panel = page.locator("#entry-references");
  await panel.locator("> summary").click();
  const choices = panel.locator("details").filter({ hasText: "Trip (2)" });
  await choices.locator("summary").press("Enter");
  const links = choices.getByRole("link");
  await expect(links).toHaveCount(2);
  expect(new Set(await links.allTextContents()).size).toBe(2);
  for (const entry of trip) await expect(choices.locator(`a[href="#/entry/${entry.id}"]`)).toBeVisible();
  await links.first().press("Enter");
  await expect(page.getByTestId("entry-title")).toHaveText("Trip");
  await page.goBack();
  await expect(links.first()).toBeVisible();

  const bow = "ref/eq-weapon/longbow";
  const target = "ref/ability/weapon-groups";
  const anchor = backlinks.get(target)!.find(row => row.source === bow)!.anchor;
  expect(anchor).toBeTruthy();
  await page.goto(`#/entry/${bow}`);
  await panel.locator("> summary").click();
  await expect(panel.getByRole("link", { name: "Weapon Groups", exact: true }))
    .toHaveAttribute("href", `#/entry/${target}?a=${anchor}`);
});

installedTest("Mentioned in names a short kind in a line and opens a long kind as a search of those entries", async ({ page }) => {
  await installLibrary(page);
  await page.goto(`#/entry/${CRAFT}`);
  const panel = page.locator("#entry-backlinks");
  await expect(panel).toBeVisible();
  await expect(panel).toHaveJSProperty("open", false);
  const kinds = await mentionsOf(page, CRAFT);
  const all = sum(kinds);
  expect(number(await panel.locator("> summary .rel-count").textContent())).toBe(all);
  await panel.locator("> summary").click();
  await expect(panel).toHaveJSProperty("open", true);

  // Each short kind is a line with every name as a link, A to Z.
  const short = [...kinds].filter(([, titles]) => titles.size <= LISTED);
  await expect(panel.locator(".ref-line")).toHaveCount(short.length);
  const feats = panel.getByRole("list", { name: "Feats" }).getByRole("link");
  await expect(feats).toHaveText(["Craft Poppet", "Demon Grafter", "Disassemble Magic Item", "Master Craftsman"]);
  await expect(feats.first()).toHaveAttribute("href", /^#\/entry\/ref\//);
  // Each long kind is one link with its count, the longest first, and holds no names.
  const counts = [...kinds.values()].map((titles) => titles.size).filter((n) => n > LISTED).sort((x, y) => y - x);
  const long = panel.locator("a.ref-more");
  expect((await long.locator(".rel-count").allTextContents()).map(number)).toEqual(counts);

  // Away from its panel, the name of the link still says what it opens.
  await expect(long.first()).toHaveAccessibleName(`Items ${count(kinds.get("item")!.size)}, search the entries that mention this one`);

  await long.filter({ hasText: /^Items/ }).click();
  await expect(page).toHaveURL(/#\/search\?kind=item&mentions=ref\/feat\/craft-wondrous-item$/);
  await expect(limit(page)).toHaveText("Mentions Craft Wondrous Item");
  await expect(current(page)).toHaveText("Items");
  await expect.poll(() => results(page)).toBe(kinds.get("item")!.size);
  const field = page.getByRole("searchbox", { name: "Search the rules" });
  await expect(field).toHaveAttribute("placeholder", "Search these items");

  // Typed text, and a corrected spelling, stay among those items.
  await field.fill("slipers");
  const fixed = page.getByTestId("did-you-mean").getByRole("link");
  await expect(fixed).toHaveAttribute("href", /q=slippers&kind=item&mentions=/);
  await fixed.click();
  await expect(page.locator(".results-region")).toHaveAttribute("data-query", "slippers");
  await expect(page.locator(".results .hit").first()).toBeVisible();
  const allowed = new Set((backlinks.get(CRAFT) ?? []).map((row) => row.source));
  const found = await page.locator(".results .hit-link").evaluateAll((links) =>
    links.map((link) => decodeURIComponent(link.getAttribute("href")!.replace("#/entry/", "").split("?")[0])));
  expect(found.length).toBeGreaterThan(1);
  expect(found.filter((id) => !allowed.has(id))).toEqual([]);
  await expect(page.getByTestId("book-sections")).toHaveCount(0);

  // A search among the references is not kept as a recent search.
  await field.press("Enter");
  await page.waitForTimeout(300);
  expect(JSON.stringify((await storedMeta(page, "recent_searches")) ?? [])).not.toContain("slippers");

  // Each limit is removed alone. Without the kind, every kind counts.
  await field.fill("");
  await expect(page.locator(".results-region")).toHaveAttribute("data-query", "");
  await searchKind(page, "All").click();
  await expect(limit(page)).toHaveText("Mentions Craft Wondrous Item");
  await expect.poll(() => results(page)).toBe(all);
  await page.goto("#/search?kind=spell&mentions=ref/feat/craft-wondrous-item");
  await expect(page.locator(".result-count")).toContainText("No results");
  await page.getByRole("button", { name: "Remove limit: Mentions Craft Wondrous Item" }).click();
  await expect(page).toHaveURL(/#\/search\?kind=spell$/);
  await expect.poll(() => results(page)).toBeGreaterThan(1000);
});

installedTest("Refers to opens a long kind as a search, and Back returns to the row that was left", async ({ page }) => {
  // The page scrolls here. On a wide screen the lists are a panel with a scroll of its own.
  await page.setViewportSize({ width: 390, height: 844 });
  await installLibrary(page);
  await page.goto("#/entry/ref/ability/domains");
  const panel = page.locator("#entry-references");
  await expect(panel).toBeAttached();
  await expect(panel).toHaveJSProperty("open", false);
  await panel.locator("> summary").click();
  const row = panel.locator("a.ref-more").filter({ hasText: /^Deities/ });
  const count = number(await row.textContent());
  expect(count).toBeGreaterThan(400);
  await row.evaluate((el) => el.scrollIntoView({ block: "center" }));
  await page.evaluate(() => new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done))));
  const offset = () => page.evaluate(() => Math.round(window.scrollY));
  const left = await offset();
  await row.click();
  await expect(limit(page)).toHaveText("Mentioned in Domains");
  await expect(searchStrip(page).getByRole("button")).toHaveAccessibleName(`Kind Deities ${count.toLocaleString("en-US")}`);
  await expect.poll(() => results(page)).toBe(count);
  await page.goBack();
  await expect(panel).toHaveJSProperty("open", true);
  await expect.poll(offset).toBe(left);
  await expect(row).toBeInViewport();
});

installedTest("The count on the entry is the count of the results while some books are off", async ({ page }) => {
  await installLibrary(page);
  // Off: every second book, so that entries of one, both and no active book are in the lists.
  const off = corpus.catalog.sources.map((source: any) => source.id).filter((_: string, at: number) => at % 2 === 0);
  await writeMeta(page, "disabled_books", off);
  await page.reload();
  await waitReady(page);
  for (const id of ["ref/umr/spell-like-abilities", "ref/feat/power-attack", CRAFT]) {
    await page.goto(`#/entry/${id}`);
    const panel = page.locator("#entry-backlinks");
    const total = number(await panel.locator("> summary .rel-count").textContent());
    const rows = await panel.locator("a.ref-more").evaluateAll((links) =>
      links.map((link) => ({ href: link.getAttribute("href")!, count: link.querySelector(".rel-count")!.textContent })));
    // A single chooser may contain several results, or several printings of just one.
    const lines = await panel.locator(".ref-line:not(:has([id$=-sections]))").evaluateAll(lines =>
      lines.map(line => [...line.querySelectorAll("a")].map(link => link.hash.slice("#/entry/".length).split("?")[0])));
    const inline = lines.reduce((n, ids) => n + new Set(ids.map(id => resultKey(corpus.entries.get(id)!))).size, 0);
    expect(total, id).toBe(rows.reduce((n, row) => n + number(row.count), inline));
    expect(total, id).toBe(sum(await mentionsOf(page, id)));
    await page.goto(`#/search?mentions=${id}`);
    await expect.poll(() => results(page), id).toBe(total);
    for (const row of rows.slice(0, 2)) {
      await page.goto(row.href);
      await expect.poll(() => results(page), row.href).toBe(number(row.count));
    }
    // The hidden matches are references too, and the button adds them to the list.
    const more = page.locator("#inactive-matches");
    const hidden = number(await more.textContent());
    expect(hidden).toBeGreaterThan(0);
    const before = await results(page);
    await more.click();
    await expect.poll(() => results(page)).toBe(before + hidden);
  }
});

installedTest("Mentioned in keeps only sections from active books", async ({ page }) => {
  await installLibrary(page);
  await writeMeta(page, "disabled_books", []);
  await page.reload();
  await waitReady(page);

  // All books: Life contributes Combat Healer to Battle, Core Rulebook contributes Fast Movement
  // to Barbarian, and Weapon Groups keeps several active headings at once.
  await page.goto("#/entry/ref/mystery/battle");
  let panel = await openPanel(page, "entry-backlinks");
  await expect(panel.locator('a[href="#/entry/ref/mystery/battle?a=combat-healer"]')).toHaveCount(1);
  await page.goto("#/entry/ref/class/barbarian");
  panel = await openPanel(page, "entry-backlinks");
  const sections = panel.locator(".ref-line:has(#entry-backlinks-sections)");
  await expect(sections).toContainText("Fast Movement");
  await page.goto("#/entry/ref/ability/weapon-groups");
  panel = await openPanel(page, "entry-backlinks");
  await expect(panel.locator('a[href="#/entry/ref/ability/weapon-groups?a=sec-axes"]')).toHaveCount(1);
  await expect(panel.locator('a[href="#/entry/ref/ability/weapon-groups?a=sec-bows"]')).toHaveCount(1);

  // Advanced Player's Guide off: Battle keeps active sources but loses Life's heading; Life
  // keeps active sources and has no headings of its own.
  await writeMeta(page, "disabled_books", ["advanced-players-guide"]);
  await page.reload();
  await waitReady(page);
  await page.goto("#/entry/ref/mystery/battle");
  panel = await openPanel(page, "entry-backlinks");
  await expect(panel.locator(".ref-line, a.ref-more").first()).toBeVisible();
  await expect(panel.locator('a[href="#/entry/ref/mystery/battle?a=combat-healer"]')).toHaveCount(0);
  await expect(panel.locator("#entry-backlinks-sections")).toHaveCount(0);
  await page.goto("#/entry/ref/mystery/life");
  panel = await openPanel(page, "entry-backlinks");
  await expect(panel.locator(".ref-line, a.ref-more").first()).toBeVisible();
  await expect(panel.locator("#entry-backlinks-sections")).toHaveCount(0);

  // Other books can still link to these classes. Only the sections they cite should remain.
  await writeMeta(page, "disabled_books", ["core-rulebook"]);
  await page.reload();
  await waitReady(page);
  for (const id of ["ref/class/barbarian", "ref/class/ranger"]) {
    await page.goto(`#/entry/${id}`);
    const mentions = await openPanel(page, "entry-backlinks");
    await expect(mentions.locator(".ref-line, a.ref-more").first()).toBeVisible();
    const anchors = new Set<string>();
    for (const { source, anchor } of backlinks.get(id)!) {
      const books = corpus.entries.get(source)!.source_ids;
      if (anchor && books.some(book => book !== "core-rulebook")) anchors.add(anchor);
    }
    const headings = mentions.locator('ul[aria-labelledby="entry-backlinks-sections"] a');
    await expect(headings).toHaveCount(anchors.size);
    for (const anchor of anchors) {
      await expect(mentions.locator(`a[href="#/entry/${id}?a=${anchor}"]`)).toHaveCount(1);
    }
    await expect(mentions.locator("#entry-backlinks-sections")).toHaveCount(anchors.size ? 1 : 0);
  }
});

installedTest("Mentioned in follows revised feat text and restores the original when the book is off", async ({ page }) => {
  await installLibrary(page);
  await writeMeta(page, "disabled_books", []);
  await page.reload();
  await waitReady(page);

  // The revised feat's forward panel lists its effective links; the original disclosure still
  // holds the old Weapon Focus link.
  await page.goto("#/entry/ref/feat/point-blank-master");
  let refs = await openPanel(page, "entry-references");
  await expect(refs.locator('a[href="#/entry/ref/ability/weapon-groups"]')).toHaveCount(1);
  await expect(refs.locator('a[href="#/entry/ref/feat/weapon-specialization"]')).toHaveCount(1);
  await expect(refs.locator('a[href="#/entry/ref/feat/weapon-focus"]')).toHaveCount(0);
  const original = page.locator("details.rel-original");
  await original.locator("summary").click();
  await expect(original.locator('a[href="#/entry/ref/feat/weapon-focus"]')).toBeVisible();

  // Weapon Focus no longer counts or lists Point-Blank Master, while Weapon Groups does, once
  // per base feat even with an active revision.
  await page.goto("#/entry/ref/feat/weapon-focus");
  const panel = await openPanel(page, "entry-backlinks");
  const feats = panel.locator("a.ref-more").filter({ hasText: /^Feats/ });
  await expect(feats).toHaveAccessibleName("Feats 13, search the entries that mention this one");
  await page.goto("#/search?kind=feat&mentions=ref/feat/weapon-focus");
  await expect.poll(() => results(page)).toBe(13);
  expect(await resultIds(page)).not.toContain("ref/feat/point-blank-master");
  await page.goto("#/search?kind=feat&mentions=ref/ability/weapon-groups");
  await expect.poll(() => results(page)).toBe(24);
  const groupHits = await resultIds(page);
  expect(groupHits).toContain("ref/feat/point-blank-master");
  expect(groupHits).toContain("ref/feat/weapon-focus");
  expect(groupHits.filter((id) => id === "ref/feat/weapon-focus")).toHaveLength(1);
  expect(groupHits.some((id) => id.endsWith("/teitr"))).toBe(false);

  // Direct forward search limit follows the effective links too.
  await page.goto("#/search?mentioned-in=ref/feat/point-blank-master");
  await expect.poll(() => results(page)).toBe(2);
  const forwardHits = await resultIds(page);
  expect(forwardHits.sort()).toEqual(["ref/ability/weapon-groups", "ref/feat/weapon-specialization"]);

  // Removal and merger notices keep their links in reverse searches.
  await page.goto("#/search?q=power%20attack&kind=feat&mentions=ref/rule/combat-errata");
  await expect(page.locator('a.hit-link[href="#/entry/ref/feat/power-attack"]')).toBeVisible();
  await page.goto("#/search?q=mobility&kind=feat&mentions=ref/feat/dodge");
  await expect(page.locator('a.hit-link[href="#/entry/ref/feat/mobility"]')).toBeVisible();

  // Turning the feat revisions book off restores the original links everywhere.
  await writeMeta(page, "disabled_books", ["the-elephant-in-the-room-feat-taxes-in-pathfinder"]);
  await page.reload();
  await waitReady(page);
  await page.goto("#/entry/ref/feat/point-blank-master");
  refs = await openPanel(page, "entry-references");
  await expect(refs.locator('a[href="#/entry/ref/feat/weapon-focus"]')).toHaveCount(1);
  await expect(refs.locator('a[href="#/entry/ref/ability/weapon-groups"]')).toHaveCount(0);
  await page.goto("#/entry/ref/feat/weapon-focus");
  const restored = await openPanel(page, "entry-backlinks");
  await expect(restored.locator("a.ref-more").filter({ hasText: /^Feats/ }))
    .toHaveAccessibleName("Feats 14, search the entries that mention this one");
  await page.goto("#/search?kind=feat&mentions=ref/feat/weapon-focus");
  await expect.poll(() => results(page)).toBe(14);
  expect(await resultIds(page)).toContain("ref/feat/point-blank-master");
  await page.goto("#/search?mentioned-in=ref/feat/point-blank-master");
  await expect.poll(() => results(page)).toBe(3);
  expect((await resultIds(page)).sort()).toEqual([
    "ref/ability/combat-styles",
    "ref/feat/weapon-focus",
    "ref/feat/weapon-specialization",
  ]);
});

installedTest("An address that limits the search to nothing says why and never lists every entry", async ({ page }) => {
  await installLibrary(page);
  const box = page.getByTestId("no-limit");
  const alone = [...corpus.entries.values()].find((entry) => entry.kind === "feat" && !backlinks.has(entry.id))!;
  for (const [address, message, label] of [
    ["mentions=ref/feat/no-such-feat", /isn't in your library/, "Mentions a missing entry"],
    ["mentions=", /isn't in your library/, "Mentions a missing entry"],
    [`mentions=${alone.id}`, `No entry in your library mentions ${alone.title}.`, `Mentions ${alone.title}`],
  ] as const) {
    await page.goto(`#/search?kind=item&${address}`);
    await expect(box, address).toContainText(message);
    await expect(limit(page), address).toHaveText(label);
    await expect(current(page), address).toHaveText("Items");
    await expect(page.locator(".result-count")).toHaveText("No results");
    await expect(page.locator(".results .hit")).toHaveCount(0);
  }
  await box.getByRole("link", { name: "Search without this limit" }).click();
  await expect(page).toHaveURL(/#\/search\?kind=item$/);
  await expect(page.locator(".results .hit").first()).toBeVisible();

  // A legacy id is the entry that it resolves to.
  const legacy = aliasOf("advanced-players-guide/classes/alchemist");
  const title = corpus.entries.get(legacy.target)!.title;
  await page.goto(`#/search?mentions=${legacy.old}`);
  await expect(limit(page)).toHaveText(`Mentions ${title}`);
  await expect.poll(() => results(page)).toBe(sum(await mentionsOf(page, legacy.target)));
});

/** The options of one filter with their counts, read from their names: `Price Up to 1 gp, 12 items`. */
async function options(page: Page, field: string) {
  const box = await openSearchFilter(page, field);
  const boxes = box.getByRole("checkbox");
  await expect(boxes.first()).toHaveAttribute("aria-label", /, [\d,]+ \w+$/);
  const names = await boxes.evaluateAll((all) => all.map((el) => el.getAttribute("aria-label")!));
  return { box, counts: names.map((name) => ({ name, n: number(/, ([\d,]+) \w+$/.exec(name)![1]) })) };
}

installedTest("The price, save and trap filters count and narrow only the entries of the limit", async ({ page }) => {
  await installLibrary(page);
  const off = new Set<string>((await storedMeta(page, "disabled_books")) ?? []);
  const limited = (target: string, kind: string): any[] =>
    [...new Set(backlinks.get(target)!.map((row) => row.source))].map((id) => corpus.entries.get(id)!)
      .filter((entry) => entry.kind === kind && !entry.source_ids.every((book) => off.has(book)));
  const saveOf = (entry: any) => /^(Fortitude|Reflex|Will) /.exec(entry.affliction?.save ?? "")?.[1];
  const cases = [
    {
      target: CRAFT, kind: "item", filter: "price_band", facet: "price_band:100-1000", choice: /Over 100, up to 1,000 gp, /,
      has: (entry: any) => typeof entry.price_cp === "number",
      chosen: (entry: any) => entry.price_cp > 10_000 && entry.price_cp <= 100_000,
    },
    {
      target: "ref/misc/fatigued", kind: "affliction", filter: "affliction_save", facet: "affliction_save:Fortitude", choice: /^(Save )?Fortitude, /,
      has: (entry: any) => !!saveOf(entry),
      chosen: (entry: any) => saveOf(entry) === "Fortitude",
    },
    {
      target: "ref/spell/fireball", kind: "trap", filter: "trap_type", facet: "trap_type:magic", choice: /Magic, /,
      has: (entry: any) => !!entry.trap?.trap_type,
      chosen: (entry: any) => entry.trap?.trap_type === "magic",
    },
  ];
  const titles = (entries: any[]) => new Set(entries.map(resultKey)).size;
  for (const { target, kind, filter, facet, choice, has, chosen } of cases) {
    const all = limited(target, kind);
    expect(all.filter(chosen).length, target).toBeGreaterThan(0);
    const address = `#/search?kind=${kind}&mentions=${target}`;
    await page.goto(`#/entry/${target}`);
    await expect(page.locator("#entry-backlinks")).toBeVisible();
    await page.goto(address);
    await expect(limit(page)).toHaveText(`Mentions ${corpus.entries.get(target)!.title}`);
    await expect.poll(() => results(page), address).toBe(titles(all));
    // No option counts an entry outside the limit.
    const { box, counts } = await options(page, filter);
    expect(counts.reduce((n, row) => n + row.n, 0), address).toBe(all.filter(has).length);
    expect(counts.find((row) => choice.test(row.name))?.n, address).toBe(all.filter(chosen).length);
    await box.getByRole("checkbox", { name: choice }).check();
    await expect.poll(() => new URL(page.url()).hash).toBe(`#/search?kind=${kind}&facet=${facet}&mentions=${target}`);
    await expect.poll(() => results(page), facet).toBe(titles(all.filter(chosen)));
    // Back drops the filter and keeps the limit, and Back again returns to the entry.
    await page.goBack();
    await expect.poll(() => new URL(page.url()).hash).toBe(address);
    await expect.poll(() => results(page), address).toBe(titles(all));
    await page.goBack();
    await expect(page.getByTestId("entry-title")).toHaveText(corpus.entries.get(target)!.title);
  }
});

installedTest("The names of a reference panel are 34 px apart and wrap at 320 px with large text", async ({ page, context, browserName }) => {
  test.skip(browserName !== "chromium", "Only Chromium can emulate a coarse pointer through its DevTools");
  await page.setViewportSize({ width: 320, height: 700 });
  await installLibrary(page);
  const devtools = await context.newCDPSession(page);
  await devtools.send("Emulation.setTouchEmulationEnabled", { enabled: true, maxTouchPoints: 1 });
  await page.goto("#/entry/ref/feat/arcane-strike");
  const panel = page.locator("#entry-backlinks");
  await panel.locator("> summary").click();
  await expect(panel.locator(".ref-line").first()).toBeVisible();
  expect(await page.evaluate(() => matchMedia("(pointer: coarse)").matches)).toBe(true);
  // A name that breaks has one box for each of its lines.
  const lines = await panel.locator(".ref-line a, a.ref-more").evaluateAll((links) =>
    links.flatMap((link) =>
      [...link.getClientRects()].map(({ x, y, right, bottom }) => ({ x, y, right, bottom }))));
  expect(lines.length).toBeGreaterThan(20);
  for (const [at, box] of lines.entries()) {
    // The height of the glyphs in the box depends on the font of the host.
    expect(box.bottom - box.y).toBeGreaterThanOrEqual(32);
    // The centres of two lines are 34 px apart or more, and no two names share a point.
    for (const other of lines.slice(at + 1)) {
      const between = Math.abs(box.y + box.bottom - other.y - other.bottom) / 2;
      expect(between < 1 || between >= 33.5).toBe(true);
      const apart = box.right <= other.x + 0.5 || other.right <= box.x + 0.5 || box.bottom <= other.y + 1 || other.bottom <= box.y + 1;
      expect(apart).toBe(true);
    }
  }
  // The headings and the rows of long kinds are full targets, and two names on a line stand apart.
  for (const target of await page.locator(".entry-refs summary:visible, .entry-refs a.ref-more:visible").all()) {
    expect((await target.boundingBox())!.height).toBeGreaterThanOrEqual(44);
  }
  for (const [at, box] of lines.slice(0, -1).entries()) {
    const next = lines[at + 1];
    if (Math.abs(next.y - box.y) < 1) expect(next.x - box.right).toBeGreaterThanOrEqual(8);
  }
  await page.evaluate(() => { document.documentElement.style.fontSize = "200%"; });
  await expect.poll(() => page.evaluate(() => document.documentElement.scrollWidth - innerWidth)).toBeLessThanOrEqual(0);
});

// Plain `test`: it installs a variant library from a server overlay, so it needs a clean profile.
test("A library without the reverse index shows no Mentioned in panel", async ({ page, server }) => {
  const pair = choosePair();
  expect(pair, "the compiled corpus has a body link with a reverse-index row").toBeTruthy();
  const { target } = pair!;

  // The same library as an older one: schema 3, with neither the descriptor nor its shards.
  const variant = buildLibraryWithoutBacklinks();
  try {
    await server.overlay(variant.dir);
    await installLibrary(page);
    await waitControlled(page);
    await server.clearLog();

    await page.goto(`#/entry/${target.id}`);
    // The entry itself is intact; only the optional panel is missing.
    await expect(page.getByRole("heading", { level: 1, name: target.title })).toBeVisible();
    await expect(page.locator(".rich")).toBeVisible();
    // Give the optional resource the same chance the installed library would give it.
    await page.waitForTimeout(500);
    await expect(page.locator("#entry-backlinks")).toHaveCount(0);
    // Nothing asks for the index that the manifest does not list.
    expect((await server.requests()).filter((p) => p.includes("backlinks"))).toEqual([]);
  } finally {
    variant.cleanup();
  }
});

// Plain `test`: it reads the library offline straight after its own install.
test("Mentioned in lists a body link's source and returns to it offline", async ({
  page,
  context,
}) => {
  const pair = choosePair();
  expect(pair, "the compiled corpus has a body link with a reverse-index row").toBeTruthy();
  const { target, source } = pair!;

  await installLibrary(page);
  await waitControlled(page);
  await context.setOffline(true);

  // Follow the ordinary body link from the source.
  await page.goto(`#/entry/${source.id}`);
  await expect(page.getByRole("heading", { level: 1, name: source.title })).toBeVisible();
  const bodyLink = page.locator(`.rich a[href^="#/entry/${target.id}"]`).first();
  await expect(bodyLink, "the source body links to the target").toBeVisible();
  await bodyLink.click();
  await expect(page.getByRole("heading", { level: 1, name: target.title })).toBeVisible();

  // The target now names the source, read from the installed cache.
  const section = page.locator("#entry-backlinks");
  await expect(section.locator("> summary")).toContainText("Mentioned in");
  const back = section.locator(`a[href="#/entry/${source.id}"]`).first();
  await expect(back).toHaveText(source.title);

  // Keyboard, not just pointer: focus the row and activate it with Enter.
  await back.focus();
  await page.keyboard.press("Enter");
  await expect(page.getByRole("heading", { level: 1, name: source.title })).toBeVisible();
  await expect(page).toHaveURL(
    new RegExp(`#/entry/${source.id.replace(/[.*+?^${}()|[\]\\]/g, "\\$&")}$`),
  );
});
