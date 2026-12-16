import { installedTest as test, expect, loadCorpus } from "./fixtures";
import {
  activeLibrary,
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
    await updater.goto("#/settings");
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
