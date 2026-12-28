import type { Locator, Page } from "@playwright/test";
import fs from "node:fs";
import path from "node:path";
import { GENERATED, installedTest as test, expect, loadCorpus } from "./fixtures";
import { installLibrary, openManagedGroup, waitControlled, spellChoices } from "./helpers";

// The index of a class page (#1083, before it the section switcher of #170): the class, every part and
// every feature with its level, the options, archetypes and favored class options with their counts, and
// a link to the spell list. On a phone a sticky bar names the place on screen and opens the index as a
// panel; from 64rem the index is a column beside the text. The page is one document, so every part is in
// it; a row moves the page, records `?s=` or `?a=` in the address, and moves focus to the heading there.
// Expectations come from the compiled corpus.

const corpus = loadCorpus();
const entryOf = (id: string) => corpus.entries.get(id)!;

const WIZARD = "ref/class/wizard";
const FIGHTER = "ref/class/fighter";
const ARCANIST = "ref/class/arcanist";
const SHIFTER = "ref/class/shifter";
const ROGUE = "ref/class/rogue";
type Part = { text: string; slug: string; anchor?: string };
const FAVORED: Part = { text: "Favored class options", slug: "favored-class-bonuses" };
const TABLE: Part = { text: "Class table", slug: "table" };
const SPELL_TABLE: Part = { text: "Spell table", slug: "spell-table" };
const FEATURES: Part = { text: "Class features", slug: "features" };
const ARCHETYPES: Part = { text: "Archetypes", slug: "archetypes" };
const SPELLS = { text: "Spell list", slug: "spells" };
/** The class itself: the row for the top of the page. */
const topOf = (id: string): Part => ({ text: entryOf(id).title, slug: "" });
const optionGroups: any[] = JSON.parse(
  fs.readFileSync(path.join(GENERATED, corpus.version, "option-groups.json"), "utf8"),
).groups;
const optionsIn = (id: string) => optionGroups.some((group) => group.classes.includes(id));
/** The Options row: the one group by its name, or `Options`. */
function optionsOf(id: string): Part {
  const groups = optionGroups.filter((group) => group.classes.includes(id));
  return { text: groups.length === 1 ? groups[0].label : "Options", slug: "options" };
}
const CLASSES = [
  { id: WIZARD, parts: [topOf(WIZARD), TABLE, SPELL_TABLE, FEATURES, optionsOf(WIZARD), ARCHETYPES, FAVORED], casts: true },
  { id: FIGHTER, parts: [topOf(FIGHTER), TABLE, FEATURES, ARCHETYPES, FAVORED], casts: false },
  { id: ARCANIST, parts: [topOf(ARCANIST), TABLE, SPELL_TABLE, FEATURES, optionsOf(ARCANIST), ARCHETYPES, FAVORED], casts: true },
];
const WIDTHS = [390, 1280];

const button = (page: Page) => page.locator("#page-index-button");
const panel = (page: Page) => page.locator("#page-index-panel");
const rowNames = (page: Page) => panel(page).locator("a > span:first-child");
/** A row of the index by its printed name, with the ability tag and without the level or count. */
const row = (page: Page, name: string) =>
  panel(page).locator("a").filter({ has: page.locator("> span:first-child", { hasText: exactly(name) }) });
const exactly = (text: string) => new RegExp(`^${text.replace(/[.*+?^${}()|[\]\\]/g, "\\$&")}$`);
const spellBox = (page: Page) => page.locator("nav.spell-box");
const isPhone = async (page: Page) => (await page.evaluate(() => innerWidth)) < 1024;
const hash = (page: Page) => page.evaluate(() => location.hash);

/** A press on the bar at its point, as a finger makes it. `click()` scrolls the page a few pixels first,
 * because the scroll padding of the page counts the bar as covered. */
async function press(page: Page) {
  const box = await button(page).boundingBox();
  const { height } = page.viewportSize()!;
  if (box && box.y >= 0 && box.y + box.height < height - 60) {
    await page.mouse.click(box.x + box.width / 2, box.y + box.height / 2);
  } else {
    await button(page).click();
  }
}

/** Opens the panel on a phone. From 64rem the index is always there. */
async function openIndex(page: Page) {
  if (!(await isPhone(page)) || (await button(page).getAttribute("aria-expanded")) === "true") return;
  await press(page);
  await expect(panel(page)).toBeVisible();
}

async function choose(page: Page, name: string) {
  await openIndex(page);
  await row(page, name).click();
}

/** The current row, by its printed name. The bar of a phone names it too, with the part it is in. */
async function expectCurrent(page: Page, name: string, label = name) {
  const current = panel(page).locator('a[aria-current="true"]');
  await expect(current.locator("> span:first-child"), label).toHaveText(name);
  await expect(current, label).toHaveCount(1);
  if (await isPhone(page)) await expect(button(page), label).toContainText(name);
}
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

/** The bottom of the masthead: the line the bar sticks to. */
const headerBottom = (page: Page) =>
  page.locator("header.app-header").evaluate((el) => Math.round(el.getBoundingClientRect().bottom));

/** The bottom of what covers the top of the view: the bar of a phone, or the masthead. */
const covered = async (page: Page) =>
  (await isPhone(page))
    ? button(page).locator("..").evaluate((el) => Math.round(el.getBoundingClientRect().bottom))
    : headerBottom(page);

/** Waits until a section's heading sits below the sticky bar and in the upper part of the view. */
async function expectAtTop(page: Page, slug: string, { exact = true } = {}) {
  const heading = section(page, slug);
  await expect(heading).toBeVisible();
  await expect
    .poll(async () => {
      const bar = await covered(page);
      const y = await top(heading);
      return y >= bar - 1 && (exact ? y < bar + 120 : y < (await page.evaluate(() => innerHeight)));
    })
    .toBe(true);
}

/** The features of a class in the order of its text: the headings one level below the parts, under
 * `Class Features`, with the level that the data gives. */
function featureRows(id: string): { name: string; level: string }[] {
  const entry = entryOf(id);
  const headings = entry.body.filter((block: any) => block.t === "heading");
  const top = Math.min(...headings.map((block: any) => block.level));
  const start = featuresStart(id);
  const from = headings.findIndex((block: any) => block.level === top && inlineText(block.content).trim() === start);
  const rest = headings.slice(from + 1);
  const end = rest.findIndex((block: any) => block.level === top);
  return rest
    .slice(0, end < 0 ? undefined : end)
    .filter((block: any) => block.level === top + 1)
    .map((block: any) => {
      const fact = entry.fields.features.find((feature: any) => feature.anchor === block.anchor);
      return { name: inlineText(block.content).replace(/\s+/g, " ").trim(), level: fact?.level ? `Level ${fact.level}` : "" };
    });
}

test("The index lists every part and every feature with its level, and the whole text stays in the page", async ({ page }) => {
  await installLibrary(page);
  for (const { id, parts, casts } of CLASSES) {
    for (const width of WIDTHS) {
      await openClass(page, id, width);
      const label = `${id} at ${width}px`;
      // On a phone the panel is closed and the bar says where the page is.
      if (width === 390) {
        await expect(panel(page), label).toBeHidden();
        await expect(button(page), label).toHaveAttribute("aria-expanded", "false");
      } else {
        await expect(button(page), label).toBeHidden();
      }
      await openIndex(page);
      await expect(panel(page), label).toBeVisible();
      // It replaces `On this page`; the page keeps no second contents list.
      await expect(page.locator(".article-contents"), label).toHaveCount(0);
      await expectCurrent(page, entryOf(id).title, label);
      // The parts are links with the entry id untouched (rule 3), in the order of the text.
      const names = await rowNames(page).allTextContents();
      const places = parts.map(({ text }) => names.indexOf(text));
      expect(places, label).toEqual([...places].sort((a, b) => a - b));
      expect(places, label).not.toContain(-1);
      for (const { text, slug } of parts) {
        await expect(row(page, text), label).toHaveAttribute("href", `#/entry/${id}${slug && `?s=${slug}`}`);
      }
      // Every feature stands under Class features, with its level.
      const features = featureRows(id);
      expect(features.length, label).toBeGreaterThan(3);
      const rows = panel(page).locator("ol ol a");
      await expect(rows.locator("> span:first-child"), label).toHaveText(features.map(({ name }) => name));
      expect((await rows.allTextContents()).map((text, at) => text.replace(/\s+/g, " ").replace(features[at].name, "").trim()), label)
        .toEqual(features.map(({ level }) => level));
      // The options, archetypes and races have their counts.
      const archetypes = await page.locator(".arch-list ul.arch-rows > li").count();
      await expect(row(page, ARCHETYPES.text).locator(".jump-count"), label).toHaveText(String(archetypes));
      await expect(row(page, FAVORED.text).locator(".jump-count"), label).toHaveText(String(favoredRaces(id).length));
      const groups = optionGroups.filter((group) => group.classes.includes(id));
      if (groups.length > 0) {
        await expect(row(page, optionsOf(id).text).locator(".jump-count"), label)
          .toHaveText(groups.map((group) => group.entries.length).join(" + "));
      }
      // The last line leads to the spell list.
      await expect(row(page, SPELLS.text), label).toHaveCount(casts ? 1 : 0);
      if (casts) {
        await expect(panel(page).locator("a").last(), label).toHaveAttribute("href", `#/spells/${entryOf(id).title}`);
      }
      if (width === 390) {
        await page.keyboard.press("Escape");
        await expect(panel(page), label).toBeHidden();
      }
      // Every section is in the document and visible, not only the chosen one, so Find in page
      // and a screen reader's heading list reach all of them.
      const heading = inlineText(entryOf(id).body[classTable(entryOf(id)) - 1].content).trim();
      await expect(section(page, "table"), label).toHaveText(heading);
      await expect(section(page, "features"), label).toHaveText(featuresStart(id));
      await expect(section(page, "archetypes"), label).toHaveText("Archetypes");
      await expect(section(page, FAVORED.slug), label).toHaveText("Favored Class Bonuses");
      for (const { slug } of parts.slice(1)) {
        await expect(section(page, slug), label).toBeVisible();
      }
      await expect(section(page, "spells"), label).toHaveCount(casts ? 1 : 0);
      expect(await overflow(page), label).toBeLessThanOrEqual(0);
    }
  }
});

