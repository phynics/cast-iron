import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { type Page } from "@playwright/test";
import { installedTest, test, expect, loadCorpus, distManifest, logicalPath, GENERATED } from "./fixtures";
import { allSpellRows, bookSources, count, homeCategories, homeCategory, installLibrary, searchFilter, visibleWithout, waitControlled, waitHomeIdle, waitReady, writeMeta, spellChoices } from "./helpers";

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
const relatedLists = (page: Page) => main(page).getByRole("navigation", { name: "Related lists" });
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
  const first = spellChoices(wizard.levels.find((level: any) => level.level === 1).spells,
    (at: number) => lists.spells[at][0]);
  const own = mythic.filter(([spell]) => first.includes(spell));
  expect(own.length).toBeGreaterThan(20);
  await page.goto("#/spells/Wizard/1");
  const level = page.locator(".level-group:has(> #level-1)");
  await expect(level.locator(".level-head")).toContainText(`${count(first.length)} spells`);
  await allSpellRows(page);
  const rows = level.locator(".mythic-row");
  await expect(rows).toHaveCount(own.length);
  await expect(level.locator(".spell-row")).toHaveCount(first.length + own.length);

  // Each stands right below its spell.
  const pairs = await rows.evaluateAll((nodes) => nodes.map((node) =>
    [node.previousElementSibling!, node].map((row) => decodeURIComponent(row.querySelector("a")!.hash.slice("#/entry/".length)))));
  expect(pairs.sort()).toEqual(own.map(([spell, id]) => [lists.spells[spell][0], id]).sort());

  // The name, the book and the line; the row is set in.
  const row = rows.filter({ hasText: "Protection from Evil, Mythic" });
  const [, id, line] = own.find(([, id]) => stubs.get(id)!.title === "Protection from Evil, Mythic")!;
  await expect(row.locator(".spell-book")).toHaveText("Mythic Adventures");
  await expect(row.locator(".spell-gist")).toHaveText(line);
  const spell = level.locator(".spell-row", { has: page.getByRole("link", { name: "Protection from Evil", exact: true }) });
  expect((await row.boundingBox())!.x).toBeGreaterThan((await spell.boundingBox())!.x + 8);

  // The name filter and a school keep the pair together.
  await page.locator("#list-filter").fill("protection from evil");
  await expect(listCount(page)).toHaveText(/^\d+ of [\d,]+ spells · Show all$/);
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

