import fs from "node:fs";
import path from "node:path";
import type { Locator, Page } from "@playwright/test";
import { GENERATED, installedTest as test, expect, loadCorpus } from "./fixtures";
import { expectOnStrip, installLibrary } from "./helpers";

// The archetype list of a class page and its compatibility filter (#170, part D; decision
// `2026-11-22-archetype-list-and-compatibility`). One row per archetype: name, book and what it
// replaces. `Keep` (features) and `Combine with` (an archetype) narrow the list. Expectations come
// from the compiled corpus: the relations of each archetype and `trades.json`.

const corpus = loadCorpus();
const WIZARD = "ref/class/wizard";
const FIGHTER = "ref/class/fighter";
const WIDTHS = [390, 1280];

interface FeatureRef {
  anchor: string;
  class?: string;
  levels?: number[];
  power?: string;
}
interface TradeRow {
  op: "replaces" | "alters";
  printed: string;
  feature?: FeatureRef;
}
const trades = new Map<string, TradeRow[]>(
  (JSON.parse(fs.readFileSync(path.join(GENERATED, corpus.version, "trades.json"), "utf8")).entries as any[]).map(
    (row) => [row.id, row.trades],
  ),
);

interface Expected {
  id: string;
  title: string;
  book: string;
  meta: string;
  trades: TradeRow[] | undefined;
  checked: boolean;
}

/** The archetypes of a class as the page lists them, from the relations and `trades.json`. */
function archetypesOf(classId: string): Expected[] {
  const sourceTitle = (id: string) => {
    const stub = corpus.catalog.entries.find((candidate) => candidate.id === id)!;
    return corpus.catalog.sources.find((source) => source.id === stub.source)!.title as string;
  };
  return [...corpus.entries.values()]
    .filter(
      (entry) =>
        entry.kind === "archetype" &&
        (entry.relations ?? []).some((edge: any) => edge.kind === "archetype" && edge.target === classId),
    )
    .map((entry) => {
      const own = trades.get(entry.id);
      const line = (op: "replaces" | "alters") => {
        const names = (own ?? []).filter((trade) => trade.op === op).map((trade) => trade.printed);
        return names.length ? `${op === "replaces" ? "Replaces" : "Alters"} ${names.join(", ")}` : null;
      };
      return {
        id: entry.id,
        title: entry.title,
        book: sourceTitle(entry.id),
        meta: [line("replaces"), line("alters")].filter(Boolean).join(" · "),
        trades: own,
        checked: own !== undefined && own.every((trade) => trade.feature !== undefined),
      };
    });
}

/** Changes that two archetypes can share (#940): no conflict, and the skill statistics get a note. */
const NOTED: Record<string, string> = { "class-skills": "class skills", "skill-ranks": "skill ranks" };
const shared = (anchor: string) => anchor === "alignment" || anchor in NOTED;

const overlaps = (a: FeatureRef, b: FeatureRef) =>
  a.anchor === b.anchor &&
  !(a.class && b.class && a.class !== b.class) &&
  (!a.levels?.length || !b.levels?.length || a.levels.some((level) => b.levels!.includes(level))) &&
  (a.power == null || b.power == null || a.power.toLowerCase() === b.power.toLowerCase());

const resolved = (row: Expected) => (row.trades ?? []).flatMap((trade) => (trade.feature ? [trade.feature] : []));

/** What the filter must show: the rows it proves compatible, and the rows it cannot check. */
function expectedNarrowed(rows: Expected[], keep: string[], withId?: string) {
  const chosen = rows.find((row) => row.id === withId);
  const compatible: Expected[] = [];
  const unchecked: Expected[] = [];
  // An archetype the data cannot place (or an id that is not among the rows) blocks the list:
  // nothing is compatible, every other row is not checked.
  if (withId && (!chosen || !chosen.checked)) {
    return { compatible, unchecked: rows.filter((row) => row.id !== withId) };
  }
  for (const row of rows) {
    if (row.id === withId) continue;
    if (!row.checked) {
      unchecked.push(row);
      continue;
    }
    const keeps = keep.every((anchor) => resolved(row).every((feature) => feature.anchor !== anchor));
    const combines = !chosen || !resolved(chosen).some((a) => resolved(row).some((b) => !shared(a.anchor) && overlaps(a, b)));
    if (keeps && combines) compatible.push(row);
  }
  return { compatible, unchecked };
}

const titles = (rows: Expected[]) => rows.map((row) => row.title).sort();
const list = (page: Page) => page.locator(".arch-list");
const rowsOf = (page: Page) => list(page).locator("ul.arch-rows").first().locator("li.arch-row");
const countLine = (page: Page) => list(page).locator(".list-count");
const rowTitles = async (locator: Locator) => (await locator.locator("a").allTextContents()).sort();
const overflow = (page: Page) =>
  page.evaluate(() => Math.max(document.documentElement.scrollWidth, document.body.scrollWidth) - window.innerWidth);
const menu = (page: Page, field: string) => page.locator(`#filter-btn-${field}`);
const panel = (page: Page, field: string) => page.locator(`#filter-panel-${field}`);

async function openClass(page: Page, id: string, width: number) {
  await page.setViewportSize({ width, height: width === 390 ? 844 : 900 });
  await page.goto(`#/entry/${id}?s=archetypes`);
  await expect(page.getByRole("heading", { level: 1, name: corpus.entries.get(id)!.title })).toBeVisible();
  await expect(list(page)).toBeVisible();
}

