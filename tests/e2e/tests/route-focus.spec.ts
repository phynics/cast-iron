import { installedTest as test, expect, type Locator, type Page } from "./fixtures";
import { installLibrary } from "./helpers";

/**
 * The frame that a route change schedules to move focus to <main> (#419) yields to a control the
 * reader focused after the navigation began, and a newer navigation cancels an older frame.
 * Decision: docs/decisions/2026-11-17-route-focus-move-yields-to-the-reader.md.
 *
 * Both tests act inside a `hashchange` listener that the page adds after the app's own, so the
 * app's effect has already scheduled its frame when the listener runs. That makes the race
 * deterministic instead of a matter of how fast the host is.
 */

const frames = (page: Page, count = 3) =>
  page.evaluate(
    (count) =>
      new Promise<void>((done) => {
        const tick = (left: number) => (left === 0 ? done() : requestAnimationFrame(() => tick(left - 1)));
        tick(count);
      }),
    count,
  );

test("A control focused after the navigation keeps focus when the frame fires", async ({ page }) => {
  await installLibrary(page);
  await page.goto("#/");
  await expect(page.getByRole("link", { name: "Legal and attribution" })).toBeVisible();
  await frames(page);

  await page.evaluate(() => {
    window.addEventListener(
      "hashchange",
      () => document.querySelector<HTMLElement>("footer a[href*='legal']")?.focus(),
      { once: true },
    );
    location.hash = "#/books";
  });
  await expect(page.getByRole("heading", { level: 1, name: /books/i })).toBeVisible();
  await frames(page);
  await page.waitForTimeout(100);

  await expect(page.getByRole("link", { name: "Legal and attribution" })).toBeFocused();
  expect(await page.evaluate(() => document.activeElement?.id)).not.toBe("main");
});

/** Counts the calls that put focus on <main> and the calls that scroll the window, from now on. */
const spyOnMoves = (page: Page) =>
  page.evaluate(() => {
    const w = window as unknown as { moves: { main: number; scroll: number } };
    w.moves = { main: 0, scroll: 0 };
    const focus = HTMLElement.prototype.focus;
    HTMLElement.prototype.focus = function (this: HTMLElement, ...args: Parameters<HTMLElement["focus"]>) {
      if (this.id === "main") w.moves.main += 1;
      return focus.apply(this, args);
    };
    const scrollTo = window.scrollTo.bind(window);
    window.scrollTo = ((...args: unknown[]) => {
      w.moves.scroll += 1;
      return (scrollTo as (...a: unknown[]) => void)(...args);
    }) as typeof window.scrollTo;
  });
const moves = (page: Page) =>
  page.evaluate(() => (window as unknown as { moves: { main: number; scroll: number } }).moves);

// Each start has a known focus that is not <main>: nothing, or a link that stays on the page.
for (const start of ["nothing focused", "a footer link focused"]) {
  test(`With ${start}, the route change still moves focus to <main>`, async ({ page }) => {
    await installLibrary(page);
    await page.goto("#/");
    await expect(page.getByRole("link", { name: "Legal and attribution" })).toBeVisible();
    await frames(page);
    await page.evaluate((start) => {
      const active = document.activeElement as HTMLElement | null;
      if (start === "nothing focused") active?.blur();
      else document.querySelector<HTMLElement>("footer a[href*='legal']")?.focus();
    }, start);
    const before = await page.evaluate(() => document.activeElement?.id ?? document.activeElement?.tagName);
    expect(before).not.toBe("main");
    await spyOnMoves(page);

    await page.evaluate(() => {
      location.hash = "#/books";
    });
    await expect(page.locator("main#main")).toBeFocused();
    expect((await moves(page)).main).toBe(1);
  });
}

async function holdFrames(page: Page) {
  // Hold the animation frames, so that the order is the test's and not the host's.
  await page.evaluate(() => {
    const w = window as unknown as {
      held: FrameRequestCallback[];
      release: () => void;
    };
    const original = window.requestAnimationFrame.bind(window);
    w.held = [];
    window.requestAnimationFrame = (callback) => w.held.push(callback);
    w.release = () => {
      window.requestAnimationFrame = original;
      const callbacks = w.held.splice(0);
      for (const callback of callbacks) callback(performance.now());
    };
  });
}

async function releaseFrames(page: Page) {
  await page.evaluate(() => (window as unknown as { release: () => void }).release());
}

