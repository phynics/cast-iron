import { installedTest as test, expect, loadCorpus, type Locator, type Page } from "./fixtures";
import { activeLibrary, buildUpdatedLibrary, installLibrary, openManagedGroup, waitControlled } from "./helpers";

const corpus = loadCorpus();
const top = (page: Page) => page.locator("dialog[open] .tool-sheet:not([hidden])");
const stats = (page: Page) => top(page).locator(".summon-stats dl");
const button = (page: Page, name: RegExp) => top(page).getByRole("button", { name });

// WebKit may anchor the row as the kept choices grow above it. Measure
// the reader's actual place, and retain the exact offset for stable layouts.
async function place(row: Locator) {
  await row.scrollIntoViewIfNeeded();
  return row.evaluate(el => {
    const body = el.closest(".tool-sheet-body")!;
    return { top: el.getBoundingClientRect().top, offset: body.scrollTop, height: body.scrollHeight };
  });
}

async function settle(row: Locator) {
  await row.evaluate(async () => {
    for (let frame = 0; frame < 20; frame++) await new Promise(requestAnimationFrame);
  });
}

async function expectInPlace(row: Locator, left: Awaited<ReturnType<typeof place>>) {
  await expect(row).toBeFocused();
  const off = () => row.evaluate((el, top) => Math.abs(el.getBoundingClientRect().top - top), left.top);
  await expect.poll(off).toBeLessThanOrEqual(2);
  await settle(row);
  expect(await off()).toBeLessThanOrEqual(2);
  const { height, offset } = await row.evaluate(el => {
    const body = el.closest(".tool-sheet-body")!;
    return { height: body.scrollHeight, offset: body.scrollTop };
  });
  if (height === left.height) expect(offset).toBeCloseTo(left.offset, 0);
}

async function choose(page: Page, family: string, level: number) {
  const spell = corpus.entries.get(`ref/spell/summon-${family}-${level}`)!;
  expect(spell.kind).toBe("spell");
  await page.goto(`#/entry/${spell.id}`);
  await expect(page.getByTestId("entry-title")).toHaveText(spell.title);
  await page.getByRole("button", { name: "Choose a creature" }).click();
  await expect(top(page).locator(".summon-group")).toHaveCount(level);
}

async function finishBeforeNextSpell(page: Page) {
  await button(page, /^Done$/).click();
  await expect(page.getByRole("dialog")).toHaveCount(0);
  // Done goes back asynchronously. Let it finish before navigating again.
  await expect.poll(() => page.evaluate(() => history.state?.dialog)).toBeFalsy();
}

test.beforeEach(async ({ page, context }) => {
  await installLibrary(page);
  await waitControlled(page);
  await context.setOffline(true);
  await page.reload();
});

test("Dog starts printed, augments once and returns to the same offline list", async ({ page }) => {
  const dog = corpus.entries.get("ref/monster/dog")!;
  expect(dog.fields.abilities.slice(0, 3)).toEqual(["13", "13", "15"]);
  await choose(page, "natures-ally", 1);
  await top(page).getByRole("searchbox").fill("dog");
  await button(page, /^Dog/).click();
  const toggle = top(page).getByRole("switch", { name: "Augment Summoning" });
  await expect(toggle).not.toBeChecked();
  await expect(stats(page)).toContainText("Str 13, Dex 13, Con 15");
  await expect(top(page).getByRole("link", { name: "Printed entry" })).toHaveAttribute("href", `#/entry/${dog.id}`);
  await toggle.check();
  for (const text of ["Str 17, Dex 13, Con 19", "8 (1d8+4)", "Fort+6", "bite +4 (1d4+4)", "CMB+2", "CMD13 (17 vs. trip)"]) {
    await expect(stats(page)).toContainText(text);
  }
  await expect(top(page).getByRole("link", { name: "Augment Summoning" })).toHaveAttribute("href", "#/entry/ref/feat/augment-summoning");
  await top(page).getByRole("radio", { name: "Printed" }).check();
  await expect(stats(page)).toContainText("6 (1d8+2)");
  await top(page).getByRole("radio", { name: "Applied" }).check();
  await expect(stats(page)).toContainText("8 (1d8+4)");
  await toggle.uncheck();
  await expect(stats(page)).toContainText("bite +2 (1d4+1)");
  await toggle.check();
  await button(page, /^Template/).click();
  await expect(top(page).getByRole("link", { name: "Versatile Summon Nature's Ally" })).toBeVisible();
  await expect(button(page, /^Dark/)).toHaveCount(0);
  await button(page, /^Aerial/).click();
  await expect(toggle).not.toBeChecked();
  await expect(stats(page)).toContainText("fly 10 ft. (perfect)");
  await expect(stats(page)).toContainText("Str 13");
  await button(page, /^Undo$/).click();
  await expect(toggle).toBeChecked();
  await expect(stats(page)).not.toContainText("fly 10 ft.");
  await page.goBack();
  await expect(top(page).getByRole("searchbox")).toHaveValue("dog");
  await button(page, /^Clear$/).click();
  await button(page, /^Reset filters$/).click();
  await button(page, /^Eagle/).click();
  await expect(toggle).not.toBeChecked();
  await toggle.check();
  await expect(stats(page)).toContainText("2 talons +3 (1d4+2), bite +3 (1d4+2)");
  await page.goBack();
  await page.goBack();
  await expect(page.locator("#summon-open")).toBeFocused();
});

