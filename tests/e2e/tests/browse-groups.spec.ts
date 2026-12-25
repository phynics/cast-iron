import type { Page } from "@playwright/test";
import { installedTest as test, expect, loadCorpus } from "./fixtures";
import { allSpellRows, corpusEntry, isMember, visibleWithout, count, featLeadsTo, installLibrary, letterId, listLetters, num, openBookGroups, openQuickSearch, quickField, waitControlled, waitResults, closeQuickSearch } from "./helpers";

const corpus = loadCorpus();
/** The books the corpus marks third party (#189); a settled profile starts without them. */
const thirdParty = new Set<string>(
  corpus.catalog.sources.filter((row: any) => row.third_party).map((row: any) => row.id as string),
);
/** The catalog rows the default active set shows: every entry with a book that is not third party. */
const activeStubs = corpus.catalog.entries.filter(
  (stub: any) => visibleWithout(stub, thirdParty),
);
const activeIds = new Set(activeStubs.map((stub: any) => stub.id as string));

test("Home blurbs describe the lists as they are", async ({ page }) => {
  await installLibrary(page);
  await page.goto("#/");
  await expect(page.getByText("Class variants, with a filter by class", { exact: true })).toBeVisible();
  await expect(page.getByText("Standard and alternate traits of every race", { exact: true })).toBeVisible();
  await expect(page.getByText("Bloodlines, domains, rage powers, and other class choices", { exact: true })).toBeVisible();
});

test("Compact spell rows are shorter than Expanded ones on a wide screen too (#976)", async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 800 });
  await installLibrary(page);
  await page.goto("#/spells/Wizard/3");
  const row = page.locator(".spell-row:has(.spell-gist)").first();
  await expect(row).toBeVisible();
  // The links above the rows end where the rows end (#986).
  const right = async (selector: string) => {
    const box = (await page.locator(selector).first().boundingBox())!;
    return box.x + box.width;
  };
  expect(Math.abs(await right("main .page-link") - await right(".spell-rows"))).toBeLessThan(2);
  expect(await right(".lvl-density")).toBeLessThanOrEqual(await right(".spell-rows") + 9);
  const height = async () => (await row.boundingBox())!.height;
  const expanded = await height();
  // The saving throw says what it is, in a short form. It stands on the name line with the school and
  // the book, each in a column of its own, and the whole sentence is below (#1031).
  const part = (name: string, selector: string) => page.locator(".spell-row")
    .filter({ has: page.getByRole("link", { name, exact: true }) }).locator(selector);
  await expect(part("Fireball", ".spell-save")).toHaveText("Reflex save, half");
  await expect(part("Fly", ".spell-save")).toHaveText("Will save (harmless)");
  await expect(part("Fly", ".spell-gist")).toHaveText(/^The subject can fly .* medium or heavy load\)$/);
  const box = async (name: string, selector: string) => (await part(name, selector).boundingBox())!;
  const name = await box("Fly", ".spell-name");
  let left = name.x;
  for (const selector of [".spell-save", ".spell-school", ".spell-book"]) {
    const fact = await box("Fly", selector);
    expect(fact.x).toBeGreaterThan(left);
    expect(Math.abs(fact.x - (await box("Fireball", selector)).x)).toBeLessThan(1);
    expect(fact.y).toBeLessThan(name.y + name.height);
    left = fact.x;
  }
  expect((await box("Fly", ".spell-gist")).y).toBeGreaterThanOrEqual(name.y + name.height - 2);
  await page.locator(".level-nav").getByRole("button", { name: "Compact rows" }).click();
  await expect(page.locator(".spell-list")).toHaveAttribute("data-density", "compact");
  const compact = await height();
  expect(compact).toBeGreaterThanOrEqual(44);
  expect(compact).toBeLessThan(expanded - 8);
  // A Compact row leaves out the save and the book, and says so to a screen reader.
  await expect(part("Fly", ".spell-save")).toBeHidden();
  await expect(part("Fly", ".spell-book")).toBeHidden();
  await expect(page.locator(".spell-list .list-note")).toContainText("Expanded rows also show the saving throw.");
});

test("The Class menu of the archetypes names a class as its page does (#976)", async ({ page }) => {
  await installLibrary(page);
  await page.goto("#/browse/kind/archetype?facet=archetype_class:unchained-summoner");
  await expect(page.getByRole("button", { name: "Class: Unchained Summoner", exact: true })).toBeVisible();
});

test("A long kind opens one letter group, focuses it, and Back returns to it", async ({ page }) => {
  await installLibrary(page);
  await waitControlled(page);
  const fireball = corpusEntry("spell", "Fireball");

  await page.goto("#/browse/kind/spell?l=F");
  await expect(page.getByRole("navigation", { name: "Jump to letter" })).toBeVisible();
  const group = page.locator(`#${letterId("F")}`);
  const heading = group.locator(".letter-head");
  await expect(heading).toHaveText(/^F/);
  await expect(heading).toBeInViewport();
  await expect(heading).toBeFocused();
  await expect(page.locator('.letter-btn[aria-current="true"]')).toHaveText("F");
  // Only the selected group holds entry links; the other letters stay collapsed.
  await expect(page.locator(".letter-group .letter-head-link").first()).toBeVisible();
  await expect(page.locator(".letter-head-link .letter-head-chevron").first()).toBeVisible();

  // A duplicated title sits inside a SourceVariants disclosure, so follow the entry href.
  const link = group.locator(`a[href="#/entry/${fireball.id}"]`);
  await expect(link).toHaveCount(1);
  const details = link.locator("xpath=ancestor::details");
  if ((await details.count()) > 0 && !(await details.evaluate((element: HTMLDetailsElement) => element.open))) {
    await details.locator("summary").click();
  }
  await link.scrollIntoViewIfNeeded();
  const offset = () => page.evaluate(() => Math.round(window.scrollY));
  const left = await offset();
  await link.click();
  await expect(page.getByRole("heading", { level: 1, name: fireball.title })).toBeVisible();
  await expect.poll(() => new URL(page.url()).hash).toContain(`#/entry/${fireball.id}`);

  // Back is at the row that was opened, not at the heading (#946), and its link has the focus (#1033).
  await page.goBack();
  await expect.poll(() => new URL(page.url()).hash).toBe("#/browse/kind/spell?l=F");
  await expect.poll(offset).toBe(left);
  await expect(link).toBeFocused();
  await expect(page.locator(`#${letterId("F")} .entry-list`)).toBeVisible();
  await expect(page.locator('.letter-btn[aria-current="true"]')).toHaveText("F");
});

test("A short kind stays one flat list without a jump bar", async ({ page }) => {
  await installLibrary(page);
  await waitControlled(page);
  const classes = corpus.catalog.entries.filter((stub) => stub.kind === "class");
  expect(classes.length).toBeLessThanOrEqual(200);
  await page.goto("#/browse/kind/class");
  await expect(page.getByRole("navigation", { name: "Jump to letter" })).toHaveCount(0);
  await expect(page.locator('.entry-list a[href^="#/entry/"]')).toHaveCount(classes.length);
});

test("A kind's list page is a title, a count line, the filters, a letter bar and rows, with no breadcrumb, lede or search link", async ({ page }) => {
  await installLibrary(page);
  const feats = activeStubs.filter((stub) => stub.kind === "feat");
  expect(feats.length).toBeGreaterThan(200);
  await page.goto("#/browse/kind/feat");
  const main = page.locator("main");
  const title = main.getByRole("heading", { level: 1, name: "Feats" });
  await expect(title).toBeVisible();
  // The count line names the kind and is a live region.
  const line = main.locator(".list-count");
  await expect(line).toHaveText(`${count(feats.length)} feats`);
  await expect(line).toHaveAttribute("aria-live", "polite");

  // What the template removed stays removed.
  await expect(main.locator("nav.crumbs")).toHaveCount(0);
  await expect(main.getByRole("navigation", { name: "Breadcrumb" })).toHaveCount(0);
  await expect(main.locator(".lede-line")).toHaveCount(0);
  await expect(main.getByText("Feats by type")).toHaveCount(0);
  await expect(main.getByRole("link", { name: /^Search feats$/ })).toHaveCount(0);
  await expect(main.getByText("in your active books")).toHaveCount(0);

  // The order, top to bottom: title, count, filters, letter bar, rows.
  const nav = main.getByRole("navigation", { name: "Jump to letter" });
  await expect(nav).toBeVisible();
  const top = async (locator: ReturnType<typeof main.locator>) => (await locator.first().boundingBox())!.y;
  const ys = [await top(title), await top(line), await top(main.locator(".lenses")), await top(nav), await top(main.locator(".letter-group"))];
  expect([...ys].sort((a, b) => a - b)).toEqual(ys);
  expect(new Set(ys).size).toBe(ys.length);
  expect(await nav.evaluate((el) => getComputedStyle(el).position)).toBe("sticky");

  // The ways out of the removed pieces still exist: the tab bar leads home, and the header
  // icon opens a search scoped to this list.
  await expect(page.getByRole("navigation", { name: "Primary" }).getByRole("link", { name: "Home", exact: true })).toBeVisible();
  await expect(page.locator("header.app-header").getByRole("button", { name: "Search", exact: true })).toBeVisible();
});

test("A short kind has a count line but no letter bar", async ({ page }) => {
  await installLibrary(page);
  const classes = corpus.catalog.entries.filter((stub) => stub.kind === "class");
  await page.goto("#/browse/kind/class");
  await expect(page.locator("main .list-count")).toHaveText(`${count(classes.length)} ${classes.length === 1 ? "class" : "classes"}`);
  await expect(page.locator("main nav.crumbs")).toHaveCount(0);
  await expect(page.getByRole("navigation", { name: "Jump to letter" })).toHaveCount(0);
});

test("Feat chains and the spell pages start their crumbs below a tab destination", async ({ page }) => {
  await installLibrary(page);
  await page.goto("#/feats/chains");
  await expect(page.locator("main .crumbs li")).toHaveText(["Feats"]);
  await page.goto("#/spells");
  await expect(page.locator("main .crumbs li")).toHaveText(["Spells"]);
  const crumbs = page.locator("main .crumbs");
  await expect(crumbs.getByRole("link", { name: "Home" })).toHaveCount(0);
});

// ---- Races: a list under the printed group headings (#196, #576) ----

// The headings of the Advanced Race Guide's chapters, in that order, as the list shows them.
const RACE_GROUP_HEADINGS: [string, string][] = [
  ["core_race", "Core races"],
  ["featured_race", "Featured races"],
  ["uncommon_race", "Uncommon races"],
  ["other_race", "Other races"],
];
const typedRaces = [...corpus.entries.values()].filter(
  (entry) => entry.kind === "race" && entry.id.startsWith("ref/race/") && activeIds.has(entry.id),
);
const raceGroupCounts = typedRaces.reduce((counts, entry) => {
  const group = entry.race_group;
  if (group) counts.set(group, (counts.get(group) ?? 0) + 1);
  return counts;
}, new Map<string, number>());
const raceCount = activeStubs.filter((stub) => stub.kind === "race").length;

test("The Races list sits under the printed group headings, with no filter", async ({ page }) => {
  // The pinned corpus carries all four printed race groups (#196). No skip: a corpus
  // without them must fail here.
  expect([...raceGroupCounts.keys()].sort()).toEqual([
    "core_race",
    "featured_race",
    "other_race",
    "uncommon_race",
  ]);
  await installLibrary(page);
  await waitControlled(page);
  await page.goto("#/browse/kind/race");
  const main = page.locator("main");
  await expect(main.locator(".list-count")).toHaveText(`${count(raceCount)} races`);
  await expect(main.locator("h2.letter-head").first()).toBeVisible();

  // No pill, no filter and no letter bar: the groups are all visible at once.
  await expect(main.locator(".lens-chip, .lens-more, .filter-btn, .filter-row")).toHaveCount(0);
  await expect(main.getByRole("navigation", { name: "Jump to letter" })).toHaveCount(0);

  // The headings follow the Advanced Race Guide order, each with its count. Other races also
  // holds a race that has no group, so its count is at least the typed group's.
  const heads = await main.locator("h2.letter-head").allInnerTexts();
  const labels = heads.map((head) => head.replace(/\s*[\d,]+$/, "").trim());
  expect(labels).toEqual(RACE_GROUP_HEADINGS.map(([, label]) => label));
  const headCounts = heads.map((head) => num(head.match(/([\d,]+)$/)?.[1]));
  for (const [index, [group]] of RACE_GROUP_HEADINGS.entries()) {
    const typed = raceGroupCounts.get(group)!;
    if (group === "other_race") expect(headCounts[index]).toBeGreaterThanOrEqual(typed);
    else expect(headCounts[index]).toBe(typed);
  }
  expect(headCounts.reduce((sum, value) => sum + value, 0)).toBe(raceCount);

  // The first group holds the core races, and a race opens, and Back returns to the list.
  const core = main.locator("section.letter-group").first();
  await expect(core.getByRole("link", { name: "Dwarf" }).first()).toBeVisible();
  await core.getByRole("link", { name: "Dwarf" }).first().click();
  await expect(page.getByRole("heading", { level: 1, name: "Dwarf" })).toBeVisible();
  await page.goBack();
  await expect.poll(() => new URL(page.url()).hash).toBe("#/browse/kind/race");
  await expect(main.locator("h2.letter-head")).toHaveCount(RACE_GROUP_HEADINGS.length);

  // An old link with a group in it shows the same grouped list, and the address drops the group.
  await page.goto("#/browse/kind/race?facet=race_group:core_race");
  await expect(main.locator("h2.letter-head")).toHaveCount(RACE_GROUP_HEADINGS.length);
  await expect.poll(() => new URL(page.url()).hash).toBe("#/browse/kind/race");
  await expect(main.locator(".list-count")).toHaveText(`${count(raceCount)} races`);

  // A book-filtered list stays one A to Z list.
  await page.goto("#/browse/kind/race?source=core-rulebook");
  await expect(main.locator(".entry-list a[href^='#/entry/']").first()).toBeVisible();
  // It has no printed-group headings.
  await expect(main.locator("h2.letter-head", { hasText: /races/i })).toHaveCount(0);
});

// ---- Racial traits: the Race menu (#577) ----

const racialTraitCount = activeStubs.filter((stub) => stub.kind === "racial_trait").length;
const dwarfTraits = [...corpus.entries.values()].filter(
  (entry) =>
    entry.kind === "racial_trait" &&
    activeIds.has(entry.id) &&
    (entry.relations ?? []).some((relation: any) => relation.kind === "part" && relation.target === "ref/race/dwarf"),
).length;

