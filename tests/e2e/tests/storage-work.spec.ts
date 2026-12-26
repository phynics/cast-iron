import { readFileSync } from "node:fs";
import { join } from "node:path";
import { installedTest as test, expect, loadCorpus, type Page } from "./fixtures";
import { installLibrary, storedMeta, waitControlled, waitHomeIdle, waitReady, writeMeta } from "./helpers";

// Storage work that nothing asked for is left out (#1137).

const corpus = loadCorpus();
/** A cleric and wizard with spells prepared, as version 1.1.0 wrote them. */
const SHEET = readFileSync(join(__dirname, "../../../crates/web/src/spellcasting/version-1.1.0.json"), "utf8");

interface Counts {
  reads: string[];
  gets: string[];
  puts: string[];
}

/** Records the library files read from the cache and the `meta` keys read and written. */
async function record(page: Page) {
  await page.addInitScript(() => {
    const counts = { reads: [] as string[], gets: [] as string[], puts: [] as string[] };
    (window as any).__counts = counts;
    const match = Cache.prototype.match;
    Cache.prototype.match = function (request: RequestInfo | URL, options?: CacheQueryOptions) {
      counts.reads.push(typeof request === "string" ? request : request instanceof URL ? request.href : request.url);
      return match.call(this, request, options);
    };
    const get = IDBObjectStore.prototype.get;
    IDBObjectStore.prototype.get = function (key: IDBValidKey) {
      counts.gets.push(String(key));
      return get.call(this, key);
    };
    const put = IDBObjectStore.prototype.put;
    IDBObjectStore.prototype.put = function (value: unknown, key?: IDBValidKey) {
      counts.puts.push(String(key));
      return put.call(this, value, key);
    };
  });
}

const counts = (page: Page) => page.evaluate(() => (window as any).__counts as Counts);
const forget = (page: Page) =>
  page.evaluate(() => Object.values((window as any).__counts as Record<string, unknown[]>).forEach((list) => (list.length = 0)));
const setVisibility = (page: Page, state: "hidden" | "visible") =>
  page.evaluate((state) => {
    Object.defineProperty(document, "visibilityState", { configurable: true, get: () => state });
    Object.defineProperty(document, "hidden", { configurable: true, get: () => state === "hidden" });
    document.dispatchEvent(new Event("visibilitychange", { bubbles: true }));
  }, state);

async function start(page: Page) {
  await record(page);
  await installLibrary(page);
  await waitControlled(page);
  await page.reload();
  await waitReady(page);
}

test("Leaving Spellcasting for an entry and coming back reads no spell file", async ({ page }) => {
  await start(page);
  await writeMeta(page, "spellcasting_worksheet", SHEET);
  await page.goto("#/quick/spellcasting");
  await page.reload();
  await waitReady(page);
  const spellFiles = async () => (await counts(page)).reads.filter((url) => url.includes("/entries/spell"));
  const row = page.locator(".cast-row").filter({ hasText: /^Sanctuary/ });
  await expect(row).toContainText("Will");
  expect((await spellFiles()).length).toBeGreaterThan(0);

  // Ten pages from ten other files push the spell files out of the shard cache.
  const files = new Map<string, string>();
  for (const stub of corpus.catalog.entries as { id: string; shard: string }[]) {
    if (!stub.shard.includes("spell") && !files.has(stub.shard)) files.set(stub.shard, stub.id);
  }
  const others = [...files.values()].slice(0, 10);
  expect(others).toHaveLength(10);
  for (const id of others) {
    await page.goto(`#/entry/${id}`);
    await expect(page.locator(".entry h1")).toBeVisible();
  }
  await forget(page);
  await page.goto("#/quick/spellcasting");
  await expect(row).toContainText("Will");
  expect(await spellFiles()).toEqual([]);
});

test("Coming back to Attack routine reads no weapon file", async ({ page }) => {
  await start(page);
  const weaponFiles = async () => (await counts(page)).reads.filter((url) => url.includes("/entries/item"));
  const longsword = page.locator(".tool-sheet:not([hidden])").getByRole("button", { name: /^Longsword/ });
  const list = async () => {
    await page.goto("#/quick/attack-routine");
    await page.getByRole("button", { name: "Add weapon", exact: true }).click();
    await page.getByRole("searchbox", { name: "Find a weapon" }).fill("long");
    await expect(longsword).toBeVisible();
  };
  await list();
  expect((await weaponFiles()).length).toBeGreaterThan(0);
  await page.goto("#/entry/ref/rule/determine-bonuses");
  await expect(page.locator(".entry h1")).toBeVisible();
  await forget(page);
  await list();
  expect(await weaponFiles()).toEqual([]);
});

