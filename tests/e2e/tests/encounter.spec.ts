import type { Locator, Request } from "@playwright/test";
import { installedTest as test, expect, type Page } from "./fixtures";
import { withFailureTimeline } from "./failure-timeline";
import { corpusEntry, inlineText, installLibrary, storedMeta, waitControlled, writeMeta } from "./helpers";

const encounter = "#/quick/encounter";
const button = (area: Page | Locator, name: string | RegExp) =>
  area.getByRole("button", { name, exact: typeof name === "string" });
/** The sheet on top. */
const sheet = (page: Page) => page.locator(".tool-sheet:not([hidden])");
const result = (page: Page) => page.locator(".encounter-line");
const names = (page: Page) => page.locator(".encounter-creatures .encounter-name > span");
const notes = (page: Page) => page.locator(".encounter-creatures .encounter-name > small:nth-child(2)");
const number = (area: Page | Locator, name: string) => area.getByRole("spinbutton", { name, exact: true });
const toast = (page: Page) => page.locator(".encounter-view > .tool-toast");
const goal = (page: Page, name: string) =>
  page.getByRole("group", { name: "Goal" }).getByRole("button", { name: new RegExp(`^${name} `) });
const top = async (locator: Locator) => (await locator.boundingBox())!.y;

async function expectResult(page: Page, ...parts: string[]) {
  await expect(result(page).locator("b, span")).toHaveText(parts);
}

/** The creature list that adds to the encounter. */
const list = (page: Page) => page.locator(".encounter-list");
const listCount = (page: Page) => list(page).locator(".list-count");
const found = (page: Page, name: string) => list(page).locator(".encounter-found").filter({ has: number(page, name) });

async function openList(page: Page) {
  await button(page, "Add a creature").click();
  await expect(page.getByRole("heading", { name: "Add creatures", level: 1 })).toBeVisible();
  await expect(listCount(page)).toHaveText(/creatures/);
}

/** Finds a creature in the list that adds, and opens the list first. */
async function find(page: Page, name: string) {
  if (!(await list(page).isVisible())) await openList(page);
  await list(page).getByRole("searchbox", { name: "Find by name" }).fill(name);
  await expect(page).toHaveURL(new RegExp(`name=${encodeURIComponent(name.split(" ")[0]).replace(/'/g, "(%27|')")}`));
  await expect(listCount(page)).toHaveText(/^\d.* of .* creatures/);
}

const add = (page: Page, name: string) => button(page, `${name}: one more`).click();

