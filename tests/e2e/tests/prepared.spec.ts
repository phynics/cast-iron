import fs from "node:fs";
import path from "node:path";
import { pathToFileURL } from "node:url";
import { test, expect, distManifest, distRelease, goOnline, ROOT, type Page } from "./fixtures";
import { homeStars, installLibrary, storedMeta, waitControlled, waitReady, waitResults, writeMeta } from "./helpers";

// Prepared Cast Iron: the app and its library in one HTML file, opened from disk (#1198).

const FILE = path.join(ROOT, `target/single-file/prepared-cast-iron-${distRelease()}.html`);
const at = (hash = "") => pathToFileURL(FILE).href + hash;
const WEBSITE = "https://phynics.github.io/cast-iron/";
const RELEASES = "https://github.com/phynics/cast-iron/releases/latest";
/** The characters of Attack routine, as version 1.2.0 of the app saved them. */
const CHARACTERS = fs.readFileSync(path.join(ROOT, "crates/web/src/attack_routine/version-1.2.0.json"), "utf8").trimEnd();

test.beforeAll(() => {
  if (!fs.existsSync(FILE)) {
    throw new Error(`No file at ${FILE}.\nBuild it first from the repository root:\n  cargo xtask single-file`);
  }
});

/** The page of a file that is open without a network, and what it asked the network for. */
async function openFile(page: Page, hash = "") {
  const asked: string[] = [];
  page.on("request", (request) => {
    if (!/^(file|data|blob):/.test(request.url())) asked.push(request.url());
  });
  await page.goto(at(hash));
  await waitReady(page);
  return asked;
}

const settings = (page: Page, id: string) => page.locator(`section[aria-labelledby=${id}]`);

test("Prepared Cast Iron opens from disk, searches and opens an entry", async ({ openProfile }) => {
  const context = await openProfile({ offline: true });
  const page = await context.newPage();
  const asked = await openFile(page);
  await expect(page).toHaveTitle("Prepared Cast Iron");
  await expect(page.getByRole("link", { name: "Prepared Cast Iron", exact: true })).toBeVisible();
  // The file never uses the network, so the masthead says nothing about it: not at the start, and not
  // when the connection goes later.
  expect(await page.evaluate(() => navigator.onLine)).toBe(false);
  await page.evaluate(() => window.dispatchEvent(new Event("offline")));
  await page.evaluate(() => new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done))));
  await expect(page.locator("header.app-header .offline-mark")).toHaveCount(0);

  await page.goto(at("#/search"));
  await page.locator("#search-input").fill("fireball");
  await waitResults(page, "fireball");
  await page.locator(".results").getByRole("link", { name: /^Fireball/ }).first().click();
  await expect(page.getByRole("heading", { level: 1, name: "Fireball" })).toBeVisible();
  await expect(page.locator("main")).toContainText("1d6 points of fire damage per caster level");
  await expect(page).toHaveTitle("Fireball · Prepared Cast Iron");

  // It names its version and says where the website and a newer file are. The parts that need a
  // server are not there.
  await page.goto(at("#/settings"));
  await page.locator("main").getByRole("link", { name: `Prepared Cast Iron ${distRelease()}` }).click();
  await expect(page.getByRole("heading", { level: 1, name: "About Prepared Cast Iron" })).toBeVisible();
  await expect(page.getByTestId("shell-version")).toHaveText(new RegExp(`^${distRelease()}( · \\d+ \\w+ \\d{4})?$`));
  await expect(page.getByTestId("library-version")).toContainText(distManifest().corpus_tag!);
  await expect(page.getByRole("link", { name: /^Look for a newer file/ })).toHaveAttribute("href", RELEASES);
  await expect(page.getByRole("link", { name: /^Install the app that updates/ })).toHaveAttribute("href", WEBSITE);
  await expect(page.getByRole("button", { name: "Verify library", exact: true })).toBeVisible();
  await expect(page.getByRole("button", { name: /Check now|Repair,|Install as an app|Request persistent storage/ })).toHaveCount(0);
  await expect(page.locator("main .error:visible")).toHaveCount(0);

  // A link for another player leads to the website and not to the path of this file.
  await page.addInitScript(() => {
    Object.defineProperty(navigator, "clipboard", {
      value: { writeText: async (text: string) => document.documentElement.setAttribute("data-copied", text) },
    });
  });
  await page.goto(at("#/books/manage"));
  await page.reload();
  await page.getByText("Share these books").click();
  await page.getByRole("button", { name: "Copy link" }).click();
  const code = await page.getByTestId("share-code").textContent();
  await expect(page.locator("html")).toHaveAttribute("data-copied", `${WEBSITE}#/books/manage?set=${code}`);

  // The licenses are inside.
  await page.goto(at("#/legal"));
  await expect(page.locator("main")).toContainText("uses trademarks and/or copyrights owned by Paizo Inc.");
  await expect(page.locator("main")).toContainText("OPEN GAME LICENSE Version 1.0a");
  await expect(page.locator("main")).toContainText("Pathfinder Roleplaying Game Core Rulebook");
  await page.getByText("License notices of the libraries").click();
  await expect(page.locator("#crate-licenses, .legal-text").last()).toContainText("Leptos", { ignoreCase: true });

  expect(asked).toEqual([]);
});

