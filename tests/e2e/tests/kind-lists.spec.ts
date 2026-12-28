import type { Locator, Page } from "@playwright/test";
import { installedTest as test, expect, loadCorpus } from "./fixtures";
import { allSpellRows, count, expectOnStrip, installLibrary, levelHead, listStrip, openSearch, stripLink, waitResults, visibleWithout, spellChoices } from "./helpers";

// The lists of one kind (#1182) and the spell lists (#1041): the strip, the row of controls under
// it, the sheets of a phone, and the levels of a class as one list.

const corpus = loadCorpus();
const thirdParty = new Set<string>(
  corpus.catalog.sources.filter((row: any) => row.third_party).map((row: any) => row.id as string),
);
const activeIds = new Set(
  corpus.catalog.entries.filter((stub: any) => visibleWithout(stub, thirdParty)).map((stub: any) => stub.id as string),
);
const active = (kind: string): any[] =>
  [...corpus.entries.values()].filter((entry: any) => entry.kind === kind && activeIds.has(entry.id));
const hasCr = (entry: any, low: number, high: number) =>
  [entry.fields?.cr, ...(entry.stat_sets ?? []).map((set: any) => set.cr)]
    .some((cr) => cr && cr.twenty_fourths >= low * 24 && cr.twenty_fourths <= high * 24);
const wizard = (level: number) =>
  spellChoices(active("spell").filter((entry) =>
    entry.fields?.levels?.some((l: any) => l.class === "Wizard" && l.level === level)), (entry) => entry.id);

const PHONE = { width: 390, height: 844 };
const WIDE = { width: 1280, height: 800 };
const hashOf = (page: Page) => new URL(page.url()).hash;
const main = (page: Page) => page.locator("main");
const line = (page: Page) => main(page).locator(".list-count");
const sheet = (page: Page) => page.locator("dialog.tool-sheets[open]");
const overflow = (page: Page) =>
  page.evaluate(() => Math.max(document.documentElement.scrollWidth, document.body.scrollWidth) - innerWidth);
const top = (page: Page, selector: string) =>
  page.locator(selector).first().evaluate((el) => el.getBoundingClientRect().top);
const frames = (page: Page, n = 6) => page.evaluate(async (n) => {
  for (let i = 0; i < n; i++) await new Promise((done) => requestAnimationFrame(done));
}, n);

test("On a phone Creatures has three filter cells and More below the name, and rows without the book", async ({ page }) => {
  await page.setViewportSize(PHONE);
  await installLibrary(page);
  const creatures = active("creature");
  const dragons = creatures.filter((entry) => entry.fields?.creature_type === "dragon");
  await page.goto("#/browse/kind/creature");
  await expect(listStrip(page)).toBeHidden();
  const type = main(page).getByRole("button", { name: /^Type:/ });
  const controls = [
    type,
    main(page).getByRole("button", { name: "Terrain: Any" }),
    main(page).getByRole("button", { name: "CR: Any", exact: true }),
    main(page).getByRole("button", { name: "More filters", exact: true }),
  ];
  const middles: number[] = [];
  for (const control of controls) {
    await expect(control).toBeEnabled();
    const box = (await control.boundingBox())!;
    expect(Math.round(box.height)).toBeGreaterThanOrEqual(44);
    expect(box.x + box.width).toBeLessThanOrEqual(PHONE.width);
    middles.push(box.y + box.height / 2);
  }
  expect(Math.max(...middles) - Math.min(...middles)).toBeLessThan(3);
  const row = main(page).locator(".kind-row").first();
  await expect(row.locator(".row-cr")).toHaveText(/^CR /);
  await expect(row.locator(".row-tag")).toBeVisible();
  await expect(row.locator(".row-source")).toBeHidden();
  expect(await overflow(page)).toBeLessThanOrEqual(0);

  // One type: the rows say the size instead, and Back undoes the choice.
  await type.click();
  await sheet(page).getByRole("checkbox", { name: `Type Dragon, ${count(dragons.length)} creatures` }).check();
  await sheet(page).getByRole("button", { name: `Show ${count(dragons.length)} creatures` }).click();
  await expect.poll(() => hashOf(page)).toBe("#/browse/kind/creature?facet=creature_type:dragon");
  await expect(type).toHaveAccessibleName("Type: Dragon");
  await expect(line(page)).toHaveText(`${count(dragons.length)} of ${count(creatures.length)} creatures · Reset filters`);
  await expect(row.locator(".row-size")).toBeVisible();
  await expect(row.locator(".row-tag")).toBeHidden();
  await page.goBack();
  await expect(type).toHaveAccessibleName("Type: Any");
});

