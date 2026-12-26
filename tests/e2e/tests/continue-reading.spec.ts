import { installedTest as test, expect, goOffline, loadCorpus } from "./fixtures";
import {
  activeLibrary,
  afterRouteFrame,
  buildUpdatedLibrary,
  bookReadingOrder,
  bookTrees,
  closeQuickSearch,
  installLibrary,
  openBookEntry,
  openQuickSearch,
  quickGroup,
  searchFor,
  seedHome,
  storedMeta,
  waitControlled,
  waitHomeIdle,
  waitReady,
} from "./helpers";

const corpus = loadCorpus();

/** A book with an entry Contents shows, and that entry. */
function placedEntry() {
  for (const book of bookTrees()) {
    const order = bookReadingOrder(book);
    if (order.length === 0) continue;
    const entry = corpus.entries.get(order[0]);
    if (entry) return { book, entry };
  }
  throw new Error("The compiled corpus has no book entry to continue from.");
}

async function storedContinuePoints(page: import("@playwright/test").Page) {
  return ((await storedMeta(page, "continue_points")) ?? []) as {
    source: string;
    entry_id: string;
    read_at: number;
    place?: { headings: string[]; block: number; share: number };
  }[];
}

async function expectStoredPoint(page: import("@playwright/test").Page, source: string, entryId: string) {
  await expect
    .poll(async () => (await storedContinuePoints(page)).find((point) => point.source === source)?.entry_id)
    .toBe(entryId);
}

/** The Continue row of Quick search's Recently viewed group. */
function continueRow(page: import("@playwright/test").Page) {
  return quickGroup(page, "Recently viewed").filter({ has: page.locator(".quick-search-name", { hasText: /^Continue / }) });
}

test.beforeEach(async ({ page }) => {
  await installLibrary(page);
});

test("An entry opened from a book sets its continue point on the book page and in Quick search, and both survive a reload", async ({ page }) => {
  const { book, entry } = placedEntry();
  await openBookEntry(page, book, entry.id);
  await expect(page.getByRole("heading", { level: 1, name: entry.title, exact: true })).toBeVisible();
  // The visit arrived from the chapter page, so the entry URL carries its book.
  await expect(page).toHaveURL(/[?&]book=/);
  await expectStoredPoint(page, book.source, entry.id);

  await page.goto(`#/browse/book/${book.source}`);
  const bookLink = page.getByTestId("continue-reading");
  await expect(bookLink).toBeVisible();
  await expect(bookLink).toContainText(`Continue reading: ${entry.title}`);
  await expect(bookLink.getByRole("link")).toHaveAttribute(
    "href",
    new RegExp(`#/entry/${entry.id.replace(/[.*+?^${}()|[\]\\]/g, "\\$&")}\\?.*book=${book.source}`),
  );

  // Home no longer shows reading history at all.
  await page.goto("#/");
  await waitReady(page);
  await waitHomeIdle(page);
  await expect(page.getByTestId("home-continue")).toHaveCount(0);
  await expect(page.locator(".home-recent")).toHaveCount(0);

  // Quick search shows it as the first row of Recently viewed.
  await openQuickSearch(page);
  const row = continueRow(page);
  await expect(row).toHaveCount(1);
  await expect(row.first()).toContainText(`Continue ${book.title}`);
  await expect(row.first().locator(".quick-search-meta")).toHaveText(entry.title);
  await expect(quickGroup(page, "Recently viewed").first()).toContainText(`Continue ${book.title}`);

  // Opening it keeps the book context, which is what makes the point move forward.
  await row.first().click();
  await expect(page).toHaveURL(new RegExp(`#/entry/.*[?&]book=${book.source}`));
  await expect(page.getByRole("heading", { level: 1, name: entry.title, exact: true })).toBeVisible();

  // The stored point, not a page signal, is what a reload reads.
  await page.goto("#/");
  await waitHomeIdle(page);
  await page.reload();
  await waitReady(page);
  await waitHomeIdle(page);
  await openQuickSearch(page);
  await expect(continueRow(page)).toHaveCount(1);
  await expect(continueRow(page).first()).toContainText(`Continue ${book.title}`);
  await closeQuickSearch(page);

  await page.goto(`#/browse/book/${book.source}`);
  await expect(page.getByTestId("continue-reading")).toContainText(`Continue reading: ${entry.title}`);
});

