// What the app does when the browser's storage fails (#1132). Saved data stays, the update switch
// is off while it cannot be read, and a lost database connection is opened again.
import type { Page } from "@playwright/test";
import { test, expect } from "./fixtures";
import {
  deleteMeta,
  installLibrary,
  openQuickSearch,
  quickField,
  quickOptions,
  storedMeta,
  waitControlled,
  waitReady,
  writeMeta,
} from "./helpers";

const unknown = { text: "dragon", scope: { kind: "from_the_future", facets: [] } };
const autoToggle = (page: Page) => page.getByRole("checkbox", { name: "Check for updates automatically" });

test("A recent search of an unknown kind, or a failed read, loses no saved search", async ({ page }) => {
  await installLibrary(page);
  await waitControlled(page);
  await writeMeta(page, "recent_searches", [unknown, { text: "fireball" }]);
  await page.reload();
  await waitReady(page);
  const stored = async () => ((await storedMeta(page, "recent_searches")) ?? []) as unknown[];
  const layer = await openQuickSearch(page);
  await expect(quickOptions(page).locator(".quick-search-name")).toHaveText(["fireball"]);
  await quickField(page).fill("grapple");
  await page.keyboard.press("Enter");
  await expect.poll(stored).toEqual([{ text: "grapple" }, { text: "fireball" }, unknown]);

  await page.goto("#/");
  await openQuickSearch(page);
  await layer.getByRole("button", { name: "Remove “fireball” from recent searches" }).click();
  await expect.poll(stored).toEqual([{ text: "grapple" }, unknown]);

  // The next read of the list fails: the search must not replace what is stored.
  await page.evaluate(() => {
    const get = IDBObjectStore.prototype.get;
    IDBObjectStore.prototype.get = function (key: IDBValidKey) {
      if (key === "recent_searches") {
        IDBObjectStore.prototype.get = get;
        document.documentElement.dataset.readFailed = "yes";
        throw new DOMException("Test read failure", "UnknownError");
      }
      return get.call(this, key);
    };
  });
  await quickField(page).fill("bull rush");
  await page.keyboard.press("Enter");
  await expect(page.locator("html")).toHaveAttribute("data-read-failed", "yes");
  await expect.poll(stored).toEqual([{ text: "grapple" }, unknown]);
});

test("Recently viewed keeps the stored history after a failed read", async ({ page }) => {
  await installLibrary(page);
  await waitControlled(page);
  const kept = { id: "ref/rule/determine-bonuses", title: "Determine Bonuses" };
  const unreadable = { id: 7 };
  await writeMeta(page, "recent", [unreadable, kept]);
  // Every read of the list fails until the page says otherwise, as at a bad start.
  await page.addInitScript(() => {
    const get = IDBObjectStore.prototype.get;
    IDBObjectStore.prototype.get = function (key: IDBValidKey) {
      if (key === "recent" && !sessionStorage.getItem("readable")) {
        const root = document.documentElement.dataset;
        root.failedReads = String(Number(root.failedReads ?? 0) + 1);
        throw new DOMException("Test read failure", "UnknownError");
      }
      return get.call(this, key);
    };
  });
  await page.reload();
  await waitReady(page);
  // A cursor reads the list without the fake `get`, so the app's own reads go on failing.
  const titles = () =>
    page.evaluate(
      () =>
        new Promise<string[]>((resolve, reject) => {
          const open = indexedDB.open("cast-iron");
          open.onerror = () => reject(open.error);
          open.onsuccess = () => {
            const db = open.result;
            const cursor = db.transaction("meta").objectStore("meta").openCursor(IDBKeyRange.only("recent"));
            cursor.onerror = () => reject(cursor.error);
            cursor.onsuccess = () => {
              db.close();
              const rows = (cursor.result?.value ?? []) as { title?: string }[];
              resolve(rows.map((row) => row.title ?? "?"));
            };
          };
        }),
    );
  await expect(page.locator("html")).toHaveAttribute("data-failed-reads", "1");
  await page.goto("#/entry/ref/class/wizard");
  await expect(page.getByRole("heading", { level: 1, name: "Wizard" })).toBeVisible();
  // The visit is recorded once the page is up, and its write meets the failing read.
  await expect(page.locator("html")).toHaveAttribute("data-failed-reads", "2");
  await expect.poll(titles).toEqual(["?", "Determine Bonuses"]);

  // The next visit can read, and both visits join what was stored.
  await page.evaluate(() => sessionStorage.setItem("readable", "yes"));
  await page.goto("#/entry/ref/class/sorcerer");
  await expect.poll(titles).toEqual(["Sorcerer", "Wizard", "Determine Bonuses", "?"]);
});