test("Monster III keeps quantity, filters, place and only eligible choices", async ({ page }) => {
  await choose(page, "monster", 3);
  await expect(top(page).locator(".letter-head")).toHaveText(["List 3One creature", "List 21d3 of one kind", "List 11d4+1 of one kind"]);
  await expect(top(page).getByText(/Two possible matches/)).toHaveCount(2);
  await expect(button(page, /^Elemental \(Small\)/)).toHaveCount(4);
  const list = top(page).getByRole("combobox", { name: "List", exact: true });
  await list.selectOption("1");
  const ability = button(page, /^Ability:/);
  await ability.press("Enter");
  await expect(top(page).getByRole("searchbox", { name: "Find an ability" })).toBeFocused();
  const scent = top(page).getByRole("checkbox", { name: /^Ability scent,/ });
  await scent.press("Space");
  await expect(scent).toBeFocused();
  await page.keyboard.press("Escape");
  await expect(ability).toBeFocused();
  await expect(button(page, /^Wolf/)).toHaveCount(0);
  await expect(button(page, /^Dog\*/)).toContainText("Has scent");
  await button(page, /^Reset filters$/).click();
  await expect(list).toHaveValue("");
  const name = top(page).getByRole("searchbox", { name: "Find by name" });
  await name.fill("o");
  await ability.click();
  for (const label of ["scent", "swim", "fly"]) {
    await top(page).getByRole("checkbox", { name: new RegExp("^Ability " + label + ",") }).check();
  }
  await page.keyboard.press("Escape");
  const dog = button(page, /^Dog\*/);
  const body = top(page).locator(".tool-sheet-body");
  const position = await place(dog);
  expect(position.offset).toBeGreaterThan(0);
  await dog.click();
  await top(page).getByRole("switch").check();
  await button(page, /^Template/).click();
  await expect(top(page)).toContainText("Bestiary 2 note");
  await expect(top(page)).toContainText("Skeleton Summoner");
  await expect(top(page)).toContainText("Summon Neutral Monster");
  await button(page, /^Celestial/).click();
  await expect(stats(page)).toContainText("smite evil");
  await expect(stats(page)).toContainText("Str 17");
  await expect(top(page)).toContainText("fractional CR");
  await button(page, /^Template/).click();
  await button(page, /^Fiery/).click();
  await expect(stats(page)).not.toContainText("smite evil");
  await expect(stats(page)).toContainText("vulnerable to cold");
  await page.goBack();
  await expectInPlace(dog, position);
  await expect(name).toHaveValue("o");
  await expect(ability).toHaveAccessibleName("Ability: 3 chosen");
  await expect(dog).toContainText("Has scent");
  await expect(dog).not.toContainText(/fly|swim/);
  // Focus can leave the panel while it is still open. Escape must keep the casting.
  const size = button(page, /^Size:/);
  await size.press("Enter");
  await expect(button(page, /^All sizes$/)).toBeFocused();
  await page.keyboard.press("Shift+Tab");
  await expect(ability).toBeFocused();
  await expect(size).toHaveAttribute("aria-expanded", "true");
  await page.keyboard.press("Escape");
  await expect(size).toBeFocused();
  await expect(size).toHaveAttribute("aria-expanded", "false");
  await expect(top(page).locator(".summon-kept")).toContainText("Fiery, Augment Summoning");
  await expect(name).toHaveValue("o");
  await button(page, /^Reset filters$/).click();
  await expect(top(page).locator(".summon-kept")).toContainText("Fiery, Augment Summoning");
  const allSizes = button(page, /^All sizes$/);
  const done = button(page, /^Done$/);
  for (const focus of [allSizes, done]) {
    await size.press("Enter");
    await expect(allSizes).toBeFocused();
    await body.evaluate((el) => { el.scrollTop = el.scrollHeight; });
    if (focus === done) await done.focus();
    await expect(focus).toBeFocused();
    await expect(size).not.toBeInViewport();
    await page.keyboard.press("Escape");
    await expect(size).toBeFocused();
    await expect(size).toHaveAttribute("aria-expanded", "false");
    await expect(size).toBeInViewport();
    await expect(top(page).locator(".summon-kept")).toContainText("Fiery, Augment Summoning");
  }
  await button(page, /^Dolphin/).click();
  await expect(top(page)).toContainText("Fiery skipped");
  const member = top(page).getByRole("combobox", { name: /^Creature/ });
  await expect(member.locator("option:checked")).toHaveText("1 · No template");
  await expect(stats(page)).not.toContainText("vulnerable to cold");
  await button(page, /^Template/).click();
  await expect(button(page, /^Fiery/)).toBeDisabled();
  await expect(button(page, /^Fiery/)).toHaveAttribute("aria-pressed", "false");
  await button(page, /^Cancel$/).click();
  await page.goBack();
  await dog.click();
  await expect(member.locator("option:checked")).toHaveText("1 · Fiery");
  await expect(stats(page)).toContainText("vulnerable to cold");
  await page.goBack();
  await button(page, /^Dolphin/).click();
  await button(page, /^Template/).click();
  await button(page, /^No template/).click();
  await expect(top(page).getByRole("switch")).toBeChecked();
});

