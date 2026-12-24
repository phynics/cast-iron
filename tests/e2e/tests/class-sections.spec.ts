import type { Locator, Page } from "@playwright/test";
import fs from "node:fs";
import path from "node:path";
import { GENERATED, installedTest as test, expect, loadCorpus } from "./fixtures";
import { installLibrary, openBookGroups, waitControlled } from "./helpers";

// The section switcher of a class page (#170, part A): Overview · (Requirements) · Table (#918) · Features · (Options, #739) · Archetypes · Favored · Spells,
// the stops the class has, as a sticky bar of jump links. The page is one document, so every
// section is in it; a stop moves the page, records `?s=` in the address, and moves focus to the
// section's heading. Expectations come from the compiled corpus (docs/decisions.md, "Class pages:
// section switcher").

const corpus = loadCorpus();
const entryOf = (id: string) => corpus.entries.get(id)!;

const WIZARD = "ref/class/wizard";
const FIGHTER = "ref/class/fighter";
const ARCANIST = "ref/class/arcanist";
const SHIFTER = "ref/class/shifter";
const ROGUE = "ref/class/rogue";
const FAVORED = { text: "Favored", name: "Favored Class Bonuses", slug: "favored-class-bonuses" };
const OVERVIEW = { text: "Overview", name: "Overview", slug: "" };
const TABLE = { text: "Table", name: "Class Table", slug: "table" };
const FEATURES = { text: "Features", name: "Features", slug: "features" };
const OPTIONS = { text: "Options", name: "Options", slug: "options" };
const ARCHETYPES = { text: "Archetypes", name: "Archetypes", slug: "archetypes" };
const SPELLS = { text: "Spells", name: "Spells", slug: "spells" };
const CLASSES = [
  { id: WIZARD, stops: [OVERVIEW, TABLE, FEATURES, OPTIONS, ARCHETYPES, FAVORED, SPELLS] },
  { id: FIGHTER, stops: [OVERVIEW, TABLE, FEATURES, ARCHETYPES, FAVORED] },
  { id: ARCANIST, stops: [OVERVIEW, TABLE, FEATURES, OPTIONS, ARCHETYPES, FAVORED, SPELLS] },
];
const WIDTHS = [390, 1280];

const switcher = (page: Page) => page.getByRole("navigation", { name: "Sections" });
const stop = (page: Page, name: string) => switcher(page).getByRole("link", { name, exact: true });
const section = (page: Page, slug: string) => page.locator(`[data-class-section="${slug}"]`);
const top = (locator: Locator) => locator.evaluate((el) => Math.round(el.getBoundingClientRect().top));
const scrollY = (page: Page) => page.evaluate(() => Math.round(window.scrollY));
const overflow = (page: Page) =>
  page.evaluate(() => Math.max(document.documentElement.scrollWidth, document.body.scrollWidth) - window.innerWidth);

/** The text of an inline run, whatever the nesting. */
const inlineText = (items: any[]): string =>
  items.map((item) => item.v ?? inlineText(item.c ?? [])).join("");

/** The shallowest headings of a class body: where Features and Archetypes start. */
function topHeadings(id: string): string[] {
  const headings = entryOf(id).body.filter((block: any) => block.t === "heading");
  const shallowest = Math.min(...headings.map((block: any) => block.level));
  return headings.filter((block: any) => block.level === shallowest).map((block: any) => inlineText(block.content).trim());
}

/** The index in the body of the class table: one header row from `Level`, with the attack bonus. */
const classTable = (entry: any): number => entry.body.findIndex((block: any) => {
  const names = block.t === "table" && block.head?.length === 1
    ? block.head[0].cells.map((cell: any) => inlineText(cell.content).trim())
    : [];
  return names[0] === "Level" && names.includes("Base Attack Bonus");
});

/** Where Features starts: the `Class Features` heading after the table, or, when the table stands
 * under the only one, the first paragraph after the table. */
function featuresStart(id: string): string {
  const { body } = entryOf(id);
  const shallowest = Math.min(...body.filter((block: any) => block.t === "heading").map((block: any) => block.level));
  const at = classTable(entryOf(id));
  const heading = body.slice(at).find((block: any) =>
    block.t === "heading" && block.level === shallowest && /^class features/i.test(inlineText(block.content).trim()));
  return inlineText((heading ?? body[at + 1]).content).replace(/\s+/g, " ").trim();
}

async function openClass(page: Page, id: string, width: number, query = "") {
  await page.setViewportSize({ width, height: width === 390 ? 844 : 900 });
  await page.goto(`#/entry/${id}${query}`);
  await expect(page.getByRole("heading", { level: 1, name: entryOf(id).title })).toBeVisible();
  await expect(page.locator("section.class-card")).toBeVisible();
}

/** The bottom of the masthead: the line the switcher sticks to. */
const headerBottom = (page: Page) =>
  page.locator("header.app-header").evaluate((el) => Math.round(el.getBoundingClientRect().bottom));

/** Waits until a section's heading sits below the sticky bar and in the upper part of the view. */
async function expectAtTop(page: Page, slug: string, { exact = true } = {}) {
  const heading = section(page, slug);
  await expect(heading).toBeVisible();
  await expect
    .poll(async () => {
      const bar = await switcher(page).evaluate((el) => Math.round(el.getBoundingClientRect().bottom));
      const y = await top(heading);
      return y >= bar - 1 && (exact ? y < bar + 120 : y < (await page.evaluate(() => innerHeight)));
    })
    .toBe(true);
}

test("The switcher lists the stops a class has and every section stays in the page", async ({ page }) => {
  await installLibrary(page);
  for (const { id, stops } of CLASSES) {
    for (const width of WIDTHS) {
      await openClass(page, id, width);
      const label = `${id} at ${width}px`;
      await expect(switcher(page).getByRole("link"), label).toHaveText(stops.map(({ text }) => text));
      // It replaces `On this page`; the page keeps no second contents list.
      await expect(page.locator(".article-contents"), label).toHaveCount(0);
      // Overview is where the page opens.
      await expect(stop(page, "Overview"), label).toHaveAttribute("aria-current", "true");
      await expect(switcher(page).locator('[aria-current="true"]'), label).toHaveCount(1);
      // Each stop is a real link with the entry id untouched (rule 3).
      for (const { name, slug } of stops.slice(1)) {
        await expect(stop(page, name), label).toHaveAttribute("href", `#/entry/${id}?s=${slug}`);
      }
      await expect(stop(page, "Overview"), label).toHaveAttribute("href", `#/entry/${id}`);
      // Every section is in the document and visible, not only the chosen one, so Find in page
      // and a screen reader's heading list reach all of them.
      const heading = inlineText(entryOf(id).body[classTable(entryOf(id)) - 1].content).trim();
      await expect(section(page, "table"), label).toHaveText(heading);
      await expect(section(page, "features"), label).toHaveText(featuresStart(id));
      await expect(section(page, "features"), label).toBeAttached();
      await expect(section(page, "archetypes"), label).toHaveText("Archetypes");
      await expect(section(page, "spells"), label).toHaveCount(stops.includes(SPELLS) ? 1 : 0);
      await expect(section(page, FAVORED.slug), label).toHaveText(FAVORED.name);
      for (const { slug } of stops.slice(1)) {
        await expect(section(page, slug), label).toBeVisible();
      }
      expect(await overflow(page), label).toBeLessThanOrEqual(0);
    }
  }
});

