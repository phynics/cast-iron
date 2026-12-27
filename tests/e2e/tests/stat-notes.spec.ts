import fs from "node:fs";
import path from "node:path";
import { type Page } from "@playwright/test";
import { installedTest, expect, loadCorpus, GENERATED } from "./fixtures";
import { installLibrary, writeMeta } from "./helpers";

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
