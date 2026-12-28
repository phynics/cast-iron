import { test, installedTest, expect, loadCorpus } from "./fixtures";
import { MANAGED_GROUPS, bookTrees, chapterIds, count, installLibrary, managedGroup, storedMeta, waitReady } from "./helpers";

const corpus = loadCorpus();
const core = bookTrees().find((book) => book.source === "core-rulebook")!;

// ---- The text of a chapter (#1184) ----------------------------------------------------------

const COMBAT = "#/browse/book/core-rulebook/combat";
const heads = (page: any) => page.locator(".chapter-text .chapter-head > :is(h2, h3, h4, h5, h6)");
/** No section waits for its text any more. */
const allRead = (page: any) => expect(page.locator(".chapter-wait")).toHaveCount(0, { timeout: 30_000 });
const topOf = (locator: any) => locator.evaluate((el: Element) => Math.round(el.getBoundingClientRect().top));

installedTest("A chapter reads on as one text, with its sections in book order and the next chapter at the end", async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 });
  await installLibrary(page);
  await page.goto(COMBAT);
  await expect(page.getByTestId("chapter-title")).toHaveText("Combat");
  // The first text is there before the last one.
  await expect(page.locator(".chapter-text p").first()).toBeVisible();
  const last = heads(page).last();
  await expect(last).toBeAttached();
  await allRead(page);
  const levels = await heads(page).evaluateAll((all: Element[]) => all.map((el) => Number(el.tagName[1])));
  expect(levels.length).toBeGreaterThan(10);
  expect(levels[0]).toBe(2);
  // No heading level is skipped on the way down.
  levels.forEach((level: number, at: number) => expect(level - (levels[at - 1] ?? 1)).toBeLessThanOrEqual(1));
  // No id is there twice.
  const twice = await page.evaluate(() => {
    const ids = [...document.querySelectorAll("[id]")].map((el) => el.id);
    return ids.filter((id, at) => ids.indexOf(id) !== at);
  });
  expect(twice).toEqual([]);
  // The end leads on, and the next chapter leads back.
  const at = chapterIds(core).findIndex((row) => row.id === "combat");
  const steps = page.getByRole("navigation", { name: "Chapters", exact: true });
  await steps.locator('a[rel="next"]').click();
  await expect(page).toHaveURL(new RegExp(`/core-rulebook/${chapterIds(core)[at + 1].id}$`));
  await expect.poll(() => page.evaluate(() => scrollY)).toBeLessThan(50);
  await steps.locator('a[rel="prev"]').click();
  await expect(page.getByTestId("chapter-title")).toHaveText("Combat");
  // Opening chapters is not a visit to their entries.
  expect((await storedMeta(page, "recents")) ?? []).toEqual([]);
});

for (const width of [390, 1280]) {
  installedTest(`The index jumps to a section that has no text yet, and the page then holds still (${width})`, async ({ page }) => {
    await page.setViewportSize({ width, height: 844 });
    await installLibrary(page);
    await page.goto(COMBAT);
    await expect(page.locator(".chapter-text p").first()).toBeVisible();
    const index = page.locator(".page-index");
    if (width < 1024) await index.getByRole("button").first().click();
    const row = index.locator(".page-index-list a").last();
    const name = (await row.innerText()).trim();
    await row.click();
    const section = heads(page).filter({ hasText: name }).last();
    await expect(section).toBeInViewport();
    await expect(section).toBeFocused();
    const top = await topOf(section);
    await allRead(page);
    expect(Math.abs((await topOf(section)) - top)).toBeLessThanOrEqual(2);
    await expect(index.locator("a[aria-current]")).toHaveText(name);
  });
}

