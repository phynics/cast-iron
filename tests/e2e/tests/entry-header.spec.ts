import type { Locator } from "@playwright/test";
import { installedTest as test, expect, loadCorpus } from "./fixtures";
import { expectOnStrip, firstEntry, installLibrary, leaveSearch, openSearch, openSearchFilter, startRows, waitResults } from "./helpers";

// The entry header and the four chip roles in DESIGN.md: metadata is a text line, filters are the
// only pills, navigation is a rectangle, labels carry no border.
const corpus = loadCorpus();
// A mythic feat also links to its base feat, so its line has a third link.
const single = firstEntry(
  "an entry in one book",
  (entry) => entry.kind === "feat" && entry.source_ids.length === 1 && !(entry.relations ?? []).length,
);
const multi = firstEntry("an entry in several books", (entry) => entry.kind === "spell" && entry.source_ids.length > 2);

test.beforeEach(async ({ page }) => {
  await installLibrary(page);
});

/** One line of text: shorter than 1.6 line heights, whatever the corpus titles are. */
async function expectOneLine(meta: Locator) {
  const lineHeight = await meta.evaluate((el) => parseFloat(getComputedStyle(el).lineHeight));
  expect((await meta.boundingBox())!.height).toBeLessThan(lineHeight * 1.6);
}

test("The metadata line is one line of links, and extra books open on demand", async ({ page }) => {
  await page.goto(`#/entry/${single.id}`);
  const meta = page.locator(".entry-meta");
  await expect(meta.getByRole("link")).toHaveCount(2);
  await expect(meta.locator(".meta-more")).toHaveCount(0);
  await expectOneLine(meta);
  await expect(page.getByRole("link", { name: "Related entries" })).toHaveCount(0);

  await page.goto(`#/entry/${multi.id}`);
  const extra = multi.source_ids.length - 1;
  const more = meta.locator(".meta-more");
  await expect(more.locator("summary")).toHaveText(`+${extra} more`);
  // Kind, first book, and the disclosure share one line.
  await expectOneLine(meta);
  // Closed, the extra books are out of the accessibility tree, so count anchors, not roles.
  await expect(more.locator("a")).toHaveCount(extra);
  await expect(more.locator("a").first()).toBeHidden();
  const summaryTop = (await more.locator("summary").boundingBox())!.y;
  await more.locator("summary").click();
  await expect(more.getByRole("link").first()).toBeVisible();
  // Opening the list keeps the summary on the first line; only the extra books expand below.
  expect(Math.abs((await more.locator("summary").boundingBox())!.y - summaryTop)).toBeLessThan(1);
  expect((await more.getByRole("link").first().boundingBox())!.y).toBeGreaterThan(summaryTop);
});

test("The star is an icon-only 44 by 44 toggle in the title row", async ({ page }) => {
  await page.goto(`#/entry/${multi.id}`);
  const star = page.locator(".bookmark-toggle");
  await expect(star).toBeEnabled();
  await expect(star).toHaveAccessibleName(`Star ${multi.title}`);
  await expect(star).toHaveAttribute("aria-pressed", "false");
  expect((await star.innerText()).trim()).toBe("");
  const box = (await star.boundingBox())!;
  expect(Math.round(box.width)).toBe(44);
  expect(Math.round(box.height)).toBe(44);
  const title = (await page.getByTestId("entry-title").boundingBox())!;
  expect(box.y).toBeLessThan(title.y + title.height);

  await star.click();
  await expect(star).toHaveAttribute("aria-pressed", "true");
  await expect(star).toHaveAccessibleName(`Star ${multi.title}`);
});

test("Keyboard focus is visible on the star and on metadata links", async ({ page }) => {
  await page.goto(`#/entry/${multi.id}`);
  await expect(page.locator(".bookmark-toggle")).toBeEnabled();
  const seen = new Set<string>();
  for (let i = 0; i < 40 && seen.size < 2; i++) {
    await page.keyboard.press("Tab");
    const state = await page.evaluate(() => {
      const el = document.activeElement as HTMLElement | null;
      if (!el) return null;
      const inHead = el.closest(".entry-head");
      if (!inHead) return null;
      const style = getComputedStyle(el);
      return {
        what: el.classList.contains("bookmark-toggle") ? "star" : "meta",
        ok: style.outlineStyle !== "none" && parseFloat(style.outlineWidth) >= 2,
      };
    });
    if (state) {
      expect(state.ok, `${state.what} focus ring`).toBe(true);
      seen.add(state.what);
    }
  }
  expect([...seen].sort()).toEqual(["meta", "star"]);
});