test("At 390 px the card and the switcher are in the first viewport with the start of the text", async ({ page }) => {
  await installLibrary(page);
  for (const { id, stops } of CLASSES) {
    await openClass(page, id, 390);
    const card = (await page.locator("section.class-card").boundingBox())!;
    const bar = (await switcher(page).boundingBox())!;
    const firstText = (await page.locator(".entry > .rich").first().boundingBox())!;
    const bottomNav = (await page.getByRole("navigation", { name: "Primary" }).boundingBox())!;
    expect(card.y + card.height, `${id} card`).toBeLessThan(bar.y);
    expect(bar.y + bar.height, `${id} bar`).toBeLessThan(bottomNav.y);
    // Allow for the fixed navigation covering the bottom of the viewport.
    expect(firstText.y, `${id} text`).toBeLessThan(bottomNav.y - 24);
    // Font metrics decide whether six stops fit. Tab must reveal every stop either way.
    expect(bar.height).toBeLessThan(64);
    await stop(page, OVERVIEW.name).focus();
    for (const { name } of stops) {
      if (name !== OVERVIEW.name) await page.keyboard.press("Tab");
      const link = stop(page, name);
      await expect(link).toBeFocused();
      await expect(link).toBeInViewport({ ratio: 0.99 });
      const box = (await link.boundingBox())!;
      expect(box.height, `${id} ${name}`).toBeGreaterThanOrEqual(44);
      expect(box.width, `${id} ${name}`).toBeGreaterThanOrEqual(44);
    }
    if (stops.includes(SPELLS)) {
      await page.keyboard.press("Enter");
      await expect(section(page, SPELLS.slug)).toBeFocused();
      await expectAtTop(page, SPELLS.slug, { exact: false });
    }
    expect(await overflow(page), id).toBeLessThanOrEqual(0);
  }
  // Exercise a narrower phone as well. Only the row should scroll to reveal Spells.
  await openClass(page, WIZARD, 320);
  const row = switcher(page).locator("ul");
  await stop(page, OVERVIEW.name).focus();
  const links = row.getByRole("link");
  const boxes = await links.evaluateAll(els => els.map(el => el.getBoundingClientRect().toJSON()));
  for (const box of boxes) {
    expect(box.y).toBe(boxes[0].y);
    expect(box.height).toBeGreaterThanOrEqual(44);
    expect(box.width).toBeGreaterThanOrEqual(44);
  }
  const needsScroll = await row.evaluate(el => el.scrollWidth > el.clientWidth);
  const spells = stop(page, SPELLS.name);
  for (let i = 1; i < boxes.length; i++) await page.keyboard.press("Tab");
  await expect(spells).toBeFocused();
  await expect(spells).toBeInViewport({ ratio: 0.99 });
  if (needsScroll) {
    expect(await row.evaluate(el => el.scrollLeft)).toBeGreaterThan(0);

    // With wider fonts, reaching Favored can already reveal all of Spells. Recreate
    // the CI case where only the first six pixels of Spells were visible (#828).
    await page.keyboard.press("Shift+Tab");
    await expect(stop(page, FAVORED.name)).toBeFocused();
    await row.evaluate(el => {
      const last = el.lastElementChild!;
      el.scrollLeft += last.getBoundingClientRect().left - el.getBoundingClientRect().right + 6;
    });
    await expect(spells).toBeInViewport();
    await expect(spells).not.toBeInViewport({ ratio: 0.99 });
    await page.keyboard.press("Tab");
    await expect(spells).toBeFocused();
    await expect(spells).toBeInViewport({ ratio: 0.99 });
  }
  await page.keyboard.press("Enter");
  await expect(section(page, SPELLS.slug)).toBeFocused();
  await expectAtTop(page, SPELLS.slug, { exact: false });
  expect(await overflow(page), WIZARD).toBeLessThanOrEqual(0);
});

test("Keyboard focus in the sticky switcher preserves the reading position", async ({ page }) => {
  await installLibrary(page);
  await openClass(page, WIZARD, 320);
  // Native focus must still bring a genuinely offscreen switcher into view.
  await page.setViewportSize({ width: 320, height: 300 });
  const overview = stop(page, OVERVIEW.name);
  await expect(overview).not.toBeInViewport();
  await overview.focus();
  await expect(overview).toBeInViewport({ ratio: 0.99 });

  await page.setViewportSize({ width: 320, height: 844 });
  await page.evaluate(() => window.scrollTo(0, 3000));
  await stop(page, FEATURES.name).evaluate(el => (el as HTMLElement).focus({ preventScroll: true }));
  expect(await scrollY(page)).toBe(3000);
  const visit = async (name: string, key: "Tab" | "Shift+Tab") => {
    await page.keyboard.press(key);
    const link = stop(page, name);
    await expect(link).toBeFocused();
    await expect(link).toBeInViewport({ ratio: 0.99 });
    expect(await scrollY(page), name).toBe(3000);
  };
  const stops = CLASSES.find(({ id }) => id === WIZARD)!.stops;
  await visit(TABLE.name, "Shift+Tab");
  await visit(OVERVIEW.name, "Shift+Tab");
  for (const { name } of stops.slice(1)) await visit(name, "Tab");
  for (const { name } of stops.slice(0, -1).reverse()) await visit(name, "Shift+Tab");
  expect(new URL(page.url()).hash).toBe(`#/entry/${WIZARD}`);

  await visit(TABLE.name, "Tab");
  await visit(FEATURES.name, "Tab");
  await page.keyboard.press("Enter");
  await expect(section(page, FEATURES.slug)).toBeFocused();
  await expectAtTop(page, FEATURES.slug);
});

test("A stop moves the page to its section, sticks under the header, and records its address", async ({ page }) => {
  await installLibrary(page);
  for (const { id, stops } of CLASSES) {
    for (const width of WIDTHS) {
      await openClass(page, id, width);
      const label = `${id} at ${width}px`;
      // A jump is not a rebuild: the page that is on screen stays, with what the reader opened.
      await page.locator("article.entry").evaluate((el) => el.setAttribute("data-kept", "1"));
      for (const { name, slug } of stops.slice(1)) {
        await stop(page, name).click();
        await expect.poll(() => page.evaluate(() => location.hash), label).toBe(`#/entry/${id}?s=${slug}`);
        await expect(stop(page, name), label).toHaveAttribute("aria-current", "true");
        await expect(switcher(page).locator('[aria-current="true"]'), label).toHaveCount(1);
        // The section's heading takes focus, so the next Tab enters it.
        await expect(section(page, slug), label).toBeFocused();
        // A final section can run out of space below it before it reaches the top.
        await expectAtTop(page, slug, { exact: slug !== SPELLS.slug && slug !== FAVORED.slug });
        // The bar stays pinned under the header.
        expect(Math.abs((await top(switcher(page))) - (await headerBottom(page))), `${label} ${name}`).toBeLessThanOrEqual(1);
        await expect(page.locator("article.entry"), label).toHaveAttribute("data-kept", "1");
      }
      // Overview returns to the top of the page and clears the section.
      await stop(page, "Overview").click();
      await expect.poll(() => page.evaluate(() => location.hash), label).toBe(`#/entry/${id}`);
      await expect(stop(page, "Overview"), label).toHaveAttribute("aria-current", "true");
      await expect.poll(() => scrollY(page), label).toBe(0);
      expect(await overflow(page), label).toBeLessThanOrEqual(0);
    }
  }
});

