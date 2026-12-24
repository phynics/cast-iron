import type { Locator, Request } from "@playwright/test";
import { installedTest as test, expect, type Page } from "./fixtures";
import { installLibrary, waitControlled } from "./helpers";

const button = (page: Page, name: string) => page.getByRole("button", { name, exact: true });
const status = (page: Page) => page.getByRole("status").and(page.locator(".dice-result"));
const pool = (page: Page) => page.getByRole("group", { name: "Dice pool" });
const terms = (page: Page) => pool(page).getByRole("button", { name: /^Remove / });
const last = (page: Page) => page.getByRole("region", { name: "Last rolls", exact: true });
const faces = (page: Page) => page.locator(".dice-face");
const EMPTY_HINT = "Tap a die to add it, then tap Roll.";

async function activate(control: Locator, isMobile: boolean, force = false) {
  if (isMobile) await control.tap({ force });
  else await control.click({ force });
}

async function hold(control: Locator, isMobile: boolean, whileDown: () => Promise<void>) {
  await control.scrollIntoViewIfNeeded();
  const { x, y, width, height } = (await control.boundingBox())!;
  const point = { x: Math.round(x + width / 2), y: Math.round(y + height / 2) };
  const page = control.page();
  if (isMobile) {
    // Playwright's touchscreen API only taps. CDP keeps a real touch down across the timer.
    const session = await page.context().newCDPSession(page);
    await session.send("Input.dispatchTouchEvent", { type: "touchStart", touchPoints: [point] });
    try {
      await whileDown();
    } finally {
      await session.send("Input.dispatchTouchEvent", { type: "touchEnd", touchPoints: [] });
      await session.detach();
    }
  } else {
    await page.mouse.move(point.x, point.y);
    await page.mouse.down();
    try {
      await whileDown();
    } finally {
      await page.mouse.up();
    }
  }
}

