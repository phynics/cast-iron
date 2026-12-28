import { readFileSync } from "node:fs";
import { join } from "node:path";
import { expect, installedTest as test, type Locator, type Page } from "./fixtures";
import { activeLibrary, buildUpdatedLibrary, comeBack, corpusEntry, installLibrary, waitControlled } from "./helpers";

const bless = corpusEntry("spell", "Bless");
const antHaul = corpusEntry("spell", "Ant Haul");
const tool = "#/quick/spellcasting";
const KEY = "spellcasting_worksheet";
/** The record of a cleric and wizard that version 1.1.0 wrote. The native tests read the same file. */
const RECORD_1_1 = readFileSync(join(__dirname, "../../../crates/web/src/spellcasting/version-1.1.0.json"), "utf8");

const press = (scope: Page | Locator, name: string | RegExp) => scope.getByRole("button", { name, exact: true }).click();
const level = (page: Page, name: string) => page.getByRole("region", { name, exact: true });
const rowOf = (scope: Locator, name: string) => scope.locator(".cast-row").filter({ hasText: new RegExp(`^${name}`) });
const left = (page: Page, name: string) => page.getByRole("region", { name: "Slots left" }).getByRole("button", { name });
const field = (scope: Page | Locator, name: string) => scope.getByRole("spinbutton", { name, exact: true });

async function saved(page: Page): Promise<string> {
  return page.evaluate(async (key) => {
    const db = await new Promise<IDBDatabase>((resolve, reject) => {
      const open = indexedDB.open("cast-iron");
      open.onsuccess = () => resolve(open.result);
      open.onerror = () => reject(open.error);
    });
    const value = await new Promise<string>((resolve, reject) => {
      const get = db.transaction("meta").objectStore("meta").get(key);
      get.onsuccess = () => resolve(get.result);
      get.onerror = () => reject(get.error);
    });
    db.close();
    return value;
  }, KEY);
}

async function store(page: Page, raw: string) {
  await page.evaluate(async ({ key, raw }) => {
    const db = await new Promise<IDBDatabase>((resolve, reject) => {
      const open = indexedDB.open("cast-iron");
      open.onsuccess = () => resolve(open.result);
      open.onerror = () => reject(open.error);
    });
    await new Promise<void>((resolve, reject) => {
      const write = db.transaction("meta", "readwrite");
      write.objectStore("meta").put(raw, key);
      write.oncomplete = () => resolve();
      write.onerror = () => reject(write.error);
    });
    db.close();
  }, { key: KEY, raw });
}

/** Opens the tool with this record. */
async function openWith(page: Page, raw: string) {
  await page.goto(tool);
  await expect(page.getByRole("button", { name: "Create", exact: true })).toBeVisible();
  await store(page, raw);
  await page.reload();
}

/** Fills the class of the first visit or of a form. */
async function fillClass(scope: Page | Locator, list: string, classLevel: number, ability: string, score: number) {
  await scope.getByRole("combobox", { name: "Class", exact: true }).selectOption({ label: list });
  await expect(field(scope, ability)).toBeVisible();
  await field(scope, "Level").fill(String(classLevel));
  await field(scope, ability).fill(String(score));
}

/** The worksheet of a first class. */
async function create(page: Page, list: string, classLevel: number, ability: string, score: number) {
  await page.goto(tool);
  await fillClass(page, list, classLevel, ability, score);
  await press(page, "Create");
  await expect(level(page, "1st level")).toBeVisible();
}

const find = (page: Page) => page.getByRole("searchbox", { name: "Find a spell" });
const found = (page: Page, name: string) => page.locator(".cast-pick .tool-row-name").filter({ has: page.locator("span", { hasText: new RegExp(`^${name}$`) }) });

/** Chooses a spell in the open list. */
async function take(page: Page, name: string) {
  await find(page).fill(name);
  await found(page, name).click();
}

/** Records the place of an element in each frame, because a page can jump and come back. */
async function holdStill(element: Locator) {
  await element.evaluate((element) => {
    element.scrollIntoView({ block: "center" });
    const frames: { scroll: number; top: number }[] = [];
    Object.assign(window, { heldRow: element, frames });
    const record = () => {
      frames.push({ scroll: scrollY, top: element.getBoundingClientRect().top });
      requestAnimationFrame(record);
    };
    record();
  });
}

async function expectStill(element: Locator) {
  const result = await element.evaluate((element) => {
    const { heldRow, frames } = window as unknown as { heldRow: Element; frames: { scroll: number; top: number }[] };
    const spread = (values: number[]) => Math.max(...values) - Math.min(...values);
    return {
      same: heldRow === element,
      scroll: spread(frames.map((frame) => frame.scroll)),
      top: spread(frames.map((frame) => frame.top)),
    };
  });
  expect.soft(result.same, "the row is still the same element").toBe(true);
  expect.soft(result.scroll, "the page does not scroll").toBeLessThanOrEqual(1);
  expect.soft(result.top, "the row does not move").toBeLessThanOrEqual(1);
}

test.beforeEach(async ({ page, context }) => {
  await installLibrary(page);
  await waitControlled(page);
  await context.setOffline(true);
  page.setDefaultTimeout(15_000);
});

test("a cleric takes the slots of the class table, prepares them one after the other and casts", async ({ page }) => {
  await page.goto("#/quick");
  await page.getByRole("link", { name: "Spellcasting", exact: true }).click();
  await expect(page.getByRole("heading", { name: "Spellcasting", level: 1 })).toBeVisible();
  await fillClass(page, "Cleric", 3, "Wisdom", 16);
  await expect(page.getByRole("region", { name: "Slots for each level" }).locator(".cast-cell")).toHaveText(["1st4", "2nd3"]);
  await press(page, "Create");
  await expect(page.getByRole("heading", { name: "Spellcasting", level: 1 })).toBeFocused();
  await expect(left(page, "1st level: 0 of 4 left")).toBeVisible();

  // Each spell goes in the next open slot, and the last one closes the list.
  const first = level(page, "1st level");
  await first.locator(".cast-row").first().getByRole("button", { name: "Prepare Open slot" }).click();
  const sheet = page.getByRole("dialog");
  await expect(sheet).toContainText("Slot 1 of 4");
  // The notice from before stays on the page and takes no room from the list.
  await expect(page.locator(".cast-view > .tool-toast")).toContainText("Worksheet created");
  await expect(sheet.locator(".tool-toast")).toHaveText("");
  await take(page, "Bless");
  await expect(sheet).toContainText("Slot 2 of 4");
  await expect(find(page)).toHaveValue("");
  await take(page, "Bless");
  await take(page, "Command");
  // The domain slot looks beyond the list of the cleric.
  await expect(sheet).toContainText("Domain slot");
  await expect(sheet.getByRole("combobox", { name: "List" })).toHaveValue(/\d+/);
  await take(page, "Magic Missile");
  await expect(sheet).toBeHidden();
  await expect(first.locator(".cast-row .tool-row-name")).toHaveText([/^Bless/, /^Bless/, /^Command/, /^Magic MissileDomain/]);
  await expect(rowOf(first, "Command")).toContainText("Close · Will save");
  await expect(left(page, "1st level: 4 of 4 left")).toBeVisible();

  await first.getByRole("button", { name: "Cast Bless" }).nth(1).click();
  await expect(first.getByRole("button", { name: "Restore Bless" })).toBeFocused();
  await expect(left(page, "1st level: 3 of 4 left")).toBeVisible();
  await expect(page.locator("#spellcasting-announcement")).toHaveText("Bless cast. 3 of 4 left at 1st level.");
  await expect.poll(async () => JSON.parse(await saved(page)).current.worksheet.levels[1]?.rows.filter((row: any) => row.spent).length
    + JSON.parse(await saved(page)).current.worksheet.levels[0].rows.filter((row: any) => row.spent).length).toBe(1);
  await page.reload();
  await expect(first.getByRole("button", { name: "Restore Bless" })).toBeVisible();
  await press(page, "Restore all");
  await expect(first.getByRole("button", { name: "Cast Bless" })).toHaveCount(2);
  await expect(page.locator(".cast-view > .tool-toast")).toContainText("1 slot restored");
  await press(page.locator(".cast-view > .tool-toast"), "Undo");
  await expect(first.getByRole("button", { name: "Restore Bless" })).toBeVisible();
});