const rulesId = "ref/carried/advanced-race-guide/rules/core-races/alternate-racial-rules";
const rulesLink = (page: Page) => page.getByRole("link", { name: "Read the general rules for favored class options", exact: true });

async function expectFavored(page: Page, id: string) {
  await expect.poll(() => page.evaluate(() => location.hash)).toBe(`#/entry/${id}?s=${FAVORED.slug}`);
  const link = stop(page, FAVORED.name);
  await expect(link).toHaveAttribute("aria-current", "true");
  await expect(link).toBeInViewport({ ratio: 0.99 });
  await expect(section(page, FAVORED.slug)).toBeFocused();
  await expectAtTop(page, FAVORED.slug, { exact: false });
  // The races are listed here (#942), in place of the printed line that says where to look.
  await expect(page.locator(".fcb-list > li")).toHaveCount(favoredRaces(id).length);
  await expect(page.locator("article.entry")).not.toContainText("class options page");
  await expect(rulesLink(page)).toHaveAttribute("href", `#/entry/${rulesId}?a=favored-class-options`);
  expect(await overflow(page)).toBeLessThanOrEqual(0);
}

async function followRules(page: Page) {
  await rulesLink(page).click();
  const heading = page.locator("#h-favored-class-options");
  await expect(heading).toHaveText("Favored Class Options");
  await expect(heading).toBeInViewport({ ratio: 0.99 });
  expect(await top(heading)).toBeGreaterThanOrEqual((await headerBottom(page)) - 1);
  await expect(page.locator("#h-favored-class-options + p")).toContainText("alternate rewards");
}

/** The races of a class in `favored-class-options.json`, by title, with the heading of each. */
function favoredRaces(classId: string): { id: string; title: string; anchor: string }[] {
  const index = JSON.parse(fs.readFileSync(path.join(GENERATED, corpus.version, "favored-class-options.json"), "utf8"));
  const rows: [string, string][] = index.classes.find((row: [string]) => row[0] === classId)?.[1] ?? [];
  return rows
    .map(([id, anchor]) => ({ id, anchor, title: entryOf(id).title }))
    .sort((a, b) => a.title.localeCompare(b.title));
}

const favoredRows = (page: Page) => page.locator(".fcb-list > li");

test("A class page lists the races with a favored class option, and each name opens its option", async ({ page }) => {
  const races = favoredRaces(ROGUE);
  // A race prints an option for `Rogue`, not for the unchained class.
  expect(races.length).toBeGreaterThan(20);
  expect(favoredRaces("ref/class/unchained-rogue")).toEqual([]);
  await installLibrary(page);
  await waitControlled(page);
  await page.context().setOffline(true);
  await openClass(page, ROGUE, 390, `?s=${FAVORED.slug}`);
  await expect(favoredRows(page).getByRole("heading", { level: 3 })).toHaveText(races.map((race) => race.title));
  await expect(page.locator(".fcb-section .list-count")).toHaveText(`${races.length} races`);
  await expect(page.locator(".fcb-section")).not.toContainText("not listed");
  const human = favoredRows(page).filter({ has: page.getByRole("link", { name: "Human", exact: true }) });
  await expect(human).toContainText("The rogue gains +1/6 of a new rogue talent.");
  for (const race of races) {
    await expect(page.locator(`.fcb-list h3 a[href="#/entry/${race.id}?a=${race.anchor}"]`)).toHaveText(race.title);
  }
  await human.getByRole("link", { name: "Human", exact: true }).click();
  await expect(page.locator("#h-rogue")).toBeInViewport();
  await expect(page.locator("#h-rogue + p")).toContainText("new rogue talent");

  // 200% text on the narrowest phone: the page does not scroll sideways.
  await openClass(page, ROGUE, 320, `?s=${FAVORED.slug}`);
  await page.evaluate(() => { document.documentElement.style.fontSize = "200%"; });
  await expect(favoredRows(page)).toHaveCount(races.length);
  expect(await overflow(page)).toBeLessThanOrEqual(0);

  // A class with no option of its own keeps the printed line's directions.
  for (const id of ["ref/class/unchained-rogue", "ref/class/samurai"]) {
    await openClass(page, id, 390, `?s=${FAVORED.slug}`);
    await expect(page.locator(`[data-class-section="${FAVORED.slug}"] + p`))
      .toContainText("Look for your class under Favored Class Options.");
    await expect(page.locator(".fcb-section")).toHaveCount(0);
  }
});

test("The race list leaves out a race whose book is off, and says so", async ({ page }) => {
  const races = favoredRaces(ROGUE);
  // A race that one book alone holds: turning that book off hides it.
  const alone = races.find((race) => (entryOf(race.id) as any).source_ids.length === 1)!;
  const book = (entryOf(alone.id) as any).source_ids[0];
  const hidden = races.filter((race) => (entryOf(race.id) as any).source_ids.every((id: string) => id === book));
  await installLibrary(page);
  await waitControlled(page);
  await page.goto("#/books/manage");
  await openBookGroups(page);
  const toggle = page.locator(`.book-directory-item[data-book-id="${book}"]`).getByRole("checkbox");
  await toggle.uncheck();
  await expect(toggle).not.toBeChecked();
  await openClass(page, ROGUE, 390, `?s=${FAVORED.slug}`);
  await expect(favoredRows(page)).toHaveCount(races.length - hidden.length);
  await expect(page.getByRole("link", { name: alone.title, exact: true })).toHaveCount(0);
  await expect(page.locator(".fcb-section .hint")).toContainText(`not listed: ${hidden.length === 1 ? "its" : "their"} books are turned off.`);
});

test("Favored links open the general rules and lead to actual bonuses through Races", async ({ page }) => {
  await installLibrary(page);
  await waitControlled(page);
  await page.context().setOffline(true);
  for (const width of WIDTHS) {
    for (const id of [WIZARD, SHIFTER]) {
      await useWidth(page, width);
      await coldLoad(page, `#/entry/${id}?s=${FAVORED.slug}`);
      await expectFavored(page, id);
      await stop(page, FEATURES.name).click();
      await expect(section(page, FEATURES.slug)).toBeFocused();
      await page.goBack();
      await expectFavored(page, id);
      await page.goForward();
      await expect(section(page, FEATURES.slug)).toBeFocused();
      await stop(page, FAVORED.name).click();
      await expectFavored(page, id);
      await followRules(page);
    }
  }
  await openClass(page, WIZARD, 390, `?s=${FAVORED.slug}`);
  await page.locator('.fcb-list a[href="#/entry/ref/race/human?a=wizard"]').click();
  await expect(page.locator("#h-favored-class-options")).toHaveText("Favored Class Options");
  await expect(page.locator("#h-wizard + p")).toContainText("Add one spell from the wizard spell list");
});

test("Favored rules remain directly readable with the Advanced Race Guide turned off", async ({ page }) => {
  await installLibrary(page);
  await waitControlled(page);
  await page.goto("#/books/manage");
  await openBookGroups(page);
  const toggle = page.locator('.book-directory-item[data-book-id="advanced-race-guide"]').getByRole("checkbox");
  await toggle.uncheck();
  await expect(toggle).not.toBeChecked();
  await openClass(page, WIZARD, 390);
  await stop(page, FAVORED.name).click();
  await expectFavored(page, WIZARD);
  await followRules(page);
  await expect(page.locator(".disabled-book-notice")).toContainText("Advanced Race Guide, is turned off");
  await page.goto("#/books/manage");
  await openBookGroups(page);
  await expect(toggle).not.toBeChecked();
});

