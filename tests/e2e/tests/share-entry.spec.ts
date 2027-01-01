import { test, expect, distManifest, goOffline, goOnline, type Page, type Stub } from "./fixtures";
import { activeLibrary, cacheContents, contentCaches, findLibraryFile, installLibrary, openSearch, readLibraryFile, storedMeta, waitControlled, waitHomeIdle, waitReady, waitResults, writeMeta } from "./helpers";
import { decodeCatalog } from "../catalog.cjs";

const spell = "#/entry/ref/spell/make-lost";
const wizard = "#/entry/ref/class/wizard";
const bond = wizard + "?a=arcane-bond";
const manifest = distManifest();
const file = (name: string) => "content/" + findLibraryFile(manifest, name).path;
const read = (name: string) => readLibraryFile(findLibraryFile(manifest, name));
const entries: Stub[] = decodeCatalog(read("catalog.bin")).entries;
const shard = (hash: string) => file(entries.find(s => hash === "#/entry/" + s.id)!.shard);

async function uninstalled(page: Page) {
  expect(await activeLibrary(page)).toBeNull();
  expect(await storedMeta(page, "pending_install")).toBeNull();
  expect(contentCaches(await cacheContents(page))).toEqual([]);
}

test("A visitor gets the printed rule, notices and only its shard, then follows a heading", async ({ page, server }) => {
  await page.goto(spell);
  await expect(page.getByTestId("entry-title")).toHaveText("Make Lost");
  await expect(page.locator(".rich")).toContainText("Duration");
  await expect(page.locator(".sources-line")).toContainText("Inner Sea Monster Codex");
  await page.getByText("Legal and attribution", { exact: true }).click();
  await expect(page.locator("#community-use")).toBeVisible();
  const content = async () => (await server.requests()).filter(p => p.startsWith("content/"));
  expect((await content()).sort()).toEqual([
    "content/manifest.json", file("catalog.bin"), file("legal.json"), shard(spell),
  ].sort());
  await uninstalled(page);

  await server.clearLog();
  await page.goto(bond);
  await expect(page.locator("#h-arcane-bond")).toBeInViewport();
  await page.goto(wizard + "?a=gone");
  await expect(page.getByRole("status")).toContainText("linked heading is missing");
  await expect(page.getByTestId("entry-title")).toBeInViewport();
  expect(await content()).toEqual([shard(wizard)]);
});

test("Share sends only the entry and chosen heading, with a manual fallback", async ({ page, baseURL }) => {
  await page.addInitScript(() => {
    Object.defineProperties(navigator, {
      canShare: { value: () => true },
      share: { value: async (payload: ShareData) => {
        (window as any).shared = payload;
        throw new DOMException("Cancelled", "AbortError");
      } },
      clipboard: { value: { writeText: async () => { throw new Error("Denied"); } } },
    });
  });
  await page.goto(bond);
  const trigger = page.getByRole("button", { name: "Share Wizard", exact: true });
  await trigger.click();
  const field = page.getByRole("textbox", { name: "Cast Iron link" });
  await expect(field).toHaveValue(baseURL + bond);
  const picker = page.getByRole("combobox", { name: "Link to" });
  await expect(picker).toHaveValue("arcane-bond");
  await page.getByRole("button", { name: "Share…", exact: true }).click();
  expect(await page.evaluate(() => (window as any).shared)).toEqual({ url: baseURL + bond });
  await expect(page.locator(".entry-sharing [role=status]")).toBeEmpty();
  await picker.selectOption("");
  await expect(field).toHaveValue(baseURL + wizard);
  await page.getByRole("button", { name: "Copy Cast Iron link" }).click();
  await expect(page.getByText("Select the link below and copy it.")).toBeVisible();
  await expect(field).toHaveAttribute("readonly", "");
  await field.press("Escape");
  await expect(trigger).toBeFocused();
});

