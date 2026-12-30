import fs from "node:fs";
import path from "node:path";
import { test, expect, DIST, distManifest, distNotes, distRelease, distShellVersion, goOffline, goOnline, type Page, type ServerControl } from "./fixtures";
import { activeLibrary, buildNewerManifest, buildUpdatedLibrary, cacheContents, contentCaches, corpusEntry, homeStars, installLibrary, storedMeta, waitControlled, waitHomeIdle, waitReady, writeMeta } from "./helpers";

const spell = corpusEntry("spell", "Fireball");
const UPDATE_NAME = "App update ready. Open Settings";

/** The app files that the server was asked for since the last `clearLog`. */
const downloaded = async (server: ServerControl) =>
  [...new Set((await server.requests()).filter((p) => p !== "sw.js" && !p.startsWith("content/")))].sort();

/** Removes a file from the installed app shell, or gives it other bytes. */
const changeShellFile = (page: Page, file: string, text: string | null) =>
  page.evaluate(async ([name, file, text]) => {
    const cache = await caches.open(name!);
    if (text === null) await cache.delete(file!);
    else await cache.put(file!, new Response(text));
  }, [`cast-iron-shell-${distShellVersion()}`, file, text]);

test("App update waits for reload and keeps the installed library and Home bookmarks", async ({ page, context, server }) => {
  await installLibrary(page);
  await waitControlled(page);
  await page.goto(`#/entry/${spell.id}`);
  await page.locator(".bookmark-toggle").click();
  await expect(page.locator(".bookmark-toggle")).toHaveAttribute("aria-pressed", "true");
  await page.goto("#/settings/about");
  const shell = page.getByTestId("shell-version");
  await expect(shell).toHaveText(new RegExp(`^${distRelease()} · \\d+ \\w+ \\d{4}$`));
  const previousShell = distShellVersion();
  await expect(shell).toHaveAttribute("data-build", previousShell);
  const library = await activeLibrary(page);
  const cachesBefore = contentCaches(await cacheContents(page));
  const nextShell = `e2e-next-${previousShell}`;

  // On a reading screen: the indicator must not push the article down.
  await page.goto(`#/entry/${spell.id}`);
  await expect(page.getByRole("heading", { name: spell.title, exact: true, level: 1 })).toBeVisible();
  const mainTop = (await page.locator("main").boundingBox())!.y;

  // Start the update through the app's own control, as a user would.
  await server.shellVersion(nextShell);
  await page.goto("#/settings/about");
  await page.getByRole("button", { name: "Check now", exact: true }).click();
  const update = page.locator("header.app-header").getByRole("button", { name: UPDATE_NAME });
  await expect(update).toBeVisible();
  await page.goto(`#/entry/${spell.id}`);
  await expect(page.getByRole("heading", { name: spell.title, exact: true, level: 1 })).toBeVisible();
  await expect(update).toBeVisible();
  await expect(update).toHaveAttribute("aria-label", UPDATE_NAME);
  await expect(update).toContainText("Update ready");
  await expect(page.locator("header.app-header [role=status]")).toHaveText("App update ready.");
  // No banner: the reading content stays exactly where it was.
  expect((await page.locator("main").boundingBox())!.y).toBe(mainTop);
  await expect(page.locator(".banner")).toHaveCount(0);

  // A downloaded app update must wait; reading and user data still use the current app.
  await page.goto("#/settings/about");
  await expect(shell).toHaveAttribute("data-build", previousShell);
  await expect(page.getByTestId("library-version")).toHaveAttribute("data-build", library.content_version);
  // The page keeps its own reload row.
  const settingsRow = page.getByTestId("app-update");
  await expect(settingsRow).toContainText("is ready.");
  await expect(settingsRow.getByRole("button", { name: "Reload app", exact: true })).toBeVisible();
  expect((await activeLibrary(page)).content_version).toBe(library.content_version);
  await expect.poll(async () => Object.keys(await cacheContents(page))).toContain(`cast-iron-shell-${nextShell}`);
  expect(Object.keys(await cacheContents(page))).toContain(`cast-iron-shell-${previousShell}`);

  // The header action opens the first box of Settings, in view and focused, and does not reload.
  await page.goto(`#/entry/${spell.id}`);
  await expect(update).toBeVisible();
  await page.evaluate(() => {
    (window as any).__castIronNoReload = true;
  });
  await update.click();
  await expect(page.getByRole("heading", { name: "Settings", exact: true, level: 1 })).toBeVisible();
  await expect(page.locator("#set-updates")).toBeFocused();
  expect(await page.evaluate(() => (window as any).__castIronNoReload)).toBe(true);
  await expect(page.getByRole("button", { name: "Reload app", exact: true })).toBeVisible();
  await page.getByRole("main").getByRole("link", { name: "About Cast Iron", exact: true }).click();
  await expect(shell).toHaveAttribute("data-build", previousShell);
  await expect(page.getByTestId("library-version")).toHaveAttribute("data-build", library.content_version);
  await expect(page.getByRole("button", { name: "Reload app", exact: true })).toBeVisible();

  // Reload applies it.
  await page.getByRole("button", { name: "Reload app", exact: true }).click();
  await waitReady(page);
  await expect(shell).toHaveAttribute("data-build", nextShell);
  await expect.poll(async () => Object.keys(await cacheContents(page))).not.toContain(`cast-iron-shell-${previousShell}`);
  expect(contentCaches(await cacheContents(page))).toEqual(cachesBefore);
  expect((await activeLibrary(page)).content_version).toBe(library.content_version);
  await goOffline(context, server);
  await page.getByRole("navigation", { name: "Primary" }).getByRole("link", { name: "Home", exact: true }).click();
  await waitHomeIdle(page);
  await page.reload();
  await waitReady(page);
  await homeStars(page).getByRole("link", { name: new RegExp(spell.title) }).click();
  await expect(page.getByRole("heading", { level: 1, name: spell.title, exact: true })).toBeVisible();
  await expect(page.locator(".bookmark-toggle")).toHaveAttribute("aria-pressed", "true");
});

