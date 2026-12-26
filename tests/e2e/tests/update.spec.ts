import { test, expect, corpusLabel, distManifest, loadCorpus } from "./fixtures";
import {
  activeLibrary,
  buildNewerManifest,
  buildUpdatedLibrary,
  cacheContents,
  contentCaches,
  corpusEntry,
  deleteMeta,
  findLibraryFile,
  firstBookPlacement,
  installLibrary,
  openBookGroups,
  storedMeta,
  waitControlled,
  waitHomeIdle,
  waitReady,
  writeMeta,
} from "./helpers";

const v1 = distManifest().content_version;
const corpus = loadCorpus();
const entry = corpusEntry("spell", "Fireball");
const placedIn = firstBookPlacement(entry.id)?.source;

/** A publication the reader shows, other than the one that owns the starred entry. */
const otherSource = corpus.catalog.sources.find((source) =>
  source.entry_count > 0 && source.id !== placedIn);

test("Content update keeps user records", async ({ page, context, server }) => {
  // The canonical library is about 220 MB decoded (45 MB stored); building the replacement copy and
  // verifying it take longer than the default test budget on a local disk.
  test.setTimeout(300_000);
  expect(otherSource, "a second publication in the compiled library").toBeTruthy();
  const marker = "UPDATED-LIBRARY-MARKER";
  const next = buildUpdatedLibrary(marker);
  try {
    expect(next.version).not.toBe(v1);
    await installLibrary(page);
    await waitControlled(page);

    // User records under v1: a star and a disabled publication.
    await page.goto(`#/entry/${entry.id}`);
    await page.locator(".bookmark-toggle").click();
    await expect(page.locator(".bookmark-toggle")).toHaveAttribute("aria-pressed", "true");
    await page.goto("#/books/manage");
    await openBookGroups(page);
    await page.getByRole("checkbox", { name: `Active ${otherSource!.title}`, exact: true }).uncheck();
    await expect(page.getByRole("checkbox", { name: `Active ${otherSource!.title}`, exact: true })).toBeEnabled();

    // No update yet: the check says so.
    await page.goto("#/settings/about");
    await page.getByRole("button", { name: "Check now", exact: true }).click();
    await expect(page.getByTestId("update-status")).toHaveText("Up to date today");

    // A second page opened under v1. It stays on the old library while a replacement downloads;
    // opening it first keeps the check independent of page-load time on a warm local server.
    const reader = await context.newPage();
    await reader.goto(`#/entry/${entry.id}`);
    await expect(reader.getByRole("heading", { level: 1, name: entry.title })).toBeVisible();
    await reader.goto("#/legal");
    await expect(reader.locator("#community-use + .legal-text")).not.toContainText(marker);
    expect((await activeLibrary(reader)).content_version).toBe(v1);

    // The server now offers v2. One of its files is slow, so the update is in flight while the
    // open second page is checked below.
    const slowFile = next.manifest.files.find((file) =>
      file.path.includes("/entries/") && /\.json(\.gz)?$/.test(file.path))!;
    const slow = slowFile.path;
    await server.overlay(next.dir);
    // Keep v2 visibly in flight long enough that every page agrees on v1. The server sends the
    // stored file in 16 KB chunks, `ms` apart. A stored shard is gzip since schema 8, a fifth of
    // its decoded size, so the delay is sized from the file to hold the download for about 40 s.
    const chunks = Math.ceil(slowFile.bytes / 16384);
    await server.hook(`content/${slow}`, "slow", { ms: Math.ceil(40_000 / chunks) });
    await page.getByRole("button", { name: "Check now", exact: true }).click();
    // The update row says each thing once (#584): one size and one button.
    const offer = page.getByTestId("library-update");
    await expect(offer.getByRole("button", { name: "Download library update" })).toHaveCount(1);
    const text = (await offer.innerText()).replace(/\s+/g, " ");
    expect(text.match(/\d+(\.\d+)? [MG]B/g) ?? [], "the size appears once").toHaveLength(1);
    await page.getByRole("button", { name: "Download library update" }).click();
    await expect(page.getByTestId("install-status")).toContainText(/Downloading/);

    // While v2 downloads, the open page still reads v1 and shows the old legal text.
    expect((await activeLibrary(reader)).content_version).toBe(v1);
    await expect(reader.locator("#community-use + .legal-text")).not.toContainText(marker);
    await expect.poll(async () => contentCaches(await cacheContents(page)).sort()).toEqual([`cast-iron-content-${v1}`, `cast-iron-content-${next.version}`].sort());
    // A page opened now, with v2 still downloading, must also start on v1 (AGENTS.md rule 7:
    // a partly installed library never becomes active). The slow file keeps v2 in flight, and
    // the active pointer read on the fresh page is itself the proof: it would name v2 only
    // after activation. Do not add a later cache check here; activation may legitimately
    // finish while this page is being checked.
    const fresh = await context.newPage();
    await fresh.goto(`#/entry/${entry.id}`);
    await expect(fresh.getByRole("heading", { level: 1, name: entry.title })).toBeVisible();
    expect((await activeLibrary(fresh)).content_version).toBe(v1);
    await fresh.goto("#/legal");
    await expect(fresh.locator("#community-use + .legal-text")).not.toContainText(marker);
    await fresh.close();
    await reader.close();

    // Activation: the new version is active, the old cache is gone, the records are intact.
    // Wait for activation itself, then read the label.
    await expect
      .poll(async () => (await activeLibrary(page))?.content_version, { timeout: 120_000 })
      .toBe(next.version);
    await expect(page.getByTestId("library-version")).toHaveAttribute("data-build", next.manifest.content_version, { timeout: 120_000 });
    // The install panel's status line is gone with the old Reader; focus is on main, not the body.
    await expect.poll(() => page.evaluate(() => document.activeElement?.id)).toBe("main");
    // The new Reader says that the update is done, until the reader leaves Settings (#972).
    const updated = page.locator("header.app-header").getByRole("button", { name: "Library updated. Open Settings" });
    await expect(updated).toBeVisible();
    await expect(page.getByTestId("update-status")).toHaveText("Library updated");
    await expect.poll(async () => contentCaches(await cacheContents(page))).toEqual([`cast-iron-content-${next.version}`]);
    const cached = new Set((await cacheContents(page))[`cast-iron-content-${next.version}`]);
    expect(next.manifest.files.every((f) => cached.has(`content/${f.path}`))).toBe(true);

    await page.goto("#/legal");
    await expect(page.locator("#community-use + .legal-text")).toContainText(marker);
    await expect(updated).toHaveCount(0);
    await page.goto("#/bookmarks");
    await expect(page.locator(".home-bookmarks")).toContainText(entry.title);
    await expect(page.locator(".home-bookmarks")).not.toContainText("not in this library");
    await page.goto("#/books/manage");
    await openBookGroups(page);
    await expect(page.getByRole("checkbox", { name: `Active ${otherSource!.title}`, exact: true })).not.toBeChecked();
    await page.goto(`#/entry/${entry.id}`);
    await expect(page.locator(".bookmark-toggle")).toHaveAttribute("aria-pressed", "true");
  } finally {
    next.cleanup();
  }
});