test("An entry opened from search leaves the continue point alone", async ({ page }) => {
  const { book, entry } = placedEntry();
  await searchFor(page, entry.title);
  const result = page.locator(`.results a[href="#/entry/${entry.id}"]`).first();
  await expect(result).toBeVisible();
  await result.click();
  await expect(page.getByRole("heading", { level: 1, name: entry.title, exact: true })).toBeVisible();
  // A search hit has no book context in its URL.
  await expect(page).not.toHaveURL(/[?&]book=/);

  await expect.poll(async () => (await storedContinuePoints(page)).length).toBe(0);
  await page.goto("#/");
  await waitReady(page);
  await waitHomeIdle(page);
  await openQuickSearch(page);
  // The visit is a recently viewed row, but no Continue row exists for it.
  await expect(quickGroup(page, "Recently viewed")).toHaveCount(1);
  await expect(continueRow(page)).toHaveCount(0);
  await page.keyboard.press("Escape");
});

test("Clear in Recently viewed removes the visit and the continue point, and both stay gone after a reload", async ({ page }) => {
  const { book, entry } = placedEntry();
  await openBookEntry(page, book, entry.id);
  await expect(page.getByRole("heading", { level: 1, name: entry.title, exact: true })).toBeVisible();
  await expectStoredPoint(page, book.source, entry.id);

  await page.goto("#/");
  await waitReady(page);
  await waitHomeIdle(page);
  const layer = await openQuickSearch(page);
  await expect(continueRow(page)).toHaveCount(1);
  // Each group clears itself: the Clear next to the Recently viewed heading.
  await layer
    .locator(".quick-search-heading-row", { hasText: "Recently viewed" })
    .getByRole("button", { name: "Clear", exact: true })
    .click();
  await expect(page.getByRole("heading", { name: "Recently viewed" })).toHaveCount(0);
  await expect(continueRow(page)).toHaveCount(0);
  await expect.poll(async () => (await storedContinuePoints(page)).length).toBe(0);
  await page.keyboard.press("Escape");

  await waitHomeIdle(page);
  await page.reload();
  await waitReady(page);
  await waitHomeIdle(page);
  await openQuickSearch(page);
  await expect(page.getByRole("heading", { name: "Recently viewed" })).toHaveCount(0);
  await expect(continueRow(page)).toHaveCount(0);
  await closeQuickSearch(page);

  await page.goto(`#/browse/book/${book.source}`);
  await expect(page.getByTestId("continue-reading")).toHaveCount(0);
});

test("A saved continue point for a book that does not hold the entry is not offered, and an old address does not record one (#543)", async ({ page }) => {
  const { book, entry } = placedEntry();
  // A book that the library installs and that does not print this entry: what a book looks
  // like after a library update removed the entry from it.
  const former = bookTrees().find(
    (tree) => tree.source !== book.source && !entry.source_ids.includes(tree.source),
  );
  if (!former) throw new Error("The compiled corpus has no second book that omits the entry.");
  // The stale point is the newest, so unfixed code offers the former book first. The valid point
  // for the book that holds the entry is older.
  const seeded = { source: former.source, entry_id: entry.id, read_at: 20000 };
  const valid = { source: book.source, entry_id: entry.id, read_at: 10000 };
  await seedHome(page, { continuePoints: [seeded, valid] });

  // Quick search offers the valid book's point, not the newer stale one.
  await openQuickSearch(page);
  await expect(continueRow(page).first()).toContainText(`Continue ${book.title}`);
  await expect(continueRow(page)).toHaveCount(1);
  await closeQuickSearch(page);

  // The book that holds the entry offers its point, which proves the points have loaded; the
  // book that dropped it offers none.
  await page.goto(`#/browse/book/${book.source}`);
  await expect(page.getByTestId("continue-reading")).toContainText(`Continue reading: ${entry.title}`);
  await page.goto(`#/browse/book/${former.source}`);
  await expect(page.getByRole("heading", { level: 1, name: former.title })).toBeVisible();
  // The book page reads its points after it mounts; the marker says that read is done, so the
  // absence below is an answer and not a page that has not loaded yet.
  await expect(page.locator(".book[data-points-loaded]")).toBeVisible();
  await expect(page.getByTestId("continue-reading")).toHaveCount(0);

  // An old book-qualified address still opens the entry, but records nothing under the former
  // book. A visit from the book that holds the entry is the barrier: its point moves past the
  // seeded time only after the earlier visit's write would have landed.
  await page.goto(`#/entry/${entry.id}?book=${former.source}`);
  await expect(page.getByTestId("entry-title")).toContainText(entry.title);
  await openBookEntry(page, book, entry.id);
  await expect
    .poll(async () => (await storedContinuePoints(page)).find((point) => point.source === book.source)?.read_at)
    .toBeGreaterThan(valid.read_at);
  expect((await storedContinuePoints(page)).find((point) => point.source === former.source)).toEqual(seeded);
});

