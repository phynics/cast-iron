import { installedTest as test, expect, distManifest, loadCorpus } from "./fixtures";
import {
  columnEdges,
  count,
  homeCategories,
  homeCategory,
  homeContinue,
  homeStars,
  installLibrary,
  openManagedGroup,
  seedHome,
  showAllStars,
  visibleWithout,
  waitControlled,
} from "./helpers";

const corpus = loadCorpus();
const spells = corpus.catalog.entries.filter((entry) => entry.kind === "spell");
/** Distinct titles keep the link names unambiguous. */
const distinct = spells.filter((entry, i) => spells.findIndex((c) => c.title === entry.title) === i);
const pick = (from: number, n: number) =>
  distinct.slice(from, from + n).map((e) => ({ id: e.id as string, title: e.title as string, kind: e.kind as string }));

test.beforeEach(async ({ page }) => {
  await installLibrary(page);
});

test("Home of a new reader has only the categories, with a line that teaches the star", async ({ page }) => {
  await seedHome(page, {});
  await expect(homeStars(page)).toHaveCount(0);
  await expect(homeContinue(page)).toHaveCount(0);
  await expect(page.locator(".home-hint")).toHaveText("Tap the star on an entry to keep it here.");
  await expect(page.locator("#home-books")).toHaveText(/^[\d,]+ of [\d,]+ books active\. Manage books$/);
  await expect(page.locator("#home-books")).toHaveAttribute("href", "#/books/manage");
});

test("Home categories follow the same order across rows and by Tab when books change (#1300)", async ({ page, context }) => {
  const primary = [
    ["spell", "Spells"], ["creature", "Creatures"], ["feat", "Feats"], ["item", "Items"],
    ["class", "Classes"], ["prestige_class", "Prestige classes"], ["class_option", "Class options"],
    ["race", "Races"], ["trait", "Traits"],
  ];
  const links = homeCategories(page);
  const checkOrder = async (off: string[]) => {
    const active = corpus.catalog.entries.filter((stub) => visibleWithout(stub, off));
    await expect(links.first()).toBeVisible();
    const positions = await links.evaluateAll((rows) => rows.map((row) => {
      const { top, left } = row.getBoundingClientRect();
      return { top, left };
    }));
    expect(positions).toEqual([...positions].sort((a, b) => a.top - b.top || a.left - b.left));

    await page.locator("#home-books").focus();
    for (const [i, [kind, label]] of primary.entries()) {
      const n = active.filter((stub) => stub.kind === kind).length;
      expect(n, label).toBeGreaterThan(0);
      await page.keyboard.press("Tab");
      const link = links.nth(i);
      await expect(link).toBeFocused();
      await expect(link).toHaveAccessibleName(`${label} ${count(n)}`);
      await expect(link).toHaveAttribute("href", `#/browse/kind/${kind}`);
    }
  };

  await waitControlled(page);
  await context.setOffline(true);
  const off = corpus.catalog.sources.filter((book) => book.third_party).map((book) => book.id);
  await page.setViewportSize({ width: 390, height: 844 });
  await checkOrder(off);

  await openManagedGroup(page, "core-rulebook");
  const toggle = page.locator('.manage-books [data-book-id="core-rulebook"] input');
  await toggle.uncheck();
  await expect(toggle).toBeEnabled();
  await page.goto("#/");
  await checkOrder([...off, "core-rulebook"]);
  await page.setViewportSize({ width: 1280, height: 900 });
  await checkOrder([...off, "core-rulebook"]);
});