test("A class page lists its archetypes as rows in place of the blurbs and the matrix", async ({ page }) => {
  await installLibrary(page);
  for (const id of [WIZARD, FIGHTER]) {
    const expected = archetypesOf(id);
    expect(expected.length, id).toBeGreaterThan(10);
    for (const width of WIDTHS) {
      const label = `${id} at ${width}px`;
      await openClass(page, id, width);
      const rows = rowsOf(page);
      await expect(rows, label).toHaveCount(expected.length);
      expect(await rowTitles(rows), label).toEqual(titles(expected));
      await expect(countLine(page), label).toHaveText(`${expected.length} archetypes`);
      // Each row: the name links to the archetype's own page, then its book and what it replaces.
      for (const row of expected.slice(0, 6)) {
        const item = rows.filter({ has: page.getByRole("link", { name: row.title, exact: true }) }).first();
        await expect(item.getByRole("link", { name: row.title, exact: true }), label).toHaveAttribute(
          "href",
          `#/entry/${row.id}`,
        );
        await expect(item.locator(".row-source"), label).toHaveText(row.book);
        if (row.meta) await expect(item.locator(".arch-meta"), label).toHaveText(row.meta);
        else await expect(item.locator(".arch-meta"), label).toHaveCount(0);
        // The browse rows' own target: 44 px on a touch screen, 36 px with a fine pointer.
        const coarse = await page.evaluate(() => matchMedia("(pointer: coarse)").matches);
        expect((await item.getByRole("link").first().boundingBox())!.height, label).toBeGreaterThanOrEqual(coarse ? 44 : 36);
      }
      // The printed blurbs, the X matrix and the old panel are gone; the section's text stays.
      const body = page.locator(".rich");
      await expect(body.getByText("Modifies or Replaces:"), label).toHaveCount(0);
      await expect(body.getByRole("heading", { name: "Archetypes by Feature" }), label).toHaveCount(0);
      await expect(body.locator("table").filter({ hasText: "Archetype" }), label).toHaveCount(0);
      await expect(page.locator(".entry-rel").getByRole("heading", { name: /^Archetypes/ }), label).toHaveCount(0);
      await expect(body.getByText("each class draws upon a central archetype"), label).toBeAttached();
      // The list sits in the Archetypes section: after its heading, before the next section.
      const heading = page.locator('[data-class-section="archetypes"]');
      await expect(heading, label).toHaveText("Archetypes");
      const [headingBox, listBox] = await Promise.all([heading.boundingBox(), list(page).boundingBox()]);
      expect(listBox!.y, label).toBeGreaterThan(headingBox!.y);
      expect(listBox!.y - headingBox!.y, label).toBeLessThan(400);
      expect(await overflow(page), label).toBeLessThanOrEqual(0);
    }
  }
});

test("Keep narrows the list to the archetypes that leave the chosen features alone", async ({ page }) => {
  await installLibrary(page);
  const expected = archetypesOf(WIZARD);
  for (const width of WIDTHS) {
    const label = `Wizard at ${width}px`;
    await openClass(page, WIZARD, width);
    const keep = menu(page, "keep");
    await expect(keep, label).toHaveAccessibleName("Keep: Any feature");
    expect((await keep.boundingBox())!.height, label).toBeGreaterThanOrEqual(44);
    await expect(keep, label).toHaveAttribute("aria-expanded", "false");
    await keep.click();
    await expect(keep, label).toHaveAttribute("aria-expanded", "true");
    const choices = panel(page, "keep");
    await expect(choices, label).toBeVisible();
    // Tick one feature: Arcane Bond, which several archetypes replace.
    await choices.getByRole("checkbox", { name: /^Keep Arcane Bond, \d+ archetypes?$/ }).check();
    await expect(keep, label).toHaveAccessibleName("Keep: Arcane Bond");
    // The choice is the route's: one history entry, in the address.
    await expect.poll(() => page.evaluate(() => location.hash), label).toContain("keep=arcane-bond");
    // It leaves the reader where they are: no jump to the section, focus stays on the row.
    await expect(choices.getByRole("checkbox", { name: /^Keep Arcane Bond, / }), label).toBeFocused();
    // The panel stays open while the reader ticks several rows.
    await expect(choices, label).toBeVisible();
    let want = expectedNarrowed(expected, ["arcane-bond"]);
    expect(want.compatible.length, label).toBeGreaterThan(0);
    expect(want.compatible.length, label).toBeLessThan(expected.length);
    expect(await rowTitles(rowsOf(page)), label).toEqual(titles(want.compatible));
    await expect(countLine(page), label).toContainText(`${want.compatible.length} of ${expected.length} archetypes`);
    await expect(countLine(page), label).toContainText("Show all");
    // Two features.
    await choices.getByRole("checkbox", { name: /^Keep Scribe Scroll, \d+ archetypes?$/ }).check();
    await expect(keep, label).toHaveAccessibleName("Keep: 2 chosen");
    await expect.poll(() => page.evaluate(() => location.hash), label).toMatch(/keep=arcane-bond&keep=scribe-scroll/);
    want = expectedNarrowed(expected, ["arcane-bond", "scribe-scroll"]);
    expect(await rowTitles(rowsOf(page)), label).toEqual(titles(want.compatible));
    // The recorded-trades hint shows while a choice is active.
    await expect(list(page).locator(".hint").filter({ hasText: "recorded trades only" }), label).toBeVisible();
    // Back undoes the last tick and Forward restores it.
    await page.goBack();
    await expect(keep, label).toHaveAccessibleName("Keep: Arcane Bond");
    expect(await rowTitles(rowsOf(page)), label).toEqual(titles(expectedNarrowed(expected, ["arcane-bond"]).compatible));
    await page.goForward();
    await expect(keep, label).toHaveAccessibleName("Keep: 2 chosen");
    // Rows the data cannot place are listed apart, never among the compatible ones.
    const unchecked = page.locator(".arch-unchecked");
    if (want.unchecked.length) {
      await expect(unchecked, label).toHaveText("Not checked");
      expect(await rowTitles(list(page).locator("ul.arch-rows").nth(1)), label).toEqual(titles(want.unchecked));
    } else {
      await expect(unchecked, label).toHaveCount(0);
    }
    // Escape closes the panel and returns focus to the button.
    await page.keyboard.press("Escape");
    await expect(choices, label).toBeHidden();
    await expect(keep, label).toBeFocused();
    // Show all clears the choice and moves focus to the first menu: its own button is gone.
    await countLine(page).getByRole("button", { name: "Show all" }).click();
    await expect(keep, label).toHaveAccessibleName("Keep: Any feature");
    await expect(keep, label).toBeFocused();
    expect(await page.evaluate(() => location.hash), label).not.toContain("keep=");
    await expect(list(page).locator(".hint").filter({ hasText: "recorded trades only" }), label).toHaveCount(0);
    await expect(countLine(page), label).toHaveText(`${expected.length} archetypes`);
    await expect(rowsOf(page), label).toHaveCount(expected.length);
    await expect(unchecked, label).toHaveCount(0);
    expect(await overflow(page), label).toBeLessThanOrEqual(0);
  }
});

