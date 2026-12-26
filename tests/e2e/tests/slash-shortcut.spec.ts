import { installedTest as test, expect, type Page } from "./fixtures";
import { installLibrary, searchField, waitResults } from "./helpers";

test("slash opens Search from the page and types inside its field", async ({ page }) => {
  await installLibrary(page);
  await expect(page.locator("#home-title")).toBeVisible();

  // Start from the document body, not a field.
  await page.evaluate(() => (document.activeElement as HTMLElement | null)?.blur());
  const before = page.url();
  await page.keyboard.press("/");

  const search = searchField(page);
  await expect(search).toBeFocused();
  expect(new URL(page.url()).hash).toBe("#/search");

  // Inside the box, `/` is a character. It must not be swallowed as a shortcut.
  await page.keyboard.type("a/b");
  await expect(search).toHaveValue("a/b");
  // Escape returns to the page.
  await page.keyboard.press("Escape");
  await expect(search).toBeHidden();
  expect(page.url()).toBe(before);
});

test("slash works when the layout needs Shift, and ignores Ctrl", async ({ page }) => {
  await installLibrary(page);
  await expect(page.locator("#home-title")).toBeVisible();
  const press = (init: KeyboardEventInit) =>
    page.evaluate((init) => {
      (document.activeElement as HTMLElement | null)?.blur();
      document.body.dispatchEvent(new KeyboardEvent("keydown", { key: "/", bubbles: true, cancelable: true, ...init }));
    }, init);

  // Ctrl+/ is left to the browser and assistive tools.
  await press({ ctrlKey: true });
  await expect(searchField(page)).toBeHidden();

  // German and French layouts produce `/` with Shift held.
  await press({ shiftKey: true });
  await expect(searchField(page)).toBeFocused();
});

test("slash goes to the field of the open Search page and keeps its words", async ({ page }) => {
  await installLibrary(page);
  await page.goto("#/search?q=fire");
  await waitResults(page, "fire");
  await page.evaluate(() => (document.activeElement as HTMLElement | null)?.blur());
  await page.keyboard.press("/");
  await expect(searchField(page)).toBeFocused();
  await expect(searchField(page)).toHaveValue("fire");
});

test("Ctrl+F opens Search, and goes to its field with the words kept", async ({ page }) => {
  await installLibrary(page);
  await checkFindShortcut(page, "Control+f");
});

test("Command+F opens Search and goes to its field without taking other shortcuts", async ({ page }) => {
  await installLibrary(page);
  await expect(page.locator("#home-title")).toBeVisible();
  const prevented = await page.evaluate(() =>
    [{ shiftKey: true }, { altKey: true }, { ctrlKey: true }, { isComposing: true }].map(extra =>
      !document.body.dispatchEvent(new KeyboardEvent("keydown", {
        key: "f", metaKey: true, bubbles: true, cancelable: true, ...extra,
      })),
    ),
  );
  expect(prevented).toEqual([false, false, false, false]);
  await expect(searchField(page)).toBeHidden();
  await checkFindShortcut(page, "Meta+f");
});

async function checkFindShortcut(page: Page, shortcut: string) {
  await page.goto("#/entry/ref/feat/dodge");
  await expect(page.getByTestId("entry-title")).toHaveText("Dodge");

  // Observe the event after the app's window listener, including in headless browsers without Find UI.
  await page.evaluate(() => {
    const onFind = (event: KeyboardEvent) => {
      if (event.key.toLowerCase() !== "f") return;
      document.body.dataset.findPrevented = String(event.defaultPrevented);
      window.removeEventListener("keydown", onFind);
    };
    window.addEventListener("keydown", onFind);
  });
  await page.keyboard.press(shortcut);
  await expect(page.locator("body")).toHaveAttribute("data-find-prevented", "true");
  const field = searchField(page);
  await expect(field).toBeFocused();

  await page.keyboard.type("fire");
  await expect(field).toHaveValue("fire");
  await page.keyboard.press(shortcut);
  await expect(field).toBeFocused();
  await expect(field).toHaveValue("fire");

  await page.keyboard.press("Escape");
  await expect(field).toBeHidden();
  await expect(page.getByTestId("entry-title")).toHaveText("Dodge");

  await page.goto("#/search?q=fire");
  await waitResults(page, "fire");
  await page.evaluate(() => (document.activeElement as HTMLElement | null)?.blur());
  await page.keyboard.press(shortcut);
  await expect(page.locator("#search-input")).toBeFocused();
  await expect(page.locator("#search-input")).toHaveValue("fire");
}