/** Goes back from the list to the encounter. */
async function added(page: Page) {
  await button(page, "Done").click();
  await expect(page).toHaveURL(/#\/quick\/encounter$/);
  await expect(result(page)).toBeVisible();
}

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

/** Sets the order of the creature list: a select on a wide screen, chips in the sheet on a phone. */
async function sortBy(page: Page, order: string) {
  const select = list(page).getByRole("combobox", { name: "Sort" });
  const filter = list(page).getByRole("button", { name: /^More filters/ });
  await expect(select.or(filter).first()).toBeVisible();
  if (await select.isVisible()) return void (await select.selectOption({ label: order }));
  await filter.click();
  const filters = page.locator("dialog[open]").last();
  await filters.getByRole("group", { name: "Order" }).getByRole("button", { name: order, exact: true }).click();
  await filters.getByRole("button", { name: /^Show [\d,]+ creatures?$/ }).click();
}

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

  // The goal opens the list at the creatures that it has room for, the strongest first.
  await openList(page);
  await expect(list(page).getByRole("button", { name: "CR, party XP: Up to 10" })).toBeVisible();
  await expect(list(page).locator(".letter-head").first()).toHaveText(/^CR 10 9,600 XP · fits 1×$/);
  await expect(page).toHaveURL(/sort=cr-desc/);
  await find(page, "Stone Giant");
  const plus = button(page, "Stone Giant: one more");
  const before = await top(plus);
  await plus.click();
  await expect(number(page, "Stone Giant")).toHaveValue("1");
  expect(await top(plus)).toBe(before);
  await expect(list(page).locator(".letter-head", { hasText: /^CR 8 / })).toHaveText("CR 8 4,800 XP · fits 1×");
  await find(page, "Gargoyle");
  for (let more = 0; more < 4; more += 1) await add(page, "Gargoyle");
  await expect(list(page).locator(".encounter-foot")).toHaveText("Challenging · CR 109,600 XP · Exactly Challenging");
  await expect(page.locator("#encounter-announcement"))
    .toHaveText("Challenging, CR 10. 9,600 XP, 1,600 each. Exactly Challenging.");
  await expect(list(page).locator(".letter-head", { hasText: /^CR 4 / })).toHaveText("CR 4 1,200 XP · 1,200 over");
  // The name leads to the page, and Back to the list as it was.
  await list(page).getByRole("link", { name: /^Gargoyle$/ }).click();
  await expect(page.getByRole("heading", { name: "Gargoyle", level: 1 })).toBeVisible();
  await page.goBack();
  await expect(number(page, "Gargoyle")).toHaveValue("4");
  // `Done` leaves every choice of the list behind it.
  await sortBy(page, "Name");
  await expect(found(page, "Gargoyle").locator("small")).toHaveText("CR 4 · 1,200 XP");
  await added(page);

  await expect(names(page)).toHaveText(["Stone Giant", "Gargoyle"]);
  await expect(notes(page)).toHaveText(["CR 8 · 4,800 XP", "CR 4 · 4 × 1,200 XP"]);
  await expectResult(page, "Challenging", "CR 10", "9,600 XP · 1,600 each", "Exactly Challenging");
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
  await expect(found(page, "Commander's Warhorse").locator("small")).toHaveText("No CR");
  await add(page, "Commander's Warhorse");
  await expect(list(page).locator(".encounter-foot")).toHaveText("—0 XP");
  await added(page);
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
  await expect(button(page, "Elemental, Air, Large: one more")).toBeVisible();
  await find(page, "Aether Elemental");
  const sets = list(page).locator("details").filter({ hasText: "Aether Elemental" });
  await expect(sets.locator("summary small")).toHaveText("CR 1 to 11 · 6 stat sets");
  await sets.locator("summary").click();
  await expect(sets.locator(".encounter-found")).toHaveCount(6);
  await add(page, "Large Aether Elemental");
  await expect(sets.locator("summary .tool-row-value")).toHaveText("1");
  await sets.getByRole("link", { name: "Open the page" }).click();
  await expect(page.getByRole("heading", { name: "Aether Elemental", level: 1 })).toBeVisible();
  await page.goBack();
  await expect(number(page, "Large Aether Elemental")).toHaveValue("1");
  await added(page);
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

test("Another level returns focus to its button unless the reader already focused the new count", async ({ page }) => {
  await button(page, "Mixed levels").click();
  const another = button(sheet(page), "Another level");
  await another.click();
  await button(sheet(page), "Level 3").click();
  await expect(another).toBeFocused();

  await another.click();
  // Take focus as soon as the new row appears, before the frame that restores the opener.
  await page.evaluate(() => {
    const rows = new MutationObserver(() => {
      const count = document.querySelector<HTMLInputElement>('.tool-sheet:not([hidden]) input[aria-label="Level 4"]');
      if (!count) return;
      rows.disconnect();
      count.focus();
    });
    rows.observe(document.body, { subtree: true, childList: true, attributeFilter: ["hidden"] });
  });
  await button(sheet(page), "Level 4").click();
  await page.evaluate(() => new Promise<void>((done) => requestAnimationFrame(() => done())));
  await expect(number(sheet(page), "Level 4")).toBeFocused();
});

test("A party with mixed levels, small and large text, and a record that cannot be read", async ({ page }) => {
  await withFailureTimeline(page, "mixed-party", async () => {
    await number(page, "Level").fill("5");
    await button(page, "Mixed levels").click();
    await button(sheet(page), "Another level").click();
    await button(sheet(page), "Level 4").click();
    await number(sheet(page), "Level 4").fill("2");
    await expect(sheet(page).locator(".tool-sheet-result")).toHaveText("APL 6");
  });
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
  await list(page).getByRole("button", { name: /: one more$/ }).first().click();
  for (const name of ["Ogre", "Gargoyle", "Stone Giant", "Spectre", "Ghoul"]) {
    await find(page, name);
    await add(page, name);
  }
  await added(page);
  await page.setViewportSize({ width: 390, height: 600 });
  await page.evaluate(() => window.scrollTo(0, document.documentElement.scrollHeight));
  await expect.poll(() => page.evaluate(() => scrollY)).toBeGreaterThan(50);
  await expect(result(page)).toBeInViewport({ ratio: 1 });
  const covered = await result(page).evaluate((el) => {
    const box = el.getBoundingClientRect();
    return !el.contains(document.elementFromPoint(box.x + 9, box.y + box.height / 2));
  });
  expect(covered).toBe(false);
  // The list returns the reader to the place that they left, also after a choice in it.
  await button(page, "Add a creature").evaluate((el) => el.scrollIntoView({ block: "center" }));
  const place = await page.evaluate(() => scrollY);
  expect(place).toBeGreaterThan(50);
  await openList(page);
  await button(list(page), "Type: Any").click();
  await sheet(page).getByRole("checkbox", { name: /^Type Undead,/ }).check();
  await applyChoices(page);
  await expect(listCount(page)).toHaveText(/^\d+ of /);
  await sortBy(page, "Lowest CR");
  await expect(page).toHaveURL(/sort=cr/);
  await added(page);
  await expect.poll(() => page.evaluate(() => scrollY)).toBe(place);
  await expect(button(page, "Add a creature")).toBeFocused();
  await find(page, "Troll");
  await add(page, "Troll");
  await added(page);
  await expect(names(page).filter({ hasText: /^Troll$/ })).toHaveCount(1);
  // The longest budgets there are: seven characters of level 20.
  await withFailureTimeline(page, "mixed-party", async () => {
    await page.getByRole("button", { name: /^Party/ }).click();
    await button(sheet(page), "Another level").click();
    await button(sheet(page), "Level 20").click();
    await number(sheet(page), "Level 20").fill("7");
    await number(sheet(page), "Level 6").fill("0");
    await done(page);
    await expect(goal(page, "Epic")).toHaveText("Epic 1,228,800");
  });
  await goal(page, "Epic").click();
  await expect(result(page).locator("span").last()).toHaveText(/ over Epic$/);
  await button(page, /^Saved encounters/).click();
  await sheet(page).getByRole("textbox", { name: "Name" }).fill("The door of the crypt below the old cathedral");
  await done(page);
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
      // One reading for both: the line moves as a whole when the bars return after the large text.
      const tops = (part: "b" | "span") => result(page).evaluate((line, part) => {
        const all = [...line.querySelectorAll(part)].map((el) => el.getBoundingClientRect().top);
        return [all[0], all[all.length - 1]];
      }, part);
      const [word, cr] = await tops("b");
      expect(Math.abs(word - cr), `headline at ${width} px`).toBeLessThan(5);
      const [xp, toward] = await tops("span");
      expect(xp, `numbers at ${width} px`).toBe(toward);
    }
  }
  // The list with its last line, small and with large text.
  await page.evaluate(() => { document.documentElement.style.fontSize = ""; });
  await find(page, "ulunat");
  for (const [width, height, size] of sizes) {
    await page.setViewportSize({ width, height });
    await page.evaluate((size) => { document.documentElement.style.fontSize = size; }, size);
    await expect.poll(() => page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(width);
    await expect(button(page, "Done")).toBeInViewport({ ratio: 1 });
    const small = await list(page).locator(".encounter-found :is(a, button), .encounter-adds button").evaluateAll((all) =>
      all.map((el) => el.getBoundingClientRect()).filter((box) => box.height < 44 || box.width < 44).length);
    expect(small, `controls at ${width} px ${size}`).toBe(0);
  }
  await page.evaluate(() => { document.documentElement.style.fontSize = ""; });
  await added(page);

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

test("Several encounters have names, copies and a text, and a removed one comes back", async ({ page }) => {
  await page.evaluate(() => Object.defineProperty(navigator, "clipboard", {
    configurable: true, value: { writeText: async (text: string) => { document.body.dataset.copy = text; } },
  }));
  // A first visit has nothing to leave.
  await expect(button(page, "New")).toHaveCount(0);
  await expect(button(page, /^Saved encounters/)).toBeHidden();
  await number(page, "Characters").fill("5");
  await number(page, "Level").fill("7");
  await find(page, "Spectre");
  await add(page, "Spectre");
  await find(page, "Ghoul");
  await number(page, "Ghoul").fill("4");
  await added(page);

  await button(page, "Copy as text").click();
  await expect(button(page, /^Copy as text/)).toContainText("Copied");
  expect(await page.evaluate(() => document.body.dataset.copy)).toBe([
    "Challenging, CR 8, 4,800 XP (960 each)", "5 at level 7, APL 7", "1 × Spectre, CR 7, 3,200 XP", "4 × Ghoul, CR 1, 1,600 XP",
  ].join("\n"));
  await button(page, "Ghoul: one more").click();
  await expect(button(page, /^Copy as text/)).not.toContainText("Copied");
  await button(page, "Ghoul: one less").click();

  const saved = button(page, /^Saved encounters/);
  const rows = sheet(page).locator(".tool-pick .tool-row-name");
  await saved.click();
  await expect(rows).toHaveText(["Spectre, 4 × GhoulCR 8 · 4,800 XP"]);
  await sheet(page).getByRole("textbox", { name: "Name" }).fill("Crypt door");
  await expect(rows).toHaveText(["Crypt doorCR 8 · 4,800 XP"]);
  await button(sheet(page), "Duplicate Crypt door").click();
  await expect(rows).toHaveText(["Crypt doorCR 8 · 4,800 XP", "Crypt door copyCR 8 · 4,800 XP"]);
  await expect(sheet(page).getByRole("radio", { name: /^Crypt door copy/ })).toBeChecked();
  await done(page);
  await expect(page.getByRole("heading", { name: "Crypt door copy", level: 2 })).toBeVisible();
  await button(page, "Spectre: one less").click();
  await expect(names(page)).toHaveText(["Ghoul"]);

  // A new one starts with the party, whose two numbers stand on the page again.
  await button(page, "New").click();
  await expect(names(page)).toHaveCount(0);
  await expect(number(page, "Characters")).toHaveValue("5");
  await expect(number(page, "Level")).toHaveValue("7");
  await expect(toast(page)).toContainText("New encounter");
  await button(page, "Add by CR").click();
  await sheet(page).getByRole("combobox", { name: "CR" }).selectOption({ label: "9" });
  await button(sheet(page), "Add").click();
  await expect(saved).toHaveText("Saved encounters3");

  // The first one is as it was.
  await saved.click();
  await sheet(page).getByRole("radio", { name: /^Crypt door CR 8|^Crypt doorCR 8/ }).check();
  await done(page);
  await expect(names(page)).toHaveText(["Spectre", "Ghoul"]);
  await saved.click();
  await button(sheet(page), "Remove Crypt door").click();
  await expect(rows).toHaveText(["Crypt door copyCR 5 · 1,600 XP", "CR 9CR 9 · 6,400 XP"]);
  const undo = sheet(page).locator(".tool-toast");
  await expect(undo).toContainText("Removed Crypt door");
  await button(undo, "Undo").click();
  await expect(rows).toHaveCount(3);
  await done(page);
  await expect(names(page)).toHaveText(["Spectre", "Ghoul"]);

  const stored = async () => JSON.parse((await storedMeta(page, "tool:encounter_builder")) ?? "{}").encounters
    ?.map((one: { name: string; creatures: unknown[] }) => [one.name, one.creatures.length]);
  await expect.poll(stored).toEqual([["Crypt door", 2], ["Crypt door copy", 1], ["", 1]]);
  await page.reload();
  await expect(page.getByRole("heading", { name: "Crypt door", level: 2 })).toBeVisible();
  await expect(saved).toHaveText("Saved encounters3");

  // With large text the names keep the room of a word.
  await page.setViewportSize({ width: 320, height: 700 });
  await page.evaluate(() => { document.documentElement.style.fontSize = "200%"; });
  await saved.click();
  await expect(rows).toHaveCount(3);
  const narrow = await rows.evaluateAll((all) => Math.min(...all.map((name) => name.getBoundingClientRect().width)));
  expect(narrow).toBeGreaterThan(100);
  await done(page);
  await page.evaluate(() => { document.documentElement.style.fontSize = ""; });

  // Without a clipboard the text stands there to copy by hand.
  await page.evaluate(() => Object.defineProperty(navigator, "clipboard", { configurable: true, value: undefined }));
  await button(page, "Copy as text").click();
  await expect(page.getByLabel("Encounter to copy")).toContainText("Crypt door");
});

test("A creature that is gone or whose book is off says so and still counts", async ({ page }) => {
  const creature = (id: number, entry: string, name: string, cr: string) =>
    ({ id, entry, name, set: null, printed: cr, cr, number: 1 });
  // Written by 1.4.0, which had one encounter.
  await writeMeta(page, "tool:encounter_builder", JSON.stringify({
    version: 1, last_id: 4, open: 1,
    encounters: [{
      id: 1, name: "", party: [{ level: 7, characters: 5 }], goal: null,
      creatures: [
        creature(2, "ref/monster/bodak", "Bodak", "8"),
        creature(3, "ref/monster/no-such-bone-priest", "Bone Priest", "4"),
        creature(4, "ref/monster/ghoul", "Ghoul", "1"),
      ],
    }],
  }));
  await writeMeta(page, "disabled_books", ["bestiary-2", "undead-revisited"]);
  await page.reload();
  const marks = page.locator(".encounter-creatures .encounter-name > small:last-child");
  await expect(marks).toHaveText(["Bestiary 2 is turned off", "Not in the library", ""]);
  await expect(notes(page).first()).toHaveText("CR 8 · 4,800 XP");
  await expectResult(page, "Hard", "CR 9", "6,400 XP · 1,280 each", "3,200 to Epic");
  await names(page).nth(1).click();
  await expect(sheet(page).getByRole("link", { name: /Open the page/ })).toHaveCount(0);
  await expect(sheet(page).locator(".tool-row-off")).toHaveText("Open the pageNot in the library");
  await done(page);
  await names(page).first().click();
  await expect(sheet(page).getByRole("link", { name: /Open the page/ })).toContainText("Bestiary 2 is turned off");
  await sheet(page).getByRole("link", { name: /Open the page/ }).click();
  await expect(page.getByRole("heading", { name: "Bodak", level: 1 })).toBeVisible();
});

async function applyChoices(page: Page) {
  await button(sheet(page), /^Show [\d,]+ creatures?$/).click();
  await expect(sheet(page)).toHaveCount(0);
}

function environment(name: string) {
  const creature = corpusEntry("creature", name);
  const row = creature.body.filter((block) => block.t === "stat_block")
    .flatMap((block) => block.rows).find((row) => row.label === "Environment");
  return row && inlineText(row.value);
}

async function coldForest(page: Page) {
  await button(page, "Terrain: Any").click();
  await button(sheet(page), "Cold").click();
  await sheet(page).getByRole("checkbox", { name: /^Terrain Forest,/ }).check();
  await expect(sheet(page).getByRole("switch", { name: "Broad habitats" })).not.toBeChecked();
  await expect(sheet(page).getByRole("switch", { name: "Unknown habitats" })).not.toBeChecked();
  await applyChoices(page);
  await expect(button(page, "Terrain: Cold forest")).toBeVisible();
}

test("Cold forest wolves, party XP, Back and Reset filters work together offline", async ({ page }) => {
  const wolf = environment("Wolf");
  expect(wolf).toBe("cold or temperate forests");
  expect(environment("Dire Wolf")).toBe(wolf);
  expect(environment("Yeti")).toBe("cold mountains");
  await number(page, "Level").fill("3");
  await goal(page, "Average").click();
  await find(page, "wolf");
  await expect(button(page, "CR, party XP: Up to 3")).toBeVisible();
  await coldForest(page);
  await button(page, "Type: Any").click();
  const typeQuery = sheet(page).getByRole("searchbox", { name: "Find a type" });
  for (const kind of ["Animal", "Magical Beast"]) {
    await typeQuery.fill(kind.toLowerCase());
    await expect(sheet(page).getByRole("checkbox")).toHaveCount(1);
    await sheet(page).getByRole("checkbox", { name: new RegExp(`^Type ${kind},`) }).check();
  }
  await typeQuery.fill("");
  await expect(sheet(page).getByRole("checkbox", { checked: true })).toHaveCount(2);
  await applyChoices(page);
  await expect(button(page, "Type: 2 types")).toBeVisible();
  await expect(found(page, "Wolf")).toContainText(wolf);
  await expect(found(page, "Dire Wolf")).toContainText(wolf);
  await add(page, "Wolf");
  await expect(list(page).locator(".encounter-foot")).toContainText("400 XP · 400 to Average");
  await add(page, "Wolf");
  await expect(list(page).locator(".encounter-foot")).toContainText("800 XP · Exactly Average");
  await button(page, "Wolf: one less").click();
  await expect(number(page, "Wolf")).toHaveValue("1");
  await list(page).getByRole("link", { name: "Reset filters" }).click();
  await expect(button(page, "Terrain: Any")).toBeVisible();
  await expect(list(page).getByRole("searchbox", { name: "Find by name" })).toHaveValue("wolf");
  await page.goBack();
  await expect(button(page, "Terrain: Cold forest")).toBeVisible();
  await expect(number(page, "Wolf")).toHaveValue("1");
  await added(page);
  await expect(goal(page, "Average")).toHaveAttribute("aria-pressed", "true");
  await expect(button(page, /^Party/)).toHaveText("Party4 at level 3APL 3");
  await expect(notes(page)).toHaveText(["CR 1 · 400 XP"]);
  // Only 400 XP remain. Keep the habitat and name when lifting the initial CR limit.
  await find(page, "Dire Wolf");
  await coldForest(page);
  await expect(listCount(page)).toHaveText(/^0 of /);
  await expect(list(page)).toContainText("The CR limit comes from party XP.");
  await list(page).getByRole("link", { name: /^Any CR/ }).click();
  await expect(found(page, "Dire Wolf")).toContainText(wolf);
  await add(page, "Dire Wolf");
  await expect(list(page).locator(".encounter-foot")).toContainText("1,200 XP · 400 over Average");
  await added(page);
  await openList(page);
  await expect(button(page, "CR, party XP: No room")).toBeVisible();
  await expect(listCount(page)).toHaveText(/^0 of /);
  await expect(list(page)).toContainText("No creature fits the remaining XP");
});

test("Spending the last XP with CR open keeps the quantity controls in place", async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 1200 });
  await number(page, "Level").fill("1");
  await goal(page, "Average").click();
  await find(page, "Wolf");
  await button(list(page), "CR, party XP: Up to 1").click();
  const panel = list(page).locator("#creature-panel-cr");
  await expect(panel.getByRole("switch", { name: "Limit to party XP" })).toBeChecked();
  const plus = button(page, "Wolf: one more");
  const before = await top(plus);
  await plus.click();
  await expect(panel).toContainText("No creature fits the remaining XP.");
  await expect(number(page, "Wolf")).toHaveValue("1");
  expect(await top(plus)).toBe(before);
  await button(page, "Wolf: one less").click();
  await expect(panel.getByRole("switch", { name: "Limit to party XP" })).toBeChecked();
  expect(await top(plus)).toBe(before);
});