test("The daily check surfaces a newer library, and Settings shows it first", async ({ page, server }) => {
  const next = buildNewerManifest();
  try {
    await installLibrary(page);
    await waitControlled(page);
    // Forget the check the installation made, so the next start asks again at once.
    await deleteMeta(page, "update_check");
    await server.overlay(next.dir);
    await waitHomeIdle(page);
    await page.reload();
    await waitReady(page);

    // The start check finds the newer manifest, and the header says so without a tap.
    const action = page
      .locator("header.app-header")
      .getByRole("button", { name: "Library update ready. Open Settings" });
    await expect(action).toBeVisible();
    await action.click();

    // The first box of Settings, focused, with the update and its button.
    await expect(page.locator("#set-updates")).toBeFocused();
    await expect(page.locator("main section").first()).toHaveAttribute("id", "set-updates");
    const row = page.getByTestId("library-update");
    await expect(row).toContainText(`${next.manifest.corpus_tag ?? next.version} is ready.`);
    await expect(row.getByRole("button", { name: "Download library update", exact: true })).toBeEnabled();

    // A check only reads the manifest: the active library and its cache are untouched.
    expect((await activeLibrary(page)).content_version).toBe(v1);
    expect(contentCaches(await cacheContents(page))).toEqual([`cast-iron-content-${v1}`]);
  } finally {
    next.cleanup();
  }
});

