import type { Locator, Request } from "@playwright/test";
import { installedTest as test, expect, type Page } from "./fixtures";
import { installLibrary, storedMeta, waitControlled, writeMeta } from "./helpers";

const encounter = "#/quick/encounter";
const button = (area: Page | Locator, name: string | RegExp) =>
  area.getByRole("button", { name, exact: typeof name === "string" });
/** The sheet on top. */
const sheet = (page: Page) => page.locator(".tool-sheet:not([hidden])");
const result = (page: Page) => page.locator(".encounter-line");
const names = (page: Page) => page.locator(".encounter-creatures .encounter-name > span");
const notes = (page: Page) => page.locator(".encounter-creatures .encounter-name > small");
const number = (area: Page | Locator, name: string) => area.getByRole("spinbutton", { name, exact: true });
const toast = (page: Page) => page.locator(".encounter-view > .tool-toast");
const goal = (page: Page, name: string) =>
  page.getByRole("group", { name: "Goal" }).getByRole("button", { name: new RegExp(`^${name} `) });
const top = async (locator: Locator) => (await locator.boundingBox())!.y;

async function expectResult(page: Page, ...parts: string[]) {
  await expect(result(page).locator("b, span")).toHaveText(parts);
}

/** Opens the sheet that adds creatures and finds one. */
async function find(page: Page, name: string) {
  const field = sheet(page).getByRole("searchbox", { name: "Find a creature" });
  if (!(await field.isVisible())) await button(page, "Add a creature").click();
  await field.fill(name);
  await expect(sheet(page).getByRole("status").first()).toHaveText(/^\d.* creatures?$/);
}

const add = (page: Page, name: string) => button(sheet(page), `${name}: one more`).click();
const done = (page: Page) => button(sheet(page), "Done").click();

