import { decodeCatalog } from "../catalog.cjs";
import { expect, type Locator, type Page } from "@playwright/test";

/** A count as the app writes it: digits grouped by commas. */
export const count = (n: number) => n.toLocaleString("en-US");

/** The number in text that the app wrote with grouped digits. */
export const num = (text: string | null | undefined) => Number((text ?? "").replace(/,/g, ""));

/** Reviewed index pages and the number of numbered links in each (#1271).
 * relationships.spec checks them against the compiled bodies and variant edges. */
export const spellSeries = new Map([
  ["ref/spell/beast-shape", 4], ["ref/spell/contact-entity", 4],
  ["ref/spell/summon-monster", 9], ["ref/spell/summon-natures-ally", 9],
]);

/** Pass the active entries at one class level, before any name or school filter. */
export function spellChoices<T>(rows: T[], id: (row: T) => string): T[] {
  const ids = new Set(rows.map(id));
  return rows.filter((row) => {
    const base = id(row);
    for (let n = 1; n <= (spellSeries.get(base) ?? 0); n++) {
      if (ids.has(`${base}-${n}`)) return false;
    }
    return true;
  });
}

/** A spell list draws its rows over several frames. Waits until all rows that its count names are there. */
export async function allSpellRows(page: Page) {
  const missing = async () =>
    num((await page.locator("main .list-count").innerText()).split(" ")[0]) - (await page.locator("main .spell-row:not(.mythic-row)").count());
  await expect.poll(missing).toBe(0);
}

/** The strip of a list of one kind or of a spell list: a row on a phone, a column from 64rem. */
export const listStrip = (page: Page) => page.locator("main .list-strip");

/** One link of the strip, by its label: `Combat`, `All`, `Level 3`. */
export const stripLink = (page: Page, label: string) =>
  listStrip(page).getByRole("link", { name: new RegExp(`^${label.replace(/[.*+?^${}()|[\]\\]/g, "\\$&")} [\\d,]+ `) });

/** Waits until exactly these values of the strip are current. No label: the value has no link. */
export async function expectOnStrip(page: Page, ...labels: string[]) {
  if (page.viewportSize()!.width < 1024 && !page.url().includes("/kind/creature")) {
    await expect(page.locator(".named-fields .named-field > span").first()).toHaveText(
      labels[0] === "All" ? "Any" : labels.join(" or "));
    return;
  }
  const current = () => listStrip(page).locator("a[aria-current] > span:first-child").allInnerTexts();
  await expect.poll(async () => (await current()).map((text) => text.trim()).sort()).toEqual([...labels].sort());
}

/** The heading of a level on a spell list. */
export const levelHead = (page: Page, level: number) => page.locator(`main #level-${level}`);

/** The browse A to Z group of a title: an ASCII letter, else `#` for digits and symbols. */
export function groupLetter(title: string): string {
  const first = [...title].find((char) => /[\p{L}\p{N}]/u.test(char))?.toUpperCase();
  return first && /^[A-Z]$/.test(first) ? first : "#";
}

const MODIFIER_RANK = new Map<string, number>([
  ["lesser", 1], ["minor", 1], ["improved", 2], ["advanced", 2], ["greater", 3], ["major", 3],
  ["mass", 4], ["communal", 4], ["superior", 5], ["grand", 6], ["masterful", 7], ["supreme", 8],
  ["elite", 8], ["true", 9], ["legendary", 9],
]);
const splitModifier = (lower: string): [number, string] | null => {
  const match = /^(\S+)\s+(\S.*)$/s.exec(lower);
  const rank = match && MODIFIER_RANK.get(match[1]);
  return match && rank ? [rank, match[2]] : null;
};
const mythicBase = (lower: string): string | null => {
  const base = lower.endsWith(", mythic") ? lower.slice(0, -", mythic".length) : "";
  return base.trim() ? base : null;
};

/**
 * The letter section of every row of one list, by id (#678). Mirrors `list_order` in
 * `crates/web/src/views/list_order.rs`: a title that begins with a modifier word (`Greater`,
 * `Improved`, ...) sits under the letter of the row it follows, which is the row titled with the
 * rest, or the weakest modifier title of its family when two or more share a rest that no row
 * has; a mythic version (`X, Mythic`) follows `X`. Pass the titles of the list as shown.
 *
 * `LADDER` in `list_order.rs` is the single source of truth for the modifier words. This mirrors
 * letters only, not the row order within a letter; keep `MODIFIER_RANK` equal to `LADDER`.
 */
export function listLetters(stubs: { id: string; title: string }[]): Map<string, string> {
  const lowers = stubs.map((stub) => stub.title.toLowerCase());
  const present = new Set(lowers);
  const groups = new Map<string, { members: number; head: [number, string] }>();
  for (const title of present) {
    const split = mythicBase(title) === null ? splitModifier(title) : null;
    if (!split || present.has(split[1])) continue;
    const known = groups.get(split[1]);
    const mine: [number, string] = [split[0], title];
    const lighter = (a: [number, string], b: [number, string]) => a[0] - b[0] || (a[1] < b[1] ? -1 : a[1] > b[1] ? 1 : 0);
    if (!known) groups.set(split[1], { members: 1, head: mine });
    else {
      known.members += 1;
      if (lighter(mine, known.head) < 0) known.head = mine;
    }
  }
  const anchor = (title: string): string => {
    const split = splitModifier(title);
    if (!split) return title;
    if (present.has(split[1])) return anchor(split[1]);
    const family = groups.get(split[1]);
    return family && family.members >= 2 ? family.head[1] : title;
  };
  return new Map(stubs.map((stub, i) => [stub.id, groupLetter(anchor(mythicBase(lowers[i]) ?? lowers[i]))]));
}

/** Mirrors `letter_id` in `crates/web/src/views/browse.rs`. */
export function letterId(letter: string): string {
  return letter === "#" ? "letter-other" : `letter-${letter}`;
}

/**
 * Open the app and wait for the reader, downloading the library only when this profile has no
 * active library. Tests that must observe the installation offer use a clean profile and click
 * Download themselves; this helper is safe from an already-installed profile.
 */
let preinstalled = false;
/**
 * Set by the `installedTest` context fixture while its test runs. A copied profile that shows the
 * Download offer has lost its library; the test would silently reinstall and only get slower, so
 * that case fails instead.
 */
export function expectPreinstalled(on: boolean) {
  preinstalled = on;
}

/**
 * `freshBooks: true` keeps the profile new, so the first-run default (Paizo Rulebooks) applies.
 * Without it the helper first records that the profile's book choice is settled, the state of a
 * profile from before the default existed, so tests keep the library with every book active.
 * That is the only way a test changes the default: the app has no switch for it.
 */
export async function installLibrary(page: Page, options: { freshBooks?: boolean } = {}) {
  await page.goto("./");
  const reader = page.getByRole("navigation", { name: "Primary" });
  const download = page.getByRole("button", { name: "Download", exact: true });
  await reader.or(download).waitFor({ state: "visible", timeout: 90_000 });
  if (await download.isVisible()) {
    if (preinstalled) {
      throw new Error("The pre-installed profile copy has no library: the profile copy did not carry the browser's site data.");
    }
    if (!options.freshBooks) await settleBookDefaults(page);
    await download.click();
  }
  await reader.waitFor({ state: "visible", timeout: 90_000 });
  // Home reads the catalog from the library cache after the reader appears. Let that finish:
  // a reload or navigation that interrupts an in-flight Cache read is a page error in WebKit
  // ("Context is stopped"), and a pre-installed profile reaches this point almost at once.
  await homeCategories(page).first().waitFor({ state: "visible", timeout: 90_000 });
  // Home also warms the search index in the background. Leaving or reloading while that read is
  // in flight is the same WebKit page error on the next screen, and two specs (journeys and
  // relationships) navigated away quickly enough to hit it.
  await waitHomeIdle(page);
}

/** Writes the `book_defaults` marker as `done`, before the first library is activated. */
async function settleBookDefaults(page: Page) {
  await page.evaluate(() => new Promise<void>((resolve, reject) => {
    const request = indexedDB.open("cast-iron");
    request.onerror = () => reject(request.error);
    request.onsuccess = () => {
      const db = request.result;
      const tx = db.transaction("meta", "readwrite");
      tx.objectStore("meta").put("done", "book_defaults");
      tx.oncomplete = () => { db.close(); resolve(); };
      tx.onerror = () => reject(tx.error);
    };
  }));
}

export async function waitReady(page: Page) {
  await expect(page.getByRole("navigation", { name: "Primary" })).toBeVisible({ timeout: 90_000 });
}