test("With the automatic check off, no manifest request happens at start", async ({ page, server }) => {
  await installLibrary(page);
  await waitControlled(page);
  await page.goto("#/settings/about");
  const toggle = page.getByRole("checkbox", { name: "Check for new rules daily" });
  await expect(toggle).toBeChecked();
  await toggle.uncheck();
  await expect.poll(() => storedMeta(page, "auto_update_check")).toBe(false);

  // An enabled app would ask again as soon as the last check is forgotten.
  await deleteMeta(page, "update_check");
  await server.clearLog();
  await page.reload();
  await waitReady(page);
  // The switch renders from the stored value that the start path read before it would check.
  await expect(page.getByRole("checkbox", { name: "Check for new rules daily" })).not.toBeChecked();
  await expect.poll(() => storedMeta(page, "update_check")).toBeNull();
  expect((await server.requests()).filter((p) => p === "content/manifest.json")).toEqual([]);
});

test("The first start of another app build checks for a library update at once", async ({ page, server }) => {
  const next = buildNewerManifest();
  try {
    await installLibrary(page);
    await waitControlled(page);
    // The old app has just asked and found nothing, so the daily rule alone would wait.
    await expect.poll(() => storedMeta(page, "update_check")).not.toBeNull();
    await server.overlay(next.dir);
    await server.shellVersion("another-build");
    await page.goto("#/settings/about");
    await page.evaluate(async () => (await navigator.serviceWorker.ready).update());
    const reload = page.getByRole("button", { name: "Reload app", exact: true });
    await expect(reload).toBeEnabled();
    await server.clearLog();
    await reload.click();
    await waitReady(page);

    const offer = page.locator("header.app-header").getByRole("button", { name: "Library update ready. Open Settings" });
    await expect(offer).toBeVisible();
    const asked = async () => (await server.requests()).filter((p) => p === "content/manifest.json").length;
    expect(await asked()).toBe(1);
    // Once for each build: the next start waits again.
    await page.reload();
    await waitReady(page);
    await expect(offer).toBeVisible();
    await expect(page.getByTestId("shell-version")).toHaveAttribute("data-build", "another-build");
    expect(await asked()).toBe(1);
  } finally {
    next.cleanup();
  }
});

test("A stored newer library mounts no installer until the reader asks", async ({ page, server }) => {
  await installLibrary(page);
  await waitControlled(page);
  const library = await activeLibrary(page);
  // A record from an earlier session: it knows the version and size, but holds no manifest.
  await writeMeta(page, "auto_update_check", false);
  await writeMeta(page, "update_check", {
    last_checked: Date.now(),
    known_version: "v0000000000000000",
    known_bytes: library.total_bytes,
  });
  await server.clearLog();
  await waitHomeIdle(page);
  await page.reload();
  await waitReady(page);

  // Opening Settings must not fetch the manifest just because a record names a newer library.
  await page.goto("#/settings/about");
  const row = page.getByTestId("library-update");
  await expect(row).toContainText("v0000000000000000 is ready.");
  await expect(row).toContainText("Check now to download it.");
  await expect(row.getByRole("button")).toHaveCount(0);
  await expect(page.getByRole("button", { name: "Check now", exact: true })).toHaveCount(1);
  await expect
    .poll(async () => (await server.requests()).filter((p) => p === "content/manifest.json"))
    .toEqual([]);
  // The stored record is untouched: no check ran and wrote a new one.
  await expect
    .poll(async () => (await storedMeta(page, "update_check"))?.known_version)
    .toBe("v0000000000000000");
});

