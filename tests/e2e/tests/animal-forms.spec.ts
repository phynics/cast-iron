import { installedTest, expect, type Page } from "./fixtures";
import { afterRouteFrame, corpusEntry, installLibrary, waitControlled } from "./helpers";

const wolf = corpusEntry("creature", "Wolf");
const tiger = corpusEntry("creature", "Tiger");
const result = (page: Page, name: string) => page.locator(".entry-list").getByRole("link", { name, exact: true });

async function choose(page: Page, spell: string) {
  const entry = corpusEntry("spell", spell);
  await page.goto(`#/entry/${entry.id}`);
  await expect(page.getByTestId("entry-title")).toHaveText(spell);
  await page.getByRole("link", { name: "Choose a form" }).press("Enter");
  await expect(page.locator("h1")).toContainText(spell);
  await expect(result(page, wolf.title)).toBeVisible();
}

async function filter(page: Page, field: string, label: string, selected = true) {
  const button = page.locator(".list-controls").getByRole("button", { name: new RegExp(`^${field}[: ]`) });
  await button.press("Enter");
  const option = page.getByRole("checkbox", { name: new RegExp(`^${field} ${label},`, "i") });
  await option.press("Space");
  await expect(option).toBeFocused();
  if (await page.getByRole("dialog").isVisible()) {
    await page.getByRole("button", { name: /^Show [\d,]+ forms?$/ }).press("Enter");
    // The sheet returns focus before its history entry is popped and the filtered list replaces the old one.
    const facet = `${field.toLowerCase()}:${label.toLowerCase()}`;
    await expect(page).toHaveURL(url => new URLSearchParams(url.hash.split("?")[1]).getAll("facet").includes(facet) === selected);
    await afterRouteFrame(page);
  } else {
    await page.keyboard.press("Escape");
  }
  await expect(button).toBeFocused();
}

installedTest.beforeEach(async ({ page, context }) => {
  await installLibrary(page);
  await waitControlled(page);
  await context.setOffline(true);
});

installedTest("Wolf grants scent under both spells and trip with bite only under II", async ({ page }) => {
  await choose(page, "Beast Shape I");
  await expect(result(page, tiger.title)).toHaveCount(0);
  const name = page.getByRole("searchbox", { name: "Find by name" });
  await name.fill("wolf");
  await expect(page).toHaveURL(/name=wolf/);
  await filter(page, "Size", "Medium");
  await filter(page, "Ability", "scent");
  await result(page, wolf.title).press("Enter");
  const block = page.locator(".stat-block");
  await expect(block).toContainText("scent");
  await expect(block).not.toContainText("trip");
  await expect(page.getByText("trip with bite", { exact: true })).toBeVisible();
  await page.goBack();
  await expect(name).toHaveValue("wolf");
  await filter(page, "Ability", "scent", false);
  await filter(page, "Ability", "trip");
  await expect(result(page, wolf.title)).toHaveCount(0);
  await page.getByRole("link", { name: "See matches under Beast Shape II" }).click();
  await expect(name).toHaveValue("wolf");
  await expect(result(page, wolf.title).locator("..")).toContainText("trip with bite");
  await result(page, wolf.title).click();
  await expect(block).toContainText("bite (1d6)");
  await expect(block).toContainText("trip with bite");
  await expect(block).not.toContainText("1d6+1");
  await expect(page.getByRole("link", { name: "Printed Wolf" })).toHaveAttribute("href", `#/entry/${wolf.id}`);
  await page.getByRole("link", { name: "View under Beast Shape I", exact: true }).click();
  await expect(block).not.toContainText("trip");
});