test("A newer navigation cancels the focus move and the scroll of an older one", async ({ page }) => {
  await installLibrary(page);
  await page.goto("#/");
  await frames(page);
  await spyOnMoves(page);
  await holdFrames(page);
  const held = () => page.evaluate(() => (window as unknown as { held: unknown[] }).held.length);

  // Books is processed and its frame is waiting.
  await page.evaluate(() => {
    location.hash = "#/books";
  });
  await expect(page.getByRole("heading", { level: 1, name: "Books" })).toBeVisible();
  const afterBooks = await held();
  expect(afterBooks).toBeGreaterThan(0);

  // Settings is processed and queued its own frame behind the first.
  await page.evaluate(() => {
    location.hash = "#/settings";
  });
  await expect(page.getByRole("heading", { level: 1, name: "Settings" })).toBeVisible();
  expect(await held()).toBeGreaterThan(afterBooks);
  expect(await moves(page)).toEqual({ main: 0, scroll: 0 });

  // Release the frames in the order they were queued: only the latest navigation acts.
  await releaseFrames(page);
  await expect(page.locator("main#main")).toBeFocused();
  await frames(page);
  expect(await moves(page)).toEqual({ main: 1, scroll: 1 });
});

// The route level replaces a page instead of patching it (decision
// docs/decisions/2026-11-23-page-views-are-replaced-not-patched.md). Two entries are the same kind of
// page, so this is the case where the old page's nodes could be reused: nothing the reader did on
// the first entry may show on the second, and focus and scroll are those of a new page.
test("From one entry to another the page is new: focus on <main>, the top, and no disclosure carried over", async ({ page }) => {
  await installLibrary(page);
  const openDisclosures = () => page.locator("main details[open]").count();
  const title = page.getByTestId("entry-title");
  // "Mentioned in" is open too, and renders only when its index has loaded, after the title.
  const backlinks = page.locator("#entry-backlinks");

  // What the second entry looks like when it is opened on its own.
  await page.goto("#/entry/ref/feat/mobility");
  await expect(title).toHaveText("Mobility");
  await expect(backlinks).toBeVisible();
  await frames(page);
  const fresh = await openDisclosures();

  await page.goto("#/entry/ref/feat/dodge");
  await expect(title).toHaveText("Dodge");
  await frames(page);
  // Open every disclosure of the first entry, focus a link in it, and scroll down.
  const closed = page.locator("main details:not([open]) > summary");
  for (let left = await closed.count(); left > 0; left -= 1) await closed.first().click();
  expect(await openDisclosures()).toBeGreaterThan(0);
  await page.locator("main article a[href]").first().focus();
  await page.evaluate(() => window.scrollTo(0, document.body.scrollHeight));

  await page.evaluate(() => {
    location.hash = "#/entry/ref/feat/mobility";
  });
  await expect(title).toHaveText("Mobility");
  await expect(page.locator("main#main")).toBeFocused();
  await expect(backlinks).toBeVisible();
  await frames(page);
  expect(await page.evaluate(() => window.scrollY)).toBe(0);
  expect(await openDisclosures()).toBe(fresh);
});

test("Navigating from a scrolled page to a redirected route still opens at the top", async ({ page }) => {
  await installLibrary(page);
  await page.goto("#/entry/ref/class/wizard");
  await expect(page.getByTestId("entry-title")).toHaveText("Wizard");
  await frames(page);
  await page.evaluate(() => window.scrollTo(0, 1500));
  expect(await page.evaluate(() => window.scrollY)).toBeGreaterThan(500);

  // `#/browse/source/core-rulebook` redirects via `route::replace` to `#/browse/book/core-rulebook`.
  await page.evaluate(() => {
    location.hash = "#/browse/source/core-rulebook";
  });
  await expect(page.getByRole("heading", { level: 1, name: "Core Rulebook" })).toBeVisible();
  await frames(page);
  expect(await page.evaluate(() => window.scrollY)).toBe(0);
});