test("Offline, the automatic check asks for nothing and Settings still works", async ({ openProfile, server }) => {
  let context = await openProfile();
  let page = await context.newPage();
  await installLibrary(page);
  await waitControlled(page);
  // The install session made its check, so the offline session has a time to show.
  await expect.poll(() => storedMeta(page, "update_check")).not.toBeNull();
  await context.close();

  // A new session with no network from its first navigation.
  await server.clearLog();
  context = await openProfile({ offline: true });
  page = await context.newPage();
  // Offline hides the request from the server, so record every attempt on the page as well.
  await page.addInitScript(() => {
    const original = window.fetch.bind(window);
    (window as any).__fetches = [];
    window.fetch = (input: RequestInfo | URL, init?: RequestInit) => {
      const url = typeof input === "string" ? input : input instanceof URL ? input.href : input.url;
      (window as any).__fetches.push(url);
      return original(input, init);
    };
  });
  await page.goto("./");
  await waitReady(page);
  await expect(page.locator("#home-title")).toBeVisible();
  await page.goto("#/settings/about");
  await expect(page.getByRole("heading", { name: "About Cast Iron", exact: true })).toBeVisible();
  await expect(page.getByTestId("update-status")).toHaveText(/^Offline\. Checked /);
  await expect
    .poll(() =>
      page.evaluate(() =>
        ((window as any).__fetches as string[]).filter((url) => url.includes("content/manifest.json")),
      ),
    )
    .toEqual([]);
  expect((await server.requests()).filter((p) => p === "content/manifest.json")).toEqual([]);
});

test("A theme and a row density chosen in one tab show in another open tab (#986)", async ({ page, context }) => {
  await installLibrary(page);
  await waitControlled(page);
  await page.goto("#/settings");
  const other = await context.newPage();
  await other.goto("#/settings");
  await expect(other.getByRole("radio", { name: "System", exact: true })).toBeChecked();
  await expect(other.getByRole("radio", { name: "Expanded", exact: true })).toBeChecked();

  await page.getByRole("radio", { name: "Dark", exact: true }).check();
  await page.getByRole("radio", { name: "Compact", exact: true }).check();
  await expect(other.locator("html")).toHaveAttribute("data-theme", "dark");
  await expect(other.getByRole("radio", { name: "Dark", exact: true })).toBeChecked();
  await expect(other.getByRole("radio", { name: "Compact", exact: true })).toBeChecked();

  // And back: the system theme takes the attribute away.
  await other.getByRole("radio", { name: "System", exact: true }).check();
  await expect(page.locator("html")).not.toHaveAttribute("data-theme", /.*/);
  await expect(page.getByRole("radio", { name: "System", exact: true })).toBeChecked();
});