test("At 390 px the card, the spell box and the bar are in the first viewport", async ({ page }) => {
  await installLibrary(page);
  for (const { id, casts } of CLASSES) {
    await openClass(page, id, 390);
    const card = (await page.locator("section.class-card").boundingBox())!;
    const bar = (await button(page).boundingBox())!;
    const firstText = (await page.locator(".entry > .rich").first().boundingBox())!;
    const bottomNav = (await page.getByRole("navigation", { name: "Primary" }).boundingBox())!;
    if (casts) {
      const box = (await spellBox(page).boundingBox())!;
      expect(box.y, `${id} box`).toBeGreaterThanOrEqual(card.y + card.height);
      expect(box.y + box.height, `${id} box`).toBeLessThan(bar.y);
    }
    expect(card.y + card.height, `${id} card`).toBeLessThan(bar.y);
    expect(bar.y + bar.height, `${id} bar`).toBeLessThan(bottomNav.y);
    expect(bar.height, `${id} bar`).toBeGreaterThanOrEqual(44);
    // The fixed navigation covers the bottom of the viewport. The Arcanist has the most class skills
    // of the three, and its first line still shows above it.
    expect(firstText.y, `${id} text`).toBeLessThan(bottomNav.y - 16);
    expect(await overflow(page), id).toBeLessThanOrEqual(0);
  }
});

test("The spell list box opens the list and each level, and a class without spells has none", async ({ page }) => {
  await installLibrary(page);
  const { classes, spells } = JSON.parse(fs.readFileSync(path.join(GENERATED, corpus.version, "lists.json"), "utf8"));
  const count = (n: number) => `${n.toLocaleString("en-US")} ${n === 1 ? "spell" : "spells"}`;
  // A prestige class with a list of its own, and one that casts from the list of another class.
  for (const [id, name, title] of [
    [WIZARD, "Wizard", "Spell list"],
    ["ref/class/paladin", "Paladin", "Spell list"],
    ["ref/npcclass/adept", "Adept", "Spell list"],
    ["ref/pclass/red-mantis-assassin", "Red Mantis Assassin", "Spell list"],
    ["ref/pclass/prophet-of-kalistrade", "Sorcerer", "Sorcerer spell list"],
  ]) {
    const levels = classes.find((list: any) => list.name === name).levels.map((level: any) => ({
      ...level, spells: spellChoices(level.spells, (at: number) => spells[at][0]),
    }));
    const total = levels.reduce((sum: number, level: any) => sum + level.spells.length, 0);
    for (const width of [320, 1280]) {
      await openClass(page, id, width);
      const label = `${id} at ${width}px`;
      const links = spellBox(page).getByRole("link");
      await expect(links, label).toHaveCount(levels.length + 1);
      await expect(links.first(), label).toHaveText(`${title} ${count(total)}`);
      await expect(links.first(), label).toHaveAttribute("href", `#/spells/${encodeURIComponent(name)}`);
      for (const [at, level] of levels.entries()) {
        const link = links.nth(at + 1);
        await expect(link, label).toHaveText(`${level.level}${level.spells.length.toLocaleString("en-US")}`);
        await expect(link, label).toHaveAttribute("href", `#/spells/${encodeURIComponent(name)}/${level.level}`);
        const box = (await link.boundingBox())!;
        expect(box.height, label).toBeGreaterThanOrEqual(44);
        expect(box.width, label).toBeGreaterThanOrEqual(width === 320 ? 40 : 44);
      }
      // The cells fill the box to its last row.
      const [last, all] = [(await links.last().boundingBox())!, (await spellBox(page).boundingBox())!];
      expect(Math.abs(last.x + last.width - (all.x + all.width)), label).toBeLessThanOrEqual(3);
      // It is the one place of the list: no section at the end of the page, no link in the card.
      await expect(page.locator("#rel-spells"), label).toHaveCount(0);
      await expect(page.locator("section.class-card").getByRole("link"), label).toHaveCount(0);
      expect(await overflow(page), label).toBeLessThanOrEqual(0);
    }
  }
  await openClass(page, WIZARD, 390);
  await spellBox(page).getByRole("link", { name: /^Wizard level 3, / }).click();
  await expect.poll(() => hash(page)).toBe("#/spells/Wizard/3");
  await page.goBack();
  await expect(spellBox(page)).toBeInViewport();
  // The old address of the section at the end opens the page at the box.
  await coldLoad(page, `#/entry/${WIZARD}?s=spells`);
  await expect(page.getByRole("heading", { level: 1, name: "Wizard" })).toBeVisible();
  await expect(spellBox(page)).toBeFocused();
  await expect(spellBox(page)).toBeInViewport({ ratio: 0.99 });
  expect(await hash(page)).toBe(`#/entry/${WIZARD}?s=spells`);
  // A class without spells of its own, and a prestige class that adds to the lists of others.
  for (const id of [FIGHTER, "ref/pclass/arcane-archer", "ref/pclass/magaambyan-arcanist"]) {
    await openClass(page, id, 390);
    await expect(spellBox(page), id).toHaveCount(0);
  }
});

test.describe("Class pages by touch", () => {
  test.use({ hasTouch: true });

  // A locator tap can scroll a row back into view, hiding a jump that leaves it out of reach.
  async function tap(control: Locator) {
    const { x, y, width, height } = (await control.boundingBox())!;
    await control.page().touchscreen.tap(x + width / 2, y + height / 2);
  }

  test("A swipe in the Rogue index leaves Options in reach from the top and from a feature (#1274)", async ({ page, browserName }) => {
    test.skip(browserName !== "chromium", "A swipe needs Chromium's touch input protocol.");
    await installLibrary(page);
    await openClass(page, ROGUE, 390);
    await page.setViewportSize({ width: 390, height: 700 });
    const options = row(page, optionsOf(ROGUE).text);
    const groups = ["rogue-talent", "advanced-rogue-talent"].map((slug) => optionGroups.find((group) => group.slug === slug)!);
    const picker = page.getByRole("navigation", { name: "Option groups" }).getByRole("button");
    const talents = page.locator(".opt-rows > li");
    const address = `#/entry/${ROGUE}?s=options`;
    const session = await page.context().newCDPSession(page);
    for (const fromFeature of [false, true]) {
      if (fromFeature) {
        // The address still names Options. A second tap must jump again without a hash change.
        await section(page, "features").evaluate((el) => scrollBy(0, el.getBoundingClientRect().top + 600));
        await expect(button(page)).toContainText(FEATURES.text);
      } else {
        await expectCurrent(page, topOf(ROGUE).text);
        expect(await scrollY(page)).toBe(0);
      }
      await tap(button(page));
      await expect(marked(page)).toBeFocused();
      await expect(options).not.toBeInViewport();
      const before = await page.evaluate(() => history.length);
      const { x, y, width, height } = (await panel(page).boundingBox())!;
      const point = (fraction: number) => [{ x: x + width / 2, y: y + height * fraction }];
      await session.send("Input.dispatchTouchEvent", { type: "touchStart", touchPoints: point(0.9) });
      for (let i = 1; i <= 8; i++) {
        await session.send("Input.dispatchTouchEvent", { type: "touchMove", touchPoints: point(0.9 - i / 10) });
      }
      await session.send("Input.dispatchTouchEvent", { type: "touchEnd", touchPoints: [] });
      // Pause to read the choices past the index's 300 ms pointerleave timer.
      await page.waitForTimeout(450);
      await expect(options).toBeInViewport({ ratio: 0.99 });
      expect(await page.evaluate(() => history.length)).toBe(before);
      await tap(options);
      await expect(panel(page)).toBeHidden();
      await expect(section(page, "options")).toBeFocused();
      await expect(talents).toHaveCount(groups[0].entries.length);
      await settled(page);
      expect(await hash(page)).toBe(address);
      await expectCurrent(page, "Options");
      await expectAtTop(page, "options");
    }
    await session.detach();
    const sheet = page.getByRole("dialog", { name: "Option groups" });
    const groupName = (index: number) => `Group ${groups[index].label} ${groups[index].entries.length}`;
    await expect(picker).toHaveAccessibleName(groupName(0));
    for (const index of [1, 0]) {
      await tap(picker);
      await sheet.getByRole("link", { name: new RegExp(`^${groups[index].label}`) }).tap();
      await expect(picker).toHaveAccessibleName(groupName(index));
      await expect(talents).toHaveCount(groups[index].entries.length);
    }
  });

  test("Repeated taps on Known and Per day keep the chosen Sorcerer level in place (#1267)", async ({ page }) => {
    await installLibrary(page);
    const id = "ref/class/sorcerer";
    await openClass(page, id, 390, "?s=spell-table");
    await expectAtTop(page, SPELL_TABLE.slug);
    const strip = page.locator(".spell-strip");
    for (const name of ["15th", "20th"]) {
      const level = page.locator(".spell-panel:not([hidden])").getByRole("button", { name: `${name} level`, exact: true });
      const target = name === "15th" ? 420 : 280;
      await level.evaluate((el, y) => scrollBy(0, el.getBoundingClientRect().top - y), target);
      await settled(page);
      await tap(level);
      await expect(level).toHaveAttribute("aria-pressed", "true");
      const y = await scrollY(page);
      const place = await top(level);
      for (const label of ["Known", "Per day", "Known", "Per day"]) {
        const control = strip.getByRole("button", { name: label });
        await tap(control);
        await expect(control).toHaveAttribute("aria-pressed", "true");
        await settled(page);
        await expect(level).toHaveAttribute("aria-pressed", "true");
        expect(await top(level)).toBe(place);
        expect(await scrollY(page)).toBe(y);
      }
    }
    expect(await hash(page)).toBe(`#/entry/${id}?s=spell-table`);
  });
});

