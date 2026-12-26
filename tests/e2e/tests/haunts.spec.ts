import { installedTest as test, expect, loadCorpus } from "./fixtures";
import { count, hitTitles, installLibrary, isMember, searchFor, waitControlled, bookStrip } from "./helpers";

// Haunts are a kind of their own (#618, schema 7), all under `entries/haunt/` with the ids they had as
// rules. The spec reads the compiled library, so a corpus that adds or drops a haunt changes the
// expected numbers with it.

const corpus = loadCorpus();
const haunts = corpus.catalog.entries.filter((stub: any) => stub.kind === "haunt");
const all = `${count(haunts.length)} haunts`;
/** The CR that each haunt prints. One prints "-", which is none. */
const printed = haunts.map((stub: any) => /"CR"[^0-9]*?(\d+(?:\/\d+)?|-)/.exec(JSON.stringify(corpus.entries.get(stub.id)!.body))?.[1]);
const BOOK = "horror-adventures";
const bookTitle: string = corpus.catalog.sources.find((source: any) => source.id === BOOK)!.title;
const escape = (text: string) => text.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");

test.beforeEach(async ({ page }) => {
  await installLibrary(page);
});

test("Home lists Haunts as a category and the list holds every haunt", async ({ page }) => {
  // Fewer than the 45 of the first library with this kind means that haunts got lost.
  expect(haunts.length).toBeGreaterThanOrEqual(45);
  await page.goto("#/");
  // Haunts sit under "More categories", with Traps and Afflictions.
  const category = page.locator("section[aria-labelledby=by-kind-more] a.cat").filter({
    has: page.locator(".cat-name", { hasText: /^Haunts$/ }),
  });
  await expect(category).toHaveCount(1);
  await expect(category.locator(".cat-count")).toHaveText(count(haunts.length));
  await category.click();
  await expect(page).toHaveURL(/#\/browse\/kind\/haunt$/);
  await expect(page.getByRole("heading", { level: 1, name: "Haunts", exact: true })).toBeVisible();
  await expect(page.locator("main .list-count")).toHaveText(all);
  await expect(page.locator(".entry-list a[href^='#/entry/ref/haunt/']")).toHaveCount(haunts.length);
  // Traps stay a list of their own: no haunt is among them.
  await page.goto("#/browse/kind/trap");
  await expect(page.getByRole("heading", { level: 1, name: "Traps", exact: true })).toBeVisible();
  await expect(page.locator(".entry-list a[href^='#/entry/ref/haunt/']")).toHaveCount(0);
});

test("Haunts filter by CR on their list and in search, and a haunt without one has none", async ({ page }) => {
  await page.goto("#/browse/kind/haunt");
  const main = page.locator("main");
  const listCount = main.locator(".list-count");
  await expect(listCount).toHaveText(all);
  const button = main.getByRole("button", { name: /^CR: / });
  await button.click();
  const panel = page.locator(`#${await button.getAttribute("aria-controls")}`);
  // The whole scale holds every haunt but the one that prints "-".
  await panel.locator(".cr-cell").first().click();
  await panel.locator(".cr-cell").last().click();
  expect(printed.filter((cr: string | undefined) => !cr || cr === "-")).toEqual(["-"]);
  await expect(listCount).toContainText(`${count(haunts.length - 1)} of ${all}`);
  await expect(main).toContainText("1 haunt is not listed: the library has no CR for it.");

  await page.goto("#/search?q=haunt&kind=haunt");
  const filters = page.locator(".filters");
  await filters.getByRole("button", { name: "CR: All CRs", exact: true }).click();
  const tens = printed.filter((cr: string | undefined) => cr === "10").length;
  expect(tens).toBeGreaterThan(1);
  await expect(filters.getByRole("checkbox", { name: `CR 10, ${tens} haunts`, exact: true })).toBeVisible();
});

test("A book lists its haunts as one of its parts, with the count", async ({ page }) => {
  const inBook = haunts.filter((stub: any) => isMember(stub, BOOK));
  expect(inBook.length, "Horror Adventures prints 26 haunts").toBe(26);

  await page.goto(`#/browse/book/${BOOK}`);
  await expect(page.getByRole("heading", { level: 1, name: bookTitle, exact: true })).toBeVisible();
  const part = bookStrip(page).getByRole("link", { name: "Haunts 26", exact: true });
  await part.click();
  await expect(page).toHaveURL(new RegExp(`#/browse/book/${escape(BOOK)}\\?kind=haunt$`));
  await expect(part).toHaveAttribute("aria-current", "true");
  const hrefs: string[] = await page.locator('.book-rows a[href^="#/entry/"]').evaluateAll((links) =>
    links.map((a) => decodeURIComponent((a.getAttribute("href") as string).slice("#/entry/".length).split("?")[0])));
  expect([...hrefs].sort()).toEqual(inBook.map((stub: any) => stub.id).sort());
});

test("A haunt page reads Haunt in its metadata line, not Rule", async ({ page }) => {
  const stub = haunts.find((candidate: any) => candidate.id === "ref/haunt/arcane-storm") ?? haunts[0];
  await page.goto(`#/entry/${stub.id}`);
  await expect(page.getByTestId("entry-title")).toHaveText(stub.title);
  const meta = page.locator(".entry-meta");
  await expect(meta).toHaveText(/^Haunt·\S/);
  await expect(meta.getByRole("link", { name: "Haunt", exact: true })).toHaveAttribute("href", /#\/browse\/kind\/haunt/);
  await expect(meta.getByRole("link", { name: "Rule", exact: true })).toHaveCount(0);
});

test("Search names Haunts in the Kind menu and ranks a haunt first for its own name", async ({ page }) => {
  await searchFor(page, "arcane storm");
  const trigger = page.locator(".filters #filter-btn-kind");
  await trigger.click();
  const panel = page.locator(`#${await trigger.getAttribute("aria-controls")}`);
  const row = panel.getByRole("checkbox", { name: /^Kind Haunts, / });
  await expect(row).toHaveCount(1);
  await expect(row).toHaveAccessibleName(/^Kind Haunts, [\d,]+ entr(?:y|ies)$/);

  // A haunt has no search aliases (the compiler gives aliases to rules only), so its own name
  // reaches it through its title, and it comes first.
  expect((await hitTitles(page))[0]).toBe("Arcane Storm");
  await expect(page.locator(".results .hit-link").first()).toHaveAttribute("href", "#/entry/ref/haunt/arcane-storm");

  await row.check();
  await expect(trigger).toHaveText("Kind: Haunts");
  expect(new URL(page.url()).hash).toContain("kind=haunt");
  await expect(page.locator(".results .hit").first()).toBeVisible();
});

test("A haunt opens offline", async ({ page, context }) => {
  await waitControlled(page);
  await context.setOffline(true);
  const stub = haunts.find((candidate: any) => candidate.id === "ref/haunt/arcane-storm") ?? haunts[0];
  await page.goto("#/browse/kind/haunt");
  await expect(page.getByRole("heading", { level: 1, name: "Haunts", exact: true })).toBeVisible();
  await page.locator(`.entry-list a[href="#/entry/${stub.id}"]`).click();
  await expect(page.getByTestId("entry-title")).toHaveText(stub.title);
  await expect(page.locator(".entry-meta")).toHaveText(/^Haunt·\S/);
  await expect(page.locator(".entry > .rich")).not.toBeEmpty();
});
