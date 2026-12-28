import { installedTest as test, expect, goOffline, loadCorpus } from "./fixtures";
import { homeStars, waitHomeIdle, waitReady, waitResults, writeMeta } from "./helpers";
import type { Page } from "@playwright/test";

const corpus = loadCorpus();
type Stub = (typeof corpus.catalog.entries)[number];
const sources: any[] = corpus.catalog.sources;
const bookTitle = (stub: Stub) => sources.find((source) => source.id === stub.source)!.title as string;
const norm = (title: string) => title.trim().replace(/\s+/g, " ").toLowerCase();
const printing = (title: string, source: string, kind = "item") => {
  const stub = corpus.catalog.entries.find((e) =>
    e.title.toLowerCase() === title.toLowerCase() && e.source === source && e.kind === kind);
  if (!stub) throw new Error(`Missing ${title} in ${source}`);
  return stub;
};
const line = (page: Page) => page.getByTestId("printings-line");
const menu = (page: Page) => page.getByRole("combobox", { name: "Book", exact: true });
const open = async (page: Page, id: string) => {
  await page.goto(`#/entry/${id}`);
  await expect(page.getByTestId("entry-title")).toBeVisible();
  await expect(page.locator(".entry > .rich").first()).toBeVisible();
};
const current = (page: Page, id: string) => expect(page).toHaveURL(url => url.hash === "#/entry/" + id);
const shield = ["ultimate-equipment", "ultimate-combat", "adventurers-armory"].map(s => printing("Throwing Shield", s));

test("Search opens the newest matching book and switching offline replaces only this visit", async ({ page, context, server }) => {
  const [latest, older, oldest] = shield;
  await page.setViewportSize({ width: 390, height: 844 });
  await page.goto("#/");
  await waitHomeIdle(page);
  await goOffline(context, server);
  await page.goto("#/search?q=Throwing%20Shield&kind=item");
  await waitResults(page, "Throwing Shield");
  const results = page.url();
  for (const stub of [older, oldest]) await expect(page.locator(`.results a[href="#/entry/${stub.id}"]`)).toHaveCount(0);
  await page.locator(`.results a[href="#/entry/${latest.id}"]`).click();
  await expect(menu(page)).toHaveValue(latest.id);
  await expect(menu(page).locator("option")).toHaveText(shield.map(bookTitle));
  await expect(line(page).locator("a")).toHaveCount(0);
  await menu(page).scrollIntoViewIfNeeded();
  expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(390);
  await expect(menu(page)).toBeInViewport();
  await expect(page.locator(".entry > .rich ~ .printings-line")).toHaveCount(1);
  await expect(page.locator(".entry > .rich")).toContainText(/disarm/i);
  await menu(page).selectOption(older.id);
  await current(page, older.id);
  await expect(menu(page)).toHaveValue(older.id);
  await expect(page.locator(".entry > .rich")).not.toContainText(/disarm/i);
  await expect(page.locator(".entry-head .entry-meta")).toContainText(bookTitle(older));
  await page.locator(".bookmark-toggle").first().click();
  await menu(page).selectOption(oldest.id);
  await current(page, oldest.id);
  await expect(page.locator(".entry > .sources-line")).toContainText("19");
  await page.goBack();
  await expect(page).toHaveURL(results);
  await page.goForward();
  await current(page, oldest.id);
  await expect(menu(page)).toHaveValue(oldest.id);
  await page.goto("#/");
  await homeStars(page).locator(`a[href="#/entry/${older.id}"]`).click();
  await expect(menu(page)).toHaveValue(older.id);
  await page.reload();
  await expect(menu(page)).toHaveValue(older.id);
});