test("CR is chosen from a grid: two presses are a range, and the sheet applies it as one step of Back", async ({ page }) => {
  await page.setViewportSize(PHONE);
  await installLibrary(page);
  const wanted = active("creature").filter((entry) => hasCr(entry, 5, 7));
  await page.goto("#/browse/kind/creature");
  await main(page).getByRole("button", { name: "CR: Any", exact: true }).click();
  const grid = sheet(page).getByRole("group", { name: "Challenge rating" });
  await expect(grid.getByRole("button")).toHaveCount(35);
  const cells = await grid.getByRole("button").evaluateAll((all) => all.map((el) => el.getBoundingClientRect()).map((box) => Math.min(box.width, box.height)));
  expect(Math.min(...cells)).toBeGreaterThanOrEqual(43.9);
  await grid.getByRole("button", { name: /^CR 5, / }).click();
  await grid.getByRole("button", { name: /^CR 7, / }).click();
  await expect(grid.locator("[aria-pressed=true]")).toHaveCount(3);
  // The list waits for the button, which says how many rows it leaves.
  expect(hashOf(page)).toBe("#/browse/kind/creature");
  await sheet(page).getByRole("button", { name: `Show ${count(wanted.length)} creatures`, exact: true }).click();
  await expect(sheet(page)).toHaveCount(0);
  await expect.poll(() => hashOf(page)).toBe("#/browse/kind/creature?facet=cr:5&facet=cr:6&facet=cr:7");
  await expect(main(page).getByRole("button", { name: "CR: 5 to 7", exact: true })).toBeVisible();
  await expect(line(page)).toContainText(`${count(wanted.length)} of `);
  await page.goBack();
  await expect.poll(() => hashOf(page)).toBe("#/browse/kind/creature");
  await expect(line(page)).toHaveText(`${count(active("creature").length)} creatures`);
});

test("Forced colors keep a CR range, the active tab and a size distinct from keyboard focus", async ({ page, browserName }) => {
  test.skip(browserName !== "chromium", "Chromium emulates forced colors");
  await page.setViewportSize(PHONE);
  await installLibrary(page);
  await page.goto("#/browse/kind/creature");
  await main(page).getByRole("button", { name: "CR: Any", exact: true }).press("Enter");
  const dialog = sheet(page);
  const rating = (value: number) => dialog.getByRole("button", { name: new RegExp(`^CR ${value},`) });
  await rating(5).press("Space");
  await rating(7).press("Space");
  await page.keyboard.press("Shift+Tab");
  await expect(rating(6)).toBeFocused();
  for (const colorScheme of ["light", "dark"] as const) {
    await page.emulateMedia({ colorScheme });
    await expect(rating(6)).toHaveCSS("outline-style", "solid");
    await expect.poll(() => rating(6).evaluate(el => {
      const style = getComputedStyle(el);
      return style.outlineColor === style.color && style.color !== style.backgroundColor;
    })).toBe(true);
  }
  await page.emulateMedia({ forcedColors: "active" });
  await page.keyboard.press("Tab");
  await page.keyboard.press("Tab");
  await expect(rating(8)).toBeFocused();
  await expect(rating(8)).toHaveCSS("outline-style", "solid");
  await expect(rating(8).locator("span").first()).toHaveCSS("text-decoration-line", "none");
  for (const value of [5, 6, 7]) {
    await expect(rating(value)).toHaveAttribute("aria-pressed", "true");
    await expect(rating(value).locator("span").first()).toHaveCSS("text-decoration-line", "underline");
  }
  await expect(dialog.locator('.named-field[aria-pressed="true"] small')).toHaveCSS("text-decoration-line", "underline");
  await page.keyboard.press("Escape");
  await main(page).getByRole("button", { name: "More filters", exact: true }).click();
  const size = dialog.getByRole("group", { name: "Size", exact: true });
  await size.getByRole("button", { name: "Large", exact: true }).click();
  await expect(size.getByRole("button", { name: "Large", exact: true })).toHaveCSS("text-decoration-line", "underline");
  await expect(size.getByRole("button", { name: "Small", exact: true })).toHaveCSS("text-decoration-line", "none");
  await page.keyboard.press("Escape");
  await expect(dialog).toHaveCount(0);
  await page.setViewportSize(WIDE);
  const cr = main(page).locator("#creature-cr[aria-expanded]");
  await cr.press("Enter");
  await expect(main(page).locator(".creature-panel :focus")).toHaveCount(1);
  await expect(cr).toHaveAttribute("aria-expanded", "true");
  await expect.poll(() => cr.evaluate(el => getComputedStyle(el, "::after").borderBottomWidth)).toBe("2px");
});