test("a press moves nothing and keeps the focus", async ({ page }) => {
  await openWith(page, RECORD_1_1);
  const first = level(page, "1st level");
  const row = rowOf(first, "Sanctuary");
  await expect(row).toContainText("Touch");
  await holdStill(row);
  expect(await page.evaluate(() => scrollY)).toBeGreaterThan(0);
  for (const [from, to] of [["Cast", "Restore"], ["Restore", "Cast"], ["Cast", "Restore"], ["Restore", "Cast"]]) {
    await row.getByRole("button", { name: `${from} Sanctuary` }).click();
    await expect(row.getByRole("button", { name: `${to} Sanctuary` })).toBeFocused();
  }
  await page.waitForTimeout(300);
  await expectStill(row);
});

for (const missing of [false, true]) {
  test(`manual slots survive a pending class table that ${missing ? "cannot be read" : "arrives later"}`, async ({ page }) => {
    await page.goto(tool);
    const list = page.getByRole("combobox", { name: "Class", exact: true });
    await expect(list).toBeVisible();
    await page.evaluate((missing) => {
      const match = Cache.prototype.match;
      const wait = new Promise<void>((resolve) => Object.assign(window, { resumeTable: resolve }));
      Cache.prototype.match = async function (request, options) {
        const address = typeof request === "string" ? request : (request as Request).url ?? String(request);
        if (address.includes("/entries/class-")) {
          await wait;
          Cache.prototype.match = match;
          if (missing) return undefined;
        }
        return match.call(this, request, options);
      };
    }, missing);
    await list.selectOption({ label: "Wizard" });
    const slots = page.getByRole("button", { name: /^Slots for each level/ });
    await expect(slots).toContainText("Reading the class table");
    await slots.click();
    const sheet = page.getByRole("dialog");
    await field(sheet, "1st level").fill("5");
    await field(sheet, "2nd level").fill("1");
    await field(sheet, "2nd level").fill("0");
    await press(sheet, "Back");
    await page.evaluate(() => (window as unknown as { resumeTable: () => void }).resumeTable());
    await expect(slots).toContainText(missing ? "Counted by hand5" : "Counted by hand6");
    await expect(field(page, missing ? "Ability score" : "Intelligence")).toBeVisible();
    await press(page, "Create");
    await expect(left(page, missing ? "1st level: 0 of 5 left" : "1st level: 0 of 6 left")).toBeVisible();
    if (!missing) await expect(level(page, "1st level")).toContainText("School");
    await expect(level(page, "2nd level")).toHaveCount(0);
  });
}

test("extra spell labels follow the casting style in the worksheet and the change sheet", async ({ page }) => {
  await create(page, "Sorcerer", 4, "Charisma", 12);
  const sheet = page.getByRole("dialog");
  const second = level(page, "2nd level");
  const cantrips = page.locator("details").filter({ hasText: "Cantrips" });
  await cantrips.locator("summary").click();
  const extra = async (scope: Locator, name: string, spell: string) => {
    await press(scope, name === "Cantrips" ? "Choose cantrips" : "Choose spells");
    await take(page, spell);
    await press(sheet, "Done");
    await press(scope, `Change ${name}`);
    await press(sheet, `Edit ${spell}`);
    await sheet.getByRole("switch", { name: "Extra spell" }).check();
    await press(sheet, "Save");
    await expect(sheet.locator(".cast-slot")).toContainText("Extra spell");
    await press(sheet, "Done");
    await expect(rowOf(scope, spell)).toContainText("Extra spell");
  };
  await extra(cantrips, "Cantrips", "Light");
  await extra(second, "2nd level", "Invisibility");
  const style = async (name: string) => {
    await press(page.locator(".cast-setup"), /^Class/);
    await sheet.getByRole("group", { name: "Casting" }).getByRole("radio", { name }).check();
    await press(sheet, "Save");
  };
  const ordinary = async (scope: Locator, name: string, spell: string) => {
    const row = rowOf(scope, spell);
    await expect(row).toBeVisible();
    await expect(row).not.toContainText(/Extra spell|Bonus/);
    await press(scope, `Change ${name}`);
    await expect(sheet.locator(".cast-slot")).toContainText(spell);
    await expect(sheet.locator(".cast-slot")).not.toContainText(/Extra spell|Bonus/);
    await press(sheet, "Done");
  };
  await style("Hybrid");
  await ordinary(second, "2nd level", "Invisibility");
  await style("Spontaneous");
  await expect(rowOf(second, "Invisibility")).toContainText("Extra spell");
  // With no second-level pool left, Invisibility still needs one standard slot on the way back.
  const changeLevel = async (value: string) => {
    await press(page.locator(".cast-setup"), /^Class/);
    await field(sheet, "Level").fill(value);
    await press(sheet, "Save");
  };
  await changeLevel("2");
  await style("Prepared");
  await ordinary(cantrips, "Cantrips", "Light");
  await changeLevel("4");
  await expect(rowOf(second, "Invisibility")).toBeVisible();
  await expect(left(page, "2nd level: 1 of 3 left")).toBeVisible();
  await expect(second.locator(".cast-row")).toHaveCount(3);
});