test("Sharing revised Dodge explains whose books apply and opens the original for a visitor", async ({ page, openProfile, baseURL }) => {
  const dodge = entries.find(s => s.id === "ref/feat/dodge")!;
  expect(dodge.title).toBe("Dodge");
  const hash = "#/entry/" + dodge.id;
  await installLibrary(page);
  // A newly encountered third-party book starts disabled even with the defaults settled.
  const revision = entries.find(s => s.id === "ref/feat/dodge/teitr")!;
  const disabled: string[] = await storedMeta(page, "disabled_books");
  await writeMeta(page, "disabled_books", disabled.filter(id => id !== revision.source));
  await page.reload();
  await waitHomeIdle(page);
  await page.goto(hash);
  await expect(page.locator(".revision-notice")).toContainText("Revised by The Elephant in the Room");
  await expect(page.locator(".entry > .rich")).toContainText("+5 against attacks of opportunity");
  await page.getByRole("button", { name: "Share Dodge", exact: true }).click();
  await expect(page.locator(".entry-sharing")).toContainText(
    "Visitors see the original rule. Readers with the library installed see the version from their own active books.",
  );
  const link = await page.getByRole("textbox", { name: "Cast Iron link" }).inputValue();
  expect(link).toBe(baseURL + hash);

  const visitor = await (await openProfile()).newPage();
  await visitor.goto(link);
  await expect(visitor.locator(".sources-line")).toContainText("Core Rulebook");
  await expect(visitor.locator(".rich")).toContainText("You gain a +1 dodge bonus to your AC.");
  await expect(visitor.locator(".rich")).not.toContainText("+5 against attacks of opportunity");
  await visitor.getByRole("button", { name: "Share Dodge", exact: true }).click();
  await expect(visitor.locator(".entry-sharing")).not.toContainText("Visitors see");
  await uninstalled(visitor);
});

test("Repeated headings name their parents and open the Elves heading in both readers", async ({ page, baseURL }) => {
  const races = entries.find(s => s.title === "Example Races" && s.kind === "rule")!;
  const hash = "#/entry/" + races.id;
  const anchor = "defense-racial-traits-2";
  await page.goto(hash);
  const share = page.getByRole("button", { name: "Share Example Races", exact: true });
  await share.click();
  const picker = page.getByRole("combobox", { name: "Link to" });
  await picker.selectOption({ label: "Dwarves › Defense Racial Traits" });
  await expect(picker).toHaveValue("defense-racial-traits");
  await picker.selectOption({ label: "Elves › Defense Racial Traits" });
  await expect(picker).toHaveValue(anchor);
  const field = page.getByRole("textbox", { name: "Cast Iron link" });
  await expect(field).toHaveValue(baseURL + hash + "?a=" + anchor);
  const link = await field.inputValue();
  const elves = page.locator("#h-" + anchor);
  await page.goto(link);
  await expect(elves).toBeFocused();
  await expect(elves).toBeInViewport();
  await installLibrary(page);
  await page.goto(link);
  await expect(elves).toBeInViewport();
  await expect(page.locator("#h-defense-racial-traits")).not.toBeInViewport();
  await share.click();
  await expect(picker).toHaveValue(anchor);
  await expect(picker.locator("option:checked")).toHaveText("Elves › Defense Racial Traits");
  await expect(field).toHaveValue(link);
});

test("An old address shares its canonical id and an unknown id requests no entry file", async ({ page, server, baseURL }) => {
  const aliases = JSON.parse(read("aliases.json").toString());
  const { old, target } = aliases.entries.find((row: { old: string }) => row.old === "ref/tech-misc/silverdisk");
  await page.goto("#/entry/" + old);
  await expect(page.getByTestId("entry-title")).toHaveText(entries.find(s => s.id === target)!.title);
  await page.locator(".share-entry").click();
  await expect(page.locator(".entry-sharing input")).toHaveValue(baseURL + "#/entry/" + target);
  await server.clearLog();
  await page.goto("#/entry/ref/spell/nonexistent-cast-iron-rule");
  await expect(page.getByRole("heading", { name: "Entry unavailable" })).toBeVisible();
  expect((await server.requests()).filter(p => p.startsWith("content/"))).toEqual([]);
  await uninstalled(page);
});

