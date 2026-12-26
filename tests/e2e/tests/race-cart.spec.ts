import type { Page } from "@playwright/test";
import { installedTest as test, expect, loadCorpus } from "./fixtures";
import { installLibrary } from "./helpers";

// Alternate racial traits in a cart (#1104): the list that fills it, the race with the picks, the link
// and the saved record. What fits together is tested in `race_build.rs` for the whole library.

const corpus = loadCorpus();
const trait = (title: string, race = "elf") => {
  const found = [...corpus.entries.values()].filter((entry) =>
    entry.kind === "racial_trait" && entry.title === title && entry.id.includes("/alternate-racial-traits/") &&
    (entry.relations ?? []).some((relation: any) => relation.kind === "part" && relation.target === `ref/race/${race}`));
  return found[0]!.id as string;
};

const list = (page: Page) => page.locator(".alt-list");
const row = (page: Page, name: string) =>
  list(page).locator("li").filter({ has: page.locator(".alt-name > b", { hasText: new RegExp(`^${name}$`) }) });
const press = (page: Page, name: string) => row(page, name).locator(".alt-btn");
const cart = (page: Page) => page.locator(".cart");
const bar = (page: Page) => page.locator("#cart-bar");
const picked = (page: Page) => page.locator(".cart-items b");
const vision = (page: Page) => page.locator(".race-card .stat-row").filter({ hasText: /^Vision/ });
const head = (page: Page, name: string) => page.locator(".rich .feature-head").filter({ hasText: name });
const frames = (page: Page) =>
  page.evaluate(() => new Promise<void>((done) => {
    let left = 12;
    const next = () => (--left ? requestAnimationFrame(next) : done());
    next();
  }));
const topOf = async (page: Page, name: string) => {
  await frames(page);
  return press(page, name).evaluate((button) => button.getBoundingClientRect().top);
};

async function openRace(page: Page, race = "elf", width = 390, query = "") {
  await page.setViewportSize({ width, height: 844 });
  await installLibrary(page);
  await page.goto(`#/entry/ref/race/${race}${query}`);
  await expect(page.locator(".race-card")).toBeVisible();
}

test("A standard trait opens its own alternates, and Add, Added and Swap keep the row in place", async ({ page }) => {
  await openRace(page);
  await expect(cart(page)).toBeHidden();
  await expect(page.locator(".cart-mode")).toHaveCount(0);
  await expect(page.locator(".is-replaced")).toHaveCount(0);

  const way = head(page, "Weapon Familiarity").locator(".alt-link");
  await expect(way).toHaveText(/^\d+ alternates for Weapon Familiarity$/);
  const many = parseInt((await way.textContent())!, 10);
  await way.click();
  await expect(page).toHaveURL(/\?a=rel-traits&replaces=weapon-familiarity$/);
  await expect(page.locator("#rel-traits")).toBeFocused();
  await expect(list(page).locator(".filter-btn")).toHaveText(/Replaces: Weapon Familiarity/);
  await expect(list(page).locator(".alt-rows > li:visible")).toHaveCount(many);

  await expect(press(page, "Arcane Focus")).toHaveText("Add");
  await press(page, "Arcane Focus").scrollIntoViewIfNeeded();
  let top = await topOf(page, "Arcane Focus");
  await press(page, "Arcane Focus").click();
  await expect(press(page, "Arcane Focus")).toHaveText("Added");
  expect(Math.abs((await topOf(page, "Arcane Focus")) - top)).toBeLessThan(2);
  await expect(bar(page)).toHaveText(/^Your elf\s*1\s*Arcane Focus$/);

  const swap = press(page, "Long-Limbed");
  await expect(swap).toHaveText("Swap");
  await expect(row(page, "Long-Limbed")).toContainText("In place of Arcane Focus");
  await swap.scrollIntoViewIfNeeded();
  top = await topOf(page, "Long-Limbed");
  await swap.click();
  await expect(swap).toHaveText("Added");
  expect(Math.abs((await topOf(page, "Long-Limbed")) - top)).toBeLessThan(2);
  await expect(page.locator(".cart-notice")).toContainText("Arcane Focus removed");
  await expect(picked(page)).toHaveText(["Long-Limbed"]);
  await page.locator(".cart-notice").getByRole("button", { name: "Undo" }).click();
  await expect(picked(page)).toHaveText(["Arcane Focus"]);
  await expect(page.locator(".cart-notice p")).toHaveCount(0);
  // The button takes the pick out again, and the cart goes with it.
  await press(page, "Arcane Focus").click();
  await expect(bar(page)).toBeHidden();
  await page.locator(".cart-notice").getByRole("button", { name: "Undo" }).click();
  await expect(bar(page)).toBeVisible();
});