test.beforeEach(async ({ page, context }) => {
  await installLibrary(page);
  await waitControlled(page);
  await context.setOffline(true);
  const requests: string[] = [];
  const record = (request: Request) => requests.push(request.url());
  page.on("request", record);
  const tools = page.getByRole("navigation", { name: "Primary" }).getByRole("link", { name: "Tools", exact: true });
  await tools.click();
  await page.getByRole("link", { name: "Dice", exact: true }).click();
  await expect(page).toHaveURL(/#\/quick\/dice$/);
  await expect(page.getByRole("heading", { name: "Dice", exact: true, level: 1 })).toBeVisible();
  await expect(tools).toHaveAttribute("aria-current", "page");
  expect(requests).toEqual([]);
  page.off("request", record);
});

test("Dice rolls and repeats a mixed pool offline, then removes and clears dice", async ({ page, isMobile }, info) => {
  if (!isMobile) await page.setViewportSize({ width: 1280, height: 900 });
  const requests: string[] = [];
  page.on("request", (request) => requests.push(request.url()));

  const roll = button(page, "Roll");
  const clear = button(page, "Clear pool");
  const d20 = button(page, "d20");
  const d8 = button(page, "d8");
  await expect(roll).toBeDisabled();
  await expect(clear).toBeHidden();
  await expect(status(page)).toHaveAttribute("aria-live", "polite");
  await expect(status(page)).toHaveAttribute("aria-atomic", "true");
  await expect(status(page)).toHaveText(EMPTY_HINT);
  await expect(pool(page)).toHaveText("No dice yet", { useInnerText: true });
  await expect(page.locator("main a")).toHaveText(["Tools"]);

  const picker = page.getByRole("group", { name: "Add dice" });
  const dieNames = ["d4", "d6", "d8", "d10", "d12", "d20", "d100"];
  await expect(picker.getByRole("button")).toHaveCount(dieNames.length);
  for (const [index, die] of dieNames.entries()) {
    await expect(picker.getByRole("button").nth(index)).toHaveAccessibleName(die);
  }
  await activate(d20, isMobile);
  await activate(d20, isMobile);
  await activate(d8, isMobile);
  await expect(terms(page)).toHaveText(["2d20", "d8"]);
  await expect(d20.locator(".dice-count")).toHaveText("2");
  await expect(d8.locator(".dice-count")).toHaveText("1");
  await expect(clear).toBeVisible();
  await expect(roll).toBeEnabled();

  const checkMixedRoll = async () => {
    await expect(faces(page)).toHaveCount(3);
    const values = (await faces(page).allTextContents()).map(Number);
    values.forEach((face, index) => {
      expect(face).toBeGreaterThanOrEqual(1);
      expect(face).toBeLessThanOrEqual(index < 2 ? 20 : 8);
    });
    const total = values.reduce((sum, face) => sum + face, 0);
    await expect(page.locator(".dice-total")).toHaveText(String(total));
    await expect(status(page).locator(".sr-only")).toHaveText(`2d20 + d8: ${values.join(", ")}, total ${total}`);
    await expect(terms(page)).toHaveText(["2d20", "d8"]);
  };

  await activate(roll, isMobile);
  await checkMixedRoll();
  await expect(faces(page).first()).toHaveCSS("animation-duration", "0.15s");
  const firstTile = (await faces(page).first().elementHandle())!;
  await activate(roll, isMobile);
  await checkMixedRoll();
  expect(await firstTile.evaluate((tile) => tile.isConnected)).toBe(false);
  await firstTile.dispose();

  for (const control of await page.locator(".dice-page").getByRole("button").all()) {
    const box = (await control.boundingBox())!;
    expect(box.width).toBeGreaterThanOrEqual(44);
    expect(box.height).toBeGreaterThanOrEqual(44);
  }
  expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBe(page.viewportSize()!.width);
  const screenshots = process.env.CAST_IRON_DICE_SCREENSHOTS;
  if (screenshots) {
    for (const colorScheme of ["light", "dark"] as const) {
      await page.emulateMedia({ colorScheme });
      await page.evaluate(() => window.scrollTo(0, 0));
      await page.screenshot({
        path: `${screenshots}/${info.project.name}-${colorScheme}.png`,
        animations: "disabled",
      });
    }
  }

  await hold(d8, isMobile, async () => {
    await expect(status(page).locator(".sr-only")).toHaveText(/^d8: [1-8]$/);
    await expect(faces(page)).toHaveCount(0);
    expect(await d8.evaluate((el) => el.dispatchEvent(new MouseEvent("contextmenu", {
      bubbles: true, cancelable: true,
    })))).toBe(false);
  });
  await expect(terms(page)).toHaveText(["2d20", "d8"]);
  await expect(page.locator(".dice-total")).toHaveText(/^[1-8]$/);
  expect(await page.evaluate(() => window.getSelection()?.toString())).toBe("");
  // Safari on iOS knows only the prefixed name, and no test here can make its long press.
  for (const node of [d8, page.locator(".dice-result"), page.getByRole("heading", { level: 1, name: "Dice" })]) {
    expect(await node.evaluate((el) => getComputedStyle(el).webkitUserSelect)).toBe("none");
  }

  const removeD20 = button(page, "Remove d20");
  await expect(removeD20).toHaveAccessibleDescription("2d20");
  await activate(removeD20, isMobile);
  await expect(terms(page)).toHaveText(["d20", "d8"]);
  await removeD20.press("Enter");
  await expect(d20).toBeFocused();
  await expect(terms(page)).toHaveText(["d8"]);
  await activate(roll, isMobile);
  await expect(page.locator(".dice-rolled")).toHaveText("Rolled d8");
  await expect(faces(page)).toHaveCount(0);
  await activate(clear, isMobile);
  await expect(pool(page).getByRole("button")).toHaveCount(0);
  await expect(roll).toBeDisabled();
  await expect(clear).toBeHidden();
  await expect(d8.locator(".dice-count")).toBeHidden();
  expect(requests).toEqual([]);

  await d8.press("Space");
  await expect(terms(page)).toHaveText(["d8"]);
  await page.reload();
  await expect(page.getByRole("heading", { name: "Dice", exact: true, level: 1 })).toBeVisible();
  await expect(pool(page).getByRole("button")).toHaveCount(0);
  await expect(status(page)).toHaveText(EMPTY_HINT);
  await expect(page.locator(".dice-last li")).toHaveCount(0);
  await expect(roll).toBeDisabled();
});

test("Dice supports touch and keyboard quick rolls at the cap with reduced motion", async ({ page, isMobile }) => {
  await page.emulateMedia({ reducedMotion: "reduce" });
  const d20 = button(page, "d20");
  const d8 = button(page, "d8");
  for (let i = 0; i < 20; i++) await activate(d20, isMobile);
  await expect(terms(page)).toHaveText(["20d20"]);
  await expect(d20).toHaveAttribute("aria-disabled", "true");
  await expect(d8).toHaveAttribute("aria-disabled", "true");
  await activate(d8, isMobile, true);
  await expect(status(page)).toHaveText(EMPTY_HINT);
  await expect(terms(page)).toHaveText(["20d20"]);

  await hold(d8, isMobile, async () => {
    await expect(status(page).locator(".sr-only")).toHaveText(/^d8: [1-8]$/);
  });
  await expect(faces(page)).toHaveCount(0);
  await expect(page.locator(".dice-total")).toHaveCSS("animation-name", "none");
  await expect(terms(page)).toHaveText(["20d20"]);

  const d4 = button(page, "d4");
  await d4.press("Shift+Enter");
  await expect(d4).toBeFocused();
  await expect(status(page).locator(".sr-only")).toHaveText(/^d4: [1-4]$/);
  const d100 = button(page, "d100");
  await d100.press("Shift+Space");
  await expect(d100).toBeFocused();
  await expect(status(page).locator(".sr-only")).toHaveText(/^d100: (?:[1-9]\d?|100)$/);
  await expect(terms(page)).toHaveText(["20d20"]);
  await expect(page.locator(".dice-total")).toHaveText(/^(?:[1-9]\d?|100)$/);

  await button(page, "Remove d20").press("Space");
  await expect(d8).toHaveAttribute("aria-disabled", "false");
  // The keyboard shortcut must suppress the ordinary Space click below the cap as well.
  await d8.press("Shift+Space");
  await expect(status(page).locator(".sr-only")).toHaveText(/^d8: [1-8]$/);
  await expect(terms(page)).toHaveText(["19d20"]);
  await d8.press("Enter");
  await expect(terms(page)).toHaveText(["19d20", "d8"]);
  await activate(button(page, "Roll"), isMobile);
  await expect(faces(page)).toHaveCount(20);
});

test("Dice keep Roll in place, name the dice that were rolled and tell how the pool changes (#982, #983)", async ({ page, isMobile }) => {
  if (!isMobile) await page.setViewportSize({ width: 390, height: 844 });
  const roll = button(page, "Roll");
  const d6 = button(page, "d6");
  const d20 = button(page, "d20");
  const announced = page.locator(".dice-status");
  const rolled = page.locator(".dice-rolled");
  const limit = page.getByText("20 dice maximum", { exact: true });
  const top = async () => Math.round((await roll.boundingBox())!.y);
  const before = await top();
  await expect(announced).toHaveAttribute("role", "status");
  await expect(announced).toBeEmpty();

  // Neither the pool nor the faces move Roll, so a second tap in one place rolls again.
  for (let i = 0; i < 8; i++) await activate(d6, isMobile);
  await expect(announced).toHaveText("8d6");
  expect(await top()).toBe(before);
  await activate(roll, isMobile);
  await expect(faces(page)).toHaveCount(8);
  await expect(rolled).toHaveText("Rolled 8d6");
  expect(await top()).toBe(before);

  // The result says which dice it belongs to when the pool has changed.
  await activate(button(page, "Clear pool"), isMobile);
  await expect(announced).toHaveText("Pool empty");
  await activate(d20, isMobile);
  await expect(announced).toHaveText("d20");
  await expect(rolled).toHaveText("Rolled 8d6");
  await expect(button(page, "Remove d20").locator("svg")).toBeVisible();

  // The limit is said when it is reached.
  await expect(limit).toBeHidden();
  for (let i = 0; i < 19; i++) await activate(d6, isMobile);
  await expect(limit).toBeVisible();
  await expect(announced).toHaveText("d20 + 19d6. 20 dice maximum");
  expect(await top()).toBe(before);
  await activate(button(page, "Remove d20"), isMobile);
  await expect(limit).toBeHidden();
  await expect(announced).toHaveText("19d6");
});

const box = async (locator: Locator) => (await locator.boundingBox())!;

test("Dice show the result over the dice and Roll on one phone screen, for every pool (#1015)", async ({ page, isMobile }) => {
  await page.setViewportSize({ width: 390, height: 844 });
  const roll = button(page, "Roll");
  const result = page.locator(".dice-result");
  const place = async () => ({
    result: Math.round((await box(result)).y),
    d4: Math.round((await box(button(page, "d4"))).y),
    roll: Math.round((await box(roll)).y),
  });
  const before = await place();
  // All in view above the tab bar, and the dice stand in two rows.
  const bar = (await box(page.getByRole("navigation", { name: "Primary" }))).y;
  const end = await box(roll);
  expect(end.y + end.height).toBeLessThanOrEqual(bar);
  expect(new Set(await page.locator(".dice-picker button").evaluateAll((all) =>
    all.map((el) => Math.round(el.getBoundingClientRect().top)))).size).toBe(2);

  // 20 dice of all seven kinds: two rows in the pool, the limit and three rows of faces.
  for (const die of ["d4", "d6", "d8", "d10", "d12", "d20", "d100"]) await activate(button(page, die), isMobile);
  for (let i = 0; i < 13; i++) await activate(button(page, "d6"), isMobile);
  await expect(terms(page)).toHaveText(["d100", "d20", "d12", "d10", "d8", "14d6", "d4"]);
  expect(await place()).toEqual(before);
  await activate(roll, isMobile);
  await expect(faces(page)).toHaveCount(20);
  expect(await place()).toEqual(before);
  expect(await page.evaluate(() => window.scrollY)).toBe(0);
  const order = await Promise.all([result, pool(page), page.locator(".dice-picker"), roll].map(box));
  for (let i = 1; i < order.length; i++) {
    expect(order[i].y).toBeGreaterThanOrEqual(order[i - 1].y + order[i - 1].height);
  }
  const face = await box(faces(page).last());
  expect(face.y + face.height).toBeLessThanOrEqual(order[0].y + order[0].height);
  // An upright phone has no list.
  await expect(page.locator(".dice-last")).toBeHidden();
});

const SEVEN = ["d4", "d6", "d8", "d10", "d12", "d20", "d100"];

test("Dice show the last rolls, the result and the dice side by side on a tablet and a desktop (#1015)", async ({ page, isMobile }) => {
  await page.setViewportSize({ width: 1280, height: 800 });
  const roll = button(page, "Roll");
  const rows = last(page).getByRole("listitem");
  await expect(last(page).locator("ol")).toHaveAttribute("role", "list");
  await expect(rows).toHaveCount(0);
  const before = await box(roll);
  for (const die of ["d8", "d6", "d6"]) await activate(button(page, die), isMobile);
  await activate(roll, isMobile);
  const total = (await page.locator(".dice-total").textContent())!;
  await expect(rows).toHaveText([`d8 + 2d6${total}`]);
  expect(await box(roll)).toEqual(before);

  // One live region announces the roll: the list is in none.
  expect(await last(page).evaluate((el) => el.closest("[aria-live], [role=status]") === null
    && el.querySelector("[aria-live], [role=status]") === null)).toBe(true);
  await expect(page.locator(".dice-status")).toHaveText("d8 + 2d6");

  // The newest roll stands first, and ten are kept.
  await button(page, "d20").press("Shift+Enter");
  await expect(rows).toHaveText([/^d20\d+$/, `d8 + 2d6${total}`]);
  for (let i = 0; i < 9; i++) await button(page, "d4").press("Shift+Enter");
  await expect(rows).toHaveCount(10);
  await expect(rows.last()).toHaveText(/^d20\d+$/);
  expect(await box(roll)).toEqual(before);

  for (const [width, height] of [[1280, 800], [820, 1180], [768, 1024]]) {
    await page.setViewportSize({ width, height });
    const label = `${width} px`;
    const [head, picked, list, result, keys] = await Promise.all([
      page.getByRole("heading", { level: 1 }), terms(page).first(), last(page), page.locator(".dice-result"), page.locator(".dice-keys"),
    ].map(box));
    expect(Math.abs(head.y + head.height / 2 - picked.y - picked.height / 2), label).toBeLessThanOrEqual(2);
    expect(picked.x, label).toBeGreaterThan(head.x + head.width);
    expect(list.x + list.width, label).toBeLessThanOrEqual(result.x);
    expect(result.x + result.width, label).toBeLessThanOrEqual(keys.x);
    expect(Math.abs(result.y - list.y), label).toBeLessThanOrEqual(1);
    expect(await page.evaluate(() => document.documentElement.scrollWidth), label).toBe(width);
  }

  // Leaving the page clears the list.
  await page.goto("#/quick");
  await page.getByRole("link", { name: "Dice", exact: true }).click();
  await expect(status(page)).toHaveText(EMPTY_HINT);
  await expect(rows).toHaveCount(0);
});

test("Dice show only the result and the dice on a phone held sideways, with Roll in one place (#1015)", async ({ page, isMobile }) => {
  const roll = button(page, "Roll");
  const nav = page.getByRole("navigation", { name: "Primary" });
  const clear = button(page, "Clear pool");
  for (const [width, height] of [[844, 390], [844, 340], [667, 320]]) {
    await page.setViewportSize({ width, height });
    const label = `${width} x ${height}`;
    const bar = await box(nav);
    const end = bar.y > height / 2 ? bar.y : height;
    // The place on the page: a press can scroll it by the pixels that keep a control clear of the tab bar.
    const place = async () => {
      const { x, y, width: wide, height: high } = await box(roll);
      expect(y + high, `${label}: Roll in view`).toBeLessThanOrEqual(end);
      return [x, Math.round(y + await page.evaluate(() => window.scrollY)), wide, high];
    };
    const before = await place();
    for (const die of ["d8", "d6", "d6"]) await activate(button(page, die), isMobile);
    await activate(roll, isMobile);
    await expect(faces(page)).toHaveCount(3);
    expect(await place(), label).toEqual(before);
    await expect(last(page)).toHaveCount(0);
    for (const control of await page.locator(".dice-page").getByRole("button").all()) {
      const { width: wide, height: high } = await box(control);
      expect(wide, label).toBeGreaterThanOrEqual(44);
      expect(high, label).toBeGreaterThanOrEqual(44);
    }
    // The result takes about half of the width, and the dice stand in two rows.
    const result = await box(page.locator(".dice-result"));
    expect(result.width / width, label).toBeGreaterThan(0.4);
    expect(new Set(await page.locator(".dice-picker button").evaluateAll((all) =>
      all.map((el) => Math.round(el.getBoundingClientRect().top)))).size, label).toBe(2);

    // 20 dice of seven kinds: the pool stays one line, and every face stays between the two rules.
    for (const die of SEVEN.filter((die) => die !== "d6" && die !== "d8")) await activate(button(page, die), isMobile);
    for (let i = 0; i < 12; i++) await activate(button(page, "d6"), isMobile);
    await expect(page.locator(".dice-limit")).toBeVisible();
    await activate(roll, isMobile);
    await expect(faces(page)).toHaveCount(20);
    expect(await place(), label).toEqual(before);
    expect(new Set(await terms(page).evaluateAll((all) =>
      all.map((el) => Math.round(el.getBoundingClientRect().top)))).size, label).toBe(1);
    const [frame, face, rolled] = await Promise.all(
      [page.locator(".dice-result"), faces(page).last(), page.locator(".dice-rolled")].map(box));
    expect(rolled.y, label).toBeGreaterThanOrEqual(frame.y);
    expect(face.y + face.height, label).toBeLessThanOrEqual(frame.y + frame.height);
    if (width === 844) expect(await pool(page).evaluate((el) => el.scrollWidth <= el.clientWidth), label).toBe(true);
    // Not 1: WebKit cuts a fraction of a pixel at the end of the line that scrolls.
    await expect(clear, label).toBeInViewport({ ratio: 0.99 });
    await activate(clear, isMobile);
  }

  // Tab goes through the pool, the dice and Roll, as the eye does.
  await activate(button(page, "d8"), isMobile);
  await page.getByRole("navigation", { name: "Breadcrumb" }).getByRole("link", { name: "Tools" }).focus();
  for (const name of ["Remove d8", "Clear pool", ...SEVEN, "Roll"]) {
    await page.keyboard.press("Tab");
    await expect(button(page, name)).toBeFocused();
  }
});

test("Dice fit narrow screens and 200% text without sideways scrolling (#1015)", async ({ page, isMobile }) => {
  for (const [width, height, size] of [[320, 640, "100%"], [320, 640, "200%"], [390, 844, "200%"], [844, 390, "200%"], [1280, 800, "200%"]] as const) {
    await page.setViewportSize({ width, height });
    await page.evaluate((value) => { document.documentElement.style.fontSize = value; }, size);
    const label = `${width} px at ${size}`;
    for (const die of ["d100", "d100", "d12", "d10", "d6"]) await activate(button(page, die), isMobile);
    await activate(button(page, "Roll"), isMobile);
    await expect(page.locator(".dice-total"), label).toBeInViewport({ ratio: 0.99 });
    expect(await page.evaluate(() => document.documentElement.scrollWidth), label).toBe(width);
    for (const control of await page.locator(".dice-page").getByRole("button").all()) {
      const { x, width: wide, height: high } = await box(control);
      expect(x, label).toBeGreaterThanOrEqual(0);
      expect(x + wide, label).toBeLessThanOrEqual(width);
      expect(wide, label).toBeGreaterThanOrEqual(44);
      expect(high, label).toBeGreaterThanOrEqual(44);
      expect(await control.evaluate((el) => {
        const text = document.createRange();
        text.selectNodeContents(el.querySelector("span:not(.dice-count)") ?? el.firstChild!);
        const [inner, outer] = [text.getBoundingClientRect(), el.getBoundingClientRect()];
        return inner.left >= outer.left && inner.right <= outer.right;
      }), `${label}: the words stay inside the button`).toBe(true);
    }
    await activate(button(page, "Clear pool"), isMobile);
  }
});

test("Dice show a roll that large text leaves outside the screen (#979)", async ({ page, isMobile }) => {
  await page.setViewportSize({ width: 320, height: 640 });
  await page.evaluate(() => { document.documentElement.style.fontSize = "200%"; });
  await activate(button(page, "d20"), isMobile);
  await activate(button(page, "d20"), isMobile);
  const roll = button(page, "Roll");
  await roll.evaluate((el) => el.scrollIntoView({ block: "center" }));
  const offset = await page.evaluate(() => window.scrollY);
  await expect(page.locator(".dice-result")).not.toBeInViewport({ ratio: 0.5 });
  await activate(roll, isMobile);
  await expect(page.locator(".dice-total")).toBeInViewport({ ratio: 0.99 });
  expect(await page.evaluate(() => window.scrollY)).toBeLessThan(offset);
});
