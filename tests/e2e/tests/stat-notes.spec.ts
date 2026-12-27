import fs from "node:fs";
import path from "node:path";
import { type Page } from "@playwright/test";
import { installedTest, expect, goOffline, loadCorpus, GENERATED } from "./fixtures";
import { installLibrary, waitControlled, writeMeta } from "./helpers";

// The notes on the lines of a creature's stat block (#1155). The expected texts come from the
// compiled library.

const corpus = loadCorpus();
const texts = new Map<string, any>(
  JSON.parse(fs.readFileSync(path.join(GENERATED, corpus.version, "stat-terms.json"), "utf8"))
    .terms.map((term: any) => [term.id, term]),
);
const label = (page: Page, name: string) => page.locator(".stat-block").getByRole("button", { name, exact: true });
const note = (page: Page) => page.locator(".term-note:popover-open[data-placed]");
const open = async (page: Page, entry: string) => {
  await page.goto(`#/entry/${entry}`);
  await expect(page.locator(".stat-block").first()).toBeVisible();
};

installedTest("A label opens a note with the terms of its line, and nothing moves", async ({ page }) => {
  await installLibrary(page);
  await open(page, "ref/monster/akhlut");
  await expect(page.locator(".term")).toHaveText(
    ["Senses", "AC", "DR", "Immune", "Weaknesses", "Melee", "Space", "Special Attacks", "1/day", "CMB", "Feats", "SQ"]);
  await expect(page.locator(".stat-block a.xref", { hasText: "Dodge" })).toHaveCount(0);

  const senses = label(page, "Senses");
  const places = () => page.locator(".stat-row, .stat-cell").evaluateAll((rows) => rows.map((row) => row.getBoundingClientRect().top + scrollY));
  const before = await places();
  await senses.click();
  await expect(note(page).getByRole("link")).toHaveText(["Darkvision", "Low-Light Vision", "Scent", "Snow Vision"]);
  expect(await places()).toEqual(before);
  await expect(senses).toBeFocused();
  const rows = note(page).getByRole("listitem");
  await expect(rows.nth(0)).toContainText(texts.get("ref/umr/darkvision").text);
  await expect(rows.nth(0).locator("small")).toHaveText(/ p\. \d+$/);
  await expect(rows.nth(3)).toContainText("An akhlut can see perfectly well in snowy conditions");
  await expect(rows.nth(3).locator("small")).toHaveText("Below");

  // A second press, Escape and a press elsewhere close it. Another label takes over.
  await senses.click();
  await expect(note(page)).toHaveCount(0);
  await senses.press("Enter");
  await expect(note(page)).toHaveCount(1);
  await page.keyboard.press("Escape");
  await expect(note(page)).toHaveCount(0);
  await expect(senses).toBeFocused();
  await label(page, "AC").click();
  await expect(note(page).getByRole("link")).toHaveText("Touch and flat-footed");
  await label(page, "Feats").click();
  await expect(note(page)).toHaveCount(1);
  await expect(note(page).getByRole("link")).toHaveCount(9);
  await page.locator("h1").click();
  await expect(note(page)).toHaveCount(0);
});

installedTest("The links of a note lead to the entry and down the page", async ({ page }) => {
  await installLibrary(page);
  await open(page, "ref/monster/akhlut");
  await label(page, "Senses").press("Enter");
  await expect(note(page)).toHaveCount(1);
  await page.keyboard.press("Tab");
  await expect(note(page).getByRole("link", { name: "Darkvision" })).toBeFocused();
  await note(page).getByRole("link", { name: "Snow Vision" }).press("Enter");
  await expect(page).toHaveURL(/a=snow-vision/);
  await expect(note(page)).toHaveCount(0);
  const ability = page.locator("#h-snow-vision");
  await expect(ability).toBeFocused();
  await expect(ability).toBeInViewport();
  await label(page, "Senses").press("Enter");
  await note(page).getByRole("link", { name: "Scent" }).click();
  await expect(page.getByTestId("entry-title")).toHaveText("Scent");
});