test("A backdrop press and reference links keep the casting until Done", async ({ page }) => {
  await choose(page, "monster", 3);
  const sheet = top(page);
  const restrictions = sheet.getByText("Summoning restrictions", { exact: true });
  expect((await restrictions.boundingBox())!.height).toBeGreaterThanOrEqual(44);
  const name = sheet.getByRole("searchbox", { name: "Find by name" });
  await name.fill("o");
  await button(page, /^Type:/).click();
  await sheet.getByRole("checkbox", { name: /^Type Animal,/ }).check();
  await page.keyboard.press("Escape");
  const dog = button(page, /^Dog\*/);
  const position = await place(dog);
  expect(position.offset).toBeGreaterThan(0);
  await dog.click();
  const slot = sheet.getByRole("combobox", { name: /^Creature/ });
  await slot.selectOption("1");
  await sheet.getByRole("switch").check();
  const bonuses = sheet.getByText("Existing enhancement bonuses", { exact: true });
  expect((await bonuses.boundingBox())!.height).toBeGreaterThanOrEqual(44);
  await bonuses.click();
  await sheet.getByRole("combobox", { name: "Str", exact: true }).selectOption("4");

  await button(page, /^Template/).click();
  const picker = sheet.getByRole("heading", { name: "Template for Dog" });
  await expect(picker).toBeVisible();
  expect((await page.getByRole("dialog").boundingBox())!.y).toBeGreaterThan(1);
  await page.mouse.click(1, 1);
  await expect(picker).toBeVisible();
  await page.goBack();
  await expect(button(page, /^Template/)).toBeFocused();
  await page.goForward();
  await expect(picker).toBeVisible();
  await button(page, /^Cancel$/).click();
  await expect(button(page, /^Template/)).toBeFocused();
  await expect.poll(() => page.evaluate(() => history.state?.dialog)).toBe(2);
  await button(page, /^Template/).click();
  await page.keyboard.press("Escape");
  await expect(sheet.getByRole("switch")).toBeChecked();

  async function reference(label: string, id: string) {
    const entry = corpus.entries.get(id)!;
    const link = sheet.getByRole("link", { name: label, exact: true });
    await expect(link).toHaveAttribute("href", "#/entry/" + entry.id);
    await link.click();
    await expect(page.getByTestId("entry-title")).toHaveText(entry.title);
    await expect(page.getByRole("dialog")).toHaveCount(0);
    await page.goBack();
  }
  await button(page, /^Template/).click();
  await reference("Summon Monster I", "ref/spell/summon-monster-1");
  await expect(picker).toBeVisible();
  await button(page, /^Celestial/).click();
  const changed = sheet.locator(".tool-fold summary", { hasText: "What changed" });
  await expect(changed.locator(".disclosure-chevron")).toBeVisible();
  await changed.click();
  const scores = sheet.getByRole("row", { name: /^Ability scores/ }).locator("td").last();
  await expect(scores).toContainText("Str 13, Dex 13, Con 19");
  await bonuses.click();
  const strength = sheet.getByRole("combobox", { name: "Str", exact: true });
  await strength.selectOption("0");
  await expect(scores).toBeVisible();
  await expect(scores).toContainText("Str 17, Dex 13, Con 19");
  await strength.selectOption("4");
  await expect(scores).toContainText("Str 13, Dex 13, Con 19");
  for (const [label, path] of [["Printed entry", "ref/monster/dog"], ["Augment Summoning", "ref/feat/augment-summoning"]]) {
    await reference(label, path);
    await expect(sheet.getByRole("heading", { name: "Dog", exact: true })).toBeVisible();
    await expect(slot).toHaveValue("1");
    await expect(slot.locator("option:checked")).toHaveText("2 · Celestial");
    await expect(sheet.getByRole("switch")).toBeChecked();
    await expect(stats(page)).toContainText("smite evil");
    await expect(stats(page)).toContainText("Str 13, Dex 13, Con 19");
  }
  await page.goBack();
  await expectInPlace(dog, position);
  await expect(name).toHaveValue("o");
  await expect(button(page, /^Type:/)).toHaveAccessibleName(/Animal/);
  const stable = await place(dog);
  await dog.click();
  await expect(slot).toHaveValue("1");
  await expect(stats(page)).toContainText("smite evil");
  await page.goBack();
  await expectInPlace(dog, stable);
  await button(page, /^Done$/).click();
  await expect(page.locator("#summon-open")).toBeFocused();
  await page.locator("#summon-open").click();
  await expect(name).toHaveValue("");
  await dog.click();
  await expect(slot).toHaveValue("0");
  await expect(sheet.getByRole("switch")).not.toBeChecked();
  await expect(stats(page)).not.toContainText("smite evil");
});

