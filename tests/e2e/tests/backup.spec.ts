import fs from "node:fs";
import path from "node:path";
import { installedTest as test, expect, goOffline, ROOT, type Page } from "./fixtures";
import { homeStars, installLibrary, storedMeta, waitControlled, waitReady, writeMeta } from "./helpers";

// What a file holds and what a restore changes has its tests in crates/web/src/backup/tests.rs. Here the
// file goes through a real browser: the download, the file field, the transaction and the open pages.

const FIXTURES = path.join(ROOT, "tests/e2e/fixtures/backup");
const record = (file: string) => fs.readFileSync(path.join(ROOT, "crates/web/src", file), "utf8").trimEnd();
/** Records that released versions wrote. */
const ATTACK = record("attack_routine/version-1.2.0.json");
const CASTING = record("spellcasting/version-1.1.0.json");
/** The weapons of `ATTACK` without all but the first. */
const ONE_WEAPON = (() => {
  const saved = JSON.parse(ATTACK);
  saved.characters[0].weapons.length = 1;
  return JSON.stringify(saved);
})();
const STARS = [
  { entry_id: "ref/spell/fireball", title_snapshot: "Fireball", kind: "spell", added_at: 2000 },
  { entry_id: "ref/rule/gone-for-good", title_snapshot: "A rule that is gone", kind: "rule", added_at: 1000 },
];
const TOOLS = ["attack_routine_weapons", "spellcasting_worksheet"];

function stars(page: Page): Promise<any[]> {
  return page.evaluate(() => new Promise((resolve, reject) => {
    const open = indexedDB.open("cast-iron");
    open.onerror = () => reject(open.error);
    open.onsuccess = () => {
      const all = open.result.transaction("bookmarks").objectStore("bookmarks").getAll();
      all.onsuccess = () => { open.result.close(); resolve(all.result); };
    };
  }));
}

/** Puts the reader's data in the store, in the place of what is there. */
async function seed(page: Page, rows: object[], meta: Record<string, unknown>) {
  await page.evaluate(({ rows, meta }) => new Promise<void>((resolve, reject) => {
    const open = indexedDB.open("cast-iron");
    open.onerror = () => reject(open.error);
    open.onsuccess = () => {
      const db = open.result;
      const tx = db.transaction(["bookmarks", "meta"], "readwrite");
      tx.objectStore("bookmarks").clear();
      rows.forEach((row) => tx.objectStore("bookmarks").put(row));
      for (const [key, value] of Object.entries(meta)) {
        if (value === null) tx.objectStore("meta").delete(key);
        else tx.objectStore("meta").put(value, key);
      }
      tx.oncomplete = () => { db.close(); resolve(); };
      tx.onerror = () => reject(tx.error);
    };
  }), { rows, meta });
}

const section = (page: Page) => page.locator("section[aria-labelledby=set-backup]");
/** The question of a restore. */
const sheet = (page: Page) => page.getByRole("dialog");
/** A button of its last line. The cross at the top is a `Close` too. */
const answer = (page: Page, name: string) => sheet(page).locator(".tool-sheet-foot").getByRole("button", { name, exact: true });
/** What a restore changes, without the day of the file. */
const changes = (page: Page) => page.getByTestId("backup-changes").locator("> div:not(:has(dt:text-is(\"Saved\")))");
const button = (page: Page, name: string) => section(page).getByRole("button", { name, exact: true });
const status = (page: Page) => section(page).getByRole("status");

async function openSettings(page: Page) {
  await page.goto("#/settings");
  await expect(button(page, "Save a backup")).toBeVisible();
}

async function save(page: Page): Promise<string> {
  const download = page.waitForEvent("download");
  await button(page, "Save a backup").click();
  const file = await download;
  expect(file.suggestedFilename()).toMatch(/^cast-iron-backup-\d{4}-\d\d-\d\d\.json$/);
  await expect(status(page)).toHaveText(`Saved as ${file.suggestedFilename()}.`);
  return fs.readFileSync((await file.path())!, "utf8");
}

async function choose(page: Page, text: string | Buffer, name = "backup.json") {
  const chooser = page.waitForEvent("filechooser");
  await button(page, "Restore a backup").click();
  await (await chooser).setFiles({ name, mimeType: "application/json", buffer: Buffer.from(text) });
}

/** The data of a reader, on a page that is offline from here on. */
async function reader(page: Page, context: any, server: any) {
  await installLibrary(page);
  await waitControlled(page);
  await seed(page, STARS, {
    theme: "dark",
    disabled_books: ["ultimate-magic"],
    attack_routine_weapons: ATTACK,
    spellcasting_worksheet: CASTING,
  });
  await page.reload();
  await waitReady(page);
  await goOffline(context, server);
}

