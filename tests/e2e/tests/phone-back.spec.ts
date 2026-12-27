import { expect, installedTest as test, loadCorpus, type Locator, type Page } from "./fixtures";
import { afterRouteFrame, installLibrary, waitControlled } from "./helpers";

// Exercise touch even in the desktop browser projects. The guide test simulates Safari's
// user agent only. It cannot establish how an iPhone handles a swipe or Home Screen install.
test.use({ viewport: { width: 390, height: 844 }, hasTouch: true });

const corpus = loadCorpus();
const rogue = "#/entry/ref/class/rogue?s=archetypes";
const sections = (page: Page) => page.locator("#page-index-button");
const index = (page: Page) => page.locator("#page-index-panel");
const bar = (page: Page) => page.locator("#cart-bar");
const cart = (page: Page) => page.locator("#cart-panel");
const picks = (page: Page) => page.locator(".cart-items b");
const historyState = (page: Page) => page.evaluate(() => history.state);
const offset = (page: Page) => page.evaluate(() => scrollY);

test.beforeEach(async ({ page, context }) => {
  await installLibrary(page);
  await waitControlled(page);
  await context.setOffline(true);
});

// The sticky bar is already in view. Playwright's scrollIntoView before tap would move the page.
async function tap(page: Page, button: Locator) {
  const box = (await button.boundingBox())!;
  await page.touchscreen.tap(box.x + box.width / 2, box.y + box.height / 2);
}

async function dismissals(page: Page, opener: Locator, panel: Locator, pick?: string, close = opener) {
  await opener.scrollIntoViewIfNeeded();
  await afterRouteFrame(page);
  const before = page.url();
  const state = await historyState(page);
  const y = await offset(page);
  for (const how of ["Back", "Escape", "button"]) {
    await tap(page, opener);
    await expect(panel, how).toBeVisible();
    if (how === "Back") await page.goBack();
    else if (how === "Escape") await page.keyboard.press("Escape");
    else await tap(page, close);
    await expect(panel, how).toBeHidden();
    await expect(opener, how).toBeFocused();
    await expect.poll(() => historyState(page), { message: how }).toEqual(state);
    await afterRouteFrame(page);
    expect(page.url(), how).toBe(before);
    expect(Math.abs(await offset(page) - y), how).toBeLessThan(2);
    if (pick) await expect(picks(page), how).toHaveText([pick]);
  }
  await page.goBack();
  await expect(page.locator("#home-title")).toBeVisible();
}

async function openRogue(page: Page) {
  expect(corpus.entries.has("ref/class/rogue")).toBe(true);
  await page.goto(rogue);
  await expect(page.locator('[data-class-section="archetypes"]')).toBeInViewport();
  await afterRouteFrame(page);
}

test("Sections dismisses to its button and leaves one Back to Home", async ({ page }) => {
  await openRogue(page);
  expect(await offset(page)).toBeGreaterThan(1000);
  await dismissals(page, sections(page), index(page));
});

test("A phone tap on Rogue Options survives Safari moving focus before click (#1274)", async ({ page }) => {
  const start = "#/entry/ref/class/rogue";
  await page.goto(start);
  await expect(sections(page)).toBeVisible();
  await afterRouteFrame(page);
  await tap(page, sections(page));
  const panel = index(page);
  await expect(panel.locator("a[aria-current]")).toBeFocused();
  const options = panel.locator('a[href$="?s=options"]');
  await options.scrollIntoViewIfNeeded();
  await expect(options).toBeInViewport();

  // Model the default action observed on iPhone Safari. Desktop engines normally
  // focus the link itself, so their touch emulation alone misses the dismissal.
  const press = await options.evaluateHandle(link => {
    const probe = { received: false };
    window.addEventListener("mousedown", event => {
      probe.received = link.contains(event.target as Node);
      if (!event.defaultPrevented) document.getElementById("main")!.focus({ preventScroll: true });
    }, { once: true });
    return probe;
  });
  await tap(page, options);
  expect(await press.evaluate(probe => probe.received)).toBe(true);
  const destination = page.locator('[data-class-section="options"]');
  await expect(panel).toBeHidden();
  await expect(destination).toBeFocused();
  await expect(destination).toBeInViewport();
  await expect.poll(() => new URL(page.url()).hash).toBe(start + "?s=options");
  await page.goBack();
  await expect.poll(() => new URL(page.url()).hash).toBe(start);
  await expect(panel).toBeHidden();
});

