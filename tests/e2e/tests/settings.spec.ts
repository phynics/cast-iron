import fs from "node:fs";
import path from "node:path";
import { test, installedTest, expect, distManifest, distRelease, distShellVersion, goOffline, goOnline, ROOT, type Page } from "./fixtures";
import { buildNewerManifest, deleteMeta, installLibrary, storedMeta, waitControlled, waitHomeIdle, waitReady, writeMeta } from "./helpers";

// Settings and About (#1165). The update flow has its tests in update.spec.ts and shell-update.spec.ts,
// and a backup in backup.spec.ts.

const manifest = distManifest();
const main = (page: Page) => page.getByRole("main");
/** The row of Settings that leads to About. */
const about = (page: Page) => main(page).locator("#set-updates a").last();
const check = (page: Page) => main(page).getByRole("button", { name: "Check now", exact: true });

async function start(page: Page) {
  await installLibrary(page);
  await waitControlled(page);
}

async function open(page: Page, hash: string) {
  await page.goto(hash);
  await expect(main(page).locator(".settings-page")).toBeVisible();
  await expect(main(page).getByText("Checking…")).toHaveCount(0);
}

/** The names of the rows below each `h2`, in page order. */
const rows = (page: Page) =>
  main(page).locator("section[aria-labelledby]").evaluateAll((sections) =>
    sections.map((section) => [
      document.getElementById(section.getAttribute("aria-labelledby")!)!.textContent!,
      ...[...section.querySelectorAll(".tool-row, .release-notes:not(.release-notes .release-notes)")].map((row) => {
        const name = row.querySelector(":scope > .tool-row-name, :scope > legend, :scope > summary")!.cloneNode(true) as Element;
        name.querySelectorAll("small").forEach((note) => note.remove());
        return name.textContent!.trim();
      }),
    ]));