test("A backup comes back after the data is gone, and only once", async ({ page, context, server, browserName }) => {
  await reader(page, context, server);
  await openSettings(page);
  const text = await save(page);
  // The files that the next test restores in the other browser come from here.
  if (process.env.WRITE_BACKUP_FIXTURE) {
    fs.writeFileSync(path.join(FIXTURES, `${browserName}.json`), text);
  }
  const file = JSON.parse(text);
  expect(file.cast_iron_backup).toBe(1);
  expect(file.stars.map((star: any) => star.id).sort()).toEqual(STARS.map((star) => star.entry_id).sort());
  expect(file.books.off).toEqual(["ultimate-magic"]);
  expect(Object.keys(file.tools).sort()).toEqual(["attack_routine", "spellcasting"]);

  // Its own file changes nothing here.
  await choose(page, text);
  await expect(sheet(page).getByRole("heading", { name: "Nothing to restore" })).toBeFocused();
  await answer(page, "Close").click();
  await expect(button(page, "Restore a backup")).toBeFocused();

  await seed(page, [], { theme: "light", disabled_books: [], attack_routine_weapons: null, spellcasting_worksheet: null });
  await page.reload();
  await waitReady(page);
  await expect(page.locator("html")).toHaveAttribute("data-theme", "light");
  await openSettings(page);
  await choose(page, text);
  await expect(sheet(page).getByRole("heading", { name: "Restore this backup?" })).toBeFocused();
  await expect(changes(page)).toHaveText([/^Stars2 new$/, /^BooksTurns off 1$/, /^Attack routine13 weapons$/, /^Spellcasting\S/, /^ThemeDark$/]);
  // Nothing is written before the answer.
  expect(await stars(page)).toEqual([]);
  await answer(page, "Restore").click();
  await expect(status(page)).toContainText("Backup restored.");
  await expect(status(page)).toBeFocused();
  await expect(page.locator("html")).toHaveAttribute("data-theme", "dark");
  await expect(page.getByRole("radio", { name: "Dark" })).toBeChecked();
  expect((await stars(page)).map((star) => star.entry_id).sort()).toEqual(STARS.map((star) => star.entry_id).sort());
  expect(await storedMeta(page, "attack_routine_weapons")).toBe(ATTACK);
  expect(await storedMeta(page, "spellcasting_worksheet")).toBe(CASTING);

  // The pages show it without a reload.
  await page.goto("#/");
  await expect(homeStars(page).getByRole("listitem")).toHaveCount(2);
  await page.goto("#/quick");
  await expect(page.getByRole("link", { name: /^Attack routine/ })).toContainText("Longsword +1");

  await openSettings(page);
  await choose(page, text);
  await expect(sheet(page).getByRole("heading", { name: "Nothing to restore" })).toBeVisible();
});

test("Backups from Chromium and from Safari restore in this browser", async ({ page }) => {
  await installLibrary(page);
  await waitControlled(page);
  for (const browser of ["chromium", "webkit"]) {
    await seed(page, [], Object.fromEntries(TOOLS.map((key) => [key, null])));
    await openSettings(page);
    await choose(page, fs.readFileSync(path.join(FIXTURES, `${browser}.json`)));
    await expect(changes(page).first()).toHaveText("Stars2 new");
    await answer(page, "Restore").click();
    await expect(status(page)).toContainText("Backup restored.");
    expect((await stars(page)).map((star) => star.title_snapshot).sort()).toEqual(["A rule that is gone", "Fireball"]);
    expect(await storedMeta(page, "attack_routine_weapons")).toBe(ATTACK);
    expect(await storedMeta(page, "disabled_books")).toContain("ultimate-magic");
    await page.goto("#/legal");
  }
});

test("A file that is no good backup changes nothing", async ({ page }) => {
  await installLibrary(page);
  await waitControlled(page);
  await seed(page, STARS, { attack_routine_weapons: ATTACK });
  await openSettings(page);
  const good = fs.readFileSync(path.join(FIXTURES, "chromium.json"), "utf8");
  const files: [string | Buffer, string][] = [
    [good.slice(0, good.length / 2), "This backup is damaged. Nothing was changed."],
    ["", "This file is empty. Nothing was changed."],
    [Buffer.from([0x89, 0x50, 0x4e, 0x47, 0, 0xff]), "This file is not a Cast Iron backup. Nothing was changed."],
    [Buffer.alloc(33 * 1024 * 1024, 32), "This file is too large for a backup. Nothing was changed."],
    [good.replace('"cast_iron_backup": 1', '"cast_iron_backup": 2'), "This backup is from a newer version of Cast Iron."],
  ];
  for (const [file, message] of files) {
    await choose(page, file);
    await expect(section(page).getByRole("alert")).toContainText(message);
    await expect(answer(page, "Restore")).toHaveCount(0);
  }
  expect(await stars(page)).toHaveLength(2);
  expect(await storedMeta(page, "attack_routine_weapons")).toBe(ATTACK);
});