installedTest("The texts follow the books of the reader", async ({ page }) => {
  await installLibrary(page);
  const scent = texts.get("ref/umr/scent");
  const all = corpus.catalog.sources.map((source) => source.id);
  const title = (id: string) => corpus.catalog.sources.find((source) => source.id === id)!.title;
  const [book, number] = scent.pages.find(([id]: [string, string]) => id === "bestiary-2");
  await writeMeta(page, "disabled_books", all.filter((id) => !["bestiary-3", book].includes(id)));
  await page.reload();
  await open(page, "ref/monster/akhlut");
  // Feats, spells and the written lines on values are in the Core Rulebook.
  await expect(page.locator(".term")).toHaveText(["Senses", "DR", "Immune", "Weaknesses", "Melee", "Special Attacks", "SQ"]);
  await label(page, "Senses").click();
  await expect(note(page).getByRole("listitem").filter({ hasText: "Scent" }).locator("small")).toHaveText(`${title(book)} p. ${number}`);
});

installedTest("Notes fit a narrow view with large text, and paper has no marks", async ({ page }) => {
  await installLibrary(page);
  await page.setViewportSize({ width: 320, height: 640 });
  await open(page, "ref/monster/akhlut");
  await page.evaluate(() => { document.documentElement.style.fontSize = "200%"; });
  for (const name of ["Senses", "AC", "Feats"]) {
    await label(page, name).scrollIntoViewIfNeeded();
    await label(page, name).click();
    const box = (await note(page).boundingBox())!;
    expect(box.x).toBeGreaterThanOrEqual(0);
    expect(box.x + box.width).toBeLessThanOrEqual(320);
    expect(box.y).toBeGreaterThanOrEqual(0);
    expect(box.y + box.height).toBeLessThanOrEqual(640);
    await page.keyboard.press("Escape");
  }
  expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(320);
  await page.emulateMedia({ media: "print" });
  expect(await label(page, "Senses").evaluate((button) => getComputedStyle(button).textDecorationLine)).toBe("none");
});

installedTest("Attack links use the line matches and preserve the printed words and other destinations", async ({ page }) => {
  await installLibrary(page);
  const links = page.locator(".stat-block dd a.xref");
  await open(page, "ref/monster/wolf");
  await expect(links).toHaveText(["trip"]);
  await open(page, "ref/monster/akhlut");
  await expect(links).toHaveText(["grab", "swallow whole"]);
  await expect(links.last()).toHaveAttribute("href", "#/entry/ref/umr/swallow-whole");
  await expect(label(page, "Special Attacks").locator("../..")).toContainText(
    "savage bite, shore storming, swallow whole (2d8+15 bludgeoning damage plus 4d6 cold, AC 19, 18 hp)",
  );
  await label(page, "SQ").click();
  await expect(note(page).getByRole("link")).toHaveText(["Change Shape", "Beast Shape III", "Hold Breath", "Snow Walking"]);
  await open(page, "ref/monster/devil-pit-fiend");
  await expect(links).toHaveText(["grab", "constrict", "Hell"]);
  await expect(links.last()).toHaveAttribute("href", "#/entry/ref/rule/hell");
  await label(page, "Melee").click();
  await expect(note(page).getByRole("link")).toHaveText(["Poison", "Disease", "Grab"]);
});

const attack = (page: Page, name: string) =>
  page.locator(".stat-block dd").getByRole("link", { name, exact: true });
installedTest("Without native popovers saved ability links and printed SQ links stay usable", async ({ page }) => {
  await installLibrary(page);
  await page.evaluate(() => Reflect.deleteProperty(HTMLElement.prototype, "showPopover"));
  await open(page, "ref/monster/akhlut?a=snow-vision");
  await expect(page.locator("#h-snow-vision")).toBeInViewport();
  await expect(page.locator(".stat-block .term")).toHaveCount(0);
  const links = page.locator(".stat-block dd a.xref");
  await expect(links).toHaveText(["grab", "change shape", "beast shape III", "hold breath"]);
  await expect(links.nth(1)).toHaveAttribute("href", "#/entry/ref/umr/change-shape");
  await expect(links.nth(2)).toHaveAttribute("href", "#/entry/ref/spell/beast-shape-3");
  await links.last().click();
  await expect(page.getByTestId("entry-title")).toHaveText("Hold Breath");
});