test("A section jump has one Back, including a second press on the same address", async ({ page }) => {
  await openRogue(page);
  await tap(page, sections(page));
  await expect(index(page)).toBeVisible();
  await page.goBack();
  await expect(sections(page)).toBeFocused();
  await expect(index(page)).toBeHidden();
  const features = page.locator('[data-class-section="features"]');
  const jump = async () => {
    await tap(page, sections(page));
    await index(page).getByRole("link", { name: "Class features", exact: true }).tap();
    await expect(features).toBeFocused();
    await expect(features).toBeInViewport();
    await expect(index(page)).toBeHidden();
  };
  await jump();
  const state = await historyState(page);
  await page.evaluate(() => scrollBy(0, 900));
  await jump();
  await expect.poll(() => historyState(page)).toEqual(state);
  await page.goBack();
  await expect.poll(() => new URL(page.url()).hash).toBe(rogue);
  await expect(index(page)).toBeHidden();
  await page.goBack();
  await expect(page.locator("#home-title")).toBeVisible();
});

async function add(page: Page, name: string) {
  const button = page.getByRole("button", { name: `Add ${name}`, exact: true });
  await button.evaluate((el) => el.scrollIntoView({ block: "center" }));
  await button.tap();
  await expect(bar(page)).toContainText(name);
  await afterRouteFrame(page);
}

test("Back from the class cart keeps an edit made while it was open", async ({ page }) => {
  await openRogue(page);
  await add(page, "Scout");
  const scout = page.url();
  await add(page, "Thug");
  await bar(page).tap();
  await cart(page).getByRole("button", { name: "Remove Thug" }).tap();
  await expect(picks(page)).toHaveText(["Scout"]);
  await page.goBack();
  await expect(bar(page)).toBeFocused();
  await expect(cart(page)).toBeHidden();
  await expect(page).toHaveURL(scout);
  await dismissals(page, bar(page), cart(page), "Scout");
});

test("Back from the race cart preserves the trait and the place in the list", async ({ page }) => {
  expect(corpus.entries.has("ref/race/elf")).toBe(true);
  await page.goto("#/entry/ref/race/elf?a=rel-traits");
  await expect(page.locator("#rel-traits")).toBeInViewport();
  await add(page, "Arcane Focus");
  const original = page.url();
  await bar(page).tap();
  await cart(page).locator(".cart-left a").filter({ hasText: "Keen Senses" }).tap();
  await expect(page).toHaveURL(/replaces=keen-senses/);
  await expect(page.locator("#rel-traits")).toBeInViewport();
  await page.goBack();
  await expect(page).toHaveURL(original);
  await expect(cart(page)).toBeHidden();
  await dismissals(page, bar(page), cart(page), "Arcane Focus");
});

test("Forward past a closed cart cannot revert the next archetype choice", async ({ page }) => {
  await openRogue(page);
  await add(page, "Scout");
  await bar(page).tap();
  await expect(cart(page)).toBeVisible();
  await page.goBack();
  await expect(cart(page)).toBeHidden();
  await add(page, "Thug");
  const before = page.url();
  const state = await historyState(page);
  await page.goForward();
  await expect.poll(() => historyState(page)).toEqual(state);
  await afterRouteFrame(page);
  await expect(picks(page)).toHaveText(["Scout", "Thug"]);
  expect(page.url()).toBe(before);
  await page.goBack();
  await expect(page.locator("#home-title")).toBeVisible();
});