test("Undo brings the earlier data back and leaves later work", async ({ page }) => {
  await installLibrary(page);
  await waitControlled(page);
  const mine = [{ entry_id: "ref/spell/light", title_snapshot: "Light", kind: "spell", added_at: 5 }];
  await seed(page, mine, { attack_routine_weapons: ONE_WEAPON });
  const good = fs.readFileSync(path.join(FIXTURES, "chromium.json"));
  await openSettings(page);
  await choose(page, good);
  await expect(changes(page).nth(2)).toHaveText("Attack routine13 weapons, replaces 1 weapon");
  await answer(page, "Restore").click();
  // It waits while the reader looks at the result, and the tool that was open takes the old data over.
  await page.goto("#/quick/spellcasting");
  await expect(page.getByRole("button", { name: /^Cast/ }).first()).toBeVisible();
  await openSettings(page);
  await button(page, "Undo").click();
  await expect(status(page)).toHaveText("Your earlier data is back.");
  expect((await stars(page)).map((star) => star.entry_id)).toEqual(["ref/spell/light"]);
  expect(await storedMeta(page, "attack_routine_weapons")).toBe(ONE_WEAPON);
  await page.goto("#/quick/spellcasting");
  await expect(page.getByRole("button", { name: "Import a worksheet" })).toBeVisible();

  await openSettings(page);
  await choose(page, good);
  await answer(page, "Restore").click();
  await expect(status(page)).toContainText("Backup restored.");
  await writeMeta(page, "attack_routine_weapons", ONE_WEAPON.replace("Longsword", "Broadsword"));
  await button(page, "Undo").click();
  await expect(status(page)).toHaveText("Your earlier data is back. Changed since, so it stays: Attack routine.");
  expect(await storedMeta(page, "attack_routine_weapons")).toContain("Broadsword");
  expect(await stars(page)).toHaveLength(1);
});

test("A change in another tab gives a new list, and other tabs follow a restore", async ({ page, context }) => {
  await installLibrary(page);
  await waitControlled(page);
  await seed(page, [], { attack_routine_weapons: ONE_WEAPON, theme: "light" });
  const other = await context.newPage();
  await other.goto("#/quick/attack-routine");
  await expect(other.locator("main")).toContainText("Longsword +1");
  await openSettings(page);
  await choose(page, fs.readFileSync(path.join(FIXTURES, "webkit.json")));
  await expect(changes(page).nth(2)).toHaveText("Attack routine13 weapons, replaces 1 weapon");
  await writeMeta(page, "attack_routine_weapons", ONE_WEAPON.replace(/"weapons":\[.*\]\}\]/, '"weapons":[]}]'));
  await answer(page, "Restore").click();
  await expect(sheet(page)).toContainText("Your data has changed meanwhile. This is the new list.");
  expect(await stars(page)).toEqual([]);
  await answer(page, "Restore").click();
  await expect(status(page)).toContainText("Backup restored.");

  // The theme follows at once, the tool when the reader comes back to the tab.
  await expect(other.locator("html")).toHaveAttribute("data-theme", "dark");
  await other.evaluate(() => document.dispatchEvent(new Event("visibilitychange", { bubbles: true })));
  await other.goto("#/quick");
  await expect(other.getByRole("link", { name: /^Spellcasting/ })).toContainText(/\d/);
});

test("An iPhone gets the file in the share sheet", async ({ page }) => {
  // The engine only: no iPhone runs here. The test gives the page an iPhone's name and a share sheet.
  await page.addInitScript(() => {
    Object.defineProperty(navigator, "userAgent", { value: "Mozilla/5.0 (iPhone; CPU iPhone OS 18_0 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Mobile/15E148" });
    const shared: string[] = [];
    Object.assign(window, { shared, answer: "" });
    Object.defineProperty(navigator, "canShare", { value: (data: ShareData) => data.files?.length === 1 });
    Object.defineProperty(navigator, "share", { value: async (data: ShareData) => {
      const { answer } = window as any;
      if (answer) throw new DOMException("no", answer);
      shared.push(data.files![0].name, await data.files![0].text());
    } });
  });
  await installLibrary(page);
  await waitControlled(page);
  await openSettings(page);
  let downloads = 0;
  page.on("download", () => { downloads += 1; });
  await button(page, "Save a backup").click();
  await expect(status(page)).toHaveText("Backup saved.");
  const [name, text] = await page.evaluate(() => (window as any).shared);
  expect(name).toMatch(/^cast-iron-backup-.*\.json$/);
  expect(JSON.parse(text).cast_iron_backup).toBe(1);

  await page.evaluate(() => { (window as any).answer = "AbortError"; });
  await button(page, "Save a backup").click();
  await expect(status(page)).toHaveText("The backup was not saved.");
  expect(downloads).toBe(0);
  // A share sheet that the browser refuses is a download.
  await page.evaluate(() => { (window as any).answer = "NotAllowedError"; });
  await save(page);
});
