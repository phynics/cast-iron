import { test, expect, goOffline, type BrowserContext, type Page } from "./fixtures";
import { installLibrary, storedMeta, waitControlled, waitReady, afterRouteFrame } from "./helpers";

// The header Install button and the Settings install option. Real browsers fire
// `beforeinstallprompt` on their own terms, so these tests dispatch a fake one that has the same
// shape: `prompt()` and `userChoice`. The app must hold such an event even when it arrives
// before the app has started.

const INSTALL_NAME = "Install Cast Iron as an app";
const UPDATE_NAME = "App update ready. Open Settings";
const IOS_SAFARI =
  "Mozilla/5.0 (iPhone; CPU iPhone OS 17_4 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/17.4 Mobile/15E148 Safari/604.1";

/** Dispatches a fake `beforeinstallprompt` on the page. `window.__installPrompts` counts `prompt()` calls. */
function dispatchFakePrompt() {
  const w = window as any;
  w.__installPrompts ??= 0;
  const event: any = new Event("beforeinstallprompt", { cancelable: true });
  event.prompt = async () => {
    w.__installPrompts += 1;
  };
  event.userChoice = Promise.resolve({ outcome: "accepted", platform: "web" });
  window.dispatchEvent(event);
}

/** Script text that fires the fake event as soon as the document is parsed, before the app starts. */
const EARLY_PROMPT = { content: `document.addEventListener("DOMContentLoaded", ${dispatchFakePrompt.toString()});` };
const firePromptEarly = (target: BrowserContext | Page) => target.addInitScript(EARLY_PROMPT);

const headerButton = (page: Page) => page.locator("header.app-header").getByRole("button", { name: INSTALL_NAME });
const launches = (page: Page) => page.evaluate(() => localStorage.getItem("cast-iron.launches"));

test("Header Install button prompts the browser and then goes away", async ({ page, context }) => {
  await firePromptEarly(context);
  await installLibrary(page);

  const button = headerButton(page);
  await expect(button).toBeVisible();
  await expect(button).toContainText("Install");
  expect(await launches(page)).toBe("1");

  await button.click();
  await expect.poll(() => page.evaluate(() => (window as any).__installPrompts)).toBe(1);
  // The browser's prompt works once, so the button must not stay as a dead control.
  await expect(button).toHaveCount(0);
});

test("The header button is reachable with Tab and named for screen readers", async ({ page, context, browserName }) => {
  await firePromptEarly(context);
  await installLibrary(page);
  await expect(headerButton(page)).toBeVisible();

  // WebKit on macOS uses Option-Tab to include buttons in sequential navigation.
  const tabKey = browserName === "webkit" ? "Alt+Tab" : "Tab";
  await page.locator("body").click({ position: { x: 1, y: 1 } });
  let focused = "";
  for (let i = 0; i < 20 && focused !== INSTALL_NAME; i++) {
    await page.keyboard.press(tabKey);
    focused = await page.evaluate(() => document.activeElement?.getAttribute("aria-label") ?? "");
  }
  expect(focused).toBe(INSTALL_NAME);
  // It sits after the primary navigation in the tab order.
  const order = await page.evaluate(() => {
    const items = [...document.querySelectorAll<HTMLElement>("header.app-header a, header.app-header button, header.app-header input")];
    return items.map((el) => el.getAttribute("aria-label") ?? el.className);
  });
  expect(order.indexOf(INSTALL_NAME)).toBeGreaterThan(order.lastIndexOf("nav-link"));
  await page.keyboard.press("Enter");
  await expect.poll(() => page.evaluate(() => (window as any).__installPrompts)).toBe(1);
});