test("Jumping back to the list keeps its filters and the forward reference", async ({ page }) => {
  await choose(page, "monster", 3);
  const sheet = top(page);
  const list = sheet.getByRole("combobox", { name: "List", exact: true });
  await list.selectOption("1");
  const name = sheet.getByRole("searchbox", { name: "Find by name" });
  await name.fill("dog");
  const dog = button(page, /^Dog\*/);
  await dog.click();
  await sheet.getByRole("switch").check();
  await sheet.getByRole("link", { name: "Printed entry" }).click();
  const printed = corpus.entries.get("ref/monster/dog")!;
  await expect(page.getByTestId("entry-title")).toHaveText(printed.title);
  await page.evaluate(() => history.go(-2));
  await expect(dog).toBeFocused();
  await expect(name).toHaveValue("dog");
  await expect(list).toHaveValue("1");
  await expect(sheet.locator(".summon-kept")).toContainText("Augment Summoning");
  await name.fill("do");
  await page.evaluate(() => history.go(2));
  await expect(page.getByTestId("entry-title")).toHaveText(printed.title);
  await expect(page.getByRole("dialog")).toHaveCount(0);
  await page.goBack();
  await expect(sheet.getByRole("switch")).toBeChecked();
  await page.goBack();
  await expect(name).toHaveValue("do");
});

test("Back and Forward keep edits made since opening the printed entry", async ({ page }) => {
  await choose(page, "monster", 3);
  const sheet = top(page);
  const name = sheet.getByRole("searchbox", { name: "Find by name" });
  await name.fill("dog");
  await button(page, /^Dog\*/).click();
  await sheet.getByRole("switch").check();
  await button(page, /^Template/).click();
  await button(page, /^Celestial/).click();
  await sheet.getByRole("link", { name: "Printed entry" }).click();
  const printed = corpus.entries.get("ref/monster/dog")!;
  await expect(page.getByTestId("entry-title")).toHaveText(printed.title);
  await page.goBack();
  await expect(stats(page)).toContainText("Str 17");
  await sheet.getByText("Existing enhancement bonuses", { exact: true }).click();
  await sheet.getByRole("combobox", { name: "Str", exact: true }).selectOption("4");
  await expect(stats(page)).toContainText("Str 13, Dex 13, Con 19");
  await page.goForward();
  await expect(page.getByTestId("entry-title")).toHaveText(printed.title);
  await page.goBack();
  await expect(sheet.getByRole("heading", { name: "Dog", exact: true })).toBeVisible();
  await expect(stats(page)).toContainText("Str 13, Dex 13, Con 19");
  await expect(stats(page)).toContainText("smite evil");
  await page.goBack();
  await expect(name).toHaveValue("dog");
  await name.fill("do");
  await page.goForward();
  await expect(stats(page)).toContainText("Str 13, Dex 13, Con 19");
  await expect(stats(page)).toContainText("smite evil");
  await page.goForward();
  await expect(page.getByTestId("entry-title")).toHaveText(printed.title);
  await page.goBack();
  await expect(sheet.getByRole("heading", { name: "Dog", exact: true })).toBeVisible();
  await expect(stats(page)).toContainText("Str 13, Dex 13, Con 19");
  await expect(stats(page)).toContainText("smite evil");
  await page.goBack();
  await expect(name).toHaveValue("do");
  await button(page, /^Done$/).click();
  await expect(page.locator("#summon-open")).toBeFocused();
  await page.evaluate(() => history.go(3));
  await expect(page.getByTestId("entry-title")).toHaveText(printed.title);
  await page.goBack();
  await expect(page.locator("#summon-open")).toBeVisible();
  await expect.poll(() => page.evaluate(() => history.state?.dialog)).toBeFalsy();
  await expect(page.getByRole("dialog")).toHaveCount(0);
});