/**
 * Opens every closed group and every `Show all` row inside `scope`, so rows that a long list
 * builds only on demand are on the page. Groups open first because `Show all` sits inside one.
 * The selector excludes open rows, so each click shrinks the set: always click the first.
 */
export async function openAllRows(scope: Locator) {
  for (const selector of ["details.rel-group:not([open]) > summary", "details.backlink-more:not([open]) > summary"]) {
    const closed = scope.locator(selector);
    while (await closed.count()) await closed.first().click();
  }
}

/**
 * The service worker controls this page (needed before any offline claim).
 *
 * `clients.claim()` can run before this page is ready to observe it, which leaves
 * `controller` null until a navigation. Wait for an active registration, give the
 * claim a short window, and otherwise reload once so the active worker controls
 * the new document.
 */
export async function waitControlled(page: Page) {
  await page.evaluate(() => navigator.serviceWorker.ready);
  const claimed = await page
    .waitForFunction(() => !!navigator.serviceWorker.controller, undefined, { timeout: 10_000 })
    .then(() => true)
    .catch(() => false);
  if (!claimed) {
    await page.reload();
    await page.waitForFunction(() => !!navigator.serviceWorker.controller);
  }
}

export async function activeLibrary(page: Page) {
  return page.evaluate(
    () =>
      new Promise<any>((resolve, reject) => {
        const open = indexedDB.open("cast-iron");
        open.onerror = () => reject(open.error);
        open.onsuccess = () => {
          const db = open.result;
          if (!db.objectStoreNames.contains("meta")) {
            db.close();
            return resolve(null);
          }
          const get = db.transaction("meta").objectStore("meta").get("active_library");
          get.onsuccess = () => {
            db.close();
            resolve(get.result ?? null);
          };
          get.onerror = () => reject(get.error);
        };
      }),
  );
}

/** One `meta` record of the app's IndexedDB, or null. */
export function storedMeta(page: Page, key: string): Promise<any> {
  return page.evaluate(
    (key) =>
      new Promise((resolve, reject) => {
        const open = indexedDB.open("cast-iron");
        open.onerror = () => reject(open.error);
        open.onsuccess = () => {
          const db = open.result;
          if (!db.objectStoreNames.contains("meta")) {
            db.close();
            return resolve(null);
          }
          const get = db.transaction("meta").objectStore("meta").get(key);
          get.onsuccess = () => {
            db.close();
            resolve(get.result ?? null);
          };
          get.onerror = () => {
            db.close();
            reject(get.error);
          };
        };
      }),
    key,
  );
}

/** Writes one `meta` record of the app's IndexedDB. */
export function writeMeta(page: Page, key: string, value: unknown): Promise<void> {
  return page.evaluate(
    ({ key, value }) =>
      new Promise<void>((resolve, reject) => {
        const open = indexedDB.open("cast-iron");
        open.onerror = () => reject(open.error);
        open.onsuccess = () => {
          const db = open.result;
          const tx = db.transaction("meta", "readwrite");
          tx.objectStore("meta").put(value, key);
          tx.oncomplete = () => {
            db.close();
            resolve();
          };
          tx.onerror = () => reject(tx.error);
        };
      }),
    { key, value },
  );
}

/** Removes one `meta` record, so the next app start reads its default. */
export function deleteMeta(page: Page, key: string): Promise<void> {
  return page.evaluate(
    (key) =>
      new Promise<void>((resolve, reject) => {
        const open = indexedDB.open("cast-iron");
        open.onerror = () => reject(open.error);
        open.onsuccess = () => {
          const db = open.result;
          const tx = db.transaction("meta", "readwrite");
          tx.objectStore("meta").delete(key);
          tx.oncomplete = () => {
            db.close();
            resolve();
          };
          tx.onerror = () => reject(tx.error);
        };
      }),
    key,
  );
}

/** Cache name -> request paths relative to the app base (document-relative `content/...` keys). */
export async function cacheContents(page: Page): Promise<Record<string, string[]>> {  return page.evaluate(async () => {
    const out: Record<string, string[]> = {};
    const base = new URL("./", document.baseURI).pathname;
    for (const name of await caches.keys()) {
      const cache = await caches.open(name);
      out[name] = (await cache.keys()).map((r) => new URL(r.url).pathname.slice(base.length));
    }
    return out;
  });
}

export const contentCaches = (all: Record<string, string[]>) =>
  Object.keys(all).filter((n) => n.startsWith("cast-iron-content-"));

/** Run a search through the box and wait until the results for exactly this query are shown. */
export async function searchFor(page: Page, query: string) {
  await page.goto("#/search");
  const input = page.locator("#search-input");
  await input.fill(query);
  await waitResults(page, query);
}

/** The header's search icon: it opens the Search page with the field ready. */
export const searchIcon = (page: Page) => page.locator("header.app-header").getByRole("button", { name: "Search", exact: true });

/** The one search field of the app. It is in the page at all times, and shows on the Search page. */
export const searchField = (page: Page) => page.locator("#search-input");

/** The kinds of the Search page: links with their counts, `All` first and `Book sections` last. */
export const searchStrip = (page: Page) => page.getByRole("navigation", { name: "Kinds", exact: true });

/** One link of the strip of kinds, by its label. */
export const searchKind = (page: Page, label: string) =>
  page.locator(".search-strip, dialog[open] .single-choices").getByRole("link", { name: new RegExp(`^${label}(?: [\\d,]+)?$`) });

/** The count that the strip shows for a kind. */
export const searchKindCount = async (page: Page, label: string) =>
  num(await searchKind(page, label).locator(".jump-count").innerText());

/** The button of a filter menu of the Search page, by the field it filters: `spell_level`, `book`. */
export const searchFilter = (page: Page, field: string) => page.locator(`.search-menus #filter-btn-${field}`);

/** Opens a filter menu of the Search page and returns its panel. */
export async function openSearchFilter(page: Page, field: string) {
  const button = searchFilter(page, field);
  if ((await button.getAttribute("aria-expanded")) !== "true") await button.click();
  const panel = page.locator(`#${await button.getAttribute("aria-controls")}`);
  await expect(panel).toBeVisible();
  return panel;
}

/** The rows of the Search page: results, book sections, or what the empty page lists. */
export const searchRows = (page: Page) => page.locator(".search-page .hit-link:visible");

/** The rows of one list of the empty Search page, such as "Recently viewed". */
export const startRows = (page: Page, name: string) => page.locator(".search-page").getByRole("region", { name }).getByRole("listitem");

/**
 * Opens Search from the header icon. A mouse click makes Playwright scroll the sticky header's
 * natural position into view, which moves a scrolled page. Pass `keyboard` to open with the Enter
 * key and keep the scroll position under test.
 */
export async function openSearch(page: Page, { keyboard = false } = {}) {
  if (keyboard) {
    // `locator.focus()` scrolls a sticky element's natural position into view as well.
    await searchIcon(page).evaluate((el) => el.focus({ preventScroll: true }));
    await page.keyboard.press("Enter");
  } else {
    await searchIcon(page).click();
  }
  await expect(page.locator(".search-page")).toBeVisible();
  await expect(searchField(page)).toBeFocused();
}

/** Leaves Search with Escape, for the page that it was opened from. */
export async function leaveSearch(page: Page) {
  await page.keyboard.press("Escape");
  await expect(page.locator(".search-page")).toHaveCount(0);
  await expect(searchField(page)).toBeHidden();
}

/** Searches from another page: the header icon, the words, Enter. Waits for exactly these results. */
export async function searchFromHeader(page: Page, query: string) {
  // On the Search page the icon goes to the field and keeps the kind, so leave it first.
  if (page.url().includes("#/search")) await page.goto("#/");
  await openSearch(page);
  await searchField(page).fill(query);
  await page.keyboard.press("Enter");
  await waitResults(page, query);
}

/** The starred entries on Home. */
export const homeStars = (page: Page) => page.getByRole("region", { name: "Starred", exact: true });

/** Shows every star on Home, each with the button that takes it away. */
export async function showAllStars(page: Page) {
  const all = homeStars(page).getByRole("button", { name: /^All [\d,]+$/ });
  await all.click();
  await expect(homeStars(page).getByRole("button", { name: "Done" })).toBeVisible();
}

/** The categories on Home: links with their counts. */
export const homeCategories = (page: Page) => page.getByRole("region", { name: "Categories", exact: true }).getByRole("listitem").getByRole("link");

/** One category on Home, by its name. */
export const homeCategory = (page: Page, name: string) =>
  homeCategories(page).filter({ has: page.locator("span:first-child", { hasText: new RegExp(`^${name}$`) }) });