test("Combine with lists the archetypes that change no feature the chosen one changes", async ({ page }) => {
  await installLibrary(page);
  const expected = archetypesOf(FIGHTER);
  // An archetype that changes a feature in whole and one that changes only levels of another.
  const chosen = expected.find((row) => row.checked && (row.trades ?? []).length >= 2)!;
  expect(chosen, "a fighter archetype with two checked trades").toBeTruthy();
  for (const width of WIDTHS) {
    const label = `Fighter at ${width}px`;
    await openClass(page, FIGHTER, width);
    const button = menu(page, "with");
    await expect(button, label).toHaveAccessibleName("Combine with: Any archetype");
    await button.click();
    const choices = panel(page, "with");
    // More than ten archetypes: the panel has a find field and a status line.
    const find = choices.getByRole("searchbox", { name: "Find an archetype" });
    await expect(find, label).toBeFocused();
    await find.fill(chosen.title.toLowerCase());
    await expect(choices.getByRole("status"), label).toContainText("archetype");
    await choices.getByRole("link", { name: new RegExp(`^${chosen.title.replace(/[.*+?^${}()|[\]\\]/g, "\\$&")}, \\d+$`) }).first().click();
    await expect(choices, label).toBeHidden();
    await expect(button, label).toHaveAccessibleName(`Combine with: ${chosen.title}`);
    await expect(button, label).toBeFocused();
    await expect.poll(() => page.evaluate(() => location.hash), label).toContain(`with=${encodeURIComponent(chosen.id)}`);
    const want = expectedNarrowed(expected, [], chosen.id);
    expect(want.compatible.length, label).toBeGreaterThan(0);
    expect(want.compatible.length, label).toBeLessThan(expected.length - 1);
    expect(await rowTitles(rowsOf(page)), label).toEqual(titles(want.compatible));
    // The chosen archetype is not listed, and no listed one shares a feature with it.
    await expect(rowsOf(page).getByRole("link", { name: chosen.title, exact: true }), label).toHaveCount(0);
    // The total leaves the chosen archetype out.
    await expect(countLine(page), label).toContainText(`${want.compatible.length} of ${expected.length - 1} archetypes`);
    await page.goBack();
    await expect(button, label).toHaveAccessibleName("Combine with: Any archetype");
    await page.goForward();
    await expect(button, label).toHaveAccessibleName(`Combine with: ${chosen.title}`);
    await countLine(page).getByRole("button", { name: "Show all" }).click();
    await expect(button, label).toHaveAccessibleName("Combine with: Any archetype");
    await expect(rowsOf(page), label).toHaveCount(expected.length);
    expect(await overflow(page), label).toBeLessThanOrEqual(0);
  }
});

test("Archetypes that both change class skills are listed with a note, and alignment is no conflict", async ({ page }) => {
  await installLibrary(page);
  const note = (what: string) => `Both change ${what}. By the official FAQ they do not stack; a GM may allow it.`;
  const both = (a: Expected, b: Expected, anchor: string) => [a, b].every((row) => resolved(row).some((feature) => feature.anchor === anchor));

  // Trapper and Dungeon Rover both change the ranger's class skills and nothing else in common.
  const ranger = "ref/class/ranger";
  const rangers = archetypesOf(ranger);
  const trapper = rangers.find((row) => row.title === "Trapper")!;
  const want = expectedNarrowed(rangers, [], trapper.id);
  const noted = want.compatible.filter((row) => Object.keys(NOTED).some((anchor) => both(trapper, row, anchor)));
  expect(noted.map((row) => row.title)).toContain("Dungeon Rover");
  await page.goto(`#/entry/${ranger}?s=archetypes&with=${encodeURIComponent(trapper.id)}`);
  await expect(countLine(page)).toContainText(
    `${want.compatible.length} of ${rangers.length - 1} archetypes, ${noted.length} with a note`,
  );
  expect(await rowTitles(rowsOf(page))).toEqual(titles(want.compatible));
  await expect(list(page).locator(".arch-note")).toHaveCount(noted.length);
  const rover = rowsOf(page).filter({ has: page.getByRole("link", { name: "Dungeon Rover", exact: true }) });
  await expect(rover.locator(".arch-note")).toHaveText(note("class skills"));

  // Two archetypes that change only the alignment in common combine, and their row says nothing.
  const pair = (() => {
    for (const stub of corpus.catalog.entries.filter((entry: any) => entry.kind === "class")) {
      const rows = archetypesOf(stub.id).filter((row) => row.checked);
      for (const chosen of rows) {
        const other = expectedNarrowed(rows, [], chosen.id).compatible.find(
          (row) => both(chosen, row, "alignment") && !Object.keys(NOTED).some((anchor) => both(chosen, row, anchor)),
        );
        if (other) return { id: stub.id as string, chosen, other };
      }
    }
  })()!;
  expect(pair, "two archetypes that share only a change of alignment").toBeTruthy();
  await page.goto(`#/entry/${pair.id}?s=archetypes&with=${encodeURIComponent(pair.chosen.id)}`);
  const row = rowsOf(page).filter({ has: page.getByRole("link", { name: pair.other.title, exact: true }) });
  await expect(row).toHaveCount(1);
  await expect(row.locator(".arch-note")).toHaveCount(0);

  // The Keep menu names the statistic, and leaves out the archetypes that change it.
  await countLine(page).getByRole("button", { name: "Show all" }).click();
  await menu(page, "keep").click();
  await panel(page, "keep").getByRole("checkbox", { name: /^Keep Alignment, \d+ archetypes?$/ }).check();
  await expect(row).toHaveCount(0);
});