test("App update waits when registration resolves during installation", async ({ page, server }) => {
  await installLibrary(page);
  await waitControlled(page);
  await page.goto("#/settings/about");
  await expect(page.getByTestId("app-update")).toHaveCount(0);

  // Publish after navigation so the browser's own navigation check cannot win the race.
  await page.exposeFunction("publishShell", () => server.shellVersion("already-installing"));
  await server.hook("index.html", "slow", { ms: 500 });
  // Deliver the real registration only after updatefound, while a shell file is still loading.
  await page.addInitScript(() => {
    const sw = navigator.serviceWorker;
    sw.register = async () => {
      const reg = await sw.ready;
      const found = new Promise<void>((resolve) => reg.addEventListener("updatefound", () => resolve(), { once: true }));
      await (window as any).publishShell();
      await reg.update();
      await found;
      (window as any).atRegistration = reg.installing?.state;
      return reg;
    };
  });
  await page.reload();
  await expect.poll(() => page.evaluate(() => (window as any).atRegistration)).toBe("installing");
  await expect(page.getByTestId("app-update").getByRole("button", { name: "Reload" })).toBeVisible();
  await expect(page.getByTestId("shell-version")).toHaveAttribute("data-build", distShellVersion());
  await expect(page.getByTestId("library-version")).toHaveAttribute("data-build", distManifest().content_version);
});

test("App update waits until Check now discovers a missed waiting worker", async ({ page, server }) => {
  // Listen before the app so neither engine delivers updatefound to the bridge.
  await page.addInitScript(() => {
    const sw = navigator.serviceWorker;
    const register = sw.register.bind(sw);
    sw.register = async (...args) => {
      const reg = await register(...args);
      reg.addEventListener("updatefound", (event) => event.stopImmediatePropagation());
      return reg;
    };
  });
  await installLibrary(page);
  await waitControlled(page);
  await page.goto("#/settings/about");
  await server.shellVersion("already-waiting");
  await page.evaluate(async () => {
    const reg = await navigator.serviceWorker.ready;
    await reg.update();
  });
  await expect.poll(() => page.evaluate(async () => (await navigator.serviceWorker.ready).waiting?.state)).toBe("installed");
  await expect(page.getByTestId("app-update")).toHaveCount(0);
  await page.getByRole("button", { name: "Check now" }).click();
  await expect(page.getByTestId("app-update").getByRole("button", { name: "Reload" })).toBeVisible();
  // The library is up to date and the app is not.
  await expect(page.getByTestId("update-status")).toHaveText("Checked today");
  await expect(page.getByTestId("app-check-status")).toBeEmpty();
});