test("The panel opens at the current row and closes with Escape, a tap beside it, the focus and the button", async ({ page }) => {
  await installLibrary(page);
  // A short index leaves a part of the page beside it.
  const archer = "ref/pclass/arcane-archer";
  await openClass(page, WIZARD, 390);
  await expect(page.locator(".opt-rows > li").first()).toBeVisible();
  const feature = featureRows(WIZARD).at(-1)!.name;
  await choose(page, feature);
  await expectCurrent(page, feature);
  await settled(page);
  const y = await scrollY(page);
  await press(page);
  await expect(button(page)).toHaveAttribute("aria-expanded", "true");
  await expect(row(page, feature)).toBeFocused();
  await expect(row(page, feature)).toBeInViewport({ ratio: 0.99 });
  // The list is over the text, between the bar and the navigation, and nothing under it moved.
  const [list, bar, nav] = [
    (await panel(page).boundingBox())!,
    (await button(page).locator("..").boundingBox())!,
    (await page.getByRole("navigation", { name: "Primary" }).boundingBox())!,
  ];
  expect(Math.abs(list.y - (bar.y + bar.height))).toBeLessThanOrEqual(1);
  expect(list.y + list.height).toBeLessThanOrEqual(nav.y + 1);
  expect(await scrollY(page)).toBe(y);
  await page.keyboard.press("Escape");
  await expect(panel(page)).toBeHidden();
  await expect(button(page)).toBeFocused();
  expect(await scrollY(page)).toBe(y);

  await page.keyboard.press("Enter");
  await expect(row(page, feature)).toBeFocused();
  await page.keyboard.press("Shift+Tab");
  await expect(row(page, featureRows(WIZARD).at(-2)!.name)).toBeFocused();
  await press(page);
  await expect(panel(page)).toBeHidden();

  // The focus goes on to the text, and the panel does not stay over it.
  await press(page);
  await panel(page).locator("a").last().focus();
  await page.keyboard.press("Tab");
  await expect(panel(page)).toBeHidden();
  expect(await page.evaluate(() => !!document.activeElement!.closest(".rich"))).toBe(true);

  await openClass(page, archer, 390);
  await openIndex(page);
  await expect(row(page, "Arcane Archer")).toBeFocused();
  const short = (await panel(page).boundingBox())!;
  expect(short.y + short.height).toBeLessThan(nav.y - 40);
  // The tap reaches nothing under the panel.
  await page.mouse.click(195, nav.y - 20);
  await expect(panel(page)).toBeHidden();
  await expect(button(page)).toBeFocused();
  expect(await hash(page)).toBe(`#/entry/${archer}`);
});

test("The bar shows a part whole or cut after some letters, and hides it where the feature needs the room", async ({ page }) => {
  await installLibrary(page);
  const names = (anchor: string) =>
    button(page).locator(".page-index-place").evaluate((place, anchor) => {
      const box = place.getBoundingClientRect();
      const [part, feature] = [...place.querySelectorAll(".page-index-part, .page-index-feature")]
        .map((name) => name.getBoundingClientRect());
      return {
        anchor,
        // Out of sight, and not cut to a sliver.
        partShows: part.bottom > box.top + 1 && part.top < box.bottom - 1,
        partWidth: part.width,
        featureShows: Math.abs(feature.top - box.top) <= 1 && feature.right <= box.right + 1,
        featureFirst: Math.abs(feature.left - box.left) <= 1,
      };
    }, anchor);
  for (const { anchor, name, part } of [
    { anchor: "chaotic-evil-good-and-lawful-spells", name: "Chaotic, Evil, Good, and Lawful Spells", part: false },
    { anchor: "channel-energy", name: "Channel Energy (Su)", part: true },
    { anchor: "aura", name: "Aura (Ex)", part: true },
  ]) {
    await openClass(page, "ref/class/cleric", 390, `?a=${anchor}`);
    await expectCurrent(page, name);
    const shown = await names(anchor);
    expect(shown.featureShows, anchor).toBe(true);
    expect(shown.partShows, anchor).toBe(part);
    expect(shown.featureFirst, anchor).toBe(!part);
    if (part) expect(shown.partWidth, anchor).toBeGreaterThanOrEqual(80);
    // The whole name stays for a screen reader.
    await expect(button(page), anchor).toHaveAccessibleName(/^Sections: Class features ?, /);
    await expect(button(page), anchor).toHaveAccessibleName(new RegExp(`, ${exactly(name).source.slice(1)}`));
  }
  // The text of a row stands at the same place with and without the mark.
  await openIndex(page);
  const left = (name: string) => row(page, name).locator("> span:first-child").evaluate((el) => el.getBoundingClientRect().left);
  expect(await left("Aura (Ex)")).toBe(await left("Channel Energy (Su)"));
});

test("From 1024 px the index stands beside the text on its whole length", async ({ page }) => {
  await installLibrary(page);
  for (const width of [1024, 1280]) {
    // From another page, so that this one opens at its top.
    await page.goto("#/settings");
    await expect(page.getByRole("heading", { level: 1, name: "Settings" })).toBeVisible();
    await openClass(page, WIZARD, width);
    await expect(page.locator(".opt-rows > li").first()).toBeVisible();
    await expect(button(page)).toBeHidden();
    const list = (await panel(page).boundingBox())!;
    const text = (await page.locator(".entry > .rich").boundingBox())!;
    const card = (await page.locator("section.class-card").boundingBox())!;
    expect(list.x + list.width, `${width}`).toBeLessThan(text.x);
    expect(card.x, `${width}`).toBe(text.x);
    // The star ends the title line, at the right edge of the text.
    const star = (await page.locator(".entry-title-row .star-btn").boundingBox())!;
    expect(Math.abs(star.x + star.width - (card.x + card.width)), `${width} star`).toBeLessThanOrEqual(1);
    expect(Math.abs(list.y - card.y), `${width}`).toBeLessThan(40);
    // It stays under the masthead at the end of the page as well, with a scroll of its own.
    await page.evaluate(() => scrollTo(0, document.querySelector("#entry-related")!.getBoundingClientRect().top - 300));
    await expect.poll(async () => Math.abs((await panel(page).boundingBox())!.y - (await headerBottom(page)) - 12)).toBeLessThanOrEqual(1);
    expect((await panel(page).boundingBox())!.height).toBeLessThanOrEqual(900);
    await expect(panel(page).locator('[aria-current="true"]')).toBeInViewport({ ratio: 0.99 });
    expect(await overflow(page), `${width}`).toBeLessThanOrEqual(0);
  }
});

