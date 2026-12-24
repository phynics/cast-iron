import { installedTest, expect, loadCorpus } from "./fixtures";
import {
  bookPlacements,
  bookReadingOrder,
  bookTrees,
  chapterIds,
  CONTENTS_HIDDEN_KINDS,
  installLibrary,
  isMember,
  listedChapterTitles,
  listedChapters,
  openBookGroups,
  searchFor,
  storedMeta,
  visibleWithout,
} from "./helpers";

const corpus = loadCorpus();
const sources: any[] = corpus.catalog.sources;
/** The corpus marks two books third party (#189); they are opt-in, so a settled profile starts with the rest. */
const paizo = sources.filter((source) => !source.third_party);
const escape = (text: string) => text.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
const grouped = (n: number) => n.toLocaleString("en-US");

/** The tier table, restated independently of the Rust code: this is what the page promises. */
const tiers: { label: string; categories: string[]; open: boolean }[] = [
  { label: "Rulebooks", categories: ["RPG"], open: true },
  { label: "Player Companions", categories: ["Player Companion"], open: false },
  { label: "Campaign Setting", categories: ["Campaign Setting"], open: false },
  { label: "Adventures", categories: ["Adventure Path", "Module", "Society"], open: false },
  { label: "Other", categories: [], open: false },
  { label: "Third party", categories: [], open: false },
];
const tierOf = (source: any) => {
  if (source.third_party) return "Third party";
  const fromCategory = tiers.find((tier) => tier.categories.includes(source.category))?.label ?? "Other";
  // A recognized series kind with no reviewed category still belongs to Adventures (#159).
  return fromCategory === "Other" && source.series_kind ? "Adventures" : fromCategory;
};
const inTier = (label: string) => sources.filter((source) => tierOf(source) === label);

/** `2009-08-01` as the page writes it: a fixed English month table, then the year. */
const MONTHS = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
const monthYear = (date: string | undefined) => {
  const match = /^(\d{4})(?:-(\d{2}))?/.exec(date ?? "");
  if (!match) return undefined;
  const month = match[2] ? Number(match[2]) : 0;
  return month >= 1 && month <= 12 ? `${MONTHS[month - 1]} ${match[1]}` : match[1];
};
/** Entries per book as Books counts them: every catalog entry that belongs to the book, one count per member book. */
const entriesOf = (source: any): number =>
  corpus.catalog.entries.filter((stub: any) => isMember(stub, source.id)).length;

installedTest.beforeEach(async ({ page }) => {
  await installLibrary(page);
});

installedTest("Books opens with a title, one count line and a link to Manage books, with no lede or sort", async ({ page }) => {
  await page.goto("#/books");
  await expect(page.getByRole("heading", { level: 1, name: "Books", exact: true })).toBeVisible();
  const count = page.locator(".books-count");
  // Every Paizo book active is the Paizo Everything set; the marked third-party books stay off.
  await expect(count).toHaveText(`${grouped(paizo.length)} of ${grouped(sources.length)} books active · Paizo Everything`);
  await expect(count).toHaveAttribute("aria-live", "polite");
  await expect(page.getByRole("link", { name: "Manage books", exact: true })).toHaveAttribute("href", "#/books/manage");

  // Nothing between the count line and the groups explains itself. The find field's status line
  // (#587) is a live region that stays empty until a search is on.
  await expect(page.locator(".wide > p:not(.book-find-status)")).toHaveCount(1);
  await expect(page.locator(".book-find-status")).toHaveText("");
  await expect(page.locator(".hint, .count-scope, .measure")).toHaveCount(0);
  await expect(page.getByText(/Open a book to read|Manage books appear in search|Disabling a book/)).toHaveCount(0);
  await expect(page.getByRole("navigation", { name: "Sort books" })).toHaveCount(0);
  await expect(page.locator(".book-sort, .sort-options")).toHaveCount(0);
  await expect(page.getByRole("button", { name: /Activate all|Deactivate all|Only Rulebooks/ })).toHaveCount(0);
});