test("App update waits for a successful shell download and reports failures separately", async ({ page, context, server, guard }) => {
  await installLibrary(page);
  await waitControlled(page);
  await page.goto("#/settings/about");
  const check = page.getByRole("button", { name: "Check now" });
  const status = page.getByTestId("update-status");
  const failedCheck = async () => {
    await check.click();
    await expect(status).toHaveText("Check failed. Couldn’t check for an app update. Reload this page while online and try again.");
    await expect(page.getByTestId("app-update")).toHaveCount(0);
    await expect(page.getByTestId("shell-version")).toHaveAttribute("data-build", distShellVersion());
  };
  guard.allow(/500 \(Internal Server Error\)|HTTP response code \(500\)/);
  await server.hook("sw.js", "status", { status: 500 });
  await failedCheck();
  await server.unhook("sw.js");
  await check.click();
  await expect(status).toHaveText("Up to date today");

  await context.setOffline(true);
  await expect(status).toHaveText("Offline. Checked today");
  await context.setOffline(false);
  await server.hook("content/manifest.json", "status", { status: 500 });
  await check.click();
  // The server's problem is not the reader's connection (#972).
  await expect(status).toHaveText("Check failed. Couldn’t check the library. The server has a problem. Try again later.");
  await server.unhook("content/manifest.json");

  await server.shellVersion("broken-shell");
  await server.hook("index.html", "status", { status: 500 });
  await failedCheck();
  await server.reset();

  // The old controller still serves the page even if this tab's registration fails.
  await page.addInitScript(() => {
    navigator.serviceWorker.register = async () => { throw new Error("registration unavailable"); };
  });
  await page.reload();
  await waitReady(page);
  await failedCheck();
});

test("App update waits after a failed download that keeps the shell hash, and the app still opens offline", async ({ page, context, server, guard }) => {
  await installLibrary(page);
  await waitControlled(page);
  await page.goto("#/settings/about");
  const shell = page.getByTestId("shell-version");
  const hash = distShellVersion();
  await expect(shell).toHaveAttribute("data-build", hash);
  const whole = await cacheContents(page);
  // A file that the browser lost. Every other file is reused, so only this one needs the server.
  await changeShellFile(page, "icons/icon-192.png", null);
  const before = await cacheContents(page);
  expect(before).not.toEqual(whole);
  const check = page.getByRole("button", { name: "Check now", exact: true });

  // A corpus-only release: sw.js has another date, so a new worker installs into the cache
  // that the active worker serves from.
  guard.allow(/500 \(Internal Server Error\)|HTTP response code \(500\)|status of 500/);
  await server.shellDate("2001-02-03");
  await server.hook("icons/icon-192.png", "status", { status: 500 });
  await check.click();
  await expect(page.getByTestId("update-status")).toContainText("Reload this page while online and try again.");
  expect(await cacheContents(page)).toEqual(before);

  await goOffline(context, server);
  await page.reload();
  await waitReady(page);
  await expect(shell).toHaveAttribute("data-build", hash);

  // The same update succeeds once every file arrives, and brings the lost file back.
  await goOnline(context, server);
  await server.unhook("icons/icon-192.png");
  await page.reload();
  await waitReady(page);
  await check.click();
  await page.getByTestId("app-update").getByRole("button", { name: "Reload app", exact: true }).click();
  await expect(shell).toContainText("3 Feb 2001");
  await expect(shell).toHaveAttribute("data-build", hash);
  // Cache.put moves a replaced entry to the end, so compare without the order.
  const sorted = (all: Record<string, string[]>) =>
    Object.fromEntries(Object.entries(all).map(([name, urls]) => [name, [...urls].sort()]));
  expect(sorted(await cacheContents(page))).toEqual(sorted(whole));

  // With every file in place, such a release downloads nothing but sw.js.
  await server.clearLog();
  await server.shellDate("2001-02-04");
  await check.click();
  await expect(page.getByTestId("app-update").getByRole("button", { name: "Reload app", exact: true })).toBeVisible();
  expect(await downloaded(server)).toEqual([]);
});

