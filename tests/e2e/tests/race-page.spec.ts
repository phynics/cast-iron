import type { Page } from "@playwright/test";
import { installedTest as test, expect, loadCorpus } from "./fixtures";
import { installLibrary } from "./helpers";

// A race page (#1084): a card with the facts that the standard traits print, the printed text with a
// heading for each standard trait, and the index of a class page for its parts and traits.
// Expectations come from the compiled corpus.

const corpus = loadCorpus();
const isAlternate = (id: string) => id.includes("/alternate-racial-traits/");
const alternatesOf = (race: string) =>
  [...corpus.entries.values()].filter(
    (entry) => entry.kind === "racial_trait" && isAlternate(entry.id) &&
      (entry.relations ?? []).some((relation: any) => relation.kind === "part" && relation.target === `ref/race/${race}`),
  ).length;
const sectionAfter = (race: string, title: string): any[] => {
  const body: any[] = corpus.entries.get(`ref/race/${race}`)!.body;
  const start = body.findIndex((block) => block.t === "heading" && JSON.stringify(block.content).includes(title));
  const end = body.findIndex((block, at) => at > start && block.t === "heading" && block.level <= body[start].level);
  return body.slice(start + 1, end < 0 ? undefined : end);
};

const card = (page: Page) => page.locator(".race-card");
const button = (page: Page) => page.locator("#page-index-button");
const panel = (page: Page) => page.locator("#page-index-panel");
const exactly = (text: string) => new RegExp(`^${text.replace(/[.*+?^${}()|[\]\\]/g, "\\$&")}$`);
const row = (page: Page, name: string) =>
  panel(page).locator("a").filter({ has: page.locator("> span:first-child", { hasText: exactly(name) }) });
const heading = (page: Page, name: string) => page.locator(".rich").getByRole("heading", { name: exactly(name) });
const overflow = (page: Page) => page.evaluate(() => document.documentElement.scrollWidth - innerWidth);
const frames = (page: Page) =>
  page.evaluate(() => new Promise<void>((done) => {
    let left = 12;
    const next = () => (--left ? requestAnimationFrame(next) : done());
    next();
  }));

async function openRace(page: Page, race: string, width: number, query = "") {
  await page.setViewportSize({ width, height: 844 });
  await installLibrary(page);
  await page.goto(`#/entry/ref/race/${race}${query}`);
  await expect(card(page)).toBeVisible();
}

/** The heading stands under the bar, near the top of the view. */
async function expectAtTop(page: Page, id: string) {
  await expect.poll(() => page.locator(`[id="${id}"]`).evaluate((el) => {
    const bar = document.querySelector("#page-index-button")!.getBoundingClientRect();
    const top = el.getBoundingClientRect().top;
    return top >= bar.bottom - 1 && top < bar.bottom + 60;
  })).toBe(true);
}

test("The card has the facts that the standard traits print, and links the other traits", async ({ page }) => {
  await openRace(page, "elf", 390);
  const cells = card(page).locator(".stat-cell");
  await expect(cells.locator("dt")).toHaveText(["Str", "Dex", "Con", "Int", "Wis", "Cha"]);
  await expect(cells.locator("dd")).toHaveText(["–none", "+2", "−2", "+2", "–none", "–none"]);
  await expect(card(page).locator(".stat-row").nth(0)).toHaveText(/^Size Medium\s+Speed 30\sft\.\s*$/);
  await expect(card(page).locator(".stat-row").nth(1)).toHaveText(/^Vision low-light vision\s*$/);
  await expect(card(page).locator(".stat-row").nth(2)).toHaveText(/^Languages Common, Elven\s+bonus Celestial, /);
  const links = card(page).locator(".race-specs a");
  await expect(links).toHaveText(["elven immunities", "elven magic", "keen senses", "weapon familiarity"]);
  // The link goes to the trait on this page, and Back returns to the card.
  await links.nth(2).click();
  await expect(page).toHaveURL(/\?a=trait-keen-senses$/);
  await expectAtTop(page, "h-trait-keen-senses");
  await expect(heading(page, "Keen Senses")).toBeFocused();
  await page.goBack();
  await expect(page).toHaveURL(/race\/elf$/);
  await expect(card(page)).toBeInViewport();

  // A choice stands in one cell. A race that prints a value in no plain words has no place for it.
  await page.goto("#/entry/ref/race/half-orc");
  await expect(cells).toHaveText(["Ability scores+2 to one ability score"]);
  await page.goto("#/entry/ref/race/android");
  await expect(page.getByTestId("entry-title")).toHaveText("Android");
  await expect(cells).toHaveCount(6);
  await expect(card(page).locator("dt", { hasText: /^(Size|Speed|Type)$/ })).toHaveCount(0);
});