test("Back to rule returns to the verified heading offline before Download", async ({ page, context, server }) => {
  await page.goto(bond);
  const heading = page.locator("#h-arcane-bond");
  await expect(heading).toBeFocused();
  await page.getByRole("button", { name: "Download for offline use" }).click();
  await expect(page.getByRole("button", { name: "Download", exact: true })).toBeVisible();
  await expect(page.getByRole("main")).toBeFocused();
  await server.clearLog();
  await goOffline(context, server);
  try {
    await page.getByRole("button", { name: "Back to rule" }).press("Enter");
    await expect(heading).toBeFocused();
    await expect(heading).toBeInViewport();
    expect(new URL(page.url()).hash).toBe(bond);
    expect((await server.requests()).filter(p => p.startsWith("content/"))).toEqual([]);
    await uninstalled(page);
  } finally {
    await goOnline(context, server);
  }
});

test("A browser that can verify a rule but cannot install it can return to the heading", async ({ page }) => {
  await page.addInitScript(() => {
    delete (Navigator.prototype as { serviceWorker?: unknown }).serviceWorker;
  });
  await page.goto(bond);
  const heading = page.locator("#h-arcane-bond");
  await expect(heading).toBeFocused();
  await page.getByRole("button", { name: "Download for offline use" }).click();
  await expect(page.getByTestId("install-blocked")).toBeVisible();
  await expect(page.getByRole("button", { name: "Download", exact: true })).toHaveCount(0);
  await page.getByRole("button", { name: "Back to rule" }).click();
  await expect(heading).toBeFocused();
  await expect(heading).toBeInViewport();
  expect(new URL(page.url()).hash).toBe(bond);
  await uninstalled(page);
});

test("A visitor opening setup during another tab’s download waits and opens the installed heading", async ({ page, context, server }) => {
  await page.goto(bond);
  const heading = page.locator("#h-arcane-bond");
  await expect(heading).toBeFocused();
  const other = await context.newPage();
  await other.goto("./");
  const download = other.getByRole("button", { name: "Download", exact: true });
  await expect(download).toBeVisible();
  // Hold the installing tab's file requests after it takes the real install lock and writes the
  // marker. Release them as soon as the visitor sees the waiting screen.
  await other.evaluate(() => {
    const fetch = window.fetch.bind(window);
    const gate = new Promise<void>(resolve => { (window as any).releaseDownload = resolve; });
    window.fetch = async (input, init) => {
      await gate;
      return fetch(input, init);
    };
  });
  await server.clearLog();
  await download.click();
  await expect.poll(() => storedMeta(page, "pending_install")).not.toBeNull();
  await page.bringToFront();
  await page.getByRole("button", { name: "Download for offline use" }).click();
  await expect(page.getByTestId("install-other-tab")).toBeVisible();
  await expect(page.getByRole("main").getByRole("button")).toHaveCount(0);
  expect(await activeLibrary(page)).toBeNull();
  await other.evaluate(() => (window as any).releaseDownload());
  await waitReady(other);
  await waitReady(page);
  await expect(heading).toBeInViewport();
  expect(new URL(page.url()).hash).toBe(bond);
  expect(await activeLibrary(page)).toEqual(await activeLibrary(other));
  expect((await server.requests()).filter(path => path === shard(wizard))).toHaveLength(1);
});