/** The rows of Continue on Home. */
export const homeContinue = (page: Page) => page.getByRole("region", { name: "Continue", exact: true }).getByRole("link");

export async function waitResults(page: Page, query: string) {
  await expect(page.locator(".results-region")).toHaveAttribute("data-query", query);
  await expect(page.locator(".results-region")).toHaveAttribute("data-search-ms", /.+/);
  await expect(page.locator(".results .hit, .search-none").first()).toBeVisible();
}

export const hitTitles = (page: Page) => page.locator(".results > .hit > .hit-link > .hit-title, .results > .hit > details > summary .hit-title").allInnerTexts();

/** Bytes of a number like "11.2 MB" are not needed; the installer shows the size as text. */
export const pct = (values: number[], p: number) => {
  const sorted = [...values].sort((a, b) => a - b);
  return sorted[Math.min(sorted.length - 1, Math.ceil(p * sorted.length) - 1)];
};

/** Table blocks of an entry body in document order (lists and quotes nest blocks). */
export function tablesOf(blocks: any[]): any[] {
  const found: any[] = [];
  const walk = (list: any[]) => {
    for (const block of list) {
      if (block.t === "table") found.push(block);
      else if (block.t === "list") block.items.forEach(walk);
      else if (block.t === "quote") walk(block.content);
    }
  };
  walk(blocks);
  return found;
}
export const tableRows = (t: any): any[] => [...(t.head ?? []), ...t.body, ...(t.foot ?? [])];
export const spans = (c: any) => (c.colspan ?? 1) > 1 || (c.rowspan ?? 1) > 1;

import crypto from "node:crypto";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import zlib from "node:zlib";
import { DIST, GENERATED, distManifest, loadCorpus, logicalPath, type Entry, type ManifestFile } from "./fixtures";

const sha256 = (bytes: Buffer) => crypto.createHash("sha256").update(bytes).digest("hex");

/**
 * The decoded bytes of a file of the served library (`dist/content`), found by its manifest row.
 * `dist` holds the stored bytes: a row with `gzip` (schema 8) is gunzipped, a plain row is read
 * as it is. Every helper that reads library bytes goes through this one.
 */
export function readLibraryFile(file: ManifestFile): Buffer {
  const stored = fs.readFileSync(path.join(DIST, "content", file.path));
  return file.gzip ? zlib.gunzipSync(stored) : stored;
}

/** The file of the served library with the logical path `name` (relative to the version directory). */
export function findLibraryFile(manifest: { content_version: string; files: ManifestFile[] }, name: string): ManifestFile {
  const wanted = `${manifest.content_version}/${name}`;
  const file = manifest.files.find((candidate) => logicalPath(candidate) === wanted);
  if (!file) throw new Error(`the library has no ${name}`);
  return file;
}

/**
 * Writes `decoded` as the new content of the file that `file` describes, under
 * `<dir>/content/<file.path>`, and returns the manifest row for it. A row with `gzip` is stored
 * gzipped: the row then holds the new stored hash and size, and the new decoded hash and size
 * under `gzip`. The gzip bytes need not equal the compiler's, because the manifest holds the hashes.
 */
export function writeLibraryFile(dir: string, file: ManifestFile, decoded: Buffer): ManifestFile {
  const stored = file.gzip ? zlib.gzipSync(decoded, { level: 6 }) : decoded;
  const target = path.join(dir, "content", file.path);
  fs.mkdirSync(path.dirname(target), { recursive: true });
  fs.writeFileSync(target, stored);
  const row: ManifestFile = { ...file, sha256: sha256(stored), bytes: stored.length };
  if (file.gzip) row.gzip = { sha256: sha256(decoded), bytes: decoded.length };
  return row;
}

/**
 * Builds an alternative library in a temp directory: the served library with legal.json changed.
 * The result is laid out as `<dir>/content/manifest.json` and `<dir>/content/<version>/...`,
 * which the test server overlays on dist. The version follows the compiler's documented rule
 * (sha256 of the sorted "path:sha256" lines of the stored files), but the client must not depend
 * on that. Files are read decoded and stored the way their rows store them: gzipped when dist's
 * rows carry `gzip`, plain for a library of schema 7 or older. `dropFromBook` also removes one
 * entry from one book's membership in the catalog, as a library update can (#543): the entry
 * stays in the library under another book. `patchSources` changes only publication metadata
 * in the JSON header, leaving the binary entry rows intact.
 */
export function buildUpdatedLibrary(
  marker: string,
  options: {
    dropFromBook?: { book: string; entryId: string };
    patchSources?: (sources: { id: string; title: string; printing?: number }[]) => void;
  } = {},
) {
  const old = distManifest();
  const oldPrefix = `${old.content_version}/`;
  // Each file by its logical name, decoded; `gz` keeps the way its row stores it.
  const files = new Map<string, { decoded: Buffer; gz: boolean }>();
  for (const f of old.files) files.set(logicalPath(f).slice(oldPrefix.length), { decoded: readLibraryFile(f), gz: !!f.gzip });
  const legalFile = files.get("legal.json")!;
  const legal = JSON.parse(legalFile.decoded.toString());
  legal.community_use_notice += ` ${marker}`;
  legalFile.decoded = Buffer.from(JSON.stringify(legal));
  if (options.dropFromBook) {
    const file = files.get("catalog.bin")!;
    file.decoded = decodeCatalog(file.decoded, options.dropFromBook);
  }

  if (options.patchSources) {
    const file = files.get("catalog.bin")!;
    const end = file.decoded.indexOf(10);
    const header = JSON.parse(file.decoded.toString("utf8", 0, end));
    options.patchSources(header.sources);
    file.decoded = Buffer.concat([Buffer.from(JSON.stringify(header)), file.decoded.subarray(end)]);
  }

  // The stored files, sorted by stored name: the version hashes these lines, as the compiler does.
  const stored = [...files]
    .map(([name, { decoded, gz }]) => ({
      name: gz ? `${name}.gz` : name,
      decoded,
      gz,
      bytes: gz ? zlib.gzipSync(decoded, { level: 6 }) : decoded,
    }))
    .sort((a, b) => (a.name < b.name ? -1 : a.name > b.name ? 1 : 0));
  const lines = stored.map((f) => `${f.name}:${sha256(f.bytes)}\n`).join("");
  const version = `v${crypto.createHash("sha256").update(lines).digest("hex").slice(0, 16)}`;
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "cast-iron-e2e-v2-"));
  for (const f of stored) {
    const target = path.join(dir, "content", version, f.name);
    fs.mkdirSync(path.dirname(target), { recursive: true });
    fs.writeFileSync(target, f.bytes);
  }
  const manifest = {
    ...old,
    content_version: version,
    total_bytes: stored.reduce((n, f) => n + f.bytes.length, 0),
    files: stored.map((f): ManifestFile => ({
      path: `${version}/${f.name}`,
      sha256: sha256(f.bytes),
      bytes: f.bytes.length,
      ...(f.gz ? { gzip: { sha256: sha256(f.decoded), bytes: f.decoded.length } } : {}),
    })),
  };
  fs.writeFileSync(path.join(dir, "content/manifest.json"), JSON.stringify(manifest));
  return { dir, version, manifest, cleanup: () => fs.rmSync(dir, { recursive: true, force: true }) };
}

/**
 * An overlay of the served library with `expanded_in` rows added to entries (#460). No pinned
 * corpus has the field yet, so this is how a spec gets a credit. `credits` maps an entry id to
 * its rows. Only the entry shards that hold those entries change: the overlay writes them and a
 * manifest with their new hashes and sizes under the same content version, and every other file
 * keeps coming from dist. The client still verifies each shard against the manifest.
 */
export function buildLibraryWithExpandedIn(
  credits: Record<string, { publication: string; page?: string; via?: string }[]>,
) {
  return buildLibraryWithEntryPatch("expanded-in", Object.keys(credits), (entry) => {
    entry.expanded_in = credits[entry.id];
  });
}

/**
 * An overlay of the served library in which one archetype is in corpus format 4 (#540): its body
 * is headed printed prose, `fields.features` lists the headings, and its trades name them
 * through `by`. The pinned corpus types 81 archetypes (v0.1.46), so the overlay replaces the whole
 * `by` of the entry's trades: a spec gets exactly the feature heads and links it describes, whatever
 * the data prints. `by` maps the printed name of a trade to the anchors that state it; a trade it
 * does not name has no `by`. The entry's shard and `trades.json` change; every other file keeps
 * coming from dist.
 */