test("The item list separates the cursed nets from the weapon and respects a book filter", async ({ page }) => {
  const core = printing("Net of Snaring", "core-rulebook");
  const newer = printing("Net of Snaring", "ultimate-equipment");
  const weapon = printing("Net of Snaring", "dragonslayers-handbook");
  await page.goto("#/browse/kind/item?l=N");
  const link = (e: Stub) => page.locator(`.entry-list a[href="#/entry/${e.id}"]`);
  await expect(link(weapon)).toBeVisible();
  await expect(link(core)).toHaveCount(0);
  await link(newer).click();
  await expect(menu(page).locator("option")).toHaveText([newer, core].map(bookTitle));
  await expect(line(page)).toContainText("Same name, different text");
  await page.emulateMedia({ colorScheme: "dark" });
  await page.setViewportSize({ width: 1280, height: 840 });
  await menu(page).scrollIntoViewIfNeeded();
  await expect(line(page).locator("a")).toHaveAttribute("href", "#/entry/" + weapon.id);
  await expect(page.locator(".entry > .rich")).toContainText(/1 lb/);
  await menu(page).selectOption(core.id);
  await expect(page.locator(".entry > .rich")).toContainText(/6 lbs/);
  await page.goto("#/browse/kind/item?l=N&source=core-rulebook");
  await link(core).click();
  await expect(menu(page)).toHaveValue(core.id);
  await page.goto("#/search?q=Net%20of%20Snaring&kind=item&source=core-rulebook");
  await waitResults(page, "Net of Snaring");
  await page.locator(`.results a[href="#/entry/${core.id}"]`).click();
  await expect(menu(page)).toHaveValue(core.id);
});

test("Turning off a newer book changes the default and keeps its direct link", async ({ page }) => {
  const [off, viewed, other] = shield;
  await page.goto("#/");
  await waitHomeIdle(page);
  await writeMeta(page, "disabled_books", [off.source]);
  await page.reload();
  await waitHomeIdle(page);
  await page.goto("#/search?q=Throwing%20Shield&kind=item");
  await waitResults(page, "Throwing Shield");
  await page.locator(`.results a[href="#/entry/${viewed.id}"]`).click();
  await expect(menu(page).locator("option")).toHaveText([viewed, other].map(bookTitle));
  const dimmed = line(page).locator(".printing[data-inactive='true']");
  await expect(dimmed.locator(".tag")).toHaveText("Inactive");
  await expect(dimmed.locator("a")).toHaveAttribute("href", "#/entry/" + off.id);
  await dimmed.locator("a").click();
  await current(page, off.id);
  await expect(page.locator(".disabled-book-notice")).toBeVisible();
  await expect(menu(page)).toHaveCount(0);
  await open(page, printing("Net of Snaring", "core-rulebook").id);
  await expect(line(page)).toContainText("Inactive");
  await expect(menu(page)).toHaveCount(0);
});

test("An active secondary credit keeps Atlatl available and newer than Ultimate Combat", async ({ page }) => {
  const newer = printing("Atlatl", "ranged-tactics-toolbox");
  const older = printing("Atlatl", "ultimate-combat");
  await page.goto("#/");
  await waitHomeIdle(page);
  await writeMeta(page, "disabled_books", [newer.source]);
  await page.reload();
  await waitHomeIdle(page);
  await page.goto("#/search?q=Atlatl&kind=item");
  await waitResults(page, "Atlatl");
  await expect(page.locator(`.results a[href="#/entry/${older.id}"]`)).toHaveCount(0);
  await page.locator(`.results a[href="#/entry/${newer.id}"]`).click();
  await expect(menu(page).locator("option")).toHaveText(["Ultimate Equipment", "Ultimate Combat"]);
  await menu(page).selectOption(older.id);
  await expect(menu(page)).toHaveValue(older.id);
  await expect(menu(page).locator("option")).toHaveText(["Ultimate Equipment", "Ultimate Combat"]);
  await page.goto("#/browse/kind/item?l=A");
  await expect(page.locator(`.entry-list a[href="#/entry/${newer.id}"]`)).toBeVisible();
  await expect(page.locator(`.entry-list a[href="#/entry/${older.id}"]`)).toHaveCount(0);
  await page.goto("#/browse/kind/item?l=A&source=ultimate-combat");
  await expect(page.locator(`.entry-list a[href="#/entry/${older.id}"]`)).toBeVisible();
});