test("Printed alternatives, planes and missing environments stay distinct on desktop", async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 840 });
  const kyrana = environment("Kyrana");
  expect(kyrana).toBe("any underground or warm deserts");
  const azer = environment("Azer");
  expect(azer).toBe("any land (Plane of Fire)");
  expect(environment("Accomplished Angler")).toBeUndefined();
  await page.goto("#/browse/kind/creature?name=Kyrana");
  const main = page.locator("main");
  const terrain = button(main, /^Terrain:/);
  await terrain.click();
  const panel = main.locator("#creature-panel-terrain");
  const tick = (name: string) => panel.getByRole("checkbox", { name: new RegExp(`^Terrain ${name},`) });
  const row = main.locator(".kind-row");
  await button(panel, "Warm").click();
  const terrainQuery = panel.getByRole("searchbox", { name: "Find a terrain" });
  await terrainQuery.fill("ground");
  await tick("Underground").check();
  await expect(row).toHaveCount(0);
  await terrainQuery.fill("nowhere");
  await expect(panel).toContainText('No terrains match "nowhere".');
  await terrainQuery.fill("des");
  await expect(tick("Underground")).toHaveCount(0);
  await tick("Desert").check();
  await terrainQuery.fill("");
  await expect(tick("Underground")).toBeChecked();
  await expect(row).toContainText(kyrana);
  await page.goBack();
  await expect(row).toHaveCount(0);
  await panel.getByRole("switch", { name: "Broad habitats" }).check();
  await expect(row).toContainText(`${kyrana} · broad habitat`);
  await page.reload();
  await expect(row).toContainText(kyrana);
  const query = main.getByRole("searchbox", { name: "Find by name" });
  await query.fill("Accomplished Angler");
  await expect(row).toHaveCount(0);
  await main.getByRole("link", { name: /^Include unknown habitats/ }).click();
  await expect(row).toContainText("No environment in print");
  await query.fill("Azer");
  await terrain.click();
  await tick("Forest").check();
  await expect(row.filter({ has: page.getByText("Azer", { exact: true }) })).toHaveCount(0);
  await button(panel, "Clear").click();
  await terrain.click();
  await tick("Another plane").check();
  await expect(row.filter({ has: page.getByText("Azer", { exact: true }) })).toContainText(azer);
  await page.goto("#/browse/kind/creature?facet=terrain:forest&facet=climate:cold&name=Yeti");
  await expect(row).toHaveCount(0);
  await query.fill("Wolf");
  await expect(row.filter({ has: page.getByText("Wolf", { exact: true }) })).toContainText(environment("Wolf"));
});