test("The Offline mark and the header action are not pills, and the masthead does not wrap", async ({ page, context, server }) => {
  await firePromptEarly(context);
  await installLibrary(page);
  await waitControlled(page);
  const button = headerButton(page);
  await expect(button).toBeVisible();
  await goOffline(context, server);

  const mark = page.locator("header.app-header .offline-mark");
  await expect(mark).toBeVisible();
  await expect(mark).toContainText("Offline. Everything here still works");
  const markStyle = await mark.evaluate((el) => {
    const css = getComputedStyle(el);
    return { border: css.borderTopWidth, radius: css.borderRadius, cursor: css.cursor, tabbable: el.tabIndex };
  });
  expect(markStyle.border).toBe("0px");
  expect(markStyle.radius).not.toBe("999px");
  expect(markStyle.cursor).not.toBe("pointer");
  expect(markStyle.tabbable).toBe(-1);

  const buttonStyle = await button.evaluate((el) => {
    const css = getComputedStyle(el);
    return { radius: css.borderRadius, animation: css.animationName, border: css.borderTopWidth };
  });
  expect(buttonStyle.radius).not.toBe("999px");
  expect(buttonStyle.animation).toBe("none");
  expect(buttonStyle.border).toBe("0px");

  // Both are shown: the brand, the nav, the search icon, the action and the mark share one row.
  // Below 64rem (1024 px) the action and the mark are glyphs only; their accessible names stay.
  for (const width of [768, 1024, 1280]) {
    await page.setViewportSize({ width, height: 800 });
    await expect(button, `${width}px`).toBeVisible();
    await expect(mark, `${width}px`).toContainText("Offline. Everything here still works");
    const labelShown = await page.locator(".header-action-label").isVisible();
    const textShown = await page.locator(".offline-text").evaluate((el) => el.getBoundingClientRect().width > 2);
    expect(labelShown, `${width}px label`).toBe(width >= 1024);
    expect(textShown, `${width}px mark text`).toBe(width >= 1024);
    const box = (await button.boundingBox())!;
    expect(Math.round(box.width), `${width}px target`).toBeGreaterThanOrEqual(44);
    expect(Math.round(box.height), `${width}px target`).toBeGreaterThanOrEqual(44);
    const header = page.locator("header.app-header");
    const rows = await header.evaluate((el) => {
      const tops = [...el.querySelectorAll<HTMLElement>(".brand, nav, .header-search-btn, .header-action-btn, .offline-mark")].map(
        (child) => Math.round(child.getBoundingClientRect().top + child.getBoundingClientRect().height / 2),
      );
      return Math.max(...tops) - Math.min(...tops);
    });
    expect(rows, `${width}px`).toBeLessThanOrEqual(2);
    const navRows = await page.locator("header.app-header nav").evaluate((nav) => new Set([...nav.children].map((c) => Math.round(c.getBoundingClientRect().top))).size);
    expect(navRows, `${width}px nav`).toBe(1);
  }
});

test("An installed app shows no header button and Settings says so", async ({ page, context }) => {
  await installLibrary(page);

  // Both ways of running as an installed app. A fresh page per way, in the same installed library.
  const ways: [string, () => void][] = [
    ["navigator.standalone", () => Object.defineProperty(navigator, "standalone", { value: true })],
    [
      "display-mode",
      () => {
        const real = window.matchMedia.bind(window);
        window.matchMedia = (query: string) =>
          /display-mode:\s*standalone/.test(query)
            ? ({ matches: true, media: query, onchange: null, addEventListener() {}, removeEventListener() {}, addListener() {}, removeListener() {}, dispatchEvent: () => false } as MediaQueryList)
            : real(query);
      },
    ],
  ];
  for (const [name, setup] of ways) {
    const installed = await context.newPage();
    await installed.addInitScript(setup);
    await firePromptEarly(installed);
    await installed.goto("#/settings");
    await waitReady(installed);
    await expect(installed.getByRole("heading", { name: "Settings" })).toBeVisible();
    await expect(installed.getByTestId("app-install"), name).toContainText("Installed as an app");
    await expect(headerButton(installed), name).toHaveCount(0);
    await expect(installed.getByRole("button", { name: "Install app" }), name).toHaveCount(0);
    await installed.close();
  }
});