test("Every standard trait has a heading over its text, and the trait of a core race links its entry", async ({ page }) => {
  await openRace(page, "half-elf", 390);
  const features = page.locator(".rich .feature-head");
  expect(await features.count()).toBeGreaterThan(5);
  const keen = heading(page, "Keen Senses");
  await expect(page.locator(".rich")).toContainText("Half-Elves receive a +2 racial bonus on Perception skill checks.");
  await expect(keen.getByRole("link")).toHaveAttribute("href", "#/entry/ref/racial-trait/half-elf/keen-senses");
  // The link opens the trait's own page, and Back returns to the same place.
  await keen.scrollIntoViewIfNeeded();
  await frames(page);
  await keen.getByRole("link").click();
  await expect(page.getByTestId("entry-title")).toHaveText("Keen Senses");
  await page.goBack();
  await expect(page.getByTestId("entry-title")).toHaveText("Half-Elf");
  await expect(keen).toBeInViewport();

  // A race that prints the texts: the bold label is the heading, and its tag stays with it.
  await page.goto("#/entry/ref/race/reptoid");
  await expect(heading(page, "Change Shape (Su)")).toBeVisible();
  await expect(page.locator(".rich")).toContainText("+2 Strength, +2 Charisma, -2 Dexterity: Reptoids are both manipulative");
});

test("The index lists the parts and the standard traits, with the number of class options and alternates", async ({ page }) => {
  await openRace(page, "elf", 1280);
  const names = panel(page).locator("a > span:first-child");
  await expect(names.nth(0)).toHaveText("Elf");
  await expect(names.nth(1)).toHaveText("Racial traits");
  await expect(names.nth(2)).toHaveText("Attributes");
  const classes = sectionAfter("elf", "Favored Class Options").filter((block) => block.t === "heading").length;
  await expect(row(page, "Favored class options").locator(".jump-count")).toHaveText(`${classes}`);
  await expect(row(page, "Alchemist")).toHaveCount(0);
  await expect(row(page, "Arctic Elf")).toHaveCount(1);
  const last = panel(page).locator("a").last();
  await expect(last).toHaveText(`Alternate traits ${alternatesOf("elf")}`);
  await expect(page.locator("#rel-traits")).toHaveText(`Alternate racial traits ${alternatesOf("elf")}`);
  await expect(page.locator(".article-contents")).toHaveCount(0);
  // The last row leads to the panel below the text, on this page.
  await last.click();
  await expect(page).toHaveURL(/\?a=rel-traits$/);
  await expect(page.locator("#rel-traits")).toBeInViewport();
  await expect(page.locator("#rel-traits")).toBeFocused();
  await expect(last).toHaveAttribute("aria-current", "true");

  // On a phone the bar names the trait on screen and a row closes the panel.
  await page.setViewportSize({ width: 390, height: 844 });
  await page.goto("#/entry/ref/race/trox");
  await expect(page.getByTestId("entry-title")).toHaveText("Trox");
  await button(page).click();
  await expect(panel(page)).toBeVisible();
  await row(page, "Frenzy").click();
  await expect(panel(page)).toBeHidden();
  await expect(page).toHaveURL(/\?a=trait-frenzy$/);
  await expectAtTop(page, "h-trait-frenzy");
  await expect(button(page)).toContainText("Frenzy");
});

test("Addresses of a trait and of a class option open there, also after a reload and with Back", async ({ page }) => {
  // The Medium class and the Medium size are both on the page, and an old address means the class.
  await openRace(page, "elf", 390, "?a=medium");
  await expectAtTop(page, "h-medium");
  await expect(page.locator("#h-medium")).toHaveText("Medium");
  await expect(page.locator("#h-trait-medium")).toHaveCount(1);
  await expect(button(page)).toContainText("Favored class options");
  await page.reload();
  await expect(card(page)).toBeAttached();
  await expectAtTop(page, "h-medium");
  await page.goto("#/entry/ref/race/elf?a=trait-elven-magic");
  await expectAtTop(page, "h-trait-elven-magic");
  await page.goBack();
  await expectAtTop(page, "h-medium");
});

test("At 320 px with 200% text no race page scrolls sideways", async ({ page }) => {
  await openRace(page, "half-orc", 320);
  const races = [...corpus.entries.values()].filter((entry) => entry.kind === "race" && entry.id.startsWith("ref/race/"));
  expect(races.length).toBeGreaterThan(70);
  const wide: string[] = [];
  for (const race of races) {
    await page.goto(`#/entry/${race.id}`);
    await expect(page.getByTestId("entry-title")).toHaveText(race.title);
    await page.evaluate(() => { document.documentElement.style.fontSize = "200%"; });
    if ((await overflow(page)) > 0) wide.push(`${race.title} ${await overflow(page)}`);
  }
  expect(wide).toEqual([]);
});
