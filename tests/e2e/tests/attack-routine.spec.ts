import { installedTest as test, expect, type Locator, type Page } from "./fixtures";
import { activeLibrary, buildUpdatedLibrary, homeContinue, installLibrary, openManagedGroup, waitControlled } from "./helpers";

const button = (page: Page | Locator, name: string) => page.getByRole("button", { name, exact: true });
/** A row that opens a sheet or acts. Its name goes on with its note and its value. */
const row = (page: Page | Locator, name: string) => page.getByRole("button", { name: new RegExp(`^${name}`) });
const toggle = (page: Page | Locator, name: string) => page.getByRole("switch", { name, exact: true });
const number = (page: Page | Locator, name: string) => page.getByRole("spinbutton", { name, exact: true });
const choose = (page: Page | Locator, name: string) => page.getByRole("radio", { name: new RegExp(name) });
const turn = (page: Page) => page.getByRole("region", { name: "This turn", exact: true });
const setup = (page: Page) => page.getByRole("region", { name: "Setup", exact: true });
const rolls = (page: Page) => page.locator(".attack-rolls li");
const single = (page: Page) => page.locator(".attack-rolls > .attack-roll");
const bar = (page: Page) => page.locator(".attack-bar");
/** The sheet on top. */
const sheet = (page: Page) => page.locator(".tool-sheet:not([hidden])");
const dialog = (page: Page) => page.getByRole("dialog");

const expectRoll = async (roll: Locator, bonus: string, damage: string) => {
  await expect(roll.locator("b")).toHaveText(bonus);
  await expect(roll.locator("small")).toHaveText(damage);
};
const bonuses = (page: Page) => rolls(page).locator("b");

async function done(page: Page) {
  await button(sheet(page), "Done").click();
  await expect(dialog(page)).toBeHidden();
}

/** The sum of a roll: beside the rolls on a wide screen, in a sheet on a phone. */
async function openRoll(page: Page, roll: Locator) {
  await roll.getByRole("button").or(roll.and(page.getByRole("button"))).click();
  const panel = page.locator(".attack-panel");
  return (await panel.count()) ? panel : sheet(page);
}

async function closeRoll(page: Page) {
  if (await dialog(page).isVisible()) await done(page);
}

const part = (sum: Locator, title: string, name: string) =>
  sum.locator(".attack-sums > div").filter({ has: sum.page().getByRole("heading", { name: title }) })
    .locator("dl > div").filter({ has: sum.page().getByText(name, { exact: true }) }).locator("dd");

async function character(page: Page, values: { bab?: string; str?: string; dex?: string }, options: string[] = []) {
  await row(setup(page), "Character|Feats and ways").first().click();
  const open = sheet(page);
  if (values.bab) await number(open, "Base attack").fill(values.bab);
  if (values.str) await number(open, "Strength modifier").fill(values.str);
  if (values.dex) await number(open, "Dexterity modifier").fill(values.dex);
  for (const option of options) await toggle(open, option).check();
  await done(page);
}

type Fields = { kind?: string; damage?: string; crit?: string; use?: boolean };

/** Picks a value in the sheet of a row of the open form, and goes back to the form. */
async function pickInForm(page: Page, name: string, value: string) {
  await row(sheet(page), name).click();
  await choose(sheet(page), `^${value}$`).check();
  await button(sheet(page), "Back").click();
}

/** Fills the open weapon form with a weapon of the reader's own, and saves it. */
async function saveWeapon(page: Page, name: string, { kind = "One-handed melee", damage = "1d6", crit, use }: Fields = {}) {
  const form = sheet(page);
  const own = form.getByRole("radio", { name: "My own", exact: true });
  if (await own.isVisible()) await own.check();
  await form.getByLabel("Name", { exact: true }).fill(name);
  await form.getByLabel("Damage", { exact: true }).fill(damage);
  if (crit) await pickInForm(page, "Critical", crit);
  if (await row(form, "Kind").isVisible()) await pickInForm(page, "Kind", kind);
  if (use !== undefined) await toggle(form, "Use it now").setChecked(use);
  await button(form, "Save").click();
}

/** Adds a weapon on the first visit, or for the hand of that row. */
async function add(page: Page, name: string, fields: Fields = {}, hand = "Weapon") {
  const first = button(page, "Add weapon");
  if (await first.isVisible()) {
    await first.click();
    await saveWeapon(page, name, fields);
  } else {
    await row(setup(page), hand).click();
    await button(sheet(page), "Add weapon").click();
    await saveWeapon(page, name, fields);
    await done(page);
  }
  await expect(dialog(page)).toBeHidden();
}

async function editWeapon(page: Page, name: string, hand = "Weapon") {
  await row(setup(page), hand).click();
  await button(sheet(page), `Edit ${name}`).click();
  return sheet(page);
}

async function saveEdit(page: Page) {
  await button(sheet(page), "Save").click();
  await done(page);
}

/** Picks a value in the sheet of a row. The name of a choice goes on with its note. */
async function pick(page: Page, area: Locator, name: string, value: string) {
  await row(area, name).click();
  await choose(sheet(page), `^${value}`).check();
  await done(page);
}

async function copyText(page: Page) {
  await page.evaluate(() => Object.defineProperty(navigator, "clipboard", {
    configurable: true, value: { writeText: async (text: string) => { document.body.dataset.copy = text; } },
  }));
  await row(setup(page), "Named attack, copy").click();
  await row(sheet(page), "Copy routine").click();
  await expect(row(sheet(page), "Copy routine")).toContainText("Copied");
  await done(page);
  return page.evaluate(() => document.body.dataset.copy!);
}

const noOverflow = async (page: Page, at: string) => {
  const { scroll, client } = await page.evaluate(() => ({
    scroll: document.documentElement.scrollWidth, client: document.documentElement.clientWidth,
  }));
  expect(scroll, `width at ${at}`).toBeLessThanOrEqual(client);
};

test.beforeEach(async ({ page, context }) => {
  await installLibrary(page);
  await waitControlled(page);
  await context.setOffline(true);
  const tools = page.getByRole("navigation", { name: "Primary" }).getByRole("link", { name: "Tools", exact: true });
  await expect(tools).toHaveAttribute("href", "#/quick");
  await tools.click();
  await expect(page.getByRole("heading", { name: "Tools", exact: true, level: 1 })).toBeVisible();
  await expect(page).toHaveTitle("Tools · Cast Iron");
  await expect(tools).toHaveAttribute("aria-current", "page");
  await page.getByRole("link", { name: "Attack routine", exact: true }).click();
  await expect(page.getByRole("heading", { name: "Attack routine", level: 1 })).toBeVisible();
  await expect(tools).toHaveAttribute("aria-current", "page");
});