test("A row moves the page to its place, and records its address without building the page again", async ({ page }) => {
  await installLibrary(page);
  for (const { id, parts } of CLASSES) {
    for (const width of WIDTHS) {
      await openClass(page, id, width);
      const label = `${id} at ${width}px`;
      // A jump is not a rebuild: the page that is on screen stays, with what the reader opened.
      await page.locator("article.entry").evaluate((el) => el.setAttribute("data-kept", "1"));
      for (const { text, slug } of parts.slice(1)) {
        await choose(page, text);
        await expect.poll(() => hash(page), label).toBe(`#/entry/${id}?s=${slug}`);
        await expectCurrent(page, text, label);
        // The section's heading takes focus, so the next Tab enters it.
        await expect(section(page, slug), label).toBeFocused();
        // A final section can run out of space below it before it reaches the top.
        await expectAtTop(page, slug, { exact: slug !== FAVORED.slug });
        if (width === 390) {
          await expect(panel(page), label).toBeHidden();
          // The bar stays pinned under the header.
          expect(Math.abs((await top(button(page).locator(".."))) - (await headerBottom(page))), `${label} ${text}`).toBeLessThanOrEqual(1);
        }
        await expect(page.locator("article.entry"), label).toHaveAttribute("data-kept", "1");
      }
      // The first row returns to the top of the page and clears the section.
      await choose(page, entryOf(id).title);
      await expect.poll(() => hash(page), label).toBe(`#/entry/${id}`);
      await expectCurrent(page, entryOf(id).title, label);
      await expect.poll(() => scrollY(page), label).toBe(0);
      expect(await overflow(page), label).toBeLessThanOrEqual(0);
    }
  }
});

test("A row of a feature opens its heading, keeps the filters, and Back returns to the feature before", async ({ page }) => {
  await installLibrary(page);
  const bond = { name: "Arcane Bond (Ex or Sp)", anchor: "arcane-bond" };
  const book = { name: "Spellbooks", anchor: "spellbooks" };
  for (const { name, anchor } of [bond, book]) {
    expect(featureRows(WIZARD).map((feature) => feature.name), anchor).toContain(name);
  }
  for (const width of WIDTHS) {
    await openClass(page, WIZARD, width, "?s=archetypes&keep=arcane-bond");
    await expect(page.locator(".opt-rows > li").first()).toBeVisible();
    await expect(section(page, "archetypes")).toBeFocused();
    const shown = await page.locator(".arch-list ul.arch-rows > li:visible").count();
    await page.locator("article.entry").evaluate((el) => el.setAttribute("data-kept", "1"));
    for (const { name, anchor } of [bond, book]) {
      await choose(page, name);
      await expect.poll(() => hash(page)).toBe(`#/entry/${WIZARD}?a=${anchor}&keep=arcane-bond`);
      const heading = page.locator(`#h-${anchor}`);
      await expect(heading).toBeFocused();
      await expect(heading).toBeInViewport({ ratio: 0.99 });
      expect(await top(heading)).toBeGreaterThanOrEqual((await covered(page)) - 1);
      await expectCurrent(page, name);
      if (width === 390) await expect(button(page)).toHaveText(`Sections: Class features › , ${name}`);
    }
    const left = await scrollY(page);
    await page.goBack();
    await expect.poll(() => hash(page)).toBe(`#/entry/${WIZARD}?a=${bond.anchor}&keep=arcane-bond`);
    await expect(page.locator(`#h-${bond.anchor}`)).toBeInViewport();
    await expectCurrent(page, bond.name);
    await page.goForward();
    await expect.poll(() => scrollY(page)).toBe(left);
    await expect(page.locator("article.entry")).toHaveAttribute("data-kept", "1");
    expect(await page.locator(".arch-list ul.arch-rows > li:visible").count()).toBe(shown);
    // The same row again returns to the heading after the reader scrolled on.
    await page.evaluate(() => scrollBy(0, 900));
    await choose(page, book.name);
    await expect(page.locator(`#h-${book.anchor}`)).toBeInViewport({ ratio: 0.99 });
    // Another page and Back: the page is built again at the same place.
    const place = await scrollY(page);
    await page.goto("#/settings");
    await expect(page.getByRole("heading", { level: 1, name: "Settings" })).toBeVisible();
    await page.goBack();
    await expect(page.locator(".opt-rows > li").first()).toBeVisible();
    await expect.poll(() => scrollY(page)).toBe(place);
  }
});

const rulesId = "ref/carried/advanced-race-guide/rules/core-races/alternate-racial-rules";
const rulesLink = (page: Page) => page.getByRole("link", { name: "Read the general rules for favored class options", exact: true });

async function expectFavored(page: Page, id: string) {
  await expect.poll(() => hash(page)).toBe(`#/entry/${id}?s=${FAVORED.slug}`);
  await expectCurrent(page, FAVORED.text);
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
  for (const id of ["ref/class/unchained-rogue", "ref/class/unchained-monk", "ref/class/samurai"]) {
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
  await openManagedGroup(page, book);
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
      await choose(page, FEATURES.text);
      await expect(section(page, FEATURES.slug)).toBeFocused();
      await page.goBack();
      await expectFavored(page, id);
      await page.goForward();
      await expect(section(page, FEATURES.slug)).toBeFocused();
      await choose(page, FAVORED.text);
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
  await openManagedGroup(page, "advanced-race-guide");
  const toggle = page.locator('.book-directory-item[data-book-id="advanced-race-guide"]').getByRole("checkbox");
  await toggle.uncheck();
  await expect(toggle).not.toBeChecked();
  await openClass(page, WIZARD, 390);
  await choose(page, FAVORED.text);
  await expectFavored(page, WIZARD);
  await followRules(page);
  await expect(page.locator(".disabled-book-notice")).toContainText("Advanced Race Guide, is turned off");
  await openManagedGroup(page, "advanced-race-guide");
  await expect(toggle).not.toBeChecked();
});