test("Choosing a section over the open cart closes both before the jump", async ({ page }) => {
  await openRogue(page);
  await add(page, "Scout");
  const before = page.url();
  const state = await historyState(page);
  await bar(page).tap();
  await expect(cart(page)).toBeVisible();
  await tap(page, sections(page));
  await index(page).locator('a[href*="s=archetypes"]').tap();
  const archetypes = page.locator('[data-class-section="archetypes"]');
  await expect(archetypes).toBeFocused();
  await expect(archetypes).toBeInViewport();
  await expect(index(page)).toBeHidden();
  await expect(cart(page)).toBeHidden();
  await expect.poll(() => historyState(page)).toEqual(state);
  await bar(page).tap();
  await expect(cart(page)).toBeVisible();
  await tap(page, sections(page));
  await index(page).getByRole("link", { name: "Class features", exact: true }).tap();
  const features = page.locator('[data-class-section="features"]');
  await expect(features).toBeFocused();
  await expect(features).toBeInViewport();
  await expect(index(page)).toBeHidden();
  await expect(cart(page)).toBeHidden();
  await expect(picks(page)).toHaveText(["Scout"]);
  await page.goBack();
  await expect(page).toHaveURL(before);
  await expect(cart(page)).toBeHidden();
  await page.goBack();
  await expect(page.locator("#home-title")).toBeVisible();
});

test("A repeated cart link scrolls to the picked trait without an extra Back", async ({ page }) => {
  expect(corpus.entries.has("ref/race/elf")).toBe(true);
  await page.goto("#/entry/ref/race/elf?a=rel-traits");
  await expect(page.locator("#rel-traits")).toBeInViewport();
  await add(page, "Darkvision");
  const original = page.url();
  const heading = page.locator("#h-pick-darkvision");
  for (let visit = 0; visit < 2; visit++) {
    await bar(page).tap();
    await cart(page).locator(".cart-items a").tap();
    await expect(heading).toBeFocused();
    await expect(heading).toBeInViewport();
    await expect(cart(page)).toBeHidden();
    if (visit === 0) {
      await page.evaluate(() => scrollBy(0, 1700));
      await expect(heading).not.toBeInViewport();
    }
  }
  await page.goBack();
  await expect(page).toHaveURL(original);
});

test("Reload and returning from Books keep edits from an open cart", async ({ page }) => {
  for (const how of ["Reload", "Books"]) {
    await openRogue(page);
    await add(page, "Scout");
    const scout = page.url();
    await add(page, "Thug");
    const state = await historyState(page);
    await bar(page).tap();
    await cart(page).getByRole("button", { name: "Remove Thug" }).tap();
    await expect(page).toHaveURL(scout);
    await expect(cart(page)).toBeVisible();
    if (how === "Reload") {
      await page.reload();
    } else {
      await page.locator('.nav-link[href="#/books"]:visible').tap();
      await expect(page.getByRole("heading", { level: 1, name: "Books", exact: true })).toBeVisible();
      await page.goBack();
    }
    await expect.poll(() => historyState(page), { message: how }).toEqual(state);
    await afterRouteFrame(page);
    await expect(page).toHaveURL(scout);
    await expect(picks(page), how).toHaveText(["Scout"]);
    await expect(cart(page), how).toBeHidden();
    if (how === "Books") {
      await page.goForward();
      await expect(page.getByRole("heading", { level: 1, name: "Books", exact: true })).toBeVisible();
      await page.goBack();
      await expect(page).toHaveURL(scout);
      await expect(picks(page)).toHaveText(["Scout"]);
      await expect.poll(() => historyState(page)).toEqual(state);
    }
    await page.goBack();
    await expect(page.locator("#home-title")).toBeVisible();
  }
});