installedTest("Back keeps the filtered list position and reset keeps the spell", async ({ page }) => {
  await choose(page, "Beast Shape II");
  await page.getByRole("searchbox", { name: "Find by name" }).fill("o");
  await expect(page).toHaveURL(/name=o/);
  await filter(page, "Size", "Medium");
  await filter(page, "Ability", "scent");
  const list = page.url();
  const link = result(page, wolf.title);
  await link.scrollIntoViewIfNeeded();
  const before = await page.evaluate(() => scrollY);
  expect(before).toBeGreaterThan(0);
  await link.click();
  await expect(page.locator(".stat-block")).toContainText("trip with bite");
  await page.goBack();
  await expect(page).toHaveURL(list);
  await expect(link).toBeInViewport();
  await expect.poll(() => page.evaluate(() => scrollY)).toBeCloseTo(before, 0);
  await page.getByRole("link", { name: "Show all forms" }).click();
  await expect(page).toHaveURL(/#\/forms\/beast-shape-2$/);
  await result(page, tiger.title).click();
  await expect(page.locator(".stat-block")).toContainText("+4 Strength, −2 Dexterity");
  await expect(page.locator(".stat-block")).toContainText("pounce");
  await expect(page.locator(".stat-block")).not.toContainText("rake");
  await expect(page.locator(".form-switch a")).toHaveCount(0);
});

installedTest("Polymorph uses II for animals and inherits Medium bonuses from I offline", async ({ page }) => {
  await choose(page, "Polymorph");
  await filter(page, "Ability", "trip");
  await expect(result(page, "Crocodile")).toHaveCount(0);
  await result(page, wolf.title).click();
  await page.reload();
  const block = page.locator(".stat-block");
  await expect(block).toContainText("+2 Strength (Beast Shape I)");
  await expect(block).toContainText("+2 (Beast Shape I)");
  await expect(block).toContainText("trip with bite");
  await expect(page.locator(".form-scope")).toContainText("Beast Shape II");
  await page.getByRole("link", { name: "Printed Wolf" }).click();
  await expect(page.getByTestId("entry-title")).toHaveText(wolf.title);
});

installedTest("Fly keeps the printed restrictions in filtered rows and on the form", async ({ page }) => {
  await choose(page, "Beast Shape II");
  await filter(page, "Ability", "fly");
  const descent = "no hovering, end each move at least 5 ft. lower";
  const landing = "no hovering, land or perch on a solid surface by the end of each move action";
  const ascent = "no hovering, ascend at most 45°";
  const squirrel = "Flying Squirrel (Familiar)";
  for (const [name, limit] of [
    [squirrel, descent],
    ["Gliding Turtle", descent],
    ["Chicken (Familiar)", landing],
    ["Peafowl (Familiar)", landing],
    ["Petromin", ascent + " and end the turn on the ground"],
    ["Archaeopteryx (Familiar)", ascent],
  ]) {
    await expect(result(page, name).locator("..")).toContainText(limit);
  }
  for (const name of ["Kakapo (Familiar)", "Gallerok", "Onwu Azu"]) {
    await expect(result(page, name)).toHaveCount(0);
  }
  await result(page, squirrel).click();
  await expect(page.locator(".stat-block")).toContainText("fly 40 ft. (clumsy) — " + descent);
  await expect(page.getByText("glide", { exact: true })).toHaveCount(0);
  await page.goBack();
  await result(page, "Peafowl (Familiar)").click();
  await page.getByRole("link", { name: "View under Beast Shape I", exact: true }).click();
  await expect(page.locator(".stat-block")).toContainText("fly 30 ft. (clumsy) — " + landing);
});

installedTest("Electric Eel keeps its bite and leaves the electricity-only tail touch out", async ({ page }) => {
  await choose(page, "Beast Shape I");
  await result(page, "Electric Eel").click();
  const block = page.locator(".stat-block");
  await expect(block).toContainText("bite (1d6)");
  await expect(block).not.toContainText("tail");
  await expect(page.getByText("electricity (tail touch)", { exact: true })).toBeVisible();
  await expect(page.locator(".notice")).toHaveCount(0);
  await page.getByRole("link", { name: "View under Beast Shape II", exact: true }).click();
  await expect(page.locator("h1")).toContainText("Beast Shape II");
  await expect(block).not.toContainText("tail");
});

installedTest("Grab-only attacks stay with the grant and out of ordinary damage", async ({ page }) => {
  await choose(page, "Polymorph");
  await filter(page, "Ability", "grab");
  const frog = result(page, "Giant Frog");
  await expect(frog.locator("..")).toContainText("grab with tongue touch (no damage)");
  await expect(result(page, "Vampire Squid (Familiar)").locator("..")).toContainText("grab with tentacles (no damage)");
  await frog.click();
  await expect(page.locator(".stat-block")).toContainText("grab with bite, grab with tongue touch (no damage)");
  await expect(page.locator(".notice")).toContainText("Check with the GM");
  await page.getByRole("link", { name: "View under Beast Shape I", exact: true }).click();
  await expect(page.locator(".stat-block")).toContainText("bite (1d6)");
  await expect(page.locator(".stat-block")).not.toContainText("tongue");
});

installedTest("Opening Size leaves focus on a checkbox reached before the next frame", async ({ page }) => {
  await choose(page, "Beast Shape I");
  const medium = page.getByRole("checkbox", { name: /^Size Medium,/ });
  const phone = page.getByRole("button", { name: "Size Any" });
  if (await phone.isVisible()) {
    await phone.press("Enter");
    await medium.press("Space");
    await expect(medium).toBeFocused();
    await expect(medium).toBeChecked();
    await page.keyboard.press("Escape");
    await expect(phone).toBeFocused();
    await expect(page).toHaveURL(/#\/forms\/beast-shape-1$/);
    return;
  }
  await page.evaluate(async () => {
    const size = document.getElementById("filter-btn-size")!;
    size.focus();
    // Run just before the menu’s opening callback, even on a fast host.
    requestAnimationFrame(() => document.querySelector<HTMLInputElement>('[aria-label^="Size Medium,"]')!.focus());
    size.click();
    await new Promise(requestAnimationFrame);
    await new Promise(requestAnimationFrame);
  });
  await expect(medium).toBeFocused();
  await page.keyboard.press("Space");
  await expect(medium).toBeChecked();
  await expect(medium).toBeFocused();
  await page.keyboard.press("Escape");
  await expect(page.getByRole("button", { name: "Size: Medium" })).toBeFocused();
});

for (const mode of ["keyboard", "tap"] as const) {
  installedTest(`A pending name edit keeps focus inside Size (${mode})`, async ({ page }) => {
    await choose(page, "Beast Shape I");
    // Schedule the name replacement and the menu opening in the same frame.
    await page.getByRole("searchbox", { name: "Find by name" }).evaluate((input: HTMLInputElement, mode) => {
      input.focus();
      input.value = "wolf";
      input.dispatchEvent(new Event("input", { bubbles: true }));
      const size = document.querySelector<HTMLButtonElement>("#filter-btn-size, .named-fields button")!;
      // Safari can leave focus on the body when a reader taps the button.
      if (mode === "keyboard") size.focus();
      else input.blur();
      size.click();
    }, mode);
    await expect(page).toHaveURL(/name=wolf/);
    const initial = await page.getByRole("dialog").isVisible()
      ? page.getByRole("heading", { name: "Filter forms" })
      : page.getByRole("link", { name: "All sizes", exact: true });
    await expect(initial).toBeFocused();
    await expect(initial).toBeInViewport();
    await page.keyboard.press("Escape");
    await expect(page.locator(".list-controls").getByRole("button", { name: /^Size[: ]/ })).toBeFocused();
    await expect(result(page, wolf.title)).toBeVisible();
  });
}

installedTest("Clear changes just one field and Show all keeps the spell at 320 px with large text", async ({ page }) => {
  await page.setViewportSize({ width: 320, height: 640 });
  await page.evaluate(() => { document.documentElement.style.fontSize = "200%"; });
  await page.goto("#/forms/beast-shape-1?facet=size:medium&facet=ability:scent&name=wolf");
  const fields = page.locator(".named-fields");
  await expect(fields.getByRole("button", { name: "Size Medium" })).toBeVisible();
  await fields.getByRole("button", { name: /^Ability scent$/i }).click();
  const sheet = page.getByRole("dialog");
  await sheet.getByRole("button", { name: "Clear" }).click();
  await expect(sheet.getByRole("button", { name: "Ability Any" })).toBeVisible();
  await sheet.getByRole("button", { name: /^Show [\d,]+ forms?$/ }).click();
  await expect(page).toHaveURL(/#\/forms\/beast-shape-1\?facet=size:medium&name=wolf$/);
  await expect(result(page, wolf.title)).toBeVisible();
  await page.getByRole("link", { name: "Show all forms" }).click();
  await expect(page).toHaveURL(/#\/forms\/beast-shape-1$/);
  await expect(page.getByRole("searchbox", { name: "Find by name" })).toHaveValue("");
  await expect(result(page, tiger.title)).toHaveCount(0);
  expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBe(320);
});