installedTest("Disabled attack rules keep only their original destinations", async ({ page }) => {
  await installLibrary(page);
  const wyvern = "ref/monster/aashaqs-wyvern";
  await open(page, wyvern);
  await expect(attack(page, "poison")).toHaveCount(1);
  await expect(attack(page, "rake")).toHaveCount(1);
  await writeMeta(page, "disabled_books", corpus.catalog.sources.map(source => source.id)
    .filter(id => id !== "isles-of-the-shackles"));
  await page.reload();
  await expect(attack(page, "grab")).toHaveAttribute("href", "#/entry/ref/umr/grab");
  await expect(attack(page, "poison")).toHaveCount(0);
  await expect(attack(page, "rake")).toHaveCount(0);
  await label(page, "Special Attacks").click();
  await expect(note(page).getByRole("link")).toHaveText("Breath Weapon");
});

const preview = (page: Page) => page.locator("#rule-link-preview");

async function centeredAttack(page: Page) {
  const grab = attack(page, "grab");
  await grab.evaluate(el => el.scrollIntoView({ block: "center" }));
  await page.evaluate(() => new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve))));
  return grab;
}

installedTest("Touch reads one attack offline and gives the link or Open the next tap", async ({ page, hasTouch, context, server }) => {
  installedTest.skip(!hasTouch, "Touch interaction");
  await installLibrary(page);
  await waitControlled(page);
  await goOffline(context, server);
  await page.reload();
  await open(page, "ref/monster/akhlut");
  // Placing Grab above centre leaves both links exposed when Swallow Whole opens.
  const grab = await centeredAttack(page);
  await page.evaluate(() => scrollBy(0, 130));
  const swallow = attack(page, "swallow whole");
  const panel = preview(page);
  const before = await grab.boundingBox();
  const offset = await page.evaluate(() => scrollY);
  await swallow.tap();
  await expect(panel.getByRole("link", {name: "Open Swallow Whole"})).toBeVisible();
  await grab.tap();
  await expect(panel).toContainText(texts.get("ref/umr/grab").text);
  const openGrab = panel.getByRole("link", {name: "Open Grab"});
  await expect(openGrab).toBeFocused();
  await expect(openGrab).toBeInViewport();
  await expect(panel).toContainText(/Monster rule · Bestiary.* p\. \d+/);
  await expect(grab).toHaveAttribute("aria-describedby", "rule-link-preview");
  await expect(swallow).not.toHaveAttribute("aria-describedby");
  expect(await grab.boundingBox()).toEqual(before);
  expect((await panel.boundingBox())!.y).toBeGreaterThanOrEqual(
    await grab.evaluate(el => el.closest(".stat-row")!.getBoundingClientRect().bottom - 1),
  );
  await page.waitForTimeout(1200);
  await grab.tap();
  await expect(page.getByTestId("entry-title")).toHaveText("Grab");
  await page.goBack();
  await expect(page.getByTestId("entry-title")).toHaveText("Akhlut");
  await expect.poll(async () => Math.abs(await page.evaluate(() => scrollY) - offset)).toBeLessThan(2);
  await expect(panel).toBeHidden();

  await grab.tap();
  await expect(openGrab).toBeVisible();
  await label(page, "Melee").tap();
  await expect(panel).toBeHidden();
  await expect(note(page)).toContainText("Critical range");
  await label(page, "Melee").tap();
  await grab.tap();
  await expect(panel).toBeVisible();
  await page.touchscreen.tap(12, 210);
  await expect(panel).toBeHidden();
  await grab.tap();
  await expect(panel).toBeVisible();
  await page.evaluate(() => scrollBy(0, 30));
  await expect(panel).toBeHidden();
  const afterScroll = await page.evaluate(() => scrollY);
  await grab.tap();
  await openGrab.tap();
  await expect(page.getByTestId("entry-title")).toHaveText("Grab");
  await page.goBack();
  await expect(page.getByTestId("entry-title")).toHaveText("Akhlut");
  await expect(panel).toBeHidden();
  await expect.poll(async () => Math.abs(await page.evaluate(() => scrollY) - afterScroll)).toBeLessThan(2);
  // A prose link on the very same creature keeps its native first tap.
  await page.locator('p[data-rule-prose] a[href="#/entry/ref/rule/charge"]').first().tap();
  await expect(page).toHaveURL(/entry\/ref\/rule\/charge$/);
});