test("Repeated book labels stay distinct when switching Unnatural Aura versions", async ({ page }) => {
  const first = printing("Unnatural Aura", "bestiary-4", "rule");
  const second = printing("Unnatural Aura", "bestiary-2", "rule");
  await page.goto("#/");
  await waitHomeIdle(page);
  await writeMeta(page, "disabled_books", ["bestiary-4"]);
  await page.reload();
  await waitHomeIdle(page);
  await open(page, first.id);
  const labels = ["Bestiary 2 (1)", "Bestiary 2 (2)"];
  await expect(menu(page).locator("option")).toHaveText(labels);
  await menu(page).selectOption({ label: labels[1] });
  await current(page, second.id);
  await expect(menu(page).locator("option")).toHaveText(labels);
  await expect(menu(page)).toHaveValue(second.id);
});

test("Standalone rules can switch books but identical printings, indexes and rewrites keep links", async ({ page }) => {
  await page.goto("#/");
  await waitReady(page);
  const scent = printing("Scent", "core-rulebook", "rule");
  await open(page, scent.id);
  await expect(menu(page)).toHaveValue(scent.id);
  await expect(menu(page).locator("option")).toHaveText(["Bestiary 5", "Bestiary", "Core Rulebook"]);
  for (const stub of [
    printing("Sociable", "advanced-race-guide", "racial_trait"),
    printing("Horse", "ultimate-equipment"),
    printing("Rings", "ultimate-equipment", "rule"),
    printing("Feat Descriptions", "ultimate-combat", "rule"),
    printing("Equipment", "core-rulebook", "rule"),
  ]) {
    await open(page, stub.id);
    await expect(line(page).locator("a").first()).toBeVisible();
    await expect(menu(page)).toHaveCount(0);
  }
});

test("A revised feat shows no line on the base page or the revision's page", async ({ page }) => {
  // A revision whose base is the only other entry of that kind and title: nothing but the
  // revision edge joins the two, so any line would repeat the revision notice.
  const byTitle = new Map<string, Stub[]>();
  for (const stub of corpus.catalog.entries) {
    const key = `${stub.kind}\u0000${norm(stub.title)}`;
    byTitle.set(key, [...(byTitle.get(key) ?? []), stub]);
  }
  const pair = [...corpus.entries.values()]
    .filter((entry) => entry.kind === "feat")
    .flatMap((entry) =>
      ((entry.relations ?? []) as any[])
        .filter((relation) => relation.kind === "revision")
        .map((relation) => ({ revision: entry.id as string, base: relation.target as string })),
    )
    .find(({ revision, base }) => {
      const stub = corpus.catalog.entries.find((candidate: Stub) => candidate.id === revision)!;
      const same = byTitle.get(`${stub.kind}\u0000${norm(stub.title)}`) ?? [];
      return same.length === 2 && same.some((candidate) => candidate.id === base);
    });
  expect(pair, "the library has a revised feat that no other book prints").toBeTruthy();
  // Every book on, so the revision's book is active and its notice shows on the base page.
  await page.goto("#/");
  await waitHomeIdle(page);
  await writeMeta(page, "disabled_books", []);
  await page.reload();
  await waitReady(page);
  await waitHomeIdle(page);
  await open(page, pair!.base);
  await expect(page.locator(".revision-notice")).toContainText("Revised by");
  await expect(line(page)).toHaveCount(0);
  await open(page, pair!.revision);
  await expect(line(page)).toHaveCount(0);
});

test("A creature that another book prints under the same name shows no line", async ({ page }) => {
  const byName = new Map<string, Stub[]>();
  for (const stub of corpus.catalog.entries) {
    if (stub.kind !== "creature") continue;
    const key = norm(stub.title);
    byName.set(key, [...(byName.get(key) ?? []), stub]);
  }
  const twins = [...byName.values()].find((stubs) => new Set(stubs.map((stub) => stub.source)).size > 1);
  expect(twins, "two books print a creature under one name").toBeTruthy();
  await page.goto("#/");
  await waitReady(page);
  for (const stub of twins!.slice(0, 2)) {
    await open(page, stub.id);
    await expect(line(page)).toHaveCount(0);
  }
});