test("Home lists six stars by name, and All shows the rest with their stars", async ({ page }) => {
  const stars = pick(0, 7);
  await seedHome(page, { recents: pick(10, 2), stars });
  await expect(page.locator(".home-hint")).toHaveCount(0);
  // What the reader opened last comes first, then the stars, then the categories.
  await expect(homeContinue(page)).toHaveCount(1);
  await expect(homeContinue(page)).toHaveText(new RegExp(`^${pick(10, 1)[0].title.replace(/[.*+?^${}()|[\]\\]/g, "\\$&")}\\s*Spell$`));
  const tops = await page.locator(".home-page section").evaluateAll((parts) => parts.map((part) => part.getBoundingClientRect().top));
  expect(tops).toHaveLength(3);
  expect(tops[2]).toBeGreaterThan(Math.max(tops[0], tops[1]));
  const rows = homeStars(page).getByRole("listitem");
  await expect(rows).toHaveCount(6);
  await expect(rows.getByRole("button")).toHaveCount(0);
  expect((await rows.first().boundingBox())!.height).toBeGreaterThanOrEqual(44);
  const all = homeStars(page).getByRole("button", { name: "All 7" });
  await expect(all).toHaveAttribute("aria-expanded", "false");
  await showAllStars(page);
  await expect(rows).toHaveCount(7);
  await expect(page.getByRole("status").filter({ hasText: "Showing all 7 starred entries" })).toHaveCount(1);
  const box = (await rows.first().getByRole("button", { name: /^Star / }).boundingBox())!;
  expect(box.width).toBeGreaterThanOrEqual(44);
  expect(box.height).toBeGreaterThanOrEqual(44);
  await homeStars(page).getByRole("button", { name: "Done" }).click();
  await expect(rows).toHaveCount(6);
});

test("The last star that goes brings back the teaching line", async ({ page }) => {
  await seedHome(page, { recents: pick(5, 1), stars: pick(0, 1) });
  await showAllStars(page);
  await page.getByRole("button", { name: `Star ${pick(0, 1)[0].title}`, exact: true }).click();
  await expect(homeStars(page)).toHaveCount(0);
  await expect(page.locator(".home-hint")).toBeVisible();
  // The section left the page with the star; focus must not fall to the body.
  await expect(page.locator("#home-title")).toBeFocused();
});

test("A star that the library no longer holds stays by its name, without a link", async ({ page }) => {
  const long = "A very long entry title that goes on and on and on for far more than one line of text on a phone";
  await page.setViewportSize({ width: 390, height: 844 });
  await seedHome(page, { stars: [{ id: "missing-source/old", title: long, kind: "rule" }] });
  const row = homeStars(page).getByRole("listitem").first();
  await expect(row).toContainText(long);
  await expect(row).toContainText("Not in this library");
  await expect(row.getByRole("link")).toHaveCount(0);
  expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(390);
});