test("Following Summoning restrictions returns to the rule link after leaving Dog", async ({ page }) => {
  await choose(page, "monster", 3);
  const sheet = top(page);
  const dog = button(page, /^Dog\*/);
  await dog.click();
  await sheet.getByRole("switch").check();
  await sheet.getByRole("link", { name: "Printed entry" }).click();
  await expect(page.getByTestId("entry-title")).toHaveText(corpus.entries.get("ref/monster/dog")!.title);
  await page.goBack();
  await expect(sheet.getByRole("switch")).toBeChecked();
  await page.goBack();
  await expect(dog).toBeFocused();
  await sheet.getByText("Summoning restrictions", { exact: true }).click();
  const rule = sheet.getByRole("link", { name: "Summon Monster I", exact: true });
  await rule.click();
  await expect(page.getByTestId("entry-title")).toHaveText("Summon Monster I");
  await page.goBack();
  await expect(rule).toBeFocused();
  await settle(rule);
  await expect(rule).toBeInViewport();
  await expect(rule).toBeFocused();
  await expect(sheet.locator(".summon-kept")).toContainText("Augment Summoning");
  await dog.click();
  await expect(sheet.getByRole("switch")).toBeChecked();
});

test("Opening a casting after leaving a heading uses the new spell visit", async ({ page }) => {
  const spell = corpus.entries.get("ref/spell/summon-monster-3")!;
  const plain = "#/entry/" + spell.id;
  await page.goto(plain + "?a=summon-monster-iii");
  const opener = page.locator("#summon-open");
  await expect(opener).toBeVisible();
  const anchored = await page.evaluate(() => history.state.scrollId);
  await page.goto(plain);
  await expect.poll(() => page.evaluate(() => history.state?.scrollId || 0)).toBeGreaterThan(0);
  expect(await page.evaluate(() => history.state.scrollId)).not.toBe(anchored);
  await opener.click();
  await button(page, /^Dog\*/).click();
  await top(page).getByRole("switch").check();
  await top(page).getByRole("link", { name: "Printed entry" }).click();
  await expect(page.getByTestId("entry-title")).toHaveText(corpus.entries.get("ref/monster/dog")!.title);
  await page.goBack();
  await expect(top(page).getByRole("switch")).toBeChecked();
  await expect(stats(page)).toContainText("Str 17, Dex 13, Con 19");
});

for (const family of ["monster", "natures-ally"]) {
  test(`The level I ${family} link reveals the spell under the sheet`, async ({ page }) => {
    await choose(page, family, 1);
    const spell = corpus.entries.get(`ref/spell/summon-${family}-1`)!;
    const sheet = top(page);
    const name = sheet.getByRole("searchbox", { name: "Find by name" });
    await name.fill("dog");
    await sheet.getByText("Summoning restrictions", { exact: true }).click();
    const rule = sheet.getByRole("link", { name: spell.title, exact: true });
    await expect(rule).toHaveAttribute("href", "#/entry/" + spell.id);
    // A modified click belongs to the browser. Stop the test opening a tab.
    expect(await rule.evaluate(link => {
      let intercepted = false;
      window.addEventListener("click", event => {
        intercepted = event.defaultPrevented;
        event.preventDefault();
      }, { once: true });
      link.dispatchEvent(new MouseEvent("click", { ctrlKey: true, bubbles: true, cancelable: true }));
      return intercepted;
    })).toBe(false);
    await rule.click();
    await expect(page.getByRole("dialog")).toHaveCount(0);
    await expect(page.getByTestId("entry-title")).toHaveText(spell.title);
    await page.goBack();
    await expect(name).toHaveValue("dog");
    if (family === "monster") {
      await button(page, /^Dog\*/).click();
      await sheet.getByRole("switch").check();
      await button(page, /^Template/).click();
      await rule.click();
      await expect(page.getByRole("dialog")).toHaveCount(0);
      await page.goBack();
      await expect(sheet.getByRole("heading", { name: "Template for Dog" })).toBeVisible();
      await button(page, /^Cancel$/).click();
      await expect(sheet.getByRole("switch")).toBeChecked();
    }
  });
}

test("A new library with the same books cannot recover a previous casting", async ({ page, context, server }) => {
  test.setTimeout(300_000);
  await choose(page, "monster", 3);
  await button(page, /^Dog\*/).click();
  await top(page).getByRole("switch").check();
  await top(page).getByRole("link", { name: "Printed entry" }).click();
  const dog = corpus.entries.get("ref/monster/dog")!;
  await expect(page.getByTestId("entry-title")).toHaveText(dog.title);
  const replacement = buildUpdatedLibrary("SUMMON-UPDATE");
  try {
    await server.overlay(replacement.dir);
    await context.setOffline(false);
    await page.goto("#/settings/about");
    await page.getByRole("button", { name: "Check now" }).click();
    await page.getByRole("button", { name: "Download library update" }).click();
    await expect.poll(async () => (await activeLibrary(page))?.content_version, { timeout: 120_000 }).toBe(replacement.version);
    await context.setOffline(true);
    await page.goBack();
    await expect(page.getByTestId("entry-title")).toHaveText(dog.title);
    await page.goBack();
    await expect(page.locator("#summon-open")).toBeVisible();
    await expect.poll(() => page.evaluate(() => history.state?.dialog)).toBeFalsy();
    await expect(page.getByRole("dialog")).toHaveCount(0);
  } finally {
    replacement.cleanup();
  }
});