test("spells known follow each class table independently of daily slots and extra spells", async ({ page }) => {
  await create(page, "Sorcerer", 4, "Charisma", 16);
  const first = level(page, "1st level");
  const second = level(page, "2nd level");
  const sheet = page.getByRole("dialog");
  const count = sheet.locator(".tool-sheet:not([hidden]) .tool-sheet-result");
  const cantrips = page.locator("details").filter({ hasText: "Cantrips" });
  await expect(left(page, "1st level: 7 of 7 left")).toBeVisible();
  await expect(left(page, "2nd level: 4 of 4 left")).toBeVisible();
  await cantrips.locator("summary").click();
  await press(cantrips, "Choose cantrips");
  await expect(count).toHaveText("0 of 6 known");
  await take(page, "Light");
  await expect(count).toHaveText("1 of 6 known");
  await take(page, "Light");
  await expect(count).toHaveText("0 of 6 known");
  await press(sheet, "Done");

  await press(second, "Choose spells");
  await take(page, "Invisibility");
  await expect(count).toHaveText("1 of 1 known · Full");
  await take(page, "Invisibility");
  await expect(count).toHaveText("0 of 1 known");
  await take(page, "Invisibility");
  await press(sheet, "Done");

  await press(first, "Choose spells");
  await expect(count).toHaveText("0 of 3 known");
  for (const name of ["Magic Missile", "Shield", "Grease"]) await take(page, name);
  await expect(count).toHaveText("3 of 3 known · Full");
  await take(page, "Sleep");
  await expect(count).toHaveText("4 of 3 known · Over limit");
  await take(page, "Sleep");
  await expect(count).toHaveText("3 of 3 known · Full");
  await take(page, "Sleep");
  await press(sheet, "Done");
  await expect(first).toContainText("4 of 3 known · Over limit");
  await press(first, "Change 1st level");
  await press(sheet, "Edit Sleep");
  await sheet.getByRole("switch", { name: "Extra spell" }).check();
  await press(sheet, "Save");
  const full = "3 of 3 known · Full · 1 extra";
  await expect(count).toHaveText(full);
  await press(sheet, "Done");
  await press(first, "Cast Sleep");
  await expect(left(page, "1st level: 6 of 7 left")).toBeVisible();
  await expect(first).toContainText(full);
  await press(first, "Restore one, 1st level");
  await expect(first).toContainText(full);
  await press(first, "Cast Magic Missile");
  await press(page, "Restore all");
  await expect(left(page, "1st level: 7 of 7 left")).toBeVisible();
  await page.reload();
  await expect(first).toContainText(full);
  await expect(first.locator(".cast-row")).toHaveCount(4);

  // The same spell on the Bard's list has its own allowance.
  await press(page.locator(".cast-setup"), /^Add a class/);
  await fillClass(sheet, "Bard", 4, "Charisma", 16);
  await press(sheet, "Save");
  await press(first, "Choose spells");
  await take(page, "Grease");
  await expect(count).toHaveText("1 of 4 known");
  await press(sheet, "Done");
  const groups = first.locator(".cast-group");
  await expect(groups.first()).toContainText(full);
  await expect(groups.last()).toContainText("1 of 4 known");

  // Lowering the class level leaves the spells in place, even at a level without slots.
  await press(page.locator(".cast-setup"), /^Class\s*Sorcerer/);
  await field(sheet, "Level").fill("2");
  await press(sheet, "Save");
  await expect(groups.first()).toContainText("3 of 2 known · Over limit · 1 extra");
  await expect(groups.last()).toContainText("1 of 4 known");
  await expect(second).toContainText("1 of 0 known · Over limit");
  await expect(rowOf(second, "Invisibility")).toBeVisible();
  await expect(groups.first().locator(".cast-row")).toHaveCount(4);
});

test("a shared pool casts and restores in place, and a level without slots takes the next one", async ({ page }, info) => {
  await create(page, "Sorcerer", 4, "Charisma", 16);
  const first = level(page, "1st level");
  await expect(left(page, "1st level: 7 of 7 left")).toBeVisible();
  await press(first, "Choose spells");
  const sheet = page.getByRole("dialog");
  await take(page, "Magic Missile");
  await expect(found(page, "Magic Missile")).toHaveAttribute("aria-pressed", "true");
  await take(page, "Shield");
  await press(sheet, "Done");
  await expect(sheet).toBeHidden();

  const row = rowOf(first, "Magic Missile");
  const cast = row.locator(".cast-act");
  await holdStill(row);
  for (let count = 6; count >= 0; count -= 1) {
    await cast.click();
    await expect(left(page, `1st level: ${count} of 7 left`)).toBeVisible();
  }
  await expect(cast).toHaveAccessibleName("Cast Magic Missile, 2nd slot");
  await expect(cast).toBeFocused();
  await page.waitForTimeout(200);
  await expectStill(row);
  for (let count = 3; count >= 0; count -= 1) {
    await cast.click();
    await expect(left(page, `2nd level: ${count} of 4 left`)).toBeVisible();
  }
  await expect(cast).toHaveAccessibleName("Cast Magic Missile, No slot left");
  await expect(cast).toHaveAttribute("aria-disabled", "true");
  await cast.click({ force: true });
  await expect(left(page, "2nd level: 0 of 4 left")).toBeVisible();
  const restore = first.getByRole("button", { name: "Restore one, 1st level" });
  await restore.click();
  await expect(restore).toBeFocused();
  await expect(left(page, "1st level: 1 of 7 left")).toBeVisible();
  await expect(cast).toHaveAccessibleName("Cast Magic Missile");

  // The rules offer a higher slot, as for a metamagic feat.
  await press(page, "Restore all");
  await row.locator(".tool-row-name").click();
  const spell = page.locator(".cast-spell, .tool-sheet:not([hidden])").first();
  await expect(spell).toContainText("Duration");
  await spell.getByRole("combobox", { name: "Slot" }).selectOption({ label: "2nd · 4" });
  await spell.locator(".btn-primary").click();
  await expect(left(page, "2nd level: 3 of 4 left")).toBeVisible();
  await expect(left(page, "1st level: 7 of 7 left")).toBeVisible();

  // The first cast shows `Restore one`, also where the line of a level is short.
  if (info.project.name === "chromium") return;
  await page.setViewportSize({ width: 320, height: 700 });
  await holdStill(row);
  await cast.click();
  await expect(restore).toBeVisible();
  await page.waitForTimeout(200);
  await expectStill(row);
});