test("#/browse opens Home and keeps Home current for category pages", async ({ page }) => {
  await page.goto("#/browse");
  await expect(page.locator("#home-title")).toBeVisible();

  const nav = page.getByRole("navigation", { name: "Primary" });
  await expect(nav.getByRole("link")).toHaveText(["Home", "Books", "Tools", "Settings"]);
  await expect(nav.getByRole("link", { name: "Home", exact: true })).toHaveAttribute("aria-current", "page");

  await homeCategory(page, "Spells").click();
  await expect(page).toHaveURL(/#\/browse\/kind\/spell$/);
  await expect(page.getByRole("heading", { level: 1, name: "Spells" })).toBeVisible();
  await expect(nav.getByRole("link", { name: "Home", exact: true })).toHaveAttribute("aria-current", "page");
  await expect(nav.getByRole("link", { name: "Books", exact: true })).not.toHaveAttribute("aria-current", "page");
});

test("Footer links to the source and one report control", async ({ page }) => {
  await page.goto("#/settings");
  const footer = page.locator("footer.app-footer");
  await expect(footer).toContainText("not published, endorsed, or approved by Paizo Inc.");
  await expect(footer.getByRole("link", { name: "Source on GitHub" })).toHaveAttribute(
    "href",
    "https://github.com/phynics/cast-iron",
  );
  const report = footer.getByRole("link", {
    name: "Report a problem on GitHub (opens in a new tab)",
  });
  await expect(report).toHaveCount(1);
  const url = new URL((await report.getAttribute("href"))!);
  expect(url.pathname).toBe("/phynics/cast-iron/issues/new");
  expect(url.searchParams.get("template")).toBe("app-problem.yml");
  expect(url.searchParams.get("route")).toBe("#/settings");
  expect(url.searchParams.get("content-version")).toBe(distManifest().content_version);
  expect(url.searchParams.get("schema-version")).toBe(String(distManifest().schema_version));
  await expect(footer.getByText("Send feedback or report a problem")).toHaveCount(0);
});

test("From 48rem up the header content shares the wide column with Home", async ({ page }) => {
  await seedHome(page, {});
  for (const width of [1024, 1280, 1440, 1920]) {
    await page.setViewportSize({ width, height: 900 });
    const edges = await page.evaluate(() => {
      const rect = (selector: string) => document.querySelector(selector)!.getBoundingClientRect();
      const header = document.querySelector("header.app-header")!;
      // The last control is the right-most visible direct child; the screen-reader status span is not one.
      const last = [...header.children]
        .filter((el) => !el.classList.contains("sr-only"))
        .map((el) => el.getBoundingClientRect())
        .filter((r) => r.width > 0)
        .pop()!;
      return {
        brand: rect("header.app-header .brand").left,
        title: rect("#by-kind").left,
        last: last.right,
        grid: rect(".home-categories ul").right,
        header: header.getBoundingClientRect(),
        viewport: document.documentElement.clientWidth,
      };
    });
    expect(Math.abs(edges.brand - edges.title), `brand vs heading at ${width}`).toBeLessThanOrEqual(1);
    expect(Math.abs(edges.last - edges.grid), `last control vs grid at ${width}`).toBeLessThanOrEqual(1);
    // The background and border stay full-bleed.
    expect(edges.header.left).toBe(0);
    expect(edges.header.width).toBe(edges.viewport);
  }

  // Below 48rem the header keeps its own 16 px padding: the brand at 16 px, the last control 16 px
  // short of the right edge.
  await page.setViewportSize({ width: 390, height: 844 });
  const narrow = await page.evaluate(() => {
    const header = document.querySelector("header.app-header")!;
    const last = [...header.children]
      .filter((el) => !el.classList.contains("sr-only"))
      .map((el) => el.getBoundingClientRect())
      .filter((r) => r.width > 0)
      .pop()!;
    return { brand: document.querySelector("header.app-header .brand")!.getBoundingClientRect().left, last: last.right };
  });
  expect(Math.abs(narrow.brand - 16), "brand left at 390").toBeLessThanOrEqual(1);
  expect(Math.abs(narrow.last - 374), "last control right at 390").toBeLessThanOrEqual(1);
});

test("From 48rem up Settings, Legal and the footer start at the brand's left edge", async ({ page }) => {
  for (const hash of ["#/settings", "#/settings/about", "#/legal"]) {
    await page.goto(hash);
    for (const width of [1024, 1280, 1920]) {
      await page.setViewportSize({ width, height: 900 });
      const edges = await columnEdges(page);
      expect(Math.abs(edges.brand - edges.title), `${hash} h1 vs brand at ${width}`).toBeLessThanOrEqual(1);
      for (const line of edges.footer) {
        expect(Math.abs(edges.brand - line.left), `${hash} footer vs brand at ${width}`).toBeLessThanOrEqual(1);
        expect(line.width, `${hash} footer line length at ${width}`).toBeLessThanOrEqual(edges.measure + 1);
      }
    }
  }

  // A `--wide` route does not move: an entry page starts at the brand's left edge too, and its
  // column is wider than the measure.
  await page.goto(`#/entry/${spells[0].id}`);
  await page.setViewportSize({ width: 1280, height: 900 });
  const entry = await columnEdges(page, "main > .entry");
  expect(Math.abs(entry.brand - entry.title), "entry vs brand at 1280").toBeLessThanOrEqual(1);
  expect(entry.content, "entry column is wider than the measure at 1280").toBeGreaterThan(entry.measure);
  for (const line of entry.footer) {
    expect(Math.abs(entry.brand - line.left), "entry footer vs brand at 1280").toBeLessThanOrEqual(1);
  }

  // Dice sets the last rolls, its result and its dice side by side, so it takes the wide column (#1015).
  // Its title stands in one line with the link to Tools, which comes first.
  await page.goto("#/quick/dice");
  const dice = await columnEdges(page, "main .crumbs a");
  expect(Math.abs(dice.brand - dice.title), "Dice vs brand at 1280").toBeLessThanOrEqual(1);
  expect(dice.content, "Dice column is wider than the measure at 1280").toBeGreaterThan(dice.measure);

  // The phone layout keeps its centred measure column and its 16 px footer padding.
  await page.goto("#/settings");
  await page.setViewportSize({ width: 390, height: 844 });
  const narrow = await columnEdges(page);
  expect(narrow.footer[0].left, "footer left at 390").toBeCloseTo(16, 0);
  expect(narrow.title, "h1 left at 390").toBeLessThanOrEqual(24);
});

test("At 390 px titles, headings and small labels keep their order of size (#986)", async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 });
  const size = (selector: string) =>
    page.locator(selector).first().evaluate((el) => parseFloat(getComputedStyle(el).fontSize));
  for (const hash of ["#/quick", "#/settings", "#/settings/about", "#/legal", "#/browse/book/core-rulebook", "#/quick/fractional-bonuses"]) {
    await page.goto(hash);
    await expect(page.locator("main h2").first()).toBeVisible();
    expect(await size("main h1"), `${hash} h1`).toBeGreaterThan(await size("main h2") + 2);
  }
});