export function buildLibraryWithFeatures(
  id: string,
  body: any[],
  features: { anchor: string; level?: number }[],
  by: Record<string, string[]>,
) {
  return buildLibraryWithEntryPatch(
    "features",
    [id],
    (entry) => {
      entry.body = body;
      entry.fields = { ...entry.fields, features };
    },
    (trades) => {
      const row = trades.entries.find((candidate: any) => candidate.id === id);
      if (!row) throw new Error(`trades.json has no row for ${id}`);
      for (const trade of row.trades) {
        if (by[trade.printed]) trade.by = by[trade.printed];
        else delete trade.by;
      }
    },
  );
}

/**
 * An overlay of the served library in which one class option has `fields.ability_type` (owner
 * ruling 63 of #540): no pinned corpus types one yet. Only that entry's shard and the manifest
 * change; the content version stays the same.
 */
export function buildLibraryWithAbilityType(id: string, abilityType: string) {
  return buildLibraryWithEntryPatch("ability-type", [id], (entry) => {
    entry.fields = { ...entry.fields, ability_type: abilityType };
  });
}

/**
 * The v0.1.59 bodies, in the import form (`Flavor:`, `Ability:` and `Gained:` rows), of the hexes
 * Evil Eye and Flight and the rage power Auspicious Mark, keyed by entry id
 * (`tests/e2e/fixtures/import-form-options.json`). The pinned corpus prints the hexes as prose
 * since v0.1.63, and the class-option phase of #540 converts every other option the same way, so a
 * test of the power layout (`powers::plan`) takes its body from here and not from whichever
 * entries are still in the import form.
 */
export function importFormBodies(): Record<string, any[]> {
  const file = path.resolve(__dirname, "../fixtures/import-form-options.json");
  const fixture: Record<string, { body: any[] }> = JSON.parse(fs.readFileSync(file, "utf8"));
  return Object.fromEntries(Object.entries(fixture).map(([id, entry]) => [id, entry.body]));
}

/**
 * An overlay of the served library in which the named class options have the given body in the
 * import form, and neither `fields.features` nor `fields.ability_type`: the entry goes through the
 * class-option power layout, as every option did before #540 converted it. `bodies` maps an
 * entry id to its body. Only those entries' shards and the manifest change.
 */
export function buildLibraryWithImportBodies(bodies: Record<string, any[]>) {
  return buildLibraryWithEntryPatch("import-bodies", Object.keys(bodies), (entry) => {
    entry.body = bodies[entry.id];
    const { features: _features, ability_type: _abilityType, ...fields } = entry.fields ?? {};
    entry.fields = fields;
  });
}

/**
 * Rewrites the shards of the named entries with `patch`, and the manifest hashes with them.
 * With `patchTrades`, `trades.json` is rewritten too.
 */
export function buildLibraryWithEntryPatch(
  label: string,
  ids: string[],
  patch: (entry: any) => void,
  patchTrades?: (trades: any) => void,
) {
  const old = distManifest();
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), `cast-iron-e2e-${label}-`));
  const wanted = new Set(ids);
  const left = new Set(ids);
  // New decoded bytes by the manifest path of the file (its stored path).
  const changed = new Map<string, Buffer>();
  for (const file of old.files) {
    if (!/^[^/]+\/entries\/[^/]+\.json$/.test(logicalPath(file))) continue;
    const entries = JSON.parse(readLibraryFile(file).toString("utf8"));
    let touched = false;
    for (const entry of entries) {
      if (!wanted.has(entry.id)) continue;
      patch(entry);
      left.delete(entry.id);
      touched = true;
    }
    if (touched) changed.set(file.path, Buffer.from(JSON.stringify(entries)));
  }
  if (left.size) throw new Error(`no entry shard holds: ${[...left].join(", ")}`);
  if (patchTrades) {
    const tradesFile = old.files.find((file) => logicalPath(file).endsWith("/trades.json"));
    if (!tradesFile) throw new Error("the library has no trades.json");
    const trades = JSON.parse(readLibraryFile(tradesFile).toString("utf8"));
    patchTrades(trades);
    changed.set(tradesFile.path, Buffer.from(JSON.stringify(trades)));
  }
  const files = old.files.map((file) => {
    const decoded = changed.get(file.path);
    return decoded ? writeLibraryFile(dir, file, decoded) : file;
  });
  const total_bytes = files.reduce((n, file) => n + file.bytes, 0);
  fs.mkdirSync(path.join(dir, "content"), { recursive: true });
  fs.writeFileSync(path.join(dir, "content/manifest.json"), JSON.stringify({ ...old, total_bytes, files }));
  return { dir, cleanup: () => fs.rmSync(dir, { recursive: true, force: true }) };
}

/**
 * A manifest overlay that leaves out `books.json`, so the client installs a library with no
 * book order. The legacy `#/browse/source/<id>` route then renders its kind groups instead of
 * the book doorway, which lets the acceptance test compare the header against those links.
 * Recovery tests also omit other indexes that older libraries lack. The content version
 * stays the same, so the unchanged files keep coming from dist.
 */
export function buildLibraryWithoutBooks(...otherIndexes: string[]) {
  const old = distManifest();
  const omitted = new Set(["books.json", ...otherIndexes].map((name) => findLibraryFile(old, name)));
  const files = old.files.filter((file) => !omitted.has(file));
  const total_bytes = files.reduce((sum, file) => sum + file.bytes, 0);
  const manifest = { ...old, total_bytes, files };
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "cast-iron-e2e-no-books-"));
  fs.mkdirSync(path.join(dir, "content"), { recursive: true });
  fs.writeFileSync(path.join(dir, "content/manifest.json"), JSON.stringify(manifest));
  return { dir, manifest, cleanup: () => fs.rmSync(dir, { recursive: true, force: true }) };
}

/**
 * A manifest overlay that leaves out `backlinks.json` and its shards and presents the library
 * as schema 3, so the client sees a library built before the reverse index existed. The
 * content version stays the same, so every other file keeps coming from dist.
 */
export function buildLibraryWithoutBacklinks() {
  const old = distManifest();
  const isBacklink = (f: ManifestFile) => /\/backlinks\.json$/.test(logicalPath(f)) || /\/backlinks\//.test(logicalPath(f));
  const removed = old.files.filter(isBacklink);
  const files = old.files.filter((f) => !isBacklink(f));
  const total_bytes = old.total_bytes - removed.reduce((n, f) => n + f.bytes, 0);
  // A real schema-3 reader expects a JSON catalog, even when using newer entry shards.
  const idx = files.findIndex(f => logicalPath(f).endsWith("/catalog.bin"));
  const catalog = files[idx];
  const decoded = decodeCatalog(readLibraryFile(catalog));
  const manifest = { ...old, schema_version: 3, total_bytes, files };
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "cast-iron-e2e-no-backlinks-"));
  files[idx] = writeLibraryFile(dir, {...catalog, path: catalog.path.replace("catalog.bin", "catalog.json")},
    Buffer.from(JSON.stringify(decoded)));
  manifest.total_bytes += files[idx].bytes - catalog.bytes;
  fs.mkdirSync(path.join(dir, "content"), { recursive: true });
  fs.writeFileSync(path.join(dir, "content/manifest.json"), JSON.stringify(manifest));
  return { dir, manifest, cleanup: () => fs.rmSync(dir, { recursive: true, force: true }) };
}

/**
 * A manifest-only overlay with a different content version, for the automatic update check.
 * The files are the served library's with the new version prefix, so the client accepts the
 * manifest. None of those files exists: the check must never download anything, and the test
 * never taps Download.
 */
export function buildNewerManifest() {
  const old = distManifest();
  const version = `vnext${Date.now().toString(36)}`;
  const prefix = `${old.content_version}/`;
  const files = old.files.map((file) => ({
    ...file,
    path: `${version}/${file.path.slice(prefix.length)}`,
  }));
  const manifest = { ...old, content_version: version, files };
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "cast-iron-e2e-manifest-"));
  fs.mkdirSync(path.join(dir, "content"), { recursive: true });
  fs.writeFileSync(path.join(dir, "content/manifest.json"), JSON.stringify(manifest));
  return { dir, version, manifest, cleanup: () => fs.rmSync(dir, { recursive: true, force: true }) };
}

/**
 * An overlay of the served library in which every file is gzipped again with node's zlib
 * (design 2026-11-27, slice 2). Since schema 8 dist already ships gzip rows, so the overlay holds
 * the same decoded files as dist under different stored bytes, and so a different content version:
 * a second library of the same content, for a spec that installs one library over another. Each
 * row stores the `.gz` bytes (`path`, `sha256`, `bytes`) and carries the decoded hash and size
 * under `gzip`. The gzip bytes need not equal the compiler's (the manifest holds the hashes). It
 * also works on a dist of schema 7 or older, whose plain files it gzips: slice 1 lets any schema
 * carry gzip rows. Laid out like `buildUpdatedLibrary`: `<dir>/content/manifest.json` and
 * `<dir>/content/<version>/<name>.gz`.
 */
