import fs from "node:fs";
import path from "node:path";
import { pathToFileURL } from "node:url";
import { test, expect, distRelease, distShellVersion, goOffline, ROOT, type Page } from "./fixtures";
import {
  activeLibrary, buildNewerManifest, buildUpdatedLibrary, installLibrary, storedMeta,
  waitControlled, waitHomeIdle, waitReady, waitResults, writeMeta,
} from "./helpers";

test("Resuming a stale update in another tab cannot delete the active library", async ({ page, context, server }) => {
  test.setTimeout(240_000);
  await installLibrary(page);
  await waitControlled(page);
  const next = buildUpdatedLibrary("Resumed in a different tab");
  const later = buildNewerManifest();
  try {
    await writeMeta(page, "auto_update_check", false);
    await writeMeta(page, "pending_install", {
      content_version: next.version, started_at: Date.now(), files_total: next.manifest.files.length,
    });
    await writeMeta(page, "update_check", {
      last_checked: Date.now(), known_version: next.version, known_bytes: next.manifest.total_bytes,
    });
    await server.overlay(next.dir);
    await waitHomeIdle(page);
    await page.reload();
    await waitReady(page);
    await page.goto("#/settings/about");
    const other = await context.newPage();
    await other.goto("#/settings/about");
    const resume = (tab: Page) => tab.getByTestId("library-update").getByRole("button", { name: "Resume", exact: true });
    await expect(resume(page)).toBeEnabled();
    await resume(other).click();
    await expect(other.getByTestId("library-version")).toHaveAttribute("data-build", next.version, { timeout: 120_000 });
    expect(await storedMeta(page, "pending_install")).toBeNull();

    // The first tab still offers Resume. A new manifest makes it discard its old paused version.
    await server.overlay(later.dir);
    await resume(page).click();
    await expect(page.getByRole("button", { name: "Download library update" })).toBeVisible();
    expect((await activeLibrary(page)).content_version).toBe(next.version);
    expect(await page.evaluate(v => caches.has("cast-iron-content-" + v), next.version)).toBe(true);
    await goOffline(context, server);
    await page.reload();
    await expect(page.getByTestId("library-version")).toHaveAttribute("data-build", next.version);
  } finally {
    next.cleanup();
    later.cleanup();
  }
});

const backup = fs.readFileSync(path.join(ROOT, "tests/e2e/fixtures/backup/webkit.json"), "utf8");

async function choose(page: Page, text: string) {
  await page.goto("#/settings");
  const chooser = page.waitForEvent("filechooser");
  await page.getByRole("button", { name: "Restore a backup" }).click();
  await (await chooser).setFiles({ name: "backup.json", mimeType: "application/json", buffer: Buffer.from(text) });
}

test("Restore asks again after a weapon is renamed without changing its count", async ({ page, context }) => {
  await installLibrary(page);
  await waitControlled(page);
  const weapons = JSON.parse(fs.readFileSync(path.join(ROOT, "crates/web/src/attack_routine/version-1.2.0.json"), "utf8"));
  weapons.characters[0].weapons.length = 1;
  const key = "attack_routine_weapons";
  await writeMeta(page, key, JSON.stringify(weapons));
  const other = await context.newPage();
  await other.goto("#/quick/attack-routine");
  await expect(other.locator("main")).toContainText("Longsword +1");
  await choose(page, backup);
  const sheet = page.getByRole("dialog");
  await expect(sheet).toContainText("13 weapons, replaces 1 weapon");
  const changed = JSON.stringify(weapons).replace("Longsword", "Broadsword");
  await writeMeta(other, key, changed);
  const restore = sheet.getByRole("button", { name: "Restore", exact: true });
  await restore.click();
  await expect(sheet).toContainText("Your data has changed meanwhile.");
  expect(await storedMeta(page, key)).toBe(changed);
  await restore.click();
  await expect(page.getByText("Backup restored.", { exact: false }).first()).toBeVisible();
  await page.locator("section[aria-labelledby=set-backup]").getByRole("button", { name: "Undo" }).click();
  await expect.poll(() => storedMeta(page, key)).toBe(changed);
});

test("A backup cannot turn the same book both on and off", async ({ page }) => {
  await installLibrary(page);
  const data = JSON.parse(backup);
  expect(data.books.on).toContain("core-rulebook");
  data.books.off.push("core-rulebook");
  const before = await storedMeta(page, "disabled_books");
  await choose(page, JSON.stringify(data));
  await expect(page.getByText("This backup is damaged. Nothing was changed.")).toBeVisible();
  await expect(page.getByRole("dialog")).toHaveCount(0);
  expect(await storedMeta(page, "disabled_books")).toEqual(before);
});