test("a class with shared slots uses one without a spell", async ({ page }) => {
  await create(page, "Oracle", 2, "Charisma", 12);
  const first = level(page, "1st level");
  await expect(left(page, "1st level: 5 of 5 left")).toBeVisible();
  const use = first.getByRole("button", { name: "Use one, 1st level" });
  await holdStill(use);
  for (let count = 4; count >= 0; count -= 1) {
    await use.click();
    await expect(left(page, `1st level: ${count} of 5 left`)).toBeVisible();
    await expect(use).toBeFocused();
  }
  await expect(page.locator("#spellcasting-announcement")).toHaveText("1st slot used. 0 of 5 left at 1st level.");
  await expect(use).toHaveAttribute("aria-disabled", "true");
  await use.click({ force: true });
  await first.getByRole("button", { name: "Restore one, 1st level" }).click();
  await expect(left(page, "1st level: 1 of 5 left")).toBeVisible();
  await expect(use).not.toHaveAttribute("aria-disabled", "true");
  await page.waitForTimeout(200);
  await expectStill(use);

  // The three buttons share a line and leave the name of the level free. The largest text may need two.
  const size = page.viewportSize()!;
  for (const [width, text] of [[390, ""], [320, ""], [768, ""], [1280, ""], [390, "130%"], [320, "200%"]] as const) {
    await page.setViewportSize({ width, height: 844 });
    await page.evaluate((text) => { document.documentElement.style.fontSize = text; }, text);
    const places = await first.evaluate((section) => {
      const name = document.createRange();
      name.selectNodeContents(section.querySelector("h2")!);
      const buttons = [...section.querySelectorAll(".cast-group-head button")].map((button) => button.getBoundingClientRect());
      const title = name.getBoundingClientRect();
      return {
        count: buttons.length,
        lines: new Set(buttons.map((box) => Math.round(box.top))).size,
        free: title.right <= buttons[0]!.left || title.bottom <= buttons[0]!.top,
        reach: buttons.every((box) => box.width >= 43.5 && box.height >= 43.5),
      };
    });
    const { lines, ...rest } = places;
    expect.soft(rest, `${width} ${text}`).toEqual({ count: 3, free: true, reach: true });
    expect.soft(lines, `lines, ${width} ${text}`).toBeLessThanOrEqual(text === "200%" ? 2 : 1);
  }
  await page.setViewportSize(size);
  await expect.poll(async () => JSON.parse(await saved(page)).current.worksheet.levels.find((level: any) => level.number === 1).pools[0].used).toBe(4);
});

test("Choosing a spell from its rules closes both sheets and returns focus to Spell", async ({ page }) => {
  await create(page, "Cleric", 3, "Wisdom", 16);
  const sheet = page.getByRole("dialog");
  await press(page, /^Spontaneous casting/);
  await press(sheet, "Add a spell with its rule");
  await press(sheet, "Spell Choose");
  await find(page).fill("Bless");
  await press(sheet, "Rules of Bless");
  await press(sheet, "Choose");
  await expect(sheet.getByRole("button", { name: "Spell Bless", exact: true })).toBeFocused();
});

test("a cure takes a prepared slot, and Preferred Spell an open one that stays spent", async ({ page }, info) => {
  await create(page, "Cleric", 3, "Wisdom", 16);
  const first = level(page, "1st level");
  const sheet = page.getByRole("dialog");
  await first.locator(".cast-row").first().getByRole("button", { name: "Prepare Open slot" }).click();
  await take(page, "Bless");
  await press(sheet, "Done");

  await page.getByRole("button", { name: /^Spontaneous casting/ }).click();
  await sheet.getByRole("group", { name: "Class ability" }).getByRole("radio", { name: "Cure" }).check();
  await press(sheet, "Add a spell");
  await take(page, "Divine Favor");
  await expect(sheet.locator(".tool-row").filter({ hasText: "Divine Favor" })).toContainText("1st");
  await press(sheet, "Done");
  await expect(page.getByRole("button", { name: /^Spontaneous casting/ })).toContainText("Cure, Preferred Spell");

  // A cure can take Bless alone. An open slot has no spell to give up.
  const cure = rowOf(first, "Cure Light Wounds").locator(".cast-act");
  const wide = info.project.name !== "mobile-chromium";
  const give = wide ? page.locator(".cast-give") : sheet;
  const choices = give.locator(".tool-rows button.tool-row");
  await cure.click();
  await expect(give).toContainText("Give up");
  await expect(choices).toHaveText([/^Bless.*1st$/]);
  if (wide) await cure.click(); else await press(sheet, "Cancel");
  await expect(choices).toHaveCount(0);
  await expect(cure).toBeFocused();

  const favor = rowOf(first, "Divine Favor").locator(".cast-act");
  await favor.click();
  // Five slots of two levels. The domain slots stay with their domain.
  await expect(choices).toHaveCount(5);
  await choices.nth(1).click();
  await expect(favor).toBeFocused();
  await expect(page.locator(".cast-view > .tool-toast")).toContainText("Divine Favor cast from an open slot");
  const used = first.locator(".cast-row").nth(1);
  await expect(used).toContainText("Open slotUsed");
  await expect(used.getByRole("button", { name: "Restore Open slot" })).toBeVisible();
  await expect.poll(async () => {
    const { version, worksheet } = JSON.parse(await saved(page)).current;
    const spent = worksheet.levels.flatMap((level: any) => level.rows).filter((row: any) => row.spent);
    return [version, worksheet.classes[0].spontaneous, worksheet.conversions[0].class_id === worksheet.classes[0].id, spent.length, spent[0]?.spell];
  }).toEqual([3, "cure", true, 1, null]);
  await page.reload();
  await expect(used).toContainText("Open slotUsed");

  await cure.click();
  await choices.first().click();
  await expect(rowOf(first, "Bless").getByRole("button", { name: "Restore Bless" })).toBeVisible();
  // Nothing prepared is left, so a press only says so.
  await expect(cure).toHaveAccessibleName("Cast Cure Light Wounds, No slot left");
  await press(page.locator(".cast-view > .tool-toast"), "Undo");
  await expect(rowOf(first, "Bless").getByRole("button", { name: "Cast Bless" })).toBeVisible();

  // A slot that becomes a domain slot stays with the domain.
  await press(first, "Change 1st level");
  await press(sheet, "Edit Slot 1");
  await expect(sheet.getByRole("switch", { name: "Can be given up" })).toBeChecked();
  await sheet.getByRole("combobox", { name: "Kind" }).selectOption({ label: "Domain" });
  await expect(sheet.getByRole("switch", { name: "Can be given up" })).not.toBeChecked();
  await press(sheet, "Save");
  await press(sheet, "Done");
  await expect(cure).toHaveAccessibleName("Cast Cure Light Wounds, No slot left");

  // The class stops to prepare. The spell of the feat stays until the reader removes it.
  await press(page, "Restore all");
  const swaps = page.locator(".cast-setup").getByRole("button", { name: /^Spontaneous casting/ });
  await page.locator(".cast-setup").getByRole("button", { name: /^Class/ }).click();
  const more = sheet.locator("details").filter({ hasText: "More" }).locator("summary");
  if (await more.count()) await more.click();
  await sheet.getByRole("group", { name: "Casting" }).getByRole("radio", { name: "Spontaneous" }).check();
  await press(sheet, "Save");
  await expect(sheet).toBeHidden();
  await expect(rowOf(first, "Divine Favor")).toHaveCount(0);
  await expect(swaps).toContainText("Preferred Spell");
  await swaps.click();
  await expect(sheet).toContainText("This class prepares no spells");
  await expect(sheet.getByRole("button", { name: "Add a spell", exact: true })).toBeHidden();
  await press(sheet, /^Divine Favor/);
  await press(sheet, "Remove");
  await press(sheet, "Done");
  await expect(swaps).toHaveCount(0);
});