test("A printed class cart link returns to the current Archetypes section", async ({ page }) => {
  await openRogue(page);
  await add(page, "Scout");
  const state = await historyState(page);
  await bar(page).tap();
  await cart(page).getByRole("button", { name: "Show as printed" }).tap();
  await expect.poll(() => historyState(page)).toEqual(state);
  const heading = page.locator('[data-class-section="archetypes"]');
  await page.evaluate(() => scrollTo(0, 800));
  await expect(heading).not.toBeInViewport();
  await bar(page).tap();
  await cart(page).locator(".cart-items a").tap();
  await expect(heading).toBeFocused();
  await expect(heading).toBeInViewport();
  await expect(cart(page)).toBeHidden();
  await expect.poll(() => historyState(page)).toEqual(state);
  await page.goBack();
  await expect(page.locator("#home-title")).toBeVisible();
});

test("Legal sections keep their own headings at the shared address", async ({ page }) => {
  await page.goto("#/legal");
  await expect(sections(page)).toBeVisible();
  const state = await historyState(page);
  await tap(page, sections(page));
  await index(page).getByRole("link", { name: "Dataset", exact: true }).tap();
  await expect(index(page)).toBeHidden();
  await expect.poll(() => historyState(page)).toEqual(state);
  await expect(page.locator("#dataset")).toBeFocused();
  await expect(page.locator("#dataset")).toBeInViewport();
  await expect(page).toHaveURL(/#\/legal$/);
  await page.goBack();
  await expect(page.locator("#home-title")).toBeVisible();
});

test("The current top row returns focus to Sections with or without a cart", async ({ page }) => {
  for (const name of ["Wizard", "Rogue"]) {
    const id = "ref/class/" + name.toLowerCase();
    expect(corpus.entries.has(id)).toBe(true);
    await page.goto("#/entry/" + id);
    await expect(sections(page)).toBeVisible();
    await afterRouteFrame(page);
    if (name === "Rogue") await add(page, "Scout");
    else await page.evaluate(() => scrollTo(0, 1500));
    const state = await historyState(page);
    if (name === "Rogue") {
      await bar(page).tap();
      await expect(cart(page)).toBeVisible();
    }
    await tap(page, sections(page));
    await index(page).getByRole("link", { name, exact: true }).tap();
    await expect(index(page)).toBeHidden();
    await expect(cart(page)).toBeHidden();
    await expect.poll(() => historyState(page)).toEqual(state);
    await expect.poll(() => offset(page)).toBe(0);
    await expect(sections(page)).toBeFocused();
    await page.goBack();
    await expect(page.locator("#home-title")).toBeVisible();
  }
});

test("Wide cart and Sections stay visible and add no history", async ({ page }) => {
  await openRogue(page);
  await add(page, "Scout");
  await bar(page).tap();
  await expect(cart(page)).toBeVisible();
  await page.setViewportSize({ width: 1280, height: 900 });
  await expect(bar(page)).toBeHidden();
  await expect(sections(page)).toBeHidden();
  await expect(index(page)).toBeVisible();
  await expect(cart(page)).toBeVisible();
  await expect(bar(page)).toHaveAttribute("aria-expanded", "false");
  await page.goBack();
  await expect(page.locator("#home-title")).toBeVisible();
});

test.describe("iOS install guide", () => {
  test.use({ userAgent: "Mozilla/5.0 (iPhone; CPU iPhone OS 17_4 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/17.4 Mobile/15E148 Safari/604.1" });

  test("Back, Escape and Done return to the Install button in About", async ({ page }) => {
    await page.goto("#/settings/about");
    const opener = page.getByRole("button", { name: "Install as an app", exact: true });
    const dialog = page.getByRole("dialog", { name: "Add Cast Iron to your Home Screen" });
    await expect(opener).toBeVisible();
    await dismissals(page, opener, dialog, undefined, dialog.getByRole("button", { name: "Done" }));
  });
});