test("The Race menu narrows the racial traits to one race, and Quick search takes the race as its scope", async ({ page }) => {
  await installLibrary(page);
  await page.goto("#/browse/kind/racial_trait");
  const main = page.locator("main");
  const button = main.getByRole("button", { name: /^Race: / });
  await expect(button).toHaveText("Race: All races");
  await expect(main.locator(".list-count")).toHaveText(`${count(racialTraitCount)} racial traits`);
  expect(dwarfTraits).toBeGreaterThan(0);
  expect(dwarfTraits).toBeLessThan(racialTraitCount);

  // More than ten races: a find field, focused on open.
  await button.click();
  const panel = page.locator(`#${await button.getAttribute("aria-controls")}`);
  await expect(panel.getByRole("searchbox", { name: "Find a race" })).toBeFocused();
  await panel.getByRole("searchbox").fill("dwarf");
  await panel.getByRole("list", { name: "Racial trait race" }).getByRole("link", { name: `Dwarf, ${count(dwarfTraits)}`, exact: true }).click();

  await expect.poll(() => new URL(page.url()).hash).toBe("#/browse/kind/racial_trait?facet=racial_trait_race:dwarf");
  const line = main.locator(".list-count");
  await expect(line).toHaveText(`${count(dwarfTraits)} of ${count(racialTraitCount)} racial traits · Show all`);
  await expect(main.getByRole("button", { name: "Race: Dwarf" })).toBeFocused();
  // The race is the menu's value, so no row repeats it.
  const sources = await main.locator(".entry-list .row-source").allInnerTexts();
  for (const text of sources) expect(text).not.toContain("Dwarf");

  // The header search keeps the race, with its title as the scope.
  await page.locator("header.app-header").getByRole("button", { name: "Search", exact: true }).click();
  await expect(page.getByRole("button", { name: "Remove scope: Dwarf racial traits", exact: true })).toBeVisible();
  await expect(quickField(page)).toHaveAttribute("placeholder", "Search Dwarf racial traits");
  await closeQuickSearch(page);

  // The search filter panel offers the race for racial traits.
  await page.goto("#/search?q=attributes&kind=racial_trait");
  await expect(page.locator(".filters").getByRole("button", { name: "Race: All races", exact: true })).toBeVisible();

  // A race that holds no trait shows the empty state with the way out.
  await page.goto("#/browse/kind/racial_trait?facet=racial_trait_race:aboleth");
  await expect(main.getByText("No Aboleth racial traits in your active books.")).toBeVisible();
  await expect(main.getByRole("link", { name: "Show all racial traits" })).toBeVisible();
});

// ---- Afflictions and traps: menus that filter in place (#592, #931) ----

const activeOf = (kind: string): any[] => [...corpus.entries.values()].filter((entry: any) => entry.kind === kind && activeIds.has(entry.id));
const afflictionCount = activeStubs.filter((stub) => stub.kind === "affliction").length;
const afflictionsOfType = (type: string) => activeOf("affliction").filter((entry) => (entry.tags ?? []).includes(type));
/** The saving throw the printed save names; a bare DC and a missing row name none. */
const saveOf = (entry: any): string | undefined => entry.affliction?.save?.match(/^(Fortitude|Reflex|Will) /)?.[1];

test("The affliction Type and Save menus narrow the list in place, and Quick search takes the choices", async ({ page }) => {
  await installLibrary(page);
  await page.goto("#/browse/kind/affliction");
  const main = page.locator("main");
  const button = main.getByRole("button", { name: /^Type: / });
  await expect(button).toHaveText("Type: All types");
  await expect(main.locator(".list-count")).toHaveText(`${count(afflictionCount)} afflictions`);
  const diseases = afflictionsOfType("disease");
  expect(diseases.length).toBeGreaterThan(0);
  expect(diseases.length).toBeLessThan(afflictionCount);

  // Six types: a panel with no find field.
  await button.click();
  const panel = page.locator(`#${await button.getAttribute("aria-controls")}`);
  await expect(panel).toBeVisible();
  await expect(panel.getByRole("searchbox")).toHaveCount(0);
  const list = panel.getByRole("list", { name: "Affliction type" });
  for (const label of ["Addiction", "Curse", "Disease", "Infestation", "Insanity", "Poison"]) {
    const n = afflictionsOfType(label.toLowerCase()).length;
    await expect(list.getByRole("checkbox", { name: `Type ${label}, ${count(n)} afflictions`, exact: true })).toBeVisible();
  }
  await list.getByRole("checkbox", { name: /^Type Disease, / }).check();
  await expect.poll(() => new URL(page.url()).hash).toBe("#/browse/kind/affliction?facet=affliction_type:disease");
  await expect(main.locator(".list-count")).toHaveText(`${count(diseases.length)} of ${count(afflictionCount)} afflictions · Show all`);
  await expect(main.getByRole("button", { name: "Type: Disease" })).toBeVisible();
  // Rows are listed, and none is a creature's poison.
  await expect(main.locator(".entry-list a").first()).toBeVisible();
  await expect(main.getByRole("link", { name: /^Poison \(Ex\)/ })).toHaveCount(0);

  // The header search keeps the type as its scope.
  await page.locator("header.app-header").getByRole("button", { name: "Search", exact: true }).click();
  await expect(page.getByRole("button", { name: "Remove scope: Disease afflictions", exact: true })).toBeVisible();
  await expect(quickField(page)).toHaveAttribute("placeholder", "Search Disease afflictions");
  await closeQuickSearch(page);

  // Back returns to every affliction.
  await page.goBack();
  await expect.poll(() => new URL(page.url()).hash).toBe("#/browse/kind/affliction");
  await expect(main.getByRole("button", { name: "Type: All types" })).toBeVisible();
  await expect(main.locator(".list-count")).toHaveText(`${count(afflictionCount)} afflictions`);

  // Save: an affliction without a named save is in no choice, and the list counts them.
  const fortitude = activeOf("affliction").filter((entry) => saveOf(entry) === "Fortitude");
  const unnamed = activeOf("affliction").filter((entry) => !saveOf(entry));
  expect(unnamed.length).toBeGreaterThan(0);
  await page.goto("#/browse/kind/affliction?facet=affliction_save:Fortitude");
  await expect(main.getByRole("button", { name: "Save: Fortitude" })).toBeVisible();
  await expect(main.locator(".list-count")).toHaveText(`${count(fortitude.length)} of ${count(afflictionCount)} afflictions · Show all`);
  await expect(main.locator(".list-note")).toHaveText(`${count(unnamed.length)} afflictions are not listed: the library has no save for them.`);

  // The search filter panel offers the type and the save for afflictions.
  await page.goto("#/search?q=poison&kind=affliction");
  const filters = page.locator(".filters");
  await expect(filters.getByRole("button", { name: "Affliction type: All types", exact: true })).toBeVisible();
  await expect(filters.getByRole("group", { name: "Save" }).getByRole("checkbox", { name: /^Fortitude/ })).toBeAttached();
});

test("The poison type lists the creature afflictions titled Poison (Ex)", async ({ page }) => {
  await installLibrary(page);
  const poison = afflictionsOfType("poison").length;
  expect(poison).toBeGreaterThan(0);
  await page.goto("#/browse/kind/affliction?facet=affliction_type:poison&l=P");
  const main = page.locator("main");
  await expect(main.getByRole("button", { name: "Type: Poison" })).toBeVisible();
  await expect(main.locator(".list-count")).toHaveText(`${count(poison)} of ${count(afflictionCount)} afflictions · Show all`);
  await expect(main.locator(".entry-list a", { hasText: /^Poison \(Ex\)/ }).first()).toBeVisible();
});

test("A type that holds no affliction shows the empty state with the way out", async ({ page }) => {
  await installLibrary(page);
  const main = page.locator("main");
  await page.goto("#/browse/kind/affliction?facet=affliction_type:lycanthropy");
  await expect(main.getByText("No Lycanthropy afflictions in your active books.")).toBeVisible();
  await expect(main.getByRole("link", { name: "Show all afflictions" })).toBeVisible();
  await expect(main.getByRole("link", { name: "Manage books" })).toBeVisible();
});

test("Traps filter by type and CR, and can be ordered by CR", async ({ page }) => {
  await installLibrary(page);
  const traps = activeOf("trap");
  const ofKind = (kind: string) => traps.filter((entry) => (entry.trap?.trap_type ?? "").split(" and ").includes(kind));
  const atCr = (low: number, high: number) =>
    traps.filter((entry) => entry.trap?.cr && entry.trap.cr.twenty_fourths >= low * 24 && entry.trap.cr.twenty_fourths <= high * 24);
  // A trap that prints two types is listed under each.
  const both = traps.filter((entry) => entry.trap?.trap_type === "mechanical and technological");
  expect(both.length).toBeGreaterThan(0);
  expect(ofKind("technological")).toEqual(expect.arrayContaining(both));

  await page.goto("#/browse/kind/trap");
  const main = page.locator("main");
  const listCount = main.locator(".list-count");
  await expect(listCount).toHaveText(`${count(traps.length)} traps`);
  const open = async (group: string) => {
    const button = main.getByRole("button", { name: new RegExp(`^${group}: `) });
    await button.click();
    return page.locator(`#${await button.getAttribute("aria-controls")}`);
  };

  const types = (await open("Type")).getByRole("list", { name: "Trap type" });
  await types.getByRole("checkbox", { name: `Type Technological, ${count(ofKind("technological").length)} ${ofKind("technological").length === 1 ? "trap" : "traps"}`, exact: true }).check();
  await expect.poll(() => new URL(page.url()).hash).toBe("#/browse/kind/trap?facet=trap_type:technological");
  await expect(listCount).toHaveText(`${count(ofKind("technological").length)} of ${count(traps.length)} traps · Show all`);
  await types.getByRole("checkbox", { name: /^Type Mechanical, / }).check();
  await expect(listCount).toHaveText(`${count(ofKind("mechanical").length)} of ${count(traps.length)} traps · Show all`);

  // The CR range of the creature list.
  await page.goto("#/browse/kind/trap");
  const cr = await open("CR");
  await cr.getByRole("combobox", { name: "From" }).selectOption({ label: "2" });
  await cr.getByRole("combobox", { name: "To" }).selectOption({ label: "4" });
  await expect(main.getByRole("button", { name: "CR: 2 to 4" })).toBeVisible();
  await expect(listCount).toHaveText(`${count(atCr(2, 4).length)} of ${count(traps.length)} traps · Show all`);

  // By CR the rows stand under rating headings, and a short list has no jump bar.
  await main.getByRole("combobox", { name: "Sort", exact: true }).selectOption({ label: "Highest CR" });
  await expect.poll(() => new URL(page.url()).hash).toContain("sort=cr-desc");
  await expect(main.locator(".letter-head").first()).toHaveText(/^CR 4 /);
  await expect(main.getByRole("navigation", { name: "Jump to challenge rating" })).toHaveCount(0);

  // The search filter panel offers both for traps, and counts traps.
  await page.goto("#/search?q=trap&kind=trap");
  const filters = page.locator(".filters");
  await expect(filters.getByRole("group", { name: "Trap type" })).toBeAttached();
  await filters.getByRole("button", { name: "CR: All CRs", exact: true }).click();
  await expect(filters.getByRole("checkbox", { name: /^CR 1, [\d,]+ traps?$/ })).toBeVisible();
});

// ---- Feats: the filter menu, filtering in place, Feat chains and the chain marker (#193 PR 2) ----

const featsInCombat = [...corpus.entries.values()]
  .filter((entry) => activeIds.has(entry.id) && entry.kind === "feat" && (entry.fields?.feat_types ?? []).includes("Combat"))
  .length;
const featCount = activeStubs.filter((stub) => stub.kind === "feat").length;
const typeButton = (page: Page) => page.getByRole("button", { name: /^Type: /, exact: false });

test("The feat type menu opens, finds a type, filters the list in place, and Back returns to all types", async ({ page }) => {
  await installLibrary(page);
  await page.goto("#/browse/kind/feat");
  const main = page.locator("main");
  // The pill wall, its heading, "24 more" and the Feat chains card are gone.
  await expect(typeButton(page)).toHaveText("Type: All types");
  await expect(main.locator(".lens-chip, .lens-more, .lens-page, .lens-pages")).toHaveCount(0);
  await expect(main.getByText("By feat type")).toHaveCount(0);

  const button = typeButton(page);
  await expect(button).toBeEnabled();
  expect(await button.evaluate((el) => getComputedStyle(el).borderRadius)).toBe("6px");
  expect(Math.round((await button.boundingBox())!.height)).toBeGreaterThanOrEqual(44);
  await expect(button).toHaveAttribute("aria-expanded", "false");
  const panelId = (await button.getAttribute("aria-controls"))!;
  const panel = page.locator(`#${panelId}`);
  await expect(panel).toBeHidden();

  await button.click();
  await expect(button).toHaveAttribute("aria-expanded", "true");
  await expect(panel).toBeVisible();
  // Not a dialog, not fixed: it sits in the page flow and is at most half the viewport.
  expect(await panel.evaluate((el) => getComputedStyle(el).position)).toBe("static");
  expect(await panel.evaluate((el) => el.closest("dialog"))).toBeNull();
  const viewportHeight = page.viewportSize()!.height;
  expect((await panel.boundingBox())!.height).toBeLessThanOrEqual(viewportHeight * 0.5 + 1);
  // More than ten types: a find field, focused on open.
  const find = panel.getByRole("searchbox", { name: "Find a type" });
  await expect(find).toBeFocused();
  const list = panel.getByRole("list", { name: "Feat type" });
  await expect(list.getByRole("link", { name: /^All types/ })).toHaveAttribute("aria-current", "true");
  // Several types add up, and the panel says so, to a screen reader too (#919).
  const hint = panel.getByText("Choose more than one to list entries of any of them.", { exact: true });
  await expect(hint).toBeVisible();
  await expect(list).toHaveAttribute("aria-describedby", (await hint.getAttribute("id"))!);

  await find.fill("comb");
  await expect(panel.getByRole("status")).toHaveText(/^\d+ types?$/);
  const combat = list.getByRole("checkbox", { name: `Type Combat, ${count(featsInCombat)} feats`, exact: true });
  await expect(combat).toBeVisible();
  await expect(list.getByRole("checkbox", { name: /^Type Achievement/ })).toHaveCount(0);
  await find.fill("zzzz");
  await expect(panel.getByRole("status")).toHaveText('No types match "zzzz".');
  await panel.getByRole("button", { name: "Clear" }).click();
  await find.fill("comb");

  const before = page.url();
  await combat.click();
  await expect.poll(() => new URL(page.url()).hash).toBe("#/browse/kind/feat?facet=feat_type:Combat");
  expect(page.url()).not.toBe(before);
  // Filtered in place: still the Feats page, A to Z, with the count of the part and the whole.
  await expect(main.getByRole("heading", { level: 1, name: "Feats" })).toBeVisible();
  const line = main.locator(".list-count");
  await expect(line).toHaveText(`${count(featsInCombat)} of ${count(featCount)} feats · Show all`);
  await expect(typeButton(page)).toHaveText("Type: Combat");
  await expect(typeButton(page)).toBeEnabled();
  // The selected value appears once, in the button.
  await expect(main.locator(".list-count").getByText("Combat")).toHaveCount(0);
  // The panel stays open for a second type, and the focus stays on the row.
  await expect(panel).toBeVisible();
  await expect(combat).toBeChecked();
  await expect(combat).toBeFocused();
  await expect(main.locator(".letter-group .entry-list a").first()).toBeVisible();
  const heads = await main.locator(".letter-head").allInnerTexts();
  const total = heads.reduce((sum, head) => sum + num(head.match(/([\d,]+) feats?/)?.[1]), 0);
  expect(total).toBe(featsInCombat);

  // A letter keeps the filter, and the filtered state is a history entry.
  await main.getByRole("link", { name: "Jump to C" }).click();
  await expect.poll(() => new URL(page.url()).hash).toBe("#/browse/kind/feat?facet=feat_type:Combat&l=C");
  await page.goBack();
  await expect.poll(() => new URL(page.url()).hash).toBe("#/browse/kind/feat?facet=feat_type:Combat");
  await page.goBack();
  await expect.poll(() => new URL(page.url()).hash).toBe("#/browse/kind/feat");
  await expect(typeButton(page)).toHaveText("Type: All types");
  await expect(main.locator(".list-count")).toHaveText(`${count(featCount)} feats`);
  await page.goForward();
  await expect(typeButton(page)).toHaveText("Type: Combat");

  // Show all in the count line clears the filter.
  await main.getByRole("link", { name: "Show all feats" }).click();
  await expect.poll(() => new URL(page.url()).hash).toBe("#/browse/kind/feat");
  await expect(main.locator(".list-count")).toHaveText(`${count(featCount)} feats`);
});

