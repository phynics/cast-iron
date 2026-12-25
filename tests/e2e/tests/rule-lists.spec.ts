import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { type Page } from "@playwright/test";
import { installedTest, test, expect, loadCorpus, distManifest, logicalPath, GENERATED } from "./fixtures";
import { allSpellRows, bookSources, count, installLibrary, visibleWithout, waitHomeIdle, waitReady, writeMeta } from "./helpers";

// The lists of 1.5.0 (#1168, #1170, #1171): mythic versions under their spells, the categories "Occult
// rituals" and "Monster rules", the Slot menu of items and the CR menu of templates. The expected
// numbers come from the compiled library.

const corpus = loadCorpus();
const read = (name: string) => JSON.parse(fs.readFileSync(path.join(GENERATED, corpus.version, name), "utf8"));
const rules = read("rule-lists.json");
const lists = read("lists.json");
const stubs = new Map(corpus.catalog.entries.map((stub) => [stub.id, stub]));
const mythic: [number, string, string][] = lists.mythic;
const main = (page: Page) => page.locator("main");
const listCount = (page: Page) => main(page).locator(".list-count");
const hash = (page: Page) => new URL(page.url()).hash;
/** The panel of the menu whose button has `name`, opened. */
async function openMenu(page: Page, name: string) {
  const button = main(page).getByRole("button", { name, exact: true });
  await button.click();
  return page.locator(`#${await button.getAttribute("aria-controls")}`);
}
const labels = (texts: string[]) => texts.map((text) => text.trim());

installedTest("A mythic version is a row under its spell, and the count is spells only", async ({ page }) => {
  await installLibrary(page);
  const wizard = lists.classes.find((list: any) => list.name === "Wizard");
  const first: number[] = wizard.levels.find((level: any) => level.level === 1).spells;
  const own = mythic.filter(([spell]) => first.includes(spell));
  expect(own.length).toBeGreaterThan(20);
  await page.goto("#/spells/Wizard/1");
  await expect(listCount(page)).toHaveText(`${count(first.length)} spells`);
  await allSpellRows(page);
  const rows = page.locator(".mythic-row");
  await expect(rows).toHaveCount(own.length);
  await expect(page.locator(".spell-row")).toHaveCount(first.length + own.length);

  // Each stands right below its spell.
  const pairs = await rows.evaluateAll((nodes) => nodes.map((node) =>
    [node.previousElementSibling!, node].map((row) => decodeURIComponent(row.querySelector("a")!.hash.slice("#/entry/".length)))));
  expect(pairs.sort()).toEqual(own.map(([spell, id]) => [lists.spells[spell][0], id]).sort());

  // The name, the book and the line; the row is set in.
  const row = rows.filter({ hasText: "Protection from Evil, Mythic" });
  const [, id, line] = own.find(([, id]) => stubs.get(id)!.title === "Protection from Evil, Mythic")!;
  await expect(row.locator(".spell-book")).toHaveText("Mythic Adventures");
  await expect(row.locator(".spell-gist")).toHaveText(line);
  const spell = page.locator(".spell-row", { has: page.getByRole("link", { name: "Protection from Evil", exact: true }) });
  expect((await row.boundingBox())!.x).toBeGreaterThan((await spell.boundingBox())!.x + 8);

  // The name filter and a school keep the pair together.
  await page.locator("#list-filter").fill("protection from evil");
  await expect(listCount(page)).toHaveText(new RegExp(`^\\d+ of ${count(first.length)} spells · Show all$`));
  await expect(row).toBeVisible();
  await expect(spell).toBeVisible();
  await (await openMenu(page, "School: All schools")).getByRole("checkbox", { name: /^School Abjuration, / }).check();
  await expect(row).toBeVisible();

  // Compact: the name alone.
  await page.getByRole("button", { name: "Compact rows" }).click();
  await expect(row.locator(".spell-row-meta")).toBeHidden();
  await expect(row.locator(".spell-book")).toBeHidden();
  await expect(spell.locator(".spell-row-meta")).toBeVisible();
  await row.getByRole("link").click();
  await expect(page).toHaveURL(new RegExp(`#/entry/${id}$`));
  await expect(page.getByRole("heading", { level: 1, name: "Protection from Evil, Mythic" })).toBeVisible();
});