test("A shared link opens filtered, and a chosen archetype the data cannot place blocks the list", async ({ page }) => {
  await installLibrary(page);
  const expected = archetypesOf(WIZARD);
  const coldLoad = async (hash: string) => {
    await page.evaluate((value) => history.replaceState(history.state, "", value), hash);
    await page.reload();
    await expect(list(page)).toBeVisible();
  };
  for (const width of WIDTHS) {
    const label = `Wizard at ${width}px`;
    await page.setViewportSize({ width, height: width === 390 ? 844 : 900 });
    // An old address, with no choices, opens unfiltered.
    await coldLoad(`#/entry/${WIZARD}?s=archetypes`);
    await expect(countLine(page), label).toHaveText(`${expected.length} archetypes`);
    // A link with a choice opens with it applied.
    await coldLoad(`#/entry/${WIZARD}?s=archetypes&keep=arcane-bond`);
    await expect(menu(page, "keep"), label).toHaveAccessibleName("Keep: Arcane Bond");
    expect(await rowTitles(rowsOf(page)), label).toEqual(titles(expectedNarrowed(expected, ["arcane-bond"]).compatible));
    // An archetype with an unresolved trade: nothing is compatible, every other row is not checked.
    const unplaced = expected.find((row) => !row.checked && row.trades !== undefined);
    if (unplaced) {
      await coldLoad(`#/entry/${WIZARD}?s=archetypes&with=${encodeURIComponent(unplaced.id)}`);
      await expect(menu(page, "with"), label).toHaveAccessibleName(`Combine with: ${unplaced.title}`);
      await expect(rowsOf(page), label).toHaveCount(0);
      await expect(page.locator(".arch-unchecked"), label).toHaveText("Not checked");
      const want = expectedNarrowed(expected, [], unplaced.id);
      expect(want.compatible, label).toHaveLength(0);
      expect(await rowTitles(list(page).locator("ul.arch-rows").nth(1)), label).toEqual(titles(want.unchecked));
      await expect(list(page).getByText("Some trades of " + unplaced.title + " name no class feature"), label).toBeVisible();
      await expect(countLine(page), label).toContainText(`0 of ${expected.length - 1} archetypes`);
    }
    // An id that is not among the rows blocks the list the same way.
    await coldLoad(`#/entry/${WIZARD}?s=archetypes&with=ref%2Farc-wizard%2Fno-such-archetype`);
    await expect(menu(page, "with"), label).toHaveAccessibleName("Combine with: not in this list");
    await expect(rowsOf(page), label).toHaveCount(0);
    await expect(page.locator(".arch-unchecked"), label).toHaveText("Not checked");
    await expect(list(page).getByText("is not in this list, so no archetype can be checked"), label).toBeVisible();
    expect(await overflow(page), label).toBeLessThanOrEqual(0);
  }
});

test("The Keep menu has a find field above ten features", async ({ page }) => {
  await installLibrary(page);
  // The Monk has more than ten features that its archetypes touch (the Wizard and Fighter have fewer).
  const MONK = "ref/class/monk";
  await openClass(page, MONK, 390);
  const keep = menu(page, "keep");
  await keep.click();
  const choices = panel(page, "keep");
  const total = await choices.getByRole("checkbox").count();
  expect(total, "the Monk has more than ten features that archetypes touch").toBeGreaterThan(10);
  const find = choices.getByRole("searchbox", { name: "Find a feature" });
  await expect(find).toBeFocused();
  // Narrow by the label of the last feature; the status line and the rows follow.
  const label = ((await choices.getByRole("checkbox").last().getAttribute("aria-label")) ?? "").split(", ")[0].replace(/^Keep /, "");
  await find.fill(label.toLowerCase());
  await expect(choices.getByRole("status")).toContainText("feature");
  const left = await choices.getByRole("checkbox").count();
  expect(left).toBeGreaterThan(0);
  expect(left).toBeLessThan(total);
  await choices.getByRole("checkbox").first().check();
  await expect.poll(() => page.evaluate(() => location.hash)).toContain("keep=");
  await expect(keep).toContainText(label);
});