test("App update waits for the right bytes, and downloads only the files that changed or were damaged", async ({ page, server, guard }) => {
  await installLibrary(page);
  await waitControlled(page);
  await page.goto("#/settings/about");
  const check = page.getByRole("button", { name: "Check now", exact: true });
  const update = page.getByTestId("app-update");
  const icon = "icons/icon-192.png";
  await changeShellFile(page, icon, "damaged");

  // An icon with one wrong byte, then the page of an older version, as a server can still send
  // while a deployment spreads: the new worker refuses the update.
  guard.allow(/ServiceWorker|service ?worker|not the file of this app version/i);
  await server.shellVersion("reusing-shell");
  const refused = async () => {
    await check.click();
    await expect(page.getByTestId("update-status")).toContainText("Reload this page while online and try again.");
    await expect(update).toHaveCount(0);
    expect(Object.keys(await cacheContents(page))).not.toContain("cast-iron-shell-reusing-shell");
  };
  await server.hook(icon, "corrupt");
  await refused();
  await server.unhook(icon);
  await server.hook("index.html", "rewrite", { from: "/styles-", to: "/older-" });
  await refused();

  // Security software can add to a page on its way. The page is still the one of this version.
  await server.hook("index.html", "rewrite", { from: "</body>", to: "<!-- added on the way --></body>" });
  await server.clearLog();
  await check.click();
  await expect(update.getByRole("button", { name: "Reload app", exact: true })).toBeVisible();
  expect(await downloaded(server)).toEqual([icon, "index.html"]);
  const next = (await cacheContents(page))["cast-iron-shell-reusing-shell"];
  expect([...next].sort()).toEqual([...(await cacheContents(page))[`cast-iron-shell-${distShellVersion()}`]].sort());

  await update.getByRole("button", { name: "Reload app", exact: true }).click();
  await expect(page.getByTestId("shell-version")).toHaveAttribute("data-build", "reusing-shell");
  const stored = await page.evaluate(async (path) => {
    const cache = await caches.open("cast-iron-shell-reusing-shell");
    return Array.from(new Uint8Array(await (await cache.match(path))!.arrayBuffer()));
  }, icon);
  expect(Buffer.from(stored).equals(fs.readFileSync(path.join(DIST, icon)))).toBe(true);
});

test("App update waits for every file of a first install, and a failure leaves no shell cache", async ({ page, server, guard }) => {
  guard.allow(/500 \(Internal Server Error\)|HTTP response code \(500\)|status of 500|ServiceWorker|service ?worker/i);
  await server.hook("icons/icon-192.png", "status", { status: 500 });
  await page.goto("./");
  await expect.poll(async () => (await server.requests()).includes("index.html")).toBe(true);
  await expect.poll(() => page.evaluate(async () => !(await navigator.serviceWorker.getRegistration()))).toBe(true);
  expect(Object.keys(await cacheContents(page)).filter((name) => name.startsWith("cast-iron-shell-"))).toEqual([]);
});

test("App update waits without blocking the library check or a retry", async ({ page, server }) => {
  await installLibrary(page);
  await waitControlled(page);
  await page.goto("#/settings/about");
  await page.evaluate(async () => {
    const reg = await navigator.serviceWorker.ready;
    const update = reg.update.bind(reg);
    reg.update = () => {
      reg.update = update;
      return new Promise<ServiceWorkerRegistration>(() => {});
    };
  });
  const check = page.getByRole("button", { name: "Check now" });
  const status = page.getByTestId("update-status");
  await check.click();
  // The library has its answer while the app has none.
  await expect.poll(async () => (await storedMeta(page, "update_check"))?.last_checked).toBeGreaterThan(0);
  await expect(status).toHaveText("Checking…");
  await expect(status).toContainText("taking longer than expected", { timeout: 40_000 });
  await expect(check).toBeEnabled();
  await server.shellVersion("retried-shell");
  await check.click();
  await expect(page.getByTestId("app-update").getByRole("button", { name: "Reload" })).toBeVisible();
  await expect(status).toHaveText("Checked today");
});