export function buildGzippedLibrary() {
  const old = distManifest();
  const oldPrefix = `${old.content_version}/`;
  const sha = sha256;
  const stored = new Map<string, { gz: Buffer; decoded: Buffer }>();
  for (const f of old.files) {
    if (f.path === `${oldPrefix}manifest.json`) continue;
    // Decode to the logical file first: dist already ships gzip rows.
    const decoded = readLibraryFile(f);
    stored.set(`${logicalPath(f).slice(oldPrefix.length)}.gz`, { gz: zlib.gzipSync(decoded, { level: 6 }), decoded });
  }
  const sorted = [...stored.keys()].sort();
  const lines = sorted.map((p) => `${p}:${sha(stored.get(p)!.gz)}\n`).join("");
  const version = `v${crypto.createHash("sha256").update(lines).digest("hex").slice(0, 16)}`;
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "cast-iron-e2e-gzip-"));
  for (const p of sorted) {
    const target = path.join(dir, "content", version, p);
    fs.mkdirSync(path.dirname(target), { recursive: true });
    fs.writeFileSync(target, stored.get(p)!.gz);
  }
  const manifest = {
    ...old,
    content_version: version,
    total_bytes: sorted.reduce((n, p) => n + stored.get(p)!.gz.length, 0),
    files: sorted.map((p) => {
      const { gz, decoded } = stored.get(p)!;
      return {
        path: `${version}/${p}`,
        sha256: sha(gz),
        bytes: gz.length,
        gzip: { sha256: sha(decoded), bytes: decoded.length },
      };
    }),
  };
  fs.writeFileSync(path.join(dir, "content/manifest.json"), JSON.stringify(manifest));
  return { dir, version, manifest, cleanup: () => fs.rmSync(dir, { recursive: true, force: true }) };
}

/** The groups of Manage books in their order, with the last part of the address of each. */
export const MANAGED_GROUPS = [
  ["Rulebooks", "rulebooks"],
  ["Player Companions", "player-companions"],
  ["Campaign Setting", "campaign-setting"],
  ["Adventures", "adventures"],
  ["Other", "other"],
  ["Third party", "third-party"],
] as const;

/** The address of the group that holds a book, on Manage books. Restated from `book_tier.rs`. */
export function managedGroup(book: string): string {
  const source = loadCorpus().catalog.sources.find((row: any) => row.id === book || row.title === book);
  if (!source) throw new Error(`The compiled catalog has no book ${JSON.stringify(book)}.`);
  const byCategory: Record<string, string> = {
    RPG: "rulebooks",
    "Player Companion": "player-companions",
    "Campaign Setting": "campaign-setting",
    "Adventure Path": "adventures",
    Module: "adventures",
    Society: "adventures",
  };
  const group = source.third_party
    ? "third-party"
    : byCategory[source.category ?? ""] ?? (source.series_kind ? "adventures" : "other");
  return `#/books/manage/${group}`;
}

/** Opens the group of a book (an id or a title) on Manage books, and waits for its row. */
export async function openManagedGroup(page: Page, book: string) {
  await page.goto(managedGroup(book));
  await waitReady(page);
  const { id } = loadCorpus().catalog.sources.find((row: any) => row.id === book || row.title === book)!;
  await expect(page.locator(`.manage-books [data-book-id="${id}"]`)).toBeVisible();
}

/** The ids of the books that Manage books shows as on, from all its groups. It ends on the page of the groups. */
export async function managedOn(page: Page): Promise<string[]> {
  const on: string[] = [];
  for (const [, slug] of MANAGED_GROUPS) {
    if ((await page.locator(`#group-switch-${slug}`).count()) === 0) continue;
    await page.goto(`#/books/manage/${slug}`);
    await expect(page.locator(`.manage-group a[aria-current][href$="/${slug}"]`)).toHaveCount(1);
    on.push(...await page.locator(".manage-books [data-book-id]").evaluateAll((rows) =>
      rows.filter((row) => row.querySelector("input")!.checked).map((row) => row.getAttribute("data-book-id")!)));
  }
  await page.goto("#/books/manage");
  await expect(page.getByRole("heading", { level: 1, name: "Manage books", exact: true })).toBeVisible();
  return on.sort();
}

/**
 * Open every priority-tier group on the Books page. Only Rulebooks start open, so a test that
 * reaches a book by title opens the groups first. Waits for the groups to be in the document.
 */
export async function openBookGroups(page: Page) {
  await expect(page.locator(".book-tier").first()).toBeVisible();
  const closed = page.locator('.tier-toggle[aria-expanded="false"]');
  // Each click removes one match, so always take the first.
  for (let left = await closed.count(); left > 0; left--) await closed.first().click();
  await expect(page.locator('.tier-toggle[aria-expanded="false"]')).toHaveCount(0);
  // Adventures nests series disclosures (#159). A caller that asks for the rows opens those
  // too, so the same helper reaches every book. Wait for the tier body before counting them.
  await expect(page.locator(".adventure-group").first()).toBeVisible();
  const series = page.locator('.series-toggle[aria-expanded="false"]');
  for (let left = await series.count(); left > 0; left--) {
    await series.first().click();
  }
  await expect(page.locator('.series-toggle[aria-expanded="false"]')).toHaveCount(0);
}

/** Follow the publication directory through its row link to the book page. */
export async function openBookContents(page: Page, title: string) {
  await page.goto("#/books");
  await openBookGroups(page);
  const row = page.locator("a.book-directory-row").filter({ has: page.locator(".cat-name", { hasText: new RegExp(`^${title.replace(/[.*+?^${}()|[\]\\]/g, "\\$&")}$`) }) });
  await row.click();
  // A route change moves focus to <main> on the next animation frame so screen readers announce the
  // page. A key pressed on a contents control before that move lands on <main> instead, and the
  // control never reacts. Wait for the move rather than racing it.
  await expect(page.getByRole("heading", { level: 1, name: title, exact: true })).toBeVisible();
  await expect(page.locator("main#main")).toBeFocused();
}

/**
 * Let a pending route change finish its focus move. The app moves focus to <main> one animation
 * frame after a route change; typing before that frame can lose keys to <main>. Two frames
 * guarantee the move has run, without depending on whether the route actually changed.
 */
export async function afterRouteFrame(page: Page) {
  await page.evaluate(() => new Promise<void>((resolve) => requestAnimationFrame(() => requestAnimationFrame(() => resolve()))));
}

/** Leaves the page and comes back to it, as from another tab. Without the `blur`, the app takes two returns within
 *  200 ms as the two events of one (`on_return` in `views/util.rs`). */
export async function comeBack(page: Page) {
  await page.evaluate(() => {
    window.dispatchEvent(new Event("blur"));
    document.dispatchEvent(new Event("visibilitychange", { bubbles: true }));
  });
}

/** Click "Show more results" until the whole grouped result list is on screen. */
export async function showAllResults(page: Page) {
  // The empty page also has rows: what was viewed. They do not count as results.
  await expect(page.locator(".result-count")).toHaveText(/result/);
  await expect(page.locator(".results .hit").first()).toBeVisible();
  const more = page.getByRole("button", { name: "Show more results" });
  for (let i = 0; i < 60; i++) {
    if (!(await more.isVisible().catch(() => false))) return;
    const before = await page.locator(".results .hit").count();
    await more.click();
    await expect.poll(() => page.locator(".results .hit").count()).toBeGreaterThan(before);
  }
}

/** Open a publication choice before following its permanent entry link. */
export async function revealSourceChoice(link: import("@playwright/test").Locator) {
  await expect(link).toBeAttached();
  const disclosure = link.locator("xpath=ancestor::details[1]");
  if (await disclosure.count() && !(await disclosure.evaluate((el: HTMLDetailsElement) => el.open))) {
    await disclosure.locator(":scope > summary").click();
  }
}

/**
 * Corpus selection. Expectations must come from the library that was built, not from one
 * dataset's ids or titles, so a test that needs "a spell with a stat block" or "a class"
 * asks the compiled corpus and uses what it returns.
 */
export function corpusEntry(kind: string, title: string): Entry {
  const found = [...loadCorpus().entries.values()].find((e) => e.kind === kind && e.title === title);
  if (!found) throw new Error(`The compiled corpus has no ${kind} titled ${JSON.stringify(title)}.`);
  return found;
}