test("The bar stays pinned while the page scrolls, and a second tap on the same stop scrolls back", async ({ page }) => {
  await installLibrary(page);
  for (const width of WIDTHS) {
    await openClass(page, WIZARD, width);
    await page.mouse.wheel(0, 3000);
    await expect.poll(() => scrollY(page)).toBeGreaterThan(2000);
    expect(Math.abs((await top(switcher(page))) - (await headerBottom(page)))).toBeLessThanOrEqual(1);
    // The bar is opaque: its background is the page's, not transparent.
    const background = await switcher(page).evaluate((el) => getComputedStyle(el, "::before").backgroundColor);
    expect(background).not.toBe("rgba(0, 0, 0, 0)");
    // Tapping the stop the address already names still returns to it.
    await stop(page, "Archetypes").click();
    await expectAtTop(page, "archetypes");
    await page.mouse.wheel(0, 2500);
    await expect.poll(async () => (await top(section(page, "archetypes")))).toBeLessThan(0);
    await stop(page, "Archetypes").click();
    await expectAtTop(page, "archetypes");
    // Overview scrolls up even though the address was already plain after the jump above.
    await stop(page, "Overview").click();
    await expect.poll(() => scrollY(page)).toBe(0);
    await page.mouse.wheel(0, 1500);
    await stop(page, "Overview").click();
    await expect.poll(() => scrollY(page)).toBe(0);
  }
});

// One address per test, per width (#476). The nine scenarios at two widths used to be one test of
// 18 real loads, about two minutes, at the 120 s limit. Each case below installs the library in
// its own clean profile, then does the real load it is about (`goto` and `reload`), so a failure
// names its width and scenario and each has its own time budget. The titles are plain strings so
// that the feature map check reaches every case.
async function useWidth(page: Page, width: number) {
  await page.setViewportSize({ width, height: width === 390 ? 844 : 900 });
}

/**
 * Reloads the page at an address it did not open with, as a bookmark or a typed address would.
 * The caller has let the page settle, so nothing is in flight.
 *
 * `goto` of a hash on the open page changes the hash, and the page then drops a section it lacks
 * with `replaceState`. A `reload()` right after raced that rewrite: it reloaded either address,
 * and in WebKit the old document's work then surfaced as `pageerror: Context is stopped` after
 * the console guard's navigation window had closed on the rewrite's `framenavigated` (#121).
 * `replaceState` fires no `hashchange`, so the open page does not react, and the reload is the
 * only new-document navigation. (`replaceState` still fires Playwright's same-document
 * `framenavigated` event on the open page, which the console guard's teardown window ignores.)
 */
async function coldLoad(page: Page, address: string) {
  await page.evaluate((hash) => history.replaceState(history.state, "", hash), address);
  await page.reload();
}

/** A section address opens at that section, from a real load of the address. */
async function expectOpensAtSection(page: Page, width: number, id: string, slug: string) {
  await installLibrary(page);
  await useWidth(page, width);
  const label = `${id} ${slug} at ${width}px`;
  // A real load of the address, not a hash change inside a page that is already open.
  await page.goto(`#/entry/${id}?s=${slug}`);
  await page.reload();
  await expect(page.getByRole("heading", { level: 1, name: entryOf(id).title }), label).toBeVisible();
  const { name } = CLASSES.find(c => c.id === id)!.stops.find(s => s.slug === slug)!;
  await expect(stop(page, name), label).toHaveAttribute("aria-current", "true");
  await expect(stop(page, name), label).toBeInViewport({ ratio: 0.99 });
  await expectAtTop(page, slug, { exact: slug !== "spells" });
  expect(await scrollY(page), label).toBeGreaterThan(300);
}

/** A class without Spells, an unknown value, `overview` and an empty value open at the top; no
 * link is current except Overview, and the page does not break. */
async function expectOpensAtTop(page: Page, width: number, query: string) {
  await installLibrary(page);
  await useWidth(page, width);
  const label = `${query} at ${width}px`;
  await coldLoad(page, `#/entry/${FIGHTER}${query}`);
  await expect(page.getByRole("heading", { level: 1, name: "Fighter" }), label).toBeVisible();
  await expect(stop(page, "Overview"), label).toHaveAttribute("aria-current", "true");
  await expect(switcher(page).locator('[aria-current="true"]'), label).toHaveCount(1);
  await expect.poll(() => scrollY(page), label).toBe(0);
}

/** A heading anchor still wins over a section, and the id in the address is the entry's own. */
async function expectAnchorWins(page: Page, width: number) {
  await installLibrary(page);
  await useWidth(page, width);
  const label = `anchor and section at ${width}px`;
  await page.goto(`#/entry/${WIZARD}?a=arcane-bond&s=archetypes`);
  await page.reload();
  await expect(page.getByRole("heading", { level: 1, name: "Wizard" }), label).toBeVisible();
  await expect(page.locator("#h-arcane-bond"), label).toBeInViewport();
}

test.describe("A section address opens at that section, and an unknown one opens at the top", () => {
  test("At 390 px the Wizard address opens at Archetypes", ({ page }) => expectOpensAtSection(page, 390, WIZARD, "archetypes"));
  test("At 390 px the Wizard address opens at Spells", ({ page }) => expectOpensAtSection(page, 390, WIZARD, "spells"));
  test("At 390 px the Fighter address opens at Features", ({ page }) => expectOpensAtSection(page, 390, FIGHTER, "features"));
  test("At 390 px the Arcanist address opens at Archetypes", ({ page }) => expectOpensAtSection(page, 390, ARCANIST, "archetypes"));
  test("At 390 px a Fighter address for Spells opens at the top", ({ page }) => expectOpensAtTop(page, 390, "?s=spells"));
  test("At 390 px an unknown section opens at the top", ({ page }) => expectOpensAtTop(page, 390, "?s=nope"));
  test("At 390 px the overview section opens at the top", ({ page }) => expectOpensAtTop(page, 390, "?s=overview"));
  test("At 390 px an empty section opens at the top", ({ page }) => expectOpensAtTop(page, 390, "?s="));
  test("At 390 px a heading anchor wins over a section", ({ page }) => expectAnchorWins(page, 390));

  test("At 1280 px the Wizard address opens at Archetypes", ({ page }) => expectOpensAtSection(page, 1280, WIZARD, "archetypes"));
  test("At 1280 px the Wizard address opens at Spells", ({ page }) => expectOpensAtSection(page, 1280, WIZARD, "spells"));
  test("At 1280 px the Fighter address opens at Features", ({ page }) => expectOpensAtSection(page, 1280, FIGHTER, "features"));
  test("At 1280 px the Arcanist address opens at Archetypes", ({ page }) => expectOpensAtSection(page, 1280, ARCANIST, "archetypes"));
  test("At 1280 px a Fighter address for Spells opens at the top", ({ page }) => expectOpensAtTop(page, 1280, "?s=spells"));
  test("At 1280 px an unknown section opens at the top", ({ page }) => expectOpensAtTop(page, 1280, "?s=nope"));
  test("At 1280 px the overview section opens at the top", ({ page }) => expectOpensAtTop(page, 1280, "?s=overview"));
  test("At 1280 px an empty section opens at the top", ({ page }) => expectOpensAtTop(page, 1280, "?s="));
  test("At 1280 px a heading anchor wins over a section", ({ page }) => expectAnchorWins(page, 1280));
});