test("Chips keep one form per role", async ({ page }) => {
  // Navigation: the recently viewed entries of Search are plain link rows, not pills or boxes.
  await page.goto(`#/entry/${single.id}`);
  await expect(page.getByTestId("entry-title")).toBeVisible();
  await page.goto("#/");
  await openSearch(page);
  const recent = startRows(page, "Recently viewed").getByRole("link").first();
  await expect(recent).toBeVisible();
  expect(await recent.evaluate((el) => getComputedStyle(el).borderTopWidth)).toBe("0px");
  expect(await recent.evaluate((el) => getComputedStyle(el).borderRadius)).toBe("0px");
  await leaveSearch(page);

  // Filters: the Book menu uses compact checkbox rows with tabular counts, highlighted when checked.
  await page.goto("#/search?q=fire");
  await waitResults(page, "fire");
  const chip = (await openSearchFilter(page, "book")).locator(".chip").first();
  const checkbox = chip.locator('input[type="checkbox"]');
  await expect(checkbox).not.toBeChecked();
  await chip.click();
  await expect(checkbox).toBeChecked();
  await expect(chip.locator(".chip-count")).toHaveText(/^[\d,]+$/);
  const selectedBg = await chip.evaluate((el) => getComputedStyle(el).backgroundColor);
  expect(selectedBg).not.toBe("rgba(0, 0, 0, 0)");

  // The joined creature controls share one rounded frame with square cells.
  await page.goto("#/browse/kind/creature");
  const bar = page.locator(".creature-bar");
  await expect(bar).toHaveCSS("border-radius", "6px");
  const rating = bar.getByRole("button", { name: /^CR: / });
  await expect(rating).toBeVisible();
  await expect(rating).toHaveCSS("border-radius", "0px");
  expect(corpus.catalog.entries.length).toBeGreaterThan(0);
});

test("A label has no border and cannot be mistaken for a link", async ({ page }) => {
  // The feat chain screen marks repeating links with a label.
  await page.goto("#/feats/chains");
  const label = page.locator(".tag").first();
  if ((await label.count()) === 0) test.skip(true, "This library has no repeating chain links");
  await expect(label).toBeVisible();
  const style = await label.evaluate((el) => {
    const s = getComputedStyle(el);
    return { border: s.borderTopWidth, radius: s.borderRadius, cursor: s.cursor, link: !!el.closest("a") };
  });
  expect(style.border).toBe("0px");
  expect(style.radius).toBe("0px");
  expect(style.cursor).not.toBe("pointer");
});

// #446: the References panel spans from the contents row to the book row of the entry grid. A
// spanning item shares its extra height equally among the auto rows it crosses, so the empty
// contents row grew to about 200px above a short item entry. Only the slack row may grow.
test("A short item entry has no blank band between the header and its text at desktop width", async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 900 });
  for (const id of ["ref/eq-weapon/longsword", "ref/eq-weapon/dagger", "ref/eq-armor/chain-shirt"]) {
    const entry = corpus.entries.get(id);
    expect(entry, `${id} is in the corpus`).toBeTruthy();
    await page.goto(`#/entry/${id}`);
    await expect(page.getByRole("heading", { level: 1, name: entry!.title })).toBeVisible();
    const head = (await page.locator(".entry > .entry-head").boundingBox())!;
    const body = (await page.locator(".entry > .rich").first().boundingBox())!;
    const refs = (await page.locator(".entry > .entry-refs").boundingBox())!;
    // The body starts a normal paragraph gap under the header, whatever the panel's height.
    expect(body.y - (head.y + head.height), `${id}: gap under the header`).toBeLessThan(48);
    // The panel sits beside the body, level with it.
    expect(Math.abs(refs.y - body.y), `${id}: panel and body tops`).toBeLessThan(48);
  }
});

// #574: the metadata line names the parent of an entry, and the facts line names the typed facts
// that classify it. No end panel repeats either.
const factTexts = (page: any) => page.locator(".entry-head > .entry-facts span:not(.meta-sep):not(.sr-only)").allInnerTexts();

test("A feat names its types in the metadata link and omits missing types", async ({ page }) => {
  const typed = firstEntry("a feat with two types", (entry) => entry.kind === "feat" && (entry.fields?.feat_types ?? []).length >= 2);
  await page.goto(`#/entry/${typed.id}`);
  await expect(page.getByTestId("entry-title")).toHaveText(typed.title);
  await expect(page.locator(".entry-meta a").first()).toHaveText(typed.fields.feat_types.join(", ") + " feat");
  await expect(page.locator(".entry-head > .entry-facts")).toHaveCount(0);

  const power = corpus.entries.get("ref/feat/power-attack");
  expect(power, "Power Attack is in the corpus").toBeTruthy();
  await page.goto("#/entry/ref/feat/power-attack");
  await expect(page.locator(".entry-meta a").first()).toHaveText("Combat feat");
  // The type shows in the metadata only: the body repeats neither the title nor its type
  // as a `Power Attack (Combat)` heading (phynics/cast-iron-data#168).
  await expect(page.getByRole("heading", { name: /^Power Attack \(Combat\)$/ })).toHaveCount(0);
  await expect(page.locator(".entry > .rich")).not.toContainText("Power Attack (Combat)");

  const plain = firstEntry("a feat without types", (entry) => entry.kind === "feat" && (entry.fields?.feat_types ?? []).length === 0);
  await page.goto(`#/entry/${plain.id}`);
  await expect(page.getByTestId("entry-title")).toHaveText(plain.title);
  await expect(page.locator(".entry-meta a").first()).toHaveText("Feat");
  await expect(page.locator(".entry-head > .entry-facts")).toHaveCount(0);
});