test("An update switch that cannot be read is off, and one that cannot be written goes back", async ({ page, server }) => {
  await installLibrary(page);
  await waitControlled(page);
  await writeMeta(page, "auto_update_check", false);
  // An enabled app would ask again as soon as the last check is forgotten.
  await deleteMeta(page, "update_check");
  await page.addInitScript(() => {
    const get = IDBObjectStore.prototype.get;
    IDBObjectStore.prototype.get = function (key: IDBValidKey) {
      if (key === "auto_update_check" && !sessionStorage.getItem("readable")) {
        throw new DOMException("Test read failure", "UnknownError");
      }
      return get.call(this, key);
    };
  });
  await server.clearLog();
  await page.goto("#/settings");
  await page.reload();
  await waitReady(page);
  const checkDone = () =>
    expect(page.getByRole("button", { name: "Check now", exact: true })).not.toHaveAttribute("aria-disabled", "true");
  await checkDone();
  expect((await server.requests()).filter((p) => p === "content/manifest.json")).toEqual([]);
  await expect(page.getByText("Cast Iron couldn’t read this setting")).toBeVisible();
  await expect(autoToggle(page)).not.toBeChecked();
  expect(await autoToggle(page).evaluate((box) => (box as HTMLInputElement).indeterminate)).toBe(true);
  await page.evaluate(() => document.dispatchEvent(new Event("visibilitychange")));
  await checkDone();
  expect(await storedMeta(page, "update_check")).toBeNull();
  expect((await server.requests()).filter((p) => p === "content/manifest.json")).toEqual([]);

  // With a read that works, a failed write puts the switch back.
  await page.evaluate(() => sessionStorage.setItem("readable", "yes"));
  await page.reload();
  await waitReady(page);
  await expect(autoToggle(page)).not.toBeChecked();
  await page.evaluate(() => {
    const put = IDBObjectStore.prototype.put;
    IDBObjectStore.prototype.put = function (value: unknown, key?: IDBValidKey) {
      if (key === "auto_update_check") {
        IDBObjectStore.prototype.put = put;
        throw new DOMException("Test write failure", "UnknownError");
      }
      return put.call(this, value, key);
    };
  });
  await autoToggle(page).click();
  await expect(page.getByText("Could not save this setting.")).toBeVisible();
  await expect(autoToggle(page)).not.toBeChecked();
  expect(await storedMeta(page, "auto_update_check")).toBe(false);
});

test("A lost database connection is opened again, and if it cannot be the tool offers a reload", async ({ page }) => {
  await page.addInitScript(() => {
    const open = IDBFactory.prototype.open;
    const state = window as unknown as { handles: IDBDatabase[]; refuse: boolean };
    state.handles = [];
    state.refuse = false;
    IDBFactory.prototype.open = function (name: string, version?: number) {
      if (state.refuse) throw new DOMException("Test open failure", "UnknownError");
      const request = open.call(this, name, version);
      request.addEventListener("success", () => state.handles.push(request.result));
      return request;
    };
  });
  // A closed handle fails `transaction()`, as one that the browser dropped does.
  const drop = (refuse: boolean) =>
    page.evaluate((refuse) => {
      const state = window as unknown as { handles: IDBDatabase[]; refuse: boolean };
      state.handles.forEach((db) => db.close());
      state.refuse = refuse;
    }, refuse);
  const saved = async () => {
    const raw = await storedMeta(page, "fractional_bonuses");
    return raw ? JSON.parse(raw).classes.map((row: { levels: number }) => row.levels) : null;
  };

  await installLibrary(page);
  await waitControlled(page);
  await page.goto("#/quick/fractional-bonuses");
  await page.getByRole("button", { name: "Add a class", exact: true }).click();
  await page.getByRole("searchbox", { name: "Find a class" }).fill("Wizard");
  await page.locator(".tool-sheet:not([hidden]) button.tool-row")
    .filter({ hasText: /^Wizard(Class|Prestige class) · / }).first().click();
  const level = page.getByRole("spinbutton", { name: "Wizard level", exact: true });
  await expect.poll(saved).toEqual([1]);

  await drop(false);
  await level.fill("3");
  await expect.poll(saved).toEqual([3]);
  await expect(page.getByRole("alert").filter({ hasText: "Could not save" })).toBeHidden();

  await drop(true);
  await level.fill("5");
  const alert = page.getByRole("alert").filter({ hasText: "Could not save the classes" });
  await expect(alert).toContainText("Reload the page");
  await expect(page.getByRole("button", { name: "Retry", exact: true })).toHaveCount(0);
  await page.getByRole("button", { name: "Reload", exact: true }).click();
  await expect(level).toHaveValue("3");
});