test("A tab on the old library records no continue point and reopens on the replacement that another tab activated (#725)", async ({ page, context, server }) => {
  // The replacement copy of the library takes longer to build, download and verify than the default budget.
  test.setTimeout(300_000);
  const { book, entry } = placedEntry();
  const marker = "CONTINUE-RACE-MARKER";
  // The replacement no longer lists the entry among the book's members, so a point recorded for
  // it under that library is exactly the stale point that the old tab must not write.
  const next = buildUpdatedLibrary(marker, { dropFromBook: { book: book.source, entryId: entry.id } });
  try {
    const v1 = (await activeLibrary(page)).content_version;
    expect(next.version).not.toBe(v1);

    // Tab B reads the entry under the old library, which records the point. Its shard is now
    // cached in the tab.
    await openBookEntry(page, book, entry.id);
    await expect(page.getByTestId("entry-title")).toContainText(entry.title);
    await expectStoredPoint(page, book.source, entry.id);
    const recorded = (await storedContinuePoints(page)).find((point) => point.source === book.source)!;

    // Tab A downloads and activates the replacement while B stays open.
    await server.overlay(next.dir);
    const updater = await context.newPage();
    await updater.goto("#/settings/about");
    await updater.getByRole("button", { name: "Check now", exact: true }).click();
    await updater.getByRole("button", { name: "Download library update" }).click();
    await expect
      .poll(async () => (await activeLibrary(updater))?.content_version, { timeout: 120_000 })
      .toBe(next.version);
    await updater.close();

    // B still shows the old library: its legal text has no marker and nothing told it otherwise.
    await page.goto("#/legal");
    await expect(page.locator("#community-use + .legal-text")).not.toContainText(marker);

    // B reopens the entry from the book, with its shard already cached. The point it would write
    // belongs to the old library, so the store refuses it and B reopens on the replacement.
    await openBookEntry(page, book, entry.id);
    await expect(page.getByTestId("entry-title")).toContainText(entry.title);
    await page.goto("#/legal");
    await expect(page.locator("#community-use + .legal-text")).toContainText(marker, { timeout: 60_000 });

    // The replacement does not list the entry in the book, so nothing records a new point for
    // it: the stored point is the one from before, unchanged.
    expect((await storedContinuePoints(page)).find((point) => point.source === book.source)).toEqual(recorded);
  } finally {
    await server.overlay(null);
    next.cleanup();
  }
});

// The place in a long entry (#921). A class page has an index and rows that arrive late, so it
// is the hardest page to return to.
const CLASS = "ref/class/rogue";
const CLASS_BOOK = "core-rulebook";
const CLASS_IN_BOOK = `#/entry/${CLASS}?book=${CLASS_BOOK}`;
type Page = import("@playwright/test").Page;

async function openClassInBook(page: Page, hash = CLASS_IN_BOOK) {
  await page.goto(hash);
  await expect(page.locator(".opt-rows > li").first()).toBeVisible();
  await afterRouteFrame(page);
}

/** The block of the entry text at the top of the free view, how much of it is above, and the marked row of
 * the index. A wide view has no bar, so the masthead is what covers its top. */
const reading = (page: Page) =>
  page.evaluate(() => {
    const line = Math.max(...["header.app-header", ".page-index-bar"].map((each) => document.querySelector(each)!.getBoundingClientRect().bottom));
    const blocks = [...document.querySelectorAll("article.entry > .rich > *")];
    const at = blocks.findLastIndex((block) => block.getBoundingClientRect().top <= line + 1);
    const box = blocks[at]?.getBoundingClientRect();
    return {
      block: at,
      share: box ? Math.min(1, (line - box.top) / box.height) : 0,
      stop: document.querySelector('.page-index [aria-current="true"]')?.textContent,
      y: Math.round(scrollY),
    };
  });