test("App update waits alongside a remembered library and a resumable download", async ({ page, context, server }) => {
  test.setTimeout(300_000);
  // A real, separately hashed library with the shape of an older manifest.
  const old = buildUpdatedLibrary("EARLIER-LIBRARY");
  const next = distManifest();
  try {
    await fs.promises.writeFile(path.join(old.dir, "content/manifest.json"), JSON.stringify({
      ...old.manifest, corpus_tag: "v0.0.1", corpus_date: undefined,
    }));
    await server.overlay(old.dir);
    await installLibrary(page);
    await waitControlled(page);
    await page.goto("#/settings/about");
    const check = page.getByRole("button", { name: "Check now", exact: true });
    const automatic = page.getByRole("switch", { name: "Check for new rules daily" });
    await automatic.uncheck();
    await expect.poll(() => storedMeta(page, "auto_update_check")).toBe(false);
    await expect(page.getByTestId("library-version")).toHaveText("v0.0.1");
    await expect(page.getByTestId("app-update")).toHaveCount(0);

    await server.overlay(null);
    await server.shellVersion("firstnew-shell");
    await check.click();
    const reload = page.getByRole("button", { name: "Reload app" });
    const download = page.getByRole("button", { name: "Download library update" });
    const offer = page.getByTestId("library-update");
    await expect(reload).toHaveClass(/btn-primary/);
    await expect(page.getByTestId("app-update")).toContainText(/Released .* \(firstnew…\)/);
    await expect(download).toBeEnabled();
    await expect(download).not.toHaveClass(/btn-primary/);
    await expect(offer).toContainText(`${next.corpus_tag} is ready.`);

    await server.clearLog();
    await reload.click();
    await expect(page.getByTestId("shell-version")).toHaveAttribute("data-build", "firstnew-shell");
    await expect(offer).toContainText("Check now to download it.");
    await expect(offer).toContainText(`${next.corpus_tag} is ready.`);
    await expect(download).toHaveCount(0);
    expect((await server.requests()).filter(p => p.startsWith("content/"))).toEqual([]);

    // A second replacement lets us interrupt with the actual Reload app action.
    await server.shellVersion("othernew-shell");
    const slow = next.files.reduce((a, b) => a.bytes > b.bytes ? a : b);
    await server.hook(`content/${slow.path}`, "slow", { ms: 100 });
    await check.click();
    await expect(reload).toBeEnabled();
    await download.click();
    await expect(page.getByTestId("install-status")).toContainText("Downloading");
    await expect(page.locator("#update-library")).toBeFocused();
    await page.goto(`#/entry/${spell.id}`);
    await expect(page.getByRole("heading", { level: 1, name: spell.title, exact: true })).toBeVisible();
    await page.goto("#/settings/about");
    await expect(page.getByTestId("install-status")).toContainText("Downloading");
    await expect(download).toHaveCount(0);
    await expect(page.getByTestId("app-update")).toContainText("interrupts the download");
    const cache = `cast-iron-content-${next.content_version}`;
    await expect.poll(async () => (await cacheContents(page))[cache]?.length).toBeGreaterThan(0);
    // Exercise keyboard activation after Settings remounts. Check both ends of
    // the transition so a stale offer cannot pass as a second replacement.
    await expect(page.getByTestId("app-update")).toContainText("othernew…");
    await expect.poll(() => page.evaluate(async () =>
      (await navigator.serviceWorker.ready).waiting?.state)).toBe("installed");
    // Simulate one activation request that never changes the controller.
    // The reader can retry without losing the download or rechecking the offer.
    await page.evaluate(() => {
      const post = ServiceWorker.prototype.postMessage;
      ServiceWorker.prototype.postMessage = function (message, ...rest: any[]) {
        if (message?.type === "SKIP_WAITING") {
          ServiceWorker.prototype.postMessage = post;
          return;
        }
        Reflect.apply(post, this, [message, ...rest]);
      };
    });
    await reload.click();
    await expect(page.getByTestId("app-check-status")).toContainText("Waiting for the new app");
    await expect(reload).toBeDisabled();
    await expect(page.getByTestId("app-check-status")).toContainText("Try Reload app again", { timeout: 20_000 });
    await reload.focus();
    await expect(reload).toBeFocused();
    await reload.press("Enter");
    await expect(page.getByTestId("shell-version")).toHaveAttribute("data-build", "othernew-shell");
    await expect(page.getByTestId("update-paused")).toContainText(/Update paused · [1-9]/);
    expect((await activeLibrary(page)).content_version).toBe(old.version);
    await server.unhook(`content/${slow.path}`);
    await server.clearLog();
    const kept = (await cacheContents(page))[cache];
    // Keep the recheck in flight until the reader leaves Settings. Resuming
    // must not require the reader to come back and mount the download panel.
    await page.evaluate(() => {
      const fetch = window.fetch.bind(window);
      window.fetch = async (url, init) => {
        if (String(url).endsWith("content/manifest.json")) {
          window.fetch = fetch;
          await new Promise<void>(resolve => window.addEventListener("release-manifest", () => resolve(), { once: true }));
        }
        return fetch(url, init);
      };
    });
    await page.getByRole("button", { name: "Resume" }).click();
    await expect(page.locator("#update-library")).toBeFocused();
    await page.goto(`#/entry/${spell.id}`);
    await expect(page.getByRole("heading", { level: 1, name: spell.title, exact: true })).toBeVisible();
    expect((await server.requests()).some(p => p.startsWith(`content/${next.content_version}/`))).toBe(false);
    await page.evaluate(() => window.dispatchEvent(new Event("release-manifest")));
    await expect.poll(async () => (await activeLibrary(page)).content_version, { timeout: 120_000 }).toBe(next.content_version);
    await page.goto("#/settings/about");
    await expect(page.getByTestId("library-version")).toHaveAttribute("data-build", next.content_version, { timeout: 120_000 });
    const fetched = (await server.requests()).filter(p => p.startsWith(`content/${next.content_version}/`));
    expect(fetched).toHaveLength(next.files.length - kept.length);
    await goOffline(context, server);
    await page.reload();
    await waitReady(page);
    await expect(page.getByTestId("shell-version")).toHaveAttribute("data-build", "othernew-shell");
    await expect(page.getByTestId("library-version")).toHaveAttribute("data-build", next.content_version);
    await expect(automatic).not.toBeChecked();
    await expect(check).toBeDisabled();
  } finally {
    old.cleanup();
  }
});