test("a worksheet of version 1.1.0 opens with everything, and one of a newer version stays as it is", async ({ page }) => {
  await openWith(page, RECORD_1_1);
  await expect(left(page, "1st level: 2 of 5 left")).toHaveCount(1);
  const first = level(page, "1st level");
  await expect(first.getByRole("heading", { level: 3 })).toHaveText(["Mirel", "Wizard"]);
  await expect(first.getByRole("button", { name: "Restore Bless" })).toHaveCount(1);
  await expect(rowOf(first, "Bless").nth(1)).toContainText("before the fight");
  await expect(rowOf(first, "Divine Favor").first()).toContainText("Preferred Spell");
  await expect(rowOf(first, "Cure Light Wounds")).toContainText("Spontaneous");
  // Reading changes nothing on the device. The first change writes the new form.
  expect(await saved(page)).toBe(RECORD_1_1);
  await first.getByRole("button", { name: "Restore Bless" }).click();
  await expect.poll(async () => JSON.parse(await saved(page)).current.version).toBe(3);
  expect(JSON.parse(await saved(page)).before_import.worksheet.worksheet.classes[0].name).toBe("Bard");

  const newer = JSON.stringify({ current: { version: 4, worksheet: { new_field: 1 } }, before_import: null });
  await store(page, newer);
  await page.reload();
  await expect(page.getByRole("heading", { name: "Your saved worksheet can't be read" })).toBeVisible();
  await expect(page.getByRole("button", { name: "Create", exact: true })).toHaveCount(0);
  await page.locator("details.recovery-details summary").click();
  await expect(page.locator("details.recovery-details")).toContainText('"new_field":1');
  await page.goto("#/quick");
  await page.goto(tool);
  await expect(page.getByRole("heading", { name: "Your saved worksheet can't be read" })).toBeVisible();
  expect(await saved(page)).toBe(newer);
  await store(page, "{not-json");
  await page.reload();
  await expect(page.getByRole("heading", { name: "Your saved worksheet can't be read" })).toBeVisible();
  await page.locator("details.recovery-details summary").click();
  await expect(page.locator("details.recovery-details")).toContainText("{not-json");
  await press(page, "Delete saved worksheet");
  await press(page.getByRole("dialog"), "Delete");
  await expect(page.getByRole("button", { name: "Create", exact: true })).toBeVisible();
});

test("a failed save, a failed read and another tab lose nothing", async ({ page, context }) => {
  await openWith(page, RECORD_1_1);
  const first = level(page, "1st level");
  const restored = (page: Page) => rowOf(level(page, "1st level"), "Bless").first().locator(".cast-act");
  await expect(restored(page)).toHaveAccessibleName("Restore Bless");
  await page.evaluate((key) => {
    const put = IDBObjectStore.prototype.put;
    IDBObjectStore.prototype.put = function (value: unknown, name?: IDBValidKey) {
      if (this.name === "meta" && name === key) {
        IDBObjectStore.prototype.put = put;
        throw new DOMException("Test storage pressure", "QuotaExceededError");
      }
      return put.call(this, value, name);
    };
  }, KEY);
  await restored(page).click();
  await expect(page.getByRole("alert").filter({ hasText: "Could not save the worksheet" })).toBeVisible();
  await expect(restored(page)).toHaveAccessibleName("Cast Bless");
  await expect(restored(page)).toBeFocused();
  await press(page, "Retry");
  await expect(page.getByRole("alert").filter({ hasText: "Could not save" })).toHaveCount(0);
  await expect.poll(async () => JSON.parse(await saved(page)).current.version).toBe(3);

  // Another tab casts, and this one has an old worksheet on screen.
  const other = await context.newPage();
  await other.goto(tool);
  await restored(other).click();
  await expect.poll(async () => {
    const levels = JSON.parse(await saved(page)).current.worksheet.levels;
    return levels.flatMap((level: any) => level.rows).filter((row: any) => row.spent).length;
  }).toBe(2);
  await first.getByRole("button", { name: "Cast Sanctuary" }).click();
  const changed = page.getByRole("alert").filter({ hasText: "changed in another tab" });
  await expect(changed).toBeVisible();
  // The page shows what is saved, so the next change is saved without `Retry`.
  await expect(page.getByRole("button", { name: "Retry", exact: true })).toBeHidden();
  await expect(restored(page)).toHaveAccessibleName("Restore Bless");
  await expect(first.getByRole("button", { name: "Cast Sanctuary" })).toBeVisible();
  const spent = async () => {
    const levels = JSON.parse(await saved(page)).current.worksheet.levels;
    const rows = levels.flatMap((level: any) => level.rows).filter((row: any) => row.spent);
    return rows.map((row: any) => row.spell).filter((spell: string) => /sanctuary/.test(spell)).length;
  };
  await first.getByRole("button", { name: "Cast Sanctuary" }).click();
  await expect(changed).toBeHidden();
  await expect.poll(spent).toBe(1);

  // A later visit whose read fails closes the tool until `Retry`, so nothing is cast in vain.
  await page.evaluate((key) => {
    const get = IDBObjectStore.prototype.get;
    IDBObjectStore.prototype.get = function (name: IDBValidKey) {
      if (name === key) {
        IDBObjectStore.prototype.get = get;
        throw new DOMException("Test read failure", "UnknownError");
      }
      return get.call(this, name);
    };
    document.dispatchEvent(new Event("visibilitychange", { bubbles: true }));
  }, KEY);
  const unread = page.getByRole("alert").filter({ hasText: "Could not read the saved worksheet" });
  await expect(unread).toBeVisible();
  await expect(first).toHaveCount(0);
  await expect(page.getByRole("button", { name: "Create", exact: true })).toHaveCount(0);
  await press(page, "Retry");
  await expect(unread).toBeHidden();
  await first.getByRole("button", { name: "Restore Sanctuary" }).click();
  await expect.poll(spent).toBe(0);

  // Undo is for the worksheet that this tab changed last, and the other tab has another one.
  await press(page, "Restore all");
  const undo = page.locator(".cast-view > .tool-toast").getByRole("button", { name: "Undo" });
  await expect(undo).toBeVisible();
  await comeBack(other);
  await expect(restored(other)).toHaveAccessibleName("Cast Bless");
  await restored(other).click();
  await expect(restored(other)).toHaveAccessibleName("Restore Bless");
  await expect.poll(async () => (await saved(page)).includes('"spent":true')).toBe(true);
  await comeBack(page);
  await expect(restored(page)).toHaveAccessibleName("Restore Bless");
  await expect(undo).toHaveCount(0);

  // The slot whose rules are open goes in the other tab.
  await rowOf(first, "Sanctuary").locator(".tool-row-name").click();
  await expect(page.locator(".cast-rules")).toBeVisible();
  await press(level(other, "1st level"), "Change Mirel, 1st level");
  await other.getByRole("dialog").getByRole("button", { name: "Edit Domain slot" }).click();
  await press(other.getByRole("dialog"), "Remove slot");
  await expect.poll(async () => (await saved(page)).includes("sanctuary")).toBe(false);
  await other.close();
  await comeBack(page);
  await expect(rowOf(first, "Sanctuary")).toHaveCount(0);
  await expect(page.locator(".cast-rules")).toHaveCount(0);
  await expect(page.getByRole("dialog")).toBeHidden();

  // Nothing can be set up before the worksheet is read: `Retry` would replace it.
  await page.addInitScript((key) => {
    const get = IDBObjectStore.prototype.get;
    let fails = sessionStorage.getItem("read") !== "tried";
    IDBObjectStore.prototype.get = function (name: IDBValidKey) {
      if (name === key && fails) {
        fails = false;
        sessionStorage.setItem("read", "tried");
        throw new DOMException("Test read failure", "UnknownError");
      }
      return get.call(this, name as IDBValidKey);
    };
  }, KEY);
  await page.reload();
  await expect(page.getByRole("alert").filter({ hasText: "Could not read the saved worksheet" })).toBeVisible();
  await expect(page.getByRole("button", { name: "Create", exact: true })).toHaveCount(0);
  await expect(first).toHaveCount(0);
  await press(page, "Retry");
  await expect(restored(page)).toHaveAccessibleName("Restore Bless");
});