installedTest("Occult rituals: the card, the levels, the menus and the name", async ({ page }) => {
  await installLibrary(page);
  const all = rules.rituals;
  await page.goto("#/");
  const card = homeCategory(page, "Occult rituals");
  await expect(card.locator(".home-count")).toHaveText(count(all.length));
  await card.click();
  await expect(page).toHaveURL(/#\/lists\/occult-rituals$/);
  await expect(page.getByRole("heading", { level: 1, name: "Occult rituals", exact: true })).toBeVisible();
  await expect(listCount(page)).toHaveText(`${all.length} rituals`);
  const levels = [...new Set<number>(all.map((ritual: any) => ritual.level))].sort();
  const at = (level: number) => all.filter((ritual: any) => ritual.level === level).length;
  expect(labels(await main(page).locator(".letter-head").allInnerTexts()).map((text) => text.replace(/\s+/g, " ")))
    .toEqual(levels.map((level) => `Level ${level} ${at(level)} rituals`));
  await expect(main(page).locator(".entry-list li")).toHaveCount(all.length);
  const ward = all.find((ritual: any) => stubs.get(ritual.id)!.title === "Avoidance Ward");
  const row = main(page).locator(".entry-list li", { hasText: "Avoidance Ward" });
  await expect(row.locator(".row-source")).toHaveText(ward.school, { ignoreCase: true });
  await expect(row.locator(".row-line")).toHaveText(ward.summary);

  // Two levels add up, and the school narrows them.
  const level = await openMenu(page, "Level: All levels");
  await level.getByRole("checkbox", { name: `Level 4, ${at(4)} rituals`, exact: true }).check();
  await level.getByRole("checkbox", { name: `Level 5, ${at(5)} rituals`, exact: true }).check();
  await expect(listCount(page)).toHaveText(`${at(4) + at(5)} of ${all.length} rituals · Show all`);
  await expect(level).toBeVisible();
  await (await openMenu(page, "School: All schools")).getByRole("checkbox", { name: /^School Abjuration, / }).check();
  const kept = all.filter((ritual: any) => ritual.level < 6 && ritual.school === "abjuration");
  await expect(listCount(page)).toHaveText(`${kept.length} of ${all.length} rituals · Show all`);
  expect(hash(page)).toBe("#/lists/occult-rituals?facet=ritual_level:4&facet=ritual_level:5&facet=school:abjuration");
  await page.locator("#list-filter").fill("no such ritual");
  await expect(main(page)).toContainText('No rituals match "no such ritual".');
  await main(page).getByRole("link", { name: "Show all rituals" }).click();
  await expect(listCount(page)).toHaveText(`${all.length} rituals`);
  await page.goBack();
  await expect(page.locator("#list-filter")).toHaveValue("no such ritual");

  await page.goto("#/lists/occult-rituals");
  await row.getByRole("link").click();
  await expect(page.getByRole("heading", { level: 1, name: "Avoidance Ward" })).toBeVisible();
});

installedTest("Phone fields show the ritual level, school and monster rule type from a link", async ({ page }) => {
  await page.setViewportSize({ width: 320, height: 640 });
  await installLibrary(page);
  const ward = rules.rituals.find((row: any) => stubs.get(row.id)!.title === "Avoidance Ward");
  expect(ward).toMatchObject({ level: 4, school: "enchantment" });
  await page.goto("#/lists/occult-rituals?facet=ritual_level:4&facet=school:enchantment&name=ward");
  const fields = page.locator(".named-fields");
  await expect(fields.getByRole("button", { name: "Level 4" })).toBeVisible();
  await fields.getByRole("button", { name: "School Enchantment" }).click();
  const sheet = page.getByRole("dialog", { name: "Filter rituals" });
  await sheet.getByRole("button", { name: "Clear" }).click();
  await sheet.getByRole("button", { name: /^Show [\d,]+ rituals?$/ }).click();
  await expect(page).toHaveURL(/occult-rituals\?facet=ritual_level:4&name=ward$/);
  await expect(fields.getByRole("button", { name: "School Any" })).toBeFocused();
  await page.getByRole("searchbox", { name: "Find by name" }).fill("");
  await expect(page).toHaveURL(/occult-rituals\?facet=ritual_level:4$/);
  await page.goto("#/lists/monster-rules?facet=ability_type:Ex&facet=ability_type:Su");
  await expect(fields.getByRole("button", { name: "Type Extraordinary (Ex) or Supernatural (Su)" })).toBeVisible();
  expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBe(320);
});

installedTest("Spells and Creatures link to related lists offline at 320 px with large text", async ({ page, context }) => {
  await page.setViewportSize({ width: 320, height: 640 });
  await installLibrary(page);
  await waitControlled(page);
  await context.setOffline(true);
  await page.reload();
  await waitReady(page);
  await page.evaluate(() => { document.documentElement.style.fontSize = "200%"; });

  const spells = "#/browse/kind/spell?facet=school:evocation&name=fire";
  await page.goto(spells);
  const nav = relatedLists(page);
  const spellLists = nav.getByRole("link", { name: "Spell lists", exact: true });
  const rituals = nav.getByRole("link", { name: `Rituals ${count(rules.rituals.length)} in active books`, exact: true });
  await expect(spellLists).toHaveAttribute("href", "#/spells");
  await expect(rituals).toHaveAttribute("href", "#/lists/occult-rituals");
  await spellLists.focus();
  await page.keyboard.press("Tab");
  await expect(rituals).toBeFocused();
  expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBe(320);
  expect((await rituals.boundingBox())!.height).toBeGreaterThanOrEqual(44);
  await page.keyboard.press("Enter");
  await expect(listCount(page)).toHaveText(`${rules.rituals.length} rituals`);
  await page.goBack();
  expect(hash(page)).toBe(spells);
  await expect(main(page).getByRole("searchbox", { name: "Find by name" })).toHaveValue("fire");
  await spellLists.click();
  await expect(main(page).getByRole("heading", { name: "Spell lists", level: 1 })).toBeVisible();
  await page.goBack();
  expect(hash(page)).toBe(spells);

  const creatures = "#/browse/kind/creature?name=dragon";
  await page.goto(creatures);
  const monsterRules = nav.getByRole("link", { name: `Monster rules ${count(rules.universal_monster_rules.length)} in active books`, exact: true });
  await expect(monsterRules).toHaveAttribute("href", "#/lists/monster-rules");
  expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBe(320);
  expect((await monsterRules.boundingBox())!.height).toBeGreaterThanOrEqual(44);
  await monsterRules.click();
  await expect(listCount(page)).toHaveText(`${rules.universal_monster_rules.length} rules`);
  await page.goBack();
  expect(hash(page)).toBe(creatures);
  await expect(main(page).getByRole("searchbox", { name: "Find by name" })).toHaveValue("dragon");
});

installedTest("Monster rules: A to Z with their tags, and the counts follow the active books", async ({ page }) => {
  await installLibrary(page);
  const all = rules.universal_monster_rules;
  await page.goto("#/lists/monster-rules");
  await expect(listCount(page)).toHaveText(`${all.length} rules`);
  await expect(page.getByRole("navigation", { name: "Primary" }).getByRole("link", { name: "Home" })).toHaveAttribute("aria-current", "page");
  const titles = await main(page).locator(".entry-list a").allInnerTexts();
  expect(titles).toHaveLength(all.length);
  const low = titles.map((title) => title.toLowerCase());
  expect(low).toEqual([...low].sort((a, b) => (a < b ? -1 : a > b ? 1 : 0)));
  const flight = main(page).locator(".entry-list li").filter({ has: page.getByRole("link", { name: "Flight", exact: true }) });
  await expect(flight.locator(".row-source")).toHaveText("Ex, Su");
  const panel = await openMenu(page, "Type: All types");
  const spells = all.filter((rule: any) => rule.ability_types?.includes("Sp"));
  expect(labels(await panel.locator("label.choice-row").allInnerTexts()).map((text) => text.replace(/\s*\d+$/, "")))
    .toEqual(["Extraordinary (Ex)", "Supernatural (Su)", "Spell-Like (Sp)"]);
  await panel.getByRole("checkbox", { name: /Spell-Like \(Sp\), / }).check();
  await expect(listCount(page)).toHaveText(`${spells.length} of ${all.length} rules · Show all`);

  // Only the Core Rulebook is on: the rows and the cards follow.
  const off = bookSources().filter((book) => book !== "core-rulebook");
  const inCore = (rows: any[]) => rows.filter((row) => visibleWithout(stubs.get(row.id)!, off));
  await writeMeta(page, "disabled_books", off);
  await page.goto("#/");
  await waitHomeIdle(page);
  await page.reload();
  await waitReady(page);
  const left = inCore(all).length;
  expect(left).toBeLessThan(all.length);
  await page.goto("#/browse/kind/creature");
  await relatedLists(page).getByRole("link", { name: `Monster rules ${left} in active books`, exact: true }).click();
  await expect(listCount(page)).toHaveText(left === 1 ? "1 rule" : `${left} rules`);
  expect(inCore(rules.rituals)).toHaveLength(0);
  await page.goto("#/");
  await expect(homeCategories(page).first()).toBeVisible();
  await expect(homeCategory(page, "Occult rituals")).toHaveCount(0);
  await page.goto("#/browse/kind/spell");
  await relatedLists(page).getByRole("link", { name: "Rituals 0 in active books", exact: true }).click();
  await expect(main(page)).toContainText("No rituals in your active books.");
  await page.goto("#/spells/Wizard/1");
  await expect(page.locator(".spell-row").first()).toBeVisible();
  await expect(page.locator(".mythic-row")).toHaveCount(0);
});

// Plain `test`: it installs a variant library from a server overlay, so it needs a clean profile.
test("A library without the rule lists has no card, and the address says so", async ({ page, server }) => {
  const old = distManifest();
  const files = old.files.filter((file) => !logicalPath(file).endsWith("/rule-lists.json"));
  expect(files).toHaveLength(old.files.length - 1);
  const total_bytes = files.reduce((sum, file) => sum + file.bytes, 0);
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "cast-iron-e2e-no-rule-lists-"));
  try {
    fs.mkdirSync(path.join(dir, "content"));
    fs.writeFileSync(path.join(dir, "content/manifest.json"), JSON.stringify({ ...old, total_bytes, files }));
    await server.overlay(dir);
    await installLibrary(page);
    await waitReady(page);
    await expect(homeCategory(page, "Templates")).toBeVisible();
    await expect(homeCategories(page).filter({ hasText: /Occult rituals|Monster rules/ })).toHaveCount(0);
    await page.goto("#/browse/kind/spell");
    await expect(relatedLists(page).getByRole("link", { name: "Spell lists" })).toBeVisible();
    await expect(relatedLists(page).getByRole("link", { name: /Rituals/ })).toHaveCount(0);
    await page.goto("#/browse/kind/creature");
    await expect(main(page).getByRole("heading", { name: "Creatures", level: 1 })).toBeVisible();
    await expect(relatedLists(page)).toHaveCount(0);
    await page.goto("#/lists/occult-rituals");
    await expect(main(page)).toContainText("This library does not have this list.");
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
});

