import type { Page } from "@playwright/test";
import { installedTest as test, expect, loadCorpus } from "./fixtures";
import { bodyHeadings, installLibrary, storedMeta, writeMeta } from "./helpers";

// An archetype page (#1185): the card of its trades, the line that counts the archetypes it combines
// with, and the index that every entry of four headings or more has in place of `On this page`.

const corpus = loadCorpus();
const ZEN = "ref/arc-monk/zen-archer";
const OENOPION = "ref/arc-alchemist/oenopion-researcher";

const card = (page: Page) => page.locator(".trade-card");
const combines = (page: Page) => page.locator(".entry-head .combines");
const button = (page: Page) => page.locator("#page-index-button");
const panel = (page: Page) => page.locator("#page-index-panel");
const overflow = (page: Page) => page.evaluate(() => document.documentElement.scrollWidth - innerWidth);

async function open(page: Page, address: string, title: string) {
  await page.goto(`#/entry/${address}`);
  await expect(page.getByTestId("entry-title")).toHaveText(title);
}

/** The heading stands under the masthead and the bar, near the top of the view. */
async function expectAtTop(page: Page, id: string) {
  await expect.poll(() => page.locator(`[id="${id}"]`).evaluate((el) => {
    const bars = ["header.app-header", ".page-index-bar"].map((bar) => document.querySelector(bar)?.getBoundingClientRect().bottom ?? 0);
    const top = el.getBoundingClientRect().top;
    return top >= Math.max(...bars) - 1 && top < Math.max(...bars) + 60;
  })).toBe(true);
}

test("The card names what each feature replaces, and a name leads to its text and back", async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 });
  await installLibrary(page);
  await open(page, ZEN, "Zen Archer");
  const rows = card(page).getByRole("listitem");
  // The trades that name no feature stand first, then the features by level.
  await expect(rows.nth(0)).toHaveText("Alters Weapon and armor proficiency");
  await expect(rows.nth(1)).toHaveText("Replaces The monk's normal bonus feats");
  await expect(rows.filter({ hasText: "Way of the Bow" })).toHaveText(/^Level 2 Way of the Bow replaces Evasion\s*$/);
  await expect(rows.filter({ hasText: "Flurry of Blows" })).toHaveText(/^Level 1 Flurry of Blows altered\s*$/);
  const levels = (await rows.locator(".trade-level").allTextContents()).map((text) => Number(text.replace("Level ", "")));
  expect(levels).toEqual([...levels].sort((a, b) => a - b));
  await expect(page.locator(".entry-facts")).toHaveCount(0);

  // The whole row is the target, and the rows meet without an overlap.
  const boxes = await rows.evaluateAll((all) => all.map((el) => el.getBoundingClientRect()).map(({ y, bottom }) => ({ y, bottom })));
  for (const [at, box] of boxes.slice(1).entries()) expect(box.y).toBeGreaterThanOrEqual(boxes[at].bottom - 0.5);
  const reflexive = rows.filter({ hasText: "Reflexive Shot" });
  await reflexive.scrollIntoViewIfNeeded();
  const before = await page.evaluate(() => scrollY);
  const box = (await reflexive.boundingBox())!;
  await page.mouse.click(box.x + box.width - 8, box.y + box.height / 2);
  await expect(page).toHaveURL(/zen-archer\?a=reflexive-shot$/);
  await expectAtTop(page, "h-reflexive-shot");
  await expect(page.locator("#h-reflexive-shot")).toBeFocused();
  await expect(button(page)).toContainText("Reflexive Shot");
  await page.goBack();
  await expect.poll(async () => Math.abs((await page.evaluate(() => scrollY)) - before)).toBeLessThan(5);

  // An archetype with fewer than four headings has no index. Its names lead to the text all the same,
  // and a page of a book keeps the book.
  await open(page, `${OENOPION}?book=inner-sea-magic`, "Oenopion Researcher");
  await expect(panel(page)).toHaveCount(0);
  await card(page).getByRole("link", { name: "Acid Resistance" }).press("Enter");
  await expect(page).toHaveURL(/oenopion-researcher\?a=acid-resistance&book=inner-sea-magic$/);
  await expect(page.locator("#h-acid-resistance")).toBeFocused();

  // An archetype without recorded trades has no card.
  await open(page, "ref/arc-magus/fiend-flayer", "Fiend Flayer");
  await expect(card(page)).toHaveCount(0);
  await expect(combines(page)).toHaveText(/^Combinations not checked/);
});