/** Scrolls so that `share` of the first element that matches is above the free view. */
async function readTo(page: Page, selector: string, share: number) {
  await page.evaluate(
    ({ selector, share }) => {
      const bar = document.querySelector(".page-index-bar")!.getBoundingClientRect();
      const box = document.querySelector(selector)!.getBoundingClientRect();
      // The bar is not stuck yet at the top of the page, so its height counts from the masthead.
      const covered = document.querySelector("header.app-header")!.getBoundingClientRect().height + bar.height;
      scrollTo(0, scrollY + box.top + box.height * share - covered);
    },
    { selector, share },
  );
  await afterRouteFrame(page);
  return reading(page);
}

const storedPlace = async (page: Page) =>
  (await storedContinuePoints(page)).find((point) => point.source === CLASS_BOOK)?.place;

async function continueFromBook(page: Page) {
  await page.goto(`#/browse/book/${CLASS_BOOK}`);
  await page.getByTestId("continue-reading").getByRole("link").click();
  await expect(page.locator(".opt-rows > li").first()).toBeVisible();
  // The address does not name the place.
  expect(new URL(page.url()).hash).toBe(CLASS_IN_BOOK);
}

/** The reader is in the same block, at about the same part of it. */
async function expectReading(page: Page, was: { block: number; share: number }) {
  await expect.poll(async () => (await reading(page)).block).toBe(was.block);
  await afterRouteFrame(page);
  const now = await reading(page);
  expect(now.block).toBe(was.block);
  expect(Math.abs(now.share - was.share)).toBeLessThan(0.05);
}

// Below the Options section, whose rows arrive after the page.
const LATE_BLOCK = "article.entry > .rich > section ~ p";

test("The place of a continue point survives a restart, offline and another text size and width", async ({ page, context, server }) => {
  await waitControlled(page);
  await openClassInBook(page);
  const was = await readTo(page, LATE_BLOCK, 0.5);
  expect(was.y).toBeGreaterThan(2000);
  await page.goto("#/");
  await expect.poll(() => storedPlace(page)).toBeTruthy();

  // A new page has no memory of the old one, only the stored point.
  await page.close();
  await goOffline(context, server);
  const next = await context.newPage();
  await next.goto("#/");
  await waitReady(next);
  await continueFromBook(next);
  await expectReading(next, was);
  expect((await reading(next)).stop).toBe(was.stop);

  // Quick search opens the same place, here with larger text and a narrow view.
  await next.goto("#/");
  await waitHomeIdle(next);
  await expect.poll(() => storedPlace(next)).toBeTruthy();
  await next.setViewportSize({ width: 390, height: 844 });
  await next.evaluate(() => { document.documentElement.style.fontSize = "150%"; });
  await openQuickSearch(next);
  await continueRow(next).first().click();
  await expect(next.locator(".opt-rows > li").first()).toBeVisible();
  await expectReading(next, was);
  expect((await reading(next)).y).not.toBe(was.y);
});

test("The place of a continue point among rows that arrive late is found when they are there", async ({ page }) => {
  await openClassInBook(page);
  const was = await readTo(page, "article.entry > .rich > section", 0.7);
  await page.goto("#/");
  await expect.poll(() => storedPlace(page)).toBeTruthy();
  // The rows are read again after a reload.
  await page.reload();
  await waitReady(page);
  await continueFromBook(page);
  await expectReading(page, was);
  // The reader's own scroll is not undone.
  await page.evaluate(() => scrollBy(0, 300));
  const y = await page.evaluate(() => scrollY);
  await afterRouteFrame(page);
  expect(await page.evaluate(() => scrollY)).toBe(y);
});

test("The place of a continue point whose heading is gone is an earlier heading, then the top", async ({ page }) => {
  await openClassInBook(page);
  await readTo(page, LATE_BLOCK, 0.5);
  await page.goto("#/");
  await expect.poll(() => storedPlace(page)).toBeTruthy();
  const place = (await storedPlace(page))!;
  expect(place.headings.length).toBeGreaterThan(2);

  // What a library update leaves: the stored headings, some of which the text no longer has.
  const seed = (headings: string[]) =>
    seedHome(page, { continuePoints: [{ source: CLASS_BOOK, entry_id: CLASS, read_at: 1, place: { ...place, headings } }] });
  await seed(["h-gone", "h-gone-too", ...place.headings.slice(2)]);
  await continueFromBook(page);
  // The heading is in view under the bar, with the space above it.
  await expect.poll(async () => page.evaluate((id) => {
    const bar = Math.max(...["header.app-header", ".page-index-bar"].map((each) => document.querySelector(each)!.getBoundingClientRect().bottom));
    return Math.abs(document.getElementById(id)!.getBoundingClientRect().top - bar);
  }, place.headings[2])).toBeLessThan(30);

  await seed(["h-gone", "h-gone-too"]);
  await continueFromBook(page);
  await afterRouteFrame(page);
  expect(await page.evaluate(() => scrollY)).toBe(0);
});