installedTest("The Slot menu lists the common slots, then the others", async ({ page }) => {
  await installLibrary(page);
  await page.setViewportSize({ width: 1280, height: 844 });
  await page.goto("#/browse/kind/item");
  const panel = await openMenu(page, "Slot: All slots");
  await expect(panel.getByRole("searchbox", { name: "Find a slot" })).toBeFocused();
  expect(labels(await panel.locator("label.choice-row").allInnerTexts()).map((text) => text.replace(/\s*[\d,]+$/, ""))).toEqual([
    "Armor", "Belt", "Body", "Chest", "Eyes", "Feet", "Hands", "Head", "Headband", "Neck", "Ring", "Shield", "Shoulders", "Wrists", "Other slots",
  ]);
  const items = [...corpus.entries.values()].filter((entry) => entry.kind === "item");
  const slotted = (slot: string) => items.filter((item) => new RegExp(`(^|[ ,])${slot}($|[ ,])`).test(item.fields?.slot ?? "")).length;
  // An item that prints two slots is under each.
  await panel.getByRole("checkbox", { name: `Slot Belt, ${slotted("belt")} items`, exact: true }).check();
  await expect(listCount(page)).toContainText(`${slotted("belt")} of ${count(items.length)} items`);
  await expect(panel.getByRole("checkbox", { name: `Slot Shoulders, ${slotted("shoulders")} items`, exact: true })).toBeVisible();
  await expect(main(page).getByRole("button", { name: "Slot: Belt", exact: true })).toBeVisible();
  // An item without a slot is complete, so the list does not say that something is missing.
  await expect(main(page)).not.toContainText("not listed");
  await page.keyboard.press("Escape");

  // The order stands in the row of the menus, and its words are whole.
  const sort = main(page).getByRole("combobox", { name: "Sort" });
  await sort.selectOption({ label: "Lowest price" });
  await expect(main(page).locator(".letter-head").first()).toBeVisible();
  const [slotBox, sortBox] = [(await main(page).getByRole("button", { name: "Slot: Belt" }).boundingBox())!, (await sort.boundingBox())!];
  expect(Math.abs(slotBox.y - sortBox.y)).toBeLessThan(2);
  const words = await sort.evaluate((select: HTMLSelectElement) => {
    const context = document.createElement("canvas").getContext("2d")!;
    const style = getComputedStyle(select);
    context.font = `${style.fontWeight} ${style.fontSize} ${style.fontFamily}`;
    return context.measureText("Lowest price").width + parseFloat(style.paddingLeft) + parseFloat(style.paddingRight);
  });
  expect(words).toBeLessThanOrEqual(sortBox.width);
});