test("A visitor opening setup after an interruption gets one recovery screen", async ({ page, server }) => {
  await page.goto(bond);
  await expect(page.locator("#h-arcane-bond")).toBeFocused();
  await writeMeta(page, "pending_install", { content_version: "paused", started_at: 1, files_total: 3 });
  await server.clearLog();
  await page.getByRole("button", { name: "Download for offline use" }).click();
  await expect(page.getByText(/earlier download did not finish/)).toBeVisible();
  await expect(page.getByRole("button", { name: "Download", exact: true })).toBeVisible();
  await expect(page.getByRole("button", { name: "Back to rule" })).toHaveCount(0);
  await page.goto(spell);
  await expect(page.getByText(/earlier download did not finish/)).toBeVisible();
  // One check in the visitor and one in recovery. Recovery must not remount itself.
  expect((await server.requests()).filter(path => path.startsWith("content/"))).toEqual([
    "content/manifest.json", "content/manifest.json",
  ]);
});

test("An idle installer follows a new entry link but a paused download keeps its recovery screen", async ({ page, server }) => {
  await page.goto("./");
  const setup = page.getByRole("heading", { name: "Install the rules library" });
  await expect(setup).toBeVisible();
  await page.goto(spell);
  await expect(page.getByTestId("entry-title")).toHaveText("Make Lost");
  await writeMeta(page, "pending_install", { content_version: "paused", started_at: 1, files_total: 3 });
  await server.clearLog();
  await page.reload();
  await expect(setup).toBeVisible();
  await expect(page.getByText(/earlier download did not finish/)).toBeVisible();
  await expect(page.getByRole("button", { name: "Back to rule" })).toHaveCount(0);
  await page.goto(bond);
  await expect(page.getByRole("button", { name: "Download", exact: true })).toBeVisible();
  expect(await server.requests()).not.toContain(shard(wizard));
});

test("A damaged shard never installs or renders and Retry keeps the link", async ({ page, server }) => {
  const path = shard(spell);
  await server.hook(path, "corrupt");
  await page.goto(spell);
  await expect(page.getByRole("heading", { name: "Couldn’t open this entry" })).toBeVisible();
  await expect(page.getByTestId("entry-title")).toHaveCount(0);
  await uninstalled(page);
  await server.unhook(path);
  await page.getByRole("button", { name: "Retry" }).click();
  await expect(page.getByTestId("entry-title")).toHaveText("Make Lost");
  expect(new URL(page.url()).hash).toBe(spell);
  await uninstalled(page);
});