test("a class form follows the class table, and Back keeps what is typed", async ({ page }) => {
  await create(page, "Cleric", 1, "Wisdom", 14);
  await expect(left(page, "1st level: 0 of 3 left")).toBeVisible();
  const sheet = page.getByRole("dialog");
  const open = async (name: RegExp) => page.locator(".cast-setup").getByRole("button", { name }).click();
  const say = page.locator(".cast-view > .tool-toast");

  await open(/^Class/);
  await field(sheet, "Level").fill("5");
  await expect(sheet.getByRole("button", { name: /^Slots for each level/ })).toContainText("From the class table5 / 4 / 2");
  await page.goBack();
  await expect(sheet).toBeHidden();
  await expect(say).toContainText("Cleric not saved");
  await press(say, "Continue");
  await expect(field(sheet, "Level")).toHaveValue("5");
  await press(sheet, "Save");
  await expect(level(page, "3rd level")).toBeVisible();
  await expect(left(page, "1st level: 0 of 5 left")).toBeVisible();
  await expect(say).toContainText("Cleric changed");
  await press(say, "Undo");
  await expect(level(page, "3rd level")).toHaveCount(0);
  await expect(left(page, "1st level: 0 of 3 left")).toBeVisible();

  // Escape drops the input, and Forward opens nothing again.
  await open(/^Class/);
  await field(sheet, "Level").fill("7");
  await page.keyboard.press("Escape");
  await expect(sheet).toBeHidden();
  await expect(say).not.toContainText("not saved");
  await page.goForward();
  await page.waitForTimeout(300);
  await expect(sheet).toBeHidden();
  await expect(page.getByRole("heading", { name: "Spellcasting", level: 1 })).toBeVisible();
  await open(/^Class/);
  await expect(field(sheet, "Level")).toHaveValue("1");
  await press(sheet, "Cancel");

  // Counted by hand, for a table that does not fit.
  await open(/^Class/);
  await press(sheet, /^Slots for each level/);
  await field(sheet, "2nd level").fill("2");
  await press(sheet, "Back");
  await expect(sheet.getByRole("button", { name: /^Slots for each level/ })).toContainText("Counted by hand3 / 3");
  await press(sheet, "Save");
  await expect(left(page, "2nd level: 0 of 3 left")).toBeVisible();

  // A second class has its own line and its own rows, and leaves with Undo.
  await open(/^Add a class/);
  await fillClass(sheet, "Bard", 1, "Charisma", 14);
  await press(sheet, "Save");
  await expect(page.getByRole("region", { name: "Slots left" }).getByRole("group")).toHaveCount(2);
  await expect(level(page, "1st level").getByRole("heading", { level: 3 })).toHaveText(["Cleric", "Bard"]);
  await page.goto("#/quick");
  await expect(page.locator("main a.tool-row").filter({ hasText: "Spellcasting" })).toContainText("Cleric 1 / Bard 1");
  await page.goBack();
  await open(/^Class\s*Bard/);
  await press(sheet, "Remove class");
  await expect(page.getByRole("region", { name: "Slots left" }).getByRole("group")).toHaveCount(1);
  await press(say, "Undo");
  await expect(level(page, "1st level").getByRole("heading", { level: 3 })).toHaveText(["Cleric", "Bard"]);

  // The pool of a class becomes slots of its own.
  await open(/^Class\s*Bard/);
  await sheet.getByRole("group", { name: "Casting" }).getByRole("radio", { name: "Prepared" }).check();
  await press(sheet, "Save");
  await expect(level(page, "1st level").getByRole("button", { name: "Prepare Open slot" })).toHaveCount(5);
});

test("a class without slots at its level says why, and a class without a table takes counts", async ({ page }) => {
  await page.goto(tool);
  await fillClass(page, "Paladin", 1, "Charisma", 14);
  await expect(page.getByText("This class has no spell slots before level 4.")).toBeVisible();
  await press(page, "Create");
  await expect(page.getByRole("alert").filter({ hasText: "no spell slots before level 4" })).toBeVisible();
  await expect(page.getByRole("button", { name: "Create", exact: true })).toBeFocused();
  await field(page, "Level").fill("4");
  await press(page, "Create");
  await expect(left(page, "1st level: 0 of 1 left")).toBeVisible();
});

test("the slots of a level change, and a slot has its kind, note and rule", async ({ page }) => {
  await create(page, "Cleric", 1, "Wisdom", 12);
  const first = level(page, "1st level");
  const sheet = page.getByRole("dialog");
  await press(first, "Change 1st level");
  await press(sheet, "Add a slot");
  await expect(sheet).toContainText("4 slots");
  await press(sheet, "Edit Slot 3");
  await sheet.getByRole("textbox", { name: "Note" }).fill("before the fight");
  await sheet.getByRole("switch", { name: "Can be given up" }).uncheck();
  await press(sheet, "Save");
  await expect(sheet).toContainText("before the fight · Cannot be given up");
  await press(sheet, /^Slot 3/);
  await take(page, "Bless");
  await press(sheet, "Done");
  await expect(sheet.getByRole("button", { name: /^Slot 3/ })).toContainText("Bless");
  await press(sheet, "Done");
  await expect(rowOf(first, "Bless")).toContainText("before the fight");
  // The place of a slot with a spell takes another, and the list closes after it.
  await press(first, "Change 1st level");
  await press(sheet, /^Slot 3/);
  await expect(found(page, "Bane")).toHaveAttribute("aria-pressed", "false");
  await take(page, "Bane");
  await expect(sheet.getByRole("button", { name: /^Slot 3/ })).toContainText("Bane");
  await press(sheet, "Edit Slot 3");
  await press(sheet, "Leave open");
  await press(sheet, "Edit Slot 3");
  await press(sheet, "Remove slot");
  await expect(sheet).toContainText("3 slots");
  await press(sheet, "Done");
  await expect(first.locator(".cast-row")).toHaveCount(3);

  // Cantrips cost nothing.
  const cantrips = page.locator("details").filter({ hasText: "Cantrips" });
  await cantrips.locator("summary").click();
  await press(cantrips, "Choose cantrips");
  await take(page, "Light");
  await take(page, "Virtue");
  await press(sheet, "Done");
  await expect(cantrips.locator("summary")).toContainText("Light and Virtue");
  await expect(cantrips.locator(".cast-act")).toHaveCount(0);
});