// phynics/cast-iron-data#169: feat types are a closed list. A feat that print gives no type is
// General in the Type menu, and a book abbreviation, a title qualifier or a race is no type.
test("The feat type menu lists General for every untyped feat and no book abbreviation, qualifier or race", async ({ page }) => {
  await installLibrary(page);
  await page.goto("#/browse/kind/feat");
  const main = page.locator("main");
  const button = typeButton(page);
  await expect(button).toBeEnabled();
  await button.click();
  const panel = page.locator(`#${await button.getAttribute("aria-controls")}`);
  const list = panel.getByRole("list", { name: "Feat type" });
  const general = list.getByRole("checkbox", { name: /^Type General, [\d,]+ feats$/ });
  await expect(general).toHaveCount(1);
  const generalRow = list.getByRole("listitem").filter({ hasText: /^General/ });
  const generalCount = num((await generalRow.innerText()).match(/([\d,]+)\s*$/)?.[1]);
  expect(generalCount).toBeGreaterThan(1000);
  for (const name of [/^Type BoA\b/, /^Type UW\b/, /^Type UM\b/, /^Type MC\b/, /^Type Dhampir\b/, /^Type Taldor Variant\b/]) {
    await expect(list.getByRole("checkbox", { name })).toHaveCount(0);
  }

  await general.click();
  await expect.poll(() => new URL(page.url()).hash).toBe("#/browse/kind/feat?facet=feat_type:General");
  await expect(typeButton(page)).toHaveText("Type: General");
  await expect(main.locator(".list-count")).toHaveText(new RegExp(`^${count(generalCount)} of ${count(featCount)} feats`));
  await expect(main.getByRole("link", { name: "Acrobatic", exact: true })).toBeVisible();
});

test("Escape closes the feat type menu and returns focus to its button without changing the route", async ({ page }) => {
  await installLibrary(page);
  await page.goto("#/browse/kind/feat");
  const button = typeButton(page);
  await expect(button).toBeEnabled();
  await button.click();
  const panel = page.locator(`#${await button.getAttribute("aria-controls")}`);
  await expect(panel.getByRole("searchbox")).toBeFocused();
  await page.keyboard.press("Escape");
  await expect(panel).toBeHidden();
  await expect(button).toHaveAttribute("aria-expanded", "false");
  await expect(button).toBeFocused();
  expect(new URL(page.url()).hash).toBe("#/browse/kind/feat");
  // `All types` while it is current closes the panel too.
  await typeButton(page).click();
  await page.locator(".choice-row[aria-current='true']").click();
  await expect(panel).toBeHidden();
  await expect(typeButton(page)).toBeFocused();
});

test("A shared feat type link with another case still reads as that type, and an absent type shows an empty state", async ({ page }) => {
  await installLibrary(page);
  await page.goto("#/browse/kind/feat?facet=feat_type:COMBAT");
  const main = page.locator("main");
  await expect(typeButton(page)).toHaveText("Type: Combat");
  await expect(main.locator(".list-count")).toHaveText(new RegExp(`^${count(featsInCombat)} of ${count(featCount)} feats`));
  await page.goto("#/browse/kind/feat?facet=feat_type:Nonesuch");
  await expect(main.locator(".list-count")).toHaveText(`0 of ${count(featCount)} feats`);
  // The choice stays in the menu, so the reader can take it back there.
  await expect(typeButton(page)).toHaveText("Type: Nonesuch");
  await expect(main.getByText("No Nonesuch feats in your active books.")).toBeVisible();
  // The way out is offered once: the count line has no `Show all` of its own.
  await expect(main.getByRole("link", { name: /^Show all/ })).toHaveCount(1);
  // The way out is the page where the active set changes, not the read-only Books list.
  await expect(main.getByRole("link", { name: "Manage books", exact: true })).toHaveAttribute("href", "#/books/manage");
  await expect(main.getByRole("link", { name: "Choose books" })).toHaveCount(0);
  await main.locator("p.empty-actions").getByRole("link", { name: "Show all feats" }).click();
  await expect.poll(() => new URL(page.url()).hash).toBe("#/browse/kind/feat");
});

// ---- Feats: several types, a name and the prerequisites of a row (#919) ----

const activeFeats: any[] = [...corpus.entries.values()].filter((entry: any) => activeIds.has(entry.id) && entry.kind === "feat");
const ofType = (...types: string[]) => activeFeats.filter((entry) => types.some((type) => (entry.fields?.feat_types ?? []).includes(type)));
const hashOf = (page: Page) => new URL(page.url()).hash;
const nameField = (page: Page) => page.getByRole("searchbox", { name: "Filter this list by name" });
/** Every row of a list that has at most one page: the hrefs of its entry links, folds included. */
const rowIds = (page: Page) =>
  page.locator('main .entry-list a[href^="#/entry/"]').evaluateAll((links) => links.map((link) => (link as HTMLAnchorElement).hash.slice("#/entry/".length)).sort());

test("The feat type menu takes several types and lists the feats of any of them, and Back walks the choices", async ({ page }) => {
  await installLibrary(page);
  const [either, both] = [ofType("Teamwork", "Style"), ofType("Combat", "Teamwork")];
  expect(both.length).toBeLessThan(ofType("Combat").length + ofType("Teamwork").length);
  await page.goto("#/browse/kind/feat");
  const main = page.locator("main");
  await expect(typeButton(page)).toBeEnabled();
  await typeButton(page).click();
  const list = main.getByRole("list", { name: "Feat type" });
  await list.getByRole("checkbox", { name: /^Type Combat, / }).check();
  await expect(typeButton(page)).toHaveText("Type: Combat");
  await list.getByRole("checkbox", { name: /^Type Teamwork, / }).check();
  await expect.poll(() => hashOf(page)).toBe("#/browse/kind/feat?facet=feat_type:Combat&facet=feat_type:Teamwork");
  await expect(typeButton(page)).toHaveText("Type: 2 chosen");
  // A feat of both types counts once.
  await expect(main.locator(".list-count")).toHaveText(`${count(both.length)} of ${count(featCount)} feats · Show all`);
  // The count of a type does not fall because another type is chosen: a tick adds feats.
  await expect(list.getByRole("checkbox", { name: `Type Style, ${count(ofType("Style").length)} feats`, exact: true })).toBeVisible();

  await page.goBack();
  await expect.poll(() => hashOf(page)).toBe("#/browse/kind/feat?facet=feat_type:Combat");
  await expect(typeButton(page)).toHaveText("Type: Combat");
  await expect(list.getByRole("checkbox", { name: /^Type Teamwork, / })).not.toBeChecked();
  await expect(main.locator(".list-count")).toHaveText(`${count(featsInCombat)} of ${count(featCount)} feats · Show all`);
  await page.goForward();
  await expect(typeButton(page)).toHaveText("Type: 2 chosen");

  // A shared link opens the same list, and an entry and Back return to it.
  await page.goto("#/browse/kind/feat?facet=feat_type:Style&facet=feat_type:Teamwork");
  await expect(main.locator(".list-count")).toHaveText(`${count(either.length)} of ${count(featCount)} feats · Show all`);
  const first = main.locator(".entry-list > li > a").first();
  await first.click();
  await expect.poll(() => hashOf(page)).toContain("#/entry/");
  await page.goBack();
  await expect(typeButton(page)).toHaveText("Type: 2 chosen");
  await expect(main.locator(".list-count")).toHaveText(`${count(either.length)} of ${count(featCount)} feats · Show all`);
  // The header search takes both types as its scope.
  await openQuickSearch(page);
  await expect(quickField(page)).toHaveAttribute("placeholder", /^Search Style or Teamwork feats$/);
  await closeQuickSearch(page);
});

test("A letter leaves the focus on the name field when the reader is in it before the jump ends", async ({ page }) => {
  await installLibrary(page);
  await page.goto("#/browse/kind/feat");
  const nav = page.locator("main").getByRole("navigation", { name: "Jump to letter" });
  await expect(nav).toBeVisible();
  const jump = (letter: string, field: string | null) => nav.getByRole("link", { name: `Jump to ${letter}` }).evaluate(async (link, field) => {
    const frame = () => new Promise((done) => requestAnimationFrame(done));
    // The first change of the page is the list with the letter open.
    const drawn = new Promise<void>((done) => {
      const seen = new MutationObserver(() => {
        seen.disconnect();
        if (field) document.getElementById(field)!.focus();
        done();
      });
      seen.observe(document.getElementById("main")!, { childList: true, subtree: true });
    });
    (link as HTMLElement).click();
    await drawn;
    for (let frames = 0; frames < 6; frames += 1) await frame();
    return document.activeElement?.id;
  }, field);
  expect(await jump("D", null)).toMatch(/-heading$/);
  expect(await jump("E", "list-filter")).toBe("list-filter");
});

test("The name field narrows the feat list with the type, keeps one history entry, and the letters follow", async ({ page }) => {
  await installLibrary(page);
  const has = (entry: any, text: string) => entry.title.toLowerCase().includes(text);
  const named = activeFeats.filter((entry) => has(entry, "weapon"));
  const inCombat = ofType("Combat").filter((entry) => has(entry, "weapon"));
  expect(inCombat.length).toBeGreaterThan(0);
  expect(inCombat.length).toBeLessThan(named.length);
  await page.goto("#/browse/kind/feat?l=C");
  const main = page.locator("main");
  await expect(main.locator(".letter-group .entry-list a").first()).toBeVisible();
  const entries = await page.evaluate(() => history.length);
  const field = nameField(page);
  await field.click();
  await page.keyboard.type("weapon");
  await expect.poll(() => hashOf(page)).toBe("#/browse/kind/feat?name=weapon");
  await expect(main.locator(".list-count")).toHaveText(`${count(named.length)} of ${count(featCount)} feats · Show all`);
  await expect(field).toBeFocused();
  // Typing replaced the entry: no key added one.
  expect(await page.evaluate(() => history.length)).toBe(entries);
  // At most 200 rows need no letter bar, and the rows are exactly the feats of that name.
  expect(named.length).toBeLessThanOrEqual(200);
  await expect(main.getByRole("navigation", { name: "Jump to letter" })).toHaveCount(0);
  expect(await rowIds(page)).toEqual(named.map((entry) => entry.id).sort());

  // The type narrows the same rows, and its counts follow the name.
  await typeButton(page).click();
  const combat = main.getByRole("checkbox", { name: `Type Combat, ${count(inCombat.length)} feats`, exact: true });
  await combat.check();
  await expect.poll(() => hashOf(page)).toBe("#/browse/kind/feat?facet=feat_type:Combat&name=weapon");
  await expect(main.locator(".list-count")).toHaveText(`${count(inCombat.length)} of ${count(featCount)} feats · Show all`);
  await expect.poll(() => rowIds(page)).toEqual(inCombat.map((entry) => entry.id).sort());

  // One letter keeps the bar, and a letter keeps the name and the type.
  await field.fill("e");
  const nav = main.getByRole("navigation", { name: "Jump to letter" });
  await nav.getByRole("link", { name: "Jump to D" }).click();
  await expect.poll(() => hashOf(page)).toBe("#/browse/kind/feat?facet=feat_type:Combat&name=e&l=D");
  await expect(field).toHaveValue("e");
  await expect(typeButton(page)).toHaveText("Type: Combat");

  // No row left: the line names the type and the text, and the way out clears both.
  await field.fill("zzzz");
  await expect(main.locator(".list-count")).toHaveText(`0 of ${count(featCount)} feats`);
  await expect(main.getByText('No Combat feats match "zzzz".', { exact: true })).toBeVisible();
  await main.getByRole("link", { name: "Show all feats" }).click();
  await expect.poll(() => hashOf(page)).toBe("#/browse/kind/feat");
  await expect(field).toHaveValue("");
  await expect(typeButton(page)).toHaveText("Type: All types");
  await expect(main.locator(".list-count")).toHaveText(`${count(featCount)} feats`);
});

test("The name and type filters narrow a book's own feat list", async ({ page }) => {
  await installLibrary(page);
  const feats = corpus.catalog.entries.filter((stub: any) => stub.kind === "feat");
  const source = feats.find((stub: any) => stub.title === "Weapon Focus")!.source;
  const held = feats.filter((stub: any) => isMember(stub, source)).map((stub: any) => corpus.entries.get(stub.id)!);
  const want = held.filter((entry: any) => entry.title.toLowerCase().includes("weapon") && (entry.fields?.feat_types ?? []).includes("Combat"));
  await page.goto(`#/browse/kind/feat?facet=feat_type:Combat&source=${encodeURIComponent(source)}&name=weapon`);
  await expect(nameField(page)).toHaveValue("weapon");
  await expect(page.locator("main .list-count")).toHaveText(new RegExp(`^${count(want.length)} of ${count(held.length)} feats`));
  await expect.poll(() => rowIds(page)).toEqual(want.map((entry: any) => entry.id).sort());
});