test("Home shows names in two columns, categories in four on a wide screen, and one column with large text", async ({ page }) => {
  await seedHome(page, { stars: pick(0, 7) });
  const columns = async (list: string) => page.locator(list).evaluate((el) => getComputedStyle(el).gridTemplateColumns.split(" ").length);
  await page.setViewportSize({ width: 390, height: 844 });
  expect(await columns("#home-bookmarks-list")).toBe(2);
  expect(await columns(".home-categories ul")).toBe(2);
  await page.setViewportSize({ width: 1280, height: 900 });
  expect(await columns("#home-bookmarks-list")).toBe(2);
  expect(await columns(".home-categories ul")).toBe(4);
  await page.setViewportSize({ width: 390, height: 844 });
  await page.evaluate(() => { document.documentElement.style.fontSize = "200%"; });
  expect(await columns("#home-bookmarks-list")).toBe(1);
  expect(await columns(".home-categories ul")).toBe(1);
  expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(390);
  for (const link of await homeCategories(page).all()) expect((await link.boundingBox())!.height).toBeGreaterThanOrEqual(44);
});

test("Undo of a removed star stays in view above the tab bar, whatever the length of the list (#984)", async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 640 });
  await seedHome(page, { stars: pick(0, 24) });
  await showAllStars(page);
  const rows = homeStars(page).getByRole("listitem");
  await expect(rows).toHaveCount(24);
  await rows.nth(1).getByRole("button", { name: /^Star / }).click();
  await expect(rows).toHaveCount(23);
  const line = page.locator(".home-undo");
  const undo = line.getByRole("button", { name: "Undo", exact: true });
  await expect(undo).toBeInViewport({ ratio: 1 });
  const bar = (await page.getByRole("navigation", { name: "Primary" }).boundingBox())!;
  const box = (await line.boundingBox())!;
  expect(box.y + box.height).toBeLessThanOrEqual(bar.y + 1);
  // The star that took the focus is not under the line.
  const star = (await page.locator("#home-bookmarks-list button:focus").boundingBox())!;
  expect(star.y + star.height).toBeLessThanOrEqual(box.y + 1);
  await undo.click();
  await expect(rows).toHaveCount(24);
});

test("Back to Home returns to the offset, and the Starred list stays as the reader left it (#956, #971)", async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 640 });
  const offset = () => page.evaluate(() => Math.round(window.scrollY));
  const leaveAndReturn = async (y: number) => {
    await page.evaluate((y) => window.scrollTo(0, y), y);
    await expect.poll(offset).toBe(y);
    await page.evaluate(() => new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done))));
    await page.goto("#/settings");
    await expect(page.getByRole("heading", { level: 1, name: "Settings" })).toBeVisible();
    await page.goBack();
    await expect(page.locator("#by-kind")).toBeVisible();
    await expect.poll(offset).toBe(y);
  };

  // The teaching line comes with the categories, once the stars have been read.
  await seedHome(page, {});
  await expect(page.locator(".home-hint")).toBeVisible();
  await leaveAndReturn(200);
  await expect(page.locator(".home-hint")).toBeAttached();
  expect(await offset()).toBe(200);

  await seedHome(page, { stars: pick(0, 12) });
  const rows = homeStars(page).getByRole("listitem");
  await showAllStars(page);
  await expect(rows).toHaveCount(12);
  await leaveAndReturn(420);
  await expect(rows).toHaveCount(12);
  // A new visit starts with the short list.
  await page.goto("#/settings");
  await expect(page.getByRole("heading", { level: 1, name: "Settings" })).toBeVisible();
  await page.goto("#/");
  await expect(rows).toHaveCount(6);
});