test("App update waits for fresh consent when Resume discovers a replacement library", async ({ page, server }) => {
  const other = buildNewerManifest();
  try {
    await installLibrary(page);
    await waitControlled(page);
    await waitHomeIdle(page);
    const version = "v1111111111111111";
    await writeMeta(page, "auto_update_check", false);
    await writeMeta(page, "pending_install", { content_version: version, started_at: Date.now(), files_total: 12 });
    await writeMeta(page, "update_check", { last_checked: Date.now(), known_version: version, known_bytes: 5000 });
    await page.reload();
    await waitReady(page);
    await server.overlay(other.dir);
    await page.goto("#/settings/about");
    await page.getByRole("button", { name: "Resume" }).press("Enter");
    await expect(page.getByRole("button", { name: "Download library update" })).toBeEnabled();
    await expect(page.locator("#update-library")).toBeFocused();
    await expect(page.getByTestId("library-update")).toContainText("This is another version than the one that was paused.");
    expect(await storedMeta(page, "pending_install")).toBeNull();
    expect((await server.requests()).filter(p => p.startsWith(`content/${other.version}/`))).toEqual([]);
  } finally {
    other.cleanup();
  }
});

/** The disclosures of both rows that are not inside another one, by the text of their summary. */
const notesNames = (page: Page) =>
  page.locator(".settings-page .release-notes:not(.release-notes .release-notes) > summary");
const libraryOnly = "Only the rules library changed.";
const appRow = (page: Page) => page.locator("section[aria-labelledby=about-app]");
const libraryRow = (page: Page) => page.locator("section[aria-labelledby=about-library]");

test("Release notes of the installed app and library show offline, and Diagnostics and the report name the build", async ({ page, context, server }) => {
  const [current, ...earlier] = distNotes();
  const manifest = distManifest();
  const library = manifest.releases!;
  expect(current.version).toBe(distRelease());
  expect(library[0].version).toBe(manifest.corpus_tag);

  await installLibrary(page);
  await waitControlled(page);
  await goOffline(context, server);
  await page.reload();
  await waitReady(page);
  await page.goto("#/settings/about");
  await expect(notesNames(page)).toHaveText([`What’s new in ${current.version}`, `What’s new in ${library[0].version}`]);

  // Closed at first, a full touch target, and opened by the keyboard.
  const summary = appRow(page).getByText(`What’s new in ${current.version}`, { exact: true });
  // Restrict the check to this release. Earlier releases can have the same fallback.
  const first = appRow(page).locator(".release-notes > summary + p, .release-notes > summary + ul > li").first();
  await expect(first).toBeHidden();
  const target = appRow(page).locator(".release-notes > summary").first();
  expect((await target.boundingBox())!.height).toBeGreaterThanOrEqual(44);
  await target.focus();
  await page.keyboard.press("Enter");
  await expect(first).toBeVisible();
  await expect(first).toHaveText(current.notes[0] ?? libraryOnly);
  await expect(summary).toBeVisible();

  const older = appRow(page).getByText("Earlier app releases", { exact: true });
  await expect(appRow(page).getByRole("heading", { level: 3 })).toHaveCount(0);
  await older.click();
  await expect(appRow(page).getByRole("heading", { level: 3 })).toHaveText(earlier.map((r) => new RegExp(`^${r.version} · `)));
  const previous = appRow(page).locator("h3:first-of-type + p, h3:first-of-type + ul > li").first();
  await expect(previous).toBeVisible();
  await expect(previous).toHaveText(earlier[0].notes[0] ?? libraryOnly);

  await libraryRow(page).getByText(`What’s new in ${library[0].version}`, { exact: true }).click();
  await expect(libraryRow(page).getByRole("listitem").first()).toHaveText(library[0].notes[0]);

  const hash = distShellVersion();
  await page.goto("#/settings");
  const report = page.locator("section[aria-labelledby=set-help]").getByRole("link", { name: /Report a problem/ });
  await expect.poll(async () => new URL((await report.getAttribute("href"))!).searchParams.get("app-version"))
    .toBe(`${current.version} (${hash})`);
  await page.goto("#/settings/diagnostics");
  await expect(page.locator("pre").first()).toContainText(new RegExp(`app: ${current.version} · .*${hash.slice(0, 8)}`));
});