test("The bar stays pinned while the page scrolls, and a second tap on the same row scrolls back", async ({ page }) => {
  await installLibrary(page);
  for (const width of WIDTHS) {
    await openClass(page, WIZARD, width);
    await page.mouse.move(width - 40, 500);
    await page.mouse.wheel(0, 3000);
    await expect.poll(() => scrollY(page)).toBeGreaterThan(2000);
    if (width === 390) {
      const bar = button(page).locator("..");
      expect(Math.abs((await top(bar)) - (await headerBottom(page)))).toBeLessThanOrEqual(1);
      // The bar is opaque: its background is the page's, not transparent.
      const background = await bar.evaluate((el) => getComputedStyle(el, "::before").backgroundColor);
      expect(background).not.toBe("rgba(0, 0, 0, 0)");
    }
    // Tapping the row the address already names still returns to it.
    await choose(page, "Archetypes");
    await expectAtTop(page, "archetypes");
    await page.mouse.move(width - 40, 500);
    await page.mouse.wheel(0, 2500);
    await expect.poll(async () => (await top(section(page, "archetypes")))).toBeLessThan(0);
    await choose(page, "Archetypes");
    await expectAtTop(page, "archetypes");
    // The first row scrolls up even though the address was already plain after the jump above.
    await choose(page, "Wizard");
    await expect.poll(() => scrollY(page)).toBe(0);
    await page.mouse.move(width - 40, 500);
    await page.mouse.wheel(0, 1500);
    await expect.poll(() => scrollY(page)).toBeGreaterThan(1000);
    await choose(page, "Wizard");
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
  // The late rows come first. A reload in the frame that draws them has a test of its own (#1121).
  await page.goto(`#/entry/${id}?s=${slug}`);
  if (optionsIn(id)) await expect(page.locator(".opt-rows > li").first(), label).toBeVisible();
  await settled(page);
  await page.reload();
  await expect(page.getByRole("heading", { level: 1, name: entryOf(id).title }), label).toBeVisible();
  const { text } = CLASSES.find((entry) => entry.id === id)!.parts.find((part) => part.slug === slug)!;
  await expectCurrent(page, text, label);
  await expectAtTop(page, slug);
  expect(await scrollY(page), label).toBeGreaterThan(300);
}

/** A class without Spells, an unknown value, `overview` and an empty value open at the top; the
 * first row is the only current one, and the page does not break. */
async function expectOpensAtTop(page: Page, width: number, query: string) {
  await installLibrary(page);
  await useWidth(page, width);
  const label = `${query} at ${width}px`;
  await coldLoad(page, `#/entry/${FIGHTER}${query}`);
  await expect(page.getByRole("heading", { level: 1, name: "Fighter" }), label).toBeVisible();
  await expectCurrent(page, "Fighter", label);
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
  test("At 390 px the Fighter address opens at Features", ({ page }) => expectOpensAtSection(page, 390, FIGHTER, "features"));
  test("At 390 px the Arcanist address opens at Archetypes", ({ page }) => expectOpensAtSection(page, 390, ARCANIST, "archetypes"));
  test("At 390 px a Fighter address for Spells opens at the top", ({ page }) => expectOpensAtTop(page, 390, "?s=spells"));
  test("At 390 px an unknown section opens at the top", ({ page }) => expectOpensAtTop(page, 390, "?s=nope"));
  test("At 390 px the overview section opens at the top", ({ page }) => expectOpensAtTop(page, 390, "?s=overview"));
  test("At 390 px an empty section opens at the top", ({ page }) => expectOpensAtTop(page, 390, "?s="));
  test("At 390 px a heading anchor wins over a section", ({ page }) => expectAnchorWins(page, 390));

  test("At 1280 px the Wizard address opens at Archetypes", ({ page }) => expectOpensAtSection(page, 1280, WIZARD, "archetypes"));
  test("At 1280 px the Fighter address opens at Features", ({ page }) => expectOpensAtSection(page, 1280, FIGHTER, "features"));
  test("At 1280 px the Arcanist address opens at Archetypes", ({ page }) => expectOpensAtSection(page, 1280, ARCANIST, "archetypes"));
  test("At 1280 px a Fighter address for Spells opens at the top", ({ page }) => expectOpensAtTop(page, 1280, "?s=spells"));
  test("At 1280 px an unknown section opens at the top", ({ page }) => expectOpensAtTop(page, 1280, "?s=nope"));
  test("At 1280 px the overview section opens at the top", ({ page }) => expectOpensAtTop(page, 1280, "?s=overview"));
  test("At 1280 px an empty section opens at the top", ({ page }) => expectOpensAtTop(page, 1280, "?s="));
  test("At 1280 px a heading anchor wins over a section", ({ page }) => expectAnchorWins(page, 1280));
});

/**
 * Saves the place as a page that closes does, at the bad moment: the rows of the Options are in the
 * page, and the frame that moves the page after them has yet to come. A mutation callback always runs
 * there, so this needs no luck. Nothing is saved after it, and the reload finds that record.
 */
async function saveWhenRowsArrive(page: Page) {
  await page.evaluate(() => {
    const state = window as any;
    new MutationObserver((_, observer) => {
      const list = document.querySelector(".opt-rows > li");
      const start = document.querySelector('[data-class-section="archetypes"]');
      if (!list || !start) return;
      observer.disconnect();
      state.pushedTo = start.getBoundingClientRect().top;
      dispatchEvent(new Event("pagehide"));
      Storage.prototype.setItem = () => {};
    }).observe(document.body, { subtree: true, childList: true });
  });
}

test("A reload in the moment that late rows arrive returns to the section (#1121)", async ({ page }) => {
  await installLibrary(page);
  for (const width of WIDTHS) {
    await useWidth(page, width);
    const label = `at ${width}px`;
    await page.goto("#/books");
    await expect(page.locator("#book-find")).toBeVisible();
    await saveWhenRowsArrive(page);
    await page.goto(`#/entry/${ROGUE}?s=archetypes`);
    await expect(page.locator(".opt-rows > li").first(), label).toBeVisible();
    await settled(page);
    // The rows had pushed the section out of the view when the place was saved.
    expect(await page.evaluate(() => (window as any).pushedTo), label).toBeGreaterThan(2000);
    await page.reload();
    await expect(page.locator(".opt-rows > li").first(), label).toBeVisible();
    await settled(page);
    await expectAtTop(page, "archetypes");
    await expectCurrent(page, ARCHETYPES.text, label);
  }
});

test("An old entry id keeps the section of its address", async ({ page }) => {
  await installLibrary(page);
  for (const width of WIDTHS) {
    await page.setViewportSize({ width, height: width === 390 ? 844 : 900 });
    // `core-rulebook/classes/wizard` is a retired id that resolves to the Wizard.
    await coldLoad(page, `#/entry/core-rulebook/classes/wizard?s=archetypes`);
    await expect(page.getByRole("heading", { level: 1, name: "Wizard" })).toBeVisible();
    await expect(page).toHaveURL(/#\/entry\/ref\/class\/wizard\?s=archetypes$/);
    await expectCurrent(page, "Archetypes");
    await expectAtTop(page, "archetypes");
  }
});

test("A part chosen from a heading address is a jump: the page stays and the heading takes focus", async ({ page }) => {
  await installLibrary(page);
  for (const width of WIDTHS) {
    await page.setViewportSize({ width, height: width === 390 ? 844 : 900 });
    for (const [name, slug] of [["Archetypes", "archetypes"], ["Class features", "features"]]) {
      await page.goto(`#/entry/${WIZARD}?a=arcane-bond`);
      await page.reload();
      await expect(page.getByRole("heading", { level: 1, name: "Wizard" })).toBeVisible();
      await expect(page.locator("#h-arcane-bond")).toBeInViewport();
      // What the reader has on the page, to show that it is not rebuilt.
      await page.locator("article.entry").evaluate((el) => el.setAttribute("data-kept", "1"));

      await choose(page, name);
      await expect.poll(() => hash(page), `${name} at ${width}px`).toBe(`#/entry/${WIZARD}?s=${slug}`);
      await expectCurrent(page, name);
      await expect(section(page, slug)).toBeFocused();
      await expectAtTop(page, slug);
      await expect(page.locator("article.entry")).toHaveAttribute("data-kept", "1");
      await expect(page.locator("main#main")).not.toBeFocused();
    }
    // The first row from a heading address clears the anchor too. The focus stays on the row, or goes
    // to the button when the panel that held it closes.
    await page.goto(`#/entry/${WIZARD}?a=arcane-bond`);
    await page.reload();
    await expect(page.locator("#h-arcane-bond")).toBeInViewport();
    await page.locator("article.entry").evaluate((el) => el.setAttribute("data-kept", "1"));
    await choose(page, "Wizard");
    await expect.poll(() => hash(page)).toBe(`#/entry/${WIZARD}`);
    await expect.poll(() => scrollY(page)).toBe(0);
    await expect(page.locator("article.entry")).toHaveAttribute("data-kept", "1");
    if (width === 390) await expect(button(page)).toBeFocused();
    await expectCurrent(page, "Wizard");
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
    await expectCurrent(page, "Fighter");
    // A heading anchor in the same address stays.
    await coldLoad(page, `#/entry/${FIGHTER}?a=bravery&s=spells`);
    await expect(page.getByRole("heading", { level: 1, name: "Fighter" })).toBeVisible();
    await expect(page).toHaveURL(new RegExp(`#/entry/${FIGHTER}\\?a=bravery$`));
    await expect(page.locator("#h-bravery")).toBeInViewport();
    await expectCurrent(page, "Bravery (Ex)");
  }
});

test("Back returns to the section before", async ({ page }) => {
  await installLibrary(page);
  for (const width of WIDTHS) {
    await openClass(page, WIZARD, width);
    await choose(page, "Class features");
    await expectAtTop(page, "features");
    await choose(page, "Archetypes");
    await expectAtTop(page, "archetypes");
    await choose(page, FAVORED.text);
    await expectAtTop(page, FAVORED.slug, { exact: false });

    await page.goBack();
    await expect.poll(() => hash(page)).toBe(`#/entry/${WIZARD}?s=archetypes`);
    await expectCurrent(page, "Archetypes");
    await expectAtTop(page, "archetypes");

    await page.goBack();
    await expect.poll(() => hash(page)).toBe(`#/entry/${WIZARD}?s=features`);
    await expectCurrent(page, "Class features");
    await expectAtTop(page, "features");

    // The plain address is the top, where the reader started.
    await page.goBack();
    await expect.poll(() => hash(page)).toBe(`#/entry/${WIZARD}`);
    await expectCurrent(page, "Wizard");
    await expect.poll(() => scrollY(page)).toBe(0);

    // Forward walks the same way.
    await page.goForward();
    await expectCurrent(page, "Class features");
    await expectAtTop(page, "features");
    await expect(page.locator("article.entry")).toBeVisible();
  }
});

test("A row is marked when the jump before it has only just run", async ({ page }) => {
  await installLibrary(page);
  await openClass(page, WIZARD, 1280, `?s=${FAVORED.slug}`);
  await expectCurrent(page, FAVORED.text);
  // The row is marked before the page has all its rows. Back returns to the offset that was left,
  // so the first jump has to be over.
  await expectAtTop(page, FAVORED.slug, { exact: false });
  await settled(page);
  // Back arrives `frames` frames after the tap, so that it meets each step that the jump to
  // Class features still has to finish.
  for (const frames of [1, 2, 3, 1, 2, 3]) {
    await row(page, FEATURES.text).evaluate(async (link, frames) => {
      (link as HTMLElement).click();
      for (let i = 0; i < frames; i++) await new Promise(requestAnimationFrame);
      history.back();
    }, frames);
    await expect.poll(() => hash(page)).toBe(`#/entry/${WIZARD}?s=${FAVORED.slug}`);
    await expect(section(page, FAVORED.slug)).toBeFocused();
    await settled(page);
    await expectCurrent(page, FAVORED.text, `Back after ${frames} frames`);
    await expectAtTop(page, FAVORED.slug, { exact: false });
  }
});

test("Back before the app has seen the jump leaves the row of the place on screen marked", async ({ page }) => {
  await installLibrary(page);
  for (const width of [1280, 390]) {
    // The same address again would leave the page where it is.
    await page.goto("#/");
    await openClass(page, WIZARD, width, `?s=${FAVORED.slug}`);
    await expectCurrent(page, FAVORED.text);
    await expectAtTop(page, FAVORED.slug, { exact: false });
    await settled(page);
    await openIndex(page);
    // On a phone the click first pops the index. Its popstate handler pushes the section.
    // Go Back as soon as the jump exists, before its first frame, never over the index itself.
    const jumped = await row(page, FEATURES.text).evaluate(async (link, phone) => {
      const closed = phone && new Promise<void>(resolve => {
        window.addEventListener("popstate", () => resolve(), { once: true });
      });
      (link as HTMLElement).click();
      if (closed) await closed;
      const target = location.hash;
      history.back();
      // Keep the page busy so the browser can return before the app processes the jump (#778).
      const end = performance.now() + 60;
      while (performance.now() < end);
      return target;
    }, width === 390);
    expect(jumped).toBe(`#/entry/${WIZARD}?s=${FEATURES.slug}`);
    await expect.poll(() => hash(page)).toBe(`#/entry/${WIZARD}?s=${FAVORED.slug}`);
    await settled(page);
    await expectCurrent(page, FAVORED.text);
    await expectAtTop(page, FAVORED.slug, { exact: false });
  }
});

test("The index works by keyboard, and a jump puts the focus on the heading", async ({ page }) => {
  await installLibrary(page);
  for (const width of WIDTHS) {
    await openClass(page, WIZARD, width);
    if (width === 390) {
      await button(page).focus();
      await page.keyboard.press("Enter");
    } else {
      await row(page, "Wizard").focus();
    }
    await expect(row(page, "Wizard")).toBeFocused();
    for (const { text } of [TABLE, SPELL_TABLE, FEATURES]) {
      await page.keyboard.press("Tab");
      await expect(row(page, text)).toBeFocused();
      await expect(row(page, text)).toBeInViewport({ ratio: 0.99 });
    }
    // The focus ring of a row is visible to a keyboard user.
    expect(await row(page, FEATURES.text).evaluate((el) => getComputedStyle(el).outlineStyle)).not.toBe("none");
    // The rows after it are the features.
    const [first] = featureRows(WIZARD);
    await page.keyboard.press("Tab");
    await expect(row(page, first.name)).toBeFocused();
    await row(page, "Archetypes").focus();
    await page.keyboard.press("Enter");
    await expect.poll(() => hash(page)).toBe(`#/entry/${WIZARD}?s=archetypes`);
    await expectCurrent(page, "Archetypes");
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
        inIndex: !!active.closest(".page-index"),
      };
    });
    expect(next).toEqual({ after: true, inBody: true, inIndex: false });
  }
});