test("Prepared Cast Iron opens a pasted website link from Search, without a network", async ({ openProfile }) => {
  const context = await openProfile({ offline: true });
  const page = await context.newPage();
  const asked = await openFile(page);
  await expect(page.getByText("Open a Cast Iron link")).toHaveCount(0);
  await page.goto(at("#/search"));
  const field = page.locator("#search-input");
  const open = page.getByRole("button", { name: "Open link", exact: true });
  await field.fill(WEBSITE + "#/entry/ref/spell/fireball");
  await expect(open).toBeVisible();
  await field.press("Enter");
  await expect(page.getByRole("heading", { level: 1, name: "Fireball" })).toBeVisible();
  await expect(page.locator("main")).toContainText("1d6 points of fire damage per caster level");
  expect(new URL(page.url()).hash).toBe("#/entry/ref/spell/fireball");
  expect(page.url().startsWith("file:")).toBe(true);
  // A list link needs the library, which the file carries.
  await page.goBack();
  await field.fill(WEBSITE + "#/search?q=fire&kind=spell&shared=1");
  await open.click();
  await waitResults(page, "fire");
  await expect(field).toHaveValue("fire");
  // An address of another site is refused and goes nowhere.
  await field.fill("https://example.invalid/#/entry/ref/spell/fireball");
  await field.press("Enter");
  await expect(page.getByRole("alert")).toContainText("Use a Cast Iron link");
  expect(asked).toEqual([]);
});

test("Prepared Cast Iron reads without storage and says once that it keeps nothing", async ({ openProfile }) => {
  const context = await openProfile({ offline: true });
  await context.addInitScript(() => {
    const refuse = () => { throw new DOMException("denied", "SecurityError"); };
    Object.defineProperty(window, "indexedDB", { get: () => ({ open: refuse }) });
  });
  const page = await context.newPage();
  for (const hash of ["", "#/entry/ref/spell/fireball", "#/settings"]) {
    await openFile(page, hash);
    const notice = page.locator("main").getByTestId("storage-off");
    await expect(notice).toBeVisible();
    await expect(page.getByRole("heading", { level: 1 })).toBeVisible();
    // The title of Home is only for a screen reader, so its first section says where the page starts.
    const heading = page.getByRole("heading", { level: hash ? 1 : 2 }).first();
    // Wait for the page to finish its reads, which is when an error would appear.
    await expect(page.locator("main")).toHaveText(/Categories|1d6 points of fire damage|Legal and attribution/);
    await page.evaluate(() => new Promise((done) => setTimeout(done, 500)));
    await expect(page.locator("main [role=alert]:visible")).toHaveCount(0);
    expect((await notice.boundingBox())!.x).toBeCloseTo((await heading.boundingBox())!.x, 0);
  }
  await expect(page.getByRole("button", { name: "Save a backup" })).toHaveCount(0);
});

test("A backup from the file brings stars and characters into the installed app", async ({ openProfile, server }) => {
  const context = await openProfile({ offline: true });
  const page = await context.newPage();
  await openFile(page, "#/entry/ref/spell/fireball");
  const star = page.getByRole("button", { name: "Star Fireball" });
  await star.click();
  await expect(star).toHaveAttribute("aria-pressed", "true");
  await writeMeta(page, "attack_routine_weapons", CHARACTERS);
  await page.goto(at("#/settings"));
  await page.reload();
  const saved = page.waitForEvent("download");
  await settings(page, "set-backup").getByRole("button", { name: "Save a backup" }).click();
  const backup = fs.readFileSync((await (await saved).path())!);
  const data = JSON.parse(backup.toString());
  expect(data.stars).toEqual([
    expect.objectContaining({ id: "ref/spell/fireball", title: "Fireball", kind: "spell" }),
  ]);
  expect(data.tools.attack_routine).toEqual(JSON.parse(CHARACTERS));

  await goOnline(context, server);
  const app = await context.newPage();
  await installLibrary(app);
  await waitControlled(app);
  await expect(homeStars(app).getByRole("listitem")).toHaveCount(0);
  // The website names the file, and nothing of it loads before a tap.
  await app.goto("#/settings/about");
  const link = settings(app, "about-device").getByRole("link", { name: /^Prepared Cast Iron/ });
  await expect(link).toHaveAttribute("href", RELEASES);
  await app.goto("#/settings");
  const chooser = app.waitForEvent("filechooser");
  await settings(app, "set-backup").getByRole("button", { name: "Restore a backup" }).click();
  await (await chooser).setFiles({ name: "backup.json", mimeType: "application/json", buffer: backup });
  await app.getByRole("dialog").getByRole("button", { name: "Restore", exact: true }).click();
  await expect(settings(app, "set-backup").getByRole("status")).toContainText("Backup restored.");
  expect(await storedMeta(app, "attack_routine_weapons")).toBe(CHARACTERS);

  // The status can appear before Back removes the restore sheet's history entry.
  // Going Home during that step can land us back on Settings.
  await expect.poll(() => app.evaluate(() => Boolean(history.state?.dialog))).toBe(false);
  await app.getByRole("navigation", { name: "Primary" }).getByRole("link", { name: "Home", exact: true }).click();
  await expect(app).toHaveURL(/#\/$/);
  await expect(homeStars(app).getByRole("listitem")).toHaveCount(1);
  await expect(homeStars(app)).toContainText("Fireball");
  await homeStars(app).getByRole("link", { name: "Fireball", exact: true }).click();
  await expect(app.getByRole("heading", { level: 1, name: "Fireball", exact: true })).toBeVisible();
  await expect(app.getByRole("button", { name: "Star Fireball", exact: true })).toHaveAttribute("aria-pressed", "true");
});