installedTest("Back from a section's own page returns to the place in the chapter, and a reload keeps it", async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 });
  await installLibrary(page);
  await page.goto(COMBAT);
  await allRead(page);
  const link = heads(page).nth(12).locator("a");
  await link.evaluate((el: Element) => el.scrollIntoView({ block: "center" }));
  await page.waitForTimeout(200);
  const top = await topOf(link);
  await link.evaluate((el: HTMLElement) => el.click());
  await expect(page.getByTestId("entry-title")).toBeVisible();
  await page.goBack();
  await expect(page.getByTestId("chapter-title")).toBeVisible();
  await expect.poll(async () => Math.abs((await topOf(link)) - top)).toBeLessThanOrEqual(2);
  await allRead(page);
  expect(Math.abs((await topOf(link)) - top)).toBeLessThanOrEqual(2);
  await expect(link).toBeFocused();
  await page.reload();
  await allRead(page);
  await expect.poll(async () => Math.abs((await topOf(link)) - top)).toBeLessThanOrEqual(2);
});

installedTest("A chapter of list entries keeps its row with the count, and Continue reading returns to a chapter", async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 });
  await installLibrary(page);
  await page.goto("#/browse/book/core-rulebook/equipment");
  const items = page.locator(".book-kinds details[data-keep=item]");
  const summary = items.locator("summary");
  await summary.click();
  const links = items.getByRole("link");
  await expect(links.first()).toBeVisible();
  const destinations = await links.evaluateAll(rows => rows.map(row => row.getAttribute("href")!));
  await expect(summary).toHaveText(`Items ${count(destinations.length)}`);
  for (const href of destinations) expect(href).toMatch(/^#\/entry\/.+\?book=core-rulebook$/);
  await summary.click();
  // Items can have carried ids with no "/item/" segment. Compare the actual entries.
  await allRead(page);
  const headings = await page.locator(".chapter-head a").evaluateAll(rows =>
    rows.map(row => row.getAttribute("href")!.split("?")[0]));
  const itemPaths = new Set(destinations.map(href => href.split("?")[0]));
  expect(headings.filter(path => itemPaths.has(path))).toEqual([]);

  await page.goto(COMBAT);
  await expect(page.getByTestId("chapter-title")).toHaveText("Combat");
  await allRead(page);
  const section = heads(page).nth(12);
  const name = (await section.innerText()).trim();
  await section.evaluate((el: Element) => el.scrollIntoView({ block: "start" }));
  await page.waitForTimeout(200);
  await page.evaluate(() => { location.hash = "#/browse/book/core-rulebook"; });
  const resume = page.getByTestId("continue-reading").getByRole("link").first();
  await expect(resume).toHaveAttribute("href", /#\/browse\/book\/core-rulebook\/combat\?a=/);
  await resume.click();
  await expect(heads(page).filter({ hasText: name }).first()).toBeInViewport();
});

// ---- The groups of Manage books (#1184) ---------------------------------------------------------------------

const inGroup = (group: string) => corpus.catalog.sources.filter((row: any) => managedGroup(row.id) === `#/books/manage/${group}`);
const rulebooks = inGroup("rulebooks").length;
const paizo = corpus.catalog.sources.filter((row: any) => !row.third_party).length;
/** The count beside the title of Manage books. */
const activeLine = (active: number) => `${count(active)} of ${count(corpus.catalog.sources.length)} active`;
const groupRow = (page: any, name: string) => page.locator(`.manage-group[data-tier="${name}"]`);
const groupSwitch = (page: any, name: string) => page.getByRole("checkbox", { name: `All ${name} books`, exact: true });