test("A prestige class has its Requirements before the long introduction", async ({ page }) => {
  await installLibrary(page);
  const archer = entryOf("ref/pclass/arcane-archer");
  // Its table stands under the one `Class Features` heading, and it has a part of its own at the end.
  const prophet = entryOf("ref/pclass/prophet-of-kalistrade");
  const requirements = { text: "Requirements", slug: "requirements" };
  // Its features are bold names at the start of a paragraph (#1122).
  const features = {
    [archer.id]: ["Weapon and Armor Proficiency", "Spells per Day", "Enhance Arrows (Su)", "Imbue Arrow (Su)",
      "Seeker Arrow (Su)", "Phase Arrow (Su)", "Hail of Arrows (Su)", "Arrow of Death (Su)"],
    [prophet.id]: ["Weapon and Armor Proficiency", "Spells", "Auspicious Display (Ex)", "Purchase Spells (Su)",
      "Business Acumen (Ex)", "Mystical Contacts (Ex)", "Prophet's Chest (Sp)", "Planar Contacts (Su)"],
  };
  for (const width of WIDTHS) {
    for (const [entry, others] of [[archer, ["Class Skills"]], [prophet, ["Class Skills", "Ex-Prophets of Kalistrade"]]] as const) {
      const id = entry.id;
      const label = `${id} at ${width}px`;
      await openClass(page, id, width);
      await openIndex(page);
      const names = [entry.title, "Requirements", others[0], TABLE.text, SPELL_TABLE.text, FEATURES.text, ...features[id],
        ...others.slice(1)];
      const out = id === prophet.id ? ["Sorcerer spell list"] : [];
      await expect(rowNames(page), label).toHaveText([...names, ...out]);
      await expect(page.locator(".article-contents"), label).toHaveCount(0);
      if (width === 390) await page.keyboard.press("Escape");
      await expect(section(page, "requirements"), label).toHaveText("Requirements");
      await expect(section(page, "features"), label).toHaveText(featuresStart(id));
      // The full introduction is still in the page, ahead of Requirements.
      const intro = entry.body.find((block: any) => block.t === "paragraph");
      const words = inlineText(intro.content).trim().split(/\s+/).slice(0, 6).join(" ");
      await expect(page.locator(".rich").getByText(words, { exact: false }).first(), label).toBeAttached();
      await page.locator("article.entry").evaluate((el) => el.setAttribute("data-kept", "1"));
      for (const { text, slug } of [requirements, TABLE, FEATURES]) {
        await choose(page, text);
        await expect.poll(() => hash(page), label).toBe(`#/entry/${id}?s=${slug}`);
        await expectCurrent(page, text, label);
        await expect(section(page, slug), label).toBeFocused();
        await expectAtTop(page, slug, { exact: false });
        await expect(page.locator("article.entry"), label).toHaveAttribute("data-kept", "1");
      }
      // Back returns to the place before it.
      await page.goBack();
      await expect.poll(() => hash(page), label).toBe(`#/entry/${id}?s=table`);
      await expectCurrent(page, TABLE.text, label);
      await expectAtTop(page, "table", { exact: false });
      expect(await overflow(page), label).toBeLessThanOrEqual(0);
    }
  }
  // A shared link opens at the Requirements, and a heading link into the page still works.
  await coldLoad(page, `#/entry/${archer.id}?s=requirements`);
  await expect(page.getByRole("heading", { level: 1, name: archer.title })).toBeVisible();
  await expectAtTop(page, "requirements", { exact: false });
  await expectCurrent(page, "Requirements");
  const featuresId = (await section(page, "table").getAttribute("id"))!;
  expect(featuresId).toMatch(/^h-/);
  await coldLoad(page, `#/entry/${archer.id}?a=${featuresId.slice(2)}`);
  await expect(page.getByRole("heading", { level: 1, name: archer.title })).toBeVisible();
  await expect(page.locator(`#${featuresId}`)).toBeInViewport();
});

test("A feature of a prestige class has a row that leads to its paragraph (#1122)", async ({ page }) => {
  await installLibrary(page);
  const id = "ref/pclass/arcane-archer";
  const feature = { name: "Hail of Arrows (Su)", anchor: "hail-of-arrows", level: "8" };
  const paragraph = page.locator(`#h-${feature.anchor}`);
  const inPlace = async (label: string) => {
    await expectCurrent(page, feature.name, label);
    await expect(paragraph, label).toBeInViewport();
    await expect.poll(async () => (await top(paragraph)) >= (await covered(page)) - 1, label).toBe(true);
  };
  for (const width of WIDTHS) {
    const label = `${width}px`;
    await openClass(page, id, width);
    await openIndex(page);
    await expect(row(page, feature.name), label).toHaveText(new RegExp(`${feature.level}(st|nd|rd|th)?$`));
    await choose(page, feature.name);
    await expect.poll(() => hash(page), label).toBe(`#/entry/${id}?a=${feature.anchor}`);
    await expect(paragraph, label).toBeFocused();
    await expect(paragraph, label).toHaveText(/^Hail of Arrows \(Su\): In lieu of his regular attacks/);
    await inPlace(label);
    if (width === 390) await expect(button(page), label).toContainText(FEATURES.text);
    // The address alone opens the page there.
    await page.goto("#/");
    await coldLoad(page, `#/entry/${id}?a=${feature.anchor}`);
    await expect(paragraph, label).toBeVisible();
    await inPlace(`${label}, cold`);
    expect(await overflow(page), label).toBeLessThanOrEqual(0);
  }
});

/** A printed table as the text of its cells, without the header row. */
const cellsOf = (table: any): string[][] =>
  table.body.map((line: any) => line.cells.map((cell: any) => inlineText(cell.content).trim()));