test("The first choice from a bare or an anchored address leaves scroll and focus where they are", async ({ page }) => {
  await installLibrary(page);
  const scrollY = () => page.evaluate(() => Math.round(window.scrollY));
  for (const width of WIDTHS) {
    for (const start of [`#/entry/${WIZARD}`, `#/entry/${WIZARD}?a=arcane-bond`]) {
      const label = `${start} at ${width}px`;
      await page.setViewportSize({ width, height: width === 390 ? 844 : 900 });
      await page.goto(start);
      // A fresh page: the previous round left a menu open on the page that is on screen.
      await page.reload();
      await expect(page.getByRole("heading", { level: 1, name: "Wizard" })).toBeVisible();
      await expect(list(page)).toBeAttached();
      // The reader scrolls to the list by hand, with no stop chosen.
      const keep = menu(page, "keep");
      await keep.evaluate((el) => el.scrollIntoView({ block: "start" }));
      await keep.click();
      const checkbox = panel(page, "keep").getByRole("checkbox", { name: /^Keep Arcane Bond, / });
      await expect(checkbox, label).toBeVisible();
      await checkbox.scrollIntoViewIfNeeded();
      const before = await scrollY();
      expect(before, label).toBeGreaterThan(300);
      await checkbox.check();
      await expect.poll(() => page.evaluate(() => location.hash), label).toContain("keep=arcane-bond");
      // The address now names the stop and the choice; the page did not jump to the heading.
      expect(await page.evaluate(() => location.hash), label).toContain("s=archetypes");
      expect(await page.evaluate(() => location.hash), label).not.toContain("a=");
      await expect(menu(page, "keep"), label).toHaveAccessibleName("Keep: Arcane Bond");
      await page.waitForTimeout(600);
      await expect(checkbox, label).toBeFocused();
      expect(Math.abs((await scrollY()) - before), label).toBeLessThanOrEqual(2);
    }
  }
});

test("The familiar and the animal companion list their archetypes as a class does (#1064)", async ({ page }) => {
  await installLibrary(page);
  // `value` is the companion's value of the Class filter in the Archetypes category.
  const pages = [
    { id: "ref/sidekick/familiar", name: "Familiar", value: "familiar", unplaced: ["Egotist", "School Familiar"] },
    {
      id: "ref/sidekick/animal-companion",
      name: "Animal Companion",
      value: "animal-companion",
      unplaced: ["Accursed Companion", "Feytouched Companion", "Precocious Companion"],
    },
  ];
  for (const { id, name, value, unplaced } of pages) {
    const expected = archetypesOf(id);
    expect(expected.length, id).toBeGreaterThan(15);
    for (const width of WIDTHS) {
      const label = `${name} at ${width}px`;
      await page.setViewportSize({ width, height: width === 390 ? 844 : 900 });
      // Another page first: from a choice in a menu of this page, the address only changes the choice,
      // and that does not move the page.
      await page.goto("#/");
      await expect(page.getByRole("heading", { level: 1, name, exact: true })).toHaveCount(0);
      await page.goto(`#/entry/${id}?s=archetypes`);
      await expect(page.getByRole("heading", { level: 1, name, exact: true })).toBeVisible();
      await expect(page.locator('[data-class-section="archetypes"]'), label).toBeInViewport();
      await expect(rowsOf(page), label).toHaveCount(expected.length);
      expect(await rowTitles(rowsOf(page)), label).toEqual(titles(expected));
      await expect(page.locator(".rich").getByText("Modifies or Replaces:"), label).toHaveCount(0);
      await expect(page.locator(".entry-rel").getByRole("heading", { name: /^Archetypes/ }), label).toHaveCount(0);
      // The rest of the page is that of a rule: no class card, and the index of a long page.
      await expect(page.locator("section.class-card"), label).toHaveCount(0);
      await expect(page.locator(".page-index"), label).toHaveCount(1);

      await menu(page, "keep").click();
      await panel(page, "keep").getByRole("checkbox", { name: /^Keep Improved Evasion, \d+ archetypes?$/ }).check();
      let want = expectedNarrowed(expected, ["improved-evasion"]);
      expect(want.compatible.length, label).toBeGreaterThan(0);
      await expect.poll(() => rowTitles(rowsOf(page)), label).toEqual(titles(want.compatible));
      expect(await rowTitles(list(page).locator("ul.arch-rows").nth(1)), label).toEqual(unplaced);
      await expect(list(page), label).not.toContainText("class feature");
      await countLine(page).getByRole("button", { name: "Show all" }).click();

      const chosen = expected.find((row) => row.checked && (row.trades ?? []).length >= 2)!;
      await menu(page, "with").click();
      await panel(page, "with").getByRole("link", { name: new RegExp(`^${chosen.title}, \\d+$`) }).click();
      want = expectedNarrowed(expected, [], chosen.id);
      await expect.poll(() => rowTitles(rowsOf(page)), label).toEqual(titles(want.compatible));
      expect(await overflow(page), label).toBeLessThanOrEqual(0);
      // An archetype that names no feature of the page: the note does not call it a class feature.
      for (const title of unplaced) {
        const blocked = expected.find((row) => row.title === title)!;
        await page.goto(`#/entry/${id}?s=archetypes&with=${encodeURIComponent(blocked.id)}`);
        await expect(menu(page, "with"), label).toHaveAccessibleName(`Combine with: ${title}`);
        await expect(rowsOf(page), label).toHaveCount(0);
        await expect(list(page), label).toContainText(/ features?[ ,].*so the filter cannot check any archetype against it/);
        await expect(list(page), label).not.toContainText("class feature");
      }
    }
    await page.goto(`#/browse/kind/archetype?facet=archetype_class:${value}`);
    // The strip is on the value, and the rows are its archetypes.
    await expectOnStrip(page, name);
    await expect(page.locator(".list-count")).toHaveText(new RegExp(`^${expected.length} of [\\d,]+ archetypes`));
  }
});

// The cart is separate from Combine with. These are real printed trades, including a repeated
// feature, a trade at only one level, an alteration and a trade the library cannot resolve.
const cartRow = (page: Page, name: string) =>
  rowsOf(page).filter({ has: page.getByRole("link", { name, exact: true }) });
const action = (page: Page, name: string) => cartRow(page, name).getByRole("button");
const special = (page: Page, level: number) =>
  page.locator(".progression-table tbody tr:not(.head-again)").nth(level - 1).locator("td").last();

