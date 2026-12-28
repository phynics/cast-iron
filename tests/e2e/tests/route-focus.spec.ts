import { installedTest as test, expect, type Locator, type Page } from "./fixtures";
import { homeCategories, homeStars, installLibrary, searchKind } from "./helpers";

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
  { list: "Feats", address: "#/browse/kind/feat", menu: /^Choose several$/, choices: [/^Type Teamwork, /, /^Type General, /] },
  { list: "a spell list", address: "#/spells/Wizard", menu: /^School: /, choices: [/^School Evocation, /, /^School Conjuration, /] },
  // The first list is short, with every CR group open. The second has more than 200 rows: closed
  // groups and a jump bar, so it is a shorter page (#910). Both are far from the limit (116 and
  // 358 creatures in corpus v0.1.80).
  { list: "Creatures by CR", address: "#/browse/kind/creature", menu: /^Choose several$/, choices: [/^Type Plant, /, /^Type Undead, /], orders: ["Highest CR", "Lowest CR"], places: [1000, 1200] },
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

test("A reader who scrolls before the search results are back is not moved (#949)", async ({ page, browserName }) => {
  await installLibrary(page);
  const address = "#/search?q=dragon";
  const link = ".results a[href*='#/entry/']";
  const place = 1500;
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

  // Hold the paint yield in ensure_index until the reader has scrolled. The app now
  // waits for the results before restoring the offset, so there is no early scrollTo to intercept.
  const resume = await page.evaluateHandle(address => {
    const schedule = window.setTimeout;
    const queued: (() => void)[] = [];
    window.setTimeout = ((callback: TimerHandler, ms?: number, ...args: unknown[]) => {
      if (ms === 0 && location.hash === address && typeof callback === "function") {
        queued.push(() => callback(...args));
        return -1;
      }
      return schedule(callback, ms, ...args);
    }) as typeof window.setTimeout;
    return () => {
      window.setTimeout = schedule;
      for (const run of queued) run();
    };
  }, address);
  await page.goBack();
  await expect(page.locator(".results-region[data-search-loading]")).toBeAttached();
  await frames(page);
  await expect(page.locator("html")).toHaveAttribute("data-restoring", "");
  await expect(page.locator(link)).toHaveCount(0);
  await page.evaluate(() => {
    document.body.dispatchEvent(new WheelEvent("wheel", { deltaY: 100, bubbles: true }));
    window.scrollTo(0, 20);
  });
  expect(await page.evaluate(() => Math.round(window.scrollY))).toBe(20);
  await resume.evaluate(run => run());
  await expect(page.locator(`main ${link}`).nth(5)).toBeVisible();
  await frames(page, 6);
  const now = await page.evaluate(() => Math.round(window.scrollY));
  // WebKit keeps the first row in its place when it replaces the lines of the wait, which are 8 px
  // higher. The app scrolls nothing.
  if (browserName === "webkit") expect(Math.abs(now - 20)).toBeLessThanOrEqual(8);
  else expect(now).toBe(20);
  // The reader took no link, so the search field takes the focus, also without moving the page.
  await expect(page.locator("#search-input")).toBeFocused();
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

test("Back after a jump from the index returns to the place that was left (#971)", async ({ page }) => {
  await installLibrary(page);
  await page.goto("#/entry/ref/carried/ultimate-magic/rules/words-of-power/effect-words");
  const link = page.locator("#page-index-panel").getByRole("link").nth(12);
  await expect(link).toBeVisible();
  await page.evaluate(() => scrollTo(0, 700));
  await frames(page);
  const offset = () => page.evaluate(() => Math.round(window.scrollY));
  const left = await offset();
  await link.click();
  await expect(page).toHaveURL(/[?&]a=/);
  await frames(page);
  await page.goBack();
  await expect.poll(offset).toBe(left);
});

/** Where the top of `row` stands in the view. */
const inView = (row: Locator) => row.evaluate((el) => el.getBoundingClientRect().top);

/**
 * Presses `row` and returns where its top stood in the view at that moment. A place that is read
 * before the press can be old: rows above it still get their page numbers.
 */
async function leaveBy(page: Page, row: Locator) {
  await row.evaluate((el) => {
    addEventListener("click", () => {
      (window as unknown as { pressedAt: number }).pressedAt = el.getBoundingClientRect().top;
    }, { capture: true, once: true });
  });
  await row.click();
  return page.evaluate(() => (window as unknown as { pressedAt: number }).pressedAt);
}

/** The row stands where it stood, now and when the page has had time to move it again. */
async function expectInPlace(page: Page, row: Locator, left: number) {
  await expect(row).toBeAttached();
  const off = async () => Math.abs((await inView(row)) - left);
  await expect.poll(off).toBeLessThanOrEqual(2);
  await frames(page, 20);
  expect(await off()).toBeLessThanOrEqual(2);
}

/** Opens entries of many kinds, so that the rows of the page before leave memory and come late on Back. */
async function openOthers(page: Page) {
  const others = ["class/rogue", "race/dwarf", "class/cleric", "feat/dodge", "spell/shield", "class/fighter", "feat/toughness", "class/arcanist", "spell/bless"];
  for (const other of others) {
    await page.evaluate((other) => { location.hash = `#/entry/ref/${other}`; }, other);
    await expect(page).toHaveURL(new RegExp(`${other}$`));
    await expect(page.locator("article.entry .rich").first()).toBeVisible();
    await frames(page, 5);
  }
  return others.length;
}

// One table for every kind of page that Back can return to (#1033). The row is compared with where
// it stood in the view: an offset that is right on a page of another height shows another row.
interface PageKind {
  kind: string;
  address: string;
  /** The link that the reader leaves by. */
  row: (page: Page) => Locator;
  /** The rows that the page draws late are there. */
  late?: string;
  /** What the reader opens before. */
  open?: string[];
}
const pageKinds: PageKind[] = [
  { kind: "class page", address: "#/entry/ref/class/wizard", late: ".opt-row", row: (page) => page.locator(".fcb-list > li").filter({ hasText: "Half-Elf" }).getByRole("link").first() },
  { kind: "race page", address: "#/entry/ref/race/elf", late: ".alt-rows .alt-row", row: (page) => page.locator("article.entry .rich a:visible").last() },
  {
    kind: "feat with open lists",
    address: "#/entry/ref/feat/power-attack",
    open: ["#entry-backlinks > summary", 'section[aria-labelledby="rel-leads"] details.backlink-more > summary'],
    row: (page) => page.locator('section[aria-labelledby="rel-leads"] details.backlink-more li a').nth(20),
  },
  { kind: "spell", address: "#/entry/ref/spell/wish", row: (page) => page.locator("article.entry a:visible").last() },
  { kind: "kind list", address: "#/browse/kind/feat?l=P", row: (page) => page.locator("main .entry-list a").nth(60) },
  { kind: "short kind list", address: "#/browse/kind/class", row: (page) => page.locator("main .entry-list a").nth(40) },
  {
    kind: "kind list with an open fold",
    address: "#/browse/kind/racial_trait?l=A",
    open: ["main .source-variants >> nth=1 >> summary"],
    row: (page) => page.locator("main .source-variants[open] a").last(),
  },
  {
    kind: "feat chains",
    address: "#/feats/chains",
    open: [
      ".chain-heads >> nth=0 >> button >> nth=0",
      ".chain-pane > ul > .chain-branch > details > summary >> nth=-1",
    ],
    row: (page) => page.locator(".chain-pane .chain-branch:has(> details[open]) > .chain-open").first(),
  },
  { kind: "spell list", address: "#/spells/Wizard", row: (page) => page.locator("main .spell-name").nth(200) },
  // The first visit to an entry puts `Continue reading` above the rows.
  { kind: "book page", address: "#/browse/book/core-rulebook?kind=item", row: (page) => page.locator("ul.book-rows > li > a").nth(300) },
  { kind: "chapter page", address: "#/browse/book/core-rulebook/combat", row: (page) => page.locator("main .chapter-head a").nth(20) },
  { kind: "search", address: "#/search?q=dragon", row: (page) => page.locator(".results a[href*='#/entry/']").nth(15) },
  { kind: "Home", address: "#/", row: (page) => homeCategories(page).last() },
];
for (const { kind, address, row: rowOf, late, open = [] } of pageKinds) {
  test(`Back to the ${kind} finds the row that was left, and its link has the focus (#1033)`, async ({ page }) => {
    // The page scrolls here. On a wide screen some lists are panels with a scroll of their own.
    await page.setViewportSize({ width: 390, height: 844 });
    await installLibrary(page);
    await page.goto(address);
    if (late) await expect(page.locator(late).first()).toBeAttached();
    for (const summary of open) await page.locator(summary).click();
    const row = rowOf(page);
    await expect(row).toBeAttached();
    await frames(page, 10);
    await row.evaluate((el) => el.scrollIntoView({ block: "center" }));
    await frames(page);
    const here = page.url();
    const left = await leaveBy(page, row);
    await expect(page).not.toHaveURL(here);
    await frames(page, 5);

    // Straight back, and then over many pages.
    await page.goBack();
    await expect(page).toHaveURL(here);
    await expectInPlace(page, row, left);
    await expect(row).toBeFocused();
    const again = await leaveBy(page, row);
    await expect(page).not.toHaveURL(here);
    const steps = await openOthers(page);
    await page.evaluate((steps) => history.go(-steps - 1), steps);
    await expect(page).toHaveURL(here);
    await expectInPlace(page, row, again);
    await expect(row).toBeFocused();
    // A mouse or a finger sees no ring.
    expect(await row.evaluate((el) => el.matches(":focus-visible"))).toBe(false);
    // The reader scrolls on. The page follows, and the browser anchors again and moves nothing itself.
    await page.evaluate(() => window.scrollBy(0, -40));
    await expect.poll(() => page.evaluate(() => getComputedStyle(document.documentElement).overflowAnchor)).toBe("auto");
    await expectInPlace(page, row, again + 40);
  });
}

test("Back to another part of the same book page finds the row that was left far down a long list (#1033)", async ({ page }) => {
  // A wide book keeps its links beside the list. On a phone the sticky Section button opens them.
  for (const width of [390, 1280]) {
    const row = await farDownItems(page, width);
    await page.evaluate(() => { history.scrollRestoration = "manual"; });
    const parts = page.getByRole("navigation", { name: "Parts of this book" });
    const section = parts.getByRole("button", { name: /^Section / });
    const classes = { name: /^Classes / };
    const phone = width === 390;
    const control = phone ? section : parts.getByRole("link", classes);
    await expect(control).toBeInViewport();
    await control.focus();
    await expect(row).toBeInViewport();

    // Enter activates the sticky control before the scroll event of this frame. Back must
    // use the offset at the press, including the last seven pixels.
    const top = await inView(row);
    await control.evaluate((el) => el.addEventListener("keydown", () => scrollBy(0, -7), { once: true }));
    await page.keyboard.press("Enter");
    if (phone) {
      const sheet = page.getByRole("dialog", { name: "Parts of this book" });
      await expect(sheet.getByRole("link", { name: /^Items / })).toHaveAttribute("aria-current", "true");
      await sheet.getByRole("link", classes).press("Enter");
      await expect(sheet).toHaveCount(0);
      await expect(section).toHaveAccessibleName(/^Section Classes /);
      await expect(section).toBeFocused();
    }
    await expect(page).toHaveURL(/kind=class$/);
    await expect(page.locator("ul.book-rows > li").first()).toBeInViewport();
    await page.goBack();
    await expect(page).toHaveURL(/kind=item$/);
    if (phone) await expect(section).toHaveAccessibleName(/^Section Items /);
    await expectInPlace(page, row, top + 7);
  }
});

/** Scrolls to a row far down the items of a long book and returns it, when its page numbers are there. */
async function farDownItems(page: Page, width = 390) {
  await page.setViewportSize({ width, height: 844 });
  await installLibrary(page);
  await page.goto("#/browse/book/core-rulebook?kind=item");
  const rows = page.locator("ul.book-rows > li");
  const row = rows.nth(300).locator("a").first();
  await expect(rows.nth(300)).toContainText(/p\. \d/);
  await row.evaluate((el) => el.scrollIntoView({ block: "center" }));
  await frames(page, 20);
  return row;
}

test("A reload keeps the place in a long list, by the row and not by the offset (#1066)", async ({ page }) => {
  const row = await farDownItems(page);
  const left = await inView(row);
  await page.reload();
  await expectInPlace(page, row, left);
  // As on each first load, nothing takes the focus.
  await expect(row).not.toBeFocused();

  // The page is 500 px higher above the row than it was, as after an update of the library.
  await page.addInitScript(() => {
    const places = JSON.parse(sessionStorage.getItem("cast-iron.places")!);
    const id = places.on_screen[0];
    for (const [entry, left] of places.entries) if (entry === id) left.y -= 500;
    sessionStorage.setItem("cast-iron.places", JSON.stringify(places));
  });
  await page.reload();
  await expectInPlace(page, row, left);
});

test("Back after a reload returns to the row that was left, and a new visit opens at the top (#1066)", async ({ page }) => {
  const row = await farDownItems(page);
  const left = await leaveBy(page, row);
  await expect(page.getByTestId("entry-title")).toBeVisible();
  await page.reload();
  await expect(page.getByTestId("entry-title")).toBeVisible();
  await page.goBack();
  await expectInPlace(page, row, left);
  await expect(row).toBeFocused();
  await page.evaluate(() => { location.hash = "#/browse/book/core-rulebook?kind=feat"; });
  await expect(page).toHaveURL(/kind=feat$/);
  await expect(page.locator("ul.book-rows > li").first()).toBeInViewport();
});

test("An address that is new to its history entry opens at its section, and a reload stays there (#1066)", async ({ page }) => {
  await installLibrary(page);
  await page.goto("#/");
  await expect(homeCategories(page).first()).toBeVisible();
  await frames(page, 5);
  // The entry keeps its mark, and the app does not see the change.
  await page.evaluate(() => history.replaceState(history.state, "", "#/entry/ref/class/wizard?s=archetypes"));
  await page.reload();
  const heading = page.locator('[data-class-section="archetypes"]');
  await expect(heading).toBeInViewport();
  await expect.poll(() => page.evaluate(() => scrollY)).toBeGreaterThan(300);
  await frames(page, 20);
  const left = await inView(heading);
  await page.reload();
  await expectInPlace(page, heading, left);
});

test("A choice of books in another tab keeps the row in place and the lists open, also when their counts change (#1066)", async ({ page, context }) => {
  await page.setViewportSize({ width: 390, height: 844 });
  await installLibrary(page);
  await page.goto("#/entry/ref/feat/power-attack");
  const list = page.locator('section[aria-labelledby="rel-leads"] details.backlink-more');
  await list.locator("summary").click();
  const row = list.getByRole("link", { name: "Improved Sunder", exact: true });
  await expect(row).toBeAttached();
  await frames(page, 10);
  // The first link in view is the one that is held. Rows below it can go with their books.
  await row.evaluate((el) => el.scrollIntoView({ block: "start" }));
  await frames(page);
  const count = () => list.locator("summary").innerText();

  const other = await context.newPage();
  await other.goto("#/books/manage");
  const choose = async (name: string) => {
    await other.getByRole("button", { name, exact: true }).click();
    await expect(other.getByRole("status").filter({ hasText: `Applied ${name}.` })).toBeVisible();
    await page.bringToFront();
    // Two pages of one window do not take the focus from each other here.
    await page.evaluate(() => window.dispatchEvent(new Event("focus")));
  };
  let before = await count();
  const left = await inView(row);
  await choose("Paizo Rulebooks");
  await expect.poll(count).not.toBe(before);
  await expectInPlace(page, row, left);

  before = await count();
  const again = await leaveBy(page, row);
  await expect(page.getByTestId("entry-title")).toContainText("Improved Sunder");
  await choose("Paizo Everything");
  await page.goBack();
  await expect.poll(count).not.toBe(before);
  await expectInPlace(page, row, again);
  await expect(row).toBeFocused();
});

for (const record of ["damaged", "blocked"]) {
  test(`With a ${record} record a reload opens the page as a first visit does (#1066)`, async ({ page }) => {
    const errors: Error[] = [];
    page.on("pageerror", (error) => errors.push(error));
    const row = await farDownItems(page);
    await page.addInitScript((record) => {
      if (record === "damaged") sessionStorage.setItem("cast-iron.places", '{"format":1,"entries":[[');
      else Object.defineProperty(window, "sessionStorage", { get: () => { throw new DOMException("", "SecurityError"); } });
    }, record);
    await page.reload();
    await expect(row).toBeAttached();
    await frames(page, 20);
    expect(await page.evaluate(() => scrollY)).toBe(0);
    await leaveBy(page, row);
    await expect(page.getByTestId("entry-title")).toBeVisible();
    expect(errors).toEqual([]);
  });
}

test("After Back the next Tab goes on from the link that was left, and a link that is gone gives <main> the focus (#1033)", async ({ page, browserName }) => {
  // One column, so that the next link is the next row.
  await page.setViewportSize({ width: 390, height: 844 });
  await installLibrary(page);
  await page.goto("#/browse/kind/feat?l=P");
  // A new visit focuses the heading of the letter.
  await expect(page.locator(".letter-head[tabindex]")).toBeFocused();
  const rows = page.locator("main .entry-list a");
  const row = rows.nth(60);
  await expect(row).toBeAttached();
  await row.focus();
  await row.evaluate((el) => el.scrollIntoView({ block: "center" }));
  await frames(page);
  const left = await inView(row);
  await page.keyboard.press("Enter");
  await expect(page.getByTestId("entry-title")).toBeVisible();
  // A link of the app still gives <main> the focus.
  await expect(page.locator("main#main")).toBeFocused();
  await page.goBack();
  await expectInPlace(page, row, left);
  await expect(row).toBeFocused();
  expect(await row.evaluate((el) => el.matches(":focus-visible"))).toBe(true);
  // Safari walks links with Option and Tab.
  await page.keyboard.press(browserName === "webkit" ? "Alt+Tab" : "Tab");
  await expect(rows.nth(61)).toBeFocused();
  expect(Math.abs((await inView(row)) - left)).toBeLessThan(200);

  // A starred entry that loses its star on its own page has no row on Home any more.
  await page.goto("#/entry/ref/feat/dodge");
  const star = page.locator("article.entry .star-btn").first();
  await star.click();
  await expect(star).toHaveAttribute("aria-pressed", "true");
  await page.goto("#/");
  await homeStars(page).getByRole("link").first().click();
  await expect(star).toHaveAttribute("aria-pressed", "true");
  await star.click();
  await expect(star).toHaveAttribute("aria-pressed", "false");
  // Continue on Home links the entry that was open last, so another one takes that place.
  await page.goto("#/entry/ref/feat/toughness");
  await expect(page.getByTestId("entry-title")).toHaveText("Toughness");
  await page.evaluate(() => history.go(-2));
  await expect(homeCategories(page).first()).toBeVisible();
  await expect(homeStars(page)).toHaveCount(0);
  await expect(page.locator("main#main")).toBeFocused();
});

// Two states of one page: the page stays, and Back goes to the place in the state before (#1033).
for (const { name, address, choose } of [
  {
    name: "a spell list",
    address: "#/spells/Wizard",
    choose: async (page: Page) => {
      await page.locator("main").getByRole("button", { name: /^School: / }).click();
      await page.locator("main").getByRole("checkbox", { name: /^School Evocation, / }).click();
    },
  },
  {
    name: "Search",
    address: "#/search?q=dragon",
    choose: (page: Page) => searchKind(page, "Creatures").click(),
  },
]) {
  test(`Back and Forward between two filter states of ${name} return to the place in each (#1033)`, async ({ page }) => {
    await installLibrary(page);
    await page.goto(address);
    const offset = () => page.evaluate(() => Math.round(window.scrollY));
    const goTo = async (y: number) => {
      await page.evaluate((y) => window.scrollTo(0, y), y);
      await frames(page);
      expect(await offset()).toBe(y);
    };
    const links = page.locator("main a[href*='#/entry/']");
    await expect(links.nth(20)).toBeAttached();
    await frames(page, 5);
    const all = page.url();
    await choose(page);
    await expect(page).not.toHaveURL(all);
    const chosen = page.url();
    await frames(page, 10);
    await goTo(1200);
    await page.goBack();
    await expect(page).toHaveURL(all);
    await expect.poll(offset).toBeLessThan(1200);
    await frames(page, 20);
    await goTo(1500);
    const first = await links.evaluateAll((all) => all.find((el) => el.getBoundingClientRect().top > 200)!.textContent);
    for (const [step, url, y] of [["goForward", chosen, 1200], ["goBack", all, 1500]] as const) {
      await page[step]();
      await expect(page).toHaveURL(url);
      await expect.poll(offset).toBe(y);
      await frames(page, 20);
      expect(await offset()).toBe(y);
    }
    expect(await links.evaluateAll((all) => all.find((el) => el.getBoundingClientRect().top > 200)!.textContent)).toBe(first);
  });
}