test("A feat row shows its prerequisites on one line that is cut, and reads them once", async ({ page }) => {
  await installLibrary(page);
  await page.setViewportSize({ width: 390, height: 844 });
  const longest = ofType("Combat")
    .filter((entry) => !/[[*]/.test(entry.fields.prerequisites ?? ""))
    .sort((a, b) => (b.fields.prerequisites ?? "").length - (a.fields.prerequisites ?? "").length)[0];
  expect(longest.fields.prerequisites.length).toBeGreaterThan(120);
  await page.goto(`#/browse/kind/feat?name=${encodeURIComponent(longest.title.toLowerCase())}`);
  const row = page.locator("main .entry-list > li").filter({ has: page.locator(`a[href="#/entry/${longest.id}"]`) });
  const line = row.locator(".row-prereq");
  await expect(line).toHaveCount(1);
  // The whole text is in the row, once, behind a word that a sighted reader does not need.
  await expect(line).toHaveText(`Prerequisites: ${longest.fields.prerequisites}`);
  expect((await row.innerText()).split(longest.fields.prerequisites).length - 1).toBe(1);
  await expect(row.locator("a")).toHaveAccessibleName(new RegExp(`^${longest.title.replace(/[.*+?^${}()|[\]\\]/g, "\\$&")}`));
  await expect(row.locator("a")).not.toHaveAccessibleName(/Prerequisites/);
  const shape = await line.evaluate((el) => ({
    lines: el.getBoundingClientRect().height / parseFloat(getComputedStyle(el).lineHeight),
    cut: el.scrollWidth > el.clientWidth,
    ellipsis: getComputedStyle(el).textOverflow,
    overflow: document.documentElement.scrollWidth - innerWidth,
  }));
  expect(shape.lines).toBeLessThan(1.5);
  expect(shape).toMatchObject({ cut: true, ellipsis: "ellipsis", overflow: 0 });
  // The line is part of the row's target (#917).
  const box = (await line.boundingBox())!;
  await page.mouse.click(box.x + box.width / 2, box.y + box.height / 2);
  await expect.poll(() => hashOf(page)).toBe(`#/entry/${longest.id}`);

  // A feat with no prerequisites has no line and no empty space for one.
  const none = activeFeats.find((entry) => !entry.fields.prerequisites && entry.title.length > 12)!;
  await page.goto(`#/browse/kind/feat?name=${encodeURIComponent(none.title.toLowerCase())}`);
  const plain = page.locator("main .entry-list > li").filter({ has: page.locator(`a[href="#/entry/${none.id}"]`) });
  await expect(plain).toHaveCount(1);
  await expect(plain.locator(".row-prereq")).toHaveCount(0);
});

test("Feat chains is a plain accent link in the filter row, not a card", async ({ page }) => {
  await installLibrary(page);
  await page.goto("#/browse/kind/feat");
  const link = page.locator("main .filter-row").getByRole("link", { name: "Feat chains" });
  await expect(link).toBeVisible();
  const style = await link.evaluate((el) => {
    const s = getComputedStyle(el);
    return { border: s.borderTopWidth, weight: s.fontWeight, color: s.color, accent: getComputedStyle(document.documentElement).getPropertyValue("--accent").trim(), svg: !!el.querySelector("svg[aria-hidden='true']") };
  });
  expect(style.border).toBe("0px");
  expect(Number(style.weight)).toBeGreaterThanOrEqual(600);
  expect(style.svg).toBe(true);
  expect(Math.round((await link.boundingBox())!.height)).toBeGreaterThanOrEqual(44);
  // The row is on the same line as the menu, so the link adds no height.
  const menu = (await typeButton(page).boundingBox())!;
  const box = (await link.boundingBox())!;
  expect(Math.abs(box.y + box.height / 2 - (menu.y + menu.height / 2))).toBeLessThan(8);
  await link.click();
  await expect.poll(() => new URL(page.url()).hash).toBe("#/feats/chains");
  await expect(page.getByRole("heading", { name: "Feat chains", level: 1 })).toBeVisible();
});

test("Feats that lead to more than five feats carry a chain marker, and it stays quiet", async ({ page }) => {
  await installLibrary(page);
  const leads = featLeadsTo(5, activeIds);
  const powerAttack = corpusEntry("feat", "Power Attack");
  const dodge = corpusEntry("feat", "Dodge");
  const featSection = listLetters(activeStubs.filter((stub: any) => stub.kind === "feat"));
  for (const feat of [powerAttack, dodge]) {
    const n = leads.get(feat.id);
    expect(n, `${feat.title} should lead to more than five feats`).toBeGreaterThan(5);
    await page.goto(`#/browse/kind/feat?l=${featSection.get(feat.id)}`);
    const row = page.locator(`.letter-group a[href="#/entry/${feat.id}"]`).first();
    await expect(row.locator("svg.chain-mark")).toHaveCount(1);
    expect(await row.locator("svg.chain-mark").getAttribute("aria-hidden")).toBe("true");
    await expect(row).toHaveAccessibleName(new RegExp(`^${feat.title} ?, leads to ${count(n!)} feats$`));
  }
  // A feat that leads nowhere has none, and its name is its title.
  const plain = corpusEntry("feat", "Aberrant Tumor");
  await page.goto("#/browse/kind/feat?l=A");
  await expect(page.locator(`.letter-group a[href="#/entry/${plain.id}"]`).first()).toHaveAccessibleName(plain.title);

  // Measure: across every letter group the markers match the relations, and they are few.
  const letters = await page.getByRole("navigation", { name: "Jump to letter" }).getByRole("link").evaluateAll((links) => links.map((link) => (link.textContent ?? "").trim()));
  let marked = 0;
  // A modifier title (`Greater Weapon Focus`) sits under the letter of its base (#678).
  const sectionOf = listLetters(activeStubs.filter((stub: any) => stub.kind === "feat"));
  for (const letter of letters) {
    await page.goto(`#/browse/kind/feat?l=${encodeURIComponent(letter)}`);
    const expected = [...leads.keys()].filter((id) => sectionOf.get(id) === letter).length;
    await expect(page.locator(".letter-group .chain-mark")).toHaveCount(expected);
    marked += expected;
  }
  console.log(`chain markers: ${marked} of ${featCount} feats (${((marked / featCount) * 100).toFixed(1)} %)`);
  expect(marked).toBe(leads.size);
  expect(marked / featCount).toBeLessThan(0.05);
});

test("A modifier title sits after its base under the base's letter, and the letter bar counts it there (#678)", async ({ page }) => {
  await installLibrary(page);
  const base = corpusEntry("feat", "Weapon Focus");
  const mythic = corpusEntry("feat", "Weapon Focus, Mythic");
  const greater = corpusEntry("feat", "Greater Weapon Focus");
  const row = (id: string) => `#/entry/${id}`;

  // Under W: the base, its mythic version, then Greater Weapon Focus, each with its printed title.
  await page.goto("#/browse/kind/feat?l=W");
  const group = page.locator(`#${letterId("W")}`);
  await expect(group.locator(`a[href="${row(greater.id)}"]`)).toHaveCount(1);
  const rows: string[][] = await group
    .locator(".entry-list > li")
    .evaluateAll((items) => items.map((item) => [...item.querySelectorAll("a")].map((a) => a.getAttribute("href") ?? "")));
  const at = rows.findIndex((hrefs) => hrefs.includes(row(base.id)));
  expect(at).toBeGreaterThanOrEqual(0);
  expect(rows.slice(at, at + 3).map((hrefs) => hrefs[0])).toEqual([row(base.id), row(mythic.id), row(greater.id)]);
  await expect(group.locator(`a[href="${row(greater.id)}"]`)).toHaveText(/^Greater Weapon Focus/);

  // Not under G: the row is no longer in its own letter's group.
  await page.goto("#/browse/kind/feat?l=G");
  await expect(page.locator(`#${letterId("G")} .entry-list`)).toBeVisible();
  await expect(page.locator(`a[href="${row(greater.id)}"]`)).toHaveCount(0);

  // The letter bar and the group headings count the rows where the list puts them.
  const feats = activeStubs.filter((stub: any) => stub.kind === "feat");
  const sectionOf = listLetters(feats);
  expect(sectionOf.get(greater.id)).toBe("W");
  const sizes = new Map<string, number>();
  for (const letter of sectionOf.values()) sizes.set(letter, (sizes.get(letter) ?? 0) + 1);
  const letters = await page
    .getByRole("navigation", { name: "Jump to letter" })
    .getByRole("link")
    .evaluateAll((links) => links.map((link) => (link.textContent ?? "").trim()));
  expect(letters).toEqual([...sizes.keys()].sort((a, b) => Number(a === "#") - Number(b === "#") || a.localeCompare(b)));
  for (const letter of letters.filter((l) => l !== "G")) {
    const n = sizes.get(letter)!;
    await expect(page.locator(`#${letterId(letter)} .letter-head-link`)).toHaveAccessibleName(
      `${letter}, ${count(n)} ${n === 1 ? "feat" : "feats"}`,
    );
  }
});

// ---- The other kinds: items, traits, archetypes, spells and classes (#193 PR 3, #195) ----

const itemCount = corpus.catalog.entries.filter((stub) => stub.kind === "item").length;
const itemsIn = (category: string) => [...corpus.entries.values()].filter((entry) => entry.kind === "item" && entry.fields?.category === category).length;
const traitsIn = (category: string) => [...corpus.entries.values()].filter((entry) => entry.kind === "trait" && entry.fields?.category === category).length;
const categoryButton = (page: Page) => page.getByRole("button", { name: /^Category: / });

test("The item category menu finds one of many categories, filters in place, and Back and Escape behave", async ({ page }) => {
  await installLibrary(page);
  await page.goto("#/browse/kind/item");
  const main = page.locator("main");
  const rods = itemsIn("Rods");
  expect(rods).toBeGreaterThan(0);
  expect(itemCount).toBeGreaterThan(5000);

  // No pill wall, no "N more", no card; one menu.
  const button = categoryButton(page);
  await expect(button).toHaveText("Category: All categories");
  await expect(button).toBeEnabled();
  await expect(main.locator(".lens-chip, .lens-chips, .lens-more, .lens-page, .lens-pages")).toHaveCount(0);
  await expect(main.getByText(/By category|\d+ more/)).toHaveCount(0);
  await expect(main.locator(".list-count")).toHaveText(`${count(itemCount)} items`);
  await expect(main.getByRole("navigation", { name: "Jump to letter" })).toBeVisible();

  // Many categories: a find field, focused on open.
  await button.click();
  const panel = page.locator(`#${await button.getAttribute("aria-controls")}`);
  const find = panel.getByRole("searchbox", { name: "Find a category" });
  await expect(find).toBeFocused();
  expect(await panel.evaluate((el) => getComputedStyle(el).position)).toBe("static");
  const list = panel.getByRole("list", { name: "Item category" });
  expect(await list.getByRole("checkbox").count()).toBeGreaterThan(40);
  await find.fill("zzzz");
  await expect(panel.getByRole("status")).toHaveText('No categories match "zzzz".');
  await panel.getByRole("button", { name: "Clear" }).click();
  await find.fill("rods");
  await expect(panel.getByRole("status")).toHaveText("1 category");

  // Escape closes the panel, keeps the route, and returns focus to the button.
  await page.keyboard.press("Escape");
  await expect(panel).toBeHidden();
  await expect(button).toBeFocused();
  expect(new URL(page.url()).hash).toBe("#/browse/kind/item");
  await button.click();
  await panel.getByRole("searchbox").fill("rods");
  const choice = list.getByRole("checkbox", { name: `Category Rods, ${count(rods)} items`, exact: true });
  await choice.check();

  await expect.poll(() => new URL(page.url()).hash).toBe("#/browse/kind/item?facet=item_category:Rods");
  await expect(main.getByRole("heading", { level: 1, name: "Items" })).toBeVisible();
  const line = main.locator(".list-count");
  await expect(line).toHaveText(`${count(rods)} of ${count(itemCount)} items · Show all`);
  await expect(line).not.toContainText("Rods");
  await expect(categoryButton(page)).toHaveText("Category: Rods");
  // The panel stays open for a second category, and the focus stays on the row.
  await expect(panel).toBeVisible();
  await expect(choice).toBeFocused();
  await expect(main.locator(".letter-group .entry-list a").first()).toBeVisible();
  const heads = await main.locator(".letter-head").allInnerTexts();
  expect(heads.reduce((sum, head) => sum + num(head.match(/([\d,]+) items?/)?.[1]), 0)).toBe(rods);

  // Back returns to all items, Forward to the category, and Show all clears it.
  await page.goBack();
  await expect.poll(() => new URL(page.url()).hash).toBe("#/browse/kind/item");
  await expect(categoryButton(page)).toHaveText("Category: All categories");
  await expect(line).toHaveText(`${count(itemCount)} items`);
  await page.goForward();
  await expect(categoryButton(page)).toHaveText("Category: Rods");
  await main.getByRole("link", { name: "Show all items" }).click();
  await expect.poll(() => new URL(page.url()).hash).toBe("#/browse/kind/item");

  // The header search keeps the category, without saying "items" twice.
  await page.goto("#/browse/kind/item?facet=item_category:Rods");
  await page.locator("header.app-header").getByRole("button", { name: "Search", exact: true }).click();
  await expect(page.getByRole("button", { name: "Remove scope: Rods", exact: true })).toBeVisible();
});

test("An item category that no active book holds shows the empty state with the way out", async ({ page }) => {
  await installLibrary(page);
  await page.goto("#/browse/kind/item?facet=item_category:Nonesuch");
  const main = page.locator("main");
  await expect(main.locator(".list-count")).toHaveText(`0 of ${count(itemCount)} items`);
  await expect(categoryButton(page)).toHaveText("Category: Nonesuch");
  await expect(main.getByText("No Nonesuch in your active books.")).toBeVisible();
  // The way out is the page where the active set changes, not the read-only Books list.
  await expect(main.getByRole("link", { name: "Manage books", exact: true })).toHaveAttribute("href", "#/books/manage");
  await expect(main.getByRole("link", { name: "Choose books" })).toHaveCount(0);
  await main.locator("p.empty-actions").getByRole("link", { name: "Show all items" }).click();
  await expect.poll(() => new URL(page.url()).hash).toBe("#/browse/kind/item");
});

test("Items filter by price and can be listed by price, and the items without one are counted", async ({ page }) => {
  await installLibrary(page);
  const items = activeOf("item");
  const priced = items.filter((entry) => typeof entry.price_cp === "number");
  const unpriced = items.length - priced.length;
  // A limit belongs to the band that ends on it.
  const cheap = priced.filter((entry) => entry.price_cp <= 100);
  expect(cheap.length).toBeGreaterThan(0);
  expect(priced.some((entry) => entry.price_cp === 100)).toBe(true);
  expect(unpriced).toBeGreaterThan(0);

  await page.goto("#/browse/kind/item");
  const main = page.locator("main");
  const line = main.locator(".list-count");
  const price = main.getByRole("button", { name: /^Price: / });
  await price.click();
  const panel = page.locator(`#${await price.getAttribute("aria-controls")}`);
  await panel.getByRole("checkbox", { name: `Price Up to 1 gp, ${count(cheap.length)} items`, exact: true }).check();
  await expect.poll(() => new URL(page.url()).hash).toBe("#/browse/kind/item?facet=price_band:0-1");
  await expect(line).toHaveText(`${count(cheap.length)} of ${count(items.length)} items · Show all`);
  await expect(main.locator(".list-note")).toHaveText(`${count(unpriced)} items are not listed: the library has no single price for them.`);

  // The header search takes the price as its scope.
  await page.locator("header.app-header").getByRole("button", { name: "Search", exact: true }).click();
  await expect(quickField(page)).toHaveAttribute("placeholder", "Search items priced up to 1 gp");
  await closeQuickSearch(page);

  // By price: rows under their band, cheapest first, each with its price.
  const sort = main.getByRole("combobox", { name: "Sort", exact: true });
  await sort.selectOption({ label: "Lowest price" });
  await expect.poll(() => new URL(page.url()).hash).toContain("sort=price");
  await expect(main.locator(".letter-head").first()).toHaveText(/^Up to 1 gp /);
  const lowest = Math.min(...cheap.map((entry) => entry.price_cp as number));
  const coins = (copper: number) =>
    [[Math.floor(copper / 100), "gp"], [Math.floor((copper % 100) / 10), "sp"], [copper % 10, "cp"]]
      .filter(([n]) => n)
      .map(([n, coin]) => `${count(n as number)} ${coin}`)
      .join(", ") || "0 gp";
  await expect(main.locator(".entry-list > li").first()).toContainText(coins(lowest));

  // The whole list by price: the items without one are last in both directions.
  for (const [label, slug, first] of [["Lowest price", "price", "Up to 1 gp "], ["Highest price", "price-desc", "Over 100,000 gp "]]) {
    await page.goto(`#/browse/kind/item?sort=${slug}`);
    await expect(sort.locator("option:checked")).toHaveText(label);
    await expect(main.locator(".letter-head").first()).toHaveText(new RegExp(`^${first}`));
    await expect(main.locator(".letter-head").last()).toHaveText(new RegExp(`^No single price ${count(unpriced)} items`));
    await expect(main.getByRole("navigation", { name: "Jump to price" })).toBeVisible();
    const heads = await main.locator(".letter-head").allInnerTexts();
    expect(heads.reduce((sum, head) => sum + num(head.match(/([\d,]+) items?/)?.[1]), 0)).toBe(items.length);
  }
  await page.goto("#/browse/kind/item?sort=price&l=none");
  await expect(main.locator(".letter-group .entry-list a").first()).toBeVisible();

  // The search filter panel offers the price for items, and never the exact amount.
  await page.goto("#/search?q=ring&kind=item");
  const filters = page.locator(".filters");
  await expect(filters.getByRole("button", { name: "Price: All prices", exact: true })).toBeVisible();
  await expect(filters.getByText(/price_cp/)).toHaveCount(0);
});

test("Traits, archetypes and spells each have one filter menu in the filter row and no pill wall", async ({ page }) => {
  await installLibrary(page);
  const main = page.locator("main");
  const combat = traitsIn("Combat");
  const traitCount = corpus.catalog.entries.filter((stub) => stub.kind === "trait").length;
  expect(combat).toBeGreaterThan(0);

  await page.goto("#/browse/kind/trait");
  await expect(categoryButton(page)).toHaveText("Category: All categories");
  await expect(main.locator(".lens-chip, .lens-more, .lens-page, .lens-pages")).toHaveCount(0);
  await categoryButton(page).click();
  const traitPanel = page.locator(`#${await categoryButton(page).getAttribute("aria-controls")}`);
  await traitPanel.getByRole("list", { name: "Trait category" }).getByRole("link", { name: `Combat, ${count(combat)}` }).click();
  await expect.poll(() => new URL(page.url()).hash).toBe("#/browse/kind/trait?facet=trait_category:Combat");
  await expect(main.locator(".list-count")).toHaveText(`${count(combat)} of ${count(traitCount)} traits · Show all`);
  await expect(categoryButton(page)).toHaveText("Category: Combat");

  await page.goto("#/browse/kind/archetype");
  const classButton = main.getByRole("button", { name: /^Class: / });
  await expect(classButton).toHaveText("Class: All classes");
  await expect(main.locator(".lens-chip, .lens-more, .lens-page, .lens-pages")).toHaveCount(0);
  await classButton.click();
  const archetypePanel = page.locator(`#${await classButton.getAttribute("aria-controls")}`);
  await expect(archetypePanel.getByRole("searchbox", { name: "Find a class" })).toBeFocused();
  await archetypePanel.getByRole("searchbox").fill("wizard");
  await archetypePanel.getByRole("list", { name: "Archetype class" }).getByRole("link", { name: /^Wizard, / }).click();
  await expect.poll(() => new URL(page.url()).hash).toMatch(/^#\/browse\/kind\/archetype\?facet=archetype_class:wizard/i);
  await expect(main.locator(".list-count")).toHaveText(/^[\d,]+ of [\d,]+ archetypes · Show all$/);
  await expect(main.getByRole("button", { name: "Class: Wizard" })).toBeVisible();

  // Spells: the school menu, and the spell lists as a plain link beside it, not a card.
  await page.goto("#/browse/kind/spell");
  const school = main.getByRole("button", { name: /^School: / });
  await expect(school).toHaveText("School: All schools");
  await expect(main.locator(".lens-chip, .lens-more, .lens-page, .lens-pages")).toHaveCount(0);
  const lists = main.locator(".filter-row").getByRole("link", { name: "Spell lists" });
  await expect(lists).toBeVisible();
  await school.click();
  const schoolPanel = page.locator(`#${await school.getAttribute("aria-controls")}`);
  await schoolPanel.getByRole("list", { name: "Spell school" }).getByRole("link", { name: /^Evocation, / }).click();
  await expect.poll(() => new URL(page.url()).hash).toBe("#/browse/kind/spell?facet=school:evocation");
  await expect(main.getByRole("button", { name: "School: Evocation" })).toBeFocused();
  await expect(main.locator(".list-count")).toHaveText(/^[\d,]+ of [\d,]+ spells · Show all$/);
  await main.locator(".filter-row").getByRole("link", { name: "Spell lists" }).click();
  await expect.poll(() => new URL(page.url()).hash).toBe("#/spells");
});

test("Classes are listed under their data group headings, without pills or a menu", async ({ page }) => {
  await installLibrary(page);
  const classes = [...corpus.entries.values()].filter((entry) => entry.kind === "class");
  // Derive the groups from the built data, so a new class_type does not break the test.
  const types = new Set(
    classes
      .map((entry) => entry.fields?.class_type)
      .filter((type): type is string => Boolean(type)),
  );
  const ungrouped = classes.some((entry) => !entry.fields?.class_type);
  const groupCount = types.size + (ungrouped ? 1 : 0);

  await page.goto("#/browse/kind/class");
  const main = page.locator("main");
  await expect(main.locator(".list-count")).toHaveText(`${count(classes.length)} classes`);
  await expect(main.locator("section.letter-group")).toHaveCount(groupCount);
  await expect(main.locator(".lens-chip, .lens-more, .lens-page, .lens-pages, .filter-row, .filter-btn")).toHaveCount(0);
  await expect(main.getByText("Core, base, and NPC")).toHaveCount(0);
  await expect(main.getByRole("navigation", { name: "Jump to letter" })).toHaveCount(0);
  const heads = await main.locator("h2.letter-head").allInnerTexts();
  const labels = heads.map((head) => head.replace(/\s*[\d,]+$/, "").trim());
  expect(new Set(labels).size).toBe(labels.length);
  expect(labels.every((label) => label.length > 0)).toBe(true);
  const groupCounts = heads.map((head) => num(head.match(/([\d,]+)$/)?.[1]));
  expect(groupCounts.reduce((sum, value) => sum + value, 0)).toBe(classes.length);
  // Every class is under its heading, and a heading names its list.
  const seen: string[] = [];
  for (const [index] of labels.entries()) {
    const section = main.locator("section.letter-group").nth(index);
    await expect(section).toHaveAttribute("aria-labelledby", /.+/);
    const titles = (await section.locator(".entry-list a").allInnerTexts()).map((text) => text.trim());
    expect(titles).toHaveLength(groupCounts[index]);
    seen.push(...titles);
  }
  expect(seen.sort()).toEqual(classes.map((entry) => entry.title).sort());

  // A class opens, and Back returns to the grouped list.
  const first = main.locator("section.letter-group").first().locator(".entry-list a").first();
  const title = (await first.innerText()).trim();
  await first.click();
  await expect(page.getByRole("heading", { level: 1, name: title })).toBeVisible();
  await page.goBack();
  await expect.poll(() => new URL(page.url()).hash).toBe("#/browse/kind/class");
  await expect(main.locator("section.letter-group")).toHaveCount(groupCount);

  // An old link with a group in it shows the same grouped list, and the address drops the group.
  await page.goto("#/browse/kind/class?facet=class_type:core");
  await expect(main.locator("section.letter-group")).toHaveCount(groupCount);
  await expect.poll(() => new URL(page.url()).hash).toBe("#/browse/kind/class");
  await expect(main.locator(".list-count")).toHaveText(`${count(classes.length)} classes`);
});

// ---- Book-filtered kind lists (#158) --------------------------------------------------------

const stubById = new Map(corpus.catalog.entries.map((stub: any) => [stub.id, stub]));
/** True when the entry belongs to the book: the book is one of its `source_ids` (#394). */
const inBookOf = (id: string, source: string) => isMember(stubById.get(id)!, source);
const inBook = (source: string, kind: string) =>
  corpus.catalog.entries.filter((stub: any) => stub.kind === kind && isMember(stub, source)).length;
const inBookTotal = (source: string) =>
  corpus.catalog.entries.filter((stub: any) => isMember(stub, source)).length;
const bookPill = (page: Page, title: string) =>
  page.getByRole("button", { name: `Remove filter: ${title}`, exact: true });

test("A book-filtered kind list highlights the Books tab, names the book in a pill, and counts the book", async ({ page }) => {
  await installLibrary(page);
  const core = corpus.catalog.sources.find((source: any) => source.id === "core-rulebook")!;
  const spells = inBook(core.id, "spell");
  expect(spells).toBeGreaterThan(0);

  await page.goto(`#/browse/kind/spell?source=${core.id}`);
  const main = page.locator("main");
  await expect(main.getByRole("heading", { level: 1, name: "Spells" })).toBeVisible();
  await expect(bookPill(page, core.title)).toBeVisible();
  await expect(bookPill(page, core.title)).toHaveClass(/scope-pill/);
  // The line counts the book and never repeats its name.
  const line = main.locator(".list-count");
  await expect(line).toHaveText(`${count(spells)} spells`);
  await expect(line).not.toContainText(core.title);
  await expect(main.locator(".book-filter")).toHaveCount(1);
  // The list sits under its book (#571): one crumb, the book page.
  await expect(main.locator("nav.crumbs li")).toHaveText([core.title]);
  await expect(main.locator("nav.crumbs").getByRole("link", { name: core.title, exact: true })).toHaveAttribute(
    "href",
    `#/browse/book/${core.id}`,
  );

  // The tab is Books, because the library holds the book (#571), and the rows are the book's spells.
  await expect(page.locator('a.nav-link[aria-current="page"]')).toHaveText("Books");
  await expect(main.locator('.entry-list a[href^="#/entry/"]').first()).toBeVisible();
});

test("Removing the book pill keeps the letter and the facet, and moves focus to the first filter control", async ({ page }) => {
  await installLibrary(page);
  const core = corpus.catalog.sources.find((source: any) => source.id === "core-rulebook")!;
  const bookSpells = inBook(core.id, "spell");
  const evocation = [...corpus.entries.values()].filter(
    (entry: any) =>
      entry.kind === "spell" &&
      inBookOf(entry.id, core.id) &&
      // The index drops a bracketed qualifier, as the old `school:conjuration (calling)` links do.
      (entry.fields?.school ?? "").toLowerCase().split(/[[(]/)[0].trim() === "evocation",
  );
  expect(evocation.length).toBeGreaterThan(0);
  // The list opens on its first letter section. A modifier title sits under its base's letter
  // (#678), so the sections come from the filtered list, in A to Z order with `#` last.
  const sections = [...new Set(listLetters(evocation).values())].sort(
    (a, b) => Number(a === "#") - Number(b === "#") || a.localeCompare(b),
  );
  const letter = sections[0];
  const hash = `#/browse/kind/spell?source=${core.id}&facet=school:evocation&l=${encodeURIComponent(letter)}`;
  await page.goto(hash);

  const main = page.locator("main");
  await expect(main.locator(".list-count")).toHaveText(
    `${count(evocation.length)} of ${count(bookSpells)} spells · Show all`,
  );
  await bookPill(page, core.title).click();
  // Only the book filter goes: the letter and the facet stay.
  await expect.poll(() => new URL(page.url()).hash).toBe(
    `#/browse/kind/spell?facet=school:evocation&l=${encodeURIComponent(letter)}`,
  );
  await expect(bookPill(page, core.title)).toHaveCount(0);
  await expect(main.getByRole("button", { name: "School: Evocation" })).toBeFocused();
});

test("A book with none of a kind says so and offers the whole list", async ({ page }) => {
  await installLibrary(page);
  const empty = corpus.catalog.sources.find(
    (source: any) => inBookTotal(source.id) > 0 && inBook(source.id, "spell") === 0,
  )!;
  expect(empty, "a book with entries but no spells").toBeTruthy();
  await page.goto(`#/browse/kind/spell?source=${empty.id}`);
  const main = page.locator("main");
  await expect(main.getByRole("heading", { level: 1, name: "Spells" })).toBeVisible();
  await expect(bookPill(page, empty.title)).toBeVisible();
  await expect(main.locator(".list-count")).toHaveText("0 spells");
  await expect(main.getByText(`No spells in ${empty.title}.`)).toBeVisible();
  const browse = main.getByRole("link", { name: "Browse all spells" });
  await expect(browse).toHaveAttribute("href", "#/browse/kind/spell");
  await browse.click();
  await expect.poll(() => new URL(page.url()).hash).toBe("#/browse/kind/spell");
  await expect(main.locator(".book-filter")).toHaveCount(0);
  await expect(main.locator(".list-count")).toHaveText(
    `${count(corpus.catalog.entries.filter((stub: any) => stub.kind === "spell").length)} spells`,
  );
});

test("An unknown book shows the whole kind list with a notice, not a missing page", async ({ page }) => {
  await installLibrary(page);
  await page.goto("#/browse/kind/spell?source=no-such-book");
  const main = page.locator("main");
  await expect(main.getByRole("heading", { level: 1, name: "Spells" })).toBeVisible();
  await expect(main.getByText("That book isn't in your library, so this list shows all spells.")).toBeVisible();
  await expect(main.locator(".book-filter, .scope-pill")).toHaveCount(0);
  await expect(main.locator(".list-count")).toHaveText(
    `${count(corpus.catalog.entries.filter((stub: any) => stub.kind === "spell").length)} spells`,
  );
  await expect(page.getByRole("heading", { name: "Page not found" })).toHaveCount(0);
  await expect(page.locator('a.nav-link[aria-current="page"]')).toHaveText("Home");
});

test("The tab is the section that holds the page: an entry names a held book, Search and Not found have none (#571)", async ({ page }) => {
  await installLibrary(page);
  const tab = page.locator('a.nav-link[aria-current="page"]');
  const fireball = corpusEntry("spell", "Fireball");
  const core = corpus.catalog.sources.find((source: any) => source.id === "core-rulebook")!;

  await page.goto(`#/entry/${fireball.id}?book=${core.id}`);
  await expect(page.getByRole("heading", { level: 1, name: "Fireball", exact: true })).toBeVisible();
  await expect(tab).toHaveText("Books");

  // Without a book, or with one the library does not hold, the entry is Home's.
  await page.goto(`#/entry/${fireball.id}`);
  await expect(page.getByRole("heading", { level: 1, name: "Fireball", exact: true })).toBeVisible();
  await expect(tab).toHaveText("Home");
  await page.goto(`#/entry/${fireball.id}?book=no-such-book`);
  await expect(page.getByRole("heading", { level: 1, name: "Fireball", exact: true })).toBeVisible();
  await expect(tab).toHaveText("Home");

  await page.goto("#/legal");
  await expect(tab).toHaveText("Settings");
  await page.goto("#/settings/diagnostics");
  await expect(tab).toHaveText("Settings");

  await page.goto("#/search?q=fireball");
  await expect(page.locator("main")).toBeVisible();
  await expect(tab).toHaveCount(0);
  await page.goto("#/nowhere-at-all");
  await expect(page.getByRole("heading", { name: "Page not found" })).toBeVisible();
  await expect(tab).toHaveCount(0);
});

// ---- Creatures: several filters, a CR range and an order by CR (#910) ----

const creatures: any[] = [...corpus.entries.values()].filter((entry: any) => activeIds.has(entry.id) && entry.kind === "creature");
const creatureCount = activeStubs.filter((stub) => stub.kind === "creature").length;
const FRACTIONS: Record<number, string> = { 3: "1/8", 4: "1/6", 6: "1/4", 8: "1/3", 12: "1/2" };
const crText = (twentyFourths: number): string => FRACTIONS[twentyFourths] ?? String(twentyFourths / 24);
/** Every rating a creature prints, in 24ths: its own and those of its stat sets, lowest first. */
const crsOf = (entry: any): number[] =>
  [entry.fields?.cr, ...(entry.stat_sets ?? []).map((set: any) => set.cr)]
    .map((cr) => cr?.twenty_fourths)
    .filter((cr) => typeof cr === "number")
    .sort((a, b) => a - b);
const hasCr = (entry: any, low: number, high = low) => crsOf(entry).some((cr) => cr >= low * 24 && cr <= high * 24);
const isNpc = (entry: any) => entry.id.startsWith("ref/npc/") || (entry.tags ?? []).includes("npc");
const sizeOf = (entry: any): string | undefined => entry.fields?.size?.trim().toLowerCase();
const ofCreatureType = (type: string) => creatures.filter((entry) => entry.fields?.creature_type === type);
const dragons = ofCreatureType("dragon");
const dragonsAtCr10 = dragons.filter((entry) => hasCr(entry, 10));
const menuButton = (page: Page, group: string) => page.locator("main").getByRole("button", { name: new RegExp(`^${group}: `) });
const creatureTypeButton = (page: Page) => menuButton(page, "Type");
const creatureCrButton = (page: Page) => menuButton(page, "CR");
const sortField = (page: Page) => page.locator("main").getByRole("combobox", { name: "Sort", exact: true });
const listCount = (page: Page) => page.locator("main .list-count");
const narrowed = (n: number, all = creatureCount) => `${count(n)} of ${count(all)} creatures · Show all`;
/** Opens a menu of the filter row and returns its panel. */
const openMenu = async (page: Page, group: string) => {
  const button = menuButton(page, group);
  await expect(button).toBeEnabled();
  await button.click();
  return page.locator(`#${await button.getAttribute("aria-controls")}`);
};

test("The creature menus take several values, count under each other, and Back steps through the choices", async ({ page }) => {
  await installLibrary(page);
  expect(creatureCount).toBeGreaterThan(1000);
  expect(dragonsAtCr10.length).toBeGreaterThan(0);
  await page.goto("#/browse/kind/creature");
  const main = page.locator("main");
  const typeButton = creatureTypeButton(page);
  const crButton = creatureCrButton(page);
  await expect(typeButton).toHaveText("Type: All types");
  await expect(crButton).toHaveText("CR: All CRs");
  await expect(listCount(page)).toHaveText(`${count(creatureCount)} creatures`);
  // A wide screen has every menu in the row and no button for the rest.
  for (const group of ["Show", "Size", "Alignment", "Subtype"]) await expect(menuButton(page, group)).toBeVisible();
  await expect(main.getByRole("button", { name: /^More( filters|: )/ })).toBeHidden();

  // The type menu has a find field, and every label reads as a title, not the index value.
  const typePanel = await openMenu(page, "Type");
  const find = typePanel.getByRole("searchbox", { name: "Find a type" });
  await expect(find).toBeFocused();
  const typeList = typePanel.getByRole("list", { name: "Creature type" });
  const typeLabels = (await typeList.locator(".choice-label").allInnerTexts()).filter((label) => label !== "All types");
  expect(typeLabels.length).toBe(13);
  expect(typeLabels.every((label) => /^[A-Z]/.test(label))).toBe(true);
  expect(typeLabels).toEqual(expect.arrayContaining(["Aberration", "Dragon", "Magical Beast", "Monstrous Humanoid", "Ooze"]));
  await find.fill("dragon");
  await typeList.getByRole("checkbox", { name: `Type Dragon, ${count(dragons.length)} creatures`, exact: true }).check();
  await expect.poll(() => hashOf(page)).toBe("#/browse/kind/creature?facet=creature_type:dragon");
  await expect(typeButton).toHaveText("Type: Dragon");
  await expect(listCount(page)).toHaveText(narrowed(dragons.length));
  await expect(typePanel).toBeVisible();

  // The CR menu lists every rating in number order and counts the dragons, not the library.
  const crPanel = await openMenu(page, "CR");
  const crList = crPanel.getByRole("list", { name: "Challenge rating" });
  const crLabels = (await crList.locator(".choice-label").allInnerTexts()).filter((label) => label !== "All CRs");
  expect(crLabels).toEqual(["1/8", "1/6", "1/4", "1/3", "1/2", ...Array.from({ length: 30 }, (_, i) => String(i + 1))]);
  await crList.getByRole("checkbox", { name: new RegExp(`^CR 10, ${count(dragonsAtCr10.length)} creatures?$`) }).check();
  await expect.poll(() => hashOf(page)).toBe("#/browse/kind/creature?facet=creature_type:dragon&facet=cr:10");
  await expect(crButton).toHaveText("CR: 10");
  await expect(listCount(page)).toHaveText(narrowed(dragonsAtCr10.length));
  await expect.poll(() => rowIds(page)).toEqual(dragonsAtCr10.map((entry) => entry.id).sort());

  // Back undoes one choice at a time, and Forward replays them.
  await page.goBack();
  await expect(crButton).toHaveText("CR: All CRs");
  await expect(listCount(page)).toHaveText(narrowed(dragons.length));
  await page.goBack();
  await expect.poll(() => hashOf(page)).toBe("#/browse/kind/creature");
  await expect(typeButton).toHaveText("Type: All types");
  await page.goForward();
  await expect(typeButton).toHaveText("Type: Dragon");

  // A second type widens the list to either type.
  const either = [...dragons, ...ofCreatureType("ooze")];
  await page.goto("#/browse/kind/creature?facet=creature_type:dragon&facet=creature_type:ooze");
  await expect(typeButton).toHaveText("Type: 2 chosen");
  await expect(listCount(page)).toHaveText(narrowed(either.length));

  await main.getByRole("link", { name: "Show all creatures" }).click();
  await expect.poll(() => hashOf(page)).toBe("#/browse/kind/creature");
  await expect(typeButton).toHaveText("Type: All types");
});

test("Large undead of CR 5 to 8, lowest CR first, is a few choices away and survives a reload and Back", async ({ page }) => {
  await installLibrary(page);
  const wanted = ofCreatureType("undead").filter((entry) => sizeOf(entry) === "large" && hasCr(entry, 5, 8));
  expect(wanted.length).toBeGreaterThan(3);
  await page.goto("#/browse/kind/creature");
  const main = page.locator("main");
  await (await openMenu(page, "Type")).getByRole("checkbox", { name: /^Type Undead, / }).check();
  const sizes = await openMenu(page, "Size");
  // Size reads in size order, not in alphabetical order.
  expect((await sizes.locator(".choice-label").allInnerTexts()).slice(1)).toEqual(
    ["Fine", "Diminutive", "Tiny", "Small", "Medium", "Large", "Huge", "Gargantuan", "Colossal"],
  );
  await sizes.getByRole("checkbox", { name: /^Size Large, / }).check();

  const ratings = await openMenu(page, "CR");
  const [from, to] = [ratings.getByRole("combobox", { name: "From" }), ratings.getByRole("combobox", { name: "To" })];
  await expect(from).toBeFocused();
  await from.selectOption({ label: "5" });
  await expect(creatureCrButton(page)).toHaveText("CR: 5 to 30");
  await to.selectOption({ label: "8" });
  await expect(creatureCrButton(page)).toHaveText("CR: 5 to 8");
  // The range ticked the ratings between its ends.
  expect(await ratings.locator("input:checked").evaluateAll((boxes) => boxes.map((box) => box.getAttribute("aria-label")!.split(",")[0])))
    .toEqual(["CR 5", "CR 6", "CR 7", "CR 8"]);
  await page.keyboard.press("Escape");
  await expect(creatureCrButton(page)).toBeFocused();

  await sortField(page).focus();
  await sortField(page).selectOption({ label: "Lowest CR" });
  const hash = "#/browse/kind/creature?facet=creature_type:undead&facet=size:large&facet=cr:5&facet=cr:6&facet=cr:7&facet=cr:8&sort=cr";
  await expect.poll(() => hashOf(page)).toBe(hash);
  // The page is not rebuilt, so the focus stays on the control.
  await expect(sortField(page)).toBeFocused();

  const held = [5, 6, 7, 8].filter((cr) => wanted.some((entry) => crsOf(entry).find((own) => own >= 120 && own <= 192) === cr * 24));
  const shows = async () => {
    await expect(listCount(page)).toHaveText(narrowed(wanted.length));
    await expect(creatureCrButton(page)).toHaveText("CR: 5 to 8");
    await expect(sortField(page).locator("option:checked")).toHaveText("Lowest CR");
    await expect.poll(async () => (await main.locator("h2.letter-head, h3.letter-head").allInnerTexts()).map((text) => /^CR (\S+)/.exec(text)?.[1]))
      .toEqual(held.map(String));
    expect(await rowIds(page)).toEqual(wanted.map((entry) => entry.id).sort());
  };
  await shows();
  await page.reload();
  await shows();
  await main.locator(".entry-list > li > a").first().click();
  await expect.poll(() => hashOf(page)).toContain("#/entry/");
  await page.goBack();
  await shows();

  // The order is no filter: the way out keeps it.
  await main.getByRole("link", { name: "Show all creatures" }).click();
  await expect.poll(() => hashOf(page)).toBe("#/browse/kind/creature?sort=cr");
});

test("The CR range can be opened again at each end, and its panel holds the whole scale (#976)", async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 900 });
  await installLibrary(page);
  await page.goto("#/browse/kind/creature");
  const ratings = await openMenu(page, "CR");
  await expect(ratings.getByRole("checkbox", { name: /^CR 30, / })).toBeInViewport({ ratio: 0.99 });
  expect(await ratings.evaluate((el) => el.scrollHeight - el.clientHeight)).toBeLessThanOrEqual(1);
  // Each button shows its whole text.
  expect(await page.locator("main .filter-btn-text:visible").evaluateAll((boxes) => boxes
    .filter((box) => box.firstElementChild!.getBoundingClientRect().height > box.getBoundingClientRect().height + 4)
    .map((box) => box.textContent))).toEqual([]);

  const [from, to] = [ratings.getByRole("combobox", { name: "From" }), ratings.getByRole("combobox", { name: "To" })];
  const reads = async (low: string, high: string, button: string) => {
    await expect(creatureCrButton(page)).toHaveText(button);
    await expect(from.locator("option:checked")).toHaveText(low);
    await expect(to.locator("option:checked")).toHaveText(high);
  };
  await reads("Any", "Any", "CR: All CRs");
  await from.selectOption({ label: "10" });
  await reads("10", "Any", "CR: 10 to 30");
  // Ends that cross change places.
  await to.selectOption({ label: "5" });
  await reads("5", "10", "CR: 5 to 10");
  // Ticks with a gap are no range.
  await ratings.getByRole("checkbox", { name: /^CR 7, / }).uncheck();
  await reads("Mixed", "Mixed", "CR: 5 chosen");
  await ratings.getByRole("checkbox", { name: /^CR 7, / }).check();
  await reads("5", "10", "CR: 5 to 10");
  await from.selectOption({ label: "Any" });
  await reads("Any", "10", "CR: 1/8 to 10");
  await to.selectOption({ label: "Any" });
  await reads("Any", "Any", "CR: All CRs");
  await expect.poll(() => hashOf(page)).toBe("#/browse/kind/creature");
});

test("On a phone a creature menu that opens closes the one that was open, and shows its choices (#976)", async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 });
  await installLibrary(page);
  await page.goto("#/browse/kind/creature");
  const types = await openMenu(page, "Type");
  await types.getByRole("checkbox", { name: /^Type Dragon, / }).check();
  await expect(types).toBeVisible();
  await page.locator("main").getByRole("button", { name: /^More( filters|: )/ }).click();
  const show = await openMenu(page, "Show");
  await expect(types).toBeHidden();
  await expect(menuButton(page, "Type")).toHaveAttribute("aria-expanded", "false");
  await expect(show.getByRole("checkbox").last()).toBeInViewport({ ratio: 0.99 });
  // The choice of the closed menu stays.
  await expect(menuButton(page, "Type")).toHaveText("Type: Dragon");
});