test("A failed worker registration can be retried without another library download", async ({ page, context, server }) => {
  await page.addInitScript(() => {
    const sw = navigator.serviceWorker;
    Object.defineProperty(sw, "register", {
      configurable: true,
      value: () => {
        Reflect.deleteProperty(sw, "register");
        const register = sw.register.bind(sw);
        const resume = new Promise<void>(resolve =>
          window.addEventListener("finish-registration", () => resolve(), { once: true })
        );
        Object.defineProperty(sw, "register", {
          configurable: true,
          value: (...args: Parameters<typeof register>) => resume.then(() => register(...args)),
        });
        return Promise.reject(new Error("registration refused once"));
      },
    });
  });
  await installLibrary(page);
  const setup = page.getByTestId("offline-setup");
  const retry = setup.getByRole("button", { name: "Retry offline setup" });
  await expect(retry).toBeVisible();
  await expect(page.locator("body")).not.toContainText(/ready for offline use/i);
  const before = await activeLibrary(page);
  await server.clearLog();
  await retry.click();
  await expect(setup.locator(".offline-message")).toHaveText("Checking offline access…");
  await page.evaluate(() => window.dispatchEvent(new Event("finish-registration")));
  await expect(setup.locator(".offline-message")).toHaveText("Ready for offline use.");
  await expect(setup.locator(".offline-message")).toBeInViewport();
  expect(await activeLibrary(page)).toEqual(before);
  expect((await server.requests()).filter(p => p.startsWith("content/" + before.content_version))).toEqual([]);
  await goOffline(context, server);
  await page.reload();
  await waitReady(page);
});

test("A late worker claim clears the offline warning without a reload", async ({ page }) => {
  await page.addInitScript(() => {
    Object.defineProperty(navigator.serviceWorker, "controller", { configurable: true, value: null });
  });
  await installLibrary(page);
  const setup = page.getByTestId("offline-setup");
  await expect(setup.getByRole("button", { name: "Reload page" })).toBeVisible();
  await page.evaluate(async () => {
    const sw = navigator.serviceWorker;
    await sw.ready;
    Reflect.deleteProperty(sw, "controller");
    sw.dispatchEvent(new Event("controllerchange"));
  });
  await expect(setup).toHaveText("Ready for offline use.");
});

test("A controlling worker with missing shell files can repair them", async ({ page }) => {
  await installLibrary(page);
  await waitControlled(page);
  const cacheName = "cast-iron-shell-" + distShellVersion();
  const icon = "icons/icon-192.png";
  expect(await page.evaluate(async ([name, file]) => (await caches.open(name)).delete(file), [cacheName, icon])).toBe(true);
  await page.reload();
  const setup = page.getByTestId("offline-setup");
  await setup.getByRole("button", { name: "Retry offline setup" }).click();
  await expect(setup).toHaveText("Ready for offline use.");
  expect(await page.evaluate(async ([name, file]) => !!(await caches.match(file, { cacheName: name })), [cacheName, icon])).toBe(true);
});

test("Prepared reads an intact file when local book choices are damaged", async ({ openProfile }) => {
  const context = await openProfile({ offline: true });
  const page = await context.newPage();
  const file = path.join(ROOT, "target/single-file/prepared-cast-iron-" + distRelease() + ".html");
  await page.goto(pathToFileURL(file).href);
  await waitReady(page);
  const broken = { invalid: "not a list" };
  const last = JSON.stringify({ source: "core-rulebook", entry_id: "ref/spell/fireball", place: null });
  await page.evaluate(value => localStorage.setItem("cast-iron.reading-place", value), last);
  await writeMeta(page, "disabled_books", broken);
  await page.reload();
  await expect(page.getByTestId("storage-off")).toContainText("Saved book choices could not be read");
  const mirrors = () => page.evaluate(() => ["cast-iron-theme", "cast-iron-spell-density"].map(k => localStorage.getItem(k)));
  const stored = await mirrors();
  await page.goto(pathToFileURL(file).href + "#/settings");
  await page.getByRole("radio", { name: "Dark", exact: true }).check();
  await page.getByRole("radio", { name: "Compact", exact: true }).check();
  await expect(page.locator("html")).toHaveAttribute("data-theme", "dark");
  await page.goto(pathToFileURL(file).href + "#/search");
  await page.locator("#search-input").fill("fireball");
  await waitResults(page, "fireball");
  expect(await mirrors()).toEqual(stored);
  expect(await storedMeta(page, "disabled_books")).toEqual(broken);
  expect(await page.evaluate(() => localStorage.getItem("cast-iron.reading-place"))).toBe(last);
  await writeMeta(page, "disabled_books", []);
  await page.reload();
  await waitReady(page);
  await expect(page.getByTestId("storage-off")).toHaveCount(0);
});
