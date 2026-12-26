import { installedTest as test, expect, loadCorpus, type Page } from "./fixtures";
import { installLibrary, waitControlled } from "./helpers";

const corpus = loadCorpus();
const top = (page: Page) => page.locator("dialog[open] .tool-sheet:not([hidden])");
const stats = (page: Page) => top(page).locator(".summon-stats dl");
const button = (page: Page, name: RegExp) => top(page).getByRole("button", { name });

async function choose(page: Page, family: string, level: number) {
  const spell = corpus.entries.get(`ref/spell/summon-${family}-${level}`)!;
  expect(spell.kind).toBe("spell");
  await page.goto(`#/entry/${spell.id}`);
  await expect(page.getByTestId("entry-title")).toHaveText(spell.title);
  await page.getByRole("button", { name: "Choose a creature" }).click();
  await expect(top(page).locator(".summon-group")).toHaveCount(level);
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
  await top(page).getByRole("combobox", { name: "Ability" }).selectOption("scent");
  await expect(button(page, /^Wolf/)).toHaveCount(0);
  await expect(button(page, /^Dog\*/)).toContainText("Has scent");
  await button(page, /^Reset filters$/).click();
  await expect(list).toHaveValue("");
  const dog = button(page, /^Dog\*/);
  await dog.scrollIntoViewIfNeeded();
  const body = top(page).locator(".tool-sheet-body");
  const position = await body.evaluate((el) => el.scrollTop);
  expect(position).toBeGreaterThan(0);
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
  await expect(dog).toBeFocused();
  await expect.poll(() => body.evaluate((el) => el.scrollTop)).toBeCloseTo(position, 0);
  await button(page, /^Dolphin/).click();
  await expect(top(page)).toContainText("Fiery skipped");
  await expect(stats(page)).not.toContainText("vulnerable to cold");
  await button(page, /^Template/).click();
  await expect(button(page, /^Fiery/)).toBeDisabled();
  await button(page, /^No template/).click();
  await expect(top(page).getByRole("switch")).toBeChecked();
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
    await button(page, /^Done$/).click();
    await expect(page.getByRole("dialog")).toHaveCount(0);
  }
});