test("The order by CR has CR groups and a jump bar in number order, with the unrated last both ways", async ({ page }) => {
  await installLibrary(page);
  const lowest = new Set(creatures.map((entry) => crsOf(entry)[0]).filter((cr) => cr !== undefined));
  const ascending = [...lowest].sort((a, b) => a - b).map(crText);
  const unrated = creatures.filter((entry) => crsOf(entry).length === 0);
  expect(unrated.length).toBeGreaterThan(0);
  await page.goto("#/browse/kind/creature?sort=cr");
  const main = page.locator("main");
  const nav = main.getByRole("navigation", { name: "Jump to challenge rating" });
  const labels = () => nav.locator("a").allInnerTexts();
  await expect(nav).toBeVisible();
  expect(await labels()).toEqual([...ascending, "None"]);
  await sortField(page).selectOption({ label: "Highest CR" });
  await expect.poll(() => hashOf(page)).toBe("#/browse/kind/creature?sort=cr-desc");
  await expect.poll(labels).toEqual([...[...ascending].reverse(), "None"]);

  // The last group holds exactly the creatures without a rating.
  await nav.locator("a").last().click();
  await expect.poll(() => hashOf(page)).toBe("#/browse/kind/creature?sort=cr-desc&l=none");
  const open = main.locator(".letter-group").filter({ hasText: "No CR" });
  await expect(open).toBeVisible();
  await expect.poll(() => rowIds(page)).toEqual(unrated.map((entry) => entry.id).sort());
  // A change of order starts at the first group again.
  await sortField(page).selectOption({ label: "Name" });
  await expect.poll(() => hashOf(page)).toBe("#/browse/kind/creature");
  await expect(main.getByRole("navigation", { name: "Jump to letter" })).toBeVisible();
});