test("Opening a filter before the next frame keeps the last name edit on Back and Apply", async ({ page }) => {
  const main = page.locator("main");
  const query = main.getByRole("searchbox", { name: "Find by name" });
  for (const path of ["#/browse/kind/creature", "#/quick/encounter/creatures"]) {
    await page.goto(path);
    const terrain = button(main, "Terrain: Any");
    for (const text of ["Wolf", "Yeti"]) {
      await expect(terrain).toBeEnabled();
      // No frame between the input event and opening the sheet.
      await terrain.evaluate((button, value) => {
        const input = document.querySelector<HTMLInputElement>("main #list-filter")!;
        input.value = value;
        input.dispatchEvent(new Event("input", { bubbles: true }));
        (button as HTMLButtonElement).click();
      }, text);
      await expect(sheet(page)).toBeVisible();
      await expect(page).toHaveURL(new RegExp("name=" + text + "$"));
      if (text === "Wolf") {
        await page.goBack();
      } else {
        await button(sheet(page), "Cold").click();
        await button(sheet(page), /^Show /).click();
        await expect(page).toHaveURL(/climate:cold/);
        await expect(query).toHaveValue(text);
        await page.goBack();
      }
      await expect(sheet(page)).toHaveCount(0);
      await expect(terrain).toBeVisible();
      await expect(query).toHaveValue(text);
      await expect(page).toHaveURL(new RegExp("name=" + text + "$"));
    }
  }
});