// Queue all changes in one turn and deliver every hashchange before releasing the frames.
// The first matching URL need not be the last event (Books → Settings → Books).
async function queuedLinks(page: Page, hashes: string[]) {
  await holdFrames(page);
  const before = await moves(page);
  await page.evaluate(async (hashes) => {
    const nav = document.querySelector('nav[aria-label="Primary"]')!;
    const changed = new Promise<void>((resolve) => {
      let remaining = hashes.length;
      function onChange() {
        if (--remaining === 0) {
          window.removeEventListener("hashchange", onChange);
          resolve();
        }
      }
      window.addEventListener("hashchange", onChange);
    });
    for (const hash of hashes) {
      const link = nav.querySelector<HTMLAnchorElement>(`a[href="${hash}"]`);
      if (link) {
        link.focus({ preventScroll: true });
        link.click();
      } else {
        location.hash = hash;
      }
    }
    await changed;
  }, hashes);
  await releaseFrames(page);
  await frames(page);
  const after = await moves(page);
  expect(after.scroll - before.scroll).toBe(1);
  expect(after.main - before.main).toBe(hashes.at(-1) === "#/books" ? 1 : 0);
  expect(await page.evaluate(() => window.scrollY)).toBe(0);
}

async function scrolledWizard(page: Page) {
  await page.goto("#/entry/ref/class/wizard");
  await expect(page.getByTestId("entry-title")).toHaveText("Wizard");
  await frames(page);
  await page.evaluate(() => window.scrollTo(0, 1500));
  await frames(page);
  expect(await page.evaluate(() => window.scrollY)).toBe(1500);
}

test("Queued links open Books once at the top on desktop and mobile (#778)", async ({ page }) => {
  await installLibrary(page);
  await spyOnMoves(page);
  for (const width of [1280, 390]) {
    await page.setViewportSize({ width, height: 844 });
    for (const links of [["#/settings", "#/books"], ["#/books", "#/settings", "#/books"]]) {
      await scrolledWizard(page);
      await queuedLinks(page, links);
      await expect(page.getByRole("heading", { level: 1, name: "Books" })).toBeInViewport();
      await expect(page.locator("main#main")).toBeFocused();
    }
  }
});