test("A library update cut off by a reload shows as paused, waits for Resume, and completes from the cache", async ({ page, context, server, guard }) => {
  test.setTimeout(300_000);
  // The cut file is aborted on purpose.
  guard.allow(/Failed to load resource|net::ERR|NetworkError|Load failed/);
  const marker = "PAUSED-LIBRARY-MARKER";
  const next = buildUpdatedLibrary(marker);
  try {
    await installLibrary(page);
    await waitControlled(page);
    await server.overlay(next.dir);
    // One early file never arrives, so the download stops after the others that were in flight.
    const cut = next.manifest.files[3].path;
    await server.hook(`content/${cut}`, "abort");
    await page.goto("#/settings/about");
    await page.getByRole("button", { name: "Check now", exact: true }).click();
    await page.getByRole("button", { name: "Download library update" }).click();
    await expect(page.getByTestId("library-update").locator(".error")).toBeVisible({ timeout: 60_000 });

    // The reader closes the app: the page forgets, the cache and the marker stay.
    const total = next.manifest.files.length;
    const cacheName = `cast-iron-content-${next.version}`;
    const cached = ((await cacheContents(page))[cacheName] ?? []).length;
    expect(cached).toBeGreaterThan(0);
    expect(cached).toBeLessThan(total);
    expect((await storedMeta(page, "pending_install")).content_version).toBe(next.version);
    await server.unhook(`content/${cut}`);
    await server.clearLog();
    await page.reload();
    await waitReady(page);

    // The header and Settings say paused, with the count of files in the cache.
    const action = page
      .locator("header.app-header")
      .getByRole("button", { name: "Library update paused. Open Settings" });
    await expect(action).toBeVisible();
    await expect(action).toContainText("Update paused");
    await action.click();
    await expect(page.locator("#set-updates")).toBeFocused();
    const row = page.getByTestId("library-update");
    await expect(row.getByTestId("update-paused")).toHaveText(`Update paused · ${cached} of ${total} files`);
    await expect(row.getByRole("button", { name: "Resume", exact: true })).toBeEnabled();

    // Rule 1: nothing is fetched until Resume. Offline, Resume gives its reason and stays off.
    await context.setOffline(true);
    await expect(row.getByRole("button", { name: "Resume", exact: true })).toBeDisabled();
    await expect(row).toContainText("Connect to resume.");
    await expect(row).not.toContainText("Connect to download.");
    await context.setOffline(false);
    await expect(row.getByRole("button", { name: "Resume", exact: true })).toBeEnabled();
    expect((await server.requests()).filter((p) => p.startsWith("content/"))).toEqual([]);

    // Resume continues from the cache: it fetches only the files that are missing.
    await row.getByRole("button", { name: "Resume", exact: true }).click();
    await expect
      .poll(async () => (await activeLibrary(page))?.content_version, { timeout: 120_000 })
      .toBe(next.version);
    await page.goto("#/settings/about");
    await expect(page.getByTestId("library-version")).toHaveAttribute("data-build", next.manifest.content_version, { timeout: 120_000 });
    const fetched = (await server.requests()).filter((p) => p.startsWith(`content/${next.version}/`));
    expect(fetched).toHaveLength(total - cached);
    expect(await storedMeta(page, "pending_install")).toBeNull();
    await expect.poll(async () => contentCaches(await cacheContents(page))).toEqual([cacheName]);
  } finally {
    next.cleanup();
  }
});

test("A paused update with a missing cache counts nothing, and a stale one is dropped", async ({ page, server }) => {
  const other = buildNewerManifest();
  try {
    await installLibrary(page);
    await waitControlled(page);
    const known = "v1111111111111111";
    // The marker names a version whose cache is gone.
    await writeMeta(page, "auto_update_check", false);
    await writeMeta(page, "pending_install", { content_version: known, started_at: Date.now(), files_total: 12 });
    await writeMeta(page, "update_check", { last_checked: Date.now(), known_version: known, known_bytes: 5000 });
    await waitHomeIdle(page);
    await server.clearLog();
    await page.reload();
    await waitReady(page);
    await page.goto("#/settings/about");
    const row = page.getByTestId("library-update");
    await expect(row.getByTestId("update-paused")).toHaveText("Update paused · 0 of 12 files");

    // Resume reads the manifest. It names another version, so the marker is stale: the paused
    // update goes, the newest is offered, and nothing downloads.
    await server.overlay(other.dir);
    await row.getByRole("button", { name: "Resume", exact: true }).click();
    await expect(row.getByRole("button", { name: "Download library update" })).toBeVisible();
    await expect(row.getByTestId("update-paused")).toHaveCount(0);
    await expect(row).toContainText(other.manifest.corpus_tag ?? other.version);
    expect(await storedMeta(page, "pending_install")).toBeNull();
    expect((await server.requests()).filter((p) => p.startsWith(`content/${other.version}/`))).toEqual([]);

    // A marker that the last check already contradicts is dropped at start, with its partial cache.
    const stale = "v2222222222222222";
    await page.evaluate(async (name) => {
      const cache = await caches.open(name);
      await cache.put("content/x/file.json", new Response("{}"));
    }, `cast-iron-content-${stale}`);
    await writeMeta(page, "pending_install", { content_version: stale, started_at: Date.now(), files_total: 12 });
    await writeMeta(page, "update_check", { last_checked: Date.now(), known_version: other.version, known_bytes: 5000 });
    await page.reload();
    await waitReady(page);
    await expect.poll(() => storedMeta(page, "pending_install")).toBeNull();
    await expect.poll(async () => contentCaches(await cacheContents(page)).includes(`cast-iron-content-${stale}`)).toBe(false);
    await page.goto("#/settings/about");
    // The record names a version only, so the row shows it and asks for a check first.
    await expect(page.getByTestId("library-update")).toContainText(other.version);
    await expect(page.getByTestId("update-paused")).toHaveCount(0);
  } finally {
    other.cleanup();
  }
});