test.beforeEach(async ({ page, context }) => {
  await page.setViewportSize({ width: 390, height: 844 });
  await installLibrary(page);
  await waitControlled(page);
  await context.setOffline(true);
  await page.goto("#/quick");
  await page.getByRole("link", { name: "Encounter", exact: true }).click();
  await expect(page).toHaveURL(/#\/quick\/encounter$/);
  await expect(page.getByRole("heading", { name: "Encounter", level: 1 })).toBeVisible();
});

test("The printed example is a challenging encounter of CR 10, with its sum, and it is saved", async ({ page }) => {
  const requests: string[] = [];
  page.on("request", (request: Request) => {
    if (!request.url().startsWith("data:")) requests.push(request.url());
  });
  await expectResult(page, "—", "CR —", "0 XP", "");
  await number(page, "Characters").fill("6");
  await number(page, "Level").fill("8");
  await expect(goal(page, "Challenging")).toHaveText("Challenging 9,600");
  await goal(page, "Challenging").click();
  await expect(goal(page, "Challenging")).toHaveAttribute("aria-pressed", "true");
  await expectResult(page, "—", "CR —", "0 XP", "9,600 to Challenging");

  await find(page, "Stone Giant");
  const plus = button(sheet(page), "Stone Giant: one more");
  const before = [await top(plus), await top(sheet(page).getByRole("searchbox"))];
  await plus.click();
  await expect(number(sheet(page), "Stone Giant")).toHaveValue("1");
  expect([await top(plus), await top(sheet(page).getByRole("searchbox"))]).toEqual(before);
  await find(page, "Gargoyle");
  // The name adds one too.
  await sheet(page).locator(".encounter-add").filter({ hasText: /^GargoyleCR 4 / }).click();
  for (let more = 0; more < 3; more += 1) await add(page, "Gargoyle");
  await expect(sheet(page).locator(".encounter-foot")).toHaveText("Challenging · CR 109,600 XP · Exactly Challenging");
  await done(page);

  await expect(names(page)).toHaveText(["Stone Giant", "Gargoyle"]);
  await expect(notes(page)).toHaveText(["CR 8 · 4,800 XP", "CR 4 · 4 × 1,200 XP"]);
  await expectResult(page, "Challenging", "CR 10", "9,600 XP · 1,600 each", "Exactly Challenging");
  await expect(page.locator("#encounter-announcement"))
    .toHaveText("Challenging, CR 10. 9,600 XP, 1,600 each. Exactly Challenging.");
  // A second press takes the goal back.
  await goal(page, "Challenging").click();
  await expectResult(page, "Challenging", "CR 10", "9,600 XP · 1,600 each", "3,200 to Hard");
  await expect(page.getByRole("button", { name: /^Party/ })).toHaveText("Party6 at level 8APL 9");

  await result(page).click();
  await expect(sheet(page).locator(".encounter-sum .tool-row")).toHaveText([
    "Stone Giant1 × 4,800", "Gargoyle4 × 1,200", "Total9,600 XP",
    "Average level8", "Six or more characters+1", "APL9",
    "CR 109,600 to 12,799 XP", "ChallengingAPL +1", "6 characters1,600 XP each",
  ]);
  await sheet(page).getByRole("link", { name: "Rule: designing encounters" }).click();
  await expect(page.getByRole("heading", { name: "Designing Encounters", level: 1 })).toBeVisible();
  await page.goBack();
  await expect(sheet(page).locator(".encounter-sum")).toBeVisible();
  await done(page);

  await expect.poll(async () => JSON.parse((await storedMeta(page, "tool:encounter_builder")) ?? "{}").encounters?.[0].creatures.length)
    .toBe(2);
  await page.reload();
  await expect(names(page)).toHaveText(["Stone Giant", "Gargoyle"]);
  await expectResult(page, "Challenging", "CR 10", "9,600 XP · 1,600 each", "3,200 to Hard");
  await page.getByRole("link", { name: "Tools", exact: true }).first().click();
  await expect(page.locator(".tools-page").getByRole("link", { name: /^Encounter/ })).toHaveText("EncounterCR 10");
  const origin = new URL(page.url()).origin;
  expect(requests.filter((url) => !url.startsWith(origin))).toEqual([]);
});

test("A creature without a CR asks for one, and a stat set brings its own", async ({ page }) => {
  await find(page, "Commander's Warhorse");
  await expect(sheet(page).locator(".encounter-add small")).toHaveText("No CR");
  await add(page, "Commander's Warhorse");
  await expect(sheet(page).locator(".encounter-foot")).toHaveText("—0 XP");
  await done(page);
  await expect(notes(page)).toHaveText(["Not counted: choose a CR"]);
  await expectResult(page, "—", "CR —", "0 XP · 1 not counted", "");
  await names(page).first().click();
  const cr = sheet(page).getByRole("combobox", { name: "CR" });
  await expect(cr).toHaveValue("");
  await button(sheet(page), "CR: one more").click();
  await expect(cr.locator("option:checked")).toHaveText("1");
  await cr.selectOption({ label: "1/2" });
  await done(page);
  await expect(notes(page)).toHaveText(["CR 1/2 · 200 XP"]);
  await expectResult(page, "Easy", "CR 1/2", "200 XP · 50 each", "200 to Average");

  // The words of a name count in any order.
  await find(page, "air elemental");
  await expect(button(sheet(page), "Elemental, Air, Large: one more")).toBeVisible();
  await find(page, "Aether Elemental");
  await sheet(page).getByRole("button", { name: /^Aether ElementalCR 1 to 11|^Aether Elemental CR 1 to 11/ }).click();
  await expect(sheet(page).locator(".encounter-add")).toHaveCount(6);
  await add(page, "Large Aether Elemental");
  await done(page);
  await done(page);
  await expect(names(page)).toHaveText(["Large Aether Elemental", "Commander's Warhorse"]);
  await names(page).first().click();
  await sheet(page).getByRole("button", { name: /^Stat set/ }).click();
  await expect(sheet(page).getByRole("radio", { name: /^Large Aether Elemental/ })).toBeChecked();
  await sheet(page).getByRole("radio", { name: /^Huge Aether Elemental/ }).check();
  await done(page);
  await expect(cr.locator("option:checked")).toHaveText("7");
  await button(sheet(page), "CR: one more").click();
  await expect(cr).toHaveAccessibleDescription("Printed: 7");
  await sheet(page).getByRole("link", { name: "Open the page" }).click();
  await expect(page.getByRole("heading", { name: "Aether Elemental", level: 1 })).toBeVisible();
  await page.goBack();
  await expect(cr.locator("option:checked")).toHaveText("8");
  await done(page);
  await expect(notes(page)).toHaveText(["CR 8 · 4,800 XP", "CR 1/2 · 200 XP"]);
});

test("Add by CR keeps its input after Back, and what goes comes back with Undo", async ({ page }) => {
  await button(page, "Add by CR").click();
  const name = sheet(page).getByRole("textbox", { name: "Name" });
  await expect(name).toBeFocused();
  await name.fill("Falling stairs");
  await sheet(page).getByRole("combobox", { name: "CR" }).selectOption({ label: "3" });
  await page.goBack();
  await expect(page.getByRole("dialog")).toBeHidden();
  await expect(toast(page)).toContainText("Falling stairs not added");
  await button(toast(page), "Continue").click();
  await expect(name).toHaveValue("Falling stairs");
  await button(sheet(page), "Cancel").click();
  await expect(toast(page)).toContainText("Falling stairs discarded.");
  await button(toast(page), "Undo").click();
  await expect(name).toHaveValue("Falling stairs");
  await button(sheet(page), "Add").click();
  await expect(page.getByRole("dialog")).toBeHidden();
  await expect(names(page)).toHaveText(["Falling stairs"]);

  // The highest CR stands first, and a row without a name has its CR.
  await button(page, "Add by CR").click();
  await expect(name).toHaveValue("");
  await sheet(page).getByRole("combobox", { name: "CR" }).selectOption({ label: "5" });
  await number(sheet(page), "Number").fill("2");
  await name.press("Enter");
  await expect(names(page)).toHaveText(["CR 5", "Falling stairs"]);
  await expect(notes(page).first()).toHaveText("2 × 1,600 XP");
  await expectResult(page, "Beyond epic", "CR 7", "4,000 XP · 1,000 each", "");

  await button(page, "CR 5: one less").click();
  await expect(number(page, "CR 5")).toHaveValue("1");
  await button(page, "CR 5: one less").click();
  await expect(names(page)).toHaveText(["Falling stairs"]);
  await expect(toast(page)).toContainText("Removed CR 5");
  await expect(toast(page)).toBeInViewport({ ratio: 1 });
  await expect.poll(() => page.evaluate(() => document.activeElement?.closest(".tool-rows") !== null)).toBe(true);
  await button(toast(page), "Undo").click();
  await expect(names(page)).toHaveText(["CR 5", "Falling stairs"]);

  // The rows of a first visit do not come back while the reader is here, so nothing moves.
  await names(page).filter({ hasText: "Falling stairs" }).click();
  await button(sheet(page), "Remove").click();
  const party = page.getByRole("button", { name: /^Party/ });
  const before = await top(party);
  await button(page, "CR 5: one less").click();
  await expect(names(page)).toHaveCount(0);
  expect(await top(party)).toBe(before);
  await expect(number(page, "Characters")).toBeHidden();
});

test("A party with mixed levels, small and large text, and a record that cannot be read", async ({ page }) => {
  await number(page, "Level").fill("5");
  await button(page, "Mixed levels").click();
  await button(sheet(page), "Another level").click();
  await button(sheet(page), "Level 4").click();
  await number(sheet(page), "Level 4").fill("2");
  await expect(sheet(page).locator(".tool-sheet-result")).toHaveText("APL 6");
  await button(sheet(page), "Everybody one level up").click();
  await expect(number(sheet(page), "Level 6")).toHaveValue("4");
  await expect(number(sheet(page), "Level 5")).toHaveValue("2");
  // A level without characters goes when the sheet closes.
  await button(sheet(page), "Level 5: one less").click();
  await button(sheet(page), "Level 5: one less").click();
  await expect(number(sheet(page), "Level 5")).toHaveValue("0");
  await done(page);
  await expect(page.getByRole("button", { name: /^Party/ })).toHaveText("Party4 at level 6APL 6");

  await find(page, "Festering Ulunat");
  await sheet(page).locator(".encounter-add").first().click();
  for (const name of ["Ogre", "Gargoyle", "Stone Giant", "Spectre", "Ghoul", "Troll"]) {
    await find(page, name);
    await add(page, name);
  }
  await done(page);
  await page.setViewportSize({ width: 390, height: 600 });
  await page.evaluate(() => window.scrollTo(0, document.documentElement.scrollHeight));
  await expect.poll(() => page.evaluate(() => scrollY)).toBeGreaterThan(50);
  await expect(result(page)).toBeInViewport({ ratio: 1 });
  const covered = await result(page).evaluate((el) => {
    const box = el.getBoundingClientRect();
    return !el.contains(document.elementFromPoint(box.x + 9, box.y + box.height / 2));
  });
  expect(covered).toBe(false);
  // The longest budgets there are: seven characters of level 20.
  await page.getByRole("button", { name: /^Party/ }).click();
  await button(sheet(page), "Another level").click();
  await button(sheet(page), "Level 20").click();
  await number(sheet(page), "Level 20").fill("7");
  await number(sheet(page), "Level 6").fill("0");
  await done(page);
  await expect(goal(page, "Epic")).toHaveText("Epic 1,228,800");
  await goal(page, "Epic").click();
  await expect(result(page).locator("span").last()).toHaveText(/ over Epic$/);
  const sizes = [[320, 700, ""], [320, 700, "200%"], [390, 844, ""], [844, 390, ""], [1280, 800, ""]] as const;
  for (const [width, height, size] of sizes) {
    await page.setViewportSize({ width, height });
    await page.evaluate((size) => { document.documentElement.style.fontSize = size; }, size);
    await expect.poll(() => page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(width);
    const cut = await page.locator(".encounter-view :is(button, b, span, small)").evaluateAll((all) =>
      all.filter((el) => (el as HTMLElement).offsetWidth > 1 && el.scrollWidth > el.clientWidth + 1 && el.clientWidth > 0)
        .map((el) => el.textContent));
    expect(cut, `${width} px ${size}`).toEqual([]);
    const beyond = await page.locator(".encounter-budgets").evaluate((all) =>
      Math.max(...[...all.children].map((one) => one.getBoundingClientRect().right)) - all.getBoundingClientRect().right);
    expect(beyond, `budgets at ${width} px ${size}`).toBeLessThanOrEqual(0.5);
    if (size === "") {
      const [word, cr] = [result(page).locator("b").first(), result(page).locator("b").last()];
      expect(Math.abs((await top(word)) - (await top(cr))), `headline at ${width} px`).toBeLessThan(5);
      const [xp, toward] = [result(page).locator("span").first(), result(page).locator("span").last()];
      expect(await top(xp), `numbers at ${width} px`).toBe(await top(toward));
    }
  }
  await page.evaluate(() => { document.documentElement.style.fontSize = ""; });

  await writeMeta(page, "tool:encounter_builder", '{"version":2}');
  await page.reload();
  await expect(page.getByRole("heading", { name: "Your saved encounters can't be read" })).toBeVisible();
  await expect(result(page)).toHaveCount(0);
  expect(await storedMeta(page, "tool:encounter_builder")).toBe('{"version":2}');
  await button(page, "Delete saved encounters").click();
  await button(sheet(page), "Delete").click();
  await expectResult(page, "—", "CR —", "0 XP", "");
  await expect.poll(async () => JSON.parse(await storedMeta(page, "tool:encounter_builder")).version).toBe(1);
});
