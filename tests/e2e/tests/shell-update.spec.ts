import { test, expect, corpusLabel, distManifest, distShellVersion, goOffline } from "./fixtures";
import { activeLibrary, cacheContents, contentCaches, corpusEntry, installLibrary, waitControlled, waitHomeIdle, waitReady } from "./helpers";

const spell = corpusEntry("spell", "Fireball");
const UPDATE_NAME = "App update ready. Open Settings";

test("App update waits for reload and keeps the installed library and Home bookmarks", async ({ page, context, server }) => {
  await installLibrary(page);
  await waitControlled(page);
  await page.goto(`#/entry/${spell.id}`);
  await page.locator(".bookmark-toggle").click();
  await expect(page.locator(".bookmark-toggle")).toHaveAttribute("aria-pressed", "true");
  await page.goto("#/settings");
  const shell = page.getByTestId("shell-version");
  await expect(shell).not.toHaveText(/Checking|Not available/);
  const previousShell = distShellVersion();
  await expect(shell).toContainText(`(${previousShell.slice(0, 8)}…)`);
  const previousLabel = corpusLabel(distManifest());
  const library = await activeLibrary(page);
  const cachesBefore = contentCaches(await cacheContents(page));
  const nextShell = `e2e-next-${previousShell}`;

  // On a reading screen: the indicator must not push the article down.
  await page.goto(`#/entry/${spell.id}`);
  await expect(page.getByRole("heading", { name: spell.title, exact: true, level: 1 })).toBeVisible();
  const mainTop = (await page.locator("main").boundingBox())!.y;

  // Start the update through the app's own control, as a user would.
  await server.shellVersion(nextShell);
  await page.goto("#/settings");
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
  await page.goto("#/settings");
  await expect(shell).toContainText(`(${previousShell.slice(0, 8)}…)`);
  await expect(page.getByTestId("library-version")).toHaveText(previousLabel);
  // Settings keeps its own reload row.
  const settingsRow = page.getByTestId("app-update");
  await expect(settingsRow).toContainText("Update ready");
  await expect(settingsRow.getByRole("button", { name: "Reload", exact: true })).toBeVisible();
  expect((await activeLibrary(page)).content_version).toBe(library.content_version);
  await expect.poll(async () => Object.keys(await cacheContents(page))).toContain(`cast-iron-shell-${nextShell}`);
  expect(Object.keys(await cacheContents(page))).toContain(`cast-iron-shell-${previousShell}`);

  // The header action opens Settings → Version & updates, in view and focused, and does not reload.
  await page.goto(`#/entry/${spell.id}`);
  await expect(update).toBeVisible();
  await page.evaluate(() => {
    (window as any).__castIronNoReload = true;
  });
  await update.click();
  await expect(page.getByRole("heading", { name: "Settings", exact: true, level: 1 })).toBeVisible();
  await expect(page.locator("#set-updates")).toBeFocused();
  await expect(page.getByRole("heading", { name: "Version & updates", exact: true })).toBeVisible();
  expect(await page.evaluate(() => (window as any).__castIronNoReload)).toBe(true);
  await expect(shell).toContainText(`(${previousShell.slice(0, 8)}…)`);
  await expect(page.getByTestId("library-version")).toHaveText(previousLabel);
  await expect(page.getByRole("button", { name: "Reload", exact: true })).toBeVisible();

  // Reload in Settings applies it.
  await page.getByRole("button", { name: "Reload", exact: true }).click();
  await waitReady(page);
  await expect(page.getByTestId("shell-version")).toContainText(`(${nextShell.slice(0, 8)}…)`);
  await expect.poll(async () => Object.keys(await cacheContents(page))).not.toContain(`cast-iron-shell-${previousShell}`);
  expect(contentCaches(await cacheContents(page))).toEqual(cachesBefore);
  expect((await activeLibrary(page)).content_version).toBe(library.content_version);
  await goOffline(context, server);
  await page.getByRole("navigation", { name: "Primary" }).getByRole("link", { name: "Home", exact: true }).click();
  await waitHomeIdle(page);
  await page.reload();
  await waitReady(page);
  await page.locator(".home-bookmarks").getByRole("link", { name: new RegExp(spell.title) }).click();
  await expect(page.getByRole("heading", { level: 1, name: spell.title, exact: true })).toBeVisible();
  await expect(page.locator(".bookmark-toggle")).toHaveAttribute("aria-pressed", "true");
});

test("App update waits when registration resolves during installation", async ({ page, server }) => {
  await installLibrary(page);
  await waitControlled(page);
  await page.goto("#/settings");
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
  await expect(page.getByTestId("shell-version")).toContainText(distShellVersion().slice(0, 8));
  await expect(page.getByTestId("library-version")).toHaveText(corpusLabel(distManifest()));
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
  await page.goto("#/settings");
  await server.shellVersion("already-waiting");
  await page.evaluate(async () => {
    const reg = await navigator.serviceWorker.ready;
    await reg.update();
  });
  await expect.poll(() => page.evaluate(async () => (await navigator.serviceWorker.ready).waiting?.state)).toBe("installed");
  await expect(page.getByTestId("app-update")).toHaveCount(0);
  await page.getByRole("button", { name: "Check now" }).click();
  await expect(page.getByTestId("app-update").getByRole("button", { name: "Reload" })).toBeVisible();
  await expect(page.getByTestId("update-status")).toHaveText("The library is up to date.");
  await expect(page.getByTestId("app-check-status")).toBeEmpty();
});

test("App update waits for a successful shell download and reports failures separately", async ({ page, server, guard }) => {
  await installLibrary(page);
  await waitControlled(page);
  await page.goto("#/settings");
  const check = page.getByRole("button", { name: "Check now" });
  const app = page.getByTestId("app-check-status");
  const failedCheck = async () => {
    await check.click();
    await expect(app).toContainText("Reload this page while online and try again.");
    await expect(page.getByTestId("update-status")).toHaveText("The library is up to date.");
    await expect(page.getByTestId("app-update")).toHaveCount(0);
    await expect(page.getByTestId("shell-version")).toContainText(distShellVersion().slice(0, 8));
  };
  guard.allow(/500 \(Internal Server Error\)|HTTP response code \(500\)/);
  await server.hook("sw.js", "status", { status: 500 });
  await failedCheck();
  await server.unhook("sw.js");
  await check.click();
  await expect(app).toHaveText("No app update found.");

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

test("App update waits without blocking the library check or a retry", async ({ page, server }) => {
  await installLibrary(page);
  await waitControlled(page);
  await page.goto("#/settings");
  await page.evaluate(async () => {
    const reg = await navigator.serviceWorker.ready;
    const update = reg.update.bind(reg);
    reg.update = () => {
      reg.update = update;
      return new Promise<ServiceWorkerRegistration>(() => {});
    };
  });
  const check = page.getByRole("button", { name: "Check now" });
  const app = page.getByTestId("app-check-status");
  await check.click();
  await expect(page.getByTestId("update-status")).toHaveText("The library is up to date.");
  await expect(app).toHaveText("Checking the app…");
  await expect(app).toContainText("taking longer than expected", { timeout: 40_000 });
  await expect(check).toBeEnabled();
  await server.shellVersion("retried-shell");
  await check.click();
  await expect(page.getByTestId("app-update").getByRole("button", { name: "Reload" })).toBeVisible();
  await expect(app).toBeEmpty();
});