export function firstEntry(what: string, predicate: (entry: Entry) => boolean): Entry {
  const found = [...loadCorpus().entries.values()].find(predicate);
  if (!found) throw new Error(`The compiled corpus has no entry for ${what}.`);
  return found;
}

/** Plain text of an inline content array. */
export function inlineText(nodes: any[]): string {
  return nodes
    .map((node) => (typeof node.v === "string" ? node.v : inlineText(node.c ?? [])))
    .join("");
}

/** Entry links in a body, in document order: the target id and its optional heading anchor. */
export function bodyLinks(body: any[]): { target: string; anchor?: string; text: string }[] {
  const found: { target: string; anchor?: string; text: string }[] = [];
  const walk = (value: any) => {
    if (Array.isArray(value)) return value.forEach(walk);
    if (!value || typeof value !== "object") return;
    if (value.t === "link" && typeof value.target === "string") {
      found.push({ target: value.target, anchor: value.anchor, text: inlineText(value.c ?? []) });
    } else if (value.t === "entry_link" && typeof value.target === "string") {
      // Rules entries keep cross-references inline as entry links.
      found.push({ target: value.target, text: value.title ?? "" });
    }
    Object.values(value).forEach(walk);
  };
  walk(body);
  return found;
}

/** All text of an entry body, joined with spaces. */
export function bodyText(entry: Entry): string {
  const parts: string[] = [];
  const walk = (value: any) => {
    if (Array.isArray(value)) return value.forEach(walk);
    if (!value || typeof value !== "object") return;
    if (typeof value.v === "string") parts.push(value.v);
    Object.values(value).forEach(walk);
  };
  walk(entry.body);
  return parts.join(" ");
}

/** True when the body contains a block of this type. */
export function hasBlock(entry: Entry, type: string): boolean {
  let found = false;
  const walk = (value: any) => {
    if (Array.isArray(value)) return value.forEach(walk);
    if (!value || typeof value !== "object") return;
    if (value.t === type) found = true;
    Object.values(value).forEach(walk);
  };
  walk(entry.body);
  return found;
}

/** Every heading block of an entry body, in document order, with or without an anchor. */
export function bodyHeadings(entry: Entry): { anchor?: string; text: string; level: number; content: any[] }[] {
  const found: { anchor?: string; text: string; level: number; content: any[] }[] = [];
  const walk = (value: any) => {
    if (Array.isArray(value)) return value.forEach(walk);
    if (!value || typeof value !== "object") return;
    if (value.t === "heading") {
      found.push({
        anchor: value.anchor,
        // Same text as Rust `plain_text`: a line break counts as a space.
        text: headingPlainText(value.content ?? []),
        level: value.level,
        content: value.content ?? [],
      });
    }
    Object.values(value).forEach(walk);
  };
  walk(entry.body);
  return found;
}

/** Anchored headings of an entry body, in document order. */
export function headingAnchors(entry: Entry): { anchor: string; text: string; level: number }[] {
  return bodyHeadings(entry).filter(
    (heading): heading is { anchor: string; text: string; level: number } => typeof heading.anchor === "string",
  );
}

/** Plain text as the reader derives a heading slug: a line break counts as a space. */
function headingPlainText(nodes: any[]): string {
  return nodes
    .map((node) =>
      node.t === "break" ? " " : typeof node.v === "string" ? node.v : headingPlainText(node.c ?? []),
    )
    .join("");
}

/** Lowercase `a-z0-9` words joined by `-`, as `rich::slugify` does. */
function slugify(text: string): string {
  let out = "";
  let pendingDash = false;
  for (const ch of text) {
    if (/^[A-Za-z0-9]$/.test(ch)) {
      if (pendingDash && out) out += "-";
      pendingDash = false;
      out += ch.toLowerCase();
    } else {
      pendingDash = true;
    }
  }
  return out;
}

/** Route anchors that target app elements on an entry page; content headings never take them. */
export const RESERVED_ANCHOR_KEYS = ["entry-related"];

/**
 * The URL anchor key of every heading of an entry body, in document order, or null for a heading
 * with no key. Mirrors `rich::keyed_headings`: the compiler anchor, else `sec-<slug>`; a repeated
 * key gets `-2`, `-3`, ..., skipping any literal key in the body and the reserved app keys.
 * The DOM id is `h-<key>`.
 */
export function headingKeys(entry: Entry): { key: string | null; text: string; level: number }[] {
  const headings = bodyHeadings(entry).map((heading) => {
    const slug = slugify(headingPlainText(heading.content));
    const base = heading.anchor ? heading.anchor : slug ? `sec-${slug}` : null;
    return { base, text: heading.text, level: heading.level };
  });
  const literal = new Set(headings.map((heading) => heading.base).filter((base): base is string => base !== null));
  const used = new Set(RESERVED_ANCHOR_KEYS);
  return headings.map(({ base, text, level }) => {
    if (base === null) return { key: null, text, level };
    let key = base;
    for (let suffix = 2; used.has(key); suffix++) {
      const candidate = `${base}-${suffix}`;
      if (!literal.has(candidate) && !used.has(candidate)) key = candidate;
    }
    used.add(key);
    return { key, text, level };
  });
}

export interface TocNode {
  title: string;
  entry?: string;
  anchor?: string;
  review?: string;
  children?: TocNode[];
}
export interface BookTree {
  source: string;
  title: string;
  basis: string;
  review: string[];
  chapters: TocNode[];
}

let cachedBooks: BookTree[] | undefined;
/** `books.json` of the compiled library, parsed once per worker. */
export function bookTrees(): BookTree[] {
  if (!cachedBooks) {
    const { version } = loadCorpus();
    const file = JSON.parse(fs.readFileSync(path.join(GENERATED, version, "books.json"), "utf8"));
    cachedBooks = file.books;
  }
  return cachedBooks!;
}

/** Every publication source, including web supplements with no chapter tree. */
export function bookSources(): string[] {
  return loadCorpus().catalog.sources.map((source) => source.id);
}

/** The kinds with a list page of their own: every kind except Rules (`EntryKind` in the schema). */
export const LINKED_KINDS = new Set([
  "spell",
  "feat",
  "creature",
  "item",
  "class",
  "prestige_class",
  "race",
  "skill",
  "affliction",
  "trap",
  "haunt",
  "deity",
  "template",
  "trait",
  "racial_trait",
  "archetype",
  "class_option",
]);
/**
 * Whether the chapters leave those kinds out. On since #158 (`LEAVE_OUT_LINKED_KINDS` in
 * `cast_iron_schema::books`); the tests follow this one switch.
 */
export const CONTENTS_LEAVES_OUT_LINKED_KINDS = true;
/** The kinds that chapters leave out right now. */
export const CONTENTS_HIDDEN_KINDS: Set<string> = CONTENTS_LEAVES_OUT_LINKED_KINDS ? LINKED_KINDS : new Set();

/** Mirror of `is_catch_all` in `views/book.rs`; the app never lists this chapter. */
function isCatchAll(node: TocNode): boolean {
  return node.title === "New entries (page order)";
}

/** Mirror of `shows_in_contents` in `views/book.rs`. */
function shownInContents(node: TocNode, kinds: Map<string, string>): boolean {
  if (isCatchAll(node)) return false;
  const ids = (n: TocNode): string[] => [...(n.entry ? [n.entry] : []), ...(n.children ?? []).flatMap(ids)];
  const all = ids(node);
  return all.length === 0 || all.some((id) => !CONTENTS_HIDDEN_KINDS.has(kinds.get(id) as string));
}

/**
 * The strip of a book page: its chapters, when they are known, and the kinds it holds. A book of up
 * to 30 entries has no strip.
 */
export const bookStrip = (page: Page) => page.getByRole("navigation", { name: "Parts of this book", exact: true });

/** The rows of the chapter list on a book page. */
export const chapterLinks = (page: Page) => page.locator("ol.book-rows > li > a");

/**
 * Whether a book opens on its chapters: they are known (other books have only lists by page,
 * `is_page_list`), and at least one of them holds rules.
 */
export const hasChapterList = (book: BookTree) =>
  book.chapters.some((node) => node.title !== "Page order" && node.title !== "Unpaged") && listedChapters(book).length > 0;

/** The chapters of a book with their real tree paths, as `chapter_rows` builds them. */
export function listedChapters(book: BookTree): { path: number[]; node: TocNode; title: string }[] {
  const kinds = new Map(loadCorpus().catalog.entries.map((stub) => [stub.id, stub.kind]));
  return book.chapters
    .map((node, index) => ({ path: [index], node }))
    .filter((row) => shownInContents(row.node, kinds))
    .map((row) => ({ ...row, title: row.node.title }));
}