test("A creature with several stat blocks stands under the lowest rating that the filter keeps", async ({ page }) => {
  await installLibrary(page);
  const several = creatures.find((entry) => new Set(crsOf(entry)).size > 2)!;
  const ratings = [...new Set(crsOf(several))];
  const main = page.locator("main");
  const row = main.locator(`.entry-list a[href="#/entry/${several.id}"]`);
  const heading = main.locator(".letter-group", { has: page.locator(`a[href="#/entry/${several.id}"]`) }).locator(".letter-head");
  const name = encodeURIComponent(several.title);
  for (const [filter, cr] of [["", ratings[0]], [`facet=cr:${crText(ratings[1])}&`, ratings[1]]] as [string, number][]) {
    await page.goto(`#/browse/kind/creature?${filter}name=${name}&sort=cr`);
    await expect(row).toHaveCount(1);
    await expect(heading).toContainText(`CR ${crText(cr)}`);
  }
});

test("NPCs can be listed alone and left out, and a filter counts the creatures that lack its value", async ({ page }) => {
  await installLibrary(page);
  const npcs = creatures.filter(isNpc);
  expect(npcs.length).toBeGreaterThan(400);
  await page.goto("#/browse/kind/creature");
  const main = page.locator("main");
  const note = main.locator(".list-note");
  const show = await openMenu(page, "Show");
  await show.getByRole("checkbox", { name: `Show NPCs, ${count(npcs.length)} creatures`, exact: true }).check();
  await expect(listCount(page)).toHaveText(narrowed(npcs.length));
  await expect(menuButton(page, "Show")).toHaveText("Show: NPCs");
  await expect(note).toBeHidden();
  await show.getByRole("checkbox", { name: /^Show NPCs, / }).uncheck();
  await show.getByRole("checkbox", { name: /^Show Monsters, / }).check();
  await expect(listCount(page)).toHaveText(narrowed(creatureCount - npcs.length));

  // Every creature has a type, so a type leaves nothing out and says nothing.
  expect(creatures.filter((entry) => !entry.fields?.creature_type)).toEqual([]);
  const humanoids = ofCreatureType("humanoid");
  await page.goto("#/browse/kind/creature?facet=creature_type:humanoid");
  await expect(listCount(page)).toHaveText(narrowed(humanoids.length));
  await expect(note).toBeHidden();

  // A few monsters print no CR or no size. The line counts them, and only them.
  const unrated = creatures.filter((entry) => crsOf(entry).length === 0);
  const unsized = creatures.filter((entry) => !sizeOf(entry));
  expect(unrated.length).toBeGreaterThan(1);
  expect(unsized.length).toBeGreaterThan(1);
  expect([...unrated, ...unsized].filter(isNpc)).toEqual([]);
  const leftOut = (n: number, field: string) => `${count(n)} creatures are not listed: the library has no ${field} for them.`;
  await page.goto("#/browse/kind/creature?facet=cr:5");
  await expect(note).toHaveText(leftOut(unrated.length, "CR"));
  await page.goto("#/browse/kind/creature?facet=creature_group:monster&facet=size:large");
  await expect(note).toHaveText(leftOut(unsized.length, "size"));
  // With the monsters left out, nothing is missing.
  const mediumNpcs = npcs.filter((entry) => sizeOf(entry) === "medium");
  expect(mediumNpcs.length).toBeGreaterThan(1);
  await page.goto("#/browse/kind/creature?facet=creature_group:npc&facet=size:medium");
  await expect(listCount(page)).toHaveText(narrowed(mediumNpcs.length));
  await expect(note).toBeHidden();
});

test("A humanoid NPC is listed under Show: NPCs with Type: Humanoid (#910)", async ({ page }) => {
  await installLibrary(page);
  const wanted = ofCreatureType("humanoid").filter(isNpc);
  // One of the NPC store, which has its type from the printed text (#926).
  const one = wanted.find((entry) => entry.id.startsWith("ref/npc/"))!;
  await page.goto("#/browse/kind/creature");
  await (await openMenu(page, "Show")).getByRole("checkbox", { name: /^Show NPCs, / }).check();
  await (await openMenu(page, "Type")).getByRole("checkbox", { name: `Type Humanoid, ${count(wanted.length)} creatures`, exact: true }).check();
  await expect(menuButton(page, "Show")).toHaveText("Show: NPCs");
  await expect(creatureTypeButton(page)).toHaveText("Type: Humanoid");
  await expect(listCount(page)).toHaveText(narrowed(wanted.length));
  await page.goto(`${hashOf(page)}&name=${encodeURIComponent(one.title)}`);
  await expect(page.locator(`main .entry-list a[href="#/entry/${one.id}"]`)).toHaveCount(1);
});