test("A first visit leads to a roll, and its sum names every part", async ({ page }) => {
  await expect(page.getByText("Add a weapon and your base attack to see your rolls.")).toBeVisible();
  await expect(turn(page)).toBeHidden();
  const bab = number(page, "Base attack");
  await expect(bab).toHaveAttribute("inputmode", "numeric");
  await bab.fill("6");
  await number(page, "Strength modifier").fill("4");

  // The library is read when the form opens it, without a network. Titles that start with the text come first.
  await button(page, "Add weapon").click();
  const form = sheet(page);
  const find = form.getByRole("searchbox", { name: "Find a weapon" });
  await expect(find).toBeFocused();
  await expect(button(form, "Save")).toBeHidden();
  await find.fill("long");
  const found = form.locator(".tool-row:visible");
  await expect(row(form, "Longsword")).toContainText("1d8, 19–20/×2");
  const names = await found.locator(".tool-row-name").allInnerTexts();
  expect(names.indexOf("Longsword")).toBeLessThan(names.indexOf("Composite longbow"));
  await row(form, "Longsword").click();
  await expect(form.getByRole("heading", { name: "Add weapon" })).toBeFocused();
  await expect(form.getByLabel("Name", { exact: true })).toHaveValue("Longsword");
  await expect(form.getByLabel("Damage", { exact: true })).toHaveValue("1d8");
  await expect(row(form, "Critical")).toContainText("19–20/×2");
  await expect(row(form, "Kind")).toContainText("One-handed melee");
  await expect(toggle(form, "Use it now")).toBeChecked();
  await expect(form.getByLabel("Weapon preview")).toHaveText("+10 · 1d8+4");
  // Nothing is saved before Save.
  await expect(rolls(page)).toHaveCount(0);
  await button(form, "Save").click();
  await expect(dialog(page)).toBeHidden();
  // The button that opened the form is gone, so the title has the focus.
  await expect(page.getByRole("heading", { name: "Attack routine", level: 1 })).toBeFocused();

  await expect(rolls(page)).toHaveCount(2);
  await expectRoll(rolls(page).nth(0), "+10", "1d8+4, 19–20/×2");
  await expectRoll(rolls(page).nth(1), "+5", "1d8+4, 19–20/×2");
  await expectRoll(single(page), "+10", "1d8+4, 19–20/×2");
  await expect(single(page)).toContainText("Single or opportunity attack");

  await page.setViewportSize({ width: 390, height: 844 });
  const sum = await openRoll(page, rolls(page).nth(1));
  await expect(sum.getByRole("heading", { name: "Longsword", exact: true })).toBeVisible();
  await expect(sum.getByText("Roll 2 of 2")).toBeVisible();
  await expect(part(sum, "To hit", "Base attack")).toHaveText("+6");
  await expect(part(sum, "To hit", "Second attack")).toHaveText("−5");
  await expect(part(sum, "To hit", "Strength")).toHaveText("+4");
  await expect(part(sum, "Damage", "Longsword")).toHaveText("1d8");
  await expect(sum.getByText("Critical 19–20/×2")).toBeVisible();

  // Every part stands on one line of the same height, with a link or without one.
  const heights = await sum.locator(".attack-sums dl > div").evaluateAll((all) => all.map((el) => Math.round(el.getBoundingClientRect().height)));
  expect(Math.max(...heights) - Math.min(...heights)).toBeLessThanOrEqual(1);

  // At large text on a phone, Back restores the same roll and the link that opened the rule.
  await closeRoll(page);
  await page.evaluate(() => { document.documentElement.style.fontSize = "200%"; });
  await openRoll(page, rolls(page).nth(1));
  const secondAttack = sheet(page).getByRole("link", { name: "Second attack", exact: true });
  await expect(sheet(page).getByText("Roll 2 of 2")).toBeVisible();
  await expect(sheet(page).getByRole("heading", { name: "Longsword", exact: true })).toBeFocused();
  await page.keyboard.press("Tab");
  await expect(secondAttack).toBeFocused();
  await page.keyboard.press("Enter");
  await expect(page.getByRole("heading", { name: "Full Attack", exact: true, level: 1 })).toBeVisible();
  await page.goBack();
  await expect(sheet(page).getByText("Roll 2 of 2")).toBeVisible();
  await expect(secondAttack).toBeFocused();
  await page.keyboard.press("Tab");
  await expect(sheet(page).getByRole("button", { name: /^Weapon/ })).toBeFocused();
  await closeRoll(page);
  await expect(rolls(page)).toHaveCount(2);
  await expectRoll(rolls(page).nth(0), "+10", "1d8+4, 19–20/×2");
  await expectRoll(rolls(page).nth(1), "+5", "1d8+4, 19–20/×2");
});

test("The options of a turn change the rolls, stay on the device only as long as the turn, and can be cleared", async ({ page }, info) => {
  if (info.project.name === "chromium") {
    for (const width of [1152, 1280, 1440]) {
      await page.setViewportSize({ width, height: 800 });
      await noOverflow(page, `${width}`);
      const lefts = await page.evaluate(() => [".app-header > a", ".attack-page .crumbs"].map((s) => document.querySelector(s)!.getBoundingClientRect().left));
      expect(Math.abs(lefts[0] - lefts[1]), `header alignment at ${width} px`).toBeLessThan(1);
    }
  }
  await character(page, { str: "4", dex: "3" }, ["Power Attack", "Combat Expertise"]);
  await add(page, "Axe");
  await toggle(turn(page), "Combat Expertise").check();
  await expect(page.getByLabel("Dodge AC bonus")).toHaveText("+1 dodge AC");
  await expectRoll(single(page), "+3", "1d6+4, ×2");
  await toggle(turn(page), "Combat Expertise").uncheck();
  await character(page, { bab: "6" });
  await expect(bonuses(page)).toHaveText(["+10", "+5"]);

  // An option says what it does, before and after it is on.
  await expect(toggle(turn(page), "Power Attack")).toHaveAccessibleDescription("−2 to hit, +4 damage");
  await toggle(turn(page), "Power Attack").check();
  await toggle(turn(page), "Extra attack").check();
  await expect(bonuses(page)).toHaveText(["+8", "+8", "+3"]);
  await toggle(turn(page), "Haste").check();
  await expect(bonuses(page)).toHaveText(["+9", "+9", "+4"]);
  await expect(turn(page).getByText("Does not add to haste")).toBeVisible();
  await expect(toggle(turn(page), "Extra attack")).toBeHidden();
  await expect(rolls(page).nth(1).locator("small")).toHaveText("Haste · 1d6+8, ×2");
  await toggle(turn(page), "Haste").uncheck();
  await toggle(turn(page), "Extra attack").uncheck();

  // One roll throws the axe, and the penalty stands beside the switch.
  const sum = await openRoll(page, rolls(page).nth(1));
  await expect(toggle(sum, "Throw it")).toHaveAccessibleDescription("−4 to hit");
  await toggle(sum, "Throw it").check();
  await expect(part(sum, "To hit", "Improvised throw")).toHaveText("−4");
  await closeRoll(page);
  await expect(rolls(page).nth(1)).toContainText("changed");
  await expect(bonuses(page)).toHaveText(["+8", "+0"]);
  expect(await copyText(page)).toContain("Axe [Thrown, Improvised −4] +0 (1d6+4, ×2) · Iterative");

  // The change of one roll goes with the turn, and one Undo brings both back.
  await button(page, "Clear turn").click();
  await expect(bonuses(page)).toHaveText(["+10", "+5"]);
  await expect(page.getByText("Turn cleared.")).toBeVisible();
  await button(page, "Undo").click();
  await expect(toggle(turn(page), "Power Attack")).toBeChecked();
  await expect(bonuses(page)).toHaveText(["+8", "+0"]);
  await expect(page.getByText("Turn cleared.")).toBeHidden();

  // Without a clipboard the text stands there to copy by hand.
  await page.evaluate(() => Object.defineProperty(navigator, "clipboard", { configurable: true, value: undefined }));
  await row(setup(page), "Named attack, copy").click();
  await row(sheet(page), "Copy routine").click();
  await expect(page.getByLabel("Routine to copy")).toContainText("1. Axe [Melee] +8");
  await done(page);

  // The weapon in hand and the values are saved. The turn is not.
  await page.reload();
  await expect(bonuses(page)).toHaveText(["+10", "+5"]);
  await expect(toggle(turn(page), "Power Attack")).not.toBeChecked();
});