test("Fits yours counts visible picks and explains an empty Keep result without removing the pick", async ({ page }) => {
  await installLibrary(page);
  await openClass(page, "ref/class/rogue", 390);
  const total = await rowsOf(page).count();
  const visible = rowsOf(page).filter({ visible: true });
  const picked = action(page, "Bellflower Irrigator");
  await picked.click();
  await menu(page, "arch-show").click();
  await panel(page, "arch-show").getByRole("link", { name: /^Fits yours/ }).click();
  await expect(menu(page, "arch-show")).toBeFocused();
  await expect(picked).toBeVisible();
  const matches = await visible.count();
  expect(matches).toBeLessThan(total);
  await expect(countLine(page)).toContainText(`${matches} of ${total} archetypes, ${matches - 1} more`);
  const empty = list(page).getByText("No archetype is known to fit that choice.");
  // The second pick conflicts with every remaining addition.
  const second = action(page, "Eldritch Raider");
  await second.click();
  await expect(visible).toHaveCount(2);
  await expect(countLine(page)).toContainText(`2 of ${total} archetypes, 0 more`);
  await expect(empty).toBeHidden();
  await second.click();
  await expect(visible).toHaveCount(matches);
  const keep = menu(page, "keep");
  await keep.click();
  for (const feature of ["Trapfinding", "Trap Sense", "Rogue Talents"]) {
    await panel(page, "keep").getByRole("checkbox", { name: new RegExp(`^Keep ${feature},`, "i") }).check();
  }
  await page.keyboard.press("Escape");
  await expect(visible).toHaveCount(0);
  await expect(countLine(page)).toContainText(`0 of ${total} archetypes, 0 more`);
  await expect(empty).toBeVisible();
  await countLine(page).getByRole("button", { name: "Show all" }).click();
  await expect(keep).toBeFocused();
  await expect(visible).toHaveCount(total);
  await expect(empty).toBeHidden();
  await expect(picked).toHaveAccessibleName("Added: Bellflower Irrigator");
  await page.goBack();
  await expect(empty).toBeVisible();
  await expect(visible).toHaveCount(0);
});