/** A chapter's permanent id: its anchor, else a slug of its printed title, with collision suffixes. */
export function chapterIds(book: BookTree): { path: number[]; id: string }[] {
  const used = new Set<string>();
  return listedChapters(book).map(({ path, node }) => {
    const anchor = node.anchor && node.anchor.length > 0 ? node.anchor : undefined;
    const slug = slugify(node.title);
    const base = anchor ?? (slug || "chapter");
    let id = base;
    for (let suffix = 2; used.has(id); suffix++) id = `${base}-${suffix}`;
    used.add(id);
    return { path, id };
  });
}

/** The titles of the chapter list, as the page writes them. */
export function listedChapterTitles(book: BookTree): string[] {
  return listedChapters(book).map((row) => row.title);
}

/** Entries of a book in reading order: hidden kinds and the catch-all are skipped. */
export function bookReadingOrder(book: BookTree): string[] {
  const kinds = new Map(loadCorpus().catalog.entries.map((stub) => [stub.id, stub.kind]));
  const order: string[] = [];
  const walk = (nodes: TocNode[]) => {
    for (const node of nodes) {
      if (isCatchAll(node)) continue;
      if (node.entry && !CONTENTS_HIDDEN_KINDS.has(kinds.get(node.entry) as string)) order.push(node.entry);
      walk(node.children ?? []);
    }
  };
  walk(book.chapters);
  return order;
}

/** The chapter path of an entry in a book tree, or null when the book does not place it. */
export function pathToEntry(nodes: TocNode[], id: string, base: number[] = []): number[] | null {
  for (const [index, node] of nodes.entries()) {
    const path = [...base, index];
    if (node.entry === id && !node.children?.length) return path;
    if (node.children?.length) {
      const found = pathToEntry(node.children, id, path);
      if (found) return found;
    }
    if (node.entry === id) return path;
  }
  return null;
}

/** A catalog stub as the membership helpers read it. */
interface MemberStub {
  source: string;
  books?: string[];
  listed_books?: string[];
}

/**
 * The books an entry belongs to: `books` on its catalog stub, which the compiler derives from the
 * entry's `source_ids`, else its one `source` (`EntryStub::member_books` in the schema). Book
 * placement in `books.json` plays no part (#394). A topic page has no source and is in no book.
 */
export function memberBooks(stub: MemberStub): string[] {
  if (!stub.source) return [];
  return stub.books && stub.books.length > 0 ? stub.books : [stub.source];
}

/**
 * Same-name groups the compiled library keeps in several books of one product line, whose latest
 * printings have distinct dates (#619, #637). They tie on relevance and on product line, so only
 * the printing recency orders them. `sameText` keeps groups whose entries carry identical text
 * (the printings of one rule); `kind` narrows to one kind. A group is kept only when its newest
 * printing is neither the one the id order puts first nor the one the book title puts first, so
 * neither older order could pass for the new one. The library repeats such titles across corpus
 * versions, so the groups come from the catalog and not from a literal name. `stubs` run newest
 * first; groups are sorted by the id of their newest entry.
 */
export function latestPrintingGroups(
  corpus: { catalog: { sources: any[]; entries: any[] }; entries: Map<string, any> },
  thirdParty: Set<string>,
  options: { kind?: string; sameText?: boolean } = {},
) {
  const { kind, sameText = true } = options;
  const sources = new Map<string, any>(corpus.catalog.sources.map((source: any) => [source.id, source]));
  const dateOf = (stub: any): string | null => {
    const dates = memberBooks(stub).map((book) => sources.get(book)?.publication_date).filter((date) => !!date);
    return dates.length ? dates.sort().at(-1) : null;
  };
  const line = (stub: any) => {
    const book = sources.get(stub.source);
    return JSON.stringify([book?.category, !!book?.third_party, book?.series_kind]);
  };
  const text = (stub: any) => {
    if (!sameText) return "";
    const entry = corpus.entries.get(stub.id)!;
    return JSON.stringify([entry.body, entry.fields, entry.tags]);
  };
  const bookTitle = (stub: any) => (sources.get(stub.source)?.title ?? "").toLowerCase();
  const groups = new Map<string, any[]>();
  for (const stub of corpus.catalog.entries) {
    if (kind && stub.kind !== kind) continue;
    const key = JSON.stringify([stub.kind, stub.title.trim().replace(/\s+/g, " ").toLowerCase(), text(stub)]);
    groups.set(key, [...(groups.get(key) ?? []), stub]);
  }
  return [...groups.values()]
    .filter((stubs) => stubs.length > 1)
    .filter((stubs) => new Set(stubs.map(line)).size === 1)
    .filter((stubs) => stubs.every((stub) => memberBooks(stub).every((book) => !thirdParty.has(book))))
    .filter((stubs) => stubs.every((stub) => dateOf(stub) !== null) && new Set(stubs.map(dateOf)).size === stubs.length)
    .map((stubs) => {
      const ordered = [...stubs].sort((a, b) => dateOf(b)!.localeCompare(dateOf(a)!));
      const byId = [...stubs].sort((a, b) => (a.id < b.id ? -1 : 1))[0];
      const byBook = [...stubs].sort((a, b) => bookTitle(a).localeCompare(bookTitle(b)))[0];
      return { stubs: ordered, newest: ordered[0], byId, byBook };
    })
    .filter((group) => group.newest.id !== group.byId.id)
    .sort((a, b) => (a.newest.id < b.newest.id ? -1 : 1));
}

/** The first group of [`latestPrintingGroups`]. */
export function latestPrintingGroup(
  corpus: Parameters<typeof latestPrintingGroups>[0],
  thirdParty: Set<string>,
) {
  return latestPrintingGroups(corpus, thirdParty)[0];
}

/**
 * What the entry page of an entry says while every book it belongs to is off (`off_sentence` in
 * `views/entry.rs`), and the link to its first book on Manage books (#917).
 */