test("the spellbook comes first in the list, also when the book of a spell is off", async ({ page }) => {
  await create(page, "Wizard", 1, "Intelligence", 14);
  const sheet = page.getByRole("dialog");
  const book = page.locator(".cast-setup").getByRole("button", { name: /^Spellbook/ });
  await expect(book).toContainText("0 spells");
  await book.click();
  await press(sheet, "Record spells");
  await take(page, antHaul.title);
  await take(page, "Shield");
  await take(page, "Fireball");
  await expect(sheet).toContainText("3 spells");
  await press(sheet, "Done");
  const recorded = sheet.locator(".tool-rows").last().locator(".tool-row");
  await expect(recorded.locator(".tool-row-value")).toHaveText(["1st", "3rd", "1st"]);
  await expect(recorded).toHaveText([/^Ant Haul/, /^Fireball/, /^Shield/]);
  const fireball = recorded.nth(1);
  const effect = "1d6 fire damage per level, 20-ft. radius.";
  await expect(fireball).toHaveAccessibleName("Fireball 3rd");
  await expect(fireball).toHaveAccessibleDescription(effect);
  await expect(fireball.getByText(effect, { exact: true })).toBeVisible();
  await sheet.getByRole("combobox", { name: "Level" }).selectOption({ label: "1st level" });
  await expect(sheet.locator(".tool-rows").last().locator(".tool-row")).toHaveCount(2);
  await press(sheet, "Done");

  await page.goto("#/books/manage/rulebooks");
  await page.getByRole("checkbox", { name: "Active Advanced Player's Guide" }).uncheck();
  await page.goto(tool);
  await level(page, "1st level").getByRole("button", { name: "Prepare Open slot" }).first().click();
  const list = sheet.getByRole("combobox", { name: "List" });
  await expect(list.locator("option:checked")).toHaveText("Spellbook · 1st level");
  await expect(page.locator(".cast-pick .tool-row-name > span")).toHaveText([antHaul.title, "Shield"]);
  await list.selectOption({ label: "Wizard · 1st level" });
  await find(page).fill(antHaul.title);
  await expect(page.locator(".cast-pick")).toHaveCount(0);
  await expect(sheet.getByRole("status").filter({ hasText: "No matching spells" })).toBeVisible();
  await find(page).fill("Shield");
  await expect(found(page, "Shield")).toBeVisible();
  await press(sheet, "Done");

  await book.click();
  await press(sheet, /^Shield/);
  await sheet.getByRole("link", { name: "Open the spell page", exact: true }).click();
  await expect(page.getByRole("heading", { name: "Shield", level: 1 })).toBeVisible();
  await page.getByRole("link", { name: "Back to Spellcasting", exact: true }).click();
  await expect(page).toHaveURL(/#\/quick\/spellcasting$/);
  await expect(sheet).toBeHidden();

  await book.click();
  await press(sheet, /^Fireball/);
  await press(sheet, "Remove from the spellbook");
  await expect(sheet).toContainText("2 spells");
  await press(sheet.locator(".tool-toast"), "Undo");
  await expect(sheet).toContainText("3 spells");
});

test("a worksheet is copied, imported and restored, and no copy is lost", async ({ page }) => {
  await create(page, "Cleric", 1, "Wisdom", 12);
  const sheet = page.getByRole("dialog");
  const copies = () => page.locator(".cast-setup").getByRole("button", { name: /^Copy, import, reset/ }).click();
  const transfer = JSON.stringify(JSON.parse(RECORD_1_1).current);
  await page.evaluate(() => {
    Object.defineProperty(navigator, "clipboard", { configurable: true, value: { writeText: () => Promise.reject(new Error("no")) } });
    document.execCommand = () => false;
  });
  await copies();
  await press(sheet, "Copy this worksheet");
  await expect(sheet.getByRole("status").filter({ hasText: "Could not copy" })).toBeVisible();
  expect(JSON.parse(await sheet.getByRole("textbox", { name: "Worksheet" }).inputValue()).worksheet.classes[0].list).toBe("Cleric");

  await press(sheet, "Import a worksheet");
  const text = sheet.getByRole("textbox", { name: "Text of the worksheet" });
  await text.fill("not a worksheet");
  await press(sheet, "Save");
  await expect(sheet.getByRole("alert").filter({ hasText: "Invalid worksheet data." })).toBeVisible();
  await text.fill(transfer);
  await expect(sheet).toContainText("Mirel 5 · Wizard 3 · 3 spell levels, 2 slots used");
  await press(sheet, "Save");
  await expect(sheet).toBeHidden();
  await expect(level(page, "3rd level")).toBeVisible();
  await copies();
  await press(sheet, /^Restore the previous worksheet/);
  await expect(level(page, "3rd level")).toHaveCount(0);
  await copies();
  await expect(sheet.getByRole("button", { name: /^Restore the previous worksheet/ })).toContainText("Mirel 5 · Wizard 3");
  // The device keeps one worksheet, so a second removal would lose the first.
  await press(sheet, "Remove this worksheet");
  await expect(sheet).toContainText("it keeps Cleric 1 and deletes Mirel 5 · Wizard 3.");
  await press(sheet, "Cancel");
  await expect(sheet.getByRole("button", { name: /^Restore the previous worksheet/ })).toContainText("Mirel 5 · Wizard 3");
  await press(sheet, "Import a worksheet");
  await text.fill(transfer);
  await press(sheet, "Save");
  await expect(sheet).toContainText("it keeps Cleric 1 and deletes Mirel 5 · Wizard 3.");
  await press(sheet, "Cancel");
  await expect(text).toHaveValue(transfer);
  await press(sheet, "Cancel");
  await press(sheet, "Remove this worksheet");
  await press(sheet, "Remove");
  await expect(sheet).toBeHidden();
  const restore = page.getByRole("button", { name: /^Restore the previous worksheet/ });
  await expect(page.getByRole("button", { name: "Create", exact: true })).toBeVisible();
  await expect(restore).toContainText("Cleric 1");

  // An import into the empty page leaves the kept copy, and the class that the reader began goes.
  await fillClass(page, "Wizard", 2, "Intelligence", 14);
  await press(page, "Import a worksheet");
  await text.fill(transfer);
  await press(sheet, "Save");
  await expect(level(page, "3rd level")).toBeVisible();
  const say = page.locator(".cast-view > .tool-toast");
  await expect(say).toContainText("Worksheet imported");
  await expect(say).not.toContainText("not saved");
  await press(say, "Undo");
  await expect(restore).toContainText("Cleric 1");
  await restore.click();
  await expect(left(page, "1st level: 0 of 3 left")).toBeVisible();
  await expect(say).not.toContainText("not saved");
});

test("the line of a spell is read again after its file could not be read", async ({ page }) => {
  await create(page, "Cleric", 1, "Wisdom", 12);
  const sheet = page.getByRole("dialog");
  const first = level(page, "1st level");
  await first.getByRole("button", { name: "Prepare Open slot" }).first().click();
  await page.evaluate(() => {
    const match = Cache.prototype.match;
    Object.assign(window, { heal: () => { Cache.prototype.match = match; } });
    Cache.prototype.match = function (request, options) {
      const address = typeof request === "string" ? request : (request as Request).url ?? String(request);
      if (address.includes("/entries/spell-")) {
        document.documentElement.dataset.failures = "yes";
        return Promise.resolve(undefined);
      }
      return match.call(this, request, options);
    };
  });
  await take(page, "Command");
  await press(sheet, "Done");
  await expect(page.locator("html")).toHaveAttribute("data-failures", "yes");
  await expect(rowOf(first, "Command").locator("small").first()).toHaveText("");
  await page.evaluate(() => (window as unknown as { heal: () => void }).heal());
  await first.getByRole("button", { name: "Prepare Open slot" }).first().click();
  await take(page, "Bless");
  await press(sheet, "Done");
  await expect(rowOf(first, "Command")).toContainText("Close · Will save");
});

test("the page of a spell leads back to the rules that opened it", async ({ page }) => {
  await openWith(page, RECORD_1_1);
  const row = rowOf(level(page, "1st level"), "Sanctuary");
  await row.locator(".tool-row-name").click();
  const link = page.getByRole("link", { name: "Open the spell page", exact: true });
  await link.click();
  await expect(page.getByRole("heading", { name: "Sanctuary", level: 1 })).toBeVisible();
  const back = page.getByRole("link", { name: "Back to Spellcasting", exact: true });
  await expect(back.locator("svg")).toHaveAttribute("aria-hidden", "true");
  await back.click();
  await expect(page.locator(".cast-rules")).toContainText("Duration");
  await expect(page).toHaveURL(/#\/quick\/spellcasting$/);
  await press(page.locator(".cast-spell, .tool-sheet:not([hidden])").first(), "Close");
  await expect(page.locator(".cast-rules")).toHaveCount(0);

  // Escape and Back close the rules in a sheet without leaving the tool.
  await page.setViewportSize({ width: 390, height: 844 });
  await row.locator(".tool-row-name").click();
  await expect(page.getByRole("dialog")).toBeVisible();
  await page.goBack();
  await expect(page.getByRole("dialog")).toBeHidden();
  await expect(page).toHaveURL(/#\/quick\/spellcasting$/);
  await expect(row.locator(".tool-row-name")).toBeFocused();
  // A visit from another page has no way back to the worksheet.
  await page.goto(`#/entry/${bless.id}`);
  await expect(page.getByRole("heading", { name: "Bless", level: 1 })).toBeVisible();
  await expect(back).toHaveCount(0);
});

test("the page and its sheets fit narrow, sideways and enlarged screens with 44 px targets", async ({ page }) => {
  await openWith(page, RECORD_1_1);
  await expect(level(page, "1st level")).toBeVisible();
  const check = async (label: string) => {
    const wrong = await page.evaluate(() => {
      const shown = (element: Element) => {
        const box = element.getBoundingClientRect();
        return box.width > 0 && box.height > 0 && getComputedStyle(element).visibility !== "hidden";
      };
      const open = document.querySelector("dialog[open]");
      const scope = open ?? document.querySelector(".cast-view")!;
      const small = [...scope.querySelectorAll("button, select, a.tool-row, summary")]
        .filter((control) => shown(control) && !control.closest("[aria-hidden=true], p, .rich"))
        .filter((control) => (control.closest("label") ?? control).getBoundingClientRect().height < 43.5)
        .map((control) => `${control.className} ${control.textContent}`);
      const wide = document.documentElement.scrollWidth > innerWidth ? [`page ${document.documentElement.scrollWidth}`] : [];
      const cut = [...scope.querySelectorAll(".cast-act, .cast-cell, .tool-row-name")]
        .filter((element) => shown(element) && element.scrollWidth > element.clientWidth + 1)
        .map((element) => `cut ${element.textContent}`);
      return [...small, ...wide, ...cut];
    });
    expect.soft(wrong, label).toEqual([]);
  };
  for (const [width, height, size] of [[390, 844, ""], [320, 700, ""], [320, 700, "200%"], [844, 390, ""], [1280, 800, ""], [1280, 800, "200%"]] as const) {
    await page.setViewportSize({ width, height });
    await page.evaluate((size) => { document.documentElement.style.fontSize = size; }, size);
    await check(`${width} ${size}`);
    await press(level(page, "1st level"), "Change Mirel, 1st level");
    await check(`${width} ${size} level`);
    await press(page.getByRole("dialog"), /^Slot 3/);
    await expect(page.locator(".cast-pick").first()).toBeVisible();
    await check(`${width} ${size} picker`);
    await press(page.getByRole("dialog"), "Done");
    await press(page.getByRole("dialog"), "Done");
    await expect(page.getByRole("dialog")).toBeHidden();
  }
});

test("the worksheet stays through an update of the library", async ({ page, context, server }) => {
  test.setTimeout(300_000);
  await openWith(page, RECORD_1_1);
  await expect(level(page, "1st level").getByRole("button", { name: "Restore Bless" })).toBeVisible();
  const replacement = buildUpdatedLibrary("SPELLCASTING-UPDATE");
  try {
    await server.overlay(replacement.dir);
    await context.setOffline(false);
    await page.goto("#/settings/about");
    await press(page, "Check now");
    await press(page, "Download library update");
    await expect.poll(async () => (await activeLibrary(page))?.content_version, { timeout: 120_000 }).toBe(replacement.version);
    await context.setOffline(true);
    await page.goto(tool);
    await expect(level(page, "1st level").getByRole("button", { name: "Restore Bless" })).toBeVisible();
    await expect(rowOf(level(page, "1st level"), "Sanctuary")).toContainText("Touch");
    expect(await saved(page)).toBe(RECORD_1_1);
  } finally {
    replacement.cleanup();
  }
});