installedTest("The CR menu of templates lists the changes, and a row says the printed one", async ({ page }) => {
  await installLibrary(page);
  await page.goto("#/browse/kind/template");
  const total = corpus.catalog.entries.filter((stub) => stub.kind === "template").length;
  await expect(listCount(page)).toHaveText(`${total} templates`);
  const rows = main(page).locator(".entry-list li .row-source");
  await expect(rows.filter({ hasText: /^CR / })).toHaveCount(total);
  const texts = labels(await rows.allInnerTexts());
  const printed = texts.map((text) => text.split(" · ")[0].slice("CR ".length));
  const under = (change: string) => printed.filter((text) => text.replace(/\(.*/, "").split(/[ ,]+/).includes(change)
    || (text === "+1 to +3" && change === "+2")).length;
  const panel = await openMenu(page, "CR: All changes");
  expect(labels(await panel.locator("label.choice-row").allInnerTexts()).map((text) => text.split(/\s+/)[0]))
    .toEqual(["-2", "-1", "+0", "+1", "+2", "+3", "Varies"]);
  await panel.getByRole("checkbox", { name: `CR +2, ${under("+2")} templates`, exact: true }).check();
  await expect(listCount(page)).toHaveText(`${under("+2")} of ${total} templates · Show all`);
  await expect(rows.filter({ hasText: /^CR \+1 or \+2 · / }).first()).toBeVisible();
  expect(hash(page)).toBe("#/browse/kind/template?facet=template_cr:%2B2");
  await panel.getByRole("checkbox", { name: /^CR Varies, / }).check();
  await expect(rows.filter({ hasText: /^CR varies/ }).first()).toBeVisible();

  // Search filters by the change too.
  await page.goto("#/search?q=creature&kind=template");
  await expect(searchFilter(page, "template_cr")).toHaveAccessibleName("CR change: All changes");
});

installedTest("The spell table answers the pointer and a press", async ({ page }) => {
  await installLibrary(page);
  await page.setViewportSize({ width: 800, height: 900 });
  await page.goto("#/entry/ref/class/sorcerer?s=spell-table");
  const ground = (selector: string) => page.locator(selector).first().evaluate((el) => getComputedStyle(el).backgroundColor);
  const known = page.locator(".spell-strip button[aria-pressed=false]").first();
  await known.scrollIntoViewIfNeeded();
  const steps = async (target: string, box: { x: number; y: number }) => {
    await page.mouse.move(2, 2);
    const rest = await ground(target);
    await page.mouse.move(box.x, box.y);
    const hover = await ground(target);
    await page.mouse.down();
    const pressed = await ground(target);
    await page.mouse.move(2, 2);
    await page.mouse.up();
    expect(new Set([rest, hover, pressed]).size, target).toBe(3);
  };
  const middle = (box: { x: number; y: number; width: number; height: number } | null) => ({ x: box!.x + box!.width / 2, y: box!.y + box!.height / 2 });
  await steps(".spell-strip button[aria-pressed=false]", middle(await known.boundingBox()));
  const row = ".spell-panel:not([hidden]) tbody tr:not(.head-again, .is-chosen):nth-child(4) > td:nth-child(3)";
  await steps(row, middle(await page.locator(row).first().boundingBox()));
});
