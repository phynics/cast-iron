import { test, expect, distManifest, goOffline, goOnline, type Page, type Stub } from "./fixtures";
import { activeLibrary, cacheContents, contentCaches, findLibraryFile, readLibraryFile, storedMeta, waitControlled, waitReady, writeMeta } from "./helpers";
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
  await page.getByRole("button", { name: "Download", exact: true }).click();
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
    await page.getByText("Open a Cast Iron link").click();
    const field = page.getByLabel("Paste an entry link");
    await field.fill("https://example.invalid/" + bond);
    await field.press("Enter");
    await expect(page.getByText("Use a Cast Iron link to a rule or heading.")).toBeVisible();
    await field.fill(copied);
    await field.press("Enter");
    await expect(page.locator("#h-arcane-bond")).toBeInViewport();
    expect(page.url()).toBe(copied);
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