test("Reset filters keeps the latest query when consecutive edits have no matches", async ({ page }) => {
  const main = page.locator("main");
  const name = main.getByRole("searchbox", { name: "Find by name" });
  const reset = main.getByRole("link", { name: "Reset filters" });
  const target = "Elemental, Air, Large";
  for (const path of ["#/browse/kind/creature", "#/quick/encounter/creatures"]) {
    await page.goto(path + "?facet=creature_type:undead");
    await name.fill("air ele");
    await expect(main.locator(".list-count")).toHaveText(/^0 of /);
    await expect(page).toHaveURL(/name=air%20ele$/);
    await name.fill("air elementals");
    await expect(page).toHaveURL(/name=air%20elementals$/);
    await name.press("End");
    await name.press("Backspace");
    await expect(page).toHaveURL(/name=air%20elemental$/);
    await expect(reset).toHaveAttribute("href", path + "?name=air%20elemental");
    await reset.focus();
    await page.keyboard.press("Enter");
    await expect(name).toHaveValue("air elemental");
    await expect(button(main, "Type: Any")).toBeVisible();
    await expect(main.locator("#list-title")).toBeFocused();
    await expect(main.getByText(target, { exact: true }).first()).toBeVisible();
    await page.goBack();
    await expect(name).toHaveValue("air elemental");
    await expect(button(main, "Type: Undead")).toBeVisible();
    await expect(main.locator(".list-count")).toHaveText(/^0 of /);
  }
});