test("A shorter viewport keeps the returning creature row in view", async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 });
  await choose(page, "monster", 3);
  const dog = button(page, /^Dog\*/);
  await dog.evaluate(el => el.scrollIntoView({ block: "end" }));
  expect((await dog.boundingBox())!.y).toBeGreaterThan(390);
  await dog.click();
  await expect(stats(page)).toContainText("Str 13");
  await page.setViewportSize({ width: 844, height: 390 });
  await page.goBack();
  await expect(dog).toBeFocused();
  await settle(dog);
  await expect(dog).toBeInViewport({ ratio: 0.99 });
});

test("Back leaves a reader who has already moved to the name field in place", async ({ page }) => {
  await choose(page, "monster", 3);
  await button(page, /^Dog\*/).click();
  // Let the dialog return focus in the first frame, then move as a fast reader can.
  await page.evaluate(() => new Promise<void>(resolve => {
    window.addEventListener("popstate", () => requestAnimationFrame(() => {
      const input = document.querySelector<HTMLInputElement>(".summon-list input[type=search]")!;
      input.focus();
      input.closest(".tool-sheet-body")!.scrollTop = 0;
      requestAnimationFrame(() => requestAnimationFrame(() => resolve()));
    }), { once: true });
    history.back();
  }));
  await expect(top(page).getByRole("searchbox", { name: "Find by name" })).toBeFocused();
  expect(await top(page).locator(".tool-sheet-body").evaluate(el => el.scrollTop)).toBe(0);
});

test("A change of active books while reading a reference ends the casting", async ({ page }) => {
  await choose(page, "monster", 3);
  await button(page, /^Dog\*/).click();
  await top(page).getByRole("switch").check();
  await top(page).getByRole("link", { name: "Printed entry" }).click();
  const dog = corpus.entries.get("ref/monster/dog")!;
  await expect(page.getByTestId("entry-title")).toHaveText(dog.title);
  const book = dog.source_ids[0];
  await openManagedGroup(page, book);
  const toggle = page.locator(`.book-directory-item[data-book-id="${book}"]`).getByRole("checkbox");
  await toggle.uncheck();
  await expect(toggle).toBeEnabled();
  await page.goBack();
  await expect(page.getByTestId("entry-title")).toHaveText(dog.title);
  await page.goBack();
  await expect(page.locator("#summon-open")).toBeVisible();
  await expect.poll(() => page.evaluate(() => history.state?.dialog)).toBeFalsy();
  await expect(page.getByRole("dialog")).toHaveCount(0);
});