installedTest("Escape returns focus from Open to the touched rule only", async ({ page, hasTouch }) => {
  installedTest.skip(!hasTouch, "Touch interaction");
  await installLibrary(page);
  await open(page, "ref/monster/akhlut");
  const grab = await centeredAttack(page);
  const openGrab = preview(page).getByRole("link", { name: "Open Grab" });
  await grab.tap();
  await expect(openGrab).toBeFocused();
  const offset = await page.evaluate(() => scrollY);
  await page.keyboard.press("Escape");
  await expect(grab).toBeFocused();
  await expect(grab).not.toHaveAttribute("aria-describedby");
  // A focus-triggered or delayed hover preview must not come back.
  await page.waitForTimeout(400);
  await expect(preview(page)).toBeHidden();
  expect(await page.evaluate(() => scrollY)).toEqual(offset);

  await grab.tap();
  await expect(openGrab).toBeFocused();
  const melee = label(page, "Melee");
  await melee.focus();
  await expect(openGrab).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(preview(page)).toBeHidden();
  await expect(melee).toBeFocused();
});

async function delayStatText(page: Page) {
  await page.evaluate(() => {
    const match = Cache.prototype.match;
    Cache.prototype.match = async function (request, options) {
      const response = await match.call(this, request, options);
      if (String(request).includes("stat-terms.json")) {
        await new Promise<void>(resume => Reflect.set(window, "resumeStatText", resume));
      }
      return response;
    };
  });
  await open(page, "ref/monster/akhlut");
  // The read started with the creature, before a touch.
  await page.waitForFunction(() => Boolean(Reflect.get(window, "resumeStatText")));
}

installedTest("SQ destinations work while offline details load and keep focus as they arrive", async ({ page, context, server }) => {
  await installLibrary(page);
  await waitControlled(page);
  await goOffline(context, server);
  await delayStatText(page);
  const sq = label(page, "SQ");
  await sq.click();
  const links = note(page).getByRole("link");
  await expect(links).toHaveText(["Change Shape", "Beast Shape III", "Hold Breath", "Snow Walking"]);
  await expect(links.nth(1)).toHaveAttribute("href", "#/entry/ref/spell/beast-shape-3");
  await expect(note(page)).not.toContainText(texts.get("ref/umr/hold-breath").text);
  await links.nth(1).click();
  await expect(page.getByTestId("entry-title")).toHaveText("Beast Shape III");
  await page.goBack();
  await expect(page.getByTestId("entry-title")).toHaveText("Akhlut");
  await label(page, "Feats").click();
  await expect(note(page).getByRole("link")).toHaveCount(9);
  await sq.press("Enter");
  const hold = note(page).getByRole("link", { name: "Hold Breath" });
  await hold.focus();
  await page.evaluate(() => Reflect.get(window, "resumeStatText")());
  await expect(note(page)).toContainText(texts.get("ref/umr/hold-breath").text);
  await expect(hold).toBeFocused();
  await expect(hold).toBeInViewport();
  await expect(page.locator(".term-note[data-placed]")).toHaveCount(1);
  await page.keyboard.press("Escape");
  await expect(note(page)).toHaveCount(0);
});

installedTest("Touch never waits for a delayed offline stat text or a missing one", async ({ page, hasTouch, context, server }) => {
  installedTest.skip(!hasTouch, "Touch interaction");
  await installLibrary(page);
  await waitControlled(page);
  await goOffline(context, server);
  await delayStatText(page);
  await attack(page, "grab").tap();
  await expect(page.getByTestId("entry-title")).toHaveText("Grab");
  await page.evaluate(() => Reflect.get(window, "resumeStatText")());
  await open(page, "ref/monster/devil-pit-fiend");
  await attack(page, "Hell").tap();
  await expect(page).toHaveURL(/entry\/ref\/rule\/hell$/);
  await expect(preview(page)).toBeHidden();
});

installedTest("Mouse, keyboard and assistive activation still open the rule directly", async ({ page, hasTouch }) => {
  await installLibrary(page);
  await open(page, "ref/monster/akhlut");
  const grab = await centeredAttack(page);
  if (!hasTouch) {
    await grab.hover();
    await expect(page.getByRole("tooltip")).toContainText(texts.get("ref/umr/grab").text);
    await grab.click();
    await expect(page.getByTestId("entry-title")).toHaveText("Grab");
    await page.goBack();
    await expect(page.getByTestId("entry-title")).toHaveText("Akhlut");
    await page.keyboard.press("Tab");
    await grab.focus();
    await expect(page.getByRole("tooltip")).toContainText(texts.get("ref/umr/grab").text);
    await grab.press("Enter");
  } else {
    await grab.evaluate(el => (el as HTMLElement).click());
  }
  await expect(page.getByTestId("entry-title")).toHaveText("Grab");
});