test("Repeated Search in a burst scrolls once and typing keeps focus (#778)", async ({ page }) => {
  await installLibrary(page);
  await spyOnMoves(page);
  await scrolledWizard(page);
  const search = "#/search?q=fire";
  await queuedLinks(page, [search, "#/settings", search]);
  const input = page.locator("#search-input");
  await expect(input).toBeFocused();
  const before = await moves(page);
  await input.fill("fireball");
  await expect(page).toHaveURL(/#\/search\?q=fireball$/);
  await frames(page);
  await expect(input).toBeFocused();
  expect(await moves(page)).toEqual(before);
});

test("Two Books history entries with the same URL restore independent offsets (#778)", async ({ page }) => {
  await installLibrary(page);
  await page.goto("#/books");
  const books = page.getByRole("heading", { level: 1, name: "Books" });
  await expect(books).toBeVisible();
  await frames(page);
  await page.evaluate(() => window.scrollTo(0, 900));
  await frames(page);
  await spyOnMoves(page);
  await queuedLinks(page, ["#/settings", "#/books"]);
  await page.evaluate(() => window.scrollTo(0, 400));
  await frames(page);

  for (const [direction, offset] of [["goBack", 900], ["goForward", 400]] as const) {
    await page[direction]();
    await expect(page.getByRole("heading", { level: 1, name: "Settings" })).toBeVisible();
    await frames(page);
    await page[direction]();
    await expect(books).toBeVisible();
    await frames(page);
    expect(await page.evaluate(() => window.scrollY)).toBe(offset);
  }
});

test("A scroll that the browser makes before the app handles Back or Forward leaves both offsets alone (#941)", async ({ page }) => {
  await installLibrary(page);
  await page.goto("#/books");
  const books = page.getByRole("heading", { level: 1, name: "Books" });
  await expect(books).toBeVisible();
  await frames(page);
  await page.evaluate(() => window.scrollTo(0, 900));
  await frames(page);
  await scrolledWizard(page);
  // The browser restores an offset by itself, and its scroll event can come before `hashchange`,
  // while the old page is on screen. Force that order: `popstate` always comes first.
  await page.evaluate(() => window.addEventListener("popstate", () => {
    window.scrollTo(0, 200);
    window.dispatchEvent(new Event("scroll"));
  }));

  for (const [direction, title, offset] of [
    ["goBack", books, 900],
    ["goForward", page.getByTestId("entry-title"), 1500],
    ["goBack", books, 900],
  ] as const) {
    await page[direction]();
    await expect(title).toBeVisible();
    await expect.poll(() => page.evaluate(() => window.scrollY)).toBe(offset);
  }
});

// A choice in a filter menu adds a history entry and keeps the page.
interface ListWithChoices {
  list: string;
  address: string;
  menu: RegExp;
  choices: RegExp[];
  /** The order to take after each choice: a history entry of its own. */
  orders?: string[];
  /** Where the reader scrolls to after each choice. */
  places?: number[];
}
const listsWithChoices: ListWithChoices[] = [
  { list: "Feats", address: "#/browse/kind/feat", menu: /^Type: /, choices: [/^Type Teamwork, /, /^Type General, /] },
  { list: "a spell list", address: "#/spells/Wizard", menu: /^School: /, choices: [/^School Evocation, /, /^School Conjuration, /] },
  // The first list is short, with every CR group open. The second has more than 200 rows: closed
  // groups and a jump bar, so it is a shorter page (#910). Both are far from the limit (116 and
  // 358 creatures in corpus v0.1.80).
  { list: "Creatures by CR", address: "#/browse/kind/creature", menu: /^Type: /, choices: [/^Type Plant, /, /^Type Undead, /], orders: ["Highest CR", "Lowest CR"], places: [1000, 1200] },
];
for (const { list, address, menu, choices, orders, places = [1500, 2000] } of listsWithChoices) {
  test(`Back to ${list} with a choice returns to the reader's place, and a choice does not move the page (#945)`, async ({ page }) => {
    await installLibrary(page);
    await page.goto(address);
    // The browser's own restore can come after the app's scroll and hide a wrong one.
    await page.evaluate(() => { history.scrollRestoration = "manual"; });
    const main = page.locator("main#main");
    const offset = () => page.evaluate(() => Math.round(window.scrollY));
    await main.getByRole("button", { name: menu }).click();
    for (const [i, choice] of choices.entries()) {
      const row = main.getByRole("checkbox", { name: choice });
      await row.scrollIntoViewIfNeeded();
      await frames(page);
      const before = await offset();
      await row.click();
      await expect(row).toBeChecked();
      await frames(page);
      expect(await offset()).toBe(before);

      if (orders) {
        const order = main.getByRole("combobox", { name: "Sort", exact: true });
        await order.scrollIntoViewIfNeeded();
        await frames(page);
        const before = await offset();
        await order.selectOption({ label: orders[i] });
        await expect(page).toHaveURL(/&sort=cr/);
        await expect(main.locator(".letter-head").first()).toContainText("CR ");
        await expect(main.getByRole("navigation", { name: "Jump to challenge rating" })).toHaveCount(i);
        await frames(page);
        expect(await offset()).toBe(before);
      }

      const place = places[i];
      await page.evaluate((y) => window.scrollTo(0, y), place);
      await frames(page);
      expect(await offset()).toBe(place);
      const chosen = page.url();
      await page.evaluate(() => { location.hash = "#/legal"; });
      await expect(page.getByRole("heading", { level: 1, name: /legal/i })).toBeVisible();
      await frames(page);
      await page.goBack();
      await expect(page).toHaveURL(chosen);
      await expect(main.getByRole("button", { name: menu })).toBeVisible();
      await frames(page);
      await expect.poll(offset).toBe(place);
      await main.getByRole("button", { name: menu }).click();
    }
  });
}

/** Opens an address, scrolls to `place`, opens the first link in view that matches, and goes Back. */
async function leaveAndReturn(page: Page, address: string, place: number, link: string) {
  await page.goto(address);
  // The browser's own restore can come after the app's scroll and hide a wrong one.
  await page.evaluate(() => { history.scrollRestoration = "manual"; });
  await expect(page.locator(`main ${link}`).nth(5)).toBeVisible();
  await frames(page, 6);
  await page.evaluate((y) => window.scrollTo(0, y), place);
  await frames(page);
  expect(await page.evaluate(() => Math.round(window.scrollY))).toBe(place);
  await page.evaluate(() => { location.hash = "#/legal"; });
  await expect(page.getByRole("heading", { level: 1, name: /legal/i })).toBeVisible();
  await frames(page);
  await page.goBack();
}

for (const { name, address, link } of [
  { name: "search results", address: "#/search?q=dragon", link: ".results a[href*='#/entry/']" },
  { name: "filtered search results", address: "#/search?q=dragon&kind=feat", link: ".results a[href*='#/entry/']" },
  { name: "a letter page", address: "#/browse/kind/spell?l=C", link: ".entry-list a" },
  { name: "a CR group of the creature list", address: "#/browse/kind/creature?sort=cr&l=5", link: ".entry-list a" },
]) {
  test(`Back to ${name} returns to the reader's place (#946, #949)`, async ({ page }) => {
    await installLibrary(page);
    await leaveAndReturn(page, address, 1500, link);
    await expect(page.locator(`main ${link}`).nth(5)).toBeVisible();
    // The late scroll and the focus call each come within two frames of the rows.
    await frames(page, 6);
    await expect.poll(() => page.evaluate(() => Math.round(window.scrollY))).toBe(1500);
    // The search field takes the focus without moving the page.
    if (address.startsWith("#/search")) await expect(page.locator("#search-input")).toBeFocused();
  });
}

test("A reader who scrolls before the search results are back is not moved (#949)", async ({ page }) => {
  await installLibrary(page);
  // Scroll the page when it is back and its results are not, whatever the speed of the host.
  await page.evaluate(() => {
    const w = window as unknown as { readerScrolled: number };
    w.readerScrolled = 0;
    const scrollTo = window.scrollTo.bind(window);
    window.scrollTo = ((...args: unknown[]) => {
      (scrollTo as (...a: unknown[]) => void)(...args);
      if (args[1] === 1500 && !document.querySelector(".results a[href*='#/entry/']")) {
        w.readerScrolled += 1;
        // After the app's frame, and before anything else can run.
        queueMicrotask(() => scrollTo(0, 20));
      }
    }) as typeof window.scrollTo;
  });
  const link = ".results a[href*='#/entry/']";
  await leaveAndReturn(page, "#/search?q=dragon", 1500, link);
  await expect(page.locator(`main ${link}`).nth(5)).toBeVisible();
  await frames(page, 6);
  expect(await page.evaluate(() => (window as unknown as { readerScrolled: number }).readerScrolled)).toBe(1);
  expect(await page.evaluate(() => Math.round(window.scrollY))).toBe(20);
});

test("Back to an address that names a place returns to the offset, and a new visit goes to the place (#956)", async ({ page }) => {
  await installLibrary(page);
  await page.goto("#/entry/ref/class/wizard?s=features");
  const features = page.locator('[data-class-section="features"]');
  const top = () => features.evaluate((el) => Math.round(el.getBoundingClientRect().top));
  const offset = () => page.evaluate(() => Math.round(window.scrollY));
  await expect(features).toBeInViewport();
  await expect(page.locator(".opt-rows > li").first()).toBeAttached();
  await frames(page);
  const start = await offset();

  const left = start + 1200;
  await page.evaluate((y) => window.scrollTo(0, y), left);
  await frames(page);
  expect(await offset()).toBe(left);
  await page.goto("#/settings");
  await expect(page.getByRole("heading", { level: 1, name: "Settings" })).toBeVisible();
  await page.goBack();
  await expect(features).toBeAttached();
  await expect.poll(offset).toBe(left);
  await expect.poll(top).toBeLessThan(-900);

  // The same address in a new history entry opens at the section.
  await page.goto("#/settings");
  await expect(page.getByRole("heading", { level: 1, name: "Settings" })).toBeVisible();
  await page.goto("#/entry/ref/class/wizard?s=features");
  await expect(features).toBeInViewport();
  await expect.poll(top).toBeGreaterThan(-5);
});

test("Back after an On this page jump opens the contents again at the row that was left (#971)", async ({ page }) => {
  await installLibrary(page);
  await page.goto("#/entry/ref/carried/ultimate-magic/rules/words-of-power/effect-words");
  const contents = page.locator("details.article-contents");
  await contents.locator("summary").click();
  await expect(contents).toHaveJSProperty("open", true);
  const link = contents.getByRole("link").nth(12);
  await link.evaluate((el) => el.scrollIntoView({ block: "center" }));
  await frames(page);
  const offset = () => page.evaluate(() => Math.round(window.scrollY));
  const left = await offset();
  await link.click();
  await expect(page).toHaveURL(/[?&]a=/);
  await frames(page);
  await page.goBack();
  await expect(contents).toHaveJSProperty("open", true);
  await expect.poll(offset).toBe(left);
  await expect(link).toBeInViewport();
});

test("Back to an entry opens the lists that were open, at the row that was left (#971)", async ({ page }) => {
  // The page scrolls here. On a wide screen the list is a panel with a scroll of its own.
  await page.setViewportSize({ width: 390, height: 844 });
  await installLibrary(page);
  await page.goto("#/entry/ref/feat/power-attack");
  const leads = page.locator('section[aria-labelledby="rel-leads"]');
  const from = page.locator("#entry-backlinks");
  const more = leads.locator("details.backlink-more");
  await expect(from).toBeAttached();
  await from.locator("> summary").click();
  await more.locator("> summary").click();
  const row = more.locator("li a").nth(20);
  await row.evaluate((el) => el.scrollIntoView({ block: "center" }));
  await frames(page);
  const offset = () => page.evaluate(() => Math.round(window.scrollY));
  const left = await offset();
  await row.click();
  await expect(page).not.toHaveURL(/feat\/power-attack$/);
  await expect(page.getByTestId("entry-title")).toBeVisible();
  await frames(page);
  await page.goBack();
  await expect(from).toHaveJSProperty("open", true);
  await expect(more).toHaveJSProperty("open", true);
  await expect(row).toBeInViewport();
  await expect.poll(offset).toBe(left);
  // The page is held at the offset only until the reader scrolls: then the browser anchors again.
  const anchoring = () => page.evaluate(() => getComputedStyle(document.documentElement).overflowAnchor);
  expect(await anchoring()).toBe("none");
  await page.evaluate(() => window.scrollBy(0, 200));
  await expect.poll(anchoring).toBe("auto");
});

/** Where the top of `row` stands in the view. */
const inView = (row: Locator) => row.evaluate((el) => Math.round(el.getBoundingClientRect().top));

test("Back to a class page finds the race that was tapped, with the late rows above it (#1033)", async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 });
  await installLibrary(page);
  await page.goto("#/entry/ref/class/wizard");
  const race = page.locator(".fcb-list > li").filter({ hasText: "Half-Elf" }).getByRole("link").first();
  await expect(race).toBeAttached();
  await expect(page.locator(".opt-row").first()).toBeAttached();
  await race.evaluate((el) => el.scrollIntoView({ block: "center" }));
  await frames(page);
  const left = await inView(race);
  await race.click();
  await expect(page.getByTestId("entry-title")).toHaveText("Half-Elf");
  // The rows of another class push those of this one out of memory, so that they come late.
  await page.goto("#/entry/ref/class/rogue");
  await expect(page.getByTestId("entry-title")).toHaveText(/Rogue/);
  await expect(page.locator(".fcb-list > li").first()).toBeAttached();
  await expect(page.locator(".opt-row").first()).toBeAttached();
  await page.goBack();
  await expect(page.getByTestId("entry-title")).toHaveText("Half-Elf");
  await page.goBack();
  await expect(page.getByTestId("entry-title")).toHaveText(/Wizard/);
  await expect(page.locator(".opt-row").first()).toBeAttached();
  await expect(race).toBeAttached();
  await frames(page, 10);
  expect(Math.abs((await inView(race)) - left)).toBeLessThanOrEqual(2);
});