test("A printed condition counts, and a trait without a stated trait says so", async ({ page }) => {
  await openRace(page);
  await press(page, "Darkvision").click();
  await expect(press(page, "Blended View")).toHaveText("Swap");
  await expect(row(page, "Blended View")).toContainText("In place of Darkvision");
  await press(page, "Dragon Magic").click();
  await expect(press(page, "Blended View")).toHaveText("Swap");
  await expect(picked(page)).toHaveText(["Darkvision", "Dragon Magic"]);
  await expect(page.locator(".cart-items li").nth(1)).toContainText("Its text says what it replaces");
});

test("The card, the traits and the index show the race with the picks, and As printed takes them away", async ({ page }) => {
  await openRace(page, "elf", 1280);
  const index = page.locator("#page-index-panel");
  await expect(vision(page)).toContainText("low-light vision");
  await press(page, "Darkvision").click();
  await press(page, "Long-Limbed").click();
  await expect(page.locator(".cart-title")).toHaveText("Your elf 2");
  await expect(bar(page)).toBeHidden();
  await expect(page.locator(".cart-mode")).toContainText("With 2 alternate traits");
  await expect(vision(page)).toContainText("darkvision 60 ft.");
  await expect(vision(page)).not.toContainText("low-light");
  await expect(page.locator(".race-card")).toContainText("Speed 35");
  await expect(page.locator(".rich .is-replaced s")).toHaveText(["Low-Light Vision", "Weapon Familiarity"]);
  await expect(head(page, "Long-Limbed")).toHaveCount(1);
  await expect(index.locator("a.is-chosen")).toHaveCount(2);

  // The cart leads to the new trait, and an address of the replaced one shows its text.
  await page.locator(".cart-items a").first().click();
  await expect(page).toHaveURL(/\?a=pick-darkvision$/);
  await expect(page.locator("#h-pick-darkvision")).toBeInViewport();
  const old = page.locator(".rich").getByText("Elves can see twice as far as humans", { exact: false });
  await expect(old).toHaveCount(0);
  await page.goto("#/entry/ref/race/elf?a=trait-low-light-vision");
  await expect(old).toBeVisible();

  await page.locator(".cart-mode").getByRole("button", { name: "Show as printed" }).click();
  await expect(vision(page)).toContainText("low-light vision");
  await expect(page.locator(".is-replaced")).toHaveCount(0);
  await expect(page.locator(".cart-mode")).toContainText("As printed");
  await page.locator(".cart-mode").getByRole("button", { name: "Show your elf" }).click();
  await expect(vision(page)).toContainText("darkvision");

  // The picks are the race's own and stay on the device.
  await page.reload();
  await expect(vision(page)).toContainText("darkvision");
  await expect(picked(page)).toHaveText(["Darkvision", "Long-Limbed"]);
  await page.goto("#/entry/ref/race/dwarf");
  await expect(page.getByTestId("entry-title")).toHaveText("Dwarf");
  await expect(cart(page)).toBeHidden();
  await page.goto("#/entry/ref/race/elf");
  await page.locator(".cart-actions").getByRole("button", { name: "Remove all" }).click();
  await expect(cart(page).locator(".cart-title")).toBeHidden();
  await expect(vision(page)).toContainText("low-light vision");
});