// #666: nothing that arrives late may move a row under a reader's finger.
test("Release notes of the installed app do not move the sections below when they arrive", async ({ page }) => {
  await installLibrary(page);
  await waitControlled(page);
  await page.setViewportSize({ width: 390, height: 844 });
  // Hold the page's look into the shell cache until the test releases it.
  await page.addInitScript(() => {
    const gate = new Promise<void>((resolve) => { (window as any).__releaseNotes = resolve; });
    const has = CacheStorage.prototype.has;
    CacheStorage.prototype.has = async function (name: string) {
      if (name.startsWith("cast-iron-shell-")) await gate;
      return has.call(this, name);
    };
  });
  await page.goto("#/settings/about");
  await page.reload();
  await waitReady(page);
  const below = page.getByRole("heading", { level: 2, name: "Rules library", exact: true });
  const top = () => below.evaluate((el) => el.getBoundingClientRect().top + window.scrollY);
  await expect(page.getByTestId("shell-version")).toHaveText("Checking…");
  await expect(page.getByTestId("library-entries")).toBeVisible();
  await expect(appRow(page).locator("summary")).toBeHidden();
  const waiting = await top();
  await page.evaluate(() => (window as any).__releaseNotes());
  await expect(appRow(page).getByText(`What’s new in ${distRelease()}`, { exact: true })).toBeVisible();
  expect(await top()).toBeCloseTo(waiting, 0);
});

test("Release notes of a waiting app update list every skipped release before Reload, without a request", async ({ page, server }) => {
  await installLibrary(page);
  await waitControlled(page);
  await page.goto("#/settings/about");
  await expect(notesNames(page)).toHaveCount(2);
  const installed = distNotes();
  await server.shellRelease("skipped-shell", "99.2.0", [
    { version: "99.2.0", date: "2030-02-03", notes: ["A new tool."] },
    { version: "99.1.1", date: "2030-01-02", notes: [] },
    ...installed,
  ]);
  await page.getByRole("button", { name: "Check now", exact: true }).click();
  const update = page.getByTestId("app-update");
  await expect(update).toContainText(`99.2.0 is ready. You have ${distRelease()}.`);
  // The number says which update it is, so the hash stays out of the row.
  await expect(update).not.toContainText("skipped-");

  await expect(page.getByTestId("update-status")).toHaveText("Checked today");
  await server.clearLog();
  await page.getByRole("button", { name: "What changes in 2 app releases", exact: true }).click();
  const sheet = page.getByRole("dialog", { name: "What changes in 2 app releases" });
  await expect(sheet.getByRole("heading", { level: 3 })).toHaveText(["99.2.0 · 3 Feb 2030", "99.1.1 · 2 Jan 2030"]);
  await expect(sheet.getByRole("listitem")).toHaveText(["A new tool."]);
  // The headings and list above exclude older app notes. A library-only install
  // must not add a second copy of the skipped release's fallback either.
  await expect(sheet.getByText(libraryOnly, { exact: true })).toHaveCount(1);
  await sheet.getByRole("button", { name: "Close", exact: true }).click();
  await expect(update.getByRole("button", { name: "Reload app", exact: true })).toBeVisible();
  expect(await server.requests()).toEqual([]);

  await update.getByRole("button", { name: "Reload app", exact: true }).click();
  await expect(page.getByTestId("shell-version")).toContainText("99.2.0 · ");
  await expect(notesNames(page).first()).toHaveText("What’s new in 99.2.0");
});