test("The Filter sheet holds the other filters, the order and the books, and Escape drops the draft", async ({ page }) => {
  await page.setViewportSize(PHONE);
  await installLibrary(page);
  await page.goto("#/browse/kind/creature");
  const open = main(page).getByRole("button", { name: /^More filters/ });
  await open.click();
  await expect(sheet(page).getByRole("heading", { name: "Filter creatures" })).toBeVisible();
  await sheet(page).getByRole("group", { name: "Size" }).getByRole("button", { name: "Large" }).click();
  await page.keyboard.press("Escape");
  await expect(sheet(page)).toHaveCount(0);
  await expect(open).toBeFocused();
  expect(hashOf(page)).toBe("#/browse/kind/creature");

  await open.click();
  await expect(sheet(page).getByRole("group", { name: "Size" }).getByRole("button", { name: "Large" })).toHaveAttribute("aria-pressed", "false");
  await sheet(page).getByRole("group", { name: "Size" }).getByRole("button", { name: "Large" }).click();
  await sheet(page).getByRole("group", { name: "Order" }).getByRole("button", { name: "Lowest CR" }).click();
  // A long field opens over the sheet, and Done comes back to it.
  await sheet(page).getByRole("button", { name: /^Books/ }).click();
  await sheet(page).getByRole("button", { name: "Done" }).click();
  await sheet(page).getByRole("button", { name: /^Show [\d,]+ creatures/ }).click();
  await expect(open).toHaveAccessibleName("More filters, 1 in use");
  await main(page).getByRole("button", { name: "Type: Any" }).click();
  await sheet(page).getByRole("checkbox", { name: /^Type Undead, / }).check();
  await sheet(page).getByRole("checkbox", { name: /^Type Dragon, / }).check();
  const wanted = active("creature").filter((entry) =>
    ["undead", "dragon"].includes(entry.fields?.creature_type) && entry.fields?.size?.trim().toLowerCase() === "large");
  await sheet(page).getByRole("button", { name: `Show ${count(wanted.length)} creatures`, exact: true }).click();
  await expect.poll(() => hashOf(page)).toContain("sort=cr");
  await expect(main(page).getByRole("button", { name: "Type: 2 types" })).toBeVisible();
  await expect(line(page)).toContainText(`${count(wanted.length)} of `);
  await expect(main(page).locator(".letter-head").first()).toHaveText(/^CR /);
});

test("Named fields keep a draft across tabs, count a union once and apply one step of Back", async ({ page }) => {
  await page.setViewportSize(PHONE);
  await installLibrary(page);
  await page.goto("#/browse/kind/feat");
  const field = main(page).locator(".named-fields").getByRole("button", { name: /^Type/ });
  await expect(field).toHaveAccessibleName("Type Any");
  await field.press("Enter");
  const combat = sheet(page).getByRole("checkbox", { name: /^Type Combat, / });
  await combat.check();
  await expect(combat).toBeFocused();
  await sheet(page).getByRole("checkbox", { name: /^Type Teamwork, / }).check();
  const wanted = active("feat").filter((entry) =>
    entry.fields.feat_types?.some((t: string) => ["Combat", "Teamwork"].includes(t)));
  const show = sheet(page).getByRole("button", { name: `Show ${count(wanted.length)} feats`, exact: true });
  await expect(show).toBeVisible();
  await sheet(page).getByRole("button", { name: "Book Any" }).click();
  await sheet(page).getByRole("searchbox", { name: "Find a book" }).fill("core rule");
  await sheet(page).getByRole("checkbox", { name: /^Book Core Rulebook, / }).check();
  await expect(show).toHaveCount(0);
  await sheet(page).getByRole("button", { name: "Clear" }).click();
  await expect(show).toBeVisible();
  await sheet(page).getByRole("button", { name: /^Type Combat or Teamwork/ }).click();
  await expect(combat).toBeChecked();
  expect(hashOf(page)).toBe("#/browse/kind/feat");
  await show.click();
  await expect.poll(() => hashOf(page)).toBe("#/browse/kind/feat?facet=feat_type:Combat&facet=feat_type:Teamwork");
  await expect(field).toHaveAccessibleName("Type Combat or Teamwork");
  await expect(field).toBeFocused();
  await expect(line(page)).toContainText(`${count(wanted.length)} of `);
  await page.goBack();
  await expect(field).toHaveAccessibleName("Type Any");
  await field.click();
  await combat.check();
  await page.keyboard.press("Escape");
  await expect(field).toBeFocused();
  await field.click();
  await expect(combat).not.toBeChecked();
  await page.goBack();
  await expect(sheet(page)).toHaveCount(0);
  await expect(field).toBeFocused();
});