export function offNotice(id: string): { text: string; href: string } {
  const { catalog } = loadCorpus();
  const [first, ...others] = memberBooks(catalog.entries.find((stub: any) => stub.id === id)!);
  const title: string = catalog.sources.find((source: any) => source.id === first)!.title;
  const text = others.length === 0
    ? `This entry's book, ${title}, is turned off.`
    : `This entry's books, ${title} and ${others.length} ${others.length === 1 ? "other" : "others"}, are turned off.`;
  // The app also escapes the marks that `encodeURIComponent` keeps.
  const q = encodeURIComponent(title).replace(/[!'()*]/g, (c) => `%${c.charCodeAt(0).toString(16).toUpperCase()}`);
  return { text, href: `#/books/manage?q=${q}` };
}

/** True when the entry belongs to `book`, active or not. */
export function isMember(stub: MemberStub, book: string): boolean {
  return memberBooks(stub).includes(book);
}

/**
 * True when the reader still sees the entry with the `off` books turned off: any member book is on,
 * or, for a topic page, the book of any listed topic (`BookMembership::is_visible`).
 */
export function visibleWithout(stub: MemberStub, off: Iterable<string>): boolean {
  const disabled = new Set(off);
  return [...memberBooks(stub), ...(stub.listed_books ?? [])].some((book) => !disabled.has(book));
}

let cachedPlacements: Map<string, string> | undefined;
/**
 * The first book in `books.json` order that places each entry in any chapter. This is where the
 * reading footer and steps reach an entry, so a test that opens an entry through its book asks it.
 * It says nothing about which books the entry belongs to or whether the reader sees it: that is
 * `memberBooks`.
 */
export function bookPlacements(): Map<string, string> {
  if (!cachedPlacements) {
    const placements = new Map<string, string>();
    for (const book of bookTrees()) {
      for (const id of bookEntryOrder(book)) if (!placements.has(id)) placements.set(id, book.source);
    }
    cachedPlacements = placements;
  }
  return cachedPlacements;
}

/** The first book in book order that places an entry, as `bookPlacements` decides it. */
export function firstBookPlacement(entryId: string): BookTree | undefined {
  const source = bookPlacements().get(entryId);
  return bookTrees().find((book) => book.source === source);
}

/** Entries of a book in reading order: a node's own entry, then its children. Every chapter counts. */
export function bookEntryOrder(book: BookTree): string[] {
  const order: string[] = [];
  const walk = (nodes: TocNode[]) => {
    for (const node of nodes) {
      if (node.entry) order.push(node.entry);
      walk(node.children ?? []);
    }
  };
  walk(book.chapters);
  return order;
}

const tocId = (path: number[]) => `toc-${path.map((index) => index + 1).join("-")}`;

/** Opens an entry from its book: through its chapter, or from the open list of its kind. */
export async function openBookEntry(
  page: Page,
  book: BookTree,
  entryId: string,
  { keys = false }: { keys?: boolean } = {},
) {
  const path = pathToEntry(book.chapters, entryId);
  if (!path) throw new Error(`${book.title} does not place ${entryId}.`);
  const activate = (locator: import("@playwright/test").Locator) =>
    keys ? locator.press("Enter") : locator.click();
  await openBookContents(page, book.title);
  // This is the navigation a reader takes, so the test never invents an entry URL.
  if (hasChapterList(book)) {
    const chapter = listedChapters(book).find((row) => pathStartsWith(path, row.path));
    if (!chapter) throw new Error(`${book.title} has no listed chapter for ${entryId}.`);
    await activate(page.locator(`a#${tocId(chapter.path)}`));
    await expect(page.getByTestId("chapter-title")).toBeVisible();
  } else {
    await expect(page.locator(".book-rows a").first()).toBeVisible();
    const kind = loadCorpus().entries.get(entryId)!.kind;
    const part = bookStrip(page).locator(`a[href*="kind=${kind}"]`);
    if (await part.count()) await activate(part);
  }
  // The Reader frame moves focus to <main> on the animation frame after a Book, BookChapter or
  // Entry route change, and that frame can run after the new content is visible. A key sent
  // between Playwright's focus() on a control and that frame lands on <main>, and the control
  // never sees it (#121). Focus on <main> proves nothing here: a mouse-down on a link can leave
  // the persistent <main> focused before the frame runs. So wait for the destination to render,
  // then for the pending frame to drain.
  await afterRouteFrame(page);
  const link = page.locator(`main a[href^="#/entry/${entryId}"]`).first();
  await expect(link).toBeVisible();
  await activate(link);
  // The placeholder shows the stub title in an <h1> without this test id; only the loaded view has it.
  await expect(page.getByTestId("entry-title")).toBeVisible();
  await afterRouteFrame(page);
}

/** True when `path` starts with `prefix`. */
export function pathStartsWith(path: number[], prefix: number[]): boolean {
  return prefix.length <= path.length && prefix.every((part, index) => path[index] === part);
}

/**
 * Replaces the stored recent history and stars with the given entries, then opens Home on a
 * fresh load. Writes straight to IndexedDB so a test need not browse to fill the lists. Home
 * shows the stars, and the empty Search page the recent history.
 */
export async function seedHome(
  page: Page,
  {
    recents = [],
    stars = [],
    continuePoints = [],
  }: {
    recents?: { id: string; title: string }[];
    stars?: { id: string; title: string; kind: string }[];
    continuePoints?: { source: string; entry_id: string; read_at: number; place?: object }[];
  },
) {
  // Stage on Legal, not Settings: Settings has its own storage and service worker reads in flight
  // for a moment after it renders, and a reload that stops the page under them is reported by
  // WebKit as the page error "Context is stopped". Legal reads nothing after it renders.
  await page.goto("#/legal");
  await page.locator(".legal-text").first().waitFor({ state: "visible", timeout: 90_000 });
  await page.evaluate(
    ({ recents, stars, continuePoints }) =>
      new Promise<void>((resolve, reject) => {
        const open = indexedDB.open("cast-iron");
        open.onerror = () => reject(open.error);
        open.onsuccess = () => {
          const db = open.result;
          const tx = db.transaction(["bookmarks", "meta"], "readwrite");
          tx.objectStore("bookmarks").clear();
          stars.forEach((s, i) =>
            tx.objectStore("bookmarks").put({
              entry_id: s.id, title_snapshot: s.title, kind: s.kind, added_at: 100 + i, collection_ids: [],
            }));
          tx.objectStore("meta").put(recents.map((r) => ({ id: r.id, title: r.title })), "recent");
          tx.objectStore("meta").put(continuePoints, "continue_points");
          tx.oncomplete = () => { db.close(); resolve(); };
          tx.onerror = () => reject(tx.error);
        };
      }),
    { recents, stars, continuePoints },
  );
  await page.reload();
  await page.locator(".legal-text").first().waitFor({ state: "visible", timeout: 90_000 });
  await page.goto("#/");
  await waitReady(page);
  await homeCategories(page).first().waitFor({ state: "visible", timeout: 90_000 });
  // Home warms the search index after it renders. A caller that leaves or reloads while that
  // Cache read is in flight is the WebKit page error "Context is stopped" (#121, #273).
  await waitHomeIdle(page);
}

/** A legacy id and the canonical entry it now resolves to, from the compiled alias map. */
export function aliasOf(old: string): { old: string; target: string } {
  const version = distManifest().content_version;
  const raw = JSON.parse(fs.readFileSync(path.join(GENERATED, version, "aliases.json"), "utf8"));
  const row = raw.entries.find((entry: any) => entry.old === old);
  if (!row) throw new Error(`The compiled library has no alias for ${old}`);
  return { old: row.old, target: row.target };
}

/** How many recently viewed entries are in storage right now, read straight from IndexedDB. */
export function storedRecentCount(page: Page): Promise<number> {  return page.evaluate(
    () =>
      new Promise<number>((resolve, reject) => {
        const open = indexedDB.open("cast-iron");
        open.onerror = () => reject(open.error);
        open.onsuccess = () => {
          const db = open.result;
          const get = db.transaction("meta").objectStore("meta").get("recent");
          get.onsuccess = () => { db.close(); resolve(Array.isArray(get.result) ? get.result.length : 0); };
          get.onerror = () => { db.close(); reject(get.error); };
        };
      }),
  );
}

/**
 * Waits until Home has finished warming the search index. The read of `search.bin` runs for about
 * a second after Home renders; a reload that stops the page under it is reported by WebKit as the
 * page error "Context is stopped".
 */
export async function waitHomeIdle(page: Page) {
  await page.locator(".home-page[data-index-ready=true]").waitFor({ state: "attached", timeout: 90_000 });
}

/**
 * How many feats each feat leads to, directly or not, from the compiled relations: the number
 * the chain marker states. Only feats that lead to more than `moreThan` are returned. Pass
 * `eligible` to keep only the edges between entries that the current book selection shows: the
 * page filters the relation graph the same way.
 */
export function featLeadsTo(moreThan = 5, eligible?: Set<string>): Map<string, number> {
  const dir = path.join(GENERATED, loadCorpus().version);
  const index = JSON.parse(fs.readFileSync(path.join(dir, "relations.json"), "utf8"));
  const leads = new Map<string, string[]>();
  for (const [source, kind, target] of index.edges as [string, string, string][]) {
    if (kind !== "prerequisite") continue;
    if (eligible && (!eligible.has(source) || !eligible.has(target))) continue;
    leads.set(target, [...(leads.get(target) ?? []), source]);
  }
  const out = new Map<string, number>();
  for (const start of leads.keys()) {
    const seen = new Set([start]);
    const stack = [start];
    while (stack.length) {
      for (const next of leads.get(stack.pop()!) ?? []) {
        if (!seen.has(next)) {
          seen.add(next);
          stack.push(next);
        }
      }
    }
    if (seen.size - 1 > moreThan) out.set(start, seen.size - 1);
  }
  return out;
}

/**
 * Left edges and line lengths for the desktop column alignment checks (#406). One measure for
 * every spec: `content` is the main column's width without its padding, `footer` holds each
 * footer paragraph, and `measure` is 44rem in pixels at the document's root font size. It waits
 * for the header, the page heading (or `titleSelector`) and the footer before reading.
 */
export async function columnEdges(page: Page, titleSelector = "main h1") {
  await page.locator("header.app-header .brand").waitFor();
  await page.locator(titleSelector).first().waitFor();
  await page.locator("footer.app-footer p").first().waitFor();
  return page.evaluate((title) => {
    const left = (el: Element) => el.getBoundingClientRect().left;
    const main = document.querySelector("main")!;
    const style = getComputedStyle(main);
    const rem = parseFloat(getComputedStyle(document.documentElement).fontSize);
    return {
      brand: left(document.querySelector("header.app-header .brand")!),
      title: left(document.querySelector(title)!),
      content: main.getBoundingClientRect().width - parseFloat(style.paddingLeft) - parseFloat(style.paddingRight),
      footer: [...document.querySelectorAll("footer.app-footer p")].map((p) => ({
        left: left(p),
        width: p.getBoundingClientRect().width,
      })),
      measure: 44 * rem,
    };
  }, titleSelector);
}