test("Settings opens with the state of its version, and About holds the versions", async ({ page }) => {
  await start(page);
  // The first start has asked for a newer library.
  await expect.poll(() => storedMeta(page, "update_check")).not.toBeNull();
  await open(page, "#/settings");
  await expect(about(page)).toHaveText("Cast IronUp to date");
  expect(await rows(page)).toEqual([
    ["Reading", "Theme", "Spell rows", "Books"],
    ["Your data", "Save a backup", "Restore a backup"],
    ["Help", "Report a problem", "Legal and attribution"],
  ]);
  const report = main(page).getByRole("link", { name: "Report a problem on GitHub (opens in a new tab)" });
  await expect(report).toHaveAttribute("target", "_blank");

  await about(page).click();
  await expect(page).toHaveURL(/#\/settings\/about$/);
  await expect(page.getByRole("heading", { level: 1, name: "About Cast Iron", exact: true })).toBeVisible();
  await expect(main(page).getByText("Checking…")).toHaveCount(0);
  await expect(page.getByTestId("shell-version")).toHaveAttribute("data-build", distShellVersion());
  await expect(page.getByTestId("library-version")).toHaveAttribute("data-build", manifest.content_version);
  await expect(page.getByTestId("library-entries")).toHaveText(/^[\d,]+ in \d+ books$/);
  const [updates, app, library, device] = await rows(page);
  expect(updates).toEqual(["Updates", "Check now", "Check for new rules daily"]);
  expect(app).toEqual(["App", "Version", `What’s new in ${distRelease()}`]);
  expect(library).toEqual(["Rules library", "Version", "Entries", `What’s new in ${manifest.corpus_tag}`, "Verify library"]);
  expect(device.slice(0, 4)).toEqual(["On this device", "Install as an app", "Prepared Cast Iron", "Storage used"]);
  expect(device.at(-1)).toBe("Diagnostics");
  // Settings stays the current page of the navigation, and the way back leads there.
  await expect(page.getByRole("navigation", { name: "Primary" }).getByRole("link", { name: "Settings" })).toHaveAttribute("aria-current", "page");
  await main(page).getByRole("link", { name: "Settings", exact: true }).click();
  await expect(page.getByRole("heading", { level: 1, name: "Settings", exact: true })).toBeVisible();
});

test("Only a check that found nothing says Up to date", async ({ page, context, server, guard }) => {
  await start(page);
  await writeMeta(page, "auto_update_check", false);
  await deleteMeta(page, "update_check");
  await waitHomeIdle(page);
  await page.reload();
  await waitReady(page);
  await open(page, "#/settings");
  await expect(about(page)).toHaveText("Cast IronNot checked yet");
  await open(page, "#/settings/about");
  const status = page.getByTestId("update-status");
  await expect(status).toHaveText("Not checked yet");

  guard.allow(/500 \(Internal Server Error\)|status of 500/);
  await server.hook("content/manifest.json", "status", { status: 500 });
  await check(page).click();
  await expect(status).toHaveText("Check failed. Couldn’t check the library. The server has a problem. Try again later.");
  await open(page, "#/settings");
  await expect(about(page)).toHaveText("Cast IronCheck failed");

  await server.unhook("content/manifest.json");
  await open(page, "#/settings/about");
  await check(page).click();
  await expect(status).toHaveText("Up to date today");
  await expect(check(page)).toBeFocused();

  // Without a connection the last answer can be old.
  await goOffline(context, server);
  await expect(status).toHaveText("Offline. Checked today");
  await expect(check(page)).toBeDisabled();
  await open(page, "#/settings");
  await expect(about(page)).toHaveText("Cast IronOffline");
  await goOnline(context, server);
  await expect(about(page)).toHaveText("Cast IronUp to date");
});

test("A waiting update stands in the first box from the first look, and a sheet says what it changes", async ({ page, server }) => {
  const next = buildNewerManifest();
  try {
    fs.writeFileSync(path.join(next.dir, "content/manifest.json"), JSON.stringify({
      ...next.manifest,
      corpus_tag: "v99.0.1",
      releases: [{ version: "v99.0.1", date: "2030-01-01", notes: ["New rules."] }, ...manifest.releases!],
    }));
    await start(page);
    await server.overlay(next.dir);
    await server.shellRelease("waiting-shell", "99.1.0", [{ version: "99.1.0", date: "2030-01-02", notes: ["A new tool."] }]);
    await page.goto("#/settings/about");
    await check(page).click();
    await expect(page.getByTestId("app-update")).toContainText(`99.1.0 is ready. You have ${distRelease()}.`);
    await expect(page.getByTestId("library-update")).toContainText("v99.0.1 is ready.");

    // The place of Reading at the first frame that shows the page, and at the end (#666).
    await page.goto("#/");
    await waitHomeIdle(page);
    await page.addInitScript(() => {
      const places: number[] = [];
      (window as any).places = places;
      const look = () => {
        const title = document.getElementById("set-reading");
        if (title && getComputedStyle(title).visibility === "visible") places.push(Math.round(title.getBoundingClientRect().top + window.scrollY));
        requestAnimationFrame(look);
      };
      requestAnimationFrame(look);
    });
    await page.goto("./#/settings");
    await page.reload();
    await waitReady(page);
    await expect(page.getByTestId("app-update")).toBeVisible();
    await expect(page.getByTestId("library-update")).toBeVisible();
    await expect(about(page)).toHaveText("About Cast Iron");
    await page.waitForTimeout(1500);
    expect(await page.evaluate(() => [...new Set((window as any).places as number[])])).toHaveLength(1);

    const row = main(page).getByRole("button", { name: "What changes in 99.1.0", exact: true });
    await row.focus();
    await page.keyboard.press("Enter");
    const sheet = page.getByRole("dialog", { name: "What changes in 99.1.0" });
    await expect(sheet.getByRole("listitem")).toHaveText(["A new tool."]);
    await expect.poll(() => page.evaluate(() => !!document.activeElement?.closest("dialog"))).toBe(true);
    await page.keyboard.press("Escape");
    await expect(sheet).toHaveCount(0);
    await expect(row).toBeFocused();
    // Back closes a sheet and stays on the page.
    await row.click();
    await expect(sheet).toBeVisible();
    await page.goBack();
    await expect(sheet).toHaveCount(0);
    await expect(page.getByRole("heading", { level: 1, name: "Settings", exact: true })).toBeVisible();

    await main(page).getByRole("button", { name: "Reload app", exact: true }).click();
    await waitReady(page);
    await expect(page.getByTestId("app-update")).toHaveCount(0);
  } finally {
    next.cleanup();
  }
});

installedTest("The question of a restore is a sheet that keeps the focus and gives it back", async ({ page }) => {
  await installLibrary(page);
  await open(page, "#/settings");
  const restore = main(page).getByRole("button", { name: "Restore a backup", exact: true });
  const file = path.join(ROOT, "tests/e2e/fixtures/backup/chromium.json");
  const ask = async () => {
    const chooser = page.waitForEvent("filechooser");
    await restore.click();
    await (await chooser).setFiles(file);
  };
  const sheet = page.getByRole("dialog", { name: "Restore this backup?" });
  await ask();
  await expect(sheet.getByRole("heading")).toBeFocused();
  await expect(page.getByTestId("backup-changes").locator("dt").first()).toHaveText("Saved");
  // A press beside the question leaves it open.
  await page.mouse.click(5, 5);
  await expect(sheet).toBeVisible();
  for (let step = 0; step < 6; step++) {
    await page.keyboard.press("Tab");
    expect(await page.evaluate(() => document.activeElement === document.body || !!document.activeElement?.closest("dialog"))).toBe(true);
  }
  await sheet.getByRole("button", { name: "Cancel", exact: true }).click();
  await expect(sheet).toHaveCount(0);
  await expect(restore).toBeFocused();

  await ask();
  await sheet.getByRole("button", { name: "Restore", exact: true }).click();
  await expect(sheet).toHaveCount(0);
  const status = main(page).locator("#backup-status");
  await expect(status).toContainText("Backup restored.");
  await expect(status).toBeFocused();
});

installedTest("Settings, About, Diagnostics and Legal fit a small screen and large text, with full touch targets", async ({ page }) => {
  await installLibrary(page);
  for (const [width, percent] of [[390, 100], [320, 100], [320, 200], [1280, 100]]) {
    await page.setViewportSize({ width, height: 800 });
    for (const hash of ["#/settings", "#/settings/about", "#/settings/diagnostics", "#/legal"]) {
      await page.goto(hash);
      await page.evaluate((percent) => { document.documentElement.style.fontSize = `${percent}%`; }, percent);
      await expect(main(page).locator("h2").first()).toBeVisible();
      const label = `${hash} at ${width} px and ${percent}%`;
      expect(await page.evaluate(() => document.documentElement.scrollWidth - document.documentElement.clientWidth), label).toBeLessThanOrEqual(0);
      const small = await main(page)
        .locator(".settings-page :is(button, summary, a, .tool-segments label):visible, .way-back > a")
        .evaluateAll((all) => all
          .filter((one) => !one.closest("p:not(.way-back):not(.diagnostics-actions), .undo-line"))
          .map((one) => ({ text: one.textContent, height: Math.round(one.getBoundingClientRect().height) }))
          .filter(({ height }) => height < 44));
      expect(small, label).toEqual([]);
    }
  }
});