test("Empty creature results let the reader lift just one More filter", async ({ page }) => {
  const main = page.locator("main");
  const yeti = main.locator(".kind-row").filter({ has: page.getByText("Yeti", { exact: true }) });
  for (const [facet, action] of [
    ["alignment:lawful%20good", "Any alignment"],
    ["creature_subtype:fire", "Any subtype"],
    ["book:bestiary-2", "Any book"],
    ["creature_group:npc", "Monsters and NPCs"],
  ]) {
    await page.goto(`#/browse/kind/creature?facet=terrain:mountains&facet=${facet}&name=Yeti`);
    const relax = main.getByRole("link", { name: new RegExp(`^${action}`) });
    await expect(relax).toBeVisible();
    await expect(yeti).toHaveCount(0);
    await relax.click();
    await expect(yeti).toHaveCount(1);
    await expect(main.getByRole("searchbox", { name: "Find by name" })).toHaveValue("Yeti");
    await expect(button(main, "Terrain: Mountains")).toBeVisible();
  }
});

test("A broad forest print keeps individual stat sets and their XP", async ({ page }) => {
  expect(environment("Waldgeist")).toBe("any forests");
  await find(page, "Waldgeist");
  await coldForest(page);
  await expect(listCount(page)).toHaveText(/^0 of /);
  await list(page).getByRole("link", { name: /^Include broad habitats/ }).click();
  const sets = list(page).locator(".encounter-sets");
  await expect(sets.locator("summary")).toContainText("any forests · broad habitat");
  await sets.locator("summary").click();
  await add(page, "Possessed Tree");
  await expect(list(page).locator(".encounter-foot")).toContainText("1,600 XP");
  await add(page, "Waldgeist");
  await expect(list(page).locator(".encounter-foot")).toContainText("6,400 XP");
  await added(page);
  await expect(notes(page)).toHaveText(["CR 8 · 4,800 XP", "CR 5 · 1,600 XP"]);
  await find(page, "Weremantis");
  await expect(sets.locator("summary")).toContainText("CR 4 · 2 stat sets");
  await sets.locator("summary").click();
  await expect(sets.locator(".encounter-found")).toHaveCount(2);
});