test("Home continues the attack routine that has saved work, and the tools lead back to it", async ({ page }) => {
  await character(page, { bab: "6", str: "4", dex: "3" });
  await add(page, "Longsword");
  await page.goto("#/");
  const line = homeContinue(page).filter({ hasText: "Attack routine" });
  await expect(line).toContainText("Longsword");
  await line.click();
  await expect(page).toHaveURL(/#\/quick\/attack/);
  await page.locator(".crumbs").getByRole("link", { name: "Tools", exact: true }).click();
  await expect(page).toHaveURL(/#\/quick$/);
});

test("Two hands, the grip and the weapon form keep the focus and an unsaved weapon", async ({ page }) => {
  await character(page, { bab: "6", str: "4", dex: "3" });
  await add(page, "Shared axe", { kind: "Thrown" });
  await pick(page, setup(page), "Grip", "Two weapons");
  await expect(row(setup(page), "Primary weapon")).toContainText("Shared axe");
  await expect(row(setup(page), "Off hand")).toContainText("Choose a weapon");
  await pick(page, setup(page), "Off hand", "Shared axe");
  await expect(rolls(page)).toHaveCount(3);
  const before = await bonuses(page).allInnerTexts();

  // The keyboard goes through two sheets and back to the row that opened them.
  const off = row(setup(page), "Off hand");
  await off.focus();
  await page.keyboard.press("Enter");
  const edit = button(sheet(page), "Edit Shared axe");
  await edit.focus();
  await page.keyboard.press("Enter");
  const form = sheet(page);
  await expect(form.getByRole("heading", { name: "Edit weapon" })).toBeFocused();
  await expect(form.getByLabel("Name", { exact: true })).toHaveValue("Shared axe");
  await number(form, "Enhancement").fill("3");
  await expect(bonuses(page)).toHaveText(before);
  await page.keyboard.press("Escape");
  await expect(edit).toBeFocused();
  await page.keyboard.press("Escape");
  await expect(dialog(page)).toBeHidden();
  await expect(off).toBeFocused();
  await expect(bonuses(page)).toHaveText(before);

  // A press beside a form keeps it open. A press beside another sheet closes it.
  await off.click();
  await edit.click();
  await page.mouse.click(5, 5);
  await expect(form.getByLabel("Name", { exact: true })).toBeVisible();
  // Nor does a press beside a choice over the form.
  await row(form, "Kind").click();
  await page.mouse.click(5, 5);
  await choose(sheet(page), "^Composite bow$").check();
  await button(sheet(page), "Back").click();
  await number(form, "Strength rating").fill("2");
  await expect(form.getByLabel("Weapon preview")).toContainText("1d6+2");
  await expect(form.getByText("The bow adds no more Strength than its rating.")).toBeVisible();
  await pickInForm(page, "Kind", "Crossbow");
  await expect(number(form, "Strength rating")).toBeHidden();

  // The buttons stay on a small screen with large text, and Tab stays in the dialog.
  const size = page.viewportSize()!;
  await page.setViewportSize({ width: 320, height: 430 });
  await page.evaluate(() => { document.documentElement.style.fontSize = "150%"; });
  await expect(button(form, "Cancel")).toBeInViewport();
  await expect(button(form, "Save")).toBeInViewport();
  expect(await dialog(page).evaluate((el) => el.scrollWidth <= el.clientWidth)).toBe(true);
  await noOverflow(page, "320 px with a form");
  await button(form, "Save").focus();
  await page.keyboard.press("Tab");
  // Browsers may put focus on browser chrome on the first Tab after the last element.
  if (!await dialog(page).evaluate((el) => el.contains(document.activeElement))) await page.keyboard.press("Tab");
  expect(await dialog(page).evaluate((el) => el.contains(document.activeElement))).toBe(true);
  await page.evaluate(() => { document.documentElement.style.fontSize = ""; });
  await page.setViewportSize(size);
  await button(form, "Cancel").click();
  await page.mouse.click(5, 5);
  await expect(dialog(page)).toBeHidden();
  await expect(bonuses(page)).toHaveText(before);

  // A copy of a weapon, and the way back from its removal.
  await editWeapon(page, "Shared axe", "Off hand");
  await row(sheet(page), "More").click();
  await expect(row(sheet(page), "Remove weapon")).toContainText("Used in 3 rolls");
  await row(sheet(page), "Duplicate").click();
  await expect(sheet(page).getByLabel("Name", { exact: true })).toHaveValue("Shared axe (copy)");
  await saveWeapon(page, "Copy");
  await done(page);
  await pick(page, setup(page), "Off hand", "Copy");
  await expect(row(setup(page), "Off hand")).toContainText("Copy");
  await editWeapon(page, "Copy", "Off hand");
  await row(sheet(page), "More").click();
  await row(sheet(page), "Remove weapon").click();
  await done(page);
  await expect(row(setup(page), "Off hand")).toContainText("Choose a weapon");
  await expect(bonuses(page)).toContainText(["—"]);
  await button(page, "Undo").click();
  await expect(row(setup(page), "Off hand")).toContainText("Copy");
  await row(setup(page), "Swap hands").click();
  await expect(row(setup(page), "Primary weapon")).toContainText("Copy");
});

test("Rapid Shot stays ranged and Manyshot requires a bow projectile on the first roll", async ({ page }) => {
  await character(page, { bab: "6", str: "4", dex: "4" }, ["Rapid Shot", "Manyshot"]);
  await add(page, "Bow", { kind: "Bow" });
  await editWeapon(page, "Bow");
  await row(sheet(page), "Extra damage").click();
  await sheet(page).getByLabel("Damage", { exact: true }).fill("2d6 precision");
  await choose(sheet(page), "^Once per roll$").check();
  await button(sheet(page), "Back").click();
  await saveEdit(page);
  await add(page, "Crossbow", { kind: "Crossbow", use: false });
  await add(page, "Axe", { use: false });
  const [rapid, many] = [toggle(turn(page), "Rapid Shot"), toggle(turn(page), "Manyshot")];
  await rapid.check();
  await many.check();
  await number(turn(page), "Other to hit").fill("1");
  await expect(bonuses(page)).toHaveText(["+9", "+9", "+4"]);
  await expect(rolls(page).first().locator("small")).toContainText("2 × (1d6) + 2d6 precision");
  await expect(rolls(page).nth(1).locator("small")).toContainText("Rapid Shot");

  // Another weapon for the first roll ends Manyshot, and the row says why.
  const roll = async (index: number, weapon: string) => {
    const sum = await openRoll(page, rolls(page).nth(index));
    await row(sum, "Weapon").click();
    await choose(sheet(page), weapon).check();
    await button(sheet(page), "Back").click();
    await closeRoll(page);
  };
  await roll(0, "^Crossbow");
  await expect(many).toBeHidden();
  await expect(turn(page).getByText(/Manyshot \(on\)/)).toBeVisible();
  await expect(rolls(page).first().locator("small")).not.toContainText("2 ×");
  await roll(0, "^Same as the other rolls");
  await expect(many).toBeChecked();
  await expect(rolls(page).first().locator("small")).toContainText("2 ×");

  // The roll of Rapid Shot can throw the axe and no more.
  await roll(1, "^Axe");
  await expect(rolls(page).nth(1)).toContainText("Axe");
  await expect(toggle(page, "Throw it")).toBeHidden();
  await row(setup(page), "Named attack, copy").click();
  await row(sheet(page), "Undo all roll changes").click();
  await expect(rolls(page).nth(1)).toContainText("Bow");

  // A bow has one grip. Two hand crossbows need the row.
  await expect(row(setup(page), "Grip")).toBeHidden();
  await pick(page, setup(page), "Weapon", "Crossbow");
  await expect(row(setup(page), "Grip")).toBeVisible();
  await pick(page, setup(page), "Weapon", "Axe");
  await expect(rapid).toBeHidden();
  await expect(rolls(page)).toHaveCount(2);
  await pick(page, setup(page), "Weapon", "Bow");
  await expect(rapid).toBeChecked();
  await expect(rolls(page)).toHaveCount(3);
});

test("Bow strength limits agree in the preview, the sum and the copy", async ({ page }) => {
  await character(page, { bab: "6", str: "4", dex: "3" });
  await add(page, "Bow", { kind: "Bow" });
  for (const [kind, ability, str, attack, damage, dice] of [
    ["Bow", "Auto", "4", "+9", null, "1d6, ×2"],
    ["Bow", "Strength", "-3", "+9", "−3", "1d6−3, ×2"],
    ["Composite bow", "Auto", "4", "+9", "+2", "1d6+2, ×2"],
    ["Composite bow", "Strength", "1", "+7", "+1", "1d6+1, ×2"],
    ["Composite bow", "Strength", "-3", "+7", "−3", "1d6−3, ×2"],
  ] as const) {
    await character(page, { str });
    const form = await editWeapon(page, "Bow");
    await pickInForm(page, "Kind", kind);
    if (kind === "Composite bow") await number(form, "Strength rating").fill("2");
    await row(form, "More").click();
    await sheet(page).getByRole("group", { name: "Ability to damage" }).getByRole("radio", { name: ability }).check();
    await button(sheet(page), "Back").click();
    await expect(form.getByLabel("Weapon preview")).toHaveText(`${attack} · ${dice.split(",")[0]}`);
    await saveEdit(page);
    await expectRoll(rolls(page).first(), attack, dice);
    const sum = await openRoll(page, rolls(page).first());
    const term = part(sum, "Damage", "Strength");
    if (damage) await expect(term).toHaveText(damage);
    else await expect(term).toHaveCount(0);
    if (attack === "+7") await expect(part(sum, "To hit", "Below strength rating")).toHaveText("−2");
    await closeRoll(page);
  }
  expect(await copyText(page)).toContain("1. Bow [Projectile] +7 (1d6−3, ×2) · Primary");

  // Another kind starts with its own share of Strength.
  await editWeapon(page, "Bow");
  const share = sheet(page).getByRole("group", { name: "Share of Strength" });
  await row(sheet(page), "More").click();
  await share.getByRole("radio", { name: "½", exact: true }).check();
  await button(sheet(page), "Back").click();
  await expect(row(sheet(page), "More")).toContainText("½ × Strength");
  await pickInForm(page, "Kind", "Crossbow");
  await row(sheet(page), "More").click();
  await expect(share.getByRole("radio", { name: "Auto" })).toBeChecked();
});

test("Changes and named attacks reach the rolls they are for", async ({ page }) => {
  await character(page, { bab: "6", str: "4", dex: "3" }, ["Power Attack"]);
  await add(page, "Staff");
  await row(setup(page), "Named attack, copy").click();
  await row(sheet(page), "Add a named attack").click();
  await sheet(page).getByLabel("Name", { exact: true }).fill("Trip");
  await number(sheet(page), "To hit").fill("-2");
  await choose(sheet(page), "^Off hand$").check();
  await button(sheet(page), "Save").click();
  await done(page);
  await expect(rolls(page)).toHaveCount(3);
  // A named attack stands with the rolls of its base attack.
  const named = rolls(page).nth(1);
  await expect(named).toContainText("Trip · Staff");
  await expect(named.locator("b")).toHaveText("+8");

  const change = async (scope: string, name: string, attack: string, damage: string) => {
    await row(turn(page), "Add a change").click();
    await number(sheet(page), "To hit").fill(attack);
    await number(sheet(page), "Damage").fill(damage);
    await sheet(page).getByLabel("Name", { exact: true }).fill(name);
    await choose(sheet(page), scope).check();
    await button(sheet(page), "Save").click();
    await expect(dialog(page)).toBeHidden();
  };
  await change("Off hand", "Off training", "3", "5");
  await change("Primary hand", "Main training", "1", "2");
  await expect(bonuses(page)).toHaveText(["+11", "+11", "+6"]);
  const sum = await openRoll(page, named);
  await expect(part(sum, "To hit", "Off training")).toHaveText("+3");
  await expect(part(sum, "Damage", "Off training")).toHaveText("+5");
  await expect(sum.getByText("Main training")).toHaveCount(0);

  // A change of this roll only, then the way back.
  await row(sum, "Add a change").click();
  await expect(choose(sheet(page), "This roll")).toBeChecked();
  await number(sheet(page), "To hit").fill("2");
  await button(sheet(page), "Save").click();
  await expect(named.locator("b")).toHaveText("+13");
  await row(sum, "Undo changes to this roll").click();
  await closeRoll(page);
  await expect(named.locator("b")).toHaveText("+11");

  // A condition stays out of the totals.
  await row(turn(page), "Add a change").click();
  await number(sheet(page), "To hit").fill("4");
  await sheet(page).getByLabel("Name", { exact: true }).fill("Smite");
  await choose(sheet(page), "^Conditional").check();
  await button(sheet(page), "Save").click();
  await expect(bonuses(page)).toHaveText(["+11", "+11", "+6"]);
  await expect(page.locator(".attack-conditions")).toContainText("+4 Smite");

  await row(turn(page), "Smite").click();
  // Its row is gone, so the focus goes to the next one, and the page stays where it is.
  const neighbor = async () => (await number(turn(page), "Other damage").boundingBox())!.y;
  const place = await neighbor();
  await row(sheet(page), "Remove this change").click();
  await expect(row(turn(page), "Smite")).toHaveCount(0);
  await expect(toggle(turn(page), "Fight defensively")).toBeFocused();
  expect(Math.abs(await neighbor() - place)).toBeLessThan(2);

  // Undo all roll changes takes a change that was added to one roll, and Undo brings it back.
  await expect(bonuses(page)).toHaveText(["+11", "+11", "+6"]);
  await openRoll(page, rolls(page).first());
  await row(page.locator(".attack-panel").or(sheet(page)).first(), "Add a change").click();
  await number(sheet(page), "To hit").fill("4");
  await button(sheet(page), "Save").click();
  await closeRoll(page);
  await expect(bonuses(page)).toHaveText(["+15", "+11", "+6"]);
  await row(setup(page), "Named attack, copy").click();
  await row(sheet(page), "Undo all roll changes").click();
  await expect(dialog(page)).toBeHidden();
  await expect(bonuses(page)).toHaveText(["+11", "+11", "+6"]);
  await expect(page.locator(".attack-rolls .tool-tag")).toHaveCount(0);
  await button(page, "Undo").click();
  await expect(bonuses(page)).toHaveText(["+15", "+11", "+6"]);
  await row(setup(page), "Named attack, copy").click();
  await row(sheet(page), "Undo all roll changes").click();
  await row(setup(page), "Named attack, copy").click();
  await expect(row(sheet(page), "Undo all roll changes")).toBeHidden();
  await done(page);

  await openRoll(page, named);
  const open = await page.locator(".attack-panel").count() ? page.locator(".attack-panel") : sheet(page);
  await row(open, "Named attack").click();
  await row(sheet(page), "Remove this attack").click();
  await closeRoll(page);
  await expect(rolls(page)).toHaveCount(2);
});

test("Natural attacks, flurry and extra damage rows", async ({ page }) => {
  await character(page, { bab: "11", str: "4", dex: "3" });
  await add(page, "Longsword");
  // Rows for extra damage keep their input. An empty one is not saved.
  await editWeapon(page, "Longsword");
  const form = sheet(page);
  await row(form, "Extra damage").click();
  const extra = sheet(page).getByLabel("Damage", { exact: true });
  await extra.fill("1d6 fire");
  await button(sheet(page), "Add another").click();
  await extra.nth(1).fill("1d6 acid");
  await extra.nth(0).fill("");
  await expect(sheet(page).locator(".tool-sheet-result")).toHaveText("1d6+4 + 1d6 acid");
  await button(sheet(page), "Back").click();
  await expect(row(form, "Extra damage")).toContainText("1d6 acid");
  await saveEdit(page);
  await expect(rolls(page).first().locator("small")).toHaveText("1d6+4 + 1d6 acid, ×2");

  // Natural attacks have no iterative attacks. With a weapon they are secondary, and fewer.
  await character(page, {}, ["Natural attacks"]);
  await row(setup(page), "Add natural attack").click();
  await number(form, "Attacks").fill("2");
  await expect(toggle(form, "Use it now")).toBeHidden();
  await saveWeapon(page, "Wing");
  await expect(row(setup(page), "Wing")).toContainText("Primary, 2 attacks");
  await expect(rolls(page)).toHaveCount(3);
  await toggle(turn(page), "Natural attacks too").check();
  await expect(rolls(page)).toHaveCount(4);
  await expectRoll(rolls(page).last(), "+10", "Secondary · 1d6+2, ×2");
  await pick(page, turn(page), "Routine", "Natural attacks");
  await expect(bonuses(page)).toHaveText(["+15", "+15"]);
  await expect(row(setup(page), "Weapon")).toBeHidden();

  // A flurry has the base attack of the monk, and the character keeps its own.
  await pick(page, turn(page), "Routine", "Full attack");
  await row(setup(page), "Character").click();
  await row(sheet(page), "Flurry of blows").click();
  await choose(sheet(page), "Original monk").check();
  await button(sheet(page), "Back").click();
  await expect(number(sheet(page), "Monk level")).toBeVisible();
  await expect(number(sheet(page), "Base attack")).toBeHidden();
  await number(sheet(page), "Monk level").fill("3");
  await done(page);
  await expect(row(setup(page), "Character")).toContainText("Monk 3");
});

test("The line of rolls stays in view on a phone, covers no control, and a result is announced once", async ({ page }) => {
  await character(page, { bab: "11", str: "4", dex: "3" }, ["Power Attack"]);
  await add(page, "Longsword");
  const said = page.locator("#attack-announcement");
  await expect(said).toHaveText(/\+15.*\+10.*\+5.*1d6\+4/);
  await page.evaluate(() => {
    const log: string[] = [];
    (window as any).announcements = log;
    const region = document.getElementById("attack-announcement")!;
    new MutationObserver(() => log.push(region.textContent!)).observe(region, { childList: true, characterData: true, subtree: true });
  });
  const announced = () => page.evaluate(() => (window as any).announcements as string[]);
  const settle = () => page.evaluate(() => new Promise<void>((done) => requestAnimationFrame(() => requestAnimationFrame(() => done()))));

  const power = toggle(turn(page), "Power Attack");
  for (const { width, height, text } of [
    { width: 390, height: 844, text: "" },
    { width: 320, height: 640, text: "" },
    { width: 320, height: 640, text: "200%" },
  ]) {
    const at = `${width}x${height} ${text}`;
    await page.setViewportSize({ width, height });
    await page.evaluate((size) => { document.documentElement.style.fontSize = size; }, text);
    await noOverflow(page, at);
    for (const control of [number(turn(page), "Other to hit"), toggle(turn(page), "Fight defensively"), row(setup(page), "Character")]) {
      await page.evaluate(() => { (document.activeElement as HTMLElement).blur(); window.scrollTo(0, document.body.scrollHeight); });
      await settle();
      await control.focus();
      await settle();
      await expect(control).toBeInViewport();
      const [line, box] = await Promise.all([bar(page).getByText("+15").first().boundingBox(), control.boundingBox()]);
      expect(line!.y, `line on screen at ${at}`).toBeGreaterThanOrEqual(-1);
      expect(box!.y, `line clear of the control at ${at}`).toBeGreaterThanOrEqual(line!.y + line!.height - 1);
    }
    const clipped = await bar(page).locator("b, small").evaluateAll((parts) => parts.some((el) => el.scrollWidth > el.clientWidth + 1));
    expect(clipped, `line whole at ${at}`).toBe(false);
  }
  await page.evaluate(() => { document.documentElement.style.fontSize = ""; });
  await page.setViewportSize({ width: 390, height: 844 });

  // A press changes the line and moves nothing.
  await power.focus();
  await settle();
  const before = await page.evaluate(() => window.scrollY);
  await page.keyboard.press("Space");
  await expect(bar(page).locator("b")).toHaveText("+12/+7/+2");
  await expect(power).toBeFocused();
  expect(await page.evaluate(() => window.scrollY)).toBe(before);
  await page.keyboard.press("Space");

  // Typing two digits is one announcement, and there is none for a change that is taken back.
  await page.waitForTimeout(1200);
  const earlier = (await announced()).length;
  const damage = number(turn(page), "Other damage");
  await damage.fill("");
  await damage.pressSequentially("12", { delay: 60 });
  await expect(said).toHaveText(/1d6\+16/);
  expect((await announced()).length).toBe(earlier + 1);
});

test("The parts of both sums of a roll start at one height, whatever stands above them", async ({ page }) => {
  await character(page, { bab: "4", str: "4" });
  await add(page, "Longsword", { damage: "1d8", crit: "19–20/×2" });
  const usual = page.viewportSize()!;
  const sums = page.locator(".attack-sums");
  const measure = async (lines: string[]) => {
    for (const width of [320, 390, 1280]) {
      for (const text of ["", "200%"]) {
        const at = `${width} px ${text}, ${lines.length} lines`;
        await page.setViewportSize({ width, height: 844 });
        await page.evaluate((size) => { document.documentElement.style.fontSize = size; }, text);
        // The card of a wide screen goes away a moment after the screen gets narrow.
        if (width < 1280) {
          await expect(page.locator(".attack-card .attack-sums"), at).toHaveCount(0);
          await rolls(page).first().getByRole("button").click();
        }
        await expect(sums, at).toBeVisible();
        await expect(sums.locator("small"), at).toHaveText(lines);
        const { tops, parts, out } = await sums.evaluate((all) => {
          const top = (el: Element) => el.getBoundingClientRect().top;
          const end = Math.min(innerWidth, all.getBoundingClientRect().right);
          return {
            tops: [...all.children].map(top),
            parts: [...all.querySelectorAll("dl")].map(top),
            out: [...all.querySelectorAll("*")].filter((el) => el.getBoundingClientRect().right > end + 1).map((el) => el.textContent),
          };
        });
        expect(out, `inside the view at ${at}`).toEqual([]);
        await noOverflow(page, at);
        // The sums stand one below the other only where the text is too large for two columns.
        const beside = Math.abs(tops[0] - tops[1]) < 1;
        if (!text) expect(beside, `side by side at ${at}`).toBe(true);
        if (beside) expect(Math.abs(parts[0] - parts[1]), `parts at one height at ${at}`).toBeLessThan(1);
        await closeRoll(page);
      }
    }
    await page.evaluate(() => { document.documentElement.style.fontSize = ""; });
    await page.setViewportSize(usual);
  };
  await measure(["Critical 19–20/×2"]);

  // A longer total and a second line, on the side of the damage only.
  await editWeapon(page, "Longsword");
  await row(sheet(page), "Extra damage").click();
  const extra = sheet(page).getByLabel("Damage", { exact: true });
  await extra.fill("1d6 fire");
  await button(sheet(page), "Add another").click();
  await extra.nth(1).fill("2d6 holy");
  await choose(sheet(page), "^Conditional$").nth(1).check();
  await button(sheet(page), "Back").click();
  await saveEdit(page);
  await measure(["Critical 19–20/×2", "+ 2d6 holy (conditional)"]);

  await editWeapon(page, "Longsword");
  await row(sheet(page), "Critical").click();
  // The field is empty while a usual critical is picked, so it needs another one before it can be cleared.
  const other = sheet(page).getByRole("textbox");
  await other.fill("15–20/×2");
  await other.fill("");
  await button(sheet(page), "Back").click();
  await row(sheet(page), "Extra damage").click();
  await choose(sheet(page), "^Every hit$").nth(1).check();
  await button(sheet(page), "Back").click();
  await saveEdit(page);
  await measure([]);
});

test("Touch targets are 44 px and the controls have their names", async ({ page }, info) => {
  await character(page, { bab: "6", str: "4" }, ["Power Attack"]);
  await add(page, "Longsword", { damage: "1d8" });
  // The boxes of numbers and text are lower with a mouse.
  const controls = "button, a, label:has(input)" + (info.project.name === "mobile-chromium" ? ", select, input[type=text]" : "");
  const small = () => page.locator(".attack-page").evaluate((root, controls) =>
    [...root.querySelectorAll<HTMLElement>(controls)]
      .filter((el) => el.checkVisibility() && !el.closest(".crumbs, .attack-bar"))
      .filter((el) => matchMedia("(pointer: coarse)").matches || !el.matches(".tool-number"))
      .filter((el) => el.getBoundingClientRect().height < 43.5)
      .map((el) => `${el.textContent} ${el.getBoundingClientRect().height}`), controls);
  expect(await small()).toEqual([]);
  await editWeapon(page, "Longsword");
  expect(await small()).toEqual([]);
  await button(sheet(page), "Cancel").click();
  await done(page);
  const sum = await openRoll(page, rolls(page).first());
  if (info.project.name === "mobile-chromium") expect(await small()).toEqual([]);
  await expect(part(sum, "To hit", "Base attack")).toHaveText("+6");
  if (info.project.name === "mobile-chromium") {
    await expect(dialog(page)).toHaveAccessibleName("Longsword");
    const [back, next] = [button(sum, "Previous roll"), button(sum, "Next roll")];
    await expect(back).toHaveAttribute("aria-disabled", "true");
    await next.click();
    await expect(sum.locator(".tool-sheet-foot").getByRole("status")).toHaveText("Roll 2 of 2");
    await next.click();
    await expect(sum.locator(".tool-sheet-foot").getByRole("status")).toHaveText("Single");
    await expect(sum.getByRole("link", { name: "Attacks of opportunity" })).toBeVisible();
    await expect(next).toHaveAttribute("aria-disabled", "true");
  } else {
    await expect(rolls(page).first().getByRole("button")).toHaveAttribute("aria-current", "true");
    await single(page).click();
    await expect(sum.getByText("Single", { exact: true })).toBeVisible();
    await expect(sum.getByRole("link", { name: "Attacks of opportunity" })).toBeVisible();
  }
});

// #968: a tap put the caret behind the 0, so `-2` became `0-2` and changed nothing.
test("Typing into a tapped number field replaces its value, and a second tap places the caret", async ({ page }, info) => {
  const tap = (field: Locator) => info.project.name === "mobile-chromium" ? field.tap() : field.click();
  await character(page, { bab: "6", str: "4", dex: "3" });
  await add(page, "Bow", { kind: "Composite bow" });
  const other = number(turn(page), "Other to hit");
  await tap(other);
  await page.keyboard.type("-2");
  await expect(other).toHaveValue("-2");
  await expect(bonuses(page).first()).toHaveText("+7");
  // Not a double tap, which selects the number.
  await page.waitForTimeout(600);
  await tap(other);
  await page.keyboard.press("End");
  await page.keyboard.type("5");
  await expect(other).toHaveValue("-25");
  // Text that is no number leaves the last number.
  await page.keyboard.type("-");
  await page.keyboard.press("Tab");
  await expect(other).toHaveValue("-25");
  await page.keyboard.type("3");
  await expect(number(turn(page), "Other damage")).toHaveValue("3");
  await button(turn(page), "Other damage: one less").click();
  await expect(number(turn(page), "Other damage")).toHaveValue("2");
});

test("Saved weapons survive a reload and a library update, and one tab never overwrites another", async ({ page, context, server }) => {
  test.setTimeout(240_000);
  await character(page, { bab: "6", str: "4", dex: "3" });
  await add(page, "Axe", { kind: "One-handed melee" });
  await editWeapon(page, "Axe");
  await row(sheet(page), "More").click();
  await toggle(sheet(page), "Made to be thrown").check();
  await sheet(page).getByRole("group", { name: "Usual use" }).getByRole("radio", { name: "Thrown" }).check();
  await button(sheet(page), "Back").click();
  await saveEdit(page);
  await add(page, "Bow", { kind: "Bow", use: false });
  const saved = () => page.evaluate(() => new Promise<string | null>((resolve, reject) => {
    const open = indexedDB.open("cast-iron");
    open.onerror = () => reject(open.error);
    open.onsuccess = () => {
      const get = open.result.transaction("meta").objectStore("meta").get("attack_routine_weapons");
      get.onsuccess = () => { open.result.close(); resolve(get.result ?? null); };
    };
  }));
  await expect.poll(async () => JSON.parse((await saved())!).characters[0].weapons.length).toBe(2);
  const { version, characters } = JSON.parse((await saved())!);
  expect([version, characters[0].values.bab, characters[0].values.strength]).toEqual([2, 6, 4]);

  await page.reload();
  await expectRoll(rolls(page).first(), "+9", "1d6+4, ×2");

  // Another tab adds a weapon. This tab's next change is refused, and the page takes the other tab's.
  const other = await context.newPage();
  await other.goto("#/quick/attack-routine");
  await add(other, "Club", { use: false });
  await expect.poll(async () => (await saved())!.includes("Club")).toBe(true);
  await add(page, "Dagger", { use: false });
  await expect(page.getByRole("alert").filter({ hasText: "changed in another tab" })).toBeVisible();
  expect((await saved())!).not.toContain("Dagger");
  await expect(button(page, "Retry")).toBeHidden();
  await row(setup(page), "Weapon").click();
  await expect(choose(sheet(page), "^Club")).toBeVisible();
  await expect(choose(sheet(page), "^Dagger")).toHaveCount(0);
  await done(page);
  await other.close();

  const replacement = buildUpdatedLibrary("ATTACK-UPDATE");
  try {
    await server.overlay(replacement.dir);
    await context.setOffline(false);
    await page.goto("#/settings/about");
    await button(page, "Check now").click();
    await button(page, "Download library update").click();
    await expect.poll(async () => (await activeLibrary(page))?.content_version, { timeout: 120_000 }).toBe(replacement.version);
    await context.setOffline(true);
    await page.goto("#/quick/attack-routine");
    await page.reload();
    await expectRoll(rolls(page).first(), "+9", "1d6+4, ×2");
  } finally {
    replacement.cleanup();
  }

  // The reader deletes them, after a question.
  await row(setup(page), "Named attack, copy").click();
  await row(sheet(page), "Reset everything").click();
  await expect(sheet(page).getByText("Delete every character and weapon on this device? You cannot undo this.")).toBeVisible();
  await button(sheet(page), "Delete").click();
  await expect(dialog(page)).toBeHidden();
  await expect.poll(async () => JSON.parse((await saved())!).characters[0].weapons).toEqual([]);
  await page.reload();
  await expect(button(page, "Add weapon")).toBeVisible();
});

test("After a failed read nothing can be typed in vain, and Retry reads the characters again", async ({ page }) => {
  await character(page, { bab: "6", str: "4", dex: "3" });
  await add(page, "Axe", { kind: "One-handed melee" });
  await expectRoll(rolls(page).first(), "+10", "1d6+4, ×2");
  await page.evaluate(() => {
    const get = IDBObjectStore.prototype.get;
    IDBObjectStore.prototype.get = function (key: IDBValidKey) {
      if (key === "attack_routine_weapons") {
        IDBObjectStore.prototype.get = get;
        throw new DOMException("Test read failure", "UnknownError");
      }
      return get.call(this, key);
    };
    document.dispatchEvent(new Event("visibilitychange", { bubbles: true }));
  });
  const alert = page.getByRole("alert").filter({ hasText: "Could not read the saved characters" });
  await expect(alert).toBeVisible();
  await expect(setup(page)).toHaveCount(0);
  await button(page, "Retry").click();
  await expect(alert).toBeHidden();
  await expectRoll(rolls(page).first(), "+10", "1d6+4, ×2");
});

test("Saved weapons of version 1.0 open, and data that cannot be read is kept until the reader deletes it", async ({ page }) => {
  const newer = JSON.stringify({ version: 9, weapons: [{ name: "Future blade" }] });
  const record = (value?: string) => page.evaluate((next) => new Promise<string | null>((resolve, reject) => {
    const open = indexedDB.open("cast-iron");
    open.onerror = () => reject(open.error);
    open.onsuccess = () => {
      const tx = open.result.transaction("meta", "readwrite");
      const store = tx.objectStore("meta");
      if (next !== undefined) store.put(next, "attack_routine_weapons");
      const get = store.get("attack_routine_weapons");
      tx.oncomplete = () => { open.result.close(); resolve(get.result ?? null); };
    };
  }), value);
  // What version 1.0.0 stored.
  const first = JSON.stringify({ version: 1, last_id: 3, weapons: [
    { id: 3, profile: { name: "Old sword", base: "1d8", crit: "19-20/x2", enhancement: 1 } },
  ] });
  await record(first);
  await page.reload();
  await expectRoll(rolls(page).first(), "+1", "1d8+1, 19–20/×2");
  // It is written in the new form with the first change.
  expect(await record()).toBe(first);
  await character(page, { str: "2" });
  await expect.poll(async () => JSON.parse((await record())!).characters?.[0].values.strength).toBe(2);
  expect(JSON.parse((await record())!).characters[0].weapons[0].profile.name).toBe("Old sword");
  await record(newer);
  await page.reload();
  await expect(page.getByRole("heading", { name: "Your saved characters can't be read" })).toBeVisible();
  await expect(setup(page)).toHaveCount(0);
  await page.getByText("Details for a bug report").click();
  await expect(page.locator(".recovery-details")).toContainText("Future blade");
  expect(await record()).toBe(newer);

  await button(page, "Delete saved characters").click();
  await button(sheet(page), "Delete").click();
  await expect(page.getByRole("heading", { name: "Attack routine", level: 1 })).toBeFocused();
  await expect(page.getByRole("heading", { name: "Your saved characters can't be read" })).toHaveCount(0);
  await add(page, "Axe");
  await expect.poll(async () => (await record())!.includes("Axe")).toBe(true);
});

test("Back closes one sheet, stays in the tool and keeps the input of the weapon form (#971)", async ({ page }) => {
  const tool = /#\/quick\/attack-routine$/;
  const name = sheet(page).getByLabel("Name", { exact: true });
  const noEntry = () => expect.poll(() => page.evaluate(() => Boolean(history.state?.dialog))).toBe(false);
  const base = await page.evaluate(() => history.length);

  // An untouched form closes and leaves nothing behind.
  await button(page, "Add weapon").click();
  await expect(sheet(page).getByRole("searchbox")).toBeFocused();
  await page.goBack();
  await expect(dialog(page)).toBeHidden();
  await expect(page).toHaveURL(tool);
  await expect(button(page, "Continue")).toBeHidden();

  // A form with input is put away. The same button, the notice and Forward show it again.
  await button(page, "Add weapon").click();
  await choose(sheet(page), "My own").check();
  await name.fill("Longsword");
  await page.goBack();
  await expect(dialog(page)).toBeHidden();
  await expect(page.getByText("Longsword not saved")).toBeVisible();
  await button(page, "Add weapon").click();
  await expect(name).toHaveValue("Longsword");
  await page.goBack();
  await expect(dialog(page)).toBeHidden();
  await button(page, "Continue").click();
  await expect(name).toHaveValue("Longsword");
  await page.goBack();
  await expect(dialog(page)).toBeHidden();
  await page.goForward();
  await expect(name).toHaveValue("Longsword");

  // Escape drops the input. It takes the history entry of the form with it. Undo brings the input back.
  await page.keyboard.press("Escape");
  await expect(dialog(page)).toBeHidden();
  await expect(button(page, "Continue")).toBeHidden();
  await noEntry();
  await expect(page.getByText("Longsword discarded.")).toBeVisible();
  await button(page, "Undo").click();
  await expect(name).toHaveValue("Longsword");
  await button(sheet(page), "Cancel").click();
  await expect(dialog(page)).toBeHidden();
  await noEntry();

  // So does Save.
  await add(page, "Longsword");
  await expect(rolls(page)).toHaveCount(1);
  await expect(page.getByText("discarded.")).toBeHidden();
  await noEntry();
  // One entry for the form and one for the sheet of the kind over it.
  expect(await page.evaluate(() => history.length)).toBe(base + 2);

  // A form that was put away comes before another weapon, and says why.
  await editWeapon(page, "Longsword");
  await number(sheet(page), "Enhancement").fill("2");
  await page.goBack();
  await expect(sheet(page).getByText("Longsword not saved")).toBeVisible();
  await row(sheet(page), "Add weapon").click();
  await expect(name).toHaveValue("Longsword");
  await expect(sheet(page).getByText("Save or cancel this before you open another.")).toBeVisible();
  await button(sheet(page), "Cancel").click();
  await row(sheet(page), "Add weapon").click();
  await choose(sheet(page), "My own").check();
  await expect(name).toHaveValue("");
  await expect(sheet(page).getByText("Save or cancel this")).toBeHidden();
  await button(sheet(page), "Cancel").click();

  // The way back from a removal is in the sheet that stays open.
  await button(sheet(page), "Edit Longsword").click();
  await row(sheet(page), "More").click();
  await row(sheet(page), "Remove weapon").click();
  await expect(choose(sheet(page), "^Longsword")).toHaveCount(0);
  await button(sheet(page), "Undo").click();
  await expect(choose(sheet(page), "^Longsword")).toBeChecked();
  await done(page);

  // The other forms follow the same rule.
  await row(turn(page), "Add a change").click();
  await number(sheet(page), "To hit").fill("4");
  await page.goBack();
  await expect(dialog(page)).toBeHidden();
  await expect(page.getByText("Change not saved")).toBeVisible();
  await button(page, "Continue").click();
  await expect(number(sheet(page), "To hit")).toHaveValue("4");
  await page.keyboard.press("Escape");
  await expect(dialog(page)).toBeHidden();
  await expect(page.getByText("Change not saved")).toBeHidden();
  await noEntry();

  // Back closes the upper of two sheets first.
  await row(setup(page), "Character").click();
  await row(sheet(page), "Size").click();
  await expect(sheet(page).getByRole("heading", { name: "Size", exact: true })).toBeVisible();
  await page.goBack();
  await expect(sheet(page).getByRole("heading", { name: "Character", exact: true })).toBeVisible();
  await expect(row(sheet(page), "Size")).toBeFocused();
  await page.goBack();
  await expect(dialog(page)).toBeHidden();
  await expect(page).toHaveURL(tool);
  await noEntry();
  await page.goBack();
  await expect(page.getByRole("heading", { name: "Tools", exact: true, level: 1 })).toBeVisible();
});

test("A weapon comes from the library or is the reader's own, and the form asks for what nobody stated", async ({ page }) => {
  const form = sheet(page);
  const find = form.getByRole("searchbox", { name: "Find a weapon" });
  const name = form.getByLabel("Name", { exact: true });
  const damage = form.getByLabel("Damage", { exact: true });
  await character(page, { bab: "6", str: "4", dex: "3" });
  await button(page, "Add weapon").click();
  expect(await dialog(page).evaluate((el) => getComputedStyle(el, "::backdrop").backgroundColor)).toBe("rgba(0, 0, 0, 0.45)");

  // A weapon of one's own: Save says what is missing, one value after the other.
  await choose(form, "My own").check();
  await expect(choose(form, "My own")).toBeFocused();
  await name.fill("   ");
  await button(form, "Save").click();
  await expect(name).toBeFocused();
  await expect(name).toHaveAccessibleDescription("Enter a name.");
  await name.fill("Old axe");
  await button(form, "Save").click();
  await expect(damage).toBeFocused();
  await expect(damage).toHaveAccessibleDescription("Enter dice or a number.");
  await damage.fill("banana");
  await expect(damage).toHaveAccessibleDescription("Usually dice or a number, such as 1d6.");
  await damage.fill("1d6");
  await button(form, "Save").click();
  await expect(row(form, "Kind")).toBeFocused();
  await expect(row(form, "Kind")).toContainText("Choose a kind.");
  await expect(form.getByLabel("Weapon preview")).toHaveText("");

  // A pick from the library takes the place of this input, which can come back.
  await choose(form, "From the library").check();
  await find.fill("stitched");
  await row(form, "Halfling stitched sling").click();
  await expect(row(form, "Kind")).toContainText("Choose");
  await expect(form.getByText("Old axe discarded.")).toBeVisible();
  await button(form, "Undo").click();
  await expect(name).toHaveValue("Old axe");

  // The library states no kind for this weapon, so the form asks. The name follows the enhancement until the reader types one.
  await choose(form, "From the library").check();
  await find.fill("stitched");
  await row(form, "Halfling stitched sling").click();
  await button(form, "Enhancement: one more").click();
  await expect(name).toHaveValue("Halfling stitched sling +1");
  await button(form, "Save").click();
  await expect(row(form, "Kind")).toBeFocused();
  await pickInForm(page, "Kind", "Sling");
  await expect(form.getByLabel("Weapon preview")).toHaveText("+10 · 1d6+5");
  // The app gives the focus back to the row a moment after the sheet closes.
  await expect(row(form, "Kind")).toBeFocused();
  await name.fill("Aunt");
  await button(form, "Enhancement: one more").click();
  await expect(name).toHaveValue("Aunt");
  await button(form, "Save").click();
  await expect(dialog(page)).toBeHidden();
  await expect(row(setup(page), "Weapon")).toContainText("Aunt");

  // Both ends of a double weapon, at the size of the character. The second is for the off hand.
  await row(setup(page), "Character").click();
  await row(sheet(page), "Size").click();
  await choose(sheet(page), "^Small").check();
  await button(sheet(page), "Back").click();
  await done(page);
  await row(setup(page), "Weapon").click();
  await button(sheet(page), "Add weapon").click();
  await find.fill("quarterstaff");
  await row(form, "Quarterstaff").first().click();
  await expect(damage).toHaveValue("1d4");
  await expect(toggle(form, "Second end too")).toBeChecked();
  await expect(toggle(form, "Second end too")).toHaveAccessibleDescription("1d4, ×2");
  await choose(form, "^Medium$").check();
  await expect(damage).toHaveValue("1d6");
  await expect(row(form, "More")).toContainText("Monk weapon");
  await button(form, "Save").click();
  await done(page);
  await pick(page, setup(page), "Grip", "Two weapons");
  await expect(row(setup(page), "Primary weapon")).toContainText("Quarterstaff");
  await expect(row(setup(page), "Off hand")).toContainText("Quarterstaff, second end");

  // What the library does not have becomes a weapon of one's own, or a natural attack.
  await row(setup(page), "Off hand").click();
  await button(sheet(page), "Add weapon").click();
  await find.fill("bite");
  await expect(form.getByText("Not in your books")).toBeVisible();
  await row(form, "Add “bite” as my own weapon").click();
  await expect(name).toHaveValue("bite");
  await expect(damage).toBeFocused();
  await page.goBack();
  await button(sheet(page), "Discard").click();
  await button(sheet(page), "Add weapon").click();
  await find.fill("bite");
  await row(form, "Add “bite” as a natural attack").click();
  await expect(form.getByRole("heading", { name: "Natural attack", exact: true })).toBeVisible();
  await expect(row(form, "Kind")).toBeHidden();
  await damage.fill("1d6");
  await button(form, "Save").click();
  await done(page);
  await expect(row(setup(page), "bite")).toContainText("Primary");
});

test("The weapon form says why the library cannot be read, and Retry reads it", async ({ page }) => {
  // The files of the library go away and come back under the same names.
  const move = (from: string, to: string) => page.evaluate(async ([from, to]) => {
    for (const name of await caches.keys()) {
      const cache = await caches.open(name);
      for (const request of await cache.keys()) {
        if (!request.url.includes(from)) continue;
        const kept = await cache.match(request);
        await cache.put(request.url.replace(from, to), kept!);
        await cache.delete(request);
      }
    }
  }, [from, to]);
  await move("/entries/item-", "/entries/away-");
  await button(page, "Add weapon").click();
  await expect(sheet(page).getByText("Part of the library can't be read on this device.")).toBeVisible();
  // The other way in stays open.
  await expect(choose(sheet(page), "My own")).toBeEnabled();
  await move("/entries/away-", "/entries/item-");
  await button(sheet(page), "Retry").click();
  await sheet(page).getByRole("searchbox").fill("longsword");
  await expect(row(sheet(page), "Longsword").first()).toBeVisible();
  await expect(button(sheet(page), "Retry")).toBeHidden();
});

const useWeapon = (page: Page) => page.getByRole("link", { name: "Use in Attack routine", exact: true });

test("The page of a weapon opens the filled form, and Back returns to its place (#1018)", async ({ page }) => {
  const tool = /#\/quick\/attack-routine$/;
  const form = sheet(page);
  const name = form.getByLabel("Name", { exact: true });
  const title = page.getByTestId("entry-title");
  const atPlace = () => expect.poll(() => page.evaluate(() => scrollY)).toBe(40);
  await character(page, { bab: "6", str: "4" });

  // Only a weapon with a damage and a critical has the action. It stands in the first view.
  await page.setViewportSize({ width: 390, height: 844 });
  await page.goto("#/entry/ref/feat/dodge");
  await expect(title).toBeVisible();
  await expect(useWeapon(page)).toHaveCount(0);
  await page.goto("#/entry/ref/eq-weapon/longsword");
  await expect(title).toHaveText("Longsword");
  await expect(useWeapon(page)).toBeInViewport({ ratio: 1 });
  expect((await useWeapon(page).boundingBox())!.height).toBeGreaterThanOrEqual(44);
  await page.evaluate(() => scrollTo(0, 40));
  await atPlace();

  // The form is filled in as after a pick, and one Back leaves an untouched one behind.
  const before = await page.evaluate(() => history.length);
  await useWeapon(page).click();
  await expect(name).toHaveValue("Longsword");
  await expect(row(form, "Critical")).toContainText("19–20/×2");
  await expect(row(form, "Kind")).toContainText("One-handed melee");
  await expect(form.getByLabel("Weapon preview")).toHaveText("+10 · 1d8+4");
  await expect(form.getByText("Character", { exact: true })).toBeHidden();
  await expect(rolls(page)).toHaveCount(0);
  expect(await page.evaluate(() => history.length)).toBe(before + 1);
  await page.goBack();
  await expect(title).toHaveText("Longsword");
  await atPlace();

  // A reload, also from a sheet over the form, leaves one form and the way back.
  await useWeapon(page).click();
  await row(form, "Kind").click();
  await expect(form.getByRole("heading", { name: "Kind", exact: true })).toBeVisible();
  await page.reload();
  await expect(name).toHaveValue("Longsword");
  await expect(page.locator(".tool-sheet")).toHaveCount(1);
  await expect.poll(() => page.evaluate(() => history.state?.dialog)).toBe(true);
  await page.goBack();
  await expect(title).toHaveText("Longsword");

  // Cancel and Save stay in the tool, without the request in its address.
  await useWeapon(page).click();
  await expect(name).toHaveValue("Longsword");
  await button(form, "Cancel").click();
  await expect(dialog(page)).toBeHidden();
  await expect(page).toHaveURL(tool);
  await page.goBack();
  await expect(title).toHaveText("Longsword");
  await useWeapon(page).click();
  await button(form, "Enhancement: one more").click();
  await button(form, "Save").click();
  await expect(dialog(page)).toBeHidden();
  await expect(page).toHaveURL(tool);
  await expectRoll(rolls(page).first(), "+11", "1d8+5, 19–20/×2");
  await page.reload();
  await expect(rolls(page).first()).toContainText("Longsword +1");
  await expect(dialog(page)).toBeHidden();
  await page.goBack();
  await expect(title).toHaveText("Longsword");
});

test("The page of a weapon keeps a form with input, names the character and serves a book that is off (#1018)", async ({ page }) => {
  const form = sheet(page);
  const name = form.getByLabel("Name", { exact: true });
  const waits = form.getByText("Save or cancel this before you open another.");
  // Input that Back left is there again, before the weapon of another page.
  await page.goto("#/entry/ref/eq-weapon/longsword");
  await useWeapon(page).click();
  await button(form, "Enhancement: one more").click();
  await expect(name).toHaveValue("Longsword +1");
  await page.goBack();
  await expect(page.getByTestId("entry-title")).toHaveText("Longsword");
  await useWeapon(page).click();
  await expect(name).toHaveValue("Longsword +1");
  await expect(waits).toBeHidden();
  await page.goBack();
  await expect(page.getByTestId("entry-title")).toHaveText("Longsword");
  await page.goto("#/entry/ref/eq-weapon/dagger");
  await expect(page.getByTestId("entry-title")).toHaveText("Dagger");
  await useWeapon(page).click();
  await expect(name).toHaveValue("Longsword +1");
  await expect(waits).toBeVisible();
  await button(form, "Cancel").click();
  await expect(page.getByText("Longsword +1 discarded.")).toBeVisible();
  await page.goBack();
  await useWeapon(page).click();
  await expect(name).toHaveValue("Dagger");
  await button(form, "Save").click();
  await expect(rolls(page)).toHaveCount(1);

  // The reader looks at the weapon, so its book can be off. The picker has only the books that are on.
  await page.goto("#/entry/ref/eq-weapon/halfling-stitched-sling");
  const book = (await page.locator(".entry-meta .meta-link").nth(1).innerText()).trim();
  await openManagedGroup(page, book);
  const active = page.getByRole("checkbox", { name: `Active ${book}`, exact: true });
  await active.uncheck();
  await expect(active).not.toBeChecked();
  await expect(active).toBeEnabled();
  // With a second character the form says whose weapon it is.
  await page.evaluate(() => new Promise<void>((resolve, reject) => {
    const open = indexedDB.open("cast-iron");
    open.onsuccess = () => {
      const tx = open.result.transaction("meta", "readwrite");
      const store = tx.objectStore("meta");
      const get = store.get("attack_routine_weapons");
      get.onsuccess = () => {
        const saved = JSON.parse(get.result);
        const [first] = saved.characters;
        first.values.name = "Fighter";
        saved.characters.push({ ...first, id: first.id + 1, weapons: [], values: { ...first.values, name: "Wolf", primary: null } });
        store.put(JSON.stringify(saved), "attack_routine_weapons");
      };
      tx.oncomplete = () => { open.result.close(); resolve(); };
      tx.onerror = () => reject(tx.error);
    };
  }));
  await page.goto("#/entry/ref/eq-weapon/halfling-stitched-sling");
  await expect(page.locator(".disabled-book-notice")).toBeVisible();
  await useWeapon(page).click();
  await expect(name).toHaveValue("Halfling stitched sling");
  await expect(row(form, "Kind")).toContainText("Choose");
  await expect(form.locator(".tool-row").filter({ hasText: "Character" })).toContainText("Fighter");
  await button(form, "Cancel").click();
  await row(setup(page), "Weapon").click();
  await button(sheet(page), "Add weapon").click();
  await form.getByRole("searchbox").fill("stitched");
  await expect(form.getByText("Not in your books")).toBeVisible();
});

test("A return to the app keeps the page, and Back from a rule keeps the open sum", async ({ page }) => {
  // The app leaves the view and returns, which reads the saved characters again.
  const comeBack = async () => {
    await page.evaluate(() => document.dispatchEvent(new Event("visibilitychange", { bubbles: true })));
    await page.waitForTimeout(400);
  };
  const mark = (area: Locator) => area.evaluate((el) => { (el as any).marked = true; });
  const marked = (area: Locator) => area.evaluate((el) => (el as any).marked === true);

  // The first visit keeps the values while the reader enters them.
  const strength = number(page, "Strength modifier");
  await strength.fill("4");
  await comeBack();
  await expect(strength).toHaveValue("4");
  await expect(strength).toBeFocused();

  await add(page, "Longsword", { damage: "1d8" });
  await character(page, { bab: "6" }, ["Power Attack"]);
  await toggle(turn(page), "Power Attack").check();
  const defensive = toggle(turn(page), "Fight defensively");
  await defensive.focus();
  await mark(defensive);
  await page.evaluate(() => scrollTo(0, 120));
  const y = await page.evaluate(() => scrollY);
  await comeBack();
  expect(await marked(defensive)).toBe(true);
  await expect(defensive).toBeFocused();
  expect(await page.evaluate(() => scrollY)).toBe(y);

  await row(setup(page), "Character").click();
  const size = row(sheet(page), "Size");
  await mark(size);
  await comeBack();
  expect(await marked(size)).toBe(true);
  await done(page);

  // The sum of the second roll is open again after its rule.
  const place = () => page.getByText("Roll 2 of 2", { exact: true });
  let sum = await openRoll(page, rolls(page).nth(1));
  await expect(place()).toBeVisible();
  const before = await page.evaluate(() => scrollY);
  await sum.getByRole("link", { name: "Power Attack" }).first().click();
  await expect(page.getByRole("heading", { name: "Power Attack", level: 1 })).toBeVisible();
  await page.goBack();
  await expect(place()).toBeVisible();
  sum = page.locator(".attack-panel").or(sheet(page)).first();
  await expect(part(sum, "To hit", "Power Attack")).toHaveText("−2");
  await expect.poll(() => page.evaluate(() => scrollY)).toBe(before);
  await closeRoll(page);
  await expect(page).toHaveURL(/#\/quick\/attack-routine$/);
  await expect.poll(() => page.evaluate(() => Boolean(history.state?.dialog))).toBe(false);
});

test("Back with the cursor in a number that was just typed leaves the tool, and the app goes on", async ({ page }) => {
  const errors: string[] = [];
  page.on("pageerror", (error) => errors.push(error.message));
  await number(page, "Strength modifier").pressSequentially("4");
  await page.goBack();
  await expect(page.getByRole("heading", { name: "Tools", exact: true, level: 1 })).toBeVisible();
  await page.getByRole("link", { name: "Attack routine", exact: true }).click();
  await expect(number(page, "Strength modifier")).toHaveValue(/4/);
  expect(errors).toEqual([]);
});

test("A second Back right after the one that closed a sheet leaves the tool, and the app goes on", async ({ page }) => {
  await add(page, "Longsword", { damage: "1d8" });
  await row(setup(page), "Character").click();
  await expect(sheet(page).getByRole("heading", { name: "Character", exact: true })).toBeVisible();
  // Slow frames, so that the page is gone before the frame that gives the focus back.
  await page.evaluate(() => {
    const frame = window.requestAnimationFrame.bind(window);
    window.requestAnimationFrame = (run) => window.setTimeout(() => frame(run), 500);
  });
  await page.goBack();
  await page.goBack();
  await expect(page.getByRole("heading", { name: "Tools", exact: true, level: 1 })).toBeVisible();
  await page.waitForTimeout(1200);
  // The link also names the saved weapon.
  await page.getByRole("link", { name: /^Attack routine/ }).click();
  await expect(row(setup(page), "Character")).toBeVisible();
});