test("The spell table is its own control: a row sets the level, a name shows its table (#1159)", async ({ page }) => {
  await installLibrary(page);
  const SORCERER = "ref/class/sorcerer";
  const tables = entryOf(SORCERER).body.filter((block: any) => block.t === "table");
  const daily = cellsOf(tables[0]).map((cells) => cells.slice(-9));
  const known = cellsOf(tables[1]).map((cells) => cells.slice(1));
  const part = page.locator(".spell-table");
  const strip = part.locator(".spell-strip");
  const panels = part.locator(".spell-panel");
  const line = (name: string) => strip.locator("tbody tr").filter({ hasText: name }).locator("td");
  const level = (panel: Locator, name: string) => panel.getByRole("button", { name: `${name} level`, exact: true });
  const perDay = strip.getByRole("button", { name: "Per day" });
  const knownName = strip.getByRole("button", { name: "Known" });
  const expectLevel = async (at: number) => {
    await expect(strip.locator("thead th").first()).toHaveText(`Level ${at}`);
    // The Core Rulebook gives no cantrips per day, so that column is empty in the first line.
    await expect(line("Per day")).toHaveText(["", ...daily[at - 1]]);
    await expect(line("Known")).toHaveText(known[at - 1]);
  };
  /** What a tap must not move. */
  const place = (cell: Locator) => cell.evaluate((el) => ({
    top: el.getBoundingClientRect().top, y: scrollY, height: document.documentElement.scrollHeight,
  }));

  await openClass(page, SORCERER, 390);
  await expect(page.locator(".opt-rows > li").first()).toBeVisible();
  await choose(page, SPELL_TABLE.text);
  await expect.poll(() => hash(page)).toBe(`#/entry/${SORCERER}?s=spell-table`);
  await expect(section(page, "spell-table")).toBeFocused();
  await expect(section(page, "spell-table")).toHaveText("Spell Table");
  await expect(page.locator(".progression-spells")).toHaveCount(0);
  await expectLevel(1);
  await expect(perDay).toHaveAttribute("aria-pressed", "true");
  await expect(panels.nth(0)).toBeVisible();
  await expect(level(panels.nth(1), "1st")).toBeHidden();
  // Ten spell levels fit, and a row is 32 px high.
  expect(await part.locator(".table-wrap").evaluateAll((boxes) =>
    boxes.map((box) => box.scrollWidth - box.clientWidth))).toEqual([0, 0, 0]);
  const seventh = panels.nth(0).locator("tbody tr:not(.head-again)").nth(6);
  expect((await seventh.boundingBox())!.height).toBe(32);

  // A tap anywhere on a row.
  let before = await place(seventh);
  await seventh.locator("td").nth(4).click();
  await expectLevel(7);
  await expect(level(panels.nth(0), "7th")).toHaveAttribute("aria-pressed", "true");
  await expect(part.getByRole("status")).toHaveText("Level 7. Per day: 1st 6, 2nd 6, 3rd 4. Known: 0 7, 1st 5, 2nd 3, 3rd 2.");
  expect(await place(seventh)).toEqual(before);

  // The strip stays under the bar while the table scrolls, and its names change the table in place.
  await level(panels.nth(0), "15th").evaluate((el) => scrollBy(0, el.getBoundingClientRect().top - 420));
  const under = await covered(page);
  const at = (await strip.locator(".table-wrap").boundingBox())!.y;
  expect(at).toBeGreaterThanOrEqual(under - 1);
  expect(at).toBeLessThan(under + 16);
  before = await place(strip);
  const rowTop = await top(level(panels.nth(0), "15th"));
  await knownName.click();
  await expect(knownName).toHaveAttribute("aria-pressed", "true");
  await expect(perDay).toHaveAttribute("aria-pressed", "false");
  await expect(level(panels.nth(0), "15th")).toBeHidden();
  expect(await place(strip)).toEqual(before);
  expect(await top(level(panels.nth(1), "15th"))).toBe(rowTop);
  await expect(panels.nth(1).locator("tbody tr:not(.head-again)").nth(14).locator("td")).toHaveText(known[14]);

  // The keyboard: Tab to the names, then to the chosen level, and the arrow keys move the choice.
  await perDay.focus();
  await page.keyboard.press("Enter");
  await expect(perDay).toHaveAttribute("aria-pressed", "true");
  await level(panels.nth(0), "7th").focus();
  await page.keyboard.press("ArrowDown");
  await expect(level(panels.nth(0), "8th")).toBeFocused();
  await expectLevel(8);
  await page.keyboard.press("End");
  await expect(level(panels.nth(0), "20th")).toBeFocused();
  await expectLevel(20);
  await page.keyboard.press("Shift+Tab");
  await page.keyboard.press("Shift+Tab");
  await expect(knownName).toBeFocused();
  expect(await hash(page)).toBe(`#/entry/${SORCERER}?s=spell-table`);

  // Paper has both tables and no control.
  await page.emulateMedia({ media: "print" });
  for (const panel of await panels.all()) await expect(panel.locator("tbody tr").last()).toBeVisible();
  await expect(strip).toBeHidden();
  await page.emulateMedia({ media: null });

  // A low view has no room for the strip.
  await page.setViewportSize({ width: 390, height: 560 });
  const headsAgain = panels.nth(0).locator(".head-again");
  await expect(strip).toHaveCSS("position", "static");
  await expect(headsAgain).toHaveCount(3);
  for (const row of await headsAgain.all()) await expect(row).toBeVisible();
  // With large text it scrolls sideways with the table, also with the one that a name shows.
  await page.setViewportSize({ width: 320, height: 640 });
  await expect(headsAgain.first()).toBeHidden();
  await page.evaluate(() => { document.documentElement.style.fontSize = "200%"; });
  await expect(strip).toHaveCSS("position", "static");
  await expect(headsAgain.first()).toBeVisible();
  const left = (box: Locator) => box.locator(".table-wrap").evaluate((el) => el.scrollLeft);
  await perDay.click();
  await strip.locator(".table-wrap").evaluate((el) => { el.scrollLeft = 150; });
  await expect.poll(() => left(panels.nth(0))).toBe(150);
  await knownName.click();
  await expect(panels.nth(1)).toBeVisible();
  await expect.poll(() => left(panels.nth(1))).toBe(150);
  expect(await left(strip)).toBe(150);
  // The other way round, and the table that was hidden follows.
  await panels.nth(1).locator(".table-wrap").evaluate((el) => { el.scrollLeft = 90; });
  await expect.poll(() => left(strip)).toBe(90);
  await perDay.click();
  await expect.poll(() => left(panels.nth(0))).toBe(90);
  await page.evaluate(() => { document.documentElement.style.fontSize = ""; });
  // The next visit starts at the 1st level. The old address opens the part at its second table.
  await openClass(page, SORCERER, 390);
  await coldLoad(page, `#/entry/${SORCERER}?a=sec-spells-known`);
  await expect(section(page, "spell-table")).toBeInViewport();
  await expectLevel(1);
  await expect(knownName).toHaveAttribute("aria-pressed", "true");
  await expect(panels.nth(1)).toBeVisible();
  expect(await overflow(page)).toBeLessThanOrEqual(0);

  // Both tables from 64rem, with one line across them.
  await openClass(page, SORCERER, 1280);
  await expect(strip).toBeHidden();
  await expect(part.getByRole("heading", { level: 3 })).toHaveText(["Spells per day", "Spells known"]);
  await level(panels.nth(1), "12th").click();
  for (const panel of await panels.all()) {
    await expect(level(panel, "12th")).toHaveAttribute("aria-pressed", "true");
    await expect(panel.locator("tr.is-chosen th")).toHaveText("12th");
  }
  expect(await top(level(panels.nth(0), "12th"))).toBe(await top(level(panels.nth(1), "12th")));
  expect(await overflow(page)).toBeLessThanOrEqual(0);

  // One table needs no switch. A prestige class has its printed words, and a fighter has no part.
  for (const width of WIDTHS) {
    await openClass(page, WIZARD, width);
    await expect(strip).toBeVisible();
    await expect(strip.getByRole("button")).toHaveCount(0);
    await expect(panels).toHaveCount(1);
    await openClass(page, "ref/pclass/arcane-archer", width);
    await expect(section(page, "spell-table")).toHaveText("Spell Table");
    await expect(part.locator("tbody tr").nth(1)).toHaveText("2nd+1 level of existing class");
    await expect(part.getByRole("button")).toHaveCount(0);
    await openClass(page, FIGHTER, width);
    await expect(part).toHaveCount(0);
  }
});