test("A saved creature without a stat set keeps its own count and XP after a library upgrade", async ({ page }) => {
  await find(page, "Weremantis");
  const sets = list(page).locator(".encounter-sets");
  await sets.locator("summary").click();
  const printed = sets.locator(".encounter-found");
  await printed.first().getByRole("button", { name: /one more$/ }).click();
  const key = "tool:encounter_builder";
  await expect.poll(async () => JSON.parse((await storedMeta(page, key)) ?? "{}").encounters?.[0].creatures.length).toBe(1);
  // v1.5 saved one distinct CR as a single row, without a stat-set anchor.
  const saved = JSON.parse((await storedMeta(page, key))!);
  Object.assign(saved.encounters[0].creatures[0], { name: "Weremantis", set: null, number: 2 });
  await writeMeta(page, key, JSON.stringify(saved));
  await page.reload();
  await expect(sets.locator("summary .tool-row-value")).toHaveText("2");
  if (!(await sets.evaluate(el => (el as HTMLDetailsElement).open))) await sets.locator("summary").click();
  const old = "No stat set chosen · CR 4 · 1,200 XP";
  await expect(number(sets, old)).toHaveValue("2");
  await expect(printed).toHaveCount(2);
  await expect(printed.first().getByRole("spinbutton")).toHaveValue("0");
  await expect(printed.last().getByRole("spinbutton")).toHaveValue("0");
  const total = list(page).locator(".encounter-foot");
  await expect(total).toContainText("2,400 XP");
  await button(sets, old + ": one less").click();
  await expect(number(sets, old)).toHaveValue("1");
  await expect(total).toContainText("1,200 XP");
  await printed.first().getByRole("button", { name: /one more$/ }).click();
  await expect(total).toContainText("2,400 XP");
  await number(sets, old).focus();
  await page.keyboard.press("ArrowDown");
  await expect(number(sets, old)).toHaveCount(0);
  await expect(sets.locator("summary")).toBeFocused();
  await expect(printed.first().getByRole("spinbutton")).toHaveValue("1");
  await expect(total).toContainText("1,200 XP");
});

test("Terrain draft survives a resize to the wide creature list", async ({ page }) => {
  await find(page, "wolf");
  await button(page, "Terrain: Any").click();
  await button(sheet(page), "Cold").click();
  const forest = sheet(page).getByRole("checkbox", { name: /^Terrain Forest,/ });
  await forest.check();
  await page.setViewportSize({ width: 1280, height: 800 });
  await expect(list(page).locator("#creature-creature_type")).toHaveCount(0);
  await expect(forest).toBeChecked();
  await applyChoices(page);
  await expect(button(page, "Terrain: Cold forest")).toBeVisible();
  await expect(found(page, "Wolf")).toContainText(environment("Wolf"));
  await page.goBack();
  await expect(button(page, "Terrain: Any")).toBeVisible();
  await expect(list(page).getByRole("searchbox")).toHaveValue("wolf");
});