test("The header button lasts five launches, and Settings keeps offering install", async ({ page, context }) => {
  await firePromptEarly(context);
  await installLibrary(page);
  expect(await launches(page)).toBe("1");
  // The first launch starts the automatic update check (#206), which records its answer when the
  // manifest fetch settles. Leaving the page before that aborts the fetch, and WebKit reports an
  // aborted same-origin fetch as the page error "... content/manifest.json due to access control
  // checks." (#477). The app handles the fetch's rejection, so no app code can hide that report.
  // With the record stored, the daily limit means no later page in this test fetches the manifest.
  await expect.poll(() => storedMeta(page, "update_check")).not.toBeNull();

  // A reload is the same session, so it does not count again.
  await page.reload();
  await waitReady(page);
  expect(await launches(page)).toBe("1");
  await page.goto("#/settings");
  await expect(page.getByRole("heading", { level: 1, name: "Settings" })).toBeVisible();
  await page.goto("#/");
  expect(await launches(page)).toBe("1");
  await expect(headerButton(page)).toBeVisible();

  // Launches 2 to 6 are fresh sessions: a new page has an empty sessionStorage.
  for (let launch = 2; launch <= 6; launch++) {
    const next = await context.newPage();
    await next.goto("./");
    await waitReady(next);
    expect(await launches(next), `launch ${launch}`).toBe(String(launch));
    if (launch <= 5) {
      await expect(headerButton(next), `launch ${launch}`).toBeVisible();
      await next.close();
      continue;
    }
    // The sixth launch has no header button, but Settings still offers installing.
    await expect(headerButton(next)).toHaveCount(0);
    await next.goto("#/settings");
    await expect(next.getByText("for full-screen reading and an icon on your device")).toBeVisible();
    // The Storage section sits below Install (#666), so its late answers cannot move Install and a
    // click needs no wait. Keep the wait as a guard: this test is about the prompt.
    await expect(next.getByTestId("storage-persisted")).not.toHaveText("Checking…");
    await expect(next.getByTestId("storage-usage")).not.toHaveText("Checking…");
    await next.getByRole("button", { name: "Install app" }).click();
    await expect.poll(() => next.evaluate(() => (window as any).__installPrompts)).toBe(1);
  }
});

// #666: the persistence check resolves late (close to a second in WebKit), and the Storage rows grow
// and a "Request persistent storage" button appears. Storage sits below Install so that nothing it
// shows can move Install under a reader's finger. The test holds the answers, so a later reorder of
// Settings that puts a late section above Install fails here.
for (const granted of [false, true]) {
  test(`Install does not move when the persistence check answers ${granted ? "granted" : "not granted"}`, async ({ page, context }) => {
    await firePromptEarly(context);
    await installLibrary(page);
    // The first launch starts the update check; let it record its answer before the page closes (#477).
    await expect.poll(() => storedMeta(page, "update_check")).not.toBeNull();

    // A later page holds the browser's storage answers until the test releases them.
    await context.addInitScript(`(() => {
      let release;
      const gate = new Promise((resolve) => { release = resolve; });
      window.__releaseStorage = () => release();
      const storage = navigator.storage;
      if (!storage) return; // an opaque page such as about:blank has no storage
      const estimate = storage.estimate.bind(storage);
      storage.persisted = async () => { await gate; return ${granted}; };
      storage.estimate = async () => { await gate; return estimate(); };
    })();`);
    const next = await context.newPage();
    await next.goto("./#/settings");
    await waitReady(next);

    const install = next.getByRole("button", { name: "Install app" });
    await expect(install).toBeVisible();
    await expect(next.getByTestId("storage-persisted")).toHaveText("Checking…");
    await expect(next.getByTestId("storage-usage")).toHaveText("Checking…");
    const checking = await install.boundingBox();
    expect(checking).not.toBeNull();
    const storageHead = await next.getByRole("heading", { name: "Storage", level: 2 }).boundingBox();
    expect(storageHead!.y).toBeGreaterThan(checking!.y);

    await next.evaluate(() => (window as any).__releaseStorage());
    await expect(next.getByTestId("storage-persisted")).not.toHaveText("Checking…");
    await expect(next.getByTestId("storage-usage")).not.toHaveText("Checking…");
    // Wait for the layout to settle, then compare.
    await afterRouteFrame(next);
    const resolved = await install.boundingBox();
    expect(resolved).not.toBeNull();
    expect(resolved!.y).toBeCloseTo(checking!.y, 0);

    // The button is in the page only while storage is not granted.
    const request = next.getByRole("button", { name: "Request persistent storage" });
    await expect(request).toHaveCount(granted ? 0 : 1);
    await next.close();
  });
}

test("A browser without an install option gets only a hint in Settings", async ({ page }) => {
  await installLibrary(page);
  await expect(headerButton(page)).toHaveCount(0);
  await page.goto("#/settings");
  await expect(page.getByTestId("app-install")).toHaveText("Your browser's menu may offer Install or Add to Home Screen.");
  await expect(page.getByRole("button", { name: "Install app" })).toHaveCount(0);
});