test("An NPC class has the parts it has, and a casting one links its spell list", async ({ page }) => {
  await installLibrary(page);
  for (const width of WIDTHS) {
    for (const [id, name, casts] of [["ref/npcclass/adept", "Adept", true], ["ref/npcclass/warrior", "Warrior", false]] as const) {
      await openClass(page, id, width);
      await openIndex(page);
      const names = await rowNames(page).allTextContents();
      expect(names[0], id).toBe(name);
      expect(names, id).toEqual(expect.arrayContaining([TABLE.text, FEATURES.text]));
      expect(names.includes(SPELLS.text), id).toBe(casts);
      // Finish the phone visit before changing class or widening to the desktop index.
      if (width === 390) {
        await page.goBack();
        await expect(panel(page)).toBeHidden();
      }
    }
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
    expect(await top(heading)).toBeGreaterThanOrEqual(Math.max(await covered(page), await headerBottom(page)) - 1);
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

// ---- the class table and the mark that follows scrolling (#918) ----

const marked = (page: Page) => panel(page).locator('[aria-current="true"]');
/** Two frames: a scroll event and what follows from it are over. */
const settled = (page: Page) => page.evaluate(() => new Promise<void>((resolve) =>
  requestAnimationFrame(() => requestAnimationFrame(() => resolve()))));

/** Records each row that gets the mark from now on, and each change of a live region. */
async function recordMarks(page: Page) {
  await page.evaluate(() => {
    const log = { marks: [] as string[], announced: 0 };
    (window as any).markLog = log;
    new MutationObserver((changes) => {
      for (const { target } of changes) {
        if ((target as Element).getAttribute("aria-current") === "true") log.marks.push(target.firstElementChild!.textContent!);
      }
    }).observe(document.querySelector(".page-index-list")!, { subtree: true, attributeFilter: ["aria-current"] });
    for (const live of document.querySelectorAll('[aria-live], [role="status"], [role="alert"]')) {
      new MutationObserver(() => { log.announced += 1; }).observe(live, { subtree: true, childList: true, characterData: true });
    }
  });
}
const markLog = (page: Page) => page.evaluate(() => (window as any).markLog as { marks: string[]; announced: number });

// Each class writes history four times (class, panel, table and its scroll id). WebKit refuses
// more than 100 writes in 10 seconds. Give each group its own page so the limit cannot lift
// between a refused class scroll id and a successful panel push, losing the jump on Back (#1314).
async function expectTableStops(page: Page, part: number) {
  const all = [...corpus.entries.values()].filter((entry) => entry.kind === "class" || entry.kind === "prestige_class");
  expect(all.filter((entry) => classTable(entry) >= 0).length).toBeGreaterThan(150);
  await installLibrary(page);
  await useWidth(page, 390);
  for (const entry of all.filter((_, index) => index % 8 === part)) {
    const { id, title } = entry;
    await page.goto(`#/entry/${id}`);
    await expect(page.getByRole("heading", { level: 1, name: title, exact: true }), id).toBeVisible();
    if (classTable(entry) < 0) {
      await expect(row(page, TABLE.text), id).toHaveCount(0);
      continue;
    }
    await choose(page, TABLE.text);
    await expect.poll(() => hash(page), id).toBe(`#/entry/${id}?s=table`);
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
test("One tap reaches the class table on every class page that has one, part 5", ({ page }) => expectTableStops(page, 4));
test("One tap reaches the class table on every class page that has one, part 6", ({ page }) => expectTableStops(page, 5));
test("One tap reaches the class table on every class page that has one, part 7", ({ page }) => expectTableStops(page, 6));
test("One tap reaches the class table on every class page that has one, part 8", ({ page }) => expectTableStops(page, 7));

test("The mark follows the place in view and scrolling changes nothing else", async ({ page }) => {
  await installLibrary(page);
  // One class at each width: a walk over the whole page takes WebKit about 10 s.
  for (const { width, id } of [{ width: 320, id: WIZARD }, { width: 1280, id: ROGUE }]) {
    const label = `${id} at ${width}px`;
    await openClass(page, id, width);
    await expect(page.locator(".opt-rows > li").first()).toBeVisible();
    await settled(page);
    const names = (await rowNames(page).allTextContents()).filter((name) => name !== SPELLS.text);
    await recordMarks(page);
    const state = () => page.evaluate(() => ({
      hash: location.hash,
      entries: history.length,
      focus: document.activeElement?.id || document.activeElement?.tagName,
    }));
    const before = await state();
    // Down to the end in steps of less than a feature, then up again.
    const walk = (down: boolean) => page.evaluate(async (down) => {
      const frame = () => new Promise(requestAnimationFrame);
      const end = () => document.documentElement.scrollHeight - innerHeight;
      while (down ? scrollY < end() - 1 : scrollY > 0) {
        scrollBy(0, down ? 60 : -60);
        await frame();
      }
      await frame();
      await frame();
    }, down);
    await walk(true);
    expect((await markLog(page)).marks, label).toEqual(names.slice(1));
    // The column shows the marked row, also where the index is longer than the view.
    if (width === 1280) await expect(marked(page), label).toBeInViewport({ ratio: 0.99 });
    await walk(false);
    const log = await markLog(page);
    expect(log.marks, label).toEqual([...names.slice(1), ...names.slice(0, -1).reverse()]);
    if (width === 1280) await expect(marked(page), label).toBeInViewport({ ratio: 0.99 });
    expect(log.announced, label).toBe(0);
    expect(await state(), label).toEqual(before);
  }
});

test("A chosen row is marked at once and without the rows between, also with reduced motion", async ({ page }) => {
  await installLibrary(page);
  for (const reducedMotion of ["no-preference", "reduce"] as const) {
    await page.emulateMedia({ reducedMotion });
    for (const width of WIDTHS) {
      await openClass(page, WIZARD, width);
      await expect(page.locator(".opt-rows > li").first()).toBeVisible();
      await settled(page);
      // The last part has too little under it to stay the place at the reading line, and so has a
      // short feature.
      const bonus = { text: "Bonus Languages", slug: "", anchor: "bonus-languages" };
      for (const { text, slug, anchor } of [FAVORED, TABLE, bonus, topOf(WIZARD), ARCHETYPES, FEATURES] as Part[]) {
        const label = `${text} at ${width}px, ${reducedMotion}`;
        await openIndex(page);
        await recordMarks(page);
        await row(page, text).click();
        const query = anchor ? `?a=${anchor}` : slug && `?s=${slug}`;
        await expect.poll(() => hash(page), label).toBe(`#/entry/${WIZARD}${query}`);
        await settled(page);
        await settled(page);
        expect((await markLog(page)).marks, label).toEqual([text]);
        await expectCurrent(page, text, label);
      }
      // The reader scrolls away by hand, and the mark leaves the chosen row.
      await page.evaluate(() => scrollTo(0, 0));
      await expectCurrent(page, "Wizard");
      // The address still names Class features. A tap on it goes back there.
      expect(await hash(page)).toBe(`#/entry/${WIZARD}?s=features`);
      await choose(page, FEATURES.text);
      await expectCurrent(page, FEATURES.text);
      await expectAtTop(page, "features");
      await page.evaluate(() => scrollTo(0, 0));
      await expectCurrent(page, "Wizard");
      // A reload keeps the reader's place, not the section that the address names (#1066).
      await page.reload();
      await expect(page.locator(".opt-rows > li").first()).toBeVisible();
      await settled(page);
      expect(await scrollY(page)).toBe(0);
      await expectCurrent(page, "Wizard");
    }
  }
});

test("Back to the plain address marks the place at the offset it returns to", async ({ page }) => {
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
    await expectCurrent(page, "Archetypes");
    await choose(page, TABLE.text);
    await expectAtTop(page, "table");
    await page.goBack();
    await expect.poll(() => scrollY(page)).toBe(y);
    await expectCurrent(page, "Archetypes");
    expect(await hash(page)).toBe(`#/entry/${WIZARD}`);
  }
});

test("The column does not move under a pointer while the page scrolls", async ({ page }) => {
  await installLibrary(page);
  await page.setViewportSize({ width: 1280, height: 500 });
  await page.goto(`#/entry/${WIZARD}`);
  await expect(page.locator(".opt-rows > li").first()).toBeVisible();
  await settled(page);
  const scrolled = () => panel(page).evaluate((el) => el.scrollTop);
  const readArchetypes = () =>
    section(page, "archetypes").evaluate((el) => scrollTo(0, el.getBoundingClientRect().top + scrollY + 400));
  await row(page, "Wizard").hover();
  expect(await scrolled()).toBe(0);
  await readArchetypes();
  await expectCurrent(page, "Archetypes");
  await settled(page);
  expect(await scrolled()).toBe(0);
  // Off the column, the current row comes into view.
  await page.mouse.move(900, 300);
  await expect.poll(scrolled).toBeGreaterThan(0);
  await expect(marked(page)).toBeInViewport({ ratio: 0.99 });
});

test("At 320 px with 200% text and on a phone held sideways every row can be reached", async ({ page }) => {
  await installLibrary(page);
  for (const { width, height, size } of [
    { width: 320, height: 844, size: "200%" },
    { width: 844, height: 390, size: "" },
    { width: 1280, height: 900, size: "200%" },
  ]) {
    await page.setViewportSize({ width, height });
    await page.goto(`#/entry/${WIZARD}`);
    await expect(page.locator(".opt-rows > li").first()).toBeVisible();
    await page.evaluate((size) => { document.documentElement.style.fontSize = size; }, size);
    await settled(page);
    for (const { text, slug, anchor } of [...CLASSES[0].parts.slice(1), { text: "Arcane Bond (Ex or Sp)", slug: "", anchor: "arcane-bond" }]) {
      const label = `${text} at ${width}x${height} ${size}`;
      await openIndex(page);
      expect((await row(page, text).boundingBox())!.height, label).toBeGreaterThanOrEqual(width < 1024 ? 44 : 32);
      await row(page, text).click();
      await expect.poll(() => hash(page), label).toBe(`#/entry/${WIZARD}?${anchor ? `a=${anchor}` : `s=${slug}`}`);
      await expectCurrent(page, text, label);
      const heading = anchor ? page.locator(`#h-${anchor}`) : section(page, slug);
      await expect(heading, label).toBeInViewport();
      expect(await top(heading), label).toBeGreaterThanOrEqual((await covered(page)) - 1);
      expect(await overflow(page), label).toBeLessThanOrEqual(0);
    }
    await page.evaluate(() => { document.documentElement.style.fontSize = ""; });
  }
});
