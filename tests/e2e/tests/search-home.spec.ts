import { installedTest as test, expect, loadCorpus } from "./fixtures";
import {
  bookReadingOrder,
  bookTrees,
  homeCategories,
  homeCategory,
  homeContinue,
  homeStars,
  installLibrary,
  leaveSearch,
  num,
  openSearch,
  openSearchFilter,
  searchField,
  searchFilter,
  searchIcon,
  searchKind,
  searchKindCount,
  searchRows,
  searchStrip,
  seedHome,
  showAllResults,
  startRows,
  waitHomeIdle,
  waitResults,
} from "./helpers";

const corpus = loadCorpus();
const book = bookTrees().find((book) => bookReadingOrder(book).length > 0)!;
const place = corpus.entries.get(bookReadingOrder(book)[0])!;
const spell = corpus.catalog.entries.find((entry) => entry.kind === "spell" && entry.title === "Fireball")!;
const feat = corpus.catalog.entries.find((entry) => entry.kind === "feat" && entry.title === "Dodge")!;

test.beforeEach(async ({ page }) => {
  await installLibrary(page);
});

test("On a phone Search opens with the cursor in its field, narrows, opens an entry and comes back (#1081)", async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 });
  await seedHome(page, {});
  const before = await page.evaluate(() => history.length);

  // The keyboard of a phone comes only for a field that has the focus before the tap has ended.
  const focused = await searchIcon(page).evaluate((button: HTMLElement) => {
    button.click();
    return document.activeElement?.id;
  });
  expect(focused).toBe("search-input");
  await expect(page.locator("header.app-header")).toBeHidden();
  await expect(searchStrip(page)).toBeVisible();

  // Results come with the letters. The whole word is one step of the history.
  await searchField(page).pressSequentially("fire", { delay: 60 });
  await waitResults(page, "fire");
  await expect(searchField(page)).toBeFocused();
  expect(await page.evaluate(() => history.length)).toBe(before + 1);

  // Each count in the sheet is the number of rows that a press shows.
  const kinds = searchStrip(page).getByRole("button");
  await kinds.click();
  const all = await searchKindCount(page, "All");
  const spells = await searchKindCount(page, "Spells");
  const rules = await searchKindCount(page, "Rules");
  expect(all).toBeGreaterThan(spells + rules);
  await searchKind(page, "Rules").click();
  await expect(page.locator(".result-count")).toContainText(`${rules.toLocaleString("en-US")} results`);
  await showAllResults(page);
  await expect(page.locator(".results > .hit")).toHaveCount(rules);
  await kinds.click();
  expect(await searchKindCount(page, "All")).toBe(all);

  await searchKind(page, "Spells").click();
  await expect(kinds).toHaveAccessibleName(`Kind Spells ${spells}`);
  await kinds.click();
  await expect(searchKind(page, "Spells")).toHaveAttribute("aria-current", "true");
  await page.keyboard.press("Escape");
  await expect(page.locator(".result-count")).toContainText(`${spells} results`);
  const panel = await openSearchFilter(page, "spell_level");
  await panel.getByRole("checkbox", { name: /^Level 3,/ }).check();
  await expect(searchFilter(page, "spell_level")).toHaveText("Level 3");
  await expect.poll(async () => parseInt((await page.locator(".result-count > span").innerText()).replace(",", ""), 10)).toBeLessThan(spells);
  await expect(page).toHaveURL(/kind=spell.*facet=spell_level(:|%3A)3/);

  // A second menu closes the first, and another kind closes that one.
  await openSearchFilter(page, "book");
  await expect(panel).toBeHidden();
  await kinds.click();
  await searchKind(page, "All").click();
  // The picker closes before its link navigates. Wait for All, otherwise Back
  // can race the pending change of kind in WebKit.
  await expect(kinds).toHaveAccessibleName(/^Kind All kinds /);
  await expect(page.locator(".search-books")).toBeHidden();
  await page.goBack();
  await expect(searchFilter(page, "spell_level")).toHaveText("Level 3");

  // An entry and back: the same rows, with the focus on the one that was opened.
  const row = searchRows(page).filter({ hasText: "Fireball" }).first();
  const id = (await row.getAttribute("id"))!;
  await row.click();
  await expect(page.getByTestId("entry-title")).toHaveText("Fireball");
  await page.goBack();
  await waitResults(page, "fire");
  await expect(page.locator(`[id="${id}"]`)).toBeFocused();

  // Cancel leaves for the page before the search, however many choices came in between.
  await page.getByRole("button", { name: "Cancel", exact: true }).click();
  await expect(homeCategories(page).first()).toBeVisible();
  await expect(searchField(page)).toBeHidden();

  // The empty page has what was searched and what was read.
  await openSearch(page);
  await expect(startRows(page, "Recent searches").first()).toContainText("fire");
  await expect(startRows(page, "Recently viewed").first()).toContainText("Fireball");
  await searchField(page).fill("zzzzqqq");
  await waitResults(page, "zzzzqqq");
  await expect(page.locator(".search-none")).toBeVisible();
  await leaveSearch(page);
});

test("Home continues with the last entry, the place in a book and a tool, then the stars and every category (#1085)", async ({ page }) => {
  await seedHome(page, {
    recents: [{ id: spell.id, title: spell.title }],
    stars: [{ id: feat.id, title: feat.title, kind: feat.kind }],
    continuePoints: [{ source: book.source, entry_id: place.id, read_at: 1 }],
  });
  await expect(homeContinue(page)).toHaveCount(2);
  await expect(homeContinue(page).nth(0)).toHaveText(/^Fireball\s*Spell$/);
  await expect(homeContinue(page).nth(1)).toContainText(book.title);
  await expect(homeContinue(page).nth(1)).toContainText(place.title);
  await expect(homeStars(page).getByRole("link", { name: "Dodge", exact: true })).toBeVisible();

  // A tool with saved work joins them.
  await page.goto("#/quick/spellcasting");
  await page.getByRole("combobox", { name: "Class", exact: true }).selectOption({ label: "Cleric" });
  await page.getByRole("button", { name: "Create", exact: true }).click();
  await expect(page.getByRole("region", { name: "1st level", exact: true })).toBeVisible();
  await page.goto("#/");
  await waitHomeIdle(page);
  await expect(homeContinue(page)).toHaveCount(3);
  await expect(homeContinue(page).nth(2)).toHaveText(/^Spellcasting\s*Cleric 1$/);

  // Continue, the stars, the categories: the order of the page, for the eye and for a screen reader.
  const heads = page.locator(".home-page section h2");
  await expect(heads).toHaveText(["Continue", "Starred", "Categories"]);
  await expect(page.locator("#home-books")).toContainText("books");
  // Home counts what the list of the kind has.
  const count = num(await homeCategory(page, "Feats").locator(".home-count").innerText());
  await homeCategory(page, "Feats").click();
  await expect(page.locator("main .list-count")).toContainText(count.toLocaleString("en-US"));
  await page.goBack();

  // The place in the book opens inside the book.
  await homeContinue(page).filter({ hasText: book.title }).click();
  await expect(page).toHaveURL(new RegExp(`[?&]book=${book.source}`));
});