test("A trait names its category in the metadata line and its detail in the facts line", async ({ page }) => {
  await page.goto("#/entry/ref/trait/reactionary");
  const meta = page.locator(".entry-meta");
  const kind = meta.getByRole("link", { name: "Combat trait", exact: true });
  await expect(kind).toHaveAttribute("href", /facet=trait_category:combat/);
  await expect(page.locator("#rel-trait")).toHaveCount(0);
  await expect(page.locator(".entry-head > .entry-facts")).toHaveCount(0);
  await kind.click();
  await expectOnStrip(page, "Combat");

  // The pinned corpus holds no trait detail yet; the unit tests cover the facts line itself.
  const detailed = [...corpus.entries.values()].find((entry) => entry.kind === "trait" && !!entry.fields?.detail);
  if (detailed) {
    await page.goto(`#/entry/${detailed.id}`);
    await expect(page.getByTestId("entry-title")).toHaveText(detailed.title);
    expect(await factTexts(page)).toEqual([detailed.fields.detail]);
  }
});

test("A rule names its kind as plain text in the metadata line, because no list holds the rules (#976)", async ({ page }) => {
  const rule = firstEntry("a rule", (entry) => entry.kind === "rule" && !(entry.relations ?? []).length);
  await page.goto(`#/entry/${rule.id}`);
  await expect(page.getByTestId("entry-title")).toHaveText(rule.title);
  const meta = page.locator(".entry-meta");
  await expect(meta).toContainText(/^Rule·/);
  await expect(meta.getByRole("link", { name: "Rule", exact: true })).toHaveCount(0);
});

test("An archetype names its class in the metadata line, and what it replaces in its card", async ({ page }) => {
  await page.goto("#/entry/ref/arc-alchemist/aerochemist");
  const meta = page.locator(".entry-meta");
  await expect(meta.getByRole("link", { name: "Archetype", exact: true })).toBeVisible();
  await expect(meta.getByRole("link", { name: "Alchemist", exact: true })).toBeVisible();
  await expect(page.locator("#rel-archetype-of")).toHaveCount(0);
  await expect(page.locator(".entry-head > .entry-facts")).toHaveCount(0);
  await expect(page.locator(".trade-card")).toContainText(/replaces /i);
});

test("A racial trait names its kind and its race in the metadata line", async ({ page }) => {
  const entry = firstEntry("an alternate racial trait of one race", (candidate) =>
    candidate.kind === "racial_trait" && candidate.fields?.alternate && (candidate.relations ?? []).some((edge: any) => edge.kind === "part"));
  const race = corpus.entries.get(entry.relations.find((edge: any) => edge.kind === "part").target)!;
  await page.goto(`#/entry/${entry.id}`);
  const meta = page.locator(".entry-meta");
  await expect(meta.getByRole("link", { name: "Alternate racial trait", exact: true })).toHaveAttribute("href", /#\/browse\/kind\/racial_trait/);
  await expect(meta.locator(`a[href="#/entry/${race.id}"]`)).toHaveText(race.title);
  await expect(meta.locator(".tag")).toHaveCount(0);
  await expect(page.locator("#rel-part")).toHaveCount(0);

  const standard = firstEntry("a standard racial trait", (candidate) => candidate.kind === "racial_trait" && !candidate.fields?.alternate);
  await page.goto(`#/entry/${standard.id}`);
  await expect(meta.getByRole("link", { name: "Standard racial trait", exact: true })).toBeVisible();
});

test("A metadata line that wraps keeps the hit areas of its links apart (#978)", async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 });
  await page.goto("#/entry/ref/trait/attuned-to-the-ancestors-organized-play-4-3");
  const links = page.locator(".entry-meta .meta-link");
  await expect(links).toHaveCount(2);
  const read = () => links.evaluateAll((els) => els.map((el) => {
    const box = el.getBoundingClientRect();
    const x = box.x + Math.min(20, box.width / 2);
    // The points a finger can hit: the first line's edges and centre, and 20 px above and below them.
    const owned = [-20, 0, 20].map((dy) => document.elementFromPoint(x, box.y + box.height / 2 + dy)?.closest("a") === el);
    return { top: box.top, bottom: box.bottom, owned };
  }));
  const [kind, book] = await read();
  expect(book.top, "the long book title starts on a line of its own").toBeGreaterThan(kind.bottom);
  expect(kind.owned, "the kind link owns its 44 px").toEqual([true, true, true]);
  // The book title can take two lines itself, so only its own middle is certain.
  expect(book.owned[1], "the book link owns its middle").toBe(true);
  await links.first().click();
  await expect(page).toHaveURL(/#\/browse\/kind\/trait/);
});