installedTest("An old ?sort= link opens Books, and the address says so", async ({ page }) => {
  for (const sort of ["category", "date", "library", "title"]) {
    await page.goto(`#/books?sort=${sort}`);
    await expect(page.getByRole("heading", { level: 1, name: "Books", exact: true })).toBeVisible();
    await expect(page).toHaveURL(/#\/books$/);
    await expect(page.locator(".book-tier").first()).toBeVisible();
    await expect(page.getByRole("navigation", { name: "Sort books" })).toHaveCount(0);
  }
  // The redirect replaces the entry: one Back leaves Books instead of landing on the old URL.
  await page.goto("#/settings");
  await expect(page.getByRole("heading", { level: 1, name: "Settings" })).toBeVisible();
  await page.goto("#/books?sort=date");
  await expect(page).toHaveURL(/#\/books$/);
  await page.goBack();
  await expect(page).toHaveURL(/#\/settings$/);
});

installedTest("Groups are h2 disclosure buttons in tier order: Rulebooks open, the rest closed, with a muted count", async ({ page }) => {
  await page.goto("#/books");
  const present = tiers.filter((tier) => inTier(tier.label).length > 0);
  const groups = page.locator(".book-tier");
  await expect(groups).toHaveCount(present.length);
  expect(present[0].label).toBe("Rulebooks");
  for (const [index, tier] of present.entries()) {
    const group = groups.nth(index);
    const members = inTier(tier.label);
    const heading = group.getByRole("heading", { level: 2 });
    await expect(heading).toContainText(tier.label);
    const toggle = heading.getByRole("button");
    await expect(toggle).toHaveAttribute("aria-expanded", tier.open ? "true" : "false");
    // Adventures holds series group headings rather than one flat list (#159).
    const list = tier.label === "Adventures"
      ? group.locator(".adventure-series-groups")
      : group.locator("ul.book-directory");
    expect(await toggle.getAttribute("aria-controls")).toBe(await list.getAttribute("id"));
    // Every Paizo book starts active; the third-party group starts with none.
    const active = tier.label === "Third party" ? 0 : members.length;
    const tierCount = active === members.length
      ? `${grouped(members.length)} ${members.length === 1 ? "book" : "books"}`
      : `${grouped(active)} of ${grouped(members.length)} active`;
    await expect(group.locator(".tier-active")).toHaveText(tierCount);
    await expect(group.locator(".tier-chevron")).toHaveCount(1);
    expect((await toggle.boundingBox())!.height).toBeGreaterThanOrEqual(44);
    // A closed group builds no rows: its list is empty until the reader opens it. The open
    // group paints its rows at once.
    if (tier.open) {
      await expect(list.locator(".book-directory-item").first()).toBeVisible();
      const ids = await list.locator(".book-directory-item").evaluateAll((items) => items.map((item) => item.getAttribute("data-book-id")));
      expect([...ids].sort()).toEqual(members.map((source) => source.id).sort());
    } else {
      await expect(list.locator(".book-directory-item")).toHaveCount(0);
    }
  }
  // Only the group that starts open holds rows after the mount.
  await expect(page.locator(".book-directory-item")).toHaveCount(inTier("Rulebooks").length);

  // The group heading is a heading with one button; nothing else sits in it, and no group acts.
  await expect(page.locator(".book-tier .book-group-head").locator("a, input, button")).toHaveCount(present.length);
  await expect(page.locator("details.tier-details, .tier-summary, .tier-actions, .books-preset")).toHaveCount(0);

  // Opening and closing flips aria-expanded and the rows.
  const adventures = page.locator('.book-tier[data-tier="Adventures"]');
  const toggle = adventures.locator(".tier-toggle");
  await toggle.click();
  await expect(toggle).toHaveAttribute("aria-expanded", "true");
  await expect(adventures.locator(".book-directory-item").first()).toBeVisible();
  await toggle.press("Enter");
  await expect(toggle).toHaveAttribute("aria-expanded", "false");
  await expect(adventures.locator(".book-directory-item").first()).toBeHidden();
});

installedTest("A closed group holds no rows in the document, and opening it renders them", async ({ page }) => {
  await page.goto("#/books");
  await expect(page.locator(".book-tier").first()).toBeVisible();
  for (const tier of tiers.filter((tier) => !tier.open)) {
    const group = page.locator(`.book-tier[data-tier="${tier.label}"]`);
    if (!(await group.count())) continue;
    const members = inTier(tier.label);
    const list = group.locator("ul.book-directory");
    const toggle = group.locator(".tier-toggle");
    await expect(toggle).toHaveAttribute("aria-expanded", "false");
    // Nothing to build and nothing to hide: the rows do not exist yet.
    await expect(list.locator(".book-directory-item")).toHaveCount(0);
    await toggle.click();
    await expect(toggle).toHaveAttribute("aria-expanded", "true");
    if (tier.label === "Adventures") {
      await expect(group.locator(".adventure-group").first()).toBeVisible();
    }
    await expect(list.locator(".book-directory-item")).toHaveCount(members.length);
    const ids = await list.locator(".book-directory-item").evaluateAll((items) => items.map((item) => item.getAttribute("data-book-id")));
    expect([...ids].sort()).toEqual(members.map((source) => source.id).sort());
    // Closing hides them; the rows stay built, so a second open costs nothing.
    await toggle.click();
    await expect(toggle).toHaveAttribute("aria-expanded", "false");
    await expect(list.locator(".book-directory-item").first()).toBeHidden();
    await expect(list.locator(".book-directory-item")).toHaveCount(members.length);
  }
});

installedTest("A group heading looks different from a book row", async ({ page }) => {
  await page.goto("#/books");
  const heading = page.locator(".book-group-head").first();
  const title = page.locator(".book-directory-row .cat-name").first();
  const style = (locator: typeof heading) =>
    locator.evaluate((el) => {
      const css = getComputedStyle(el);
      return { family: css.fontFamily, weight: css.fontWeight, size: parseFloat(css.fontSize), background: css.backgroundColor, border: css.borderTopWidth };
    });
  const group = await style(heading);
  const row = await style(title);
  // Serif 700 above sans 600, larger, and with no fill or box.
  expect(group.family).not.toBe(row.family);
  expect(Number(group.weight)).toBe(700);
  expect(Number(row.weight)).toBe(600);
  expect(group.size).toBeGreaterThan(row.size);
  expect(group.background).toBe("rgba(0, 0, 0, 0)");
  expect(group.border).toBe("0px");
  const toggle = heading.getByRole("button");
  expect(await toggle.evaluate((el) => getComputedStyle(el).backgroundColor)).toBe("rgba(0, 0, 0, 0)");
  // The count is muted and not bold.
  const countStyle = await page.locator(".book-tier .tier-active").first().evaluate((el) => {
    const css = getComputedStyle(el);
    return { weight: css.fontWeight, color: css.color, ink: getComputedStyle(document.body).color };
  });
  expect(Number(countStyle.weight)).toBe(400);
  expect(countStyle.color).not.toBe(countStyle.ink);
  // The row is a link with a chevron and a hairline under it.
  const rowItem = page.locator(".book-directory-item").first();
  expect(await rowItem.evaluate((el) => getComputedStyle(el).borderBottomWidth)).toBe("1px");
  await expect(rowItem.locator("svg.book-chevron")).toHaveCount(1);
});

installedTest("Inside each tier the oldest book comes first and undated books come last", async ({ page }) => {
  await page.goto("#/books");
  await openBookGroups(page);
  for (const tier of tiers) {
    // Adventures no longer has one dated list: each series group has its own order (#159).
    if (tier.label === "Adventures") continue;
    const group = page.locator(`.book-tier[data-tier="${tier.label}"]`);
    if (!(await group.count())) continue;
    const ids: string[] = await group
      .locator(".book-directory-item")
      .evaluateAll((items) => items.map((item) => item.getAttribute("data-book-id") as string));
    const dated = ids
      .map((id) => sources.find((source) => source.id === id)?.publication_date as string | undefined)
      .map((date) => (/^\d{4}/.test(date ?? "") ? (date as string) : null));
    const known = dated.filter((date): date is string => date !== null);
    expect([...known].sort(), tier.label).toEqual(known);
    // An undated book never comes before a dated one.
    const firstUndated = dated.indexOf(null);
    if (firstUndated >= 0) expect(dated.slice(firstUndated).every((date) => date === null), tier.label).toBe(true);
  }
});

installedTest("A book row shows a month-year and an entry count, and the Inactive tag only on an inactive book", async ({ page }) => {
  const source = inTier("Rulebooks").find((candidate) => /^\d{4}-\d{2}/.test(candidate.publication_date ?? ""))!;
  await page.goto("#/books");
  const row = page.locator(`.book-directory-item[data-book-id="${source.id}"]`);
  const entries = entriesOf(source);
  await expect(row.locator(".cat-blurb")).toHaveText(`${monthYear(source.publication_date)} · ${grouped(entries)} ${entries === 1 ? "entry" : "entries"}`);
  await expect(row.locator(".tag")).toHaveCount(0);
  await expect(page.getByText("Disabled")).toHaveCount(0);

  // Deactivate it on Manage books: the row on Books ends with a muted Inactive label.
  await page.goto("#/books/manage");
  await openBookGroups(page);
  await page.locator(`.book-directory-item[data-book-id="${source.id}"]`)
    .getByRole("checkbox", { name: `Active ${source.title}`, exact: true }).uncheck();
  await page.goto("#/books");
  await expect(page.locator(".book-tier").first()).toBeVisible();
  const inactive = row.locator(".tag");
  await expect(inactive).toHaveText("Inactive");
  await expect(row.locator(".cat-blurb")).toContainText(`${grouped(entries)}`);
  // A label has no border and no fill (the row around it is the link).
  expect(await inactive.evaluate((el) => {
    const css = getComputedStyle(el);
    return [css.borderTopWidth, css.backgroundColor];
  })).toEqual(["0px", "rgba(0, 0, 0, 0)"]);
  await expect(page.locator(".books-count")).toHaveText(
    `${grouped(paizo.length - 1)} of ${grouped(sources.length)} books active · Custom`,
  );
  await expect(page.locator('.book-tier[data-tier="Rulebooks"] .tier-active')).toHaveText(
    `${grouped(inTier("Rulebooks").length - 1)} of ${grouped(inTier("Rulebooks").length)} active`,
  );
  // Every other row is untouched: only the row this test turned off joins the third-party rows
  // that are inactive by default.
  const thirdPartyCount = sources.filter((source) => source.third_party).length;
  await expect(page.locator(".book-directory-item .tag")).toHaveCount(1 + thirdPartyCount);
});

installedTest("The groups the reader opened stay open on Back, before the scroll position returns", async ({ page }) => {
  await page.goto("#/books");
  const adventures = page.locator('.book-tier[data-tier="Adventures"]');
  await adventures.locator(".tier-toggle").click();
  const items = adventures.locator(".book-directory-item");
  const count = await items.count();
  expect(count).toBeGreaterThan(8);
  const target = items.nth(count - 1);
  const id = (await target.getAttribute("data-book-id"))!;
  await target.scrollIntoViewIfNeeded();
  await page.evaluate(() => window.scrollBy(0, 40));
  const before = await page.evaluate(() => Math.round(window.scrollY));
  expect(before).toBeGreaterThan(200);
  await target.locator("a.book-directory-row").click();
  await expect(page).toHaveURL(new RegExp(`#/browse/book/${escape(id)}`));
  await page.goBack();
  await expect(page).toHaveURL(/#\/books$/);
  await expect(page.locator(".book-tier").first()).toBeVisible();
  // The group is open again and the position is where it was.
  await expect(adventures.locator(".tier-toggle")).toHaveAttribute("aria-expanded", "true");
  await expect(adventures.locator(".book-directory-item").last()).toBeVisible();
  await expect
    .poll(async () => Math.abs((await page.evaluate(() => Math.round(window.scrollY))) - before), { timeout: 5000 })
    .toBeLessThanOrEqual(2);

  // A group the reader closed stays closed: Rulebooks was open by default.
  await page.locator('.book-tier[data-tier="Rulebooks"] .tier-toggle').click();
  await expect(page.locator('.book-tier[data-tier="Rulebooks"] .tier-toggle')).toHaveAttribute("aria-expanded", "false");
  await page.goto("#/settings");
  await expect(page.getByRole("heading", { level: 1, name: "Settings" })).toBeVisible();
  await page.goto("#/books");
  await expect(page.locator('.book-tier[data-tier="Rulebooks"] .tier-toggle')).toHaveAttribute("aria-expanded", "false");
  await expect(adventures.locator(".tier-toggle")).toHaveAttribute("aria-expanded", "true");
});

installedTest("A book row is one link to its book page, with no checkbox, no inline tree and no Read link", async ({ page }) => {
  const book = bookTrees().find((candidate) => candidate.chapters.length > 0)!;
  await page.goto("#/books");
  await openBookGroups(page);
  const item = page.locator(`.book-directory-item[data-book-id="${book.source}"]`);
  const link = item.locator("a.book-directory-row");
  await expect(link).toHaveAttribute("href", `#/browse/book/${book.source}`);
  await expect(link).toContainText(book.title);

  // Nothing on the list expands, and nothing is called "Read ...".
  await expect(page.locator(".book-directory-item details")).toHaveCount(0);
  await expect(page.locator(".book-tree, [data-testid=book-tree], .book-tree-root")).toHaveCount(0);
  await expect(page.locator(".book-directory-item").getByRole("link", { name: /^Read / })).toHaveCount(0);

  // A row is a link and nothing else: no checkbox, no switch, a 56 px target for two lines.
  await expect(item.locator("input")).toHaveCount(0);
  await expect(page.locator(".book-directory-item input")).toHaveCount(0);
  const linkBox = (await link.boundingBox())!;
  expect(linkBox.height).toBeGreaterThanOrEqual(56);

  await link.click();
  await expect(page).toHaveURL(new RegExp(`#/browse/book/${escape(book.source)}`));
  await expect(page.getByRole("heading", { level: 1, name: book.title, exact: true })).toBeVisible();
  await expect(page.getByRole("navigation", { name: new RegExp(`Contents of ${escape(book.title)}`) })).toBeVisible();
});

installedTest("A book page opens with its title, a meta line and the contents, with no breadcrumb or toggle", async ({ page }) => {
  const book = bookTrees().find((candidate) => candidate.chapters.length > 0)!;
  const source = sources.find((row) => row.id === book.source)!;
  await page.goto(`#/browse/book/${book.source}`);
  const main = page.locator("main");
  await expect(main.getByRole("heading", { level: 1, name: book.title, exact: true })).toBeVisible();
  await expect(main.locator("nav.crumbs, .crumbs")).toHaveCount(0);
  await expect(main.getByRole("navigation", { name: "Breadcrumb" })).toHaveCount(0);
  // An active book shows no off line and no control that writes the book selection.
  await expect(page.locator(".book-off-line, .book-active-row")).toHaveCount(0);
  await expect(main.getByRole("checkbox", { name: "Active", exact: true })).toHaveCount(0);

  // Title, then meta, then In this book, then Contents, in that order.
  const entries = entriesOf(source);
  const meta = page.getByTestId("source-count");
  await expect(meta).toHaveText(`${monthYear(source.publication_date)} · ${grouped(entries)} ${entries === 1 ? "entry" : "entries"}`);
  const y = async (locator: ReturnType<typeof page.locator>) => (await locator.boundingBox())!.y;
  const order = [
    await y(main.getByRole("heading", { level: 1 })),
    await y(meta),
    await y(main.getByRole("heading", { level: 2, name: "In this book", exact: true })),
    await y(main.getByRole("heading", { level: 2, name: "Contents", exact: true })),
  ];
  expect([...order].sort((a, b) => a - b)).toEqual(order);

  // The old explanations are gone.
  await expect(page.locator(".order-note, .toc-flag, .toc-note")).toHaveCount(0);
  await expect(page.getByText(/Book contents still need review|How this list was made|Position unverified|check order|New entries \(page order\)/)).toHaveCount(0);
  // One quiet line under Contents says the order is a draft.
  const review = page.locator(".review-line");
  await expect(review).toHaveText("Section order not yet fully checked against the printed book");
  expect(await review.evaluate((el) => getComputedStyle(el).fontWeight)).toBe("400");
});

installedTest("A Contents chapter opens its own page under its book, and Back restores the position", async ({ page }) => {
  const core = sources.find((row) => row.id === "core-rulebook")!;
  const book = bookTrees().find((row) => row.source === core.id)!;
  await page.goto(`#/browse/book/${core.id}`);
  const tree = page.getByRole("navigation", { name: new RegExp(`Contents of ${escape(core.title)}`) });
  await expect(tree).toBeVisible();
  const chapters = listedChapters(book);
  const last = chapters[chapters.length - 1];
  const row = tree.locator(".toc-top > li").last();
  const link = row.locator(":scope > .toc-row a, :scope > a").first();
  await expect(link).toHaveAccessibleName(last.title);
  await expect(link).toHaveAttribute("href", new RegExp(`^#/browse/book/${escape(core.id)}/[^/]+$`));

  await row.scrollIntoViewIfNeeded();
  await page.evaluate(() => window.scrollBy(0, 40));
  const before = await page.evaluate(() => Math.round(window.scrollY));
  expect(before).toBeGreaterThan(200);
  await page.evaluate(() => new Promise<void>((resolve) => requestAnimationFrame(() => resolve())));
  const chapterUrl = new URL(page.url()).hash;
  const href = (await link.getAttribute("href"))!;
  // Programmatic activation keeps the measured offset: Playwright would first scroll the link
  // into view again, and that extra scroll is what Back would then restore.
  await link.evaluate((element) => (element as HTMLAnchorElement).click());
  await expect(page).toHaveURL(new RegExp(`${escape(href)}$`));
  const heading = page.getByTestId("chapter-title");
  await expect(heading).toHaveText(last.title);
  // The trail lists the pages between the Books tab and this page: the book, nothing else. It
  // never names the Books tab or the chapter the reader is on (#571).
  const crumbs = page.getByRole("navigation", { name: "Breadcrumb" });
  await expect(crumbs.locator("li")).toHaveText([core.title]);
  await expect(crumbs.getByRole("link", { name: core.title, exact: true })).toHaveAttribute(
    "href",
    `#/browse/book/${core.id}`,
  );
  await expect(crumbs.getByRole("link", { name: "Books", exact: true })).toHaveCount(0);
  await expect(crumbs.locator('[aria-current="page"]')).toHaveCount(0);
  await expect(page.locator('a.nav-link[aria-current="page"]')).toHaveText("Books");

  await page.goBack();
  await expect(page).toHaveURL(new RegExp(`${escape(chapterUrl)}$`));
  await expect(page.getByRole("navigation", { name: new RegExp(`Contents of ${escape(core.title)}`) })).toBeVisible();
  await expect
    .poll(async () => Math.abs((await page.evaluate(() => Math.round(window.scrollY))) - before), { timeout: 5000 })
    .toBeLessThanOrEqual(2);
});

installedTest("A chapter page opens an entry, and Next continues the book before Back returns to the chapter", async ({ page }) => {
  const core = sources.find((row) => row.id === "core-rulebook")!;
  const book = bookTrees().find((row) => row.source === core.id)!;
  const first = listedChapters(book)[0];
  const order = bookReadingOrder(book);
  const entryId = order.find((id, at) => {
    if (at >= order.length - 1) return false;
    const path = pathOfEntry(book, id);
    return path !== null && first.path.every((part, depth) => path[depth] === part);
  });
  expect(entryId, "the first chapter has an entry with a next entry").toBeTruthy();
  const entry = corpus.entries.get(entryId!)!;

  await page.goto(`#/browse/book/${core.id}`);
  const tree = page.getByRole("navigation", { name: new RegExp(`Contents of ${escape(core.title)}`) });
  const row = tree.locator(".toc-top > li").first();
  await row.locator(":scope > .toc-row a, :scope > a").first().click();
  await expect(page.getByTestId("chapter-title")).toBeVisible();
  await expect(page.getByTestId("chapter-title")).toHaveText(first.title);
  const chapterUrl = new URL(page.url()).hash;

  const entryLink = page.locator(`main a[href^="#/entry/${entryId}"]`).first();
  await expect(entryLink).toBeVisible();
  await entryLink.click();
  await expect(page.getByRole("heading", { level: 1, name: entry.title, exact: true })).toBeVisible();
  await expect(page.getByTestId("book-bar")).toBeVisible();
  // The entry sits under its book and its chapter page (#571). The footer holds no trail, and
  // the tab is Books.
  const entryPath = pathOfEntry(book, entryId!)!;
  const isChapterRow = entryPath.length === first.path.length;
  const trail = page.getByRole("navigation", { name: "Breadcrumb" });
  await expect(trail.locator("li")).toHaveText(isChapterRow ? [core.title] : [core.title, first.title]);
  await expect(trail.getByRole("link", { name: core.title, exact: true })).toHaveAttribute("href", `#/browse/book/${core.id}`);
  if (!isChapterRow) {
    await expect(trail.getByRole("link", { name: first.title, exact: true })).toHaveAttribute("href", new RegExp(`^#/browse/book/${escape(core.id)}/[^/]+$`));
  }
  await expect(page.locator(".book-trail")).toHaveCount(0);
  await expect(page.getByTestId("book-bar").getByText("In the book")).toBeVisible();
  await expect(page.locator('a.nav-link[aria-current="page"]')).toHaveText("Books");
  // Back from the entry returns to the chapter page it came from.
  await page.goBack();
  await expect(page).toHaveURL(new RegExp(`${escape(chapterUrl)}$`));
  await expect(page.getByTestId("chapter-title")).toBeVisible();

  // Open the same entry again and step once; two Backs walk the entry and the chapter back.
  await expect(entryLink).toBeVisible();
  await entryLink.click();
  const next = page.locator('.book-steps a[rel="next"]');
  await expect(next).toBeVisible();
  const nextTitle = (await next.locator(".step-title").innerText()).trim();
  await next.click();
  await expect(page.getByRole("heading", { level: 1, name: nextTitle, exact: true })).toBeVisible();
  await page.goBack();
  await expect(page.getByRole("heading", { level: 1, name: entry.title, exact: true })).toBeVisible();
  await page.goBack();
  await expect(page).toHaveURL(new RegExp(`${escape(chapterUrl)}$`));
  await expect(page.getByTestId("chapter-title")).toBeVisible();
});

/** The breadcrumb of an entry opened from `book` (#571): the book, then the chapter page above the entry, unless the entry is that chapter's own row. */
function bookTrail(book: ReturnType<typeof bookTrees>[number], id: string): string[] {
  const path = pathOfEntry(book, id)!;
  const chapter = listedChapters(book).find((row) => row.path.every((part, depth) => path[depth] === part));
  return !chapter || path.length === chapter.path.length ? [book.title] : [book.title, chapter.title];
}

installedTest("An entry opened without a book lists its kind list, never Home, a tab or a printed section", async ({ page }) => {
  const crumbs = page.locator("main nav.crumbs");
  for (const [id, kind, label] of [
    ["ref/spell/fireball", "spell", "Spells"],
    ["ref/feat/power-attack", "feat", "Feats"],
  ]) {
    await page.goto(`#/entry/${id}`);
    await expect(page.getByTestId("entry-title")).toBeVisible();
    await expect(crumbs.locator("li")).toHaveText([label]);
    await expect(crumbs.locator("li > span")).toHaveCount(0);
    await expect(crumbs.getByRole("link", { name: label, exact: true })).toHaveAttribute("href", `#/browse/kind/${kind}`);
    await expect(page.locator('a.nav-link[aria-current="page"]')).toHaveText("Home");
  }
});

installedTest("An add-on, and a rule without a parent, open with no breadcrumb", async ({ page }) => {
  for (const id of [
    "ref/carried/mythic-adventures/feats/power-attack/mythic",
    "ref/ability/advanced-weapon-training",
  ]) {
    await page.goto(`#/entry/${id}`);
    await expect(page.getByTestId("entry-title")).toBeVisible();
    await expect(page.locator("main nav.crumbs")).toHaveCount(0);
    await expect(page.getByRole("navigation", { name: "Breadcrumb" })).toHaveCount(0);
  }
});

installedTest("A rule with a parent entry lists its parent chain and nothing else", async ({ page }) => {
  // The Barbarian class rule sits under the Barbarian class page.
  await page.goto("#/entry/ref/rule/class-barbarian/barbarian");
  await expect(page.getByTestId("entry-title")).toBeVisible();
  const crumbs = page.locator("main nav.crumbs");
  await expect(crumbs.locator("li")).toHaveText(["Barbarian"]);
  await expect(crumbs.getByRole("link", { name: "Barbarian", exact: true })).toHaveAttribute("href", "#/entry/ref/class/barbarian");
});

installedTest("An entry opened from a chapter lists its book and its chapter page, and the footer holds no trail", async ({ page }) => {
  const core = sources.find((row) => row.id === "core-rulebook")!;
  const book = bookTrees().find((row) => row.source === core.id)!;
  const skills = listedChapters(book).find((row) => row.title === "Skills")!;
  expect(skills, "Core Rulebook has a Skills chapter").toBeTruthy();
  const id = bookReadingOrder(book).find((candidate) => {
    const path = pathOfEntry(book, candidate);
    return path !== null && path.length > skills.path.length && skills.path.every((part, depth) => path[depth] === part);
  })!;
  expect(id, "the Skills chapter has an entry below its row").toBeTruthy();
  await page.goto(`#/entry/${id}?book=${core.id}`);
  await expect(page.getByTestId("entry-title")).toBeVisible();
  const crumbs = page.getByRole("navigation", { name: "Breadcrumb" });
  await expect(crumbs.locator("li")).toHaveText(["Core Rulebook", "Skills"]);
  await expect(crumbs.getByRole("link", { name: "Core Rulebook", exact: true })).toHaveAttribute("href", `#/browse/book/${core.id}`);
  await expect(crumbs.getByRole("link", { name: "Skills", exact: true })).toHaveAttribute("href", /^#\/browse\/book\/core-rulebook\/skills/);
  await expect(page.getByTestId("book-bar")).toBeVisible();
  await expect(page.locator(".book-trail, [data-testid=book-bar] ol")).toHaveCount(0);
  await expect(page.locator('a.nav-link[aria-current="page"]')).toHaveText("Books");
  // Following the chapter crumb opens the chapter page, which lists the book alone.
  await crumbs.getByRole("link", { name: "Skills", exact: true }).click();
  await expect(page.getByTestId("chapter-title")).toHaveText("Skills");
  await expect(page.getByRole("navigation", { name: "Breadcrumb" }).locator("li")).toHaveText(["Core Rulebook"]);
});

installedTest("An add-on that a book places keeps the book trail, so it stays steady while the reader steps with Next", async ({ page }) => {
  const placed = bookPlacements();
  const hit = [...corpus.entries.values()].find((entry: any) => {
    const source = placed.get(entry.id);
    const book = bookTrees().find((row) => row.source === source);
    return (
      book !== undefined
      && !sources.find((row) => row.id === source)?.third_party
      && (entry.relations ?? []).some((relation: any) => relation.kind === "variant" || (relation.kind === "addon" && ["mythic", "stamina", "changes"].includes(relation.label)))
      && bookReadingOrder(book).includes(entry.id)
    );
  }) as any;
  expect(hit, "a book of the corpus places an add-on in its Contents").toBeTruthy();
  const book = bookTrees().find((row) => row.source === placed.get(hit.id))!;
  await page.goto(`#/entry/${hit.id}?book=${book.source}`);
  await expect(page.getByTestId("entry-title")).toBeVisible();
  await expect(page.getByRole("navigation", { name: "Breadcrumb" }).locator("li")).toHaveText(bookTrail(book, hit.id));
  // The same add-on opened without the book has none.
  await page.goto(`#/entry/${hit.id}`);
  await expect(page.getByTestId("entry-title")).toBeVisible();
  await expect(page.locator("main nav.crumbs")).toHaveCount(0);
});

installedTest("An entry opened from search outside the first active book shows no previous or next", async ({ page }) => {
  // The reading footer belongs to `?book=`: an entry opened from a search result carries none, so
  // an entry that only another book places has no reading footer, whatever the first book in
  // book order is. Stay in the Rulebooks tier, which search opens by default, so the hit is visible.
  const first = bookTrees()[0];
  const otherBook = sources.find(
    (source) => source.category === "RPG" && source.id !== first.source && !source.third_party,
  )!;
  const placed = bookPlacements();
  const other = [...corpus.entries.values()]
    .find((entry) => placed.get(entry.id) === otherBook.id && entry.title.trim().length > 3)!;
  expect(other, "the compiled corpus has an entry outside the first book").toBeTruthy();
  await searchFor(page, other.title);
  const result = page.locator(`.results a[href^="#/entry/${other.id}"]`).first();
  await expect(result).toBeVisible();
  await result.click();
  await expect(page.getByRole("heading", { level: 1, name: other.title, exact: true })).toBeVisible();
  await expect(page.locator(".book-bar")).toHaveCount(0);
  await expect(page.locator(".book-steps a")).toHaveCount(0);
});

installedTest("The reading footer needs ?book=, and its eyebrow says draft order for a book with open questions", async ({ page }) => {
  // The first book in book order is the old fallback: its entry shows no footer without ?book=.
  const first = bookTrees().find((book) => bookReadingOrder(book).length > 0)!;
  const entryId = bookReadingOrder(first)[0];
  const title = corpus.entries.get(entryId)!.title;
  await page.goto(`#/entry/${entryId}`);
  await expect(page.getByRole("heading", { level: 1, name: title, exact: true })).toBeVisible();
  await expect(page.getByTestId("book-bar")).toHaveCount(0);
  await page.goto(`#/entry/${entryId}?book=${first.source}`);
  await expect(page.getByRole("heading", { level: 1, name: title, exact: true })).toBeVisible();
  await expect(page.getByTestId("book-bar")).toBeVisible();

  // Every book of the pinned corpus has open order questions, so the plain `In the book` form
  // (no review items) is covered by the unit test of `where_line`.
  const drafted = bookTrees().find((book) =>
    book.review.length > 0
    && !sources.find((row) => row.id === book.source)?.third_party
    && bookReadingOrder(book).length > 1)!;
  const id = bookReadingOrder(drafted)[0];
  await page.goto(`#/entry/${id}?book=${drafted.source}`);
  await expect(page.getByRole("heading", { level: 1, name: corpus.entries.get(id)!.title, exact: true })).toBeVisible();
  await expect(page.locator(".book-where")).toHaveText("In the book · draft order");
});

function pathOfEntry(book: ReturnType<typeof bookTrees>[number], id: string): number[] | null {
  const walk = (nodes: any[], base: number[]): number[] | null => {
    for (const [index, node] of nodes.entries()) {
      const path = [...base, index];
      if (node.entry === id) return path;
      const found = walk(node.children ?? [], path);
      if (found) return found;
    }
    return null;
  };
  return walk(book.chapters, []);
}

installedTest("An inactive book shows one off line and no toggle; turning it on removes both", async ({ page }) => {
  const book = bookTrees().find((candidate) => candidate.chapters.length > 0)!;
  const source = sources.find((row) => row.id === book.source)!;
  // Read one entry from the book first, so the book page has a saved place to continue from.
  const read = bookReadingOrder(book)[0];
  await page.goto(`#/entry/${read}?book=${book.source}`);
  await expect(page.getByRole("heading", { level: 1, name: corpus.entries.get(read)!.title, exact: true })).toBeVisible();
  // The place is saved after the entry renders; leave only once it is stored.
  await expect
    .poll(async () => (((await storedMeta(page, "continue_points")) ?? []) as { source: string; entry_id: string }[])
      .find((point) => point.source === book.source)?.entry_id)
    .toBe(read);
  await page.goto("#/books/manage");
  await openBookGroups(page);
  const toggle = page.locator(`.book-directory-item[data-book-id="${book.source}"]`)
    .getByRole("checkbox", { name: `Active ${source.title}`, exact: true });
  await toggle.uncheck();
  await expect(toggle).not.toBeChecked();

  // The book page shows the line and no way to change the choice, only a link to Manage books.
  await page.goto(`#/browse/book/${book.source}`);
  const off = page.getByTestId("book-off-line");
  await expect(off).toContainText("This book is turned off. Its entries don't appear in search or lists.");
  await expect(page.locator(".book-active-row")).toHaveCount(0);
  await expect(page.getByRole("checkbox", { name: "Active", exact: true })).toHaveCount(0);
  const manage = off.getByRole("link", { name: "Manage books", exact: true });
  await expect(manage).toHaveAttribute("href", "#/books/manage");
  // Document order: the saved place first, then the off line, then In this book. The saved place
  // loads after the page, so wait for it before reading the order.
  await expect(page.getByTestId("continue-reading")).toBeVisible();
  const order = await page.locator("main").evaluate((main) => {
    const at = (selector: string) => {
      const found = main.querySelector(selector);
      return found ? Array.from(main.querySelectorAll("*")).indexOf(found) : -1;
    };
    return [at('[data-testid="continue-reading"]'), at('[data-testid="book-off-line"]'), at(".book-in-this-book")];
  });
  expect(order[0]).toBeGreaterThan(-1);
  expect(order[0]).toBeLessThan(order[1]);
  expect(order[1]).toBeLessThan(order[2]);
  // A chapter page of the same book says the same, with the same link.
  const chapter = chapterIds(book)[0];
  await page.goto(`#/browse/book/${book.source}/${chapter.id}`);
  await expect(page.getByTestId("book-off-line").getByRole("link", { name: "Manage books", exact: true }))
    .toHaveAttribute("href", "#/books/manage");
  // The link opens Manage books with focus on its heading, and no scroll to a row.
  await page.goto(`#/browse/book/${book.source}`);
  await page.getByTestId("book-off-line").getByRole("link", { name: "Manage books", exact: true }).click();
  await expect(page).toHaveURL(/#\/books\/manage$/);
  const manageHeading = page.getByRole("heading", { level: 1, name: "Manage books", exact: true });
  await expect(manageHeading).toBeFocused();

  // Turning it on happens on Manage books; the line goes away on the book page.
  await page.goto("#/books/manage");
  await openBookGroups(page);
  await page.locator(`.book-directory-item[data-book-id="${book.source}"]`)
    .getByRole("checkbox", { name: `Active ${source.title}`, exact: true }).check();
  await page.goto(`#/browse/book/${book.source}`);
  await expect(page.getByRole("heading", { level: 1, name: book.title, exact: true })).toBeVisible();
  await expect(page.getByTestId("book-off-line")).toHaveCount(0);
  await expect(page.locator(".book-active-row")).toHaveCount(0);
});

installedTest("A book page links each kind it holds to the kind list filtered to the book", async ({ page }) => {
  const core = sources.find((row) => row.id === "core-rulebook")!;
  // Home's category order, which is what the section promises.
  const kindOrder: [string, string][] = [
    ["spell", "Spells"],
    ["feat", "Feats"],
    ["class", "Classes"],
    ["prestige_class", "Prestige classes"],
    ["class_option", "Class options"],
    ["race", "Races"],
    ["trait", "Traits"],
    ["item", "Items"],
    ["creature", "Creatures"],
    ["archetype", "Archetypes"],
    ["racial_trait", "Racial traits"],
    ["skill", "Skills"],
    ["affliction", "Afflictions"],
    ["trap", "Traps"],
    ["haunt", "Haunts"],
    ["deity", "Deities"],
    ["template", "Templates"],
  ];
  const expected = kindOrder
    .map(([kind, label]) => {
      const n = corpus.catalog.entries.filter(
        (stub: any) => stub.kind === kind && isMember(stub, core.id),
      ).length;
      return { kind, label, n };
    })
    .filter((row) => row.n > 0);
  expect(expected.length).toBeGreaterThan(1);

  await page.goto(`#/browse/book/${core.id}`);
  const section = page.locator(".book-in-this-book");
  await expect(section.getByRole("heading", { level: 2, name: "In this book", exact: true })).toBeVisible();
  const links = section.locator(".jump");
  await expect(links).toHaveCount(expected.length);
  for (const [index, row] of expected.entries()) {
    const link = links.nth(index);
    await expect(link.locator(".book-kind-label")).toHaveText(row.label);
    await expect(link.locator(".book-kind-count")).toHaveText(grouped(row.n));
    await expect(link).toHaveAttribute("href", `#/browse/kind/${row.kind}?source=${core.id}`);
  }
  // Rules has no list page, so it has no link.
  await expect(section.locator(".jump", { hasText: "Rules" })).toHaveCount(0);

  // The first link opens that kind filtered to the book, with the book pill on top.
  await links.first().click();
  const first = expected[0];
  await expect(page).toHaveURL(new RegExp(`#/browse/kind/${first.kind}\\?source=${escape(core.id)}$`));
  await expect(page.getByRole("heading", { level: 1, name: first.label })).toBeVisible();
  await expect(page.getByRole("button", { name: `Remove filter: ${core.title}`, exact: true })).toBeVisible();
});

installedTest("A chapter page links the list-page kinds it holds, counted from its own entries, in Home order", async ({ page }) => {
  const core = sources.find((row) => row.id === "core-rulebook")!;
  const book = bookTrees().find((row) => row.source === core.id)!;
  const kindOf = new Map<string, string>(corpus.catalog.entries.map((stub: any) => [stub.id, stub.kind]));
  const homeOrder = ["spell", "feat", "class", "prestige_class", "class_option", "race", "trait", "item",
    "creature", "archetype", "racial_trait", "skill", "affliction", "trap", "haunt", "deity", "template"];
  const labels: Record<string, string> = {
    spell: "Spells", feat: "Feats", class: "Classes", prestige_class: "Prestige classes",
    class_option: "Class options", race: "Races", trait: "Traits", item: "Items", creature: "Creatures",
    archetype: "Archetypes", racial_trait: "Racial traits", skill: "Skills", affliction: "Afflictions", trap: "Traps", haunt: "Haunts", deity: "Deities", template: "Templates",
  };
  const under = (node: any, found = new Set<string>()): Set<string> => {
    if (node.entry) found.add(node.entry);
    for (const child of node.children ?? []) under(child, found);
    return found;
  };
  let withLinks = 0;
  let withoutLinks = 0;
  for (const { path, id } of chapterIds(book)) {
    let node: any = { children: book.chapters };
    for (const index of path) node = node.children[index];
    const counts = new Map<string, number>();
    for (const entry of under(node)) {
      const kind = kindOf.get(entry);
      if (kind && homeOrder.includes(kind)) counts.set(kind, (counts.get(kind) ?? 0) + 1);
    }
    await page.goto(`#/browse/book/${core.id}/${id}`);
    await expect(page.getByTestId("chapter-title")).toBeVisible();
    const heading = page.getByRole("heading", { level: 2, name: "In this chapter", exact: true });
    if (counts.size === 0) {
      withoutLinks += 1;
      await expect(heading).toHaveCount(0);
      continue;
    }
    withLinks += 1;
    await expect(heading).toBeVisible();
    const links = page.locator(".book-in-this-book .jump");
    const expected = homeOrder.filter((kind) => counts.has(kind));
    await expect(links).toHaveCount(expected.length);
    for (const [index, kind] of expected.entries()) {
      const link = links.nth(index);
      await expect(link).toHaveText(`${labels[kind]} ${counts.get(kind)}`);
      await expect(link).toHaveAttribute("href", `#/browse/kind/${kind}?source=${core.id}`);
    }
  }
  expect(withLinks, "the Core Rulebook has chapters of list-page kinds").toBeGreaterThan(0);
  expect(withoutLinks, "the Core Rulebook has a rules-only chapter").toBeGreaterThan(0);
});

installedTest("The copyright is printed once, in the colophon at the bottom, each distinct notice once", async ({ page }) => {
  // The Council of Thieves Player's Guide carries the same notice twice, once as `© 2009` and
  // once as `Copyright 2009` with the title in front. The book set has no printed copy of it,
  // so the corpus keeps the import's joined notice. (Gods and Magic and the Advanced Player's
  // Guide were the examples until the corpus replaced their notices with the printed one.)
  const source = sources.find((row) => row.id === "council-of-thieves-players-guide")!;
  expect(source.copyright.split("Hank Woon").length - 1, "the corpus still repeats it").toBeGreaterThan(1);
  await page.goto(`#/browse/book/${source.id}`);
  await expect(page.getByRole("heading", { level: 1, name: source.title, exact: true })).toBeVisible();
  await expect(page.locator(".copyright")).toHaveCount(1);
  const text = await page.locator(".copyright").innerText();
  expect(text.split("2009").length - 1).toBe(1);
  expect(text).toContain("Hank Woon");
  // Nothing of it sits under the title: it is the last block, in a footer, before the page ends.
  const colophon = page.locator("footer.colophon");
  await expect(colophon).toHaveCount(1);
  await expect(colophon.locator(".copyright")).toHaveCount(1);
  await expect(colophon.getByRole("link", { name: "Legal and attribution" })).toHaveAttribute("href", "#/legal");
  const colophonY = (await colophon.boundingBox())!.y;
  expect(colophonY).toBeGreaterThan((await page.locator(".book-in-this-book").boundingBox())!.y);
  expect(colophonY).toBeGreaterThan((await page.locator(".book-contents").boundingBox())!.y);
  await expect(page.locator(".book > .copyright")).toHaveCount(0);
  // The Archives of Nethys line, when the book has one, follows the notices and precedes Legal.
  if (await colophon.locator(".aon-line").count()) {
    const lastNotice = await colophon.locator(".copyright").last().boundingBox();
    const aonLine = await colophon.locator(".aon-line").boundingBox();
    const legal = await colophon.getByRole("link", { name: "Legal and attribution" }).boundingBox();
    expect(aonLine!.y).toBeGreaterThan(lastNotice!.y);
    expect(legal!.y).toBeGreaterThan(aonLine!.y);
  }

  // A notice with another year is a different notice: both stay. (The Core Rulebook was the
  // example until the corpus replaced its notices with the single printed one.)
  const other = sources.find((row) => row.id === "pathfinder-29-mother-of-flies")!;
  await page.goto(`#/browse/book/${other.id}`);
  await expect(page.getByRole("heading", { level: 1, name: other.title, exact: true })).toBeVisible();
  const lines = await page.locator("footer.colophon .copyright").allInnerTexts();
  expect(lines.length).toBeGreaterThan(1);
  expect(new Set(lines).size).toBe(lines.length);
  expect(lines.join(" ")).toContain("2009");
  expect(lines.join(" ")).toContain("2010");
});

installedTest("Contents is one expanded list with no disclosure buttons and no kind that has a list page", async ({ page }) => {
  const kindOf = new Map<string, string>(corpus.catalog.entries.map((stub: any) => [stub.id, stub.kind]));
  const leaves = (node: any): string[] => [...(node.entry ? [node.entry] : []), ...(node.children ?? []).flatMap(leaves)];
  const book = bookTrees().find((candidate) =>
    candidate.chapters.some((chapter) => leaves(chapter).some((id) => kindOf.get(id) === "rule")),
  );
  if (!book) throw new Error("The compiled corpus has no book with a rules chapter.");
  await page.goto(`#/browse/book/${book.source}`);
  const tree = page.getByRole("navigation", { name: new RegExp(`Contents of ${escape(book.title)}`) });
  await expect(tree).toBeVisible();

  // Every branch is expanded except a hub whose own page already lists its children: still no
  // disclosure, and at least one ordinary branch keeps its rows.
  await expect(tree.locator("button[aria-expanded], details, summary")).toHaveCount(0);
  await expect(tree.locator(".toc-branch:not(.toc-hub) > .toc-list").first()).toBeVisible();

  // Only rules entries remain; every kind with a list page is reached through In this book.
  const hrefs: string[] = await tree.locator('a[href^="#/entry/"]').evaluateAll((links) => links.map((a) => a.getAttribute("href") as string));
  const kinds = new Set(hrefs.map((href) => kindOf.get(decodeURIComponent(href.slice("#/entry/".length).split("?")[0]))));
  expect(kinds.has("rule"), "rules stay in Contents").toBe(true);
  for (const kind of CONTENTS_HIDDEN_KINDS) expect(kinds.has(kind), `${kind} appears in Contents`).toBe(false);
  expect(kinds.has("feat"), "feats are reached by In this book, not Contents").toBe(false);
  expect(kinds.has("item"), "items are reached by In this book, not Contents").toBe(false);

  // The top level is every chapter that still has a row, in book order.
  const titles = (await tree.locator(".toc-top > li > .toc-row .toc-title").allInnerTexts())
    .map((title) => title.trim());
  expect(titles).toEqual(listedChapterTitles(book));
});

installedTest("A top-level chapter collapses only when the corpus marks it", async ({ page }) => {
  const bestiary = sources.find((row) => row.id === "bestiary")!;
  const book = bookTrees().find((row) => row.source === bestiary.id)!;
  const titled = (nodes: any[], title: string): any => {
    for (const node of nodes) {
      if (node.title === title) return node;
      const found = titled(node.children ?? [], title);
      if (found) return found;
    }
    return undefined;
  };
  const hub = titled(book.chapters, "Universal Monster Rules");
  expect(hub, "the Bestiary contents carry Universal Monster Rules").toBeTruthy();
  const count = (node: any): number =>
    (node.entry ? 1 : 0) + (node.children ?? []).reduce((sum: number, child: any) => sum + count(child), 0);

  await page.goto(`#/browse/book/${bestiary.id}`);
  const tree = page.getByRole("navigation", { name: new RegExp(`Contents of ${escape(bestiary.title)}`) });
  await expect(tree).toBeVisible();
  const row = tree.locator(".toc-top > li").filter({ has: page.getByText("Universal Monster Rules", { exact: true }) }).first();

  if (hub.collapse) {
    // The data corpus marks it: one row, the count, and the hub entry that lists the rules.
    await expect(row).toHaveClass(/toc-hub/);
    await expect(row.locator(".toc-count")).toHaveText(`${grouped(count(hub))} ${count(hub) === 1 ? "entry" : "entries"}`);
    await expect(row.locator(".toc-list")).toHaveCount(0);
    const link = row.locator(":scope > .toc-row a");
    await expect(link).toHaveAttribute("href", new RegExp(`^#/entry/${escape(hub.entry)}(\\?|$)`));
    await link.click();
    await expect(page.getByRole("heading", { level: 1, name: "Universal Monster Rules", exact: true })).toBeVisible();
    await expect(page.getByRole("link", { name: "Ability Damage and Drain", exact: true }).first()).toBeVisible();
  } else {
    // Unmarked: the row keeps its chapter page, and that page shows the printed sections.
    await expect(row).not.toHaveClass(/toc-hub/);
    await expect(row.locator(":scope > .toc-list")).toBeVisible();
    const link = row.locator(":scope > .toc-row a");
    await expect(link).toHaveAttribute("href", new RegExp(`^#/browse/book/${escape(bestiary.id)}/[^/]+$`));
    await link.click();
    await expect(page.getByTestId("chapter-title")).toHaveText("Universal Monster Rules");
    await expect(page.getByRole("heading", { level: 2, name: "Ability Damage and Drain", exact: true })).toBeVisible();
  }
});

installedTest("Bestiary 2 Contents lists its Universal Monster Rules chapter with the 28 rules it prints (corpus v0.1.25)", async ({ page }) => {
  const bestiary2 = sources.find((row) => row.id === "bestiary-2")!;
  const book = bookTrees().find((row) => row.source === bestiary2.id)!;
  const chapter = book.chapters.find((node: any) => node.title === "Universal Monster Rules");
  expect(chapter, "the Bestiary 2 tree carries Universal Monster Rules").toBeTruthy();
  // The 28 carried rules sit directly in the chapter; Lycanthropic Empathy, which the book
  // already placed, sits beside them.
  const carried = (chapter!.children ?? []).filter((node: any) =>
    String(node.entry).startsWith("ref/carried/bestiary/rules/universal-monster-rules/"),
  );
  expect(carried).toHaveLength(28);
  expect(carried.every((node: any) => node.entry && !(node.children ?? []).length)).toBe(true);
  // The chapter sits between Monsters A to Z and the catch-all, as the book prints it.
  const titles = listedChapterTitles(book);
  expect(titles.indexOf("Monsters A to Z")).toBeLessThan(titles.indexOf("Universal Monster Rules"));
  expect(titles.indexOf("Universal Monster Rules")).toBeGreaterThan(-1);

  await page.goto(`#/browse/book/${bestiary2.id}`);
  const tree = page.getByRole("navigation", { name: new RegExp(`Contents of ${escape(bestiary2.title)}`) });
  await expect(tree).toBeVisible();
  const row = tree.locator(".toc-top > li").filter({ has: page.getByText("Universal Monster Rules", { exact: true }) }).first();
  await expect(row).toBeVisible();
  await row.locator(":scope > .toc-row a").first().click();
  // Whether the corpus collapses the chapter into a page or keeps it open, every carried rule is reachable from it.
  const rules = page.locator("main").locator('a[href^="#/entry/ref/carried/bestiary/rules/universal-monster-rules/"]');
  await expect(rules.first()).toBeVisible();
  const hrefs = new Set(await rules.evaluateAll((links) => links.map((a) => (a.getAttribute("href") as string).split("?")[0])));
  for (const node of carried) expect(hrefs, node.title).toContain(`#/entry/${node.entry}`);
});

installedTest("A nested hub whose own page lists its children is one Contents row with its count", async ({ page }) => {
  const core = sources.find((row) => row.id === "core-rulebook")!;
  const book = bookTrees().find((row) => row.source === core.id)!;
  const titled = (nodes: any[], title: string): any => {
    for (const node of nodes) {
      if (node.title === title) return node;
      const found = titled(node.children ?? [], title);
      if (found) return found;
    }
    return undefined;
  };
  const hub = titled(book.chapters, "Using Skills");
  expect(hub, "the Core Rulebook contents carry Using Skills").toBeTruthy();
  const count = (node: any): number =>
    (node.entry ? 1 : 0) + (node.children ?? []).reduce((sum: number, child: any) => sum + count(child), 0);

  await page.goto(`#/browse/book/${core.id}`);
  const tree = page.getByRole("navigation", { name: new RegExp(`Contents of ${escape(core.title)}`) });
  await expect(tree).toBeVisible();
  const row = tree.locator(".toc-hub").filter({ has: page.getByText("Using Skills", { exact: true }) });
  await expect(row).toHaveCount(1);
  await expect(row.locator(".toc-count")).toHaveText(`${grouped(count(hub))} ${count(hub) === 1 ? "entry" : "entries"}`);
  await expect(row.locator(".toc-list")).toHaveCount(0);

  // The row links to the hub entry, which already lists the sections below it.
  const link = row.locator(":scope > .toc-row a");
  await expect(link).toHaveAttribute("href", new RegExp(`^#/entry/${escape(hub.entry)}(\\?|$)`));
  await link.click();
  await expect(page.getByRole("heading", { level: 1, name: "Using Skills", exact: true })).toBeVisible();
});

installedTest("Top-level chapter rows show a dotted leader, hidden in a narrow contents container", async ({ page }) => {
  const core = sources.find((row) => row.id === "core-rulebook")!;
  await page.setViewportSize({ width: 1280, height: 900 });
  await page.goto(`#/browse/book/${core.id}`);
  const tree = page.getByRole("navigation", { name: new RegExp(`Contents of ${escape(core.title)}`) });
  await expect(tree).toBeVisible();

  // An ordinary top-level row opens its chapter page; the leader and the count join the link.
  // A collapsed hub row is covered by its own test.
  const row = tree.locator(".toc-top > li:not(.toc-hub) > .toc-row").filter({ has: page.locator("a") }).first();
  const link = row.locator("a");
  const title = (await link.locator(".toc-title").innerText()).trim();
  const leader = row.locator(".toc-leader");
  await expect(leader).toHaveCount(1);
  await expect(leader).toBeVisible();
  expect(await leader.evaluate((el) => getComputedStyle(el).borderBottomStyle)).toBe("dotted");
  expect((await leader.boundingBox())!.width).toBeGreaterThan(8);
  await expect(row.locator(".toc-count")).toHaveCount(1);
  // The leader is decorative: the link keeps the title as its whole accessible name.
  await expect(link).toHaveAccessibleName(title);

  // Only the top level draws a leader; a nested section keeps a plain gap.
  const nested = tree.locator(".toc-list .toc-list .toc-leader").first();
  await expect(nested).toHaveCount(1);
  expect(await nested.evaluate((el) => getComputedStyle(el).display)).toBe("none");

  // Below a 340 px container the leader is hidden and the row keeps its 44 px target and link.
  await page.setViewportSize({ width: 320, height: 844 });
  await expect(leader).toBeHidden();
  expect(await leader.evaluate((el) => getComputedStyle(el).display)).toBe("none");
  expect((await row.boundingBox())!.height).toBeGreaterThanOrEqual(44);
  await expect(link).toHaveAttribute("href", new RegExp(`^#/browse/book/${escape(core.id)}/[^/]+$`));
  await expect(link).toHaveAccessibleName(title);
});

installedTest("The Core Rulebook has no archetype members, in the corpus or on its book page (#483)", async ({ page }) => {
  const core = sources.find((row) => row.id === "core-rulebook")!;
  // The expected count is the literal 0, not a number read from the corpus: an archetype that
  // came back as a member (the Deadeye Devotee leak) must fail here, whatever the corpus says.
  const archetypes = corpus.catalog.entries.filter((stub: any) => stub.kind === "archetype");
  expect(archetypes.length).toBeGreaterThan(1000);
  const members = archetypes.filter((stub: any) => isMember(stub, core.id)).map((stub: any) => stub.id);
  expect(members).toEqual([]);

  // The book page shows no Archetypes line, and the filtered list is empty.
  await page.goto(`#/browse/book/${core.id}`);
  const section = page.locator(".book-in-this-book");
  await expect(section.getByRole("heading", { level: 2, name: "In this book", exact: true })).toBeVisible();
  await expect(section.locator(".jump", { hasText: "Feats" })).toBeVisible();
  await expect(section.locator(".jump", { hasText: "Archetypes" })).toHaveCount(0);
  await page.goto(`#/browse/kind/archetype?source=${core.id}`);
  await expect(page.getByRole("heading", { level: 1, name: "Archetypes" })).toBeVisible();
  await expect(page.locator(".entry-list a[href^='#/entry/']")).toHaveCount(0);
});

installedTest("The Core Rulebook contents have no feat or item rows, and Feats opens the filtered list", async ({ page }) => {
  const core = sources.find((row) => row.id === "core-rulebook")!;
  await page.goto(`#/browse/book/${core.id}`);
  const tree = page.getByRole("navigation", { name: new RegExp(`Contents of ${escape(core.title)}`) });
  await expect(tree).toBeVisible();
  await expect(tree.locator("button[aria-expanded], details, summary")).toHaveCount(0);

  const kindOf = new Map<string, string>(corpus.catalog.entries.map((stub: any) => [stub.id, stub.kind]));
  const hrefs: string[] = await tree.locator('a[href^="#/entry/"]').evaluateAll((links) => links.map((a) => a.getAttribute("href") as string));
  const kinds = new Set(hrefs.map((href) => kindOf.get(decodeURIComponent(href.slice("#/entry/".length).split("?")[0]))));
  expect(kinds.has("feat")).toBe(false);
  expect(kinds.has("item")).toBe(false);
  expect(kinds.has("spell")).toBe(false);

  const feats = page.locator(".book-in-this-book .jump", { hasText: "Feats" });
  await expect(feats).toHaveAttribute("href", `#/browse/kind/feat?source=${core.id}`);
  await feats.click();
  await expect(page).toHaveURL(new RegExp(`#/browse/kind/feat\\?source=${escape(core.id)}$`));
  await expect(page.getByRole("heading", { level: 1, name: "Feats" })).toBeVisible();
  await expect(page.getByRole("button", { name: `Remove filter: ${core.title}`, exact: true })).toBeVisible();
});

installedTest("The catch-all chapter is not shown on any book page", async ({ page }) => {
  const withCatchAll = bookTrees().filter((book) => book.chapters.some((chapter) => chapter.title === "New entries (page order)"));
  expect(withCatchAll.length).toBeGreaterThan(0);
  for (const book of withCatchAll) {
    const title = corpus.catalog.sources.find((row: any) => row.id === book.source)?.title ?? book.title;
    await page.goto(`#/browse/book/${book.source}`);
    await expect(page.getByRole("heading", { level: 1, name: title, exact: true })).toBeVisible();
    await expect(page.getByText("New entries (page order)")).toHaveCount(0);
    await expect(page.getByText("More from this book")).toHaveCount(0);
  }
  // The Core Rulebook keeps a catch-all in the corpus, and its page lists none of its rows.
  const core = sources.find((row) => row.id === "core-rulebook")!;
  await page.goto(`#/browse/book/${core.id}`);
  await expect(page.getByRole("heading", { level: 1, name: core.title, exact: true })).toBeVisible();
  await expect(page.getByText("New entries (page order)")).toHaveCount(0);
  await expect(page.getByText("More from this book")).toHaveCount(0);
});

installedTest("A book with no chapter left keeps In this book and says when it has nothing to show", async ({ page }) => {
  const kindOf = new Map<string, string>(corpus.catalog.entries.map((stub: any) => [stub.id, stub.kind]));
  const hidden = CONTENTS_HIDDEN_KINDS;
  const shown = (node: any): boolean => {
    if (node.title === "New entries (page order)") return false;
    const entries = (n: any): string[] => [...(n.entry ? [n.entry] : []), ...(n.children ?? []).flatMap(entries)];
    const all = entries(node);
    return all.length === 0 || all.some((id) => !hidden.has(kindOf.get(id) as string));
  };
  const empty = bookTrees().find((book) => book.chapters.length > 0 && !book.chapters.some(shown));
  if (!empty) return; // Every installed book still has a listed chapter.
  const title = corpus.catalog.sources.find((row: any) => row.id === empty.source)?.title ?? empty.title;
  await page.goto(`#/browse/book/${empty.source}`);
  await expect(page.getByRole("heading", { level: 1, name: title, exact: true })).toBeVisible();
  await expect(page.locator(".toc")).toHaveCount(0);
  const note = page.getByText("This book has no entries to show.");
  if (await page.locator(".book-in-this-book .jump").count()) {
    await expect(page.getByRole("heading", { name: "In this book" })).toBeVisible();
    await expect(note).toHaveCount(0);
    // Contents says the links above hold everything, and carries no review line.
    await expect(page.getByText("Everything in this book is listed above.")).toBeVisible();
    await expect(page.locator(".review-line")).toHaveCount(0);
  } else {
    await expect(note).toBeVisible();
  }
});

installedTest("The old Game Mastery Guide address opens the merged book", async ({ page }) => {
  await page.goto("#/browse/book/gamemastery-guide");
  await expect(page.getByRole("heading", { level: 1, name: "Game Mastery Guide", exact: true })).toBeVisible();
  await expect(page.getByRole("navigation", { name: "Contents of GameMastery Guide" })).toBeVisible();
});

const titleOf = (id: string) => sources.find((source) => source.id === id)!.title as string;

installedTest("An old address of a deleted book tree opens the printed book (#420)", async ({ page }) => {
  // v0.1.24 deleted the PRPG Core Rulebook and Pathfinder RPG Bestiary listings. The address
  // opens the printed book that holds the same entries.
  for (const [old, current] of [
    ["prpg-core-rulebook", "core-rulebook"],
    ["pathfinder-rpg-bestiary", "bestiary"],
  ]) {
    await page.goto("#/");
    await page.goto(`#/browse/book/${old}`);
    await expect(page.getByRole("heading", { level: 1, name: titleOf(current), exact: true })).toBeVisible();
    await expect(page.locator(".toc")).toBeVisible();
    await expect(page.getByText("This library has no chapter order for this book.")).toHaveCount(0);
  }
});

installedTest("An old chapter address of a deleted book tree opens the printed book, not an empty chapter (#420)", async ({ page }) => {
  // The `Page order` and `Unpaged` chapters did not carry over; the same-named chapter address
  // and a position address (`?c=`) land on the replacement book's page.
  for (const address of [
    "#/browse/book/prpg-core-rulebook/page-order",
    "#/books/prpg-core-rulebook/unpaged",
    "#/browse/book/prpg-core-rulebook?c=1",
  ]) {
    await page.goto("#/");
    await page.goto(address);
    await expect(page.getByRole("heading", { level: 1, name: titleOf("core-rulebook"), exact: true }), address).toBeVisible();
    await expect(page.getByText("This chapter isn't in this book.")).toHaveCount(0);
    await expect(page.getByText("This library has no chapter order for this book.")).toHaveCount(0);
    // The address stays a book page: no chapter heading, and the contents list is shown.
    await expect(page.getByTestId("chapter-title")).toHaveCount(0);
    await expect(page.locator(".toc")).toBeVisible();
  }
  await page.goto("#/");
  await page.goto("#/browse/book/pathfinder-rpg-bestiary/page-order");
  await expect(page.getByRole("heading", { level: 1, name: titleOf("bestiary"), exact: true })).toBeVisible();
  await expect(page.locator(".toc")).toBeVisible();
});

installedTest("An old address of a deleted one-off tree opens Books (#420)", async ({ page }) => {
  // A blog post or comic issue was never a book. Its entries sit in the printed books they name.
  for (const address of [
    "#/browse/book/paizo-blog-sable-company-marine",
    "#/browse/book/pathfinder-comics-3/page-order",
    "#/browse/source/pathfinder-worldscape-2",
  ]) {
    await page.goto("#/");
    await page.goto(address);
    await expect(page.getByRole("heading", { level: 1, name: "Books", exact: true }), address).toBeVisible();
    await expect(page.getByText("This library has no chapter order for this book.")).toHaveCount(0);
  }
});

installedTest("A book page highlights the Books tab, also from an old publication link", async ({ page }) => {
  const book = bookTrees().find((candidate) => candidate.chapters.length > 0)!;
  await page.goto(`#/browse/book/${book.source}`);
  await expect(page.getByRole("heading", { level: 1, name: book.title, exact: true })).toBeVisible();
  await expect(page.locator('a.nav-link[aria-current="page"]')).toHaveCount(1);
  await expect(page.locator('a.nav-link[aria-current="page"]')).toHaveText("Books");

  // The old publication address is the book page: same tab, and the address becomes the book's.
  await page.goto("#/");
  await page.goto(`#/browse/source/${book.source}`);
  await expect(page.getByRole("heading", { level: 1, name: book.title, exact: true })).toBeVisible();
  await expect(page.locator('a.nav-link[aria-current="page"]')).toHaveText("Books");
  await expect(page).toHaveURL(new RegExp(`#/browse/book/${escape(book.source)}$`));
  await expect(page.locator('a.nav-link[href="#/"]')).not.toHaveAttribute("aria-current", "page");
  await page.goBack();
  await expect(page).toHaveURL(/#\/$/);
});

installedTest("Back from a book page returns to Books at the same scroll position", async ({ page }) => {
  await page.goto("#/books");
  await expect(page.locator(".book-tier").first()).toBeVisible();
  // Use the group that is open by default.
  const items = page.locator('.book-tier[data-tier="Rulebooks"] .book-directory-item');
  const count = await items.count();
  expect(count).toBeGreaterThan(3);
  const target = items.nth(count - 1);
  const id = (await target.getAttribute("data-book-id"))!;
  await target.scrollIntoViewIfNeeded();
  await page.evaluate(() => window.scrollBy(0, 40));
  const before = await page.evaluate(() => Math.round(window.scrollY));
  await target.locator("a.book-directory-row").click();
  await expect(page).toHaveURL(new RegExp(`#/browse/book/${escape(id)}`));
  await page.goBack();
  await expect(page).toHaveURL(/#\/books$/);
  await expect(page.locator(".book-tier").first()).toBeVisible();
  await expect
    .poll(async () => Math.abs((await page.evaluate(() => Math.round(window.scrollY))) - before), { timeout: 5000 })
    .toBeLessThanOrEqual(2);
});

installedTest("A book page shows a nested contents list with every branch expanded", async ({ page }) => {
  const kindOf = new Map<string, string>(corpus.catalog.entries.map((stub: any) => [stub.id, stub.kind]));
  const hidden = CONTENTS_HIDDEN_KINDS;
  const shown = (node: any): boolean => {
    if (node.title === "New entries (page order)") return false;
    const entries = (n: any): string[] => [...(n.entry ? [n.entry] : []), ...(n.children ?? []).flatMap(entries)];
    const all = entries(node);
    return all.length === 0 || all.some((id) => !hidden.has(kindOf.get(id) as string));
  };
  const book =
    bookTrees().find((candidate) =>
      candidate.chapters.some((chapter) =>
        (chapter.children ?? []).some((child) => (child.children ?? []).length > 0 && shown(child)) && shown(chapter),
      ),
    ) ?? bookTrees().find((candidate) => candidate.chapters.some((chapter) => (chapter.children ?? []).length > 0));
  if (!book) throw new Error("The compiled corpus has no book with nested contents.");

  await page.goto(`#/browse/book/${book.source}`);
  const tree = page.getByRole("navigation", { name: new RegExp(`Contents of ${escape(book.title)}`) });
  await expect(tree).toBeVisible();

  const listedTop = book.chapters.filter((chapter: any) => shown(chapter));
  const chapter: any = listedTop.find((candidate: any) => (candidate.children ?? []).some(shown) && (candidate.children ?? []).length > 0);
  const chapterIndex = listedTop.indexOf(chapter);
  const chapterRow = tree.locator(".toc-top > li").nth(chapterIndex);
  await expect(chapterRow.locator(":scope > .toc-row .toc-title")).toContainText(chapter.title);

  // The children are in the document without a click, inside one nested list.
  const children = chapterRow.locator(":scope > .toc-list > li");
  await expect(children.first()).toBeVisible();
  await expect(children).toHaveCount((chapter.children ?? []).filter(shown).length);
  await expect(tree.locator("details, summary, [aria-expanded]")).toHaveCount(0);

  // A deeper branch that is not collapsed is expanded too. A marked or automatic hub is
  // covered by its own test.
  const nested = chapterRow.locator(":scope > .toc-list > li.toc-branch:not(.toc-hub)").first();
  if (await nested.count()) {
    await expect(nested.locator(":scope > .toc-list > li").first()).toBeVisible();
  }
  // No row on the page carries a flag or a note about its position.
  await expect(page.locator(".toc-flag, .toc-note")).toHaveCount(0);

  // A `?c=` address marks the row it names, without a disclosure. It names the chapter by its
  // permanent id, so a pin that moves the row does not change what it opens.
  const firstListed = listedTop[0];
  const first = chapterIds(book)[0];
  await page.goto(`#/browse/book/${book.source}?c=~${encodeURIComponent(first.id)}`);
  const firstRow = page.locator(`#toc-${first.path[0] + 1}`);
  await expect(firstRow).toHaveAttribute("aria-current", "location");
  await expect(firstRow).toContainText(firstListed.title);
});

// ---- Find a book (#587) ---------------------------------------------------------------------

/** What the page promises, restated: case, accents and punctuation do not matter. */
const fold = (text: string) =>
  text
    .normalize("NFKD")
    .replace(/[̀-ͯ]/g, "")
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, " ")
    .trim();
const bestiaries = sources.filter((source) => fold(source.title).includes("bestiary"));
const findField = (page: any) => page.getByRole("searchbox", { name: "Find a book", exact: true });
const findStatus = (page: any) => page.locator(".book-find-status");
const rowIds = (scope: any) =>
  scope.locator(".book-directory-item").evaluateAll((items: Element[]) => items.map((item) => item.getAttribute("data-book-id")));

installedTest("Books has a labelled Find a book field beside the Manage books link", async ({ page }) => {
  await page.goto("#/books");
  const field = findField(page);
  await expect(field).toBeVisible();
  // The label is on screen, the placeholder says it again, and the field is a 44 px target.
  await expect(page.locator("label[for='book-find']")).toHaveText("Find a book");
  await expect(field).toHaveAttribute("placeholder", "Title or series");
  await expect(field).toHaveAttribute("autocomplete", "off");
  expect((await field.boundingBox())!.height).toBeGreaterThanOrEqual(44);
  // It sits under the count line, left of the link, in the filter row.
  const countBox = (await page.locator(".books-count").boundingBox())!;
  const fieldBox = (await field.boundingBox())!;
  const linkBox = (await page.getByRole("link", { name: "Manage books", exact: true }).boundingBox())!;
  expect(fieldBox.y).toBeGreaterThan(countBox.y);
  expect(fieldBox.x + fieldBox.width).toBeLessThanOrEqual(linkBox.x);
  // At most 22rem wide from 48rem; full width on a phone.
  await page.setViewportSize({ width: 1280, height: 900 });
  expect((await field.boundingBox())!.width).toBeLessThanOrEqual(22 * 16 + 1);
  // The link ends where the rows below it end (#986).
  const link = (await page.getByRole("link", { name: "Manage books", exact: true }).boundingBox())!;
  const row = (await page.locator(".book-directory-row").first().boundingBox())!;
  expect(Math.abs(link.x + link.width - (row.x + row.width))).toBeLessThan(2);
  await page.setViewportSize({ width: 390, height: 800 });
  const phone = (await field.boundingBox())!;
  const column = (await page.locator("main .wide").boundingBox())!;
  expect(phone.width).toBeGreaterThan(column.width - 4);
  // No search yet: today's page.
  await expect(findStatus(page)).toHaveText("");
  await expect(page.getByRole("button", { name: "Clear", exact: true })).toHaveCount(0);
});

installedTest("Typing bestiary leaves the books that hold it, opens their groups, and writes q into the address", async ({ page }) => {
  await page.goto("#/books");
  await findField(page).fill("bestiary");
  await expect(page).toHaveURL(/#\/books\?q=bestiary$/);
  expect(bestiaries.length).toBeGreaterThan(1);
  await expect(findStatus(page)).toContainText(`${grouped(bestiaries.length)} books match "bestiary"`);
  // Only the groups that hold a match are in the page, each open, each counting its matches.
  const wanted = tiers.filter((tier) => bestiaries.some((source) => tierOf(source) === tier.label));
  const groups = page.locator(".book-tier");
  await expect(groups).toHaveCount(wanted.length);
  expect(wanted.map((tier) => tier.label)).toContain("Rulebooks");
  for (const [index, tier] of wanted.entries()) {
    const group = groups.nth(index);
    const members = bestiaries.filter((source) => tierOf(source) === tier.label);
    await expect(group.locator(".tier-toggle")).toHaveAttribute("aria-expanded", "true");
    await expect(group.locator(".tier-active")).toHaveText(`${grouped(members.length)} ${members.length === 1 ? "match" : "matches"}`);
    // Adventures nests its rows in series, with their own count of matches.
    if (tier.label === "Adventures") {
      await expect(group.locator(".series-count").first()).toContainText(/match/);
    }
  }
  const shown = (await rowIds(page.locator("main"))) as string[];
  expect([...shown].sort()).toEqual(bestiaries.map((source) => source.id).sort());
  // The status is a live region, and the count line still counts every book.
  await expect(findStatus(page)).toHaveAttribute("role", "status");
  await expect(page.locator(".books-count")).toContainText(`of ${grouped(sources.length)} books active`);
  // Case and accents do not matter; the address follows the text as typed.
  await findField(page).fill("BÉSTIARY");
  await expect(findStatus(page)).toContainText(`${grouped(bestiaries.length)} books match "BÉSTIARY"`);
  await expect(page).toHaveURL(/#\/books\?q=B%C3%89STIARY$/);
  // The field keeps the focus and what was typed.
  await expect(findField(page)).toHaveValue("BÉSTIARY");
});

installedTest("Find a book also finds the books of a series and of a named group (#973)", async ({ page }) => {
  await page.goto("#/books");
  const series = sources.find((source) =>
    source.series_kind === "adventure-path" && source.series &&
    sources.some((other) => other.series === source.series && !fold(other.title).includes(fold(source.series!))))!.series!;
  const volumes = sources.filter((source) => fold(source.title).includes(fold(series)) || fold(source.series ?? "").includes(fold(series)));
  await findField(page).fill(series.toLowerCase());
  await expect(findStatus(page)).toContainText(volumes.length === 1 ? "1 book matches" : `${grouped(volumes.length)} books match`);
  const shown = (await rowIds(page.locator("main"))) as string[];
  expect([...shown].sort()).toEqual(volumes.map((source) => source.id).sort());

  await findField(page).fill("adventure paths");
  const path = sources.find((source) => source.series_kind === "adventure-path" && tierOf(source) === "Adventures")!;
  await expect(page.locator(`.book-directory-item[data-book-id="${path.id}"]`)).toBeVisible();
});

installedTest("A search keeps book order inside a group and never sorts alphabetically", async ({ page }) => {
  await page.goto("#/books");
  const before = (await rowIds(page.locator('.book-tier[data-tier="Rulebooks"]'))) as string[];
  const rulebookMatches = bestiaries.filter((source) => tierOf(source) === "Rulebooks").map((source) => source.id);
  expect(rulebookMatches.length).toBeGreaterThan(1);
  await findField(page).fill("bestiary");
  await expect(findStatus(page)).toContainText("match");
  const during = (await rowIds(page.locator('.book-tier[data-tier="Rulebooks"]'))) as string[];
  expect(during).toEqual(before.filter((id) => rulebookMatches.includes(id)));
});

installedTest("Clear empties the field and brings back the groups the reader had open", async ({ page }) => {
  await page.goto("#/books");
  // The reader opens Campaign Setting before searching; Rulebooks is open by default.
  const campaign = page.locator('.book-tier[data-tier="Campaign Setting"] .tier-toggle');
  await campaign.click();
  await expect(campaign).toHaveAttribute("aria-expanded", "true");
  await findField(page).fill("bestiary");
  await expect(findStatus(page)).toContainText("books match");
  // What the reader folds during a search is not remembered.
  await page.locator('.book-tier[data-tier="Rulebooks"] .tier-toggle').click();
  await expect(page.locator('.book-tier[data-tier="Rulebooks"] .tier-toggle')).toHaveAttribute("aria-expanded", "false");

  await findStatus(page).getByRole("button", { name: "Clear", exact: true }).click();
  await expect(findField(page)).toHaveValue("");
  await expect(findField(page)).toBeFocused();
  await expect(page).toHaveURL(/#\/books$/);
  await expect(findStatus(page)).toHaveText("");
  const present = tiers.filter((tier) => inTier(tier.label).length > 0);
  await expect(page.locator(".book-tier")).toHaveCount(present.length);
  for (const tier of present) {
    const open = tier.label === "Rulebooks" || tier.label === "Campaign Setting";
    await expect(page.locator(`.book-tier[data-tier="${tier.label}"] .tier-toggle`)).toHaveAttribute("aria-expanded", open ? "true" : "false");
  }
  // The groups count active books again.
  await expect(page.locator('.book-tier[data-tier="Rulebooks"] .tier-active')).toContainText("books");
});

installedTest("Escape clears the field, and Enter does nothing", async ({ page }) => {
  await page.goto("#/books");
  const field = findField(page);
  await field.fill("bestiary");
  await expect(page).toHaveURL(/q=bestiary/);
  await field.press("Enter");
  await expect(page).toHaveURL(/#\/books\?q=bestiary$/);
  await expect(field).toHaveValue("bestiary");
  await field.press("Escape");
  await expect(field).toHaveValue("");
  await expect(page).toHaveURL(/#\/books$/);
  await expect(field).toBeFocused();
  await expect(page.locator('.book-tier[data-tier="Adventures"] .tier-toggle')).toHaveAttribute("aria-expanded", "false");
});

installedTest("Escape pressed before the frame writes the address still empties the field", async ({ page }) => {
  await page.goto("#/books");
  const field = findField(page);
  // Type and press Escape in one task: the key has not reached the address yet.
  await field.evaluate((input: HTMLInputElement) => {
    input.value = "bestiary";
    input.dispatchEvent(new Event("input", { bubbles: true }));
    input.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true, cancelable: true }));
  });
  await expect(field).toHaveValue("");
  await expect(page).toHaveURL(/#\/books$/);
  await expect(findStatus(page)).toHaveText("");
  // Only spaces: the address holds no text, and Escape still empties the field.
  await field.fill("   ");
  await expect(page).toHaveURL(/#\/books$/);
  await field.press("Escape");
  await expect(field).toHaveValue("");
});

installedTest("A search with no match says so, shows no group, and offers Clear", async ({ page }) => {
  await page.goto("#/books");
  await findField(page).fill("xyz123");
  await expect(findStatus(page)).toContainText('No books match "xyz123".');
  await expect(page.locator(".book-tier")).toHaveCount(0);
  await expect(page.locator(".book-directory-item")).toHaveCount(0);
  await expect(page.getByRole("heading", { level: 2 })).toHaveCount(0);
  await findStatus(page).getByRole("button", { name: "Clear", exact: true }).click();
  await expect(page.locator(".book-tier").first()).toBeVisible();
  await expect(findStatus(page)).toHaveText("");
});

installedTest("An address with q opens the filtered list, and Back from a book restores the text and the rows", async ({ page }) => {
  await page.goto("#/books?q=bestiary");
  await expect(findField(page)).toHaveValue("bestiary");
  await expect(findStatus(page)).toContainText(`${grouped(bestiaries.length)} books match "bestiary"`);
  const before = (await rowIds(page.locator("main"))) as string[];
  const first = page.locator(".book-directory-item").first();
  const id = (await first.getAttribute("data-book-id"))!;
  await first.locator("a.book-directory-row").click();
  await expect(page).toHaveURL(new RegExp(`#/browse/book/${escape(id)}`));
  await page.goBack();
  await expect(page).toHaveURL(/#\/books\?q=bestiary$/);
  await expect(findField(page)).toHaveValue("bestiary");
  await expect(findStatus(page)).toContainText(`${grouped(bestiaries.length)} books match "bestiary"`);
  expect(await rowIds(page.locator("main"))).toEqual(before);
  // Typing replaced the entry: one Back from the filtered list leaves Books.
  await page.goto("#/settings");
  await expect(page.getByRole("heading", { level: 1, name: "Settings" })).toBeVisible();
  await page.goto("#/books");
  await findField(page).fill("bes");
  await expect(page).toHaveURL(/q=bes$/);
  await findField(page).fill("bestiary");
  await expect(page).toHaveURL(/q=bestiary$/);
  await page.goBack();
  await expect(page).toHaveURL(/#\/settings$/);
});

installedTest("A book is found by its short title, and a title with punctuation by plain words", async ({ page }) => {
  const burnt = sources.find((source) => source.series_kind === "adventure-path" && /Burnt Offerings/.test(source.title))!;
  await page.goto("#/books");
  await findField(page).fill("#1 burnt");
  await expect(page.locator(`.book-directory-item[data-book-id="${burnt.id}"]`)).toBeVisible();
  await expect(page.locator(`.book-directory-item[data-book-id="${burnt.id}"] .cat-name`)).toHaveText("#1 Burnt Offerings");
  await expect(page.locator('.book-tier[data-tier="Adventures"] .tier-toggle')).toHaveAttribute("aria-expanded", "true");
});

// ---- Rules by topic (#989) --------------------------------------------------------------------

installedTest("Rules by topic is the last group: closed, counted, and gone while Find a book is in use", async ({ page }) => {
  // The pages that list rules of several books. A page is shown while a book of any listed rule is on.
  const third = sources.filter((source) => source.third_party).map((source) => source.id);
  const topics = corpus.catalog.entries.filter((stub: any) => stub.listed_books?.length && visibleWithout(stub, third));
  expect(topics.length).toBeGreaterThan(5);
  expect(topics.every((stub: any) => stub.source === "")).toBe(true);

  await page.goto("#/books");
  const group = page.locator(".topic-tier");
  await expect(group).toHaveCount(1);
  expect(await page.locator(".book-group-head").last().innerText()).toContain("Rules by topic");
  const toggle = group.locator(".tier-toggle");
  await expect(toggle).toHaveAttribute("aria-expanded", "false");
  await expect(toggle).toContainText(`${topics.length} pages`);
  await expect(group.getByRole("link")).toHaveCount(0);
  await toggle.click();
  const links = group.getByRole("link");
  const names = topics.map((stub: any) => stub.title as string).sort((a: string, b: string) => a.toLowerCase().localeCompare(b.toLowerCase()));
  await expect(links).toHaveText(names);

  // The group holds no book, so the field that looks for books leaves it out.
  await findField(page).fill("bestiary");
  await expect(group).toHaveCount(0);
  await findField(page).fill("");
  await expect(group).toHaveCount(1);

  // A row opens the page, which names no book.
  const rulesets = topics.find((stub: any) => stub.title === "Specific Rulesets")!;
  if ((await toggle.getAttribute("aria-expanded")) === "false") await toggle.click();
  await links.filter({ hasText: rulesets.title }).click();
  await expect(page.getByRole("heading", { level: 1, name: rulesets.title, exact: true })).toBeVisible();
  await expect(page.locator(".entry-meta a[href*='/book/']")).toHaveCount(0);
});