test("Removing the Bestiary filter on a phone focuses the first visible creature cell", async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 });
  await page.goto("#/browse/kind/creature?source=bestiary");
  await button(page, "Remove filter: Bestiary").click();
  await expect(page).toHaveURL(/#\/browse\/kind\/creature$/);
  await expect(button(page, "Type: Any")).toBeFocused();
});

test("Material Plane alternatives retain terrestrial habitats without widening other planes", async ({ page }) => {
  const main = page.locator("main");
  const row = (name: string) => main.locator(".kind-row").filter({ has: page.getByRole("link", { name, exact: true }) });

  await page.goto("#/browse/kind/creature?facet=terrain:mountains&facet=climate:cold&name=Dwiergeth");
  await expect(row("Dwiergeth")).toContainText("cold mountains (Material Plane or the Abyss)");
  await page.goto("#/browse/kind/creature?facet=terrain:plane&name=Dwiergeth");
  await expect(button(page, "Terrain: Another plane")).toBeVisible();
  const query = main.getByRole("searchbox", { name: "Find by name" });
  for (const name of ["Dwiergeth", "Unfettered Phantom", "Anemos", "Maharishi Manu (Manasaputra)", "Azer"]) {
    await query.fill(name);
    await expect(row(name)).toContainText(environment(name));
  }
  await query.fill("Garipan");
  await expect(main.locator(".list-count")).toHaveText(/^0 of /);
  await page.goto("#/browse/kind/creature?facet=terrain:forest&facet=include:broad&name=Garipan");
  await expect(row("Garipan")).toContainText("any (Material Plane only) · broad habitat");
  await page.goto("#/browse/kind/creature?facet=terrain:Plane&facet=include:broad&name=Garipan");
  await expect(main.locator(".list-count")).toHaveText(/^0 of /);
  await page.goBack();
  await expect(row("Garipan")).toContainText("any (Material Plane only) · broad habitat");
  await query.fill("Unfettered Phantom");
  await expect(row("Unfettered Phantom")).toContainText("any (Ethereal Plane or Material Plane) · broad habitat");
  await query.fill("Azer");
  await expect(row("Azer")).toHaveCount(0);
});

test("Climate-only alternatives stay independent of the following terrain", async ({ page }) => {
  const main = page.locator("main");
  for (const [name, terrain, climate] of [
    ["Adherer", "forest", "temperate"],
    ["Adherer", "underground", "cold"],
    ["Cockroach Swarm", "forest", "warm"],
    ["Cockroach Swarm", "urban", "temperate"],
  ]) {
    await page.goto(`#/browse/kind/creature?facet=terrain:${terrain}&facet=climate:${climate}&name=${encodeURIComponent(name)}`);
    await expect(main.getByRole("searchbox", { name: "Find by name" })).toHaveValue(name);
    await expect(main.locator(".list-count")).toHaveText(/^0 of /);
    await main.getByRole("link", { name: /^Include broad habitats/ }).click();
    await expect(main.locator(".kind-row")).toContainText(`${environment(name)} · broad habitat`);
  }
});

test("Stat block search keeps linked sets beside printed habitats through filters and Back", async ({ page }) => {
  const main = page.locator("main");
  const scope = main.getByRole("radio", { name: "Stat block" });
  const query = main.getByRole("searchbox", { name: "Find in stat blocks" });
  const terms = "4d10+30 constrict";
  const href = "#/entry/ref/monster/waldgeist?a=stat-possessed-tree";
  const link = main.locator(`.stat-matches a[href="${href}"]`);
  const row = main.locator(`li:has(> .stat-matches a[href="${href}"])`);
  for (const path of ["#/browse/kind/creature", "#/quick/encounter/creatures"]) {
    await page.goto(path);
    await main.getByRole("searchbox", { name: "Find by name" }).fill(terms);
    await button(main, "Search stat blocks").click();
    await expect(link).toContainText("Possessed Tree", { timeout: 30_000 });
    await coldForest(page);
    await expect(scope).toBeChecked();
    await expect(main.getByRole("link", { name: /^Clear the stat block search/ })).toBeVisible();
    await main.getByRole("link", { name: /^Include broad habitats/ }).click();
    await expect(row).toContainText("any forests · broad habitat");
    await expect(link.locator("mark")).toContainText([/constrict/i]);
    await link.click();
    await expect(page.locator("#h-stat-possessed-tree")).toBeInViewport();
    await page.goBack();
    await expect(query).toHaveValue(terms);
    await expect(row).toContainText("any forests · broad habitat");
    await main.getByRole("link", { name: "Reset filters" }).click();
    await expect(button(main, "Terrain: Any")).toBeVisible();
    await expect(scope).toBeChecked();
    await expect(query).toHaveValue(terms);
    await page.goBack();
    await expect(row).toContainText("any forests · broad habitat");
    if (path.includes("encounter")) {
      await row.locator(".encounter-sets summary").click();
      await add(page, "Possessed Tree");
      await expect(list(page).locator(".encounter-foot")).toContainText("1,600 XP");
    }
  }
});