test("The line counts what the archetype list shows, opens it, and follows the active books", async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 });
  await installLibrary(page);
  for (const [id, title, home] of [
    [OENOPION, "Oenopion Researcher", "Alchemist"],
    [ZEN, "Zen Archer", "Monk"],
    // A familiar archetype leads to the list of the familiar (#1064).
    ["ref/arc-familiar/mauler", "Mauler", "Familiar"],
  ]) {
    await open(page, id, title);
    const line = combines(page).getByRole("link");
    await expect(line).toHaveText(/^Combines with (none|[\d,]+) of [\d,]+ archetypes?\s*$/);
    const text = (await line.textContent())!.trim();
    const unchecked = Number(/(\d+) not checked/.exec((await combines(page).textContent())!)?.[1] ?? 0);
    await line.click();
    await expect(page.getByTestId("entry-title")).toHaveText(home);
    await expect(page).toHaveURL(new RegExp(`s=archetypes&with=${encodeURIComponent(id)}$`));
    await expect(page.locator(".arch-list .list-count")).toContainText(
      text.replace("Combines with ", "").replace("none", "0"),
    );
    await expect(page.locator(".arch-list h4.arch-unchecked + .hint + ul > li")).toHaveCount(unchecked);
    await expect(page.getByRole("button", { name: `Combine with: ${title}` })).toBeInViewport();
    await page.goBack();
    await expect(page.getByTestId("entry-title")).toHaveText(title);
    await expect(line).toBeInViewport();
  }

  // A book less makes the list shorter. Without the archetype's own book there is no line.
  const total = async () => Number(/of ([\d,]+)/.exec((await combines(page).textContent())!)![1]);
  await open(page, ZEN, "Zen Archer");
  const all = await total();
  const off: string[] = (await storedMeta(page, "disabled_books")) ?? [];
  const turnOff = async (books: string[]) => {
    await writeMeta(page, "disabled_books", [...off, ...books]);
    await page.reload();
    await expect(page.getByTestId("entry-title")).toHaveText("Zen Archer");
  };
  await turnOff(["ultimate-combat"]);
  await expect.poll(total).toBeLessThan(all);
  await turnOff(corpus.entries.get(ZEN)!.source_ids);
  await expect(page.locator(".disabled-book-notice")).toBeVisible();
  await expect(card(page)).toBeVisible();
  await expect(combines(page)).toHaveCount(0);
});