test("An old entry id keeps the section of its address", async ({ page }) => {
  await installLibrary(page);
  for (const width of WIDTHS) {
    await page.setViewportSize({ width, height: width === 390 ? 844 : 900 });
    // `core-rulebook/classes/wizard` is a retired id that resolves to the Wizard.
    await coldLoad(page, `#/entry/core-rulebook/classes/wizard?s=archetypes`);
    await expect(page.getByRole("heading", { level: 1, name: "Wizard" })).toBeVisible();
    await expect(page).toHaveURL(/#\/entry\/ref\/class\/wizard\?s=archetypes$/);
    await expect(stop(page, "Archetypes")).toHaveAttribute("aria-current", "true");
    await expectAtTop(page, "archetypes");
  }
});

test("A stop chosen from a heading address is a jump: the page stays and the heading takes focus", async ({ page }) => {
  await installLibrary(page);
  for (const width of WIDTHS) {
    await page.setViewportSize({ width, height: width === 390 ? 844 : 900 });
    for (const [name, slug] of [["Archetypes", "archetypes"], ["Features", "features"], ["Spells", "spells"]]) {
      await page.goto(`#/entry/${WIZARD}?a=arcane-bond`);
      await page.reload();
      await expect(page.getByRole("heading", { level: 1, name: "Wizard" })).toBeVisible();
      await expect(page.locator("#h-arcane-bond")).toBeInViewport();
      // What the reader has on the page, to show that it is not rebuilt.
      await page.locator("article.entry").evaluate((el) => el.setAttribute("data-kept", "1"));

      await stop(page, name).click();
      await expect.poll(() => page.evaluate(() => location.hash), `${name} at ${width}px`).toBe(`#/entry/${WIZARD}?s=${slug}`);
      await expect(stop(page, name)).toHaveAttribute("aria-current", "true");
      await expect(section(page, slug)).toBeFocused();
      await expectAtTop(page, slug, { exact: slug !== "spells" });
      await expect(page.locator("article.entry")).toHaveAttribute("data-kept", "1");
      await expect(page.locator("main#main")).not.toBeFocused();
    }
    // Overview from a heading address clears the anchor too, and keeps focus on the link.
    await page.goto(`#/entry/${WIZARD}?a=arcane-bond`);
    await page.reload();
    await expect(page.locator("#h-arcane-bond")).toBeInViewport();
    await page.locator("article.entry").evaluate((el) => el.setAttribute("data-kept", "1"));
    await stop(page, "Overview").click();
    await expect.poll(() => page.evaluate(() => location.hash)).toBe(`#/entry/${WIZARD}`);
    await expect.poll(() => scrollY(page)).toBe(0);
    await expect(page.locator("article.entry")).toHaveAttribute("data-kept", "1");
    await expect(stop(page, "Overview")).toBeFocused();
    await expect(stop(page, "Overview")).toHaveAttribute("aria-current", "true");
  }
});

test("An address that names a section the page lacks drops it and opens at the top", async ({ page }) => {
  await installLibrary(page);
  for (const width of WIDTHS) {
    await page.setViewportSize({ width, height: width === 390 ? 844 : 900 });
    // A class without a spell list or a Requirements section, a prestige class (no Spells or Archetypes) and an entry that is no class.
    for (const [id, query] of [[FIGHTER, "?s=spells"], [FIGHTER, "?s=requirements"], ["ref/pclass/arcane-archer", "?s=archetypes"], ["ref/spell/fireball", "?s=archetypes"]]) {
      await coldLoad(page, `#/entry/${id}${query}`);
      await expect(page.getByRole("heading", { level: 1, name: entryOf(id).title })).toBeVisible();
      await expect(page, `${id}${query}`).toHaveURL(new RegExp(`#/entry/${id}$`));
      await expect.poll(() => scrollY(page)).toBe(0);
    }
    await expect(page.getByRole("heading", { level: 1, name: "Fireball" })).toBeVisible();
    // An address typed into the page that is already open is dropped too, with no reload.
    await page.goto(`#/entry/${FIGHTER}`);
    await expect(page.getByRole("heading", { level: 1, name: "Fighter" })).toBeVisible();
    await page.evaluate((hash) => { location.hash = hash; }, `#/entry/${FIGHTER}?s=spells`);
    await expect(page).toHaveURL(new RegExp(`#/entry/${FIGHTER}$`));
    await expect(stop(page, "Overview")).toHaveAttribute("aria-current", "true");
    // A heading anchor in the same address stays.
    await coldLoad(page, `#/entry/${FIGHTER}?a=bravery&s=spells`);
    await expect(page.getByRole("heading", { level: 1, name: "Fighter" })).toBeVisible();
    await expect(page).toHaveURL(new RegExp(`#/entry/${FIGHTER}\\?a=bravery$`));
    await expect(page.locator("#h-bravery")).toBeInViewport();
    // The mark is the section in view, whatever the address names.
    await expect(stop(page, "Features")).toHaveAttribute("aria-current", "true");
  }
});

test("Back returns to the section before", async ({ page }) => {
  await installLibrary(page);
  for (const width of WIDTHS) {
    await openClass(page, WIZARD, width);
    await stop(page, "Features").click();
    await expectAtTop(page, "features");
    await stop(page, "Archetypes").click();
    await expectAtTop(page, "archetypes");
    await stop(page, "Spells").click();
    await expectAtTop(page, "spells", { exact: false });

    await page.goBack();
    await expect.poll(() => page.evaluate(() => location.hash)).toBe(`#/entry/${WIZARD}?s=archetypes`);
    await expect(stop(page, "Archetypes")).toHaveAttribute("aria-current", "true");
    await expectAtTop(page, "archetypes");

    await page.goBack();
    await expect.poll(() => page.evaluate(() => location.hash)).toBe(`#/entry/${WIZARD}?s=features`);
    await expect(stop(page, "Features")).toHaveAttribute("aria-current", "true");
    await expectAtTop(page, "features");

    // The plain address is Overview, at the top where the reader started.
    await page.goBack();
    await expect.poll(() => page.evaluate(() => location.hash)).toBe(`#/entry/${WIZARD}`);
    await expect(stop(page, "Overview")).toHaveAttribute("aria-current", "true");
    await expect.poll(() => scrollY(page)).toBe(0);

    // Forward walks the same way.
    await page.goForward();
    await expect(stop(page, "Features")).toHaveAttribute("aria-current", "true");
    await expectAtTop(page, "features");
    await expect(page.locator("article.entry")).toBeVisible();
  }
});

test("A stop is marked when the jump before it has only just run", async ({ page }) => {
  await installLibrary(page);
  await openClass(page, WIZARD, 1280, `?s=${FAVORED.slug}`);
  await expect(stop(page, FAVORED.name)).toHaveAttribute("aria-current", "true");
  // The stop is marked before the page has all its rows. Back returns to the offset that was left,
  // so the first jump has to be over.
  await expectAtTop(page, FAVORED.slug, { exact: false });
  await settled(page);
  // Back arrives `frames` frames after the tap, so that it meets each step that the jump to
  // Features still has to finish. Spells is marked when the mark falls back to the scroll offset.
  for (const frames of [1, 2, 3, 1, 2, 3]) {
    await stop(page, FEATURES.name).evaluate(async (link, frames) => {
      (link as HTMLElement).click();
      for (let i = 0; i < frames; i++) await new Promise(requestAnimationFrame);
      history.back();
    }, frames);
    await expect.poll(() => page.evaluate(() => location.hash)).toBe(`#/entry/${WIZARD}?s=${FAVORED.slug}`);
    await expect(section(page, FAVORED.slug)).toBeFocused();
    await settled(page);
    await expect(stop(page, FAVORED.name), `Back after ${frames} frames`).toHaveAttribute("aria-current", "true", { timeout: 2000 });
    await expectAtTop(page, FAVORED.slug, { exact: false });
  }
});

test("A section jump does not move focus to the page, and the switcher works by keyboard", async ({ page }) => {
  await installLibrary(page);
  for (const width of WIDTHS) {
    await openClass(page, WIZARD, width);
    await stop(page, "Overview").focus();
    await page.keyboard.press("Tab");
    await expect(stop(page, "Class Table")).toBeFocused();
    await page.keyboard.press("Tab");
    await expect(stop(page, "Features")).toBeFocused();
    // Options sits between Features and Archetypes (#739): Tab reaches it, and Enter jumps to its
    // heading with focus there, as it does for Archetypes below.
    await page.keyboard.press("Tab");
    await expect(stop(page, "Options")).toBeFocused();
    await page.keyboard.press("Enter");
    await expect.poll(() => page.evaluate(() => location.hash)).toBe(`#/entry/${WIZARD}?s=options`);
    await expect(stop(page, "Options")).toHaveAttribute("aria-current", "true");
    await expect(section(page, "options")).toBeFocused();
    await expectAtTop(page, "options");
    await stop(page, "Features").focus();
    await page.keyboard.press("Tab");
    await page.keyboard.press("Tab");
    await expect(stop(page, "Archetypes")).toBeFocused();
    await page.keyboard.press("Enter");
    await expect.poll(() => page.evaluate(() => location.hash)).toBe(`#/entry/${WIZARD}?s=archetypes`);
    await expect(stop(page, "Archetypes")).toHaveAttribute("aria-current", "true");
    // Focus is on the heading that the jump reached, not on <main> and not left behind the page.
    await expect(section(page, "archetypes")).toBeFocused();
    await expectAtTop(page, "archetypes");
    // The next Tab enters the section: it lands after the heading, inside the page text.
    await page.keyboard.press("Tab");
    const next = await page.evaluate(() => {
      const heading = document.querySelector('[data-class-section="archetypes"]')!;
      const active = document.activeElement!;
      return {
        after: !!(heading.compareDocumentPosition(active) & Node.DOCUMENT_POSITION_FOLLOWING),
        inBody: !!active.closest(".entry"),
        inBar: !!active.closest(".section-switcher"),
      };
    });
    expect(next).toEqual({ after: true, inBody: true, inBar: false });
    // Back at the bar, Overview by keyboard returns to the top and keeps focus on the link.
    await stop(page, "Overview").focus();
    await page.keyboard.press("Enter");
    await expect.poll(() => page.evaluate(() => location.hash)).toBe(`#/entry/${WIZARD}`);
    await expect.poll(() => scrollY(page)).toBe(0);
    await expect(stop(page, "Overview")).toBeFocused();
    // The focus ring on a stop is visible to a keyboard user.
    const outline = await stop(page, "Overview").evaluate((el) => getComputedStyle(el).outlineStyle);
    expect(outline).not.toBe("none");
  }
});

test("A prestige class has a Requirements stop before the long introduction and keeps its contents", async ({ page }) => {
  await installLibrary(page);
  const headingCount = (entry: any) => entry.body.filter((block: any) => block.t === "heading").length;
  const archer = entryOf("ref/pclass/arcane-archer");
  const withContents = [...corpus.entries.values()].find(
    (entry) => entry.kind === "prestige_class" && headingCount(entry) >= 4,
  )!;
  expect(withContents, "a prestige class with four headings").toBeTruthy();
  const stops = [OVERVIEW, { text: "Requirements", name: "Requirements", slug: "requirements" }, TABLE, FEATURES];
  for (const width of WIDTHS) {
    for (const entry of [archer, withContents]) {
      const id = entry.id;
      const label = `${id} at ${width}px`;
      await openClass(page, id, width);
      await expect(switcher(page).getByRole("link"), label).toHaveText(stops.map(({ text }) => text));
      for (const { name, slug } of stops.slice(1)) {
        await expect(stop(page, name), label).toHaveAttribute("href", `#/entry/${id}?s=${slug}`);
      }
      // The bar is in the first viewport; the Requirements heading is below it before the jump
      // (Arcane Archer at 390 px) and the page keeps every section.
      const bar = (await switcher(page).boundingBox())!;
      expect(bar.y + bar.height, label).toBeLessThanOrEqual(page.viewportSize()!.height);
      expect(bar.height, label).toBeGreaterThanOrEqual(44);
      await expect(section(page, "requirements"), label).toHaveText("Requirements");
      await expect(section(page, "table"), label).toHaveText("Class Features");
      await expect(section(page, "features"), label).toHaveText(featuresStart(id));
      // The contents disclosure stays where the page has one (four headings or more).
      await expect(page.locator(".article-contents"), label).toHaveCount(id === archer.id ? 0 : 1);
      // The full introduction is still in the page, ahead of Requirements.
      const intro = entry.body.find((block: any) => block.t === "paragraph");
      if (intro) {
        const words = inlineText(intro.content).trim().split(/\s+/).slice(0, 6).join(" ");
        await expect(page.locator(".rich").getByText(words, { exact: false }).first(), label).toBeAttached();
      }
      await page.locator("article.entry").evaluate((el) => el.setAttribute("data-kept", "1"));
      for (const { name, slug } of stops.slice(1)) {
        await stop(page, name).click();
        await expect.poll(() => page.evaluate(() => location.hash), label).toBe(`#/entry/${id}?s=${slug}`);
        await expect(stop(page, name), label).toHaveAttribute("aria-current", "true");
        await expect(section(page, slug), label).toBeFocused();
        await expectAtTop(page, slug, { exact: false });
        expect(Math.abs((await top(switcher(page))) - (await headerBottom(page))), `${label} ${name}`).toBeLessThanOrEqual(1);
        await expect(page.locator("article.entry"), label).toHaveAttribute("data-kept", "1");
      }
      // Back returns to the stop before it.
      await page.goBack();
      await expect.poll(() => page.evaluate(() => location.hash), label).toBe(`#/entry/${id}?s=table`);
      await expect(stop(page, "Class Table"), label).toHaveAttribute("aria-current", "true");
      await expectAtTop(page, "table", { exact: false });
      expect(await overflow(page), label).toBeLessThanOrEqual(0);
    }
  }
  // A shared link opens at the Requirements, and a heading link into the page still works.
  await coldLoad(page, `#/entry/${archer.id}?s=requirements`);
  await expect(page.getByRole("heading", { level: 1, name: archer.title })).toBeVisible();
  await expectAtTop(page, "requirements", { exact: false });
  await expect(stop(page, "Requirements")).toHaveAttribute("aria-current", "true");
  const featuresId = (await section(page, "table").getAttribute("id"))!;
  expect(featuresId).toMatch(/^h-/);
  await coldLoad(page, `#/entry/${archer.id}?a=${featuresId.slice(2)}`);
  await expect(page.getByRole("heading", { level: 1, name: archer.title })).toBeVisible();
  await expect(page.locator(`#${featuresId}`)).toBeInViewport();
});

test("An NPC class has the stops it has, and a casting one gets Spells", async ({ page }) => {
  await installLibrary(page);
  for (const width of WIDTHS) {
    await openClass(page, "ref/npcclass/adept", width);
    await expect(switcher(page).getByRole("link")).toHaveText(["Overview", "Table", "Features", "Spells"]);
    await openClass(page, "ref/npcclass/warrior", width);
    await expect(switcher(page).getByRole("link")).toHaveText(["Overview", "Table", "Features"]);
  }
});

test("A Wizard heading edit after Back survives the Options rows settling", async ({ page }) => {
  const heading = page.locator("#h-arcane-bond");
  const target = `#/entry/${WIZARD}?a=arcane-bond`;
  // Both arrival and the Options list can scroll on a frame. Check the settled
  // result, since the heading can be visible briefly before the list moves it.
  const settle = () => page.evaluate(() => new Promise<void>((resolve) =>
    requestAnimationFrame(() => requestAnimationFrame(() => resolve()))));
  const ready = async () => {
    await expect(page.locator(".opt-rows > li").first()).toBeVisible();
    await settle();
  };
  const atHeading = async () => {
    await ready();
    await expect(heading).toBeInViewport();
    const bar = await switcher(page).evaluate(el => el.getBoundingClientRect().bottom);
    expect(await top(heading)).toBeGreaterThanOrEqual(Math.max(bar, await headerBottom(page)) - 1);
  };

  for (const width of WIDTHS) {
    await openClass(page, WIZARD, width);
    await ready();
    // The list only holds a reading position below Options.
    await page.evaluate(() => scrollTo(0, document.documentElement.scrollHeight - innerHeight - 300));
    await settle();
    const reading = await scrollY(page);
    expect(await top(heading)).toBeLessThan(0);

    await page.goto("#/books");
    await expect(page.locator("#book-find")).toBeVisible();
    await expect.poll(() => scrollY(page)).toBe(0);
    await page.evaluate(() => scrollTo(0, 400));
    await settle();
    await page.goBack();
    await ready();
    await expect.poll(() => scrollY(page)).toBe(reading);
    await page.goForward();
    await expect(page.locator("#book-find")).toBeVisible();
    await settle();
    await expect.poll(() => scrollY(page)).toBe(400);
    await page.goBack();
    await ready();
    await expect.poll(() => scrollY(page)).toBe(reading);

    await page.goto(target);
    await atHeading();
    await page.goto("#/books");
    await expect(page.locator("#book-find")).toBeVisible();
    await page.goto(target);
    await atHeading();
  }
});

// ---- the Class Table stop and the mark that follows scrolling (#918) ----

const marked = (page: Page) => switcher(page).locator('[aria-current="true"]');
/** Two frames: a scroll event and what follows from it are over. */
const settled = (page: Page) => page.evaluate(() => new Promise<void>((resolve) =>
  requestAnimationFrame(() => requestAnimationFrame(() => resolve()))));

/** Records each stop that gets the mark from now on, and each change of a live region. */
async function recordMarks(page: Page) {
  await page.evaluate(() => {
    const log = { marks: [] as string[], announced: 0 };
    (window as any).markLog = log;
    new MutationObserver((changes) => {
      for (const { target } of changes) {
        if ((target as Element).getAttribute("aria-current") === "true") log.marks.push(target.textContent!);
      }
    }).observe(document.querySelector(".section-switcher")!, { subtree: true, attributeFilter: ["aria-current"] });
    for (const live of document.querySelectorAll('[aria-live], [role="status"], [role="alert"]')) {
      new MutationObserver(() => { log.announced += 1; }).observe(live, { subtree: true, childList: true, characterData: true });
    }
  });
}
const markLog = (page: Page) => page.evaluate(() => (window as any).markLog as { marks: string[]; announced: number });

/** Every class page, in four parts so that each has its own time budget. */
async function expectTableStops(page: Page, part: number) {
  const all = [...corpus.entries.values()].filter((entry) => entry.kind === "class" || entry.kind === "prestige_class");
  expect(all.filter((entry) => classTable(entry) >= 0).length).toBeGreaterThan(150);
  await installLibrary(page);
  await useWidth(page, 390);
  for (const entry of all.filter((_, index) => index % 4 === part)) {
    const { id, title } = entry;
    await page.goto(`#/entry/${id}`);
    await expect(page.getByRole("heading", { level: 1, name: title, exact: true }), id).toBeVisible();
    if (classTable(entry) < 0) {
      await expect(stop(page, "Class Table"), id).toHaveCount(0);
      continue;
    }
    await stop(page, "Class Table").click();
    await expectAtTop(page, "table", { exact: false });
    const table = page.locator(".progression-table").first();
    await expect(table, id).toBeInViewport();
    // Features is another place, below the table.
    expect(await top(section(page, "features")), id).toBeGreaterThan(await top(table));
  }
}
test("One tap reaches the class table on every class page that has one, part 1", ({ page }) => expectTableStops(page, 0));
test("One tap reaches the class table on every class page that has one, part 2", ({ page }) => expectTableStops(page, 1));
test("One tap reaches the class table on every class page that has one, part 3", ({ page }) => expectTableStops(page, 2));
test("One tap reaches the class table on every class page that has one, part 4", ({ page }) => expectTableStops(page, 3));

test("The mark follows the section in view and scrolling changes nothing else", async ({ page }) => {
  await installLibrary(page);
  const rogue = { id: ROGUE, stops: [OVERVIEW, TABLE, FEATURES, OPTIONS, ARCHETYPES, FAVORED] };
  // One class at each width: a walk over the whole page takes WebKit about 10 s.
  for (const { width, classes } of [{ width: 320, classes: [CLASSES[0]] }, { width: 1280, classes: [rogue] }]) {
    for (const { id, stops } of classes) {
      const label = `${id} at ${width}px`;
      await openClass(page, id, width);
      await expect(page.locator(".opt-rows > li").first()).toBeVisible();
      await settled(page);
      await recordMarks(page);
      const state = () => page.evaluate(() => ({
        hash: location.hash,
        entries: history.length,
        focus: document.activeElement?.id || document.activeElement?.tagName,
      }));
      const before = await state();
      const names = stops.map(({ text }) => text);
      // Down to the end in steps of less than a section, then up again.
      const walk = (down: boolean) => page.evaluate(async (down) => {
        const frame = () => new Promise(requestAnimationFrame);
        const end = () => document.documentElement.scrollHeight - innerHeight;
        while (down ? scrollY < end() - 1 : scrollY > 0) {
          scrollBy(0, down ? 120 : -120);
          await frame();
        }
        await frame();
        await frame();
      }, down);
      await walk(true);
      expect((await markLog(page)).marks, label).toEqual(names.slice(1));
      await expect(marked(page), label).toHaveCount(1);
      // The row shows the marked stop, also where the stops do not fit.
      await expect(marked(page), label).toBeInViewport({ ratio: 0.99 });
      await walk(false);
      const log = await markLog(page);
      expect(log.marks, label).toEqual([...names.slice(1), ...names.slice(0, -1).reverse()]);
      await expect(marked(page), label).toBeInViewport({ ratio: 0.99 });
      expect(log.announced, label).toBe(0);
      expect(await state(), label).toEqual(before);
    }
  }
});

test("A tapped stop is marked at once and without the stops between, also with reduced motion", async ({ page }) => {
  await installLibrary(page);
  for (const reducedMotion of ["no-preference", "reduce"] as const) {
    await page.emulateMedia({ reducedMotion });
    for (const width of WIDTHS) {
      await openClass(page, WIZARD, width);
      await expect(page.locator(".opt-rows > li").first()).toBeVisible();
      await settled(page);
      // Spells and Favored are the last stops, and Favored has too little under it to stay the
      // section at the reading line.
      for (const { name, text, slug } of [SPELLS, TABLE, FAVORED, OVERVIEW, ARCHETYPES, FEATURES]) {
        const label = `${name} at ${width}px, ${reducedMotion}`;
        await recordMarks(page);
        await stop(page, name).click();
        await expect.poll(() => page.evaluate(() => location.hash), label).toBe(`#/entry/${WIZARD}${slug && `?s=${slug}`}`);
        await settled(page);
        await settled(page);
        expect((await markLog(page)).marks, label).toEqual([text]);
        await expect(stop(page, name), label).toHaveAttribute("aria-current", "true");
      }
      // The reader scrolls away by hand, and the mark leaves the tapped stop.
      await page.evaluate(() => scrollTo(0, 0));
      await expect(stop(page, "Overview")).toHaveAttribute("aria-current", "true");
      // The address still names Features. A tap on it goes back there.
      expect(await page.evaluate(() => location.hash)).toBe(`#/entry/${WIZARD}?s=features`);
      await stop(page, "Features").click();
      await expect(stop(page, "Features")).toHaveAttribute("aria-current", "true");
      await expectAtTop(page, "features");
      await page.evaluate(() => scrollTo(0, 0));
      await expect(stop(page, "Overview")).toHaveAttribute("aria-current", "true");
      // A reload keeps the reader's place, not the section that the address names (#1066).
      await page.reload();
      await expect(page.locator(".opt-rows > li").first()).toBeVisible();
      await settled(page);
      expect(await scrollY(page)).toBe(0);
      await expect(stop(page, "Overview")).toHaveAttribute("aria-current", "true");
    }
  }
});

test("Back to the plain address marks the section at the offset it returns to", async ({ page }) => {
  await installLibrary(page);
  for (const width of WIDTHS) {
    // From another page, so that the Wizard is a new history entry each time.
    await page.goto("#/books");
    await expect(page.locator("#book-find")).toBeVisible();
    await openClass(page, WIZARD, width);
    await expect(page.locator(".opt-rows > li").first()).toBeVisible();
    const y = await section(page, "archetypes").evaluate((el) => {
      scrollTo(0, el.getBoundingClientRect().top + scrollY + 400);
      return Math.round(scrollY);
    });
    await expect(stop(page, "Archetypes")).toHaveAttribute("aria-current", "true");
    // A real press. `click()` first scrolls the link into view, and in WebKit that moves the page
    // by the 4 px of the link's scroll margin, which a press, `focus()` and Tab do not.
    await stop(page, "Class Table").evaluate((el: HTMLElement) => { el.closest("ul")!.scrollLeft = el.offsetLeft; });
    const box = (await stop(page, "Class Table").boundingBox())!;
    await page.mouse.click(box.x + box.width / 2, box.y + box.height / 2);
    await expectAtTop(page, "table");
    await page.goBack();
    await expect.poll(() => scrollY(page)).toBe(y);
    await expect(stop(page, "Archetypes")).toHaveAttribute("aria-current", "true");
    expect(await page.evaluate(() => location.hash)).toBe(`#/entry/${WIZARD}`);
  }
});

test("The row does not move under a pointer, so a press on a partly visible stop reaches it", async ({ page }) => {
  await installLibrary(page);
  await openClass(page, WIZARD, 320);
  await expect(page.locator(".opt-rows > li").first()).toBeVisible();
  // At the usual size every stop can fit in a narrow font, and then the row cannot scroll.
  await page.evaluate(() => { document.documentElement.style.fontSize = "200%"; });
  const readFeatures = async () => {
    await section(page, "features").evaluate((el) => scrollTo(0, el.getBoundingClientRect().top + scrollY + 600));
    await expect(stop(page, "Features")).toHaveAttribute("aria-current", "true");
  };
  await readFeatures();
  const row = switcher(page).locator("ul");
  const rowLeft = () => row.evaluate((el) => el.scrollLeft);
  // Only the first 12 px of Archetypes are in the row.
  await stop(page, "Archetypes").evaluate((el: HTMLElement) => {
    const list = el.closest("ul")!;
    list.scrollLeft = el.offsetLeft + 12 - list.clientWidth;
  });
  const aimed = await rowLeft();
  expect(aimed).toBeGreaterThan(0);
  const box = (await stop(page, "Archetypes").boundingBox())!;
  await page.mouse.move(box.x + 6, box.y + box.height / 2);
  await page.mouse.down();
  await settled(page);
  expect(await rowLeft()).toBe(aimed);
  await page.mouse.up();
  await expect.poll(() => page.evaluate(() => location.hash)).toBe(`#/entry/${WIZARD}?s=archetypes`);
  await expectAtTop(page, "archetypes");
  // The click is over, so the row shows the whole of the chosen stop.
  await expect(stop(page, "Archetypes")).toBeInViewport({ ratio: 0.99 });

  // The page scrolls while the pointer is still on the bar: the mark moves, and the row waits.
  // The row is at its end, where Features is out of view.
  await row.evaluate((el) => { el.scrollLeft = el.scrollWidth; });
  const resting = await rowLeft();
  await readFeatures();
  await settled(page);
  expect(await rowLeft()).toBe(resting);
  await page.mouse.move(150, 500);
  await expect(stop(page, "Features")).toBeInViewport({ ratio: 0.99 });
  expect(await rowLeft()).toBeLessThan(resting);
});

test("At 320 px with 200% text the bar is one row and every stop can be reached", async ({ page }) => {
  await installLibrary(page);
  await openClass(page, WIZARD, 320);
  await page.evaluate(() => { document.documentElement.style.fontSize = "200%"; });
  const { stops } = CLASSES[0];
  for (const { name, slug } of stops) {
    await stop(page, name).click();
    await expect.poll(() => page.evaluate(() => location.hash)).toBe(`#/entry/${WIZARD}${slug && `?s=${slug}`}`);
    await expect(stop(page, name)).toHaveAttribute("aria-current", "true");
    // At the top of the page the bar is under the summary card, below the first screen.
    if (slug) await expect(stop(page, name)).toBeInViewport({ ratio: 0.99 });
    expect((await stop(page, name).boundingBox())!.height, name).toBeGreaterThanOrEqual(44);
    if (slug) {
      // The heading is below the bar and above the bottom navigation.
      const bar = (await switcher(page).boundingBox())!;
      const heading = (await section(page, slug).boundingBox())!;
      expect(heading.y, name).toBeGreaterThanOrEqual(bar.y + bar.height - 1);
    }
  }
  const tops = await switcher(page).getByRole("link").evaluateAll((els) => els.map((el) => el.getBoundingClientRect().top));
  expect(new Set(tops).size).toBe(1);
  expect(await overflow(page)).toBeLessThanOrEqual(0);
});