test("An alignment printed as a choice and a subtype printed as a choice are found under each of them", async ({ page }) => {
  await installLibrary(page);
  await page.goto("#/browse/kind/creature");
  const alignments = await openMenu(page, "Alignment");
  // No prose: the nine alignments, in the order of the grid.
  expect((await alignments.locator(".choice-label").allInnerTexts()).slice(1)).toEqual([
    "Lawful Good", "Neutral Good", "Chaotic Good", "Lawful Neutral", "Neutral", "Chaotic Neutral", "Lawful Evil", "Neutral Evil", "Chaotic Evil",
  ]);
  const choice = creatures.find((entry) => entry.fields?.alignment === "chaotic good or chaotic evil")!;
  for (const value of ["chaotic good", "chaotic evil"]) {
    await page.goto(`#/browse/kind/creature?facet=alignment:${encodeURIComponent(value)}&name=${encodeURIComponent(choice.title)}`);
    await expect(page.locator(`main a[href="#/entry/${choice.id}"]`)).toHaveCount(1);
  }
  const subtypes = await openMenu(page, "Subtype");
  const labels = await subtypes.locator(".choice-label").allInnerTexts();
  expect(labels).toEqual(expect.arrayContaining(["Air", "Cold", "Fire"]));
  expect(labels.filter((label) => / or /.test(label))).toEqual([]);
});

test("On a narrow screen the first menus and the order stay in view, and the rest open with the keyboard", async ({ page }) => {
  await page.setViewportSize({ width: 320, height: 640 });
  await installLibrary(page);
  await page.goto("#/browse/kind/creature?facet=size:large");
  const main = page.locator("main");
  await expect(creatureTypeButton(page)).toBeVisible();
  await expect(creatureCrButton(page)).toBeVisible();
  await expect(sortField(page)).toBeVisible();
  // A filter behind the button is counted in it.
  const more = main.getByRole("button", { name: /^More( filters|: )/ });
  await expect(more).toHaveText("More: 1 on");
  await expect(more).toHaveAttribute("aria-expanded", "false");
  await expect(menuButton(page, "Size")).toBeHidden();
  await more.focus();
  await page.keyboard.press("Enter");
  await expect(more).toHaveAttribute("aria-expanded", "true");
  for (const group of ["Show", "Size", "Alignment", "Subtype"]) await expect(menuButton(page, group)).toBeVisible();
  await expect(menuButton(page, "Show")).toBeEnabled();
  await page.keyboard.press("Tab");
  await expect(menuButton(page, "Show")).toBeFocused();
  const panel = await openMenu(page, "Size");
  await expect(panel.getByRole("checkbox", { name: /^Size Large, / })).toBeFocused();
  await page.keyboard.press("Space");
  await expect(more).toHaveText("More filters");
  // The panel goes with its button.
  await more.click();
  await expect(panel).toBeHidden();
  const overflow = await page.evaluate(() => document.documentElement.scrollWidth - window.innerWidth);
  expect(overflow).toBeLessThanOrEqual(0);
});

test("A menu button that is too narrow for its text shows the value whole, and the menu rows reach the edge with a gap (#673)", async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 });
  await installLibrary(page);
  const main = page.locator("main");
  const seen = (group: string) => menuButton(page, group).locator(".filter-btn-text").evaluate((box) => {
    const edge = box.getBoundingClientRect();
    return [...box.querySelectorAll(":scope > span > span")].filter((part) => {
      const rect = part.getBoundingClientRect();
      return rect.width > 0 && rect.top > edge.top - 4 && rect.bottom < edge.bottom + 4 && rect.right <= edge.right + 1;
    }).map((part) => part.textContent).join("");
  });
  const more = main.getByRole("button", { name: /^More( filters|: )/ });
  for (const [facets, type, alignment] of [
    ["", "Type: All types", "All alignments"],
    ["?facet=alignment:neutral+good", "Type: All types", "Neutral Good"],
    ["?facet=alignment:neutral+good&facet=alignment:neutral+evil", "Type: All types", "Alignment: 2"],
  ]) {
    await page.goto(`#/browse/kind/creature${facets}`);
    if ((await more.getAttribute("aria-expanded")) === "false") await more.click();
    await expect(menuButton(page, "Alignment")).toBeEnabled();
    await expect.poll(() => seen("Alignment")).toBe(alignment);
    expect(await seen("Type")).toBe(type);
  }
  // The whole text stays the name.
  await expect(main.getByRole("button", { name: "Alignment: 2 chosen", exact: true })).toBeVisible();
  const boxes = await main.locator(".filter-row .filter-btn:visible").evaluateAll((all) => all.map((el) => el.getBoundingClientRect().toJSON()));
  const row = (await main.locator(".filter-row").boundingBox())!;
  const tops = [...new Set(boxes.map((box) => Math.round(box.top)))].sort((a, b) => a - b);
  for (const [i, top] of tops.entries()) {
    if (i > 0) expect(top - tops[i - 1]).toBeGreaterThanOrEqual(44 + 7);
  }
  expect(Math.round(Math.max(...boxes.map((box) => box.right)))).toBe(Math.round(row.x + row.width));

  // Large text on the smallest screen: the whole text wraps.
  await page.setViewportSize({ width: 320, height: 640 });
  await page.evaluate(() => { document.documentElement.style.fontSize = "200%"; });
  const text = menuButton(page, "Alignment").locator(".filter-btn-text");
  await expect(text).toHaveText("Alignment: 2 chosen");
  expect(await text.evaluate((el) => el.scrollWidth <= el.clientWidth && el.scrollHeight <= el.clientHeight + 1)).toBe(true);
  expect(await page.evaluate(() => document.documentElement.scrollWidth - window.innerWidth)).toBeLessThanOrEqual(0);
});

test("Escape closes the creature CR menu and returns focus to its button without changing the route", async ({ page }) => {
  await installLibrary(page);
  await page.goto("#/browse/kind/creature");
  const panel = await openMenu(page, "CR");
  await expect(panel.getByRole("combobox", { name: "From" })).toBeFocused();
  await page.keyboard.press("Escape");
  await expect(panel).toBeHidden();
  await expect(creatureCrButton(page)).toHaveAttribute("aria-expanded", "false");
  await expect(creatureCrButton(page)).toBeFocused();
  expect(hashOf(page)).toBe("#/browse/kind/creature");
});

test("A creature combination no active book holds shows the empty state and both values stay in their buttons", async ({ page }) => {
  await installLibrary(page);
  await page.goto("#/browse/kind/creature?facet=creature_type:dragon&facet=cr:1/8");
  const main = page.locator("main");
  await expect(listCount(page)).toHaveText(`0 of ${count(creatureCount)} creatures`);
  await expect(creatureTypeButton(page)).toHaveText("Type: Dragon");
  await expect(creatureCrButton(page)).toHaveText("CR: 1/8");
  await expect(main.getByText("No CR 1/8 Dragon creatures in your active books.")).toBeVisible();
  await expect(main.getByRole("link", { name: "Manage books", exact: true })).toHaveAttribute("href", "#/books/manage");
  await main.locator("p.empty-actions").getByRole("link", { name: "Show all creatures" }).click();
  await expect.poll(() => hashOf(page)).toBe("#/browse/kind/creature");
  await expect(listCount(page)).toHaveText(`${count(creatureCount)} creatures`);
});

test("Removing the book pill on a class list focuses the H1", async ({ page }) => {
  await installLibrary(page);
  const core = corpus.catalog.sources.find((source: any) => source.id === "core-rulebook")!;
  await page.goto(`#/browse/kind/class?source=${core.id}`);
  const heading = page.getByRole("heading", { level: 1, name: "Classes" });
  await expect(heading).toBeVisible();
  await bookPill(page, core.title).click();
  await expect.poll(() => new URL(page.url()).hash).toBe("#/browse/kind/class");
  await expect(bookPill(page, core.title)).toHaveCount(0);
  await expect(heading).toBeFocused();
});

test("A book-filtered creature list keeps the book when the Type menu narrows it", async ({ page }) => {
  await installLibrary(page);
  const bestiary = "bestiary";
  const bookCreatures = inBook(bestiary, "creature");
  const bookDragons = [...corpus.entries.values()].filter(
    (entry: any) =>
      entry.kind === "creature" &&
      inBookOf(entry.id, bestiary) &&
      entry.fields?.creature_type === "dragon",
  ).length;
  expect(bookCreatures).toBeGreaterThan(0);
  expect(bookDragons).toBeGreaterThan(0);

  await page.goto(`#/browse/kind/creature?source=${bestiary}`);
  const main = page.locator("main");
  await expect(main.locator(".list-count")).toHaveText(`${count(bookCreatures)} creatures`);
  await expect(bookPill(page, corpus.catalog.sources.find((source: any) => source.id === bestiary)!.title)).toBeVisible();

  const typeButton = main.getByRole("button", { name: /^Type: / });
  await typeButton.click();
  const panel = page.locator(`#${await typeButton.getAttribute("aria-controls")}`);
  await panel.getByRole("checkbox", { name: /^Type Dragon, / }).check();
  await expect.poll(() => new URL(page.url()).hash).toBe(
    `#/browse/kind/creature?source=${bestiary}&facet=creature_type:dragon`,
  );
  await expect(bookPill(page, corpus.catalog.sources.find((source: any) => source.id === bestiary)!.title)).toBeVisible();
  await expect(typeButton).toHaveText("Type: Dragon");
  await expect(main.locator(".list-count")).toHaveText(
    `${count(bookDragons)} of ${count(bookCreatures)} creatures · Show all`,
  );
  await expect(main.locator('.entry-list a[href^="#/entry/"]').first()).toBeVisible();
});

test("An inactive book's list still shows its entries with the pill", async ({ page }) => {
  await installLibrary(page);
  const core = corpus.catalog.sources.find((source: any) => source.id === "core-rulebook")!;
  const spells = inBook(core.id, "spell");
  await page.goto("#/books/manage");
  await openBookGroups(page);
  const active = page.locator(`.book-directory-item[data-book-id="${core.id}"]`)
    .getByRole("checkbox", { name: `Active ${core.title}`, exact: true });
  await active.uncheck();
  await expect(active).not.toBeChecked();

  await page.goto(`#/browse/kind/spell?source=${core.id}`);
  const main = page.locator("main");
  await expect(bookPill(page, core.title)).toBeVisible();
  await expect(main.locator(".list-count")).toHaveText(`${count(spells)} spells`);
  await expect(main.locator('.entry-list a[href^="#/entry/"]').first()).toBeVisible();
});

// ---- Spell lists: the hub, a class list, and the school multi-select (#193 PR 5) ----