test("Nature’s Ally combines choices, counts alternatives and clears only the selected field", async ({ page }) => {
  const matches = ["rat-dire-rat", "dog", "dolphin", "eagle", "beetle-fire-beetle", "horse-pony", "snake-venomous-snake"]
    .map(id => corpus.entries.get("ref/monster/" + id)!);
  for (const entry of matches) {
    expect(["animal", "vermin"]).toContain(entry.fields.creature_type.toLowerCase());
    expect(["small", "medium"]).toContain(entry.fields.size.toLowerCase());
  }
  await choose(page, "natures-ally", 3);
  const sheet = top(page);
  const rows = sheet.locator(".summon-group .tool-row");
  const total = await rows.count();
  const list = sheet.getByRole("combobox", { name: "List", exact: true });
  const name = sheet.getByRole("searchbox", { name: "Find by name" });
  const count = sheet.locator(".list-count");
  const type = button(page, /^Type:/);
  const size = button(page, /^Size:/);
  const ability = button(page, /^Ability:/);
  const choice = (name: RegExp) => sheet.getByRole("checkbox", { name });
  await list.selectOption("1");
  await type.click();
  await choice(/^Type Vermin,/).check();
  await expect(button(page, /^Dog\b/)).toHaveCount(0);
  await choice(/^Type Animal,/).check();
  await size.click();
  await expect(type).toHaveAttribute("aria-expanded", "false");
  await choice(/^Size Small,/).check();
  await expect(button(page, /^Dolphin/)).toHaveCount(0);
  await choice(/^Size Medium,/).check();
  await ability.press("Enter");
  const find = sheet.getByRole("searchbox", { name: "Find an ability" });
  await expect(find).toBeFocused();
  await find.fill("fly");
  await expect(sheet.getByRole("checkbox")).toHaveCount(1);
  await choice(/^Ability fly, 2 creatures$/).press("Space");
  await expect(rows).toHaveCount(2);
  await find.fill("");
  await choice(/^Ability scent, 4 creatures$/).check();
  await choice(/^Ability swim, 3 creatures$/).check();
  await page.keyboard.press("Escape");
  await expect(ability).toBeFocused();
  await expect(rows).toHaveCount(matches.length);
  await expect(count).toContainText(`${matches.length} of ${total} creatures`);
  await expect(button(page, /^Dire rat/)).toContainText("Has scent, swim");
  await expect(button(page, /^Fire beetle/)).toContainText("Has fly");
  await expect(button(page, /^Dolphin/)).toContainText("Has swim");
  await expect(button(page, /^Dolphin/)).not.toContainText(/fly|scent/);
  await expect(button(page, /^Wolf/)).toHaveCount(0);
  await name.fill("dog");
  const dog = button(page, /^Dog\b/);
  await dog.press("Enter");
  await expect(stats(page)).toContainText("Str 13");
  await page.goBack();
  await expect(dog).toBeFocused();
  await expect(ability).toHaveAccessibleName("Ability: 3 chosen");
  await expect(name).toHaveValue("dog");
  await expect(list).toHaveValue("1");
  await ability.click();
  await expect(choice(/^Ability swim, 0 creatures$/)).toBeChecked();
  await expect(choice(/^Ability scent, 1 creature$/)).toBeChecked();
  await button(page, /^All abilities$/).click();
  await expect(ability).toBeFocused();
  await expect(ability).toHaveAccessibleName("Ability: All abilities");
  await expect(type).toHaveAccessibleName("Type: 2 chosen");
  await expect(size).toHaveAccessibleName("Size: 2 chosen");
  await expect(name).toHaveValue("dog");
  await expect(list).toHaveValue("1");
  await expect(rows).toHaveCount(1);
  await ability.click();
  await choice(/^Ability fly, 0 creatures$/).check();
  await expect(sheet).toContainText("No creatures match");
  await find.fill("fly");
  await button(page, /^Reset filters$/).click();
  await expect(rows).toHaveCount(total);
  await expect(name).toHaveValue("");
  await expect(list).toHaveValue("");
  await expect(type).toHaveAccessibleName("Type: All types");
  await expect(size).toHaveAccessibleName("Size: All sizes");
  await expect(ability).toHaveAccessibleName("Ability: All abilities");
  await expect(ability).toHaveAttribute("aria-expanded", "false");
  await expect(sheet.locator(".summon-group")).toHaveCount(3);
  await ability.click();
  await expect(find).toHaveValue("");
  await page.goBack();
  await expect(page.locator("#summon-open")).toBeFocused();
});

test("Both ninth-level lists resolve all printed rows and elemental ranks offline", async ({ page }) => {
  for (const family of ["monster", "natures-ally"]) {
    await choose(page, family, 9);
    const base = corpus.entries.get(`ref/spell/summon-${family}-1`)!;
    const table = base.body.find((b: any) => b.t === "table");
    const printed = table.body.map((r: any) => r.cells[1].content.map((c: any) => c.v).join(""));
    const labels = await top(page).locator(".summon-group .tool-row-name").evaluateAll(nodes => nodes.map(n => n.firstChild?.textContent));
    expect(printed.filter((name: string) => !labels.some(l => l?.split(" · ")[0] === name))).toEqual([]);
    await expect(top(page).locator(".tool-row-off")).toHaveCount(0);
    await top(page).getByRole("searchbox").fill("elemental elder air");
    await button(page, /^Elemental \(elder\)/).click();
    const elder = corpus.entries.get("ref/carried/bestiary/monsters/elemental/air/elder")!;
    await expect(stats(page)).toContainText(elder.fields.hp);
    await expect(top(page).getByRole("link", { name: "Printed entry" })).toHaveAttribute("href", `#/entry/${elder.id}`);
    await page.goBack();
    await finishBeforeNextSpell(page);
  }
});