test("A draft survives a resize to the wide column and applies once", async ({ page }) => {
  await page.setViewportSize(PHONE);
  await installLibrary(page);
  await page.goto("#/browse/kind/feat");
  await page.getByRole("button", { name: "Type Any" }).click();
  const combat = sheet(page).getByRole("checkbox", { name: /^Type Combat, / });
  await combat.check();
  await page.setViewportSize(WIDE);
  await expect(listStrip(page)).toBeVisible();
  await expect(combat).toBeChecked();
  await sheet(page).getByRole("button", { name: "Book Any" }).click();
  await sheet(page).getByRole("button", { name: "Type Combat" }).click();
  await expect(combat).toBeChecked();
  expect(hashOf(page)).toBe("#/browse/kind/feat");
  await sheet(page).getByRole("button", { name: /^Show [\d,]+ feats$/ }).click();
  await expect(sheet(page)).toHaveCount(0);
  await expectOnStrip(page, "Combat");
  await expect(page).toHaveURL(/facet=feat_type:Combat$/);
  await page.goBack();
  await expectOnStrip(page, "All");
});

test("Opening Kind before the typing delay keeps the new query after dismissal", async ({ page }) => {
  await page.setViewportSize(PHONE);
  await installLibrary(page);
  await page.goto("#/search");
  const kind = main(page).locator(".part-choice button");
  // Type and open in the same turn so the 250 ms timer cannot win on a busy runner.
  await kind.evaluate((button: HTMLButtonElement) => {
    const input = document.querySelector<HTMLInputElement>("#search-input")!;
    input.value = "f";
    input.dispatchEvent(new Event("input", { bubbles: true }));
    button.click();
  });
  await expect(sheet(page)).toBeVisible();
  await waitResults(page, "f");
  await sheet(page).getByRole("button", { name: "Close" }).click();
  await expect(sheet(page)).toHaveCount(0);
  await expect(kind).toBeFocused();
  await expect(page).toHaveURL(/#\/search\?q=f$/);
  await expect(page.locator("#search-input")).toHaveValue("f");
  await waitResults(page, "f");
});

test("Tab and Shift+Tab stay in the Kind sheet and Escape returns to Kind", async ({ page }) => {
  await page.setViewportSize(PHONE);
  await installLibrary(page);
  await openSearch(page, { keyboard: true });
  await page.keyboard.type("fire");
  await waitResults(page, "fire");
  const kind = main(page).locator(".part-choice button");
  const title = sheet(page).getByRole("heading", { name: "Kinds" });
  const links = sheet(page).getByRole("link");
  const all = sheet(page).getByRole("link", { name: /^All / });
  const close = sheet(page).getByRole("button", { name: "Close" });
  const focused = async (control: Locator) => {
    await expect(control).toBeFocused();
    await expect(control).toBeInViewport({ ratio: 0.99 });
    await expect(control).toHaveCSS("outline-style", "solid");
  };
  for (const size of ["100%", "200%"]) {
    await page.evaluate(size => { document.documentElement.style.fontSize = size; }, size);
    await kind.press("Enter");
    await focused(title);
    await page.keyboard.press("Tab");
    await focused(all);
    await page.keyboard.press("Shift+Tab");
    await focused(close);
    await page.keyboard.press("Escape");
    await focused(kind);

    await page.keyboard.press("Enter");
    await focused(title);
    await page.keyboard.press("Shift+Tab");
    await focused(close);
    // Move the list to its far end before wrapping, so All has to scroll back into view.
    await page.keyboard.press("Shift+Tab");
    await focused(links.last());
    await page.keyboard.press("Tab");
    await focused(close);
    await page.keyboard.press("Tab");
    await focused(all);
    await page.keyboard.press("Tab");
    await focused(links.nth(1));
    await page.keyboard.press("Shift+Tab");
    await focused(all);
    await page.keyboard.press("Escape");
    await focused(kind);
  }
});

test("Wrapped fields clear keyboard focus and leave room to read at 200% text", async ({ page }) => {
  await page.setViewportSize({ width: 320, height: 844 });
  await installLibrary(page);
  await page.goto("#/browse/kind/feat?facet=feat_type:Item%20Creation&facet=feat_type:Metamagic");
  const bar = main(page).locator(".named-fields");
  const label = bar.getByText("Item Creation or Metamagic", { exact: true });
  await expect(label).toBeVisible();
  // Measure the value itself. A tall field can still have a single line.
  await expect.poll(() => label.evaluate(el =>
    el.getBoundingClientRect().height / parseFloat(getComputedStyle(el).lineHeight),
  )).toBeGreaterThan(1.5);
  const rows = main(page).locator(".entry-list a");
  await expect.poll(async () => {
    const height = (await bar.boundingBox())!.height;
    const margin = await rows.first().evaluate(el => parseFloat(getComputedStyle(el).scrollMarginTop));
    return margin >= height - 1;
  }).toBe(true);
  await rows.nth(14).focus();
  for (let step = 0; step < 10; step++) {
    await page.keyboard.press("Shift+Tab");
    const bottom = (await bar.boundingBox())!;
    expect(await page.evaluate(() => document.activeElement!.getBoundingClientRect().top))
      .toBeGreaterThanOrEqual(bottom.y + bottom.height - 1);
  }
  await page.setViewportSize({ width: 320, height: 640 });
  await page.evaluate(() => { document.documentElement.style.fontSize = "200%"; });
  for (const kind of ["feat", "spell"]) {
    if (kind === "spell") await page.goto("#/browse/kind/spell");
    await expect(bar).toContainText(kind === "spell" ? "School" : "Item Creation or Metamagic");
    await expect.poll(() => page.evaluate(() => {
      scrollTo(0, 3000);
      const covered = ["header.app-header", ".named-fields", 'nav[aria-label="Primary"]'].map(selector => {
        const box = document.querySelector(selector)!.getBoundingClientRect();
        return Math.max(0, Math.min(box.bottom, innerHeight) - Math.max(box.top, 0));
      });
      return 1 - covered.reduce((sum, height) => sum + height, 0) / innerHeight;
    })).toBeGreaterThanOrEqual(0.6);
    await expect(bar).not.toBeInViewport();
  }
});

test("Phone pickers switch Search kinds and book sections immediately and keep their addresses", async ({ page }) => {
  await page.setViewportSize(PHONE);
  await installLibrary(page);
  await page.goto("#/search?q=fire");
  await waitResults(page, "fire");
  const field = main(page).locator(".part-choice button");
  await expect(field).toHaveAccessibleName(/^Kind All kinds [\d,]+$/);
  await page.evaluate(() => scrollBy(0, 720));
  await expect.poll(() => top(page, ".results-region")).toBeLessThan(0);
  await field.click();
  await expect(sheet(page).locator("[aria-current]")).toHaveAccessibleName(/^All /);
  const spells = sheet(page).getByRole("link", { name: /^Spells / });
  const count = await spells.locator(".jump-count").innerText();
  await spells.press("Enter");
  await expect(sheet(page)).toHaveCount(0);
  await expect(field).toHaveAccessibleName(`Kind Spells ${count}`);
  await expect(field).toBeFocused();
  await expect(page.locator("#filter-btn-book")).toBeVisible();
  await expect.poll(() => page.evaluate(() => {
    const bottom = document.querySelector(".part-choice")!.getBoundingClientRect().bottom;
    return document.querySelector(".search-menus .filter-btn")!.getBoundingClientRect().top - bottom;
  })).toBeGreaterThanOrEqual(-1);
  await expect(page).toHaveURL(/kind=spell/);
  await page.goBack();
  await expect(field).toHaveAccessibleName(/^Kind All kinds /);
  await page.goto("#/browse/book/core-rulebook");
  await expect(field).toHaveAccessibleName(/^Section Chapters /);
  await field.click();
  await expect(sheet(page).locator("[aria-current]")).toHaveAccessibleName(/^Chapters /);
  await sheet(page).getByRole("link", { name: /^Feats / }).click();
  await expect(sheet(page)).toHaveCount(0);
  await expect(page).toHaveURL(/kind=feat/);
  await expect(field).toHaveAccessibleName(/^Section Feats /);
  await expect(field).toBeFocused();
  await page.goBack();
  await expect(field).toHaveAccessibleName(/^Section Chapters /);
});

test("Kind and Section keep the sheet and its history when the wide column replaces the opener", async ({ page }) => {
  await installLibrary(page);
  const steps = () => page.evaluate(() => history.state?.searchSteps);
  for (const book of [false, true]) {
    for (const close of ["Back", "Escape"]) {
      await page.setViewportSize(PHONE);
      await page.goto("#/browse/kind/feat");
      await expect(main(page).locator(".named-fields")).toBeVisible();
      if (book) {
        await page.goto("#/browse/book/core-rulebook");
      } else {
        await openSearch(page);
        await page.locator("#search-input").fill("fire");
        await waitResults(page, "fire");
      }
      const before = hashOf(page);
      const distance = await steps();
      if (!book) expect(distance).toBeGreaterThan(0);
      await main(page).locator(".part-choice button").click();
      await expect(sheet(page)).toBeVisible();
      await page.setViewportSize(WIDE);
      const rail = page.locator(book ? ".book-parts > .book-strip" : ".search-strip");
      await expect(rail).toBeVisible();
      await expect(sheet(page).locator("[aria-current]")).toBeVisible();
      if (!book) expect(await steps()).toBe(distance);
      if (close === "Back") await page.goBack();
      else await page.keyboard.press("Escape");
      await expect(sheet(page)).toHaveCount(0);
      await expect.poll(() => page.evaluate(() => !!history.state?.dialog)).toBe(false);
      await expect(book ? rail : page.locator("#search-input")).toBeFocused();
      expect(hashOf(page)).toBe(before);
      if (book) {
        await page.goBack();
      } else {
        expect(await steps()).toBe(distance);
        await page.keyboard.press("Escape");
      }
      await expect.poll(() => hashOf(page)).toBe("#/browse/kind/feat");
    }
  }
});

test("Wizard level headings stay handy when compact and scroll away at 200% text", async ({ page }) => {
  await page.setViewportSize(PHONE);
  await installLibrary(page);
  await page.goto("#/spells/Wizard");
  const heading = levelHead(page, 3);
  await expect(heading).toBeVisible();
  await allSpellRows(page);
  const row = main(page).locator(".level-group:has(#level-3) .spell-name").nth(32);
  // Make just the next heading wrap. Its rows must lose their clearance without
  // changing the space reserved for this compact heading.
  const next = levelHead(page, 4).locator(".level-pick");
  await next.evaluate(el => { el.style.flexBasis = "100%"; });
  const margin = (level: number) => main(page).locator(`.level-group:has(#level-${level}) .spell-name`)
    .first().evaluate(el => parseFloat(getComputedStyle(el).scrollMarginTop));
  const height = (await heading.boundingBox())!.height;
  await expect.poll(async () => (await margin(3)) - (await margin(4))).toBeGreaterThanOrEqual(height - 1);
  await next.evaluate(el => { el.style.flexBasis = ""; });
  for (const large of [false, true]) {
    if (large) {
      await page.setViewportSize({ width: 320, height: 640 });
      await page.evaluate(() => { document.documentElement.style.fontSize = "200%"; });
    }
    await frames(page);
    await row.evaluate(el => el.scrollIntoView({ block: "center" }));
    await row.focus();
    await expect(row).toBeFocused();
    if (large) await expect(heading).not.toBeInViewport();
    else await expect(heading.locator(".level-pick")).toBeInViewport();
    const bounds = await heading.evaluate(el => {
      const top = Math.max(0, el.getBoundingClientRect().bottom,
        document.querySelector("header.app-header")!.getBoundingClientRect().bottom);
      const bottom = document.querySelector('nav[aria-label="Primary"]')!.getBoundingClientRect().top;
      return { top, bottom, free: (bottom - top) / innerHeight };
    });
    expect(bounds.free).toBeGreaterThanOrEqual(0.6);
    const box = (await row.boundingBox())!;
    expect(box.y).toBeGreaterThanOrEqual(bounds.top);
    expect(box.y + box.height).toBeLessThanOrEqual(bounds.bottom);
    expect(await overflow(page)).toBeLessThanOrEqual(1);
  }
});

test("On a phone the letters open from the heading of the group", async ({ page }) => {
  await page.setViewportSize(PHONE);
  await installLibrary(page);
  await page.goto("#/browse/kind/feat");
  await expect(main(page).getByRole("navigation", { name: "Jump to letter" })).toBeHidden();
  await main(page).getByRole("button", { name: "A to Z" }).click();
  await sheet(page).getByRole("link", { name: "Jump to P", exact: true }).click();
  await expect.poll(() => hashOf(page)).toBe("#/browse/kind/feat?l=P");
  const head = main(page).locator(".letter-head[tabindex]");
  await expect(head).toHaveText(/^P /);
  await expect(head).toBeInViewport();
  await page.goBack();
  await expect.poll(() => hashOf(page)).toBe("#/browse/kind/feat");
  await expect(head).toHaveText(/^A /);
});

test("On a wide screen the strip is a column, the menus stand in the row and the alphabet is one line", async ({ page }) => {
  await page.setViewportSize(WIDE);
  await installLibrary(page);
  await page.goto("#/browse/kind/feat");
  await expect(stripLink(page, "Combat")).toBeVisible();
  const [strip, rows] = [(await listStrip(page).boundingBox())!, (await main(page).locator(".entry-list").first().boundingBox())!];
  expect(strip.x + strip.width).toBeLessThan(rows.x);
  const letters = await main(page).locator(".letter-nav a").evaluateAll((all) => all.map((el) => Math.round(el.getBoundingClientRect().top)));
  expect(letters.length).toBeGreaterThan(20);
  expect(new Set(letters).size).toBe(1);
  await expect(main(page).locator(".kind-row .row-source").first()).toBeVisible();

  // The menu of the strip takes several types, and the address keeps them.
  await main(page).getByRole("button", { name: "Choose several" }).click();
  await main(page).getByRole("checkbox", { name: /^Type Combat, / }).check();
  await main(page).getByRole("checkbox", { name: /^Type Teamwork, / }).check();
  await expectOnStrip(page, "Combat", "Teamwork");
  await expect.poll(() => hashOf(page)).toBe("#/browse/kind/feat?facet=feat_type:Combat&facet=feat_type:Teamwork");

  // A book is a filter like the others.
  await page.goto("#/browse/kind/feat");
  await main(page).getByRole("button", { name: "Book: All books", exact: true }).click();
  await main(page).getByRole("checkbox", { name: /^Book Core Rulebook, / }).check();
  await expect.poll(() => hashOf(page)).toBe("#/browse/kind/feat?facet=book:core-rulebook");
  await expect(line(page)).toContainText(" of ");
});

test("A spell list goes on over its levels, and the heading jumps to a level and marks the one in view", async ({ page }) => {
  await page.setViewportSize(PHONE);
  await installLibrary(page);
  await page.goto("#/spells/Wizard");
  await expect(main(page).getByRole("heading", { level: 1, name: "Wizard spells" })).toBeVisible();
  await allSpellRows(page);
  const heads = await main(page).locator(".level-head").allInnerTexts();
  expect(heads.map((text) => text.replace(/\s+/g, " ").trim())).toEqual(
    Array.from({ length: 10 }, (_, level) => `${level ? `Level ${level}` : "Cantrips"} ${count(wizard(level).length)} spells`));

  const pick = (n: number) => levelHead(page, n).locator(".level-pick");
  const jump = sheet(page).getByRole("button", { name: /^Level 3 / });
  await pick(0).click();
  await expect(sheet(page).locator(".single-choices button")).toHaveCount(10);
  await expect(sheet(page).locator("[aria-current]")).toHaveAccessibleName(/^Cantrips /);
  await jump.click();
  await expect.poll(() => hashOf(page)).toBe("#/spells/Wizard/3");
  await expect(levelHead(page, 3)).toBeFocused();
  const head = (await page.locator("header.app-header").boundingBox())!;
  await expect.poll(async () => (await top(page, "#level-3")) - head.y - head.height).toBeGreaterThanOrEqual(-1);
  expect((await top(page, "#level-3")) - head.y - head.height).toBeLessThan(40);

  // The mark follows the reader, and the address does not.
  await page.evaluate(() => scrollBy(0, document.getElementById("level-5")!.getBoundingClientRect().top + 100));
  await expect(pick(5)).toBeInViewport();
  await pick(5).click();
  await expect(sheet(page).locator("[aria-current]")).toHaveAccessibleName(/^Level 5 /);
  expect(hashOf(page)).toBe("#/spells/Wizard/3");
  await page.goBack();
  await expect(sheet(page)).toHaveCount(0);
  await expect(pick(5)).toBeFocused();
  // A previous level's sticky heading can be far below its first spell.
  await levelHead(page, 5).getByRole("button", { name: "Previous level" }).click();
  await expect.poll(() => hashOf(page)).toBe("#/spells/Wizard/4");
  await expect(levelHead(page, 4)).toBeFocused();
  await expect(page.locator("#level-4 + .spell-rows .spell-row").first()).toBeInViewport();
  await page.goBack();
  await expect.poll(() => hashOf(page)).toBe("#/spells/Wizard/3");
  await expect(pick(5)).toBeInViewport();
  // The same address again goes back to its heading.
  await pick(5).click();
  await jump.click();
  await expect(levelHead(page, 3)).toBeFocused();
  await page.goBack();
  await expect.poll(() => hashOf(page)).toBe("#/spells/Wizard");
  await levelHead(page, 0).getByRole("button", { name: "Next level" }).click();
  await expect(levelHead(page, 1)).toBeFocused();
  await levelHead(page, 1).getByRole("button", { name: "Previous level" }).click();
  await expect(levelHead(page, 0)).toBeFocused();
  await expect(main(page).locator(".level-head")).toHaveCount(10);

  // The title opens the list of another class, and Back returns.
  await page.evaluate(() => scrollTo(0, 0));
  await main(page).getByRole("button", { name: "Wizard spells" }).click();
  await sheet(page).getByRole("link", { name: /^Bard/ }).first().click();
  await expect.poll(() => hashOf(page)).toBe("#/spells/Bard");
  await expect(main(page).getByRole("heading", { level: 1, name: "Bard spells" })).toBeVisible();
  await expect(sheet(page)).toHaveCount(0);
  await page.goBack();
  await expect(main(page).getByRole("heading", { level: 1, name: "Wizard spells" })).toBeVisible();
});

test("The address of a level opens there, and the levels that arrive above do not move the page", async ({ page }) => {
  await page.setViewportSize(PHONE);
  await installLibrary(page);
  await page.goto("#/spells/Wizard/6");
  await expect(levelHead(page, 6)).toBeInViewport();
  const places = await page.evaluate(async () => {
    const seen: number[] = [];
    const until = performance.now() + 15_000;
    while (document.querySelector(".rows-to-come") && performance.now() < until) {
      await new Promise((done) => requestAnimationFrame(done));
      // The place that the reader sees is the one after the frame has been laid out.
      await new Promise((done) => setTimeout(done));
      seen.push(document.getElementById("level-6")!.getBoundingClientRect().top);
    }
    return seen;
  });
  await allSpellRows(page);
  expect(places.length).toBeGreaterThan(3);
  const settled = places.slice(2);
  expect(Math.max(...settled) - Math.min(...settled)).toBeLessThanOrEqual(2);

  // Back from a spell far down returns to the row that was left.
  const row = levelHead(page, 7).locator("xpath=following::a[contains(@class,'spell-name')][5]");
  await row.evaluate((el) => el.scrollIntoView({ block: "center" }));
  await frames(page);
  const [left, href] = [await row.evaluate((el) => el.getBoundingClientRect().top), await row.getAttribute("href")];
  await row.click();
  await expect(page.getByTestId("entry-title")).toBeVisible();
  await page.goBack();
  const same = page.locator(`main .spell-row a[href="${href}"]`).last();
  await expect.poll(async () => Math.abs((await levelHead(page, 7).locator("xpath=following::a[contains(@class,'spell-name')][5]").evaluate((el) => el.getBoundingClientRect().top)) - left)).toBeLessThanOrEqual(2);
  await expect(same).toBeAttached();
  await allSpellRows(page);
  expect(Math.abs((await row.evaluate((el) => el.getBoundingClientRect().top)) - left)).toBeLessThanOrEqual(2);
});

test("The name and the filters of a spell list work over all levels, and an old address with schools opens", async ({ page }) => {
  await page.setViewportSize(WIDE);
  await installLibrary(page);
  const all = Array.from({ length: 10 }, (_, level) => wizard(level)).flat();
  const schoolOf = (entry: any) => String(entry.fields?.school ?? "").toLowerCase().split(/[[(]/)[0].trim();
  const wanted = all.filter((entry) => ["evocation", "conjuration"].includes(schoolOf(entry)));
  await page.goto("#/spells/Wizard/3?school=evocation&school=conjuration");
  await expect(line(page)).toHaveText(`${count(wanted.length)} of ${count(all.length)} spells · Show all`);
  await expect(main(page).getByRole("button", { name: "School: 2 chosen", exact: true })).toBeVisible();
  await expect(levelHead(page, 3)).toBeInViewport();

  const named = wanted.filter((entry) => entry.title.toLowerCase().includes("fire"));
  await main(page).getByRole("searchbox", { name: "Find by name" }).fill("fire");
  await expect(line(page)).toContainText(`${count(named.length)} of `);
  await allSpellRows(page);
  await expect(main(page).locator(".spell-row:not(.mythic-row)")).toHaveCount(named.length);
  // A level without a row stays on the strip and leads nowhere.
  const empty = Array.from({ length: 10 }, (_, level) => level).find((level) =>
    !named.some((entry) => wizard(level).includes(entry)));
  if (empty !== undefined) {
    await expect(stripLink(page, empty ? `Level ${empty}` : "Cantrips")).toHaveAttribute("aria-disabled", "true");
    await expect(levelHead(page, empty)).toHaveCount(0);
  }
  await main(page).getByRole("link", { name: "Show all spells" }).click();
  await expect(line(page)).toHaveText(`${count(all.length)} spells`);
});

test("Large text and the smallest screen keep every control inside the page", async ({ page }) => {
  await page.setViewportSize({ width: 320, height: 640 });
  await installLibrary(page);
  for (const address of ["#/browse/kind/creature", "#/browse/kind/feat", "#/browse/kind/trait", "#/spells/Wizard/3"]) {
    for (const size of ["", "200%"]) {
      await page.evaluate((size) => { document.documentElement.style.fontSize = size; }, size);
      await page.goto(address);
      await expect(main(page).locator(".kind-row, .spell-row").first()).toBeVisible();
      await frames(page);
      expect(await overflow(page), `${address} ${size}`).toBeLessThanOrEqual(0);
      const cut = await main(page).locator(".kind-row > a, .list-head h1").evaluateAll((els) =>
        els.filter((el) => el.scrollWidth > el.clientWidth + 1 && getComputedStyle(el).display !== "inline").map((el) => el.textContent));
      expect(cut, `${address} ${size}`).toEqual([]);
    }
  }
});