/** The active spells of a class (any case) at a level, with the school word the index holds. */
function wizardSpells(level: number, klass = "wizard") {
  return [...corpus.entries.values()]
    .filter((entry: any) => entry.kind === "spell" && activeIds.has(entry.id))
    .filter((entry: any) => entry.fields?.levels?.some((l: any) => l.class.toLowerCase() === klass && l.level === level))
    .map((entry: any) => ({
      title: entry.title as string,
      school: ((entry.fields?.school ?? "") as string).toLowerCase().split(/[[(]/)[0].trim(),
    }));
}

test("The spell hub is a list page: a count of spell lists, the class picker, and no school pill wall", async ({ page }) => {
  await installLibrary(page);
  const classes = new Set<string>();
  for (const entry of corpus.entries.values() as Iterable<any>) {
    if (entry.kind !== "spell" || !activeIds.has(entry.id)) continue;
    for (const l of entry.fields?.levels ?? []) classes.add(l.class);
  }
  await page.goto("#/spells");
  const main = page.locator("main");
  await expect(main.getByRole("heading", { level: 1, name: "Spell lists" })).toBeVisible();
  const line = main.locator(".list-count");
  await expect(line).toHaveText(`${count(classes.size)} spell lists`);
  await expect(line).toHaveAttribute("aria-live", "polite");
  await expect(main.locator("nav.crumbs li")).toHaveText(["Spells"]);
  await expect(main.locator(".class-picker").first().getByRole("link", { name: /^Wizard spells,/ })).toBeVisible();
  // The wall of school pills that linked into search, and the extra link back, are gone.
  await expect(main.locator(".lens-chip, .lens-chips, .lens")).toHaveCount(0);
  await expect(main.getByText("By school")).toHaveCount(0);
  await expect(main.getByRole("link", { name: "All spells, A to Z" })).toHaveCount(0);

  // The A to Z list of every spell is one tap away: the `Spells` crumb.
  await main.locator("nav.crumbs").getByRole("link", { name: "Spells", exact: true }).click();
  await expect.poll(() => new URL(page.url()).hash).toBe("#/browse/kind/spell");
  await page.goBack();
  await expect(main.getByRole("heading", { level: 1, name: "Spell lists" })).toBeVisible();

  // The header search on the hub searches spells, and says so.
  await openQuickSearch(page);
  await expect(quickField(page)).toHaveAttribute("placeholder", "Search spells");
  await expect(page.getByRole("button", { name: "Remove scope: Spells", exact: true })).toBeVisible();
});

test("A class list opens with the list-page head: title, count line, then the filter row with the school menu and the class page", async ({ page }) => {
  await installLibrary(page);
  const here = wizardSpells(3);
  expect(here.length).toBeGreaterThan(20);
  await page.goto("#/spells/Wizard/3");
  const main = page.locator("main");
  const title = main.getByRole("heading", { level: 1, name: "Wizard spells, level 3" });
  await expect(title).toBeVisible();
  const line = main.locator(".list-count");
  await expect(line).toHaveText(`${count(here.length)} spells`);
  const row = main.locator(".filter-row");
  const school = row.getByRole("button", { name: "School: All schools", exact: true });
  await expect(school).toBeVisible();
  expect((await school.boundingBox())!.height).toBeGreaterThanOrEqual(44);
  const classPage = row.getByRole("link", { name: "Wizard class page" });
  await expect(classPage).toHaveClass(/page-link/);
  // The name field has the block gap under the filter row, not a shared edge (12 px at least).
  await expect(main.locator(".list-filter")).toBeVisible();
  const gap = await page.evaluate(() => {
    const row = document.querySelector("main .filter-row")!.getBoundingClientRect();
    const field = document.querySelector("main .list-filter")!.getBoundingClientRect();
    return field.top - row.bottom;
  });
  expect(gap).toBeGreaterThanOrEqual(11.5);
  // The old disclosure of pills and the bordered class rectangle are gone.
  await expect(main.locator("details.school-filter, .class-page, .chip-count")).toHaveCount(0);
  // The order from the top: title, count line, filter row, level bar, rows.
  await expect(main.locator(".level-nav")).toBeVisible();
  await expect(main.locator(".spell-rows").first()).toBeVisible();
  const tops = await page.evaluate(() => {
    const top = (selector: string) => document.querySelector(selector)!.getBoundingClientRect().top;
    return [top("main h1"), top("main .list-count"), top("main .filter-row"), top("main .level-nav"), top("main .spell-rows")];
  });
  expect([...tops].sort((a, b) => a - b)).toEqual(tops);
  // Cantrips name themselves.
  await page.goto("#/spells/Wizard/0");
  await expect(main.locator(".list-count")).toHaveText(`${count(wizardSpells(0).length)} cantrips`);
});

test("The school menu on a list is a multi-select: the route holds the schools, the list narrows in place, and Back walks the choices", async ({ page }) => {
  await installLibrary(page);
  const here = wizardSpells(3);
  const of = (...schools: string[]) => here.filter((spell) => schools.includes(spell.school)).length;
  expect(of("evocation")).toBeGreaterThan(0);
  expect(of("conjuration")).toBeGreaterThan(0);
  const main = page.locator("main");
  await page.goto("#/spells/Wizard/3");
  const button = (name: string) => main.getByRole("button", { name, exact: true });
  await button("School: All schools").click();
  const panel = page.locator(`#${await button("School: All schools").getAttribute("aria-controls")}`);
  await expect(panel).toBeVisible();
  // Opening focuses the All row while nothing is chosen. The box never covers the page.
  await expect(panel.getByRole("link", { name: "All schools" })).toBeFocused();
  expect((await panel.boundingBox())!.height).toBeLessThanOrEqual(page.viewportSize()!.height * 0.5 + 1);
  // A marker that a rebuild would clear proves a choice does not rebuild the page.
  await page.evaluate(() => ((window as any).__kept = "yes"));

  const evocation = panel.getByRole("checkbox", { name: /^School Evocation, / });
  await evocation.check();
  await expect.poll(() => new URL(page.url()).hash).toBe("#/spells/Wizard/3?school=evocation");
  await expect(button("School: Evocation")).toHaveClass(/filter-btn-on/);
  await expect(main.locator(".list-count")).toHaveText(`${count(of("evocation"))} of ${count(here.length)} spells · Show all`);
  // The panel stays open and the tick stays under the reader's finger.
  await expect(panel).toBeVisible();
  await expect(evocation).toBeChecked();
  await expect(evocation).toBeFocused();
  await allSpellRows(page);
  const shown = await main.locator(".spell-school").allInnerTexts();
  expect(shown).toHaveLength(of("evocation"));
  expect(new Set(shown)).toEqual(new Set(["Evocation"]));

  const conjuration = panel.getByRole("checkbox", { name: /^School Conjuration, / });
  await conjuration.check();
  await expect.poll(() => new URL(page.url()).hash).toBe("#/spells/Wizard/3?school=evocation&school=conjuration");
  await expect(button("School: 2 chosen")).toBeVisible();
  await expect(main.locator(".list-count")).toHaveText(`${count(of("evocation", "conjuration"))} of ${count(here.length)} spells · Show all`);
  await allSpellRows(page);
  expect(new Set(await main.locator(".spell-school").allInnerTexts())).toEqual(new Set(["Evocation", "Conjuration"]));
  expect(await page.evaluate(() => (window as any).__kept)).toBe("yes");

  // Back undoes the last choice, then the first; Forward replays it.
  await page.goBack();
  await expect.poll(() => new URL(page.url()).hash).toBe("#/spells/Wizard/3?school=evocation");
  await expect(conjuration).not.toBeChecked();
  await expect(evocation).toBeChecked();
  await expect(button("School: Evocation")).toBeVisible();
  await page.goBack();
  await expect.poll(() => new URL(page.url()).hash).toBe("#/spells/Wizard/3");
  await expect(button("School: All schools")).toBeVisible();
  await expect(main.locator(".list-count")).toHaveText(`${count(here.length)} spells`);
  await page.goForward();
  await expect(button("School: Evocation")).toBeVisible();
  expect(await page.evaluate(() => (window as any).__kept)).toBe("yes");

  // A shared link opens the same state, closed; the level links keep the schools; Show all clears them.
  await page.goto("#/spells/Wizard/3?school=evocation&school=conjuration");
  await page.reload();
  await expect(button("School: 2 chosen")).toHaveAttribute("aria-expanded", "false");
  await expect(main.locator(".list-count")).toHaveText(`${count(of("evocation", "conjuration"))} of ${count(here.length)} spells · Show all`);
  await main.locator(".level-nav").getByRole("link", { name: /^Level 4, / }).click();
  await expect.poll(() => new URL(page.url()).hash).toBe("#/spells/Wizard/4?school=evocation&school=conjuration");
  await expect(button("School: 2 chosen")).toBeVisible();
  await main.getByRole("link", { name: "Show all spells" }).click();
  await expect.poll(() => new URL(page.url()).hash).toBe("#/spells/Wizard/4");
  await expect(button("School: All schools")).toBeVisible();

  // Escape closes the panel and returns focus to the button.
  await button("School: All schools").click();
  await page.keyboard.press("Escape");
  await expect(button("School: All schools")).toBeFocused();
  await expect(button("School: All schools")).toHaveAttribute("aria-expanded", "false");
});

test("Quick search on a spell list names the class and the chosen schools, and one tap removes the scope", async ({ page }) => {
  await installLibrary(page);
  await page.goto("#/spells/Wizard/3");
  await openQuickSearch(page);
  await expect(quickField(page)).toHaveAttribute("placeholder", "Search Wizard spells");
  await page.getByRole("button", { name: "Remove scope: Wizard spells", exact: true }).click();
  await expect(quickField(page)).toHaveAttribute("placeholder", "Search the rules");
  await closeQuickSearch(page);

  await page.goto("#/spells/Wizard/3?school=evocation&school=conjuration");
  await openQuickSearch(page);
  await expect(quickField(page)).toHaveAttribute("placeholder", "Search Evocation or Conjuration Wizard spells");
  const pill = page.getByRole("button", { name: "Remove scope: Evocation or Conjuration Wizard spells", exact: true });
  await expect(pill).toBeVisible();
  // Enter opens the results with the class and both schools applied; every hit is a spell.
  await quickField(page).fill("fire");
  await page.keyboard.press("Enter");
  await waitResults(page, "fire");
  const hash = new URL(page.url()).hash;
  expect(hash).toContain("kind=spell");
  expect(hash).toContain("facet=school:evocation");
  expect(hash).toContain("facet=school:conjuration");
  expect(hash.toLowerCase()).toContain("facet=class:wizard");
  for (const meta of await page.locator(".results .hit-meta").allInnerTexts()) expect(meta).toMatch(/^Spell/);
  await expect(page.getByRole("button", { name: "Remove scope: Evocation or Conjuration Wizard spells", exact: true })).toBeVisible();
});

test("In the school menu All schools only closes the panel while nothing is chosen, and clears the choices otherwise", async ({ page }) => {
  await installLibrary(page);
  const main = page.locator("main");
  await page.goto("#/spells/Wizard/3");
  const button = main.getByRole("button", { name: "School: All schools", exact: true });
  await button.click();
  const panel = page.locator(`#${await button.getAttribute("aria-controls")}`);
  const all = panel.getByRole("link", { name: "All schools" });
  // The current row shows its state with the same box as the school rows, ticked.
  await expect(all).toHaveAttribute("aria-current", "true");
  await expect(all.locator(".choice-box .choice-check")).toBeVisible();
  const history = await page.evaluate(() => window.history.length);
  await all.click();
  await expect(panel).toBeHidden();
  await expect(button).toBeFocused();
  await expect(button).toHaveAttribute("aria-expanded", "false");
  // Nothing navigated: no new history entry, the same address.
  expect(await page.evaluate(() => window.history.length)).toBe(history);
  expect(new URL(page.url()).hash).toBe("#/spells/Wizard/3");

  // With a school chosen the row is not current, its box is empty, and it clears the choices.
  await button.click();
  await panel.getByRole("checkbox", { name: /^School Evocation, / }).check();
  await expect(all).not.toHaveAttribute("aria-current", "true");
  await expect(all.locator(".choice-check")).toHaveCount(0);
  await all.click();
  await expect.poll(() => new URL(page.url()).hash).toBe("#/spells/Wizard/3");
  await expect(main.getByRole("button", { name: "School: All schools", exact: true })).toBeVisible();
  await expect(panel.getByRole("checkbox", { name: /^School Evocation, / })).not.toBeChecked();
  await expect(all).toHaveAttribute("aria-current", "true");
});

test("A school checkbox is named with its label and its spell count", async ({ page }) => {
  await installLibrary(page);
  const main = page.locator("main");
  await page.goto("#/spells/Wizard/3");
  await main.getByRole("button", { name: "School: All schools", exact: true }).click();
  const evocation = main.getByRole("checkbox", { name: /^School Evocation, / });
  const n = wizardSpells(3).filter((spell) => spell.school === "evocation").length;
  await expect(evocation).toHaveAccessibleName(`School Evocation, ${count(n)} ${n === 1 ? "spell" : "spells"}`);
});

test("A level heading in the whole-list view keeps the chosen schools", async ({ page }) => {
  await installLibrary(page);
  const main = page.locator("main");
  // The whole-list view: a level heading is a link to that level, and keeps the schools.
  await page.goto("#/spells/Wizard?school=evocation&school=conjuration");
  const heading = main.locator(".level-head a", { hasText: "Level 3" });
  await expect(heading).toBeVisible();
  expect(await heading.getAttribute("href")).toBe("#/spells/Wizard/3?school=evocation&school=conjuration");
  await heading.click();
  await expect.poll(() => new URL(page.url()).hash).toBe("#/spells/Wizard/3?school=evocation&school=conjuration");
  await expect(main.getByRole("button", { name: "School: 2 chosen", exact: true })).toBeVisible();
  await expect(main.locator(".list-count")).toHaveText(/^[\d,]+ of [\d,]+ spells · Show all$/);
});

/**
 * Words of a browse row's title and muted source that a line break cuts in two (#444). It lays
 * each character out with a `Range` and flags a word whose characters sit on different lines,
 * which is a break inside the word, not between words. A word wider than its row may break as a
 * last resort; no title in these lists is that wide.
 */
async function splitWords(page: Page, scope: string) {
  return page.evaluate((selector) => {
    const found: string[] = [];
    const rows = document.querySelectorAll(`${selector} > li`);
    for (const row of rows) {
      for (const part of row.querySelectorAll(":scope > a, :scope > .row-source")) {
        const walker = document.createTreeWalker(part, NodeFilter.SHOW_TEXT);
        for (let node = walker.nextNode() as Text | null; node; node = walker.nextNode() as Text | null) {
          const text = node.data;
          for (const match of text.matchAll(/\S+/g)) {
            const start = match.index ?? 0;
            const range = document.createRange();
            const tops = new Set<number>();
            for (let i = start; i < start + match[0].length; i++) {
              range.setStart(node, i);
              range.setEnd(node, i + 1);
              const rect = range.getClientRects()[0];
              if (rect) tops.add(Math.round(rect.top));
            }
            // Two lines of one word sit a line apart; glyph tops within one line differ by <3px.
            const lines = [...tops].sort((a, b) => a - b).filter((top, i, all) => i === 0 || top - all[i - 1] > 6);
            if (lines.length > 1) found.push(match[0]);
          }
        }
      }
    }
    return found;
  }, scope);
}

/** A row's right edge against its own box and the page's width. */
async function rowOverflow(page: Page, scope: string) {
  return page.evaluate((selector) => {
    const bad: string[] = [];
    for (const row of document.querySelectorAll(`${selector} > li`)) {
      const box = row.getBoundingClientRect();
      for (const part of row.querySelectorAll(":scope > a, :scope > .row-source")) {
        const rect = part.getBoundingClientRect();
        if (rect.left < box.left - 1 || rect.right > box.right + 1) bad.push(part.textContent ?? "");
      }
    }
    const page = Math.max(document.documentElement.scrollWidth, document.body.scrollWidth) - window.innerWidth;
    return { bad, page };
  }, scope);
}

for (const width of [390, 1280]) {
  test(`Browse row titles and publication names wrap only between words at ${width} px`, async ({ page }) => {
    await page.setViewportSize({ width, height: 900 });
    await installLibrary(page);
    await waitControlled(page);
    const long = [corpusEntry("class_option", "Alien Consciousness"), corpusEntry("class_option", "Abomination")];
    await page.goto("#/browse/kind/class_option?l=A");
    for (const entry of long) {
      const link = page.locator(`.entry-list > li > a[href="#/entry/${entry.id}"]`);
      await expect(link).toBeVisible();
      await expect(link).toHaveText(entry.title);
    }
    // A class-option row first shows its book alone; the group prefix arrives when the group
    // index loads. Measure only once a long, complete label has replaced the short one.
    await expect(
      page.locator(`.entry-list > li:has(> a[href="#/entry/${long[1].id}"]) > .row-source`),
    ).toHaveText("Psychic discipline · Occult Adventures");
    const list = "#letter-A .entry-list";
    // Every row of the group: the 177 titles and their muted group and book lines.
    expect(await splitWords(page, list)).toEqual([]);
    const overflow = await rowOverflow(page, list);
    expect(overflow.bad).toEqual([]);
    expect(overflow.page).toBeLessThanOrEqual(0);

    // Creatures print their book on every row, and Bestiary titles are the long metadata.
    await page.goto("#/browse/kind/creature?l=B");
    await expect(page.locator("#letter-B .entry-list > li > a").first()).toBeVisible();
    expect(await splitWords(page, "#letter-B .entry-list")).toEqual([]);
    const creatures = await rowOverflow(page, "#letter-B .entry-list");
    expect(creatures.bad).toEqual([]);
    expect(creatures.page).toBeLessThanOrEqual(0);
  });
}

// ---- The whole row opens the entry (#917) ----------------------------------------------------

/**
 * The lowest live height among the plain rows of a list, in px: how many points down each row, at
 * its left, middle and right, hit the row's own link.
 */
const lowestLiveHeight = (page: Page, rows: string) =>
  page.locator(rows).evaluateAll((items) => {
    let lowest = Infinity;
    for (const row of items.filter((item) => !item.querySelector("details")).slice(0, 8)) {
      row.scrollIntoView({ block: "center" });
      const box = row.getBoundingClientRect();
      const link = row.querySelector("a");
      for (const x of [box.left + 4, box.left + box.width / 2, box.right - 4]) {
        let live = 0;
        for (let y = box.top + 0.5; y < box.bottom; y++) {
          if (document.elementFromPoint(x, y)?.closest("a") === link) live++;
        }
        lowest = Math.min(lowest, live);
      }
    }
    return lowest;
  });

for (const width of [320, 390, 1280]) {
  test(`A row opens its entry from the book line and is live over 44 px at ${width} px`, async ({ page }) => {
    await page.setViewportSize({ width, height: 844 });
    await installLibrary(page);
    await page.goto("#/browse/kind/feat?l=A");
    const row = page.locator(".letter-group .entry-list > li:has(> a):has(> .row-source)").first();
    const link = row.locator("a");
    await expect(row.locator(".row-source")).toBeVisible();
    expect(await lowestLiveHeight(page, ".letter-group .entry-list > li")).toBeGreaterThanOrEqual(44);
    // A list of one book has no book line, so its rows are the lowest.
    await page.goto("#/browse/kind/feat?source=core-rulebook");
    await expect(page.locator(".entry-list > li").first()).toBeVisible();
    await expect(page.locator(".entry-list .row-source")).toHaveCount(0);
    expect(await lowestLiveHeight(page, ".entry-list > li")).toBeGreaterThanOrEqual(44);

    // The archetype and option rows of a class page are the same target.
    await page.goto("#/entry/ref/class/rogue?s=archetypes");
    await expect(page.locator(".arch-rows > li").first()).toBeVisible();
    expect(await lowestLiveHeight(page, ".arch-rows > li")).toBeGreaterThanOrEqual(44);
    await page.goto("#/entry/ref/class/rogue?s=options&group=rogue-talent");
    await expect(page.locator(".opt-rows > li").first()).toBeVisible();
    expect(await lowestLiveHeight(page, ".opt-rows > li")).toBeGreaterThanOrEqual(44);

    await page.goto("#/browse/kind/feat?l=A");
    const href = (await link.getAttribute("href"))!;
    const line = row.locator(".row-source");
    await line.scrollIntoViewIfNeeded();
    // A press at the point, as a finger makes it: a locator click would refuse the covered text.
    const box = (await line.boundingBox())!;
    await page.mouse.click(box.x + box.width / 2, box.y + box.height / 2);
    await expect.poll(() => page.evaluate(() => location.hash)).toBe(href);
    await expect(page.getByTestId("entry-title")).toBeVisible();
  });
}