test("On a phone the cart opens upward with what is still standard, by keyboard too", async ({ page }) => {
  await openRace(page);
  await press(page, "Darkvision").click();
  await bar(page).focus();
  await page.keyboard.press("Enter");
  const panel = page.locator("#cart-panel");
  await expect(panel).toBeVisible();
  await expect(bar(page)).toHaveAttribute("aria-expanded", "true");
  const box = (await panel.boundingBox())!;
  expect(box.y + box.height).toBeLessThanOrEqual((await bar(page).boundingBox())!.y + 1);
  await expect(panel.locator(".cart-left a").filter({ hasText: "Low-Light Vision" })).toHaveCount(0);
  await page.keyboard.press("Escape");
  await expect(panel).toBeHidden();
  await expect(bar(page)).toBeFocused();
  await bar(page).click();
  await panel.locator(".cart-left a").filter({ hasText: "Keen Senses" }).click();
  await expect(panel).toBeHidden();
  await expect(page).toHaveURL(/replaces=keen-senses/);
  await expect(page.locator("#rel-traits")).toBeInViewport();
  // The last pick takes the open panel with it.
  await bar(page).click();
  await panel.getByRole("button", { name: "Remove Darkvision" }).click();
  await expect(panel).toBeHidden();
  await expect(page.locator(".cart-notice")).toContainText("Darkvision removed");
});

test("A link is taken when there are no picks, and asks before it replaces any", async ({ page }) => {
  const link = (...names: string[]) => `#/entry/ref/race/elf?${names.map((name) => `pick=${encodeURIComponent(trait(name))}`).join("&")}`;
  await openRace(page);
  await page.goto(link("Darkvision", "Long-Limbed"));
  await expect(picked(page)).toHaveText(["Darkvision", "Long-Limbed"]);
  await expect(page).toHaveURL(/race\/elf$/);
  await expect(page.locator(".cart-question")).toHaveCount(0);

  await page.goto(link("Creepy"));
  const question = page.locator(".cart-question");
  await expect(question).toContainText("This link has 1 alternate trait: Creepy");
  await expect(question).toContainText("You have: Darkvision, Long-Limbed");
  await expect(picked(page)).toHaveText(["Darkvision", "Long-Limbed"]);
  await question.getByRole("button", { name: "Keep mine" }).click();
  await expect(question).toHaveCount(0);
  await expect(page).toHaveURL(/race\/elf$/);
  await expect(picked(page)).toHaveText(["Darkvision", "Long-Limbed"]);

  await page.goto(link("Creepy"));
  await question.getByRole("button", { name: "Use the link's" }).click();
  await expect(picked(page)).toHaveText(["Creepy"]);
  await page.locator(".cart-notice").getByRole("button", { name: "Undo" }).click();
  await expect(picked(page)).toHaveText(["Darkvision", "Long-Limbed"]);

  // A trait that this library does not have stays, and says why it does not count.
  await page.goto("#/entry/ref/race/dwarf?pick=ref/racial-trait/dwarf/alternate-racial-traits/long-gone");
  await expect(page.getByTestId("entry-title")).toHaveText("Dwarf");
  await expect(picked(page)).toHaveText(["Long Gone"]);
  await expect(page.locator(".cart-items li")).toContainText("Not in this library");
  await expect(page.locator(".cart-mode")).toHaveCount(0);
  await page.reload();
  await expect(picked(page)).toHaveText(["Long Gone"]);
});

test("With large text at 320 px and with picks nothing scrolls sideways, and the targets are 44 px", async ({ page }) => {
  await openRace(page, "elf", 320);
  await press(page, "Darkvision").click();
  await press(page, "Lightbringer").first().click();
  for (const size of ["100%", "200%"]) {
    await page.evaluate((size) => { document.documentElement.style.fontSize = size; }, size);
    await frames(page);
    expect(await page.evaluate(() => document.documentElement.scrollWidth - innerWidth)).toBeLessThanOrEqual(0);
    await bar(page).click();
    const small = await page.evaluate(() =>
      [...document.querySelectorAll<HTMLElement>(".cart button, .cart a, .alt-btn, .alt-link, .alt-row > summary, .cart-mode button, .rich .cart-remove")]
        .filter((el) => el.offsetParent !== null || getComputedStyle(el).position === "fixed")
        .map((el) => ({ box: el.getBoundingClientRect(), name: `${el.className} ${el.textContent!.trim().slice(0, 30)}` }))
        .filter(({ box }) => box.height > 0 && box.height < 43.5)
        .map(({ box, name }) => `${name}: ${Math.round(box.height)}`));
    expect(small).toEqual([]);
    expect(await page.evaluate(() => document.documentElement.scrollWidth - innerWidth)).toBeLessThanOrEqual(0);
    await bar(page).click();
  }
});