test("A return over many entries finds the row that was left on a race page (#1033)", async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 });
  await installLibrary(page);
  await page.goto("#/entry/ref/race/elf");
  await expect(page.getByTestId("entry-title")).toHaveText("Elf");
  // The texts of the traits come after the first paint: the place is final only with them.
  await expect(page.locator(".race-traits > li").first()).toHaveText(/: \S/);
  const row = page.locator("article.entry .rich a:visible").last();
  await expect(row).toBeAttached();
  await frames(page, 10);
  await row.evaluate((el) => el.scrollIntoView({ block: "center" }));
  await frames(page);
  const left = await inView(row);
  // Entries of many kinds, so that the shards of the race page leave memory.
  const others = ["class/rogue", "class/wizard", "class/cleric", "feat/dodge", "spell/fireball", "race/dwarf", "class/fighter", "feat/power-attack", "spell/shield", "class/arcanist"];
  for (const other of others) {
    await page.goto(`#/entry/ref/${other}`);
    await expect(page.getByTestId("entry-title")).not.toHaveText("Elf");
    await frames(page, 5);
  }
  await page.evaluate((steps) => history.go(-steps), others.length);
  await expect(page.getByTestId("entry-title")).toHaveText("Elf");
  await expect(row).toBeAttached();
  await frames(page, 20);
  expect(Math.abs((await inView(row)) - left)).toBeLessThanOrEqual(2);
});