test("Installation keeps the place and the installed reader can send and reopen it offline", async ({ page, context, server, baseURL }) => {
  await page.addInitScript(() => {
    Object.defineProperties(navigator, {
      share: { value: undefined },
      clipboard: { value: { writeText: async (url: string) => { (window as any).copied = url; } } },
    });
  });
  await page.goto(bond);
  await expect(page.locator("#h-arcane-bond")).toBeInViewport();
  await page.getByRole("button", { name: "Download for offline use" }).click();
  const back = page.getByRole("button", { name: "Back to rule" });
  await expect(back).toBeVisible();
  await page.getByRole("button", { name: "Download", exact: true }).click();
  await expect(back).toHaveCount(0);
  await waitReady(page);
  await waitControlled(page);
  await expect(page.locator("#h-arcane-bond")).toBeInViewport();
  await goOffline(context, server);
  try {
    await server.clearLog();
    await page.goto(bond + "&keep=arcane-bond");
    await page.getByRole("button", { name: "Share Wizard", exact: true }).click();
    await expect(page.getByRole("button", { name: "Share…", exact: true })).toHaveCount(0);
    await page.getByRole("button", { name: "Copy Cast Iron link" }).click();
    await expect(page.getByText("Link copied.", { exact: true })).toBeVisible();
    const copied = await page.evaluate(() => (window as any).copied);
    expect(copied).toBe(baseURL + bond);
    await page.goto("#/");
    await expect(page.getByText("Open a Cast Iron link")).toHaveCount(0);
    await openSearch(page);
    const field = page.locator("#search-input");
    const open = page.getByRole("button", { name: "Open link", exact: true });
    const search = page.url();
    const recent = await storedMeta(page, "recent_searches");
    await field.fill("https://example.invalid/" + bond);
    await field.press("Enter");
    await expect(page.getByRole("alert")).toContainText("Use a Cast Iron link");
    await expect(field).toBeFocused();
    await field.fill(baseURL + "#/books/manage?set=ABC");
    await open.click();
    await expect(page.getByRole("alert")).toBeVisible();
    await page.getByRole("button", { name: "Clear search" }).click();
    await expect(field).toBeFocused();
    await expect(field).toHaveValue("");
    await expect(open).toHaveCount(0);
    await field.fill(copied);
    await expect(open).toBeVisible();
    await expect(page.getByRole("alert")).toHaveCount(0);
    await expect(page.locator(".search-parts")).toBeHidden();
    expect(page.url()).toBe(search);
    // WebKit can scroll back to the focused field after the jump to the heading.
    await field.evaluate(input => {
      input.addEventListener("blur", () => { (window as any).leftPasteAt = location.hash; }, { once: true });
    });
    await field.press("Enter");
    await expect(page.locator("#h-arcane-bond")).toBeInViewport();
    expect(await page.evaluate(() => (window as any).leftPasteAt)).toBe(new URL(search).hash);
    expect(page.url()).toBe(copied);
    await page.goBack();
    await expect(field).toHaveValue("");
    await expect(open).toHaveCount(0);
    await field.fill("https://phynics.github.io/cast-iron/" + spell + "?pick=private");
    await open.click();
    await expect(page.getByTestId("entry-title")).toHaveText("Make Lost");
    expect(new URL(page.url()).hash).toBe(spell);
    await page.goBack();
    // Wait for the Search page, as a reader does. On a slow machine WebKit lost text that came within
    // a tenth of a second of Back (#1428).
    await expect(field).toHaveValue("");
    await expect(open).toHaveCount(0);
    await field.fill(copied);
    await expect(open).toBeVisible();
    await field.fill("ice");
    await waitResults(page, "ice");
    await expect(open).toHaveCount(0);
    // A shared address can have the same criteria as the previous local search.
    await field.fill(baseURL + "#/search?q=ice&shared=1");
    await open.click();
    await expect(page).toHaveURL(/q=ice&shared=1$/);
    await page.goBack();
    await expect(field).toHaveValue("ice");
    await field.fill(copied);
    await expect(open).toBeVisible();
    await page.goForward();
    await expect(page).toHaveURL(/q=ice&shared=1$/);
    await expect(field).toHaveValue("ice");
    await expect(open).toHaveCount(0);
    await field.fill(baseURL + "#/search?q=fire&kind=spell&shared=1");
    await open.click();
    await waitResults(page, "fire");
    await expect(field).toHaveValue("fire");
    await page.goBack();
    await expect(field).toHaveValue("ice");
    // An address that was pasted and not opened does not stay when Forward leads to another search.
    await field.fill(copied);
    await expect(open).toBeVisible();
    await page.goForward();
    await waitResults(page, "fire");
    await expect(field).toHaveValue("fire");
    await expect(open).toHaveCount(0);
    expect(await storedMeta(page, "recent_searches")).toEqual(recent);
    await field.fill(copied);
    await open.click();
    await expect(page.locator("#h-arcane-bond")).toBeInViewport();
    await page.reload();
    await waitReady(page);
    await expect(page.locator("#h-arcane-bond")).toBeInViewport();
    const active = await activeLibrary(page);
    await page.goto("#/entry/ref/spell/nonexistent-cast-iron-rule");
    await expect(page.getByRole("heading", { name: "Entry unavailable" })).toBeVisible();
    await expect(page.getByRole("link", { name: "Check now for updates in About" })).toHaveAttribute("href", "#/settings/about");
    expect(await activeLibrary(page)).toEqual(active);
    // Browsers can check the worker script independently, even during offline emulation.
    expect((await server.requests()).filter(p => !p.startsWith("sw.js"))).toEqual([]);
  } finally {
    await goOnline(context, server);
  }
});