test("Only Continue opens at the place of a continue point, and an entry left near its top has none", async ({ page }) => {
  await openClassInBook(page);
  await readTo(page, LATE_BLOCK, 0.5);
  await page.goto("#/");
  await expect.poll(() => storedPlace(page)).toBeTruthy();
  const place = await storedPlace(page);

  // The same address by another way opens at the top, and the visit alone does not drop the place.
  const before = (await storedContinuePoints(page))[0].read_at;
  await openClassInBook(page);
  expect(await page.evaluate(() => scrollY)).toBe(0);
  await expect.poll(async () => (await storedContinuePoints(page))[0].read_at).toBeGreaterThan(before);
  expect(await storedPlace(page)).toEqual(place);
  // Nor does leaving it unread.
  await page.goto("#/");
  await openQuickSearch(page);
  await expect(continueRow(page)).toHaveCount(1);
  expect(await storedPlace(page)).toEqual(place);
  await closeQuickSearch(page);

  // Leaving it near its top after reading does.
  await openClassInBook(page);
  await page.evaluate(() => scrollTo(0, 150));
  await afterRouteFrame(page);
  await page.goto("#/");
  await expect.poll(() => storedPlace(page)).toBeUndefined();
  await continueFromBook(page);
  await afterRouteFrame(page);
  expect(await page.evaluate(() => scrollY)).toBe(0);
});

test("Scrolling writes no continue point; leaving, hiding the app and opening Quick search do", async ({ page }) => {
  await openClassInBook(page);
  await expect.poll(async () => (await storedContinuePoints(page)).length).toBe(1);
  await page.evaluate(() => {
    const puts = ((window as any).puts = [] as unknown[]);
    const put = IDBObjectStore.prototype.put;
    IDBObjectStore.prototype.put = function (value: any, key?: IDBValidKey) {
      if (key === "continue_points") puts.push(value);
      return put.call(this, value, key);
    };
  });
  const puts = () => page.evaluate(() => (window as any).puts.length as number);
  for (const share of [0.1, 0.3, 0.5, 0.7]) await readTo(page, LATE_BLOCK, share);
  expect(await puts()).toBe(0);
  expect(await storedPlace(page)).toBeUndefined();

  await page.evaluate(() => {
    Object.defineProperty(document, "visibilityState", { configurable: true, get: () => "hidden" });
    document.dispatchEvent(new Event("visibilitychange", { bubbles: true }));
    delete (document as any).visibilityState;
  });
  await expect.poll(() => storedPlace(page)).toBeTruthy();
  const hidden = (await storedPlace(page))!;
  expect(await puts()).toBe(1);

  // Continue in Quick search over the entry itself: the place is where the reader is now.
  const was = await readTo(page, "article.entry > .rich > section", 0.4);
  await openQuickSearch(page);
  await expect.poll(async () => (await storedPlace(page))?.headings[0]).not.toBe(hidden.headings[0]);
  await continueRow(page).first().click();
  await expectReading(page, was);
});

test("The place of a continue point survives a reload and a closed page", async ({ page, context }) => {
  await openClassInBook(page);
  const was = await readTo(page, LATE_BLOCK, 0.5);
  // The page is gone before a database write can finish.
  await page.reload();
  await waitReady(page);
  await expect.poll(async () => (await storedPlace(page))?.share).toBeGreaterThan(0);
  await continueFromBook(page);
  await expectReading(page, was);

  const later = await readTo(page, LATE_BLOCK, 0.9);
  const next = await context.newPage();
  await page.close();
  await next.goto("#/");
  await waitReady(next);
  await continueFromBook(next);
  await expectReading(next, later);
  // The place is handed over once.
  expect(await next.evaluate(() => localStorage.getItem("cast-iron.reading-place"))).toBeNull();
});