for (const width of [390, 1280]) {
  installedTest(`A switch turns a whole group on, a mixed group first turns on, and Undo returns both (${width})`, async ({ page }) => {
    await page.setViewportSize({ width, height: 844 });
    await installLibrary(page);
    await page.goto("#/books/manage");
    await waitReady(page);
    await page.getByRole("button", { name: "Paizo Rulebooks", exact: true }).click();
    const all = inGroup("player-companions").length;
    const row = groupRow(page, "Player Companions");
    const box = groupSwitch(page, "Player Companions");
    await expect(page.locator(".manage-group")).toHaveCount(MANAGED_GROUPS.length);
    await expect(row.locator("small")).toHaveText(`0 of ${all}`);
    await expect(box).not.toBeChecked();
    await box.focus();
    await page.keyboard.press("Space");
    await expect(row.locator("small")).toHaveText(`${all} of ${all}`);
    await expect(box).toBeChecked();
    await expect(page.getByRole("status").filter({ hasText: `Player Companions: ${all} books on.` })).toBeVisible();
    await page.getByRole("button", { name: "Undo", exact: true }).click();
    await expect(row.locator("small")).toHaveText(`0 of ${all}`);
    await expect(box).toBeFocused();

    // One book on makes the group mixed: neither on nor off, for a screen reader as well.
    await row.getByRole("link", { name: "Player Companions", exact: true }).click();
    await expect(page).toHaveURL(/#\/books\/manage\/player-companions$/);
    if (width < 1024) {
      await expect(page.getByRole("heading", { level: 1, name: "Player Companions", exact: true })).toBeFocused();
    }
    await page.locator(".manage-books .toggle-row").first().click();
    await expect(page.locator(".books-count")).toHaveText(activeLine(rulebooks + 1));
    if (width < 1024) {
      // On a phone the group is a page of its own, and Back returns to its row.
      await expect(row).toBeHidden();
      await page.goBack();
      await expect(page).toHaveURL(/#\/books\/manage$/);
      await expect(row.getByRole("link")).toBeFocused();
    }
    await expect(row.locator("small")).toHaveText(`1 of ${all}`);
    await expect(box).toBeChecked({ indeterminate: true });
    await box.click();
    await expect(box).toBeChecked();
    await expect(row.locator("small")).toHaveText(`${all} of ${all}`);
    await page.getByRole("button", { name: "Undo", exact: true }).click();
    await expect(box).toBeChecked({ indeterminate: true });
  });
}

installedTest("A phone's group page finds in its group, turns it all off, and goes back to the groups", async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 });
  await installLibrary(page);
  await page.goto("#/books");
  await waitReady(page);
  await page.getByRole("link", { name: "Manage books", exact: true }).click();
  await page.getByRole("link", { name: "Rulebooks", exact: true }).click();
  const size = inGroup("rulebooks").length;
  await expect(page.locator(".manage-books [data-book-id]")).toHaveCount(size);
  const field = page.getByRole("searchbox", { name: `Find in ${size} books`, exact: true });
  await field.fill("bestiary");
  // Only books of the group, although adventures name a bestiary too.
  const found = inGroup("rulebooks").filter((row: any) => row.title.toLowerCase().includes("bestiary"));
  await expect(page.locator(".manage-books [data-book-id]")).toHaveCount(found.length);
  await expect(page).toHaveURL(/#\/books\/manage\/rulebooks\?q=bestiary$/);
  await field.fill("");
  await page.getByRole("button", { name: "Turn off all Rulebooks books", exact: true }).click();
  await expect(page.locator(".books-count")).toHaveText(activeLine(paizo - size));
  await page.getByRole("button", { name: "Undo", exact: true }).click();
  await expect(page.locator(".books-count")).toHaveText(activeLine(paizo));
  await page.getByRole("link", { name: "Manage books", exact: true }).click();
  await expect(page).toHaveURL(/#\/books\/manage$/);
  // The way back was one step: Done finds the Books entry under this one.
  await page.getByRole("button", { name: "Done", exact: true }).click();
  await expect(page).toHaveURL(/#\/books$/);
  await expect(page.getByRole("link", { name: "Manage books", exact: true })).toBeFocused();
  // Opened by its address, the group has no entry under it, and both ways out still work.
  await page.goto("#/books/manage/other");
  await page.getByRole("link", { name: "Manage books", exact: true }).click();
  await expect(page.getByRole("heading", { level: 1, name: "Manage books", exact: true })).toBeVisible();
  await page.getByRole("button", { name: "Done", exact: true }).click();
  await expect(page).toHaveURL(/#\/books$/);
});