test("Any entry of four headings has the index, and one of three keeps its side panel", async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 900 });
  await installLibrary(page);
  const names = panel(page).locator("a > span:first-child");
  // The index of an archetype has the tag and the level of each feature.
  await open(page, ZEN, "Zen Archer");
  await expect(names.first()).toHaveText("Zen Archer");
  await expect(panel(page).locator("a").filter({ hasText: "Trick Shot" })).toHaveText(/^Trick Shot \(Su\) Level 11$/);
  await expect(page.locator(".article-contents")).toHaveCount(0);
  // With an index the lists of links are closed rows at the end.
  const folds = page.locator(".entry-refs details.ref-fold");
  await expect(folds.first()).toBeAttached();
  for (const fold of await folds.all()) await expect(fold).toHaveJSProperty("open", false);
  // The card and the index start on one line, side by side.
  const [cardBox, indexBox] = [(await card(page).boundingBox())!, (await panel(page).boundingBox())!];
  expect(Math.abs(cardBox.y - indexBox.y)).toBeLessThan(4);
  expect(indexBox.x + indexBox.width).toBeLessThan(cardBox.x);

  await open(page, OENOPION, "Oenopion Researcher");
  await expect(panel(page)).toHaveCount(0);
  await expect(folds.first()).toHaveJSProperty("open", true);

  // A feat, a spell and a rule. A row leads to its heading and is marked.
  for (const [id, title] of [["ref/feat/magic-trick", "Magic Trick"], ["ref/spell/ceremony", "Ceremony"], ["ref/ability/animal-tricks", "Animal Tricks"], ["ref/rule/aiming-a-spell", "Aiming a Spell"]]) {
    await open(page, id, title);
    const printed = bodyHeadings(corpus.entries.get(id)!).filter((heading) => heading.level < 6 && heading.text.trim()).map((heading) => heading.text.trim());
    await expect(names).toHaveText([title, ...printed]);
    const row = panel(page).locator("a").nth(3);
    const anchor = new URLSearchParams((await row.getAttribute("href"))!.split("?")[1]).get("a")!;
    await row.click();
    await expectAtTop(page, `h-${anchor}`);
    await expect(row).toHaveAttribute("aria-current", "true");
  }

  // A rule has no breadcrumb: its title stays above, with the index and the text side by side below.
  await expect(page.locator(".entry > .crumbs")).toHaveCount(0);
  const [head, index, text] = await Promise.all([".entry-head", ".page-index", ".entry > .rich"].map(async (part) => (await page.locator(part).boundingBox())!));
  expect(head.y + head.height).toBeLessThanOrEqual(index.y + 1);
  expect(Math.abs(index.y - text.y)).toBeLessThan(4);
  expect(index.x + index.width).toBeLessThan(text.x);

  // The familiar's list of archetypes is a row with its number, and its address stays.
  await open(page, "ref/sidekick/familiar?s=archetypes", "Familiar");
  const last = panel(page).locator("a").last();
  await expect(last).toHaveText(/^Archetypes \d+$/);
  await expect(last).toHaveAttribute("href", /\?s=archetypes$/);
  await expect(last).toHaveAttribute("aria-current", "true");
});

test("A long creature has a page index alongside its rated stat sets", async ({ page }) => {
  await installLibrary(page);
  for (const width of [390, 1280]) {
    await page.setViewportSize({ width, height: 844 });
    await open(page, "ref/monster/giant-cockroach-exoskeleton", "Giant Cockroach Exoskeleton");
    await expect(panel(page)).toHaveCount(0);
    await open(page, "ref/monster/aether-elemental", "Aether Elemental");
    await expect(page.locator(".article-contents")).toHaveCount(0);
    await expect(page.locator(".stat-sets a")).toHaveCount(6);
    await expect(page.locator(".stat-sets a").nth(2)).toContainText("CR 5");
    if (width === 390) await button(page).click();
    const row = panel(page).getByRole("link", { name: "Large Aether Elemental", exact: true });
    await expect(row).toHaveAttribute("href", /[?]a=stat-large$/);
    await row.click();
    await expectAtTop(page, "h-stat-large");
    await expect(page.locator("#h-stat-large")).toBeFocused();
    if (width === 390) await expect(button(page)).toContainText("Large Aether Elemental");
    else await expect(row).toHaveAttribute("aria-current", "true");
    await expect(page.locator(".entry-refs details[open]")).toHaveCount(0);
    expect(await overflow(page)).toBeLessThanOrEqual(0);
  }
});

test("The card fits 320 px and large text", async ({ page }) => {
  await page.setViewportSize({ width: 320, height: 700 });
  await installLibrary(page);
  await open(page, ZEN, "Zen Archer");
  const row = card(page).getByRole("listitem").filter({ hasText: "Way of the Bow" });
  const under = () => row.evaluate((el) => el.querySelector(".trade-words")!.getBoundingClientRect().top >= el.querySelector("a")!.getBoundingClientRect().bottom - 2);
  expect(await under()).toBe(false);
  expect(await overflow(page)).toBeLessThanOrEqual(0);
  for (const width of [390, 320]) {
    await page.setViewportSize({ width, height: 700 });
    await page.evaluate(() => { document.documentElement.style.fontSize = "200%"; });
    await expect.poll(under).toBe(true);
    await expect.poll(() => overflow(page)).toBeLessThanOrEqual(0);
  }
});