test("Book A, book B, book A reads the files of A once", async ({ page }) => {
  await start(page);
  const read = async () => (await counts(page)).reads.length;
  /** Opens the creatures of a book and waits until no more files are read. */
  const open = async (source: string) => {
    await page.goto(`#/browse/book/${source}?kind=creature`);
    await expect(page.locator(".book-rows .row-source").first()).toBeVisible();
    let last = -1;
    await expect
      .poll(async () => last === (last = await read()), { intervals: [1500], timeout: 60_000 })
      .toBe(true);
  };
  await open("bestiary");
  const first = (await counts(page)).reads.filter((url) => url.includes("/entries/creature"));
  expect(first.length).toBeGreaterThan(0);
  await open("bestiary-2");
  await forget(page);
  await open("bestiary");
  expect((await counts(page)).reads.filter((url) => url.includes("/entries/creature"))).toEqual([]);
});

test("Typing a word on the results page writes Diagnostics at most once", async ({ page }) => {
  await start(page);
  await waitHomeIdle(page);
  await page.goto("#/search?q=a");
  await expect(page.locator(".results .hit").first()).toBeVisible();
  await page.waitForTimeout(1000);
  await forget(page);
  const written = async () => (await counts(page)).puts.filter((key) => key === "diagnostics").length;
  const box = page.locator("#search-input");
  await box.fill("");
  await box.pressSequentially("grapple", { delay: 200 });
  await expect(page.locator(".results .hit").first()).toBeVisible();
  await page.waitForTimeout(500);
  expect(await written()).toBeLessThanOrEqual(1);
  // The page is hidden before the wait ends: the launch keeps its searches.
  await setVisibility(page, "hidden");
  await expect.poll(written).toBe(1);
  await expect
    .poll(async () => (await storedMeta(page, "diagnostics")).launches.at(-1).searches.length)
    .toBeGreaterThan(0);
});

test("A return to a page reads once, and hiding a tool reads nothing", async ({ page }) => {
  await start(page);
  await page.goto("#/entry/ref/rule/determine-bonuses");
  await expect(page.locator(".entry h1")).toBeVisible();
  await page.waitForTimeout(500);
  await forget(page);
  const read = async (key: string) => (await counts(page)).gets.filter((got) => got === key).length;
  // One return gives both events.
  await page.evaluate(() => {
    window.dispatchEvent(new Event("focus"));
    document.dispatchEvent(new Event("visibilitychange", { bubbles: true }));
  });
  await page.waitForTimeout(500);
  expect(await read("disabled_books")).toBe(1);

  await page.goto("#/quick/spellcasting");
  await expect(page.getByRole("button", { name: "Create", exact: true })).toBeVisible();
  await page.waitForTimeout(500);
  await forget(page);
  await setVisibility(page, "hidden");
  await page.waitForTimeout(500);
  expect(await read("spellcasting_worksheet")).toBe(0);
  await setVisibility(page, "visible");
  await expect.poll(() => read("spellcasting_worksheet")).toBe(1);
});

test("An entry opened from a book reads the order of the books once (#1136)", async ({ page }) => {
  await start(page);
  const source = "core-rulebook";
  const feat = (corpus.catalog.entries as { id: string; kind: string; source: string }[]).find(
    (stub) => stub.kind === "feat" && stub.source === source,
  )!;
  await page.goto(`#/entry/${feat.id}?book=${source}`);
  await page.reload();
  await waitReady(page);
  await expect(page.locator(".entry h1")).toBeVisible();
  await page.waitForLoadState("networkidle");
  const reads = (await counts(page)).reads.map((url) => url.split("/").pop()!.replace(/\.gz$/, ""));
  expect(reads.filter((name) => name === "books.json")).toHaveLength(1);
  // The relations have several readers on this page too.
  expect(reads.filter((name) => name === "relations.json")).toHaveLength(1);
});