test("Rogue picks stay in alphabetical order, swap known conflicts, and leave unchecked trades read-only", async ({ page }) => {
  await installLibrary(page);
  await openClass(page, "ref/class/rogue", 390);
  const original = await rowsOf(page).locator("a").allTextContents();
  const swamp = cartRow(page, "Swamp Poisoner");
  await expect(swamp).toContainText(/Not checked: .*Danger sense/);
  await expect(swamp.getByRole("button")).toHaveCount(0);
  await expect(swamp.getByRole("link")).toHaveAttribute("href", "#/entry/ref/arc-rogue/swamp-poisoner");
  const scout = action(page, "Scout");
  await scout.evaluate((el) => el.scrollIntoView({ block: "center" }));
  await scout.focus();
  const top = (await scout.boundingBox())!.y;
  await page.keyboard.press("Enter");
  await expect(scout).toHaveAccessibleName("Added: Scout");
  await expect(scout).toBeFocused();
  await expect.poll(async () => Math.abs((await scout.boundingBox())!.y - top)).toBeLessThan(2);
  await action(page, "Thug").click();
  const picked = page.locator(".cart-items b");
  await expect(picked).toHaveText(["Scout", "Thug"]);
  expect(await rowsOf(page).locator("a").allTextContents()).toEqual(original);
  await expect(special(page, 4).locator("s")).toHaveText("uncanny dodge");
  await expect(special(page, 4).getByRole("link")).toHaveText("Scout's Charge");
  await expect(special(page, 15).locator("s")).toHaveText("trap sense +5");
  await expect(special(page, 15)).not.toContainText("Brutal Beating");
  await expect(page.locator("#h-uncanny-dodge s")).toHaveText("Uncanny Dodge");
  await expect(page.locator(".rich")).not.toContainText("a rogue can react to danger before");
  await expect(page.locator(".rich")).toContainText("whenever a scout makes a charge");
  await expect(action(page, "Knife Master")).toHaveAccessibleName("Swap Thug for Knife Master");
  await menu(page, "arch-show").click();
  await panel(page, "arch-show").getByRole("link", { name: /^Fits yours/ }).click();
  await expect(menu(page, "arch-show")).toBeFocused();
  await expect(action(page, "Knife Master")).toBeHidden();
  await expect(swamp).toBeHidden();
  await expect(scout).toBeVisible();
  await expect(action(page, "Underground Chemist")).toBeVisible();
  await countLine(page).getByRole("button", { name: "Show all" }).click();
  await action(page, "Knife Master").click();
  await expect(picked).toHaveText(["Scout", "Knife Master"]);
  await expect(special(page, 1)).toContainText("Sneak attack +1d6 (changed)");
  await expect(special(page, 1).locator("s")).toHaveText("trapfinding");
  await page.getByRole("button", { name: "Undo", exact: true }).click();
  await expect(picked).toHaveText(["Scout", "Thug"]);
  await action(page, "Underground Chemist").click();
  await expect(special(page, 4).locator("s")).toHaveText(["Rogue talent", "uncanny dodge"]);
  await expect(special(page, 6).locator("s")).toHaveText("trap sense +2");
  await expect(page.locator("#h-rogue-talents s")).toHaveCount(0);
  await page.locator("#cart-bar").click();
  await expect(page.locator(".cart-left")).toContainText("Still standard");
  await page.locator(".cart").getByRole("button", { name: "Show as printed" }).click();
  await expect(page.locator(".progression-table s")).toHaveCount(0);
  await expect(page.locator(".rich")).toContainText("a rogue can react to danger before");
  await expect(page.locator(".rich")).not.toContainText("whenever a scout makes a charge");
  await expect(picked).toHaveText(["Scout", "Thug", "Underground Chemist"]);
  await page.locator(".cart-mode").getByRole("button", { name: "Show your rogue" }).click();
  await page.locator("#page-index-button").click();
  const index = page.locator("#page-index-panel");
  await expect(index).not.toContainText("Uncanny Dodge");
  await index.getByRole("link", { name: /Scout's Charge/ }).click();
  await expect(page.locator('.feature-head [id$="--scout-s-charge"]')).toBeInViewport();
  await page.reload();
  await expect(picked).toHaveText(["Scout", "Thug", "Underground Chemist"]);
  await expect(page.locator('.feature-head [id$="--scout-s-charge"]')).toBeInViewport();
  expect(await overflow(page)).toBeLessThanOrEqual(0);
});

test("Fighter shows each trade at its level and keeps Combine with independent of the cart", async ({ page }) => {
  await installLibrary(page);
  await openClass(page, FIGHTER, 1280);
  await action(page, "Two-Handed Fighter").click();
  await expect(page.locator(".cart-title")).toHaveText("Your fighter 1");
  await expect(special(page, 2).locator("s")).toHaveText("bravery +1");
  await expect(special(page, 2).getByRole("link")).toHaveText("Shattering Strike");
  await expect(special(page, 6).locator("s")).toHaveText("bravery +2");
  await expect(special(page, 3).getByRole("link")).toHaveText("Overhand Chop");
  await expect(special(page, 7).getByRole("link")).toHaveText("Backswing");
  await expect(special(page, 11).getByRole("link")).toHaveText("Piledriver");
  await expect(special(page, 15).getByRole("link")).toHaveText("Greater Power Attack");
  // Weapon Training still comes at level 5, but only for two-handed melee weapons.
  await expect(special(page, 5)).toHaveText("Weapon training 1 (changed)");
  await expect(page.locator("#page-index-panel")).not.toContainText("Bravery");
  await expect(page.locator("#page-index-panel")).toContainText("Shattering Strike");
  await special(page, 7).getByRole("link").click();
  await expect(page.locator('.feature-head [id$="--backswing"]')).toBeInViewport();
  await menu(page, "with").click();
  await panel(page, "with").getByRole("link", { name: /^Archer, / }).click();
  await expect(menu(page, "with")).toHaveAccessibleName("Combine with: Archer");
  await expect(page.locator(".cart-items b")).toHaveText("Two-Handed Fighter");
  await page.locator(".cart").getByRole("button", { name: "Remove all" }).click();
  await expect(page.locator(".progression-table s")).toHaveCount(0);
  await expect(menu(page, "with")).toHaveAccessibleName("Combine with: Archer");
  await expect(page.locator("#h-bravery")).toBeVisible();
  await page.locator(".cart").getByRole("button", { name: "Undo" }).click();
  await expect(page.locator(".cart-items b")).toHaveText("Two-Handed Fighter");
  expect(await overflow(page)).toBeLessThanOrEqual(0);
});

test("A gain can precede its cost or stand alone in the class table", async ({ page }) => {
  await installLibrary(page);
  await openClass(page, "ref/class/rogue", 390);
  await action(page, "Roof Runner").click();
  await expect(special(page, 2)).toHaveText("Evasion, rogue talent, Tumbling Descent");
  await expect(special(page, 3).locator("s")).toHaveText("trap sense +1");
  await expect(page.locator(".progression-table").getByRole("link", { name: "Tumbling Descent" })).toHaveCount(1);
  await special(page, 2).getByRole("link").click();
  await expect(page.locator('.feature-head [id$="--tumbling-descent"]')).toBeInViewport();

  await openClass(page, FIGHTER, 1280);
  await action(page, "Brawler").click();
  for (const [level, title] of [[2, "Close Control"], [3, "Close Combatant"], [9, "No Escape"], [13, "Stand Still"]] as const) {
    await expect(special(page, level).getByRole("link")).toHaveText(title);
    await expect(page.locator(".progression-table").getByRole("link", { name: title, exact: true })).toHaveCount(1);
  }
  await expect(special(page, 3).locator("s")).toHaveText("Armor training 1");
  await expect(special(page, 5).locator("s")).toHaveText("Weapon training 1");
  await expect(special(page, 13).locator("s")).toHaveText("Weapon training 3");
});

test("Replacement rules include their subsections and follow any retained base rules", async ({ page }) => {
  await installLibrary(page);
  await openClass(page, "ref/class/cleric", 1280);
  await action(page, "Forgemaster").click();
  const body = page.locator(".entry > .rich");
  const strong = body.locator("p[data-rule-prose] > strong");
  for (const rune of ["Ancient Splendor", "Deathstrike", "Durability", "Featherlight", "Forgemaster's Blessing",
    "Glowglyph", "Spellguard", "Thief-Curse", "Tracer"]) {
    await expect(strong.filter({ hasText: new RegExp(`^${rune}$`) })).toHaveCount(1);
  }
  await expect(body).toContainText("the cleric may sense its location at will");
  await expect(special(page, 5).getByRole("link", { name: "Master Smith" })).toBeVisible();

  await openClass(page, "ref/class/antipaladin", 1280);
  await action(page, "Insinuator").click();
  await expect(strong.filter({ hasText: /^Bonded Weapon$/ })).toHaveCount(1);
  await expect(strong.filter({ hasText: /^Outsider Servant$/ })).toHaveCount(1);
  await expect(body).toContainText("the first special ability added to a weapon must correspond");
  await expect(body).toContainText("the insinuator gains a new outsider servant each day");

  await openClass(page, "ref/class/cavalier", 1280);
  await action(page, "Beast Rider").click();
  await expect(body.locator('[id$="--exotic-mount"]')).toHaveCount(1);
  const rules = await body.innerText();
  const original = rules.indexOf("A cavalier gains the service of a loyal and trusty steed");
  const last = rules.indexOf("A Medium cavalier can select a zebra as a mount");
  const gain = rules.indexOf("Exotic Mount (Ex)");
  expect(original).toBeGreaterThan(-1);
  expect(last).toBeGreaterThan(original);
  expect(gain).toBeGreaterThan(last);
  expect(rules.indexOf("At 1st level, a beast rider forms a bond")).toBeGreaterThan(gain);
  expect(rules.indexOf("Order (Ex)")).toBeGreaterThan(gain);
});

test("Back and Forward restore picks without reviving Undo or a copied link", async ({ page, context, browserName }) => {
  await installLibrary(page);
  if (browserName === "chromium") await context.grantPermissions(["clipboard-write"]);
  await openClass(page, "ref/class/rogue", 1280);
  await action(page, "Scout").click();
  await menu(page, "arch-show").click();
  await panel(page, "arch-show").getByRole("link", { name: /^Fits yours/ }).click();
  await action(page, "Thug").click();
  const cart = page.locator(".cart");
  const picks = cart.locator(".cart-items b");
  await cart.getByRole("button", { name: "Remove Scout" }).click();
  await expect(picks).toHaveText(["Thug"]);
  await expect(cart.locator(".cart-notice")).toContainText("Scout removed");
  await cart.getByRole("button", { name: "Copy link" }).click();
  const feedback = cart.getByRole("button", { name: "Link copied" }).or(cart.locator(".tool-copy"));
  await expect(feedback).toBeVisible();
  await page.goBack();
  await expect(picks).toHaveText(["Scout"]);
  await expect(cart.locator(".cart-notice")).toBeEmpty();
  await expect(feedback).toHaveCount(0);
  await page.goForward();
  await expect(picks).toHaveText(["Thug"]);
  await expect(cart.locator(".cart-notice")).toBeEmpty();
  await expect(feedback).toHaveCount(0);
});

test("Rule links in class features retain keyboard and hover previews", async ({ page, hasTouch }) => {
  test.skip(hasTouch, "Keyboard and mouse interaction");
  await installLibrary(page);
  await openClass(page, "ref/class/rogue", 1280);
  const link = page.locator('.rich p[data-rule-prose] a[href="#/entry/ref/rule/concealment"]').first();
  const title = page.getByRole("tooltip").locator("strong");
  await page.keyboard.press("Tab");
  await link.evaluate((el) => el.scrollIntoView({ block: "center" }));
  await link.focus();
  await expect(title).toHaveText("Concealment");
  await page.keyboard.press("Escape");
  await expect(title).toBeHidden();
  await link.blur();
  await link.hover();
  await expect(title).toHaveText("Concealment");
});

test("Mixed Special cells keep spell links and emphasis with picks and as printed", async ({ page }) => {
  await installLibrary(page);
  const cart = page.locator(".cart");
  const printed = cart.getByRole("button", { name: "Show as printed" });
  await openClass(page, "ref/class/summoner", 390);
  const first = special(page, 1);
  const summon = first.locator('em > a.xref[href="#/entry/ref/spell/summon-monster-1"]');
  const original = "Cantrips, eidolon, life link, summon monster I";
  await expect(first).toHaveText(original);
  await expect(summon).toHaveText("summon monster I");
  await action(page, "Synthesist").click();
  await expect(first.locator("s")).toHaveText(["eidolon", "life link"]);
  await expect(first.getByRole("link")).toHaveText(["Fused Eidolon", "Fused Link", "summon monster I"]);
  await expect(summon).toHaveText("summon monster I");
  await page.locator("#cart-bar").click();
  await printed.click();
  await expect(first).toHaveText(original);
  await expect(first.locator("s")).toHaveCount(0);
  await expect(summon).toHaveText("summon monster I");
  await page.locator(".cart-mode").getByRole("button", { name: "Show your summoner" }).click();
  await first.getByRole("link", { name: "Fused Link" }).click();
  await expect(page.locator('.feature-head [id$="--fused-link"]')).toBeInViewport();
  expect(await overflow(page)).toBeLessThanOrEqual(0);

  await openClass(page, "ref/class/inquisitor", 1280);
  const second = special(page, 2);
  const fifth = special(page, 5);
  const spell = 'em > a.xref[href="#/entry/ref/spell/discern-lies"]';
  const asPrinted = async () => {
    await expect(second).toHaveText("Cunning initiative, detect alignment, track");
    await expect(second.locator("em")).toHaveText("detect alignment,");
    await expect(fifth).toHaveText("Bane, discern lies");
    await expect(fifth.locator(spell)).toHaveText("discern lies");
    await expect(page.locator(".progression-table s")).toHaveCount(0);
  };
  await asPrinted();
  await action(page, "Infiltrator").click();
  // The comma is inside the emphasis, the following space outside it.
  await expect(second.locator("em")).toHaveText("detect alignment,");
  await expect(second.locator("s")).toHaveText("track");
  await expect(second.getByRole("link")).toHaveText("Forbidden Lore");
  await expect(fifth.locator("s").locator(spell)).toHaveText("discern lies");
  await expect(fifth.getByRole("link")).toHaveText(["discern lies", "Necessary Lies"]);
  await printed.click();
  await asPrinted();
  await cart.getByRole("button", { name: "Show your inquisitor" }).click();
  await expect(fifth.locator("s").locator(spell)).toHaveText("discern lies");
  await cart.getByRole("button", { name: "Remove all" }).click();
  await asPrinted();
});