test("Release notes of a library update stay with the offer after a reload, offline and while it is paused", async ({ page, context, server }) => {
  const next = buildNewerManifest();
  try {
    const current = distManifest().releases!;
    fs.writeFileSync(path.join(next.dir, "content/manifest.json"), JSON.stringify({
      ...next.manifest,
      corpus_tag: "v99.0.2",
      corpus_date: "2030-02-01",
      releases: [
        { version: "v99.0.2", date: "2030-02-01", notes: ["New rules."] },
        { version: "v99.0.1", date: "2030-01-01", notes: ["Older new rules."] },
        ...current,
      ],
    }));
    await installLibrary(page);
    await waitControlled(page);
    await page.goto("#/settings/about");
    await server.overlay(next.dir);
    await server.clearLog();
    await page.getByRole("button", { name: "Check now", exact: true }).click();
    const offer = page.getByTestId("library-update");
    const title = "What changes in 2 library releases";
    const sheet = page.getByRole("dialog", { name: title });
    const expectNotes = async () => {
      await page.getByRole("button", { name: title, exact: true }).click();
      await expect(sheet.getByRole("heading", { level: 3 })).toHaveText(["v99.0.2 · 1 Feb 2030", "v99.0.1 · 1 Jan 2030"]);
      await expect(sheet.getByRole("listitem")).toHaveText(["New rules.", "Older new rules."]);
      await sheet.getByRole("button", { name: "Close", exact: true }).click();
      await expect(offer.getByText(SAME_RULES)).toHaveCount(0);
    };
    await expect(offer.getByRole("button", { name: "Download library update" })).toBeVisible();
    await expectNotes();
    expect((await server.requests()).filter((p) => p.startsWith("content/"))).toEqual(["content/manifest.json"]);

    // The record of the check answers after a reload, without a connection.
    await goOffline(context, server);
    await page.reload();
    await waitReady(page);
    await expectNotes();

    // A download that an earlier visit left behind offers Resume, with the same notes.
    await writeMeta(page, "pending_install", { content_version: next.version, started_at: Date.now(), files_total: 12 });
    await page.reload();
    await waitReady(page);
    await expect(offer.getByRole("button", { name: "Resume" })).toBeVisible();
    await expectNotes();
  } finally {
    next.cleanup();
  }
});

const SAME_RULES = "The rules are the same. They were prepared again for new features.";

test("A library update with the same rules says why it exists, also after a reload offline", async ({ page, context, server }) => {
  // A newer library under the installed tag, as when only its preparation changed.
  const next = buildNewerManifest();
  try {
    expect(next.manifest.corpus_tag).toBeTruthy();
    await installLibrary(page);
    await waitControlled(page);
    await page.goto("#/settings/about");
    await server.overlay(next.dir);
    await page.getByRole("button", { name: "Check now", exact: true }).click();
    const offer = page.getByTestId("library-update");
    await expect(offer.getByText(SAME_RULES, { exact: true })).toBeVisible();
    await expect(page.getByRole("button", { name: /^What changes/ })).toHaveCount(0);

    await goOffline(context, server);
    await page.reload();
    await waitReady(page);
    await expect(offer.getByText(SAME_RULES, { exact: true })).toBeVisible();
  } finally {
    next.cleanup();
  }
});

test("Release notes and their headings are left out for an older worker, library and stored check", async ({ page, server }) => {
  const old = buildNewerManifest();
  try {
    // The library and the worker as v1.0.0 published them: no notes and no app version.
    const { releases, ...manifest } = distManifest();
    expect(releases).toBeTruthy();
    fs.writeFileSync(path.join(old.dir, "content/manifest.json"), JSON.stringify(manifest));
    await server.overlay(old.dir);
    await server.shellRelease(distShellVersion(), null, []);
    await installLibrary(page);
    await waitControlled(page);
    // v1.0.0 stored an offer without notes.
    await writeMeta(page, "auto_update_check", false);
    await writeMeta(page, "update_check", { last_checked: Date.now(), known_version: "v1111111111111111", known_bytes: 5000, known_label: "v99.0.0" });
    await page.goto("#/settings/about");
    await page.reload();
    await waitReady(page);
    const hash = distShellVersion().slice(0, 8);
    await expect(page.getByTestId("shell-version")).toHaveText(new RegExp(`^Released .* \\(${hash}…\\)$`));
    await expect(page.getByTestId("library-update")).toContainText("v99.0.0");
    await expect(page.locator(".settings-page details")).toHaveCount(0);
    await expect(page.locator(".settings-page h3")).toHaveCount(0);
  } finally {
    old.cleanup();
  }
});
