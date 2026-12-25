import { installedTest as test, expect, type Page } from "./fixtures";
import { installLibrary } from "./helpers";

// Dark in Settings and a dark system give one page color, and the browser bar follows the
// choice (#1130).

const DARK = "rgb(20, 17, 15)";

/** The page color as the style sheet draws it, and as `index.html` draws it before that. */
const backgrounds = (page: Page) =>
  page.evaluate(() => {
    const read = () => getComputedStyle(document.documentElement).backgroundColor;
    const after = read();
    const sheets = [...document.querySelectorAll<HTMLLinkElement>('link[rel="stylesheet"]')];
    sheets.forEach((sheet) => (sheet.disabled = true));
    const before = read();
    sheets.forEach((sheet) => (sheet.disabled = false));
    return { before, after };
  });

const barColors = (page: Page) =>
  page.locator('meta[name="theme-color"]').evaluateAll((tags) => tags.map((tag) => tag.getAttribute("content")));

test("Dark in Settings has the page color of a dark system, and the bar follows the choice", async ({ page }) => {
  await page.emulateMedia({ colorScheme: "dark" });
  await installLibrary(page);
  await page.goto("#/settings");
  const choose = (name: string) => page.getByRole("radio", { name, exact: true }).check();
  await expect.poll(() => backgrounds(page)).toEqual({ before: DARK, after: DARK });
  await choose("Dark");
  await expect(page.locator("html")).toHaveAttribute("data-theme", "dark");
  await expect.poll(() => backgrounds(page)).toEqual({ before: DARK, after: DARK });
  expect(await barColors(page)).toEqual(["#14110f", "#14110f"]);

  await page.emulateMedia({ colorScheme: "light" });
  expect(await barColors(page)).toEqual(["#14110f", "#14110f"]);
  await choose("Light");
  await expect.poll(() => barColors(page)).toEqual(["#f4efe6", "#f4efe6"]);
  await choose("Match system");
  await expect.poll(() => barColors(page)).toEqual(["#f4efe6", "#14110f"]);
});