/** Overwrites or deletes stored files of the installed library, as a failing disk would. */
async function damage(page: import("@playwright/test").Page, overwritten: string[], deleted: string[]) {
  await page.evaluate(async ({ name, overwritten, deleted }) => {
    const cache = await caches.open(name);
    for (const file of overwritten) await cache.put(`content/${file}`, new Response("damaged"));
    for (const file of deleted) await cache.delete(`content/${file}`);
  }, { name: `cast-iron-content-${v1}`, overwritten, deleted });
}

test("Verify library names the damaged files, and Repair library downloads only those (#972)", async ({ page, context, server }) => {
  test.setTimeout(300_000);
  const legal = findLibraryFile(distManifest(), "legal.json").path;
  const shard = distManifest().files.find((file) => /\/entries\/spell-\d+\.json/.test(file.path))!.path;
  await installLibrary(page);
  await waitControlled(page);
  await damage(page, [legal], [shard]);
  await page.goto("#/settings/about");
  const section = page.locator("section[aria-labelledby=about-library]");
  const status = page.getByTestId("verify-status");
  const repair = section.getByRole("button", { name: "Repair library", exact: true });
  await page.getByRole("button", { name: "Verify library", exact: true }).click();
  await expect(status).toContainText("2 files are damaged. Some pages may not open.", { timeout: 120_000 });
  // The paths are for a bug report only.
  await expect(status).not.toContainText(legal);
  await expect(section.locator("details.recovery-details")).toContainText(legal);
  await expect(section.locator("details.recovery-details")).toContainText(`${shard} is missing`);

  await context.setOffline(true);
  await expect(repair).toBeDisabled();
  await expect(section).toContainText("Connect to repair the library.");
  await context.setOffline(false);
  await expect(repair).toBeEnabled();

  await server.clearLog();
  await repair.click();
  await expect(status).toContainText("Library repaired. 2 files were downloaded again and verified.");
  await expect(page.getByRole("button", { name: "Verify library", exact: true })).toBeFocused();
  await expect(repair).toHaveCount(0);
  const fetched = (await server.requests()).filter((p) => p.startsWith("content/"));
  expect(fetched.sort()).toEqual(["content/manifest.json", `content/${legal}`, `content/${shard}`].sort());
  expect((await activeLibrary(page)).content_version).toBe(v1);
  await page.getByRole("button", { name: "Verify library", exact: true }).click();
  await expect(status).toContainText("Library verified.", { timeout: 120_000 });
});

test("A repair offers the update when the server already has a newer library (#972)", async ({ page, server }) => {
  test.setTimeout(300_000);
  const next = buildNewerManifest();
  try {
    const legal = findLibraryFile(distManifest(), "legal.json").path;
    await installLibrary(page);
    await waitControlled(page);
    await damage(page, [legal], []);
    await server.overlay(next.dir);
    await page.goto("#/settings/about");
    await page.getByRole("button", { name: "Verify library", exact: true }).click();
    const status = page.getByTestId("verify-status");
    await expect(status).toContainText("1 file is damaged", { timeout: 120_000 });
    await server.clearLog();
    await page.getByRole("button", { name: "Repair library", exact: true }).click();
    await expect(status).toContainText("The server has a newer library now");
    await expect(page.getByRole("button", { name: "Repair library", exact: true })).toHaveCount(0);
    await expect(page.getByTestId("library-update").getByRole("button", { name: "Download library update" })).toBeVisible();
    await page.getByRole("button", { name: "Go to the library update", exact: true }).click();
    await expect(page.locator("#set-updates")).toBeFocused();
    // Only the list of files was read, and the installed library is still the active one.
    expect((await server.requests()).filter((p) => p.startsWith("content/"))).toEqual(["content/manifest.json"]);
    expect((await activeLibrary(page)).content_version).toBe(v1);
  } finally {
    next.cleanup();
  }
});