test("Monster II keeps separate Dogs, stat overrides and Undo through Back", async ({ page }) => {
  await choose(page, "monster", 2);
  const dog = button(page, /^Dog\*/);
  await dog.click();
  const member = top(page).getByRole("combobox", { name: /^Creature/ });
  await expect(member.locator("option")).toHaveCount(3);
  await button(page, /^Template/).click();
  await button(page, /^Aerial/).click();
  await top(page).getByRole("switch").check();
  await top(page).getByText("Existing enhancement bonuses", { exact: true }).click();
  const strength = top(page).getByRole("combobox", { name: "Str", exact: true });
  await strength.selectOption("4");
  await expect(stats(page)).toContainText("Str 13, Dex 13, Con 19");
  await member.selectOption("1");
  await expect(stats(page)).not.toContainText("fly 10 ft.");
  await expect(stats(page)).toContainText("Str 17, Dex 13, Con 19");
  await button(page, /^Template/).click();
  await button(page, /^Fiery/).click();
  await expect(stats(page)).toContainText("vulnerable to cold");
  await page.goBack();
  await expect(top(page)).toContainText("1 · Aerial, 2 · Fiery");
  await button(page, /^Eagle/).click();
  await expect(stats(page)).toContainText("Str 14");
  await page.goBack();
  await dog.click();
  await expect(member).toHaveValue("1");
  await expect(stats(page)).toContainText("vulnerable to cold");
  await member.selectOption("0");
  await expect(stats(page)).toContainText("fly 10 ft.");
  await expect(stats(page)).toContainText("Str 13, Dex 13, Con 19");
  await top(page).getByText("Existing enhancement bonuses", { exact: true }).click();
  await expect(strength).toHaveValue("4");
  await button(page, /^Clear$/).click();
  await expect(stats(page)).toContainText("Str 13, Dex 13, Con 15");
  await button(page, /^Undo$/).click();
  await expect(stats(page)).toContainText("Str 13, Dex 13, Con 19");
  await member.selectOption("1");
  await expect(stats(page)).toContainText("vulnerable to cold");
});

test("Nature’s Ally keeps one template and respects the spell’s giant subtypes", async ({ page }) => {
  await choose(page, "natures-ally", 8);
  await button(page, /^Dog\b/).click();
  await expect(top(page).getByRole("combobox", { name: /^Creature/ })).toHaveCount(0);
  await button(page, /^Template/).click();
  await button(page, /^Aerial/).click();
  await page.goBack();
  for (const name of [/^Stone giant/i, /^Cloud giant/i]) {
    await button(page, name).click();
    await expect(top(page)).toContainText("Aerial skipped");
    await button(page, /^Template/).click();
    await expect(button(page, /^Aerial/)).toBeDisabled();
    await expect(button(page, /^Aerial/)).toContainText("spell lists an excluded subtype");
    await expect(button(page, /^Primordial/)).toBeEnabled();
    await button(page, /^Cancel$/).click();
    await page.goBack();
  }
  await button(page, /^Dog\b/).click();
  await expect(stats(page)).toContainText("fly 10 ft.");
});

test("Ant variants precede other changes and attack riders get DC checks", async ({ page }) => {
  await choose(page, "monster", 5);
  await button(page, /^Ant, giant \(worker\)/).click();
  await expect(stats(page)).toContainText("CR1");
  await expect(stats(page)).toContainText("bite +3 (1d6+3)");
  await expect(stats(page)).not.toContainText(/grab|grapple|sting/);
  await button(page, /^Template/).click();
  await button(page, /^Celestial/).click();
  await expect(stats(page)).toContainText("SR6");
  await top(page).getByRole("switch").check();
  await expect(stats(page)).toContainText("bite +5 (1d6+6)");
  await page.goBack();
  await button(page, /^Clear$/).click();
  await button(page, /^Ant, giant \(soldier\)/).click();
  await expect(stats(page)).toContainText("CR2");
  await expect(stats(page)).toContainText("sting +3");
  await page.goBack();
  await button(page, /^Ant, giant \(drone\)/).click();
  for (const value of ["CR3", "Armor class19", "22 (2d8+13)", "fly 30 ft. (average)", "Str 18, Dex 14, Con 21", "sting +5", "CMD17", "Climb +12"]) {
    await expect(stats(page)).toContainText(value);
  }
  await top(page).getByRole("switch").check();
  await expect(stats(page)).toContainText("Str 22, Dex 14, Con 25");
  await page.goBack();
  for (const name of [/^Ankylosaurus/, /^Goblin dog/i]) {
    await button(page, name).click();
    await expect(top(page).locator(".summon-check")).toContainText("save DCs stay as printed");
    await page.goBack();
  }
});

test("Supplementary summons come from the spell notes at the right levels", async ({ page }) => {
  for (const [family, level, name, source] of [
    ["monster", 5, "Agrawgh", "Planes of Power (p. 52)"],
    ["natures-ally", 4, "Anhana", "Fangs of War (p. 82)"],
  ] as const) {
    await choose(page, family, level - 1);
    const search = top(page).getByRole("searchbox");
    await search.fill(name);
    await expect(top(page)).toContainText("No creatures match");
    await finishBeforeNextSpell(page);
    await choose(page, family, level);
    await search.fill(name);
    const alternative = button(page, new RegExp("^" + name));
    await expect(alternative).toContainText(source);
    await alternative.click();
    await expect(top(page)).toContainText("One creature");
    await expect(top(page)).toContainText(source);
    const id = "ref/monster/" + name.toLowerCase();
    await expect(stats(page)).toContainText("hp" + corpus.entries.get(id)!.fields.hp.split("~")[0]);
    await expect(top(page).getByRole("link", { name: "Printed entry" })).toHaveAttribute("href", "#/entry/" + id);
    await page.goBack();
    await finishBeforeNextSpell(page);
  }
});