// #683: the first worker of a profile takes over by itself, so it is never an update. WebKit can
// report its `installed` step after the page has a controller, which once latched "update ready"
// and hid Install. The window below covers that late step.
test("A first install never offers an app update", async ({ page, context }) => {
  await firePromptEarly(context);
  await installLibrary(page);
  await waitControlled(page);
  // Wait until no worker is waiting, so an update that would be offered has already appeared.
  // A stuck waiting worker fails here after 5 s instead of passing silently.
  await page.waitForFunction(
    async () => !(await navigator.serviceWorker.getRegistration())?.waiting,
    undefined,
    { timeout: 5_000 },
  );
  await expect(page.locator("header.app-header").getByRole("button", { name: UPDATE_NAME })).toHaveCount(0);
  await expect(headerButton(page)).toBeVisible();
});

test("When an app update is ready, only the Update button shows", async ({ page, context, server }) => {
  await firePromptEarly(context);
  await installLibrary(page);
  await waitControlled(page);
  await expect(headerButton(page)).toBeVisible();

  await page.goto("#/settings");
  const shell = page.getByTestId("shell-version");
  await expect(shell).not.toHaveText(/Checking|Not available/);
  const nextShell = "e2e-both-next";
  await server.shellVersion(nextShell);
  await page.getByRole("button", { name: "Check now", exact: true }).click();

  // Both actions apply, but the header has one slot and the update wins.
  const update = page.locator("header.app-header").getByRole("button", { name: UPDATE_NAME });
  await expect(update).toBeVisible();
  await expect(headerButton(page)).toHaveCount(0);
  // Settings keeps offering install, so the update does not hide that option.
  await expect(page.getByTestId("app-install")).toContainText("for full-screen reading and an icon on your device");
});

test("Unavailable storage hides the header button without breaking the app", async ({ page, context }) => {
  await firePromptEarly(context);
  await context.addInitScript(() => {
    const refuse = () => {
      throw new DOMException("denied", "SecurityError");
    };
    Storage.prototype.setItem = refuse;
    Storage.prototype.getItem = refuse;
  });
  await installLibrary(page);
  await expect(headerButton(page)).toHaveCount(0);
});

test.describe("iOS Safari", () => {
  test.use({ userAgent: IOS_SAFARI });

  test("The guidance dialog opens, Esc closes it, and focus returns", async ({ page }) => {
    await installLibrary(page);
    const button = headerButton(page);
    await expect(button).toBeVisible();

    // By keyboard.
    await button.focus();
    await page.keyboard.press("Enter");
    const dialog = page.getByRole("dialog", { name: "Add Cast Iron to your Home Screen" });
    await expect(dialog).toBeVisible();
    await expect(dialog.getByRole("listitem")).toHaveText([
      "Tap Share in Safari's toolbar.",
      "Choose Add to Home Screen.",
      "Tap Add to finish.",
    ]);
    await page.keyboard.press("Escape");
    await expect(dialog).toBeHidden();
    await expect(button).toBeFocused();

    // By pointer, closed with Done.
    await button.click();
    await expect(dialog).toBeVisible();
    await dialog.getByRole("button", { name: "Done" }).click();
    await expect(dialog).toBeHidden();
    await expect(button).toBeFocused();
  });

  test("The install screen shows the Home Screen advice above Download", async ({ page }) => {
    await page.goto("./");
    const download = page.getByRole("button", { name: "Download", exact: true });
    await expect(download).toBeVisible();
    const advice = page.locator(".install-guidance");
    await expect(advice).toBeVisible();
    await expect(advice).toContainText("open Cast Iron from your Home Screen before downloading");
    expect((await advice.boundingBox())!.y).toBeLessThan((await download.boundingBox())!.y);
  });

  test("Settings offers the same guidance and returns focus to its button", async ({ page }) => {
    await installLibrary(page);
    await page.goto("#/settings");
    const install = page.getByRole("button", { name: "Install app" });
    await expect(install).toBeVisible();
    // The route change moves focus to <main> one frame later. Let it land first, or it can take
    // focus back from the button and the Enter opens nothing.
    await afterRouteFrame(page);
    await install.focus();
    await expect(install).toBeFocused();
    await page.keyboard.press("Enter");
    const dialog = page.getByRole("dialog", { name: "Add Cast Iron to your Home Screen" });
    await expect(dialog).toBeVisible();
    await page.keyboard.press("Escape");
    await expect(dialog).toBeHidden();
    await expect(install).toBeFocused();
  });
});
