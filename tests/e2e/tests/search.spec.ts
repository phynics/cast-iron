import { goneAddress, remappedAddress } from "./legacy-addresses";
import type { Page } from "@playwright/test";
import { test, installedTest, expect, loadCorpus } from "./fixtures";
import { goOffline } from "./fixtures";
import { aliasOf, bodyText, bookTrees, chapterIds, corpusEntry, count, hitTitles, installLibrary, latestPrintingGroup, listedChapters, memberBooks, visibleWithout, num, offNotice, openBookGroups, openQuickSearch, pct, quickAllOptions, quickField, quickGroup, quickOptions, quickSearch, quickSearchFor, searchIcon, seedHome, showAllResults, storedMeta, storedRecentCount, suggestionTitles, waitControlled, waitHomeIdle, waitResults, writeMeta, bookSources, closeQuickSearch } from "./helpers";

const corpus = loadCorpus();
const entries = [...corpus.entries.values()];
/** The books the corpus marks third party (#189); a settled profile starts without them. */
const thirdParty = new Set<string>(
  corpus.catalog.sources.filter((row: any) => row.third_party).map((row: any) => row.id as string),
);
/** The catalog rows the default active set shows: every entry with a book that is not third party. */
const activeStubs = corpus.catalog.entries.filter(
  (stub: any) => visibleWithout(stub, thirdParty),
);
const escape = (text: string) => text.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");

/**
 * The Kind group is a filter menu (#579), `Kind: All kinds` with one checkbox row per kind. Opens
 * it (by id: the button's name follows the choice) and returns the panel.
 */
async function openKindMenu(page: Page) {
  const trigger = page.locator(".filters #filter-btn-kind");
  if ((await trigger.getAttribute("aria-expanded")) !== "true") await trigger.click();
  return page.locator(`#${await trigger.getAttribute("aria-controls")}`);
}

/** The row of a kind, named `Kind Spells, 12 entries`. */
const kindRow = async (page: Page, label: string) =>
  (await openKindMenu(page)).getByRole("checkbox", { name: new RegExp(`^Kind ${escape(label)}, `) });

/** The count a kind's row shows. */
const kindCount = async (page: Page, label: string) =>
  num(await (await kindRow(page, label)).locator("xpath=..").locator(".choice-count").innerText());

/**
 * A facet group with more than four values is a filter menu (#579): a button that names the
 * group and an in-flow panel with one checkbox row per value. Opens it, and returns the panel.
 */
async function openFacetMenu(page: Page, button: string) {
  const trigger = page.locator(".filters").getByRole("button", { name: button, exact: true });
  if ((await trigger.getAttribute("aria-expanded")) !== "true") await trigger.click();
  return page.locator(`#${await trigger.getAttribute("aria-controls")}`);
}

/** The values of a menu's rows with the group prefix and the count taken off: `Size Huge, 3 creatures` is `Huge`. */
async function menuValues(menu: ReturnType<Page["locator"]>, group: string) {
  const names = await menu.getByRole("checkbox").evaluateAll((inputs) => inputs.map((input) => input.getAttribute("aria-label") ?? ""));
  return names.map((name) => name.replace(new RegExp(`^${group} `), "").replace(/, [\d,]+ [a-z ]+$/, ""));
}

/** Every entry that the results list renders, after opening all pages and publication groups. */
async function renderedEntries(page: Page) {
  const more = page.getByRole("button", { name: "Show more results" });
  while (await more.isVisible()) await more.click();
  return page.locator(".results li.hit:not(.hit-group)").count();
}

installedTest("Desktop results page: Enter in the field puts focus on the count, so the first result is a few Tabs away; result links and chips keep short names (#12)", async ({ page }) => {
  await installLibrary(page);
  await page.goto("#/search");
  const field = page.locator("#search-input");
  await field.fill("fire");
  await waitResults(page, "fire");
  // Typing never moves focus out of the field.
  await expect(field).toBeFocused();

  // Enter ends the typing: the count line takes focus, and the filters before the results are
  // not on the way. Without it the first result sat behind two dozen filter stops (WCAG 2.4.1).
  await page.keyboard.press("Enter");
  await expect(page.locator(".result-count")).toBeFocused();
  let tabs = 0;
  while (tabs < 4 && !(await page.evaluate(() => !!document.activeElement?.closest(".results")))) {
    await page.keyboard.press("Tab");
    tabs += 1;
  }
  expect(tabs, "Tab presses from the count to the first result").toBeLessThanOrEqual(3);
  await expect(page.locator(".results").locator(":focus")).toHaveCount(1);

  // A result link is named by its title and the Kind and book line. The excerpt is its description.
  const link = page.locator(".results > .hit > .hit-link:has(.hit-snippet)").first();
  const title = (await link.locator(".hit-title").innerText()).trim();
  const snippet = (await link.locator(".hit-snippet").textContent())!.replace(/\s+/g, " ").trim();
  expect(snippet.length).toBeGreaterThan(10);
  await expect(link).not.toHaveAttribute("aria-label");
  await expect(link).toHaveAccessibleName(new RegExp(`^${escape(title)}`));
  await expect(link).not.toHaveAccessibleName(new RegExp(escape(snippet.slice(0, 20))));
  await expect(link).toHaveAccessibleDescription(new RegExp(escape(snippet.slice(0, 20))));
  await expect(link.locator(".hit-snippet")).toBeVisible();

  // A publication chip is one name: the checkbox's label. Its visible text is not read again.
  const chip = page.locator('.filters .filter-group:has(legend:text-is("Publication")) .chip').first();
  const label = (await chip.locator("input").getAttribute("aria-label"))!;
  expect(label).toMatch(/, [\d,]+ entr(y|ies)$/);
  await expect(chip).toMatchAriaSnapshot(`- checkbox "${label}"`);
  await expect(chip.locator("span")).toHaveAttribute("aria-hidden", "true");
});

installedTest("Filter chips count the entries that choosing them shows", async ({ page }) => {
  await installLibrary(page);
  await page.goto("#/search");
  const kindTotals = new Map<string, number>();
  for (const stub of activeStubs) kindTotals.set(stub.kind, (kindTotals.get(stub.kind) ?? 0) + 1);

  // Without a query the counts are the totals for the active books.
  await expect(page.locator(".search-page")).toBeVisible();
  await expect.poll(() => kindCount(page, "Spells")).toBe(kindTotals.get("spell"));
  await expect.poll(() => kindCount(page, "Feats")).toBe(kindTotals.get("feat"));

  // A query narrows every count. The count of a kind equals the results of choosing that kind.
  await page.locator("#search-input").fill("fire");
  await waitResults(page, "fire");
  const spells = await kindCount(page, "Spells");
  const feats = await kindCount(page, "Feats");
  expect(spells).toBeGreaterThan(0);
  expect(spells).toBeLessThan(kindTotals.get("spell")!);
  await (await kindRow(page, "Spells")).check();
  await expect(page.locator(".results-region")).toHaveAttribute("data-search-ms", /.+/);
  // The timing belongs to Diagnostics; the count line carries none (#591).
  await expect(page.locator(".result-count")).not.toContainText(/\d ms/);
  await expect.poll(() => renderedEntries(page)).toBe(spells);
  // The kind rows ignore their own selection, so an alternative keeps its count.
  expect(await kindCount(page, "Spells")).toBe(spells);
  expect(await kindCount(page, "Feats")).toBe(feats);

  // A facet value equals the results of choosing it, on top of the query and the kind.
  const schools = await openFacetMenu(page, "School: All schools");
  const school = schools.getByRole("checkbox", { name: /^School Evocation, / });
  await expect(school).toHaveAccessibleName(/, [\d,]+ spells?$/);
  const evocation = num(await school.locator("xpath=..").locator(".choice-count").innerText());
  expect(evocation).toBeGreaterThan(0);
  expect(evocation).toBeLessThanOrEqual(spells);
  await school.check();
  await expect.poll(() => page.url()).toContain("school:evocation");
  await expect.poll(() => renderedEntries(page)).toBe(evocation);
  // A publication chip now counts what that book adds to the same selection.
  const books = page.locator('.filters .filter-group:has(legend:text-is("Publication")) .chip');
  const labels = await books.locator("input").evaluateAll((inputs) =>
    inputs.slice(0, 4).map((input) => input.getAttribute("aria-label")),
  );
  for (const label of labels) {
    const chip = books.filter({ has: page.getByRole("checkbox", { name: label!, exact: true }) });
    const n = num(await chip.locator(".chip-count").innerText());
    await chip.getByRole("checkbox", { name: label!, exact: true }).click();
    await expect.poll(() => renderedEntries(page)).toBe(n);
    await chip.getByRole("checkbox", { name: label!, exact: true }).click();
    await expect.poll(() => renderedEntries(page)).toBe(evocation);
  }
});

installedTest("Filter chips list each creature size once, from Fine to Colossal, and an old capitalised link still narrows (#593)", async ({ page }) => {
  await installLibrary(page);
  await page.goto("#/search?q=dragon&kind=creature");
  const group = await openFacetMenu(page, "Size: All sizes");
  await expect(group.getByRole("checkbox").first()).toBeVisible();
  const labels = await menuValues(group, "Size");
  // No two values are equal ignoring case, and they follow the size order.
  const lower = labels.map((label) => label.toLowerCase());
  expect(new Set(lower).size).toBe(lower.length);
  const order = ["fine", "diminutive", "tiny", "small", "medium", "large", "huge", "gargantuan", "colossal"];
  // A value that is not a size (a corpus oddity) follows the nine sizes.
  const ranks = lower.map((label) => (order.includes(label) ? order.indexOf(label) : order.length));
  expect(ranks.filter((rank) => rank < order.length).length, `the nine sizes: ${labels}`).toBe(order.length);
  expect(ranks).toEqual([...ranks].sort((a, b) => a - b));
  expect(labels).toContain("Huge");

  // A link that says `Huge` narrows the same way as `huge`, and the chip is selected.
  await page.goto("#/search?q=dragon&kind=creature&facet=size:huge");
  const huge = group.getByRole("checkbox", { name: /^Size Huge, / });
  await expect(huge).toBeChecked();
  const lowerCount = (await huge.locator("xpath=..").locator(".choice-count").textContent())!;
  await page.goto("#/search?q=dragon&kind=creature&facet=size:Huge");
  await expect(huge).toBeChecked();
  await expect(page.locator(".filters").getByRole("button", { name: "Size: Huge", exact: true })).toBeVisible();
  await expect(huge.locator("xpath=..").locator(".choice-count")).toHaveText(lowerCount);
  await expect.poll(() => new URL(page.url()).hash).toContain("size:");
});

installedTest("Filter chips list item slots as printed, with no price or cross-reference text in a value (phynics/cast-iron-data#171)", async ({ page }) => {
  await installLibrary(page);
  await page.goto("#/search?q=cloak&kind=item");
  const group = await openFacetMenu(page, "Slot: All slots");
  await expect(group.getByRole("checkbox").first()).toBeVisible();
  const labels = await menuValues(group, "Slot");
  expect(labels.length, "the cloak items have slot values").toBeGreaterThan(0);
  // Two values that name two slots at once stay open by owner decision, and print gives them a
  // `(see text)` qualifier; every other value is a plain slot.
  const open = new Set(["chest and neck (see text)", "body and helm (see text)"]);
  for (const label of labels.filter((label) => !open.has(label))) expect(label, `slot value ${label}`).not.toMatch(/Price|see/i);
  expect(labels.filter((label) => /Price/i.test(label))).toEqual([]);
  expect(labels).toContain("shoulders");
});

installedTest("Filter menus: the CR group is one menu with no pills, and ticking two values keeps focus on the row (#579)", async ({ page }) => {
  await installLibrary(page);
  await page.setViewportSize({ width: 1280, height: 900 });
  await page.goto("#/search?q=dragon&kind=creature");
  await waitResults(page, "dragon");
  const filters = page.locator(".filters");
  // By id: the button's name follows the choice.
  const button = filters.locator("#filter-btn-cr");
  await expect(button).toHaveText("CR: All CRs");
  await expect(button).toHaveRole("button");
  // The group is the button and its panel: no pill, no legend above it.
  await expect(filters.locator(".filter-group", { has: button }).locator(".chip")).toHaveCount(0);
  // The same sidebar offers the other large groups as menus, one per group.
  await expect(filters.getByRole("button", { name: "Creature type: All types", exact: true })).toBeVisible();
  await expect(filters.getByRole("button", { name: "Size: All sizes", exact: true })).toBeVisible();

  await button.click();
  const panel = page.locator(`#${await button.getAttribute("aria-controls")}`);
  // More than ten ratings: opening focuses the find field.
  await expect(panel.getByRole("searchbox", { name: "Find a CR" })).toBeFocused();
  // In the filter panel a menu has no scroll of its own: it pushes the groups below it down.
  expect(await panel.evaluate((el) => getComputedStyle(el).maxHeight)).toBe("none");
  expect(await panel.evaluate((el) => el.scrollHeight <= el.clientHeight + 1)).toBe(true);

  const ten = panel.getByRole("checkbox", { name: /^CR 10, / });
  await expect(ten).toHaveAccessibleName(/^CR 10, [\d,]+ creatures?$/);
  await ten.check();
  await expect(button).toHaveText("CR: 10");
  const eleven = panel.getByRole("checkbox", { name: /^CR 11, / });
  await eleven.check();
  await expect(button).toHaveText("CR: 10 to 11");
  const hash = new URL(page.url()).hash;
  expect(hash).toContain("facet=cr:10");
  expect(hash).toContain("facet=cr:11");
  // The panel stays open and the tick stays under the reader's finger.
  await expect(panel).toBeVisible();
  await expect(eleven).toBeChecked();
  await expect(eleven).toBeFocused();
  // Both values are ticked and listed in the order they were made.
  await expect(ten).toBeChecked();
  await expect(filters.locator(".filter-group", { has: button }).locator(".chip")).toHaveCount(0);

  // Escape closes the menu and returns focus to its button.
  await page.keyboard.press("Escape");
  await expect(panel).toBeHidden();
  await expect(button).toBeFocused();
  await expect(button).toHaveAttribute("aria-expanded", "false");
  // The sidebar is not a panel that closes: it stays on the page.
  await expect(page.locator("#filters-panel")).toBeVisible();
});

installedTest("Filter menus: two kinds chosen together show two menus with different names (#579)", async ({ page }) => {
  await installLibrary(page);
  await page.setViewportSize({ width: 1280, height: 900 });
  await page.goto("#/search?q=poison&kind=creature&kind=affliction");
  await waitResults(page, "poison");
  const filters = page.locator(".filters");
  // A list page says `Type`; here each button names its kind, as the pill legends did.
  await expect(filters.getByRole("button", { name: "Creature type: All types", exact: true })).toHaveCount(1);
  await expect(filters.getByRole("button", { name: "Affliction type: All types", exact: true })).toHaveCount(1);
  const names = await filters.locator(".filter-btn").allInnerTexts();
  expect(new Set(names).size, names.join(" | ")).toBe(names.length);
  // The rows carry the same prefix.
  const menu = await openFacetMenu(page, "Affliction type: All types");
  await expect(menu.getByRole("checkbox", { name: /^Affliction type Poison, [\d,]+ afflictions?$/ })).toBeVisible();
});

installedTest("Filter menus: the first Escape closes the menu and the second closes the filter panel (#579)", async ({ page }) => {
  await installLibrary(page);
  await page.setViewportSize({ width: 390, height: 844 });
  await page.goto("#/search?q=dragon&kind=creature");
  await waitResults(page, "dragon");
  const toggle = page.locator(".filters-toggle");
  await toggle.click();
  const panel = page.locator("#filters-panel");
  await expect(panel).toHaveClass(/open/);
  const button = panel.getByRole("button", { name: "CR: All CRs", exact: true });
  await button.click();
  const menu = page.locator(`#${await button.getAttribute("aria-controls")}`);
  await expect(menu).toBeVisible();
  // The menu is in the panel's flow: the panel is the scroll area, so the menu has none.
  expect(await menu.evaluate((el) => getComputedStyle(el).maxHeight)).toBe("none");

  await page.keyboard.press("Escape");
  await expect(menu).toBeHidden();
  await expect(button).toBeFocused();
  await expect(panel).toHaveClass(/open/);
  await page.keyboard.press("Escape");
  await expect(panel).not.toHaveClass(/open/);
  await expect(toggle).toBeFocused();
});

installedTest("Filter menus: Kind is one menu, ticking kinds keeps focus, and All kinds drops the kind facets and keeps the query (#579)", async ({ page }) => {
  await installLibrary(page);
  await page.setViewportSize({ width: 1280, height: 900 });
  await page.goto("#/search?q=fire");
  await waitResults(page, "fire");
  const filters = page.locator(".filters");
  const button = filters.locator("#filter-btn-kind");
  await expect(button).toHaveText("Kind: All kinds");
  await expect(button).toHaveRole("button");
  // The group is the button and its panel: no pill, no legend above it. The quick kinds row
  // keeps its pills.
  await expect(filters.locator(".filter-group", { has: button }).locator(".chip")).toHaveCount(0);
  await expect(filters.locator(".filter-group legend", { hasText: /^Kind$/ })).toHaveCount(0);
  await expect(page.locator(".search-scopes .scope-choice")).toHaveCount(4);
  // The group comes first, then Publication.
  const groupNames = await filters.locator("#filters-panel > .filter-group").evaluateAll((groups) =>
    groups.slice(0, 2).map((group) => group.querySelector("legend, .filter-btn")?.textContent?.trim() ?? ""));
  expect(groupNames[0]).toBe("Kind: All kinds");
  expect(groupNames[1]).toBe("Publication");

  const panel = await openKindMenu(page);
  // Every kind the library holds: opening focuses the find field, and the rows keep the order of the kinds.
  await expect(panel.getByRole("searchbox", { name: "Find a kind" })).toBeFocused();
  const names = await panel.getByRole("checkbox").evaluateAll((inputs) => inputs.map((input) => input.getAttribute("aria-label") ?? ""));
  const held = new Set(corpus.catalog.entries.map((stub: any) => stub.kind));
  const inOrder = [
    ["rule", "Rules"], ["spell", "Spells"], ["feat", "Feats"], ["creature", "Creatures"], ["item", "Items"],
    ["class", "Classes"], ["prestige_class", "Prestige classes"], ["race", "Races"], ["skill", "Skills"],
    ["affliction", "Afflictions"], ["trap", "Traps"], ["haunt", "Haunts"], ["deity", "Deities"],
    ["template", "Templates"], ["trait", "Traits"], ["racial_trait", "Racial traits"],
    ["archetype", "Archetypes"], ["class_option", "Class options"],
  ].filter(([kind]) => held.has(kind)).map(([, label]) => label);
  expect(names.map((name) => name.replace(/^Kind /, "").replace(/, [\d,]+ entr(?:y|ies)$/, ""))).toEqual(inOrder);
  // The menu has no scroll of its own: the sidebar is the scroll area.
  expect(await panel.evaluate((el) => getComputedStyle(el).maxHeight)).toBe("none");

  const spells = panel.getByRole("checkbox", { name: /^Kind Spells, / });
  await expect(spells).toHaveAccessibleName(/^Kind Spells, [\d,]+ entr(?:y|ies)$/);
  await spells.check();
  await expect(button).toHaveText("Kind: Spells");
  const feats = panel.getByRole("checkbox", { name: /^Kind Feats, / });
  await feats.check();
  await expect(button).toHaveText("Kind: 2 chosen");
  const hash = new URL(page.url()).hash;
  expect(hash).toContain("kind=spell");
  expect(hash).toContain("kind=feat");
  expect(hash).toContain("q=fire");
  // The panel stays open and the tick stays under the reader's finger.
  await expect(panel).toBeVisible();
  await expect(feats).toBeChecked();
  await expect(feats).toBeFocused();
  await expect(spells).toBeChecked();
  // The quick kinds row follows: two kinds are no single quick scope.
  await expect(page.getByRole("button", { name: "Spells", exact: true })).toHaveAttribute("aria-pressed", "false");

  // A kind's facet is tied to the kind: ticking a school, then unticking Spells drops it.
  await spells.uncheck();
  await expect(button).toHaveText("Kind: Feats");
  await spells.check();
  const school = (await openFacetMenu(page, "School: All schools")).getByRole("checkbox", { name: /^School Evocation, / });
  await school.check();
  await expect.poll(() => page.url()).toContain("school:evocation");

  // All kinds clears the kinds and the facets tied to them, and keeps the typed text.
  await (await openKindMenu(page)).getByRole("link", { name: "All kinds" }).click();
  await expect(button).toHaveText("Kind: All kinds");
  await expect.poll(() => new URL(page.url()).hash).not.toContain("kind=");
  const cleared = new URL(page.url()).hash;
  expect(cleared).not.toContain("school");
  expect(cleared).toContain("q=fire");
  await expect(page.locator("#search-input")).toHaveValue("fire");
});

installedTest("Filter menus: a group of four values or fewer stays pills, and the page does not scroll sideways (#579)", async ({ page }) => {
  await installLibrary(page);
  await page.setViewportSize({ width: 1280, height: 900 });
  await page.goto("#/search?q=elf&kind=race");
  await waitResults(page, "elf");
  const filters = page.locator(".filters");
  const group = filters.locator(".filter-group", { has: page.locator("legend", { hasText: /^Race group$/ }) });
  await expect(group.locator(".chip").first()).toBeVisible();
  expect(await group.locator(".chip").count()).toBeLessThanOrEqual(4);
  await expect(filters.getByRole("button", { name: /^Race group/ })).toHaveCount(0);

  // With every menu of a creature search open, nothing is wider than the page or the sidebar.
  await page.goto("#/search?q=dragon&kind=creature");
  await waitResults(page, "dragon");
  for (const name of ["Creature type: All types", "CR: All CRs", "Size: All sizes"]) {
    await filters.getByRole("button", { name, exact: true }).click();
  }
  expect(await page.evaluate(() => document.documentElement.scrollWidth - document.documentElement.clientWidth)).toBeLessThanOrEqual(0);
  expect(await filters.evaluate((el) => el.scrollWidth - el.clientWidth)).toBeLessThanOrEqual(0);
});

installedTest("Publication filter hides empty books, pages the rest, and keeps selections in the URL", async ({ page }) => {
  await installLibrary(page);
  await page.goto("#/search");
  await page.locator("#search-input").fill("fire");
  await waitResults(page, "fire");

  const group = page.locator('.filters .filter-group:has(legend:text-is("Publication"))');
  const chips = group.locator(".chip");
  const summary = group.locator(".publication-summary");
  await expect(summary).toHaveText(/Showing 12 of \d+ publications with results/);
  const totalWithResults = Number((await summary.innerText()).match(/of (\d+)/)![1]);
  expect(totalWithResults).toBeLessThan(corpus.catalog.sources.length);
  await expect(chips).toHaveCount(12);
  const firstPageCounts = await chips.locator(".chip-count").allInnerTexts();
  expect(firstPageCounts.every((text) => num(text) > 0)).toBe(true);

  // The name box and every chip are keyboard reachable, and a chip announces its count.
  const filterBox = group.getByRole("searchbox", { name: "Filter publications by name" });
  await filterBox.focus();
  expect(await filterBox.evaluate((el) => document.activeElement === el)).toBe(true);
  await page.keyboard.press("Tab");
  const focused = await page.evaluate(() => {
    const el = document.activeElement as HTMLInputElement | null;
    return { type: el?.type, label: el?.getAttribute("aria-label") };
  });
  expect(focused.type).toBe("checkbox");
  expect(focused.label).toMatch(/entries$/);

  // The first page is capped, and "Show all" exposes every publication with results only.
  const more = group.locator("button.publication-more");
  await expect(more).toHaveAttribute("aria-expanded", "false");
  await expect(more).toContainText("Show all publications");
  await more.click();
  await expect(more).toHaveAttribute("aria-expanded", "true");
  await expect(more).toContainText("Show fewer publications");
  await expect(summary).toHaveText(`Showing all ${totalWithResults} publications with results.`);
  await expect(chips).toHaveCount(totalWithResults);
  const expanded = await chips.locator("input").evaluateAll((inputs) =>
    inputs.map((input) => ({
      label: input.getAttribute("aria-label") ?? "",
      count: Number(((input.parentElement?.querySelector(".chip-count") as HTMLElement | null)?.textContent ?? "0").replace(/,/g, "")),
    })),
  );
  expect(expanded.every((chip) => chip.count > 0)).toBe(true);
  const outsideFirstPage = expanded[12];
  expect(outsideFirstPage, "the corpus needs more than one page of publications").toBeTruthy();

  // Collapsing again hides the rest; the name box finds one of them without "Show all".
  await more.click();
  await expect(more).toHaveAttribute("aria-expanded", "false");
  await expect(more).toContainText("Show all publications");
  await expect(chips).toHaveCount(12);
  const outside = group.getByRole("checkbox", { name: outsideFirstPage.label, exact: true });
  await filterBox.fill(outsideFirstPage.label.replace(/, \d+ entr(y|ies)$/, ""));
  await expect(outside).toHaveCount(1);
  await expect(outside.locator("xpath=..").locator(".chip-count")).toHaveText(count(outsideFirstPage.count));

  // Selecting a publication writes it to the URL and keeps the chip visible after a reload.
  await filterBox.fill("");
  await expect(chips).toHaveCount(12);
  const chosen = expanded[0];
  const chosenChip = group.getByRole("checkbox", { name: chosen.label, exact: true });
  await chosenChip.click();
  const chosenTitle = chosen.label.replace(/, \d+ entr(y|ies)$/, "");
  const selectedSource = corpus.catalog.sources.find((source: any) => source.title === chosenTitle);
  expect(selectedSource, `catalog source for ${chosenTitle}`).toBeTruthy();
  const selected = () => {
    const hash = new URL(page.url()).hash;
    return new URLSearchParams(hash.split("?")[1] ?? "").getAll("source");
  };
  await expect.poll(selected).toContain(selectedSource.id);

  // Let the filtered search finish before reloading. A reload while it is still reading cached
  // entry shards abandons a Cache API read, which WebKit reports as a page error at teardown.
  // Waiting also proves the publication really filters the results, not just the URL.
  await expect
    .poll(async () => {
      const metas = await page.locator(".results li.hit:not(.hit-group) .hit-meta").allTextContents();
      return metas.length > 0 && metas.every((meta) => meta.endsWith(`· ${chosenTitle}`));
    })
    .toBe(true);

  await page.reload();
  await waitResults(page, "fire");
  const reloaded = group.getByRole("checkbox", { name: chosen.label, exact: true });
  await expect(reloaded).toBeVisible();
  await expect(reloaded).toBeChecked();

  // A selected publication with no match stays visible at zero so it can be cleared, then goes.
  await page.locator("#search-input").fill("no-such-rule-zzzz");
  await waitResults(page, "no-such-rule-zzzz");
  await expect.poll(() => chips.count()).toBe(1);
  const zero = chips.first();
  await expect(zero.locator("input")).toBeChecked();
  await expect(zero.locator(".chip-count")).toHaveText("0");
  await zero.locator("input").click();
  await expect.poll(() => chips.count()).toBe(0);
});

installedTest("Publication filter keeps the focus on a ticked book and shows the start of the new results (#976)", async ({ page }) => {
  await installLibrary(page);
  await page.setViewportSize({ width: 1280, height: 800 });
  await page.goto("#/search?q=power&kind=feat");
  await waitResults(page, "power");
  const box = page.locator(".publication-groups").getByRole("checkbox", { name: /^Core Rulebook, / });
  await expect(box).toBeVisible();
  await box.evaluate((el) => (el as HTMLElement).focus({ preventScroll: true }));
  await page.evaluate(() => window.scrollTo(0, 700));
  await expect(page.locator(".result-count")).not.toBeInViewport();
  await page.keyboard.press("Space");
  await expect.poll(() => page.url()).toContain("source=core-rulebook");
  await expect(box).toBeChecked();
  await expect(page.locator(".result-count")).toBeInViewport();
  await expect(page.locator(".results .hit").first()).toBeInViewport();
  // The box moves to the head of its group, and again when the counts arrive.
  await expect.poll(() => page.locator(".results li.hit:not(.hit-group) .hit-meta").allTextContents()
    .then((metas) => metas.length > 0 && metas.every((meta) => meta.endsWith("· Core Rulebook")))).toBe(true);
  await expect(box).toBeFocused();
  await expect(box).toBeInViewport();
  // Back undoes the choice at the place that was left.
  await page.goBack();
  await expect(box).not.toBeChecked();
});

installedTest("Publication filter groups publications by product line with Adventures collapsed", async ({ page }) => {
  await installLibrary(page);
  await page.goto("#/search");
  await page.locator("#search-input").fill("fire");
  await waitResults(page, "fire");

  const group = page.locator('.filters .filter-group:has(legend:text-is("Publication"))');
  const tiers = group.locator(".publication-group");
  const summary = group.locator(".publication-summary");
  const tierOrder = ["Rulebooks", "Player Companions", "Campaign Setting", "Adventures", "Other"];
  const shownTiers = () => tiers.evaluateAll((els) => els.map((el) => el.getAttribute("data-tier")));
  const inOrder = (names: (string | null)[]) => {
    const positions = names.map((name) => tierOrder.indexOf(name ?? ""));
    expect(positions.every((position) => position >= 0)).toBe(true);
    expect(positions).toEqual([...positions].sort((a, b) => a - b));
  };

  // Rulebooks lead the list, and the first page still spends the same twelve-publication limit.
  await expect(summary).toHaveText(/Showing 12 of \d+ publications with results/);
  expect((await shownTiers())[0]).toBe("Rulebooks");
  inOrder(await shownTiers());
  await expect(group.locator(".chip")).toHaveCount(12);

  // A group is labelled, and each chip keeps its own name.
  const labelled = await group.locator('.publication-group [role="group"], .publication-group[role="group"]').evaluateAll((els) =>
    els.map((el) => {
      const id = el.getAttribute("aria-labelledby");
      return id ? document.getElementById(id)?.textContent?.trim() : null;
    }),
  );
  expect(labelled.length).toBeGreaterThan(0);
  expect(labelled.every((name) => !!name)).toBe(true);

  // Adventures take no budget, but the heading is there at once. It starts closed and its
  // summary counts the publications with results that it holds.
  const adventures = group.locator('details.publication-group[data-tier="Adventures"]');
  await expect(adventures, "the corpus needs an Adventures publication with results for 'fire'").toHaveCount(1);
  await expect(adventures).not.toHaveAttribute("open", "");
  const adventureTitle = adventures.locator("summary");
  await expect(adventureTitle).toHaveText(/^Adventures \(\d+\)$/);
  const adventureCount = Number((await adventureTitle.innerText()).match(/\((\d+)\)/)![1]);
  await expect(adventures.locator(".chip")).toHaveCount(0);
  expect((await adventureTitle.boundingBox())!.height).toBeGreaterThanOrEqual(44);
  expect(await adventureTitle.evaluate((el) => getComputedStyle(el).borderRadius)).not.toBe("999px");
  expect(await adventureTitle.evaluate((el) => getComputedStyle(el).userSelect)).toBe("none");

  // The summary is keyboard operable. Opening it shows the chips, and choosing one filters the
  // results and keeps the group open after the counts refresh.
  await adventureTitle.focus();
  await page.keyboard.press("Enter");
  await expect(adventures).toHaveAttribute("open", "");
  await expect(adventures.locator(".chip")).toHaveCount(adventureCount);
  const chip = adventures.locator(".chip").first();
  await expect(chip).toBeVisible();
  const label = (await chip.locator("input").getAttribute("aria-label"))!;
  const title = label.replace(/, \d+ entr(y|ies)$/, "");
  const source = corpus.catalog.sources.find((candidate: any) => candidate.title === title);
  expect(source, `catalog source for ${title}`).toBeTruthy();
  await chip.locator("input").click();
  await expect
    .poll(async () => {
      const metas = await page.locator(".results li.hit:not(.hit-group) .hit-meta").allTextContents();
      return metas.length > 0 && metas.every((meta) => meta.endsWith(`· ${title}`));
    })
    .toBe(true);
  await expect(adventures).toHaveAttribute("open", "");
  await expect(adventures.getByRole("checkbox", { name: label, exact: true })).toBeChecked();
  inOrder(await shownTiers());

  // A selected Adventure keeps its group open, even after a reload, and cannot be closed.
  await page.reload();
  await waitResults(page, "fire");
  const reloaded = group.locator('details.publication-group[data-tier="Adventures"]');
  await expect(reloaded).toHaveAttribute("open", "");
  await expect(reloaded.getByRole("checkbox", { name: label, exact: true })).toBeChecked();
  // Count the toggle events, so the wait ends when the close has been seen and answered.
  await reloaded.evaluate((el) => {
    (window as any).__toggles = 0;
    el.addEventListener("toggle", () => (window as any).__toggles++);
  });
  await reloaded.locator("summary").click();
  await expect.poll(() => page.evaluate(() => (window as any).__toggles)).toBeGreaterThan(0);
  await expect(reloaded).toHaveAttribute("open", "");
  const hash = new URL(page.url()).hash;
  expect(new URLSearchParams(hash.split("?")[1] ?? "").getAll("source")).toContain(source.id);
});

installedTest("Publication filter keeps a closed heading with a count for every tier the budget skipped", async ({ page }) => {
  await installLibrary(page);
  await page.goto("#/search");
  await page.locator("#search-input").fill("fire");
  await waitResults(page, "fire");

  const group = page.locator('.filters .filter-group:has(legend:text-is("Publication"))');
  const summary = group.locator(".publication-summary");
  const chips = group.locator(".chip");

  // The twelve slots go to Rulebooks, which keep their chips.
  await expect(summary).toHaveText(/Showing 12 of \d+ publications with results/);
  const total = Number((await summary.innerText()).match(/of (\d+)/)![1]);
  await expect(chips).toHaveCount(12);
  const rulebooks = group.locator('.publication-group[data-tier="Rulebooks"]');
  await expect(rulebooks.locator(".chip")).toHaveCount(12);
  const rulebookTitle = await rulebooks.locator(".publication-group-title").innerText();
  const rulebookTotal = Number(rulebookTitle.match(/^Rulebooks \(12 of (\d+)\)$/)![1]);

  // Every other tier with results is a closed heading with its count, in tier order. Other is
  // present only while a publication outside the three named tiers still matches (the Society
  // scenario moved to Adventures in #159).
  const headings = group.locator("details.publication-group > summary");
  const titles = await headings.allInnerTexts();
  expect(titles.length).toBeGreaterThanOrEqual(3);
  expect(titles[0]).toMatch(/^Player Companions \(\d+\)$/);
  expect(titles[1]).toMatch(/^Campaign Setting \(\d+\)$/);
  expect(titles[2]).toMatch(/^Adventures \(\d+\)$/);
  for (const title of titles.slice(3)) expect(title).toMatch(/^Other \(\d+\)$/);
  const held = titles.map((text) => Number(text.match(/\((\d+)\)/)![1]));
  // The counts reconcile with the summary line: every publication with results is in a group.
  expect(rulebookTotal + held.reduce((sum, n) => sum + n, 0)).toBe(total);
  for (const details of await group.locator("details.publication-group").all()) {
    await expect(details).not.toHaveAttribute("open", "");
    await expect(details.locator(".chip")).toHaveCount(0);
  }
  // Each heading is a labelled group once its chips are listed.
  const companions = group.locator('details.publication-group[data-tier="Player Companions"]');
  const companionCount = held[0];

  // A real click opens the tier and lists all of its publications, with no "Show all".
  await companions.locator("summary").click();
  await expect(companions).toHaveAttribute("open", "");
  await expect(companions.locator(".chip")).toHaveCount(companionCount);
  await expect(summary).toHaveText(`Showing ${12 + companionCount} of ${total} publications with results.`);
  await expect(group.locator("button.publication-more")).toHaveAttribute("aria-expanded", "false");
  const grouped = await companions.locator('[role="group"]').getAttribute("aria-labelledby");
  expect(await page.locator(`#${grouped}`).innerText()).toBe(await companions.locator("summary").innerText());

  // Choosing one of them filters the results, and the tier stays open after the counts refresh.
  const chip = companions.locator(".chip").first();
  const label = (await chip.locator("input").getAttribute("aria-label"))!;
  const title = label.replace(/, \d+ entr(y|ies)$/, "");
  await chip.locator("input").click();
  await expect
    .poll(async () => {
      const metas = await page.locator(".results li.hit:not(.hit-group) .hit-meta").allTextContents();
      return metas.length > 0 && metas.every((meta) => meta.endsWith(`· ${title}`));
    })
    .toBe(true);
  await expect(companions).toHaveAttribute("open", "");
  await expect(companions.locator(".chip")).toHaveCount(companionCount);
  await expect(companions.getByRole("checkbox", { name: label, exact: true })).toBeChecked();

  // "Show all" and the headings do not fight: Show all lists and opens every tier.
  await group.locator("button.publication-more").click();
  await expect(summary).toHaveText(new RegExp(`^Showing all \\d+ publications with results\\.$`));
  for (const details of await group.locator("details.publication-group").all()) {
    await expect(details).toHaveAttribute("open", "");
  }
});

installedTest("The Publication name box opens Adventures for its matches, then returns to the reader's choice", async ({ page }) => {
  await installLibrary(page);
  await page.goto("#/search");
  await page.locator("#search-input").fill("fire");
  await waitResults(page, "fire");

  const group = page.locator('.filters .filter-group:has(legend:text-is("Publication"))');
  const box = group.getByRole("searchbox", { name: "Filter publications by name" });
  const adventures = group.locator('details.publication-group[data-tier="Adventures"]');

  // Adventures have a heading from the first view. Open it once to read a title, then close it,
  // so the reader's stored answer is "closed".
  await expect(adventures).toHaveCount(1);
  await expect(adventures).not.toHaveAttribute("open", "");
  await adventures.locator("summary").click();
  await expect(adventures).toHaveAttribute("open", "");
  const label = (await adventures.locator(".chip input").first().getAttribute("aria-label"))!;
  const title = label.replace(/, \d+ entr(y|ies)$/, "");
  const partial = title.slice(0, Math.min(title.length, 18));
  const match = adventures.getByRole("checkbox", { name: label, exact: true });
  await adventures.locator("summary").click();
  await expect(adventures).not.toHaveAttribute("open", "");

  // Typing a partial title opens Adventures so that the match is visible without a click.
  await box.click();
  await page.keyboard.type(partial);
  await expect(adventures).toHaveAttribute("open", "");
  await expect(match).toBeVisible();

  // Clearing the box returns to the stored choice, which is closed.
  await page.keyboard.press("ControlOrMeta+A");
  await page.keyboard.press("Backspace");
  await expect(box).toHaveValue("");
  await expect(adventures).not.toHaveAttribute("open", "");
  await expect(match).toBeHidden();

  // An Adventures group that the reader opened before typing stays open after the box clears.
  await adventures.locator("summary").click();
  await expect(adventures).toHaveAttribute("open", "");
  await box.click();
  await page.keyboard.type(partial);
  await expect(adventures).toHaveAttribute("open", "");
  await expect(match).toBeVisible();
  await page.keyboard.press("ControlOrMeta+A");
  await page.keyboard.press("Backspace");
  await expect(box).toHaveValue("");
  await expect(adventures).toHaveAttribute("open", "");
  await expect(match).toBeVisible();

  // A close click while the box forces the tier open is not a new choice: it reopens the tier,
  // and clearing the box still returns to the reader's earlier open answer (#141).
  await box.click();
  await page.keyboard.type(partial);
  await expect(adventures).toHaveAttribute("open", "");
  await adventures.locator("summary").click();
  await expect(adventures).toHaveAttribute("open", "");
  await box.click();
  await page.keyboard.press("ControlOrMeta+A");
  await page.keyboard.press("Backspace");
  await expect(box).toHaveValue("");
  await expect(adventures).toHaveAttribute("open", "");
  await expect(match).toBeVisible();
});

installedTest("Equal relevance ranks the Rulebook entry before an Adventure entry", async ({ page }) => {
  // Two entries whose titles share the query word score exactly the same in the compiled
  // library. Their alphabetical order would put the Adventure Path entry first; the product-line
  // tier puts the Rulebook entry first.
  const rulebook = corpusEntry("rule", "Distracting Visitor");
  const adventure = corpusEntry("feat", "Distracting Explosion");
  const category = (entry: any) =>
    corpus.catalog.sources.find((source: any) => source.id === entry.source_ids[0])?.category;
  expect(category(rulebook), "the Rulebook fixture must come from an RPG book").toBe("RPG");
  expect(category(adventure), "the lower-tier fixture must come from an Adventure Path").toBe("Adventure Path");
  expect(adventure.title < rulebook.title, "the fixtures must tie in the opposite of tier order").toBe(true);
  // The tie holds only while the query word is in the titles and nowhere in the bodies. Search
  // matches a document word that starts with the query word, so "distraction" in a body does not
  // count, but "distracting" does: it adds body relevance, and then relevance decides instead of
  // the tier.
  // See also the native pin in crates/search/tests/canonical_ranking.rs.
  for (const entry of [rulebook, adventure]) {
    expect(
      bodyText(entry).toLowerCase(),
      `${entry.title} now has a word starting with "distracting" in its body, so the two no longer tie on relevance. Pick another fixture pair that scores exactly equal.`,
    ).not.toMatch(/\bdistracting/);
  }

  await installLibrary(page);
  await page.goto("#/search");
  await page.locator("#search-input").fill("Distracting");
  await waitResults(page, "Distracting");
  await showAllResults(page);
  const titles = await hitTitles(page);
  expect(titles).toContain(rulebook.title);
  expect(titles).toContain(adventure.title);
  expect(titles.indexOf(rulebook.title)).toBeLessThan(titles.indexOf(adventure.title));
});

test("Leaving Search during a cold index load does not raise a page error", async ({ page }) => {
  await installLibrary(page);
  await page.goto("#/search");
  await page.locator("#search-input").fill("fireball");
  // The query reaches the route after the typing pause, then the search starts reading and
  // decoding search.bin. Leave while that read is in flight; the guard fixture fails the test
  // if the abandoned task touches a disposed value.
  await expect.poll(() => page.url()).toContain("q=fireball");
  await page.goto("#/");
  await expect(page.locator("#home-title")).toBeVisible();
  await page.waitForTimeout(500);
});

installedTest("Chip counts keep their last value while a query is pending", async ({ page }) => {
  await installLibrary(page);
  await page.goto("#/search");
  await page.locator("#search-input").fill("fire");
  await waitResults(page, "fire");
  const countsOf = () =>
    page.evaluate(() => [...document.querySelectorAll(".filters .chip-count, .filters .choice-count")].map((el) => el.textContent));
  const widths = () =>
    page.evaluate(() => [...document.querySelectorAll(".filters .chip")].map((el) => el.getBoundingClientRect().width));
  const before = await countsOf();
  const widthsBefore = await widths();
  expect(before.length).toBeGreaterThan(3);
  expect(before.every((text) => /^[\d,]+$/.test(text ?? ""))).toBe(true);
  // The debounce has not fired yet when this script reads the chips back.
  const during = await page.evaluate(() => {
    const input = document.getElementById("search-input") as HTMLInputElement;
    input.value = "fireb";
    input.dispatchEvent(new Event("input", { bubbles: true }));
    return [...document.querySelectorAll(".filters .chip-count, .filters .choice-count")].map((el) => el.textContent);
  });
  expect(during).toEqual(before);
  await waitResults(page, "fireb");
  // The result region settles before every chip's reactive text is painted; the canonical
  // library has hundreds of chips, so wait for the new numbers instead of one frame.
  await expect.poll(countsOf).not.toEqual(before);
  expect((await widths()).length).toBe(widthsBefore.length);
});

test("The results region reports a finished search only with that search's own hits (#927)", async ({ page }) => {
  await installLibrary(page);
  await page.goto("#/search?q=fir");
  await waitResults(page, "fir");
  const previous = (await hitTitles(page))[0];
  // Read the first hit in the first task in which the region reports the new query as finished.
  const first = await page.evaluate(async () => {
    const region = document.querySelector<HTMLElement>(".results-region")!;
    location.hash = "#/search?q=fireball";
    while (region.dataset.query !== "fireball" || !region.dataset.searchMs) {
      await new Promise(resolve => setTimeout(resolve));
    }
    return region.querySelector(".results .hit-title")?.textContent;
  });
  expect(first).not.toBe(previous);
  expect(first).toBe("Fireball");
});

test("Search operates entirely offline", async ({ page, context, server }) => {
  test.setTimeout(300_000);
  await installLibrary(page);
  await waitControlled(page);
  await goOffline(context, server);
  await waitHomeIdle(page);
  await page.reload();
  await expect(page.locator("#home-title")).toBeVisible();
  await expect(page.locator(".offline-mark")).toBeVisible(); // the offline mark
  await server.clearLog();

  // Results are live: typing is enough, there is no submit.
  const spell = corpusEntry("spell", "Fireball");
  const prefix = spell.title.slice(0, 3).toLowerCase();
  await page.keyboard.press("/");
  await expect(quickField(page)).toBeFocused();
  await page.keyboard.type(prefix);
  await page.keyboard.press("Enter");
  await expect(page.locator(".search-page")).toBeVisible();
  await expect(page.locator("#search-input")).toHaveValue(prefix);
  // The app leaves the caret at the end of the handed-over text; Playwright's own focus in
  // WebKit moves it to the start, so go to the end before typing on.
  await page.locator("#search-input").press("End");
  await page.locator("#search-input").pressSequentially(spell.title.slice(prefix.length).toLowerCase());
  await waitResults(page, spell.title.toLowerCase());
  const titles = await hitTitles(page);
  expect(titles).toContain(spell.title);
  expect(titles.slice(0, 5).some(title => title.toLowerCase().startsWith(prefix))).toBe(true);
  await expect(page.locator(".results .hit-title mark").first()).toBeVisible();
  await expect(page.locator(".result-count")).toHaveAttribute("aria-live", "polite");

  await page.locator("#search-input").fill(spell.title);
  await waitResults(page, spell.title);
  expect((await hitTitles(page))[0]).toBe(spell.title);

  // Filters: choose a school and spell level the compiled data has, then compare the
  // grouped result set with the catalog's own grouping.
  const combinations = new Map<string, { school: string; level: number; titles: Set<string> }>();
  for (const entry of entries) {
    if (entry.kind !== "spell" || !entry.fields?.school) continue;
    for (const level of entry.fields.levels ?? []) {
      const key = `${entry.fields.school}\u0000${level.level}`;
      const group = combinations.get(key) ?? { school: entry.fields.school, level: level.level, titles: new Set() };
      group.titles.add(entry.title);
      combinations.set(key, group);
    }
  }
  const all = [...combinations.values()];
  const usable = all.filter((group) => /^[a-z]+$/.test(group.school));
  const chosen = (usable.filter((group) => group.titles.size <= 60).sort((a, b) => b.titles.size - a.titles.size)[0]
    ?? usable.sort((a, b) => b.titles.size - a.titles.size)[0]);
  const expectedGroups = [...chosen.titles].sort();
  expect(expectedGroups.length).toBeGreaterThan(1);
  await page.goto("#/search");
  await page.locator("#search-input").fill("");
  await (await kindRow(page, "Spells")).check();
  const schoolRow = (await openFacetMenu(page, "School: All schools")).getByRole("checkbox", { name: new RegExp(`^School ${escape(chosen.school)}, `, "i") });
  await expect(schoolRow).toBeVisible();
  await schoolRow.check();
  const levelText = chosen.level === 0 ? "Cantrips" : String(chosen.level);
  const levelRow = (await openFacetMenu(page, "Spell level: All levels")).getByRole("checkbox", { name: new RegExp(`^Spell level ${escape(levelText)}, `) });
  await expect(levelRow).toBeVisible();
  await levelRow.check();
  await expect.poll(() => page.url()).toContain(`spell_level:${chosen.level}`);
  await showAllResults(page);
  await expect(page.locator(".results > .hit")).toHaveCount(expectedGroups.length);
  expect((await page.locator(".results > .hit > .hit-link > .hit-title, .results > .hit > details > summary .hit-title").allInnerTexts()).sort()).toEqual(expectedGroups);
  // One line per result, as for titles above: a grouped title's per-publication rows sit
  // inside a closed <details>, and hidden elements report an empty innerText.
  const metas = await page
    .locator(".results > .hit > .hit-link > .hit-meta, .results > .hit > details > summary .hit-meta")
    .allInnerTexts();
  expect(metas).toHaveLength(expectedGroups.length);
  expect(metas.every((m) => /^Spell/.test(m)), metas.join(" | ")).toBe(true);

  // Speed: the engine's own timing over 20 queries is recorded as an annotation. A shared
  // CI runner is not a latency gate, so only a loose smoke bound is asserted; a p95 near it
  // means the index failed to load or the engine regressed, not that the runner was busy.
  const queries = [
    "fire", "cure light wounds", "grapple", "dragon", "sword", "armor class", "turn undead", "magic missile", "wizard", "bless",
    "invisibility", "potion", "goblin", "attack of opportunity", "ranger", "stealth", "charm", "weapon focus", "fly", "summon",
  ];
  await page.goto("#/search");
  const times: number[] = [];
  for (const query of queries) {
    await page.locator("#search-input").fill(query);
    await waitResults(page, query);
    times.push(Number(await page.locator(".results-region").getAttribute("data-search-ms")));
  }
  expect(times).toHaveLength(20);
  expect(times.every((t) => Number.isFinite(t))).toBe(true);
  const p95 = pct(times, 0.95);
  test.info().annotations.push({ type: "search p95 ms", description: `${p95} (max ${Math.max(...times)})` });
  expect(p95).toBeLessThan(250);

  // Nothing but the browser's own service worker update check (sw.js, refused) reached the server.
  expect((await server.requests()).filter((p) => !p.startsWith("sw.js"))).toEqual([]);
});

// ---- Quick search (#164) -----------------------------------------------------------------

installedTest("The header search icon opens Quick search, Enter shows the results, and there is one field", async ({ page }) => {
  await installLibrary(page);
  await expect(page.locator("#home-title")).toBeVisible();

  // The header offers an icon, not a field, and no search field exists until the layer opens.
  const icon = searchIcon(page);
  await expect(icon).toBeVisible();
  const box = (await icon.boundingBox())!;
  expect(Math.round(box.width)).toBeGreaterThanOrEqual(44);
  expect(Math.round(box.height)).toBeGreaterThanOrEqual(44);
  await expect(page.locator("header.app-header input")).toHaveCount(0);
  await expect(page.locator("input[type=search]:visible")).toHaveCount(0);

  const layer = await openQuickSearch(page);
  await expect(layer).toHaveAttribute("aria-modal", "true");
  await expect(page.locator("input[type=search]:visible")).toHaveCount(1);
  const field = quickField(page);
  await field.fill("grapple");
  await expect(layer.getByRole("button", { name: "Clear search" })).toBeVisible();
  await page.keyboard.press("Enter");
  await waitResults(page, "grapple");
  await expect(quickSearch(page)).toBeHidden();
  expect(page.url()).toContain("#/search?q=grapple");

  // The results page has the same single field, with no second field and no Search button.
  await expect(page.getByRole("searchbox", { name: "Search the rules" })).toHaveCount(1);
  await expect(page.locator("#search-input")).toHaveValue("grapple");
  await expect(page.locator(".search-page button[type=submit]")).toHaveCount(0);
  await expect(page.locator("header.app-header input")).toHaveCount(0);

  // Back from the results is the page that opened the layer, not a hidden layer.
  await page.goBack();
  await expect(page.locator("#home-title")).toBeVisible();
  await expect(quickSearch(page)).toBeHidden();
});

installedTest("Quick search clears with its x and ignores an empty Enter", async ({ page }) => {
  await installLibrary(page);
  const layer = await openQuickSearch(page);
  const field = quickField(page);
  await page.keyboard.press("Enter");
  await expect(layer).toBeVisible();
  expect(page.url()).not.toContain("#/search");
  await field.fill("fire");
  await layer.getByRole("button", { name: "Clear search" }).click();
  await expect(field).toHaveValue("");
  await expect(field).toBeFocused();
  await expect(layer.getByRole("button", { name: "Clear search" })).toHaveCount(0);
});

installedTest("Quick search leaves no stale query in the header after searches and an entry", async ({ page }) => {
  await installLibrary(page);
  await quickSearchFor(page, "wizard discovery");
  for (const query of ["arcane discovery", "ancient red dragon"]) {
    await page.locator("#search-input").fill(query);
    await waitResults(page, query);
  }
  await page.locator(".results .hit-link").first().click();
  await expect(page.locator("h1").first()).toBeVisible();
  await expect(page.locator("header.app-header input")).toHaveCount(0);
  // Opening the layer again starts from an empty field, and Books shows no query either.
  await openQuickSearch(page);
  await expect(quickField(page)).toHaveValue("");
  await closeQuickSearch(page);
  await page.goto("#/books");
  await expect(page.locator("header.app-header input")).toHaveCount(0);
});

installedTest("Cancel, Escape and Back close Quick search on the same page, scroll and focus", async ({ page }) => {
  await installLibrary(page);
  await page.goto("#/books");
  await expect(page.locator(".book-directory-row").first()).toBeVisible();
  await page.evaluate(() => window.scrollTo(0, 600));
  const before = await page.evaluate(() => Math.round(window.scrollY));
  expect(before).toBeGreaterThan(200);
  const url = page.url();

  const closers: [string, () => Promise<void>][] = [
    ["Cancel", async () => { await quickSearch(page).getByRole("button", { name: "Cancel" }).click(); }],
    // With text in the field the first Escape closes the suggestion list, the second the layer.
    ["Escape", async () => { await page.keyboard.press("Escape"); await page.keyboard.press("Escape"); }],
    ["Back", async () => { await page.goBack(); }],
  ];
  for (const [name, close] of closers) {
    const layer = await openQuickSearch(page, { keyboard: true });
    await quickField(page).fill("fire");
    await close();
    await expect(layer, name).toBeHidden();
    expect(page.url(), name).toBe(url);
    expect(await page.evaluate(() => Math.round(window.scrollY)), name).toBe(before);
    await expect(searchIcon(page), name).toBeFocused();
  }
  // Closing three times leaves no layer behind: one Back leaves the page the layer was opened on.
  await page.goBack();
  expect(page.url()).not.toBe(url);
});

installedTest("A typed address closes Quick search, and Back restores the scroll offset and keeps both history fields", async ({ page }) => {
  await installLibrary(page);
  await page.goto("#/books");
  await expect(page.locator(".book-directory-row").first()).toBeVisible();
  await page.evaluate(() => window.scrollTo(0, 600));
  const before = await page.evaluate(() => Math.round(window.scrollY));
  expect(before).toBeGreaterThan(200);
  const booksUrl = page.url();
  const state = () => page.evaluate(() => history.state as { scrollId?: number; quickSearch?: boolean } | null);

  // One entry for Books carries only the scroll id; the entry that Quick search pushes copies it
  // and adds its own flag.
  const first = await state();
  expect(typeof first?.scrollId).toBe("number");
  const layer = await openQuickSearch(page, { keyboard: true });
  const pushed = await state();
  expect(pushed).toEqual({ scrollId: first!.scrollId, quickSearch: true });

  // A typed address (a hash change the layer did not make) closes the layer on the new page.
  await page.evaluate(() => { location.hash = "#/settings"; });
  await expect(page.locator("[data-testid=library-facts]")).toBeVisible();
  await expect(layer).toBeHidden();

  // Back returns to the entry Quick search pushed: Books, at the saved offset, with both fields.
  await page.goBack();
  await expect(page.locator(".book-directory-row").first()).toBeVisible();
  expect(page.url()).toBe(booksUrl);
  await expect(layer).toBeHidden();
  await expect.poll(async () => Math.abs((await page.evaluate(() => Math.round(window.scrollY))) - before)).toBeLessThanOrEqual(2);
  expect(await state()).toEqual({ scrollId: first!.scrollId, quickSearch: true });

  // Back once more is the Books entry under it, with its own field untouched.
  await page.goBack();
  expect(page.url()).toBe(booksUrl);
  expect(await state()).toEqual({ scrollId: first!.scrollId });
  await expect.poll(async () => Math.abs((await page.evaluate(() => Math.round(window.scrollY))) - before)).toBeLessThanOrEqual(2);
});

installedTest("Quick search keeps Tab inside the layer and honors reduced motion", async ({ page }) => {
  await page.emulateMedia({ reducedMotion: "reduce" });
  await installLibrary(page);
  const layer = await openQuickSearch(page);
  await quickField(page).fill("fire");
  expect(await layer.evaluate((el) => getComputedStyle(el).animationName)).toBe("none");
  for (let i = 0; i < 8; i++) {
    await page.keyboard.press("Tab");
    expect(await page.evaluate(() => !!document.activeElement?.closest("dialog.quick-search"))).toBe(true);
  }
  for (let i = 0; i < 8; i++) {
    await page.keyboard.press("Shift+Tab");
    expect(await page.evaluate(() => !!document.activeElement?.closest("dialog.quick-search"))).toBe(true);
  }
});

installedTest("The header icon on the results page focuses its one field", async ({ page }) => {
  await installLibrary(page);
  await page.goto("#/search?q=fire");
  await waitResults(page, "fire");
  await page.locator("#search-input").blur();
  await searchIcon(page).click();
  await expect(page.locator("#search-input")).toBeFocused();
  await expect(quickSearch(page)).toBeHidden();
});

// ---- Quick search suggestions and recent searches (#165) ----------------------------------

installedTest("Quick search suggests entries while typing and opens one from the keyboard", async ({ page }) => {
  await installLibrary(page);
  const spell = corpusEntry("spell", "Fireball");
  const layer = await openQuickSearch(page);
  const field = quickField(page);
  await expect(field).toHaveAttribute("role", "combobox");
  await expect(field).toHaveAccessibleName("Search the rules");
  await field.fill("firebal");

  // The first suggestion is the spell, with its kind and book on a muted line.
  const options = quickOptions(page);
  await expect(options.first().locator(".quick-search-name")).toHaveText(spell.title);
  await expect(options.first().locator(".quick-search-meta")).toHaveText(/^Spell · \S/);
  const count = await options.count();
  expect(count).toBeGreaterThan(1);
  expect(count).toBeLessThanOrEqual(9);
  await expect(options.last()).toHaveText("See all results for “firebal”");
  for (const option of await options.all()) {
    expect(Math.round((await option.boundingBox())!.height)).toBeGreaterThanOrEqual(44);
  }
  await expect(field).toHaveAttribute("aria-expanded", "true");
  await expect(field).not.toHaveAttribute("aria-activedescendant", /./);
  await expect(layer.getByRole("listbox", { name: "Suggestions" })).toBeVisible();

  // `fireb` scores Firebrand and Fireball within one percent of each other; the suggestions
  // break that near tie by the shorter completion, so Fireball is first. `firebrand` is
  // Firebrand. Each step starts from a list with another first row, so a stale list cannot pass.
  const suggested = await suggestionTitles(page);
  expect(suggested[0]).toBe(spell.title);
  await field.fill("firebrand");
  await expect(options.last()).toHaveText("See all results for “firebrand”");
  await expect(options.first().locator(".quick-search-name")).toHaveText("Firebrand");
  await field.fill("fireb");
  await expect(options.last()).toHaveText("See all results for “fireb”");
  await expect(options.first().locator(".quick-search-name")).toHaveText(spell.title);
  await expect(options.first().locator(".quick-search-meta")).toHaveText(/^Spell · \S/);
  // Back to `firebal`: wait until the list no longer holds the Firebrand rows of `fireb`.
  await field.fill("firebal");
  await expect.poll(async () => (await suggestionTitles(page)).includes("Firebrand")).toBe(false);
  await expect(options.first().locator(".quick-search-name")).toHaveText(spell.title);
  await expect(options.last()).toHaveText("See all results for “firebal”");

  // Down highlights the first row and names it through aria-activedescendant.
  await page.keyboard.press("ArrowDown");
  await expect(options.first()).toHaveAttribute("aria-selected", "true");
  const id = await options.first().getAttribute("id");
  await expect(field).toHaveAttribute("aria-activedescendant", id!);
  await page.keyboard.press("ArrowUp");
  await expect(field).not.toHaveAttribute("aria-activedescendant", /./);
  await page.keyboard.press("ArrowUp");
  await expect(options.last()).toHaveAttribute("aria-selected", "true");
  for (let i = 1; i < count; i++) await page.keyboard.press("ArrowUp");
  await expect(options.first()).toHaveAttribute("aria-selected", "true");

  // Enter on a highlighted suggestion opens the entry, and Back returns to the page.
  const home = page.url();
  await page.keyboard.press("Enter");
  await expect(page.getByRole("heading", { level: 1, name: spell.title })).toBeVisible();
  await expect(layer).toBeHidden();
  expect(page.url()).toContain(`#/entry/${spell.id}`);
  await page.goBack();
  expect(page.url()).toBe(home);
});

installedTest("Quick search suggestions match the results page and tap opens an entry", async ({ page }) => {
  await installLibrary(page);
  const layer = await openQuickSearch(page);
  await quickField(page).fill("cure light");
  // Suggestions arrive after a pause in typing; until then only "See all results" is listed.
  await expect(quickOptions(page)).not.toHaveCount(1);
  await expect(quickOptions(page).last()).toHaveText("See all results for “cure light”");
  const suggested = await suggestionTitles(page);
  expect(suggested.length).toBeGreaterThan(0);
  // "See all results" shows the same entries, best first.
  await quickOptions(page).last().click();
  await waitResults(page, "cure light");
  const results = await hitTitles(page);
  expect(results.slice(0, suggested.length)).toEqual(suggested);
  expect(page.url()).toContain("#/search?q=cure%20light");

  // A tap on a suggestion opens the entry.
  await page.goto("#/");
  await openQuickSearch(page);
  await quickField(page).fill("cure light");
  await expect(quickOptions(page)).not.toHaveCount(1);
  const first = suggested[0];
  await quickOptions(page).first().click();
  await expect(page.getByRole("heading", { level: 1, name: first })).toBeVisible();
  await expect(layer).toBeHidden();
});

installedTest("Escape closes the suggestion list first, then Quick search", async ({ page }) => {
  await installLibrary(page);
  const layer = await openQuickSearch(page);
  const field = quickField(page);
  await field.fill("fireb");
  await expect(quickOptions(page).first()).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(layer).toBeVisible();
  await expect(field).toHaveAttribute("aria-expanded", "false");
  await expect(quickOptions(page)).toHaveCount(0);
  // Typing again, or Down, brings the list back.
  await page.keyboard.press("ArrowDown");
  await expect(field).toHaveAttribute("aria-expanded", "true");
  await expect(quickOptions(page).first()).toBeVisible();
  await page.keyboard.press("Escape");
  await page.keyboard.press("Escape");
  await expect(layer).toBeHidden();
});

installedTest("Quick search offers the starter searches until a search is submitted", async ({ page }) => {
  await installLibrary(page);
  const layer = await openQuickSearch(page);
  await expect(layer.getByRole("heading", { name: "Try searching for" })).toBeVisible();
  await expect(quickOptions(page)).toHaveText(["fireball", "grapple", "cure light", "dragon"]);
  await expect(layer.getByRole("button", { name: "Clear", exact: true })).toHaveCount(0);
  await quickOptions(page).filter({ hasText: "grapple" }).click();
  await waitResults(page, "grapple");
  // A starter is a submitted search, so it is remembered.
  await page.goto("#/");
  await openQuickSearch(page);
  await expect(layer.getByRole("heading", { name: "Recent searches" })).toBeVisible();
  await expect(quickOptions(page)).toHaveText(["grapple"]);
});

installedTest("Recent searches persist offline, stay unique and newest first, and can be removed or cleared", async ({ page, context, server }) => {
  await installLibrary(page);
  await waitControlled(page);
  await quickSearchFor(page, "grapple");
  await quickSearchFor(page, "fireball");
  // A search from the results page's own field is remembered too.
  await page.locator("#search-input").fill("dragon");
  await waitResults(page, "dragon");
  await page.locator("#search-input").press("Enter");
  // The same query in another case moves to the front and does not repeat.
  await quickSearchFor(page, "Grapple");

  await goOffline(context, server);
  await page.goto("#/");
  await waitHomeIdle(page);
  await page.reload();
  await expect(page.locator("#home-title")).toBeVisible();
  // Home warms the search index in the background. Reloading while that cache read is in flight
  // stops the page under it, which WebKit reports as the page error "Context is stopped". The app
  // marks the end of the read with `data-index-ready` for exactly this wait.
  await waitHomeIdle(page);
  const layer = await openQuickSearch(page);
  await expect(layer.getByRole("heading", { name: "Recent searches" })).toBeVisible();
  await expect(quickOptions(page)).toHaveText(["Grapple", "dragon", "fireball"]);

  // Remove one with its own button; the field keeps focus.
  await layer.getByRole("button", { name: "Remove “dragon” from recent searches" }).click();
  await expect(quickOptions(page)).toHaveText(["Grapple", "fireball"]);
  await expect(quickField(page)).toBeFocused();

  // The first Down lands on the Tools row. It is not a recent search, so Delete
  // leaves it and every other row alone.
  await page.keyboard.press("ArrowDown");
  await expect(quickAllOptions(page).first()).toHaveAttribute("aria-selected", "true");
  await page.keyboard.press("Delete");
  await expect(quickAllOptions(page).first()).toContainText("Tools");
  await expect(quickOptions(page)).toHaveText(["Grapple", "fireball"]);
  await expect(quickAllOptions(page).first()).toHaveAttribute("aria-selected", "true");
  // A highlighted recent search is forgotten with Delete.
  await page.keyboard.press("ArrowDown");
  await page.keyboard.press("ArrowDown");
  await page.keyboard.press("Delete");
  await expect(quickOptions(page)).toHaveText(["Grapple"]);

  // The list survives closing and a reload, then Clear removes everything.
  await page.keyboard.press("Escape");
  await expect(layer).toBeHidden();
  await page.reload();
  await expect(page.locator("#home-title")).toBeVisible();
  await waitHomeIdle(page);
  await openQuickSearch(page);
  await expect(quickOptions(page)).toHaveText(["Grapple"]);
  await layer.getByRole("button", { name: "Clear", exact: true }).click();
  await expect(layer.getByRole("heading", { name: "Try searching for" })).toBeVisible();
  await expect(quickOptions(page)).toHaveText(["fireball", "grapple", "cure light", "dragon"]);

  // Tapping a recent search runs it.
  await closeQuickSearch(page);
  await quickSearchFor(page, "wizard");
  await page.goto("#/");
  await openQuickSearch(page);
  await quickOptions(page).first().click();
  await waitResults(page, "wizard");
  // The search was written to storage; read it back so no write is still in flight when the
  // test ends (WebKit reports "Context is stopped" for one that is).
  await page.goto("#/");
  await openQuickSearch(page);
  await expect(quickOptions(page)).toHaveText(["wizard"]);
  await page.keyboard.press("Escape");
  await expect(layer).toBeHidden();
});

// ---- Recently viewed in Quick search (#356) ----------------------------------------------

/** Active spell stubs with distinct titles, ready to be seeded as visits. */
const activeSpells = activeStubs
  .filter((entry: any) => entry.kind === "spell" && memberBooks(entry).length === 1)
  .filter((entry: any, i: number, all: any[]) => all.findIndex((c) => c.title === entry.title) === i);
const activeVisits = activeSpells.slice(0, 2).map((entry: any) => ({ id: entry.id as string, title: entry.title as string }));

installedTest("Quick search shows Recent searches above Recently viewed, with the Continue row first, and the keyboard crosses both groups", async ({ page }) => {
  await installLibrary(page);
  const visit = activeVisits[0];
  const source = activeSpells.find((stub: any) => stub.id === visit.id)!.source as string;
  const bookTitle = corpus.catalog.sources.find((s: any) => s.id === source)!.title as string;
  await seedHome(page, {
    recents: activeVisits,
    continuePoints: [{ source, entry_id: visit.id, read_at: 1 }],
  });
  await quickSearchFor(page, "grapple");
  await page.goto("#/");
  await waitHomeIdle(page);
  const layer = await openQuickSearch(page);
  await expect(layer.getByRole("heading", { name: "Recent searches" })).toBeVisible();
  await expect(layer.getByRole("heading", { name: "Recently viewed" })).toBeVisible();
  const recent = quickGroup(page, "Recent searches");
  const viewed = quickGroup(page, "Recently viewed");
  await expect(recent).toHaveText(["grapple"]);
  await expect(viewed.first().locator(".quick-search-name")).toHaveText(`Continue ${bookTitle}`);
  await expect(viewed.first().locator(".quick-search-meta")).toHaveText(visit.title);
  // Recent searches come first, and the Continue row leads Recently viewed.
  const recentTop = (await recent.first().boundingBox())!.y;
  const viewedTop = (await viewed.first().boundingBox())!.y;
  expect(recentTop).toBeLessThan(viewedTop);

  // The Tools row leads the list, so the first Down lands on it. Down then crosses from
  // the recent searches into Recently viewed; Up returns.
  await page.keyboard.press("ArrowDown");
  await expect(quickAllOptions(page).first()).toHaveAttribute("aria-selected", "true");
  await page.keyboard.press("ArrowDown");
  await expect(recent.first()).toHaveAttribute("aria-selected", "true");
  await page.keyboard.press("ArrowDown");
  await expect(viewed.first()).toHaveAttribute("aria-selected", "true");
  await page.keyboard.press("ArrowUp");
  await expect(recent.first()).toHaveAttribute("aria-selected", "true");

  // Enter opens the focused row, and the Continue row keeps the book context.
  await page.keyboard.press("ArrowDown");
  await page.keyboard.press("Enter");
  await expect(page.getByRole("heading", { level: 1, name: visit.title })).toBeVisible();
  await expect(page).toHaveURL(new RegExp(`[?&]book=${source}`));
});

installedTest("Recently viewed shows five rows, expands with Show more, removes one visit, and clears itself", async ({ page }) => {
  await installLibrary(page);
  expect(activeSpells.length).toBeGreaterThanOrEqual(12);
  const visits = activeSpells.slice(0, 12).map((entry: any) => ({ id: entry.id as string, title: entry.title as string }));
  await seedHome(page, { recents: visits });
  await quickSearchFor(page, "grapple");
  await page.goto("#/");
  await waitHomeIdle(page);
  const layer = await openQuickSearch(page);
  const viewed = quickGroup(page, "Recently viewed");
  await expect(viewed).toHaveCount(5);
  const more = layer.getByRole("button", { name: "Show more (7)" });
  await expect(more).toHaveAttribute("aria-expanded", "false");
  await expect(more).toHaveAttribute("aria-controls", "quick-search-list-viewed");
  await more.click();
  await expect(viewed).toHaveCount(12);
  await expect(layer.getByRole("status").filter({ hasText: "Showing all 12 recently viewed entries" })).toHaveCount(1);
  await layer.getByRole("button", { name: "Show fewer" }).click();
  await expect(viewed).toHaveCount(5);

  // A single visit goes with its own remove button, like a recent search. The group is folded
  // again, so it still shows five rows, drawn from the remaining visits.
  await layer.getByRole("button", { name: `Remove “${visits[0].title}” from recently viewed` }).click();
  await expect(viewed).toHaveCount(5);
  await expect(
    viewed.locator(".quick-search-name").filter({ hasText: new RegExp(`^${escape(visits[0].title)}$`) }),
  ).toHaveCount(0);
  await expect.poll(() => storedRecentCount(page)).toBe(11);

  // Clear next to the Recently viewed heading empties that group only.
  await layer
    .locator(".quick-search-heading-row", { hasText: "Recently viewed" })
    .getByRole("button", { name: "Clear", exact: true })
    .click();
  await expect(page.getByRole("heading", { name: "Recently viewed" })).toHaveCount(0);
  await expect(layer.getByRole("heading", { name: "Recent searches" })).toBeVisible();
  await expect(quickGroup(page, "Recent searches")).toHaveText(["grapple"]);
  await expect.poll(() => storedRecentCount(page)).toBe(0);
});

installedTest("Quick search lists own only options, take one name, and the field names only lists that exist (#12)", async ({ page }) => {
  await installLibrary(page);
  const visits = activeSpells.slice(0, 3).map((entry: any) => ({ id: entry.id as string, title: entry.title as string }));
  await seedHome(page, { recents: visits });
  await quickSearchFor(page, "grapple");
  await page.goto("#/");
  await waitHomeIdle(page);
  const layer = await openQuickSearch(page);
  const field = quickField(page);

  // The layer reloads the recent searches on every open, so it first shows Starters and then
  // Recent searches (the "grapple" search above). Read aria-controls only after that swap: wait
  // for the Recent searches list, then for an attribute whose every id is a list in the page.
  await expect(layer.getByRole("listbox", { name: "Recent searches" })).toBeVisible();
  const settled = async () => {
    const ids = ((await field.getAttribute("aria-controls")) ?? "").split(" ").filter(Boolean);
    const present = await page.evaluate(
      (list) => list.filter((id) => document.getElementById(id) !== null).length,
      ids,
    );
    return { ids, missing: ids.length - present };
  };
  await expect.poll(async () => (await settled()).missing, { message: "every id in aria-controls is a list" }).toBe(0);
  const controls = (await settled()).ids;
  expect(controls.length).toBeGreaterThanOrEqual(2);
  for (const id of controls) await expect(page.locator(`[id="${id}"]`)).toHaveCount(1);
  expect(controls).toContain("quick-search-list-viewed");

  // A listbox owns options only: no button inside, and the name comes from the heading alone.
  const lists = layer.getByRole("listbox");
  const names = await lists.evaluateAll((nodes) => nodes.map((node) => ({
    label: node.getAttribute("aria-label"),
    labelledby: node.getAttribute("aria-labelledby"),
    foreign: node.querySelectorAll("button, a, input, [role=button]").length,
    options: node.querySelectorAll("[role=option]").length,
    items: node.querySelectorAll("li").length,
  })));
  expect(names.length).toBeGreaterThanOrEqual(2);
  for (const list of names) {
    expect(list.label).toBeNull();
    expect(list.labelledby).toBeTruthy();
    expect(list.foreign).toBe(0);
    expect(list.options).toBe(list.items);
  }
  const viewed = layer.getByRole("listbox", { name: "Recently viewed" });
  await expect(viewed).toMatchAriaSnapshot(
    visits.map((visit) => `- option /${escape(visit.title)}/`).join("\n"),
  );

  // The remove button stays level with its row, and it works by keyboard.
  const row = viewed.getByRole("option").first();
  const remove = layer.getByRole("button", { name: `Remove “${visits[0].title}” from recently viewed` });
  // Level means the two share a vertical centre. The 44 px button can be a fraction of a pixel
  // taller than a one-line row, so compare centres, not edges. Read both in one step: the layer
  // can still move between two, which then looks like an offset.
  const offLevel = await remove.evaluate((button, row) => {
    const centre = (el: Element) => { const box = el.getBoundingClientRect(); return box.y + box.height / 2; };
    return Math.abs(centre(button) - centre(row!));
  }, await row.elementHandle());
  expect(offLevel).toBeLessThanOrEqual(2);
  await remove.focus();
  await page.keyboard.press("Enter");
  await expect(viewed.getByRole("option")).toHaveCount(visits.length - 1);
  await expect(field).toBeFocused();

  // Delete on the highlighted row does the same.
  await page.keyboard.press("ArrowDown");
  await page.keyboard.press("ArrowDown");
  await page.keyboard.press("ArrowDown");
  await expect(viewed.getByRole("option").first()).toHaveAttribute("aria-selected", "true");
  await page.keyboard.press("Delete");
  await expect(viewed.getByRole("option")).toHaveCount(visits.length - 2);

  // With suggestions shown the field names that list. Folded by Escape, or closed, it names none.
  await field.fill("grapple");
  await expect(field).toHaveAttribute("aria-controls", "quick-search-list-suggestions");
  await expect(page.locator("#quick-search-list-suggestions")).toHaveCount(1);
  await page.keyboard.press("Escape");
  await expect(layer).toBeVisible();
  await expect(field).not.toHaveAttribute("aria-controls");
  await page.keyboard.press("Escape");
  await expect(layer).toBeHidden();
  await expect(page.locator("#quick-search-input")).not.toHaveAttribute("aria-controls");
});

installedTest("Recently viewed hides a missing entry and an entry from an inactive book", async ({ page }) => {
  await installLibrary(page);
  const visit = activeVisits[1];
  const source = activeSpells.find((stub: any) => stub.id === visit.id)!.source as string;
  const book = corpus.catalog.sources.find((s: any) => s.id === source)!;
  await page.goto("#/books/manage");
  await openBookGroups(page);
  const toggle = page
    .locator(`.book-directory-item[data-book-id="${source}"]`)
    .getByRole("checkbox", { name: `Active ${book.title}`, exact: true });
  await toggle.uncheck();
  await expect(toggle).not.toBeChecked();

  await seedHome(page, {
    recents: [
      { id: "missing-source/old", title: "Gone Rule" },
      { id: visit.id, title: visit.title },
    ],
  });
  await openQuickSearch(page);
  // Both stored ids are hidden: one is unknown, the other belongs to a book that is off.
  await expect(page.getByRole("heading", { name: "Recently viewed" })).toHaveCount(0);
  await expect(page.locator(".quick-search-name", { hasText: "Gone Rule" })).toHaveCount(0);
  await expect(page.locator(".quick-search-name", { hasText: visit.title })).toHaveCount(0);
});

installedTest("Recently viewed resolves a stored legacy id through the alias map", async ({ page }) => {
  await installLibrary(page);
  const legacy = aliasOf("ref/tech-misc/silverdisk");
  const target = corpus.entries.get(legacy.target);
  expect(target, "the alias target is in the compiled corpus").toBeTruthy();
  await seedHome(page, {
    recents: [
      { id: legacy.old, title: "Silverdisk" },
      { id: "missing-source/old", title: "Gone Rule" },
    ],
  });
  await openQuickSearch(page);
  const viewed = quickGroup(page, "Recently viewed");
  // The legacy id and its saved title resolve to the kept entry; the unknown id is dropped.
  await expect(viewed).toHaveCount(1);
  await expect(viewed.first().locator(".quick-search-name")).toHaveText(target!.title);
  // The row opens the canonical entry, not the legacy id.
  await viewed.first().click();
  await expect(page).toHaveURL(new RegExp(`#/entry/${escape(legacy.target)}$`));
  await expect(page.getByRole("heading", { level: 1, name: target!.title })).toBeVisible();
});

installedTest("The highlight is dropped when the suggestions change under it", async ({ page }) => {
  await installLibrary(page);
  await openQuickSearch(page);
  const field = quickField(page);
  const options = quickOptions(page);
  await field.fill("fire");
  await expect(options.first()).toBeVisible();
  // Move the highlight to the last row while the lookup for the new text is still pending
  // (suggestions wait for a pause in typing), so the rows change under it.
  await field.fill("fireball trap");
  for (let i = 0; i < 12; i++) await page.keyboard.press("ArrowDown");
  await expect(options.last()).toHaveText("See all results for “fireball trap”");
  await expect(options.first().locator(".quick-search-name")).toHaveText(/^Fireball Trap/);
  // Whatever happened in between, the field never names a row that is not in the list.
  const named = await field.getAttribute("aria-activedescendant");
  if (named) await expect(page.locator(`#${named}`)).toHaveCount(1);
  // Typing clears the highlight, and with none Enter searches the text rather than a row.
  await field.fill("fireball trap");
  await expect(field).not.toHaveAttribute("aria-activedescendant", /./);
  await page.keyboard.press("Enter");
  await waitResults(page, "fireball trap");
});

installedTest("Suggestions are announced only while the list is open, and the icon only promises a dialog where it opens one", async ({ page }) => {
  await installLibrary(page);
  await expect(searchIcon(page)).toHaveAttribute("aria-haspopup", "dialog");
  const layer = await openQuickSearch(page);
  const status = layer.getByRole("status");
  await quickField(page).fill("fireb");
  await expect(status).toHaveText(/^\d+ suggestions?$/);
  await page.keyboard.press("Escape");
  await expect(quickField(page)).toHaveAttribute("aria-expanded", "false");
  await expect(status).toHaveText("");
  await page.keyboard.press("ArrowDown");
  await expect(status).toHaveText(/^\d+ suggestions?$/);
  await page.keyboard.press("Enter");
  await page.goto("#/search?q=fire");
  await waitResults(page, "fire");
  await expect(searchIcon(page)).not.toHaveAttribute("aria-haspopup", /./);
});

// ---- Scoped Quick search from a list page (#193) -----------------------------------------

/**
 * A word that is in a few feat titles and in many titles of other kinds, so a feat-only search
 * and an everything search return visibly different lists.
 */
function sharedWord(): string {
  const wordsOf = (title: string) => new Set(title.toLowerCase().split(/[^a-z]+/).filter((word) => word.length >= 5));
  const feats = new Map<string, number>();
  const others = new Map<string, number>();
  for (const entry of entries) {
    for (const word of wordsOf(entry.title)) {
      const into = entry.kind === "feat" ? feats : others;
      into.set(word, (into.get(word) ?? 0) + 1);
    }
  }
  const candidates = [...feats.entries()]
    .filter(([word, n]) => n <= 3 && (others.get(word) ?? 0) >= 12)
    .sort((a, b) => (others.get(b[0]) ?? 0) - (others.get(a[0]) ?? 0));
  if (!candidates.length) throw new Error("The compiled corpus has no word shared by a few feats and many other entries.");
  return candidates[0][0];
}

const scopePill = (page: Page, name = "Feats") => page.getByRole("button", { name: `Remove scope: ${name}`, exact: true });

installedTest("The header icon on a list page opens Quick search scoped to that kind, and one tap removes the scope", async ({ page }) => {
  await installLibrary(page);
  const word = sharedWord();
  await page.goto("#/browse/kind/feat");
  await expect(page.getByRole("heading", { level: 1, name: "Feats" })).toBeVisible();

  const layer = await openQuickSearch(page);
  const field = quickField(page);
  await expect(field).toHaveAttribute("placeholder", "Search feats");
  await expect(field).toHaveAttribute("aria-label", "Search feats");
  const pill = scopePill(page);
  await expect(pill).toBeVisible();
  await expect(layer.getByRole("group", { name: "Search scope" })).toContainText("Feats");
  const box = (await pill.boundingBox())!;
  expect(Math.round(box.height)).toBeGreaterThanOrEqual(44);
  expect(Math.round(box.width)).toBeGreaterThanOrEqual(44);

  // The suggestions honor the scope: every row is a feat.
  await field.fill(word);
  await expect(quickOptions(page).last()).toHaveText(`See all results for “${word}”`);
  await expect.poll(async () => (await suggestionTitles(page)).length).toBeGreaterThan(0);
  const metas = await layer.locator('[role="option"]:not(.quick-search-all) .quick-search-meta').allInnerTexts();
  expect(metas.length).toBeGreaterThan(0);
  for (const meta of metas) expect(meta).toMatch(/^Feat · /);

  // Removing the scope keeps the text, returns focus to the field, and widens the suggestions.
  await pill.click();
  await expect(pill).toHaveCount(0);
  await expect(field).toHaveValue(word);
  await expect(field).toBeFocused();
  await expect(field).toHaveAttribute("placeholder", "Search the rules");
  await expect(field).toHaveAttribute("aria-label", "Search the rules");
  await expect.poll(async () =>
    (await layer.locator('[role="option"]:not(.quick-search-all) .quick-search-meta').allInnerTexts()).some((meta) => !meta.startsWith("Feat · ")),
  ).toBe(true);

  // Enter now searches everything.
  await page.keyboard.press("Enter");
  await waitResults(page, word);
  expect(page.url()).not.toContain("kind=");
  await expect(scopePill(page)).toHaveCount(0);
  await expect.poll(async () => (await page.locator(".results .hit-meta").allInnerTexts()).some((meta) => !meta.startsWith("Feat"))).toBe(true);
});

installedTest("Enter in a scoped Quick search keeps the scope on the results page, where it can be removed", async ({ page }) => {
  await installLibrary(page);
  const word = sharedWord();
  await page.goto("#/browse/kind/feat");
  await openQuickSearch(page);
  await quickField(page).fill(word);
  await page.keyboard.press("Enter");
  await waitResults(page, word);
  await expect(quickSearch(page)).toBeHidden();
  expect(page.url()).toContain(`#/search?q=${word}&kind=feat`);

  // Every result is a feat, the scope shows, and the Feats choice is pressed.
  const metas = await page.locator(".results .hit-meta").allInnerTexts();
  expect(metas.length).toBeGreaterThan(0);
  for (const meta of metas) expect(meta).toMatch(/^Feat/);
  const pill = scopePill(page);
  await expect(pill).toBeVisible();
  await expect(page.getByRole("button", { name: "Feats", exact: true })).toHaveAttribute("aria-pressed", "true");
  await expect(page.locator(".search-page").getByRole("button", { name: /^Remove scope/ })).toHaveCount(1);

  // One tap removes it: the text stays, the URL loses the kind, and the results widen.
  await pill.click();
  await expect(pill).toHaveCount(0);
  await expect.poll(() => new URL(page.url()).hash).toBe(`#/search?q=${word}`);
  await waitResults(page, word);
  await expect(page.locator("#search-input")).toHaveValue(word);
  await expect(page.getByRole("button", { name: "All entries", exact: true })).toHaveAttribute("aria-pressed", "true");
  await expect(page.getByRole("button", { name: "All entries", exact: true })).toBeFocused();
  await expect.poll(async () => (await page.locator(".results .hit-meta").allInnerTexts()).some((meta) => !meta.startsWith("Feat"))).toBe(true);
});

installedTest("A scope that the Feats choice does not offer still shows and removes on the results page", async ({ page }) => {
  await installLibrary(page);
  await page.goto("#/browse/kind/trait");
  const layer = await openQuickSearch(page);
  await expect(quickField(page)).toHaveAttribute("placeholder", "Search traits");
  await expect(scopePill(page, "Traits")).toBeVisible();
  await layer.getByRole("button", { name: "Remove scope: Traits" }).click();
  await expect(scopePill(page, "Traits")).toHaveCount(0);
  await closeQuickSearch(page);

  await page.goto("#/search?q=bully&kind=trait");
  await waitResults(page, "bully");
  await expect(scopePill(page, "Traits")).toBeVisible();
  await scopePill(page, "Traits").click();
  await expect.poll(() => new URL(page.url()).hash).toBe("#/search?q=bully");
});

installedTest("Back to results gives the focus to the rule that was opened, though its link was completed after the row", async ({ page }) => {
  await installLibrary(page);
  await page.goto("#/search?q=dragon&kind=rule");
  await waitResults(page, "dragon");
  // The row comes first. A link to a heading key is the one that the text of the rule completed.
  const completed = page.locator(".results .hit-link[href*='?a=sec-']:visible").first();
  await expect(completed).toBeVisible();
  const id = (await completed.getAttribute("id"))!;
  await completed.focus();
  await page.keyboard.press("Enter");
  await expect(page.locator("article h1")).toBeVisible();
  await page.goBack();
  await waitResults(page, "dragon");
  await expect(page.locator(`[id="${id}"]`)).toBeFocused();
});

installedTest("Back from a scoped search returns to the list, and the scope follows the page, not a memory", async ({ page }) => {
  await installLibrary(page);
  await page.goto("#/browse/kind/feat");
  const listHash = new URL(page.url()).hash;
  const layer = await openQuickSearch(page);
  await quickField(page).fill("grapple");
  await page.keyboard.press("Enter");
  await waitResults(page, "grapple");
  await page.goBack();
  await expect.poll(() => new URL(page.url()).hash).toBe(listHash);
  await expect(layer).toBeHidden();

  // Escape closes the layer on the same list page; the scope is read again at the next opening.
  await openQuickSearch(page);
  await expect(scopePill(page)).toBeVisible();
  await closeQuickSearch(page);
  expect(new URL(page.url()).hash).toBe(listHash);
  await page.goto("#/");
  await openQuickSearch(page);
  await expect(scopePill(page)).toHaveCount(0);
  await expect(quickSearch(page).getByRole("group", { name: "Search scope" })).toHaveCount(0);
  await expect(quickField(page)).toHaveAttribute("placeholder", "Search the rules");
  // Outside a list page a search is unscoped.
  await quickField(page).fill("grapple");
  await page.keyboard.press("Enter");
  await waitResults(page, "grapple");
  expect(page.url()).not.toContain("kind=");
});

installedTest("The / shortcut on a list page opens the same scoped Quick search", async ({ page }) => {
  await installLibrary(page);
  await page.goto("#/browse/kind/spell");
  await expect(page.getByRole("heading", { level: 1, name: "Spells" })).toBeVisible();
  await page.locator("main").focus();
  await page.keyboard.press("/");
  await expect(quickSearch(page)).toBeVisible();
  await expect(scopePill(page, "Spells")).toBeVisible();
  await expect(quickField(page)).toHaveAttribute("placeholder", "Search spells");
});

installedTest("On a filtered feat list Quick search is scoped to the facet, and the results line names the scope", async ({ page }) => {
  await installLibrary(page);
  await page.goto("#/browse/kind/feat?facet=feat_type:Combat");
  await expect(page.getByRole("button", { name: "Type: Combat" })).toBeVisible();
  const layer = await openQuickSearch(page);
  await expect(quickField(page)).toHaveAttribute("placeholder", "Search Combat feats");
  await expect(quickField(page)).toHaveAttribute("aria-label", "Search Combat feats");
  await expect(scopePill(page, "Combat feats")).toBeVisible();
  await quickField(page).fill("grapple");
  await page.keyboard.press("Enter");
  await waitResults(page, "grapple");
  expect(new URL(page.url()).hash).toBe("#/search?q=grapple&kind=feat&facet=feat_type:Combat");

  // The status line says where the results are from, and one control widens it to the kind.
  const status = page.locator(".result-count");
  await expect(status).toHaveText(/^(Top [\d,]+ of )?[\d,]+ results? in Combat feats.* · Show all feats/);
  await expect(status.getByRole("button", { name: "Show all feats" })).toBeVisible();
  await status.getByRole("button", { name: "Show all feats" }).click();
  await expect.poll(() => new URL(page.url()).hash).toBe("#/search?q=grapple&kind=feat");
  await waitResults(page, "grapple");
  // A kind alone has nothing to widen: the line names the scope and offers no Show all.
  await expect(status).toHaveText(/^(Top [\d,]+ of )?[\d,]+ results? in Feats(?!.*Show all)/);
  await expect(status.getByRole("button")).toHaveCount(0);
  await expect(page.getByRole("button", { name: "Feats", exact: true })).toHaveAttribute("aria-pressed", "true");
  await expect(layer).toBeHidden();
});

installedTest("A class-option group is a scope like any facet: the pill, the suggestions and the results address keep it", async ({ page }) => {
  await installLibrary(page);
  await page.goto("#/browse/kind/class_option?facet=group:rage-power");
  const line = page.locator("main .list-count");
  await expect(line).toHaveText(/^[\d,]+ of [\d,]+ class options · Show all$/);
  const layer = await openQuickSearch(page);
  await expect(quickField(page)).toHaveAttribute("placeholder", "Search Rage powers");
  await expect(scopePill(page, "Rage powers")).toBeVisible();

  // Every suggestion in the scope is a rage power.
  await quickField(page).fill("strength");
  await expect(quickOptions(page).last()).toHaveText("See all results for “strength”");
  await expect.poll(async () => (await suggestionTitles(page)).length).toBeGreaterThan(0);
  const metas = await layer.locator('[role="option"]:not(.quick-search-all) .quick-search-meta').allInnerTexts();
  expect(metas.length).toBeGreaterThan(0);
  for (const meta of metas) expect(meta).toMatch(/^Rage power/);

  await page.keyboard.press("Enter");
  await waitResults(page, "strength");
  const hash = new URL(page.url()).hash;
  expect(hash).toContain("kind=class_option");
  expect(hash).toContain("facet=group:rage-power");
  await expect(page.locator(".result-count")).toHaveText(/^(Top [\d,]+ of )?[\d,]+ results? in Rage powers.* · Show all class options/);
  await expect(scopePill(page, "Rage powers")).toBeVisible();
  // The filter panel (the sidebar on a desktop) offers the group of the kind.
  await expect(page.locator(".filters").getByRole("button", { name: /^Group: Rage power/i })).toBeVisible();
});

installedTest("A recent search remembers its scope: the row shows it, tapping restores it, and the same words in another scope are another row", async ({ page }) => {
  await installLibrary(page);
  await waitControlled(page);
  // "grapple" in Combat feats, in Feats, and everywhere.
  await page.goto("#/browse/kind/feat?facet=feat_type:Combat");
  await expect(page.getByRole("button", { name: "Type: Combat" })).toBeEnabled();
  await openQuickSearch(page);
  await quickField(page).fill("grapple");
  await page.keyboard.press("Enter");
  await waitResults(page, "grapple");
  await page.goto("#/browse/kind/feat");
  await openQuickSearch(page);
  await quickField(page).fill("grapple");
  await page.keyboard.press("Enter");
  await waitResults(page, "grapple");
  await quickSearchFor(page, "grapple");
  await page.goto("#/");
  await waitHomeIdle(page);
  await page.reload();
  const layer = await openQuickSearch(page);
  await expect(layer.getByRole("heading", { name: "Recent searches" })).toBeVisible();
  await expect(quickOptions(page)).toHaveCount(3);
  const rows = await quickOptions(page).evaluateAll((els) => els.map((el) => ({
    name: el.querySelector(".quick-search-name")?.textContent,
    scope: el.querySelector(".quick-search-meta")?.textContent ?? null,
  })));
  expect(rows).toEqual([
    { name: "grapple", scope: null },
    { name: "grapple", scope: "Feats" },
    { name: "grapple", scope: "Combat feats" },
  ]);

  // Tapping the scoped row opens the results in that scope, from a page that has none.
  await quickOptions(page).nth(2).click();
  await waitResults(page, "grapple");
  expect(new URL(page.url()).hash).toBe("#/search?q=grapple&kind=feat&facet=feat_type:Combat");
  await expect(scopePill(page, "Combat feats")).toBeVisible();
  // It moved to the front; the three rows stay three.
  await page.goto("#/");
  await openQuickSearch(page);
  await expect(quickOptions(page)).toHaveCount(3);
  await expect(quickOptions(page).first().locator(".quick-search-meta")).toHaveText("Combat feats");
  // Removing one takes out that scope only.
  await layer.getByRole("button", { name: "Remove “grapple in Feats” from recent searches" }).click();
  await expect(quickOptions(page)).toHaveCount(2);
  await page.keyboard.press("Escape");
  await expect(layer).toBeHidden();
});

installedTest("An inactive first source is replaced by the active book that still shows the entry", async ({ page }) => {
  const sourceTitle = (id: string) =>
    corpus.catalog.sources.find((source: any) => source.id === id)?.title as string | undefined;
  // An entry printed in exactly two books: the second is the one that stays on.
  const candidate = entries.find((entry: any) => {
    const stub = corpus.catalog.entries.find((row: any) => row.id === entry.id);
    const members = stub ? memberBooks(stub) : [];
    return members.length === 2 && members.every((id) => sourceTitle(id));
  });
  expect(candidate, "an entry printed in two books").toBeTruthy();
  const entry = candidate!;
  const [first, owner] = memberBooks(corpus.catalog.entries.find((row: any) => row.id === entry.id)!);
  const firstTitle = sourceTitle(first)!;
  const ownerTitle = sourceTitle(owner)!;

  await installLibrary(page);
  await page.goto("#/search");
  await page.locator("#search-input").fill(entry.title);
  await waitResults(page, entry.title);
  await showAllResults(page);
  // Exact id (or id plus an anchor): a nested add-on such as `<id>/mythic` shares the prefix.
  const row = page.locator(`.results a.hit-link[href="#/entry/${entry.id}"], .results a.hit-link[href^="#/entry/${entry.id}#"]`).first();
  await expect(row).toBeVisible();
  // With every book active the compiler's first source still names the entry.
  await expect(row.locator(".hit-meta")).toHaveText(new RegExp(`· ${escape(firstTitle)}$`));

  // Turning off only the first book leaves the second active, so the entry stays visible and
  // its label must name the active book instead.
  await page.goto("#/books/manage");
  await openBookGroups(page);
  const toggle = page.locator(`.book-directory-item[data-book-id="${first}"]`)
    .getByRole("checkbox", { name: `Active ${firstTitle}`, exact: true });
  await toggle.uncheck();
  await expect(toggle).not.toBeChecked();

  await page.goto("#/search");
  await page.locator("#search-input").fill(entry.title);
  await waitResults(page, entry.title);
  await showAllResults(page);
  const updated = page.locator(`.results a.hit-link[href^="#/entry/${entry.id}"]`).first();
  await expect(updated.locator(".hit-meta")).toHaveText(new RegExp(`· ${escape(ownerTitle)}$`));
  await updated.click();
  // Name the book link instead of counting links: racial traits and archetypes put their parent
  // before the book in the metadata line (#574).
  await expect(page.locator(".entry-meta").getByRole("link", { name: ownerTitle, exact: true })).toBeVisible();

  // Quick search suggestions use the same rule as the result rows.
  await page.goto("#/");
  const layer = await openQuickSearch(page);
  await layer.getByRole("combobox", { name: "Search the rules" }).fill(entry.title);
  const metas = layer.locator('[role="option"] .quick-search-meta');
  await expect.poll(async () => (await metas.allInnerTexts()).some((line) => line.endsWith(` · ${ownerTitle}`))).toBe(true);
  await page.keyboard.press("Escape");
});

installedTest("With no active books, hidden matches follow filters, paging and query changes", async ({ page }) => {
  await installLibrary(page);
  await waitHomeIdle(page);
  await writeMeta(page, "disabled_books", bookSources());
  await page.reload();
  await page.goto("#/search?q=fire");
  await waitResults(page, "fire");
  const hits = page.locator(".results > .hit");
  await expect(hits).toHaveCount(0);
  await page.getByRole("button", { name: "Show inactive matches" }).click();
  await expect(hits).toHaveCount(50);
  await page.getByRole("button", { name: "Show more results" }).click();
  await expect(page.locator(".results > .inactive-hit")).toHaveCount(100);
  await page.locator(".scope-choice", { hasText: "Spells" }).click();
  await expect(hits).toHaveCount(50);
  await expect(hits.first()).toContainText("Inactive");
  await expect(page.getByRole("button", { name: "Hide inactive matches" })).toBeVisible();
  await page.locator("#search-input").fill("ice");
  await waitResults(page, "ice");
  await expect(hits).toHaveCount(0);
  await expect(page.getByRole("button", { name: "Show inactive matches" })).toBeVisible();
});

async function captureInactive(page: Page, surface: string) {
  if (!process.env.PR_SHOTS) return;
  for (const width of [390, 1280]) {
    await page.setViewportSize({ width, height: 844 });
    const rows = surface === "results" ? ".results > .inactive-hit" : ".quick-search-row.inactive-hit";
    await page.locator(rows).first().evaluate(el => el.scrollIntoView({ block: "center" }));
    for (const colorScheme of ["light", "dark"] as const) {
      await page.emulateMedia({ colorScheme });
      await page.screenshot({ path: `${process.env.PR_SHOTS}/${surface}-${width}-${colorScheme}.png` });
      expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(width);
    }
  }
}

installedTest("Search and Quick search reveal hidden matches without changing saved books", async ({ page }) => {
  // The corpus merged the separate "Ancient Red Dragon" into its Bestiary twin.
  const dragon = corpusEntry("creature", "Dragon, Chromatic, Red, Ancient");
  const bookId = dragon.source_ids[0];
  const book = corpus.catalog.sources.find((source: any) => source.id === bookId)!;
  expect(book, "the dragon's placement book is in the catalog").toBeTruthy();

  await installLibrary(page);
  await page.goto("#/books/manage");
  await openBookGroups(page);
  const toggle = page.locator(`.book-directory-item[data-book-id="${bookId}"]`)
    .getByRole("checkbox", { name: `Active ${book.title}`, exact: true });
  await toggle.uncheck();
  await expect(toggle).not.toBeChecked();

  await page.goto("#/search");
  await page.locator("#search-input").fill("ancient red dragon");
  await waitResults(page, "ancient red dragon");
  const hint = page.locator(".inactive-books-hint");
  await expect(hint).toBeVisible();
  await expect(hint).toContainText(`inactive books (${book.title}`);
  const saved = await storedMeta(page, "disabled_books");
  expect(saved).toContain(bookId);
  const action = hint.getByRole("button", { name: /^(Show|Hide) inactive matches$/ });
  const result = page.locator(`.results a[href="#/entry/${dragon.id}"]`);
  await expect(result).toHaveCount(0);
  const active = await hitTitles(page);
  await action.press("Enter");
  await expect(action).toBeFocused();
  await expect(result).toContainText(`${book.title} · Inactive`);
  expect((await hitTitles(page)).slice(0, active.length)).toEqual(active);
  await expect(action).toHaveAccessibleName("Hide inactive matches");
  await action.press("Space");
  await expect(result).toHaveCount(0);
  await action.click();
  await expect(result).toBeVisible();
  await captureInactive(page, "results");
  await result.click();
  await expect(page.locator(".disabled-book-notice")).toBeVisible();
  expect(await storedMeta(page, "disabled_books")).toEqual(saved);

  await waitControlled(page);
  await page.context().setOffline(true);
  await page.reload();
  await expect(page.locator(".disabled-book-notice")).toBeVisible();
  await page.goto("#/");
  const layer = await openQuickSearch(page, { keyboard: true });
  const field = quickField(page);
  await field.fill("ancient red dragon");
  const show = layer.getByRole("button", { name: /^Show (1 match|([\d,]+ )?matches) from inactive books$/ });
  // The active suggestions come first; the action follows them (#917).
  const rowTop = (await layer.getByRole("option").first().boundingBox())!.y;
  expect((await show.boundingBox())!.y).toBeGreaterThan(rowTop);
  await show.press("Enter");
  const option = layer.getByRole("option").filter({ hasText: dragon.title });
  await expect(option).toContainText(`${book.title} · Inactive`);
  await expect(field).toBeFocused();
  await captureInactive(page, "quick");
  await layer.getByRole("button", { name: "Hide matches from inactive books" }).press("Enter");
  await expect(option).toHaveCount(0);
  await show.click();
  await expect(option).toBeVisible();
  await field.fill("fire");
  // "fire" matches more than one lookup reads, so the label gives no number.
  await expect(show).toHaveText("Show matches from inactive books");
  await expect(layer.locator(".inactive-hit")).toHaveCount(0);
  await field.fill("ancient red dragon");
  await show.click();
  await expect(option).toBeVisible();
  const index = await option.evaluate(el => [...document.querySelectorAll('dialog [role="option"]')].indexOf(el));
  expect(index).toBeGreaterThanOrEqual(0);
  for (let i = 0; i <= index; i++) await field.press("ArrowDown");
  await expect(option).toHaveAttribute("aria-selected", "true");
  await field.press("Enter");
  await expect(layer).toBeHidden();
  await expect(page.locator(".disabled-book-notice")).toBeVisible();
  expect(await storedMeta(page, "disabled_books")).toEqual(saved);
});

installedTest("A book section result opens its chapter page at the section and Back returns", async ({ page }) => {
  // A rule section that a chapter page lists, in a book that is active by default.
  const kinds = new Map<string, string>(corpus.catalog.entries.map((stub: any) => [stub.id, stub.kind]));
  // The row is named by its entry, so the address survives a pin that moves rows (#546). An
  // entry that appears twice in a chapter would take a numbered anchor, so the fixture avoids it.
  const slug = (text: string) => text.toLowerCase().replace(/[^a-z0-9]+/g, "-").replace(/^-+|-+$/g, "");
  const occurrences = (node: any, entry: string): number =>
    (node.entry === entry ? 1 : 0) +
    (node.children ?? []).reduce((sum: number, child: any) => sum + occurrences(child, entry), 0);
  const fixture = bookTrees()
    .map((book) => {
      const chapters = listedChapters(book);
      const ids = chapterIds(book);
      for (const [chapterIndex, chapter] of chapters.entries()) {
        for (const [childIndex, child] of (chapter.node.children ?? []).entries()) {
          if (
            child.entry &&
            !child.anchor &&
            occurrences(chapter.node, child.entry) === 1 &&
            kinds.get(child.entry) === "rule" &&
            child.title.length >= 8 &&
            !child.title.includes("?")
          ) {
            return {
              book,
              chapter,
              chapterId: ids[chapterIndex].id,
              child,
              childPath: [...chapter.path, childIndex],
            };
          }
        }
      }
      return undefined;
    })
    .find((row) => row && !thirdParty.has(row.book.source));
  expect(fixture, "the corpus needs a listed rule section in a default-active book").toBeTruthy();

  await installLibrary(page);
  const query = fixture!.child.title;
  const anchor = `row-${slug(fixture!.child.entry)}`;
  await page.goto("#/search");
  await page.locator("#search-input").fill(query);
  await expect(page.locator(".results-region")).toHaveAttribute("data-query", query);
  await expect(page.locator(".results-region")).toHaveAttribute("data-search-ms", /.+/);

  // The section is its own result, behind the folded Book sections row, and names its book.
  const sections = page.getByTestId("book-sections");
  await expect(sections).toBeVisible();
  const fold = sections.locator("summary");
  await expect(fold).toContainText("Book sections");
  await expect(fold).toContainText(/\d+ match(es)?/);
  await expect(sections.locator("a.section-hit-link").first()).toBeHidden();
  await fold.click();
  await expect(page).toHaveURL(/sections=1/);
  const link = sections.locator("a.section-hit-link", { hasText: query }).first();
  await expect(link).toContainText(fixture!.book.title);
  await expect(link).toHaveAttribute(
    "href",
    `#/browse/book/${fixture!.book.source}/${fixture!.chapterId}?a=${anchor}`,
  );

  await link.click();
  await expect(page.getByTestId("chapter-title")).toBeVisible();
  await expect(page).toHaveURL(
    new RegExp(`#/browse/book/${escape(fixture!.book.source)}/${escape(fixture!.chapterId)}\\?a=${anchor}`),
  );
  await expect(page.locator(`#${anchor}`)).toBeInViewport();

  // Back returns to the results with the row still open, so the next section is one tap away.
  await page.goBack();
  await expect(page.locator("#search-input")).toHaveValue(query);
  await expect(sections).toBeVisible();
  await expect(sections.locator("summary")).toContainText(/\d+ match(es)?/);
  await expect(page.locator(".section-fold")).toHaveAttribute("open", /.*/);
  await expect(link).toBeVisible();
});

installedTest("A saved book section address from before stable anchors opens the section it named (#546)", async ({ page }) => {
  // Corpus v0.1.31 numbered the rows of a chapter page by position (`toc-2-26`), and later pins
  // inserted and removed rows ahead of them, so read by position the same address opens another
  // row. The library keeps a table of the published addresses, so each opens the row it was saved
  // for, as a stable address. The cases come from that table and the compiled books, not from
  // one book's rows, because a pin that drops an entry from a book (as v0.1.46 did for Ranger
  // and Rogue in Blood of the Beast) must not turn this into a test of that book (#461).
  const moved = remappedAddress();
  const gone = goneAddress();

  await installLibrary(page);
  // A published row that is still in its chapter, in another place now: the address is rewritten
  // to the stable one, and the row is on screen.
  await page.goto(`#/browse/book/${moved.source}/${moved.chapterId}?a=${moved.anchor}`);
  await expect(page.getByTestId("chapter-title")).toBeVisible();
  await expect(page).toHaveURL(new RegExp(`\\?a=${escape(moved.stable)}$`));
  await expect(page.locator(`#${moved.stable}`)).toContainText(moved.title!);
  await expect(page.locator(`#${moved.stable}`)).toBeInViewport();

  // A published row that the book no longer prints has no section to open, so the address opens
  // the chapter and leaves no dead anchor behind.
  await page.goto(`#/browse/book/${gone.source}/${gone.chapterId}?a=${gone.anchor}`);
  await expect(page.getByTestId("chapter-title")).toBeVisible();
  await expect(page).toHaveURL(new RegExp(`/${escape(gone.chapterId)}$`));
  await expect(page.locator(`#${gone.stable}`)).toHaveCount(0);

  // An address that no published tree made opens the chapter, with no dead anchor left over.
  await page.goto(`#/browse/book/${moved.source}/${moved.chapterId}?a=toc-2-999`);
  await expect(page.getByTestId("chapter-title")).toBeVisible();
  await expect(page).toHaveURL(new RegExp(`/${escape(moved.chapterId)}$`));
});

installedTest("A saved `?c=` address of a book section opens the row it named (#550)", async ({ page }) => {
  // `?c=2.26` named a row of the old contents list by its place in the tree. Later pins moved other
  // rows in front of it, so read by position the address marks another row. The library keeps the
  // table of published addresses, so the old address opens the row it was saved for, and is
  // rewritten to the chapter page at that row, in the stable form that later pins do not move. The cases come from that table and
  // the compiled books, so a pin that drops the entry from its book does not break the test (#461).
  const moved = remappedAddress();
  const gone = goneAddress();

  await installLibrary(page);
  const marked = page.locator(".book-rows [aria-current='location']");
  const row = page.locator(`#${moved.stable}`);
  const chapterPage = new RegExp(`#/browse/book/${escape(moved.source)}/${escape(moved.chapterId)}\\?a=${escape(moved.stable)}$`);
  await page.goto(`#/browse/book/${moved.source}?c=${moved.contents}`);
  await expect(page).toHaveURL(chapterPage);
  await expect(row).toContainText(moved.title!);
  await expect(row).toBeInViewport();

  // The stable `?c=` address opens the same row.
  await page.goto("#/books");
  await page.goto(`#/browse/book/${moved.source}?c=~${moved.chapterId}&a=${moved.stable}`);
  await expect(page).toHaveURL(chapterPage);
  await expect(row).toBeInViewport();

  // A chapter row keeps its chapter, whatever its place now is.
  await page.goto(`#/browse/book/${moved.source}?c=${moved.contents.split(".")[0]}`);
  await expect(page).toHaveURL(new RegExp(`\\?c=~${escape(moved.chapterId)}$`));
  await expect(marked).toHaveCount(1);

  // A published row that the book no longer prints opens the book, with nothing marked.
  await page.goto(`#/browse/book/${gone.source}?c=${gone.contents}`);
  await expect(page.locator(".book-rows a").first()).toBeVisible();
  await expect(page).toHaveURL(new RegExp(`${escape(gone.source)}$`));
  await expect(marked).toHaveCount(0);

  // So does an address that no published tree made.
  await page.goto(`#/browse/book/${moved.source}?c=2.999`);
  await expect(page.locator(".book-rows a").first()).toBeVisible();
  await expect(page).toHaveURL(new RegExp(`${escape(moved.source)}$`));
  await expect(marked).toHaveCount(0);
});

installedTest("A query that matches only book sections lists them open, with the count and the cap", async ({ page }) => {
  // A section title that no entry's title or text contains, so the results hold sections alone.
  const entryText = [...corpus.entries.values()]
    .map((entry: any) => `${entry.title} ${JSON.stringify(entry.body ?? "")}`.toLowerCase())
    .join("\n");
  let query: string | undefined;
  const walk = (node: any) => {
    const word = node.title.toLowerCase();
    if (!query && !node.entry && /^[a-z]{6,}$/.test(word) && !entryText.includes(word)) query = node.title;
    for (const child of node.children ?? []) walk(child);
  };
  for (const book of bookTrees()) for (const chapter of book.chapters) walk(chapter);
  expect(query, "the corpus needs a section title that no entry mentions").toBeTruthy();

  await installLibrary(page);
  await page.goto(`#/search?q=${encodeURIComponent(query!)}`);
  // `waitResults` waits for an entry row, and this query has none.
  await expect(page.locator(".results-region")).toHaveAttribute("data-query", query!);
  await expect(page.getByTestId("book-sections")).toBeVisible();
  await expect(page.locator(".result-count")).toContainText("No entry results");
  await expect(page.locator(".results > .hit")).toHaveCount(0);

  // Nothing sits below the sections, so they are listed open, under a heading that reads like
  // the folded row (a separator between the words and the count).
  const sections = page.getByTestId("book-sections");
  await expect(sections.locator("details")).toHaveCount(0);
  const heading = sections.getByRole("heading", { level: 2 });
  await expect(heading).toHaveText(/^Book sections · [\d,]+ (match|matches)$/);
  const total = Number((await heading.innerText()).match(/· ([\d,]+)/)![1].replace(/,/g, ""));
  expect(total, "the fixture needs more matches than the list shows").toBeGreaterThan(8);
  await expect(sections.locator("a.section-hit-link")).toHaveCount(8);
  await expect(sections.locator(".section-results-note")).toHaveText(
    `Top 8 of ${total.toLocaleString("en-US")} book sections. Refine the search to see the rest.`,
  );
  await expect(sections.locator("a.section-hit-link").first()).toBeVisible();
});

installedTest("A former catch-all rule is found by exact title and opens", async ({ page }) => {
  await installLibrary(page);
  // The corpus used to place this rule only in the catch-all chapter of Mythic Adventures.
  const rule = corpusEntry("rule", "What is Mythic?");
  await page.goto(`#/search?q=${encodeURIComponent(rule.title)}`);
  await waitResults(page, rule.title);
  const hit = page.locator(`.results a.hit-link[href="#/entry/${rule.id}"], .results a.hit-link[href^="#/entry/${rule.id}?"]`).first();
  await expect(hit).toContainText(rule.title);
  await hit.click();
  await expect(page.getByRole("heading", { level: 1, name: rule.title })).toBeVisible();
});

installedTest("Desktop results page: the sidebar stays open, there is no Filters button, and the scope row is one row", async ({ page }) => {
  await installLibrary(page);
  await page.goto("#/search?q=fireball");
  await waitResults(page, "fireball");
  expect(page.viewportSize()!.width).toBeGreaterThanOrEqual(1024);

  // Results are live: no Search button beside the field.
  await expect(page.locator(".search-form button:not(.search-clear)")).toHaveCount(0);
  // The sidebar is always open, so the compact Filters button is hidden.
  await expect(page.locator(".filters-toggle")).toBeHidden();
  await expect(page.locator("#filters-panel")).toBeVisible();
  await expect(page.locator(".filters .filter-group").first()).toBeVisible();

  // The quick kinds sit in one row of 44 px pills with the check on the selected one.
  const pills = page.locator(".search-scopes .scope-choice");
  await expect(pills).toHaveCount(4);
  const tops = await pills.evaluateAll((els) => els.map((el) => Math.round(el.getBoundingClientRect().top)));
  expect(new Set(tops).size).toBe(1);
  await expect(page.getByRole("button", { name: "All entries", exact: true })).toHaveAttribute("aria-pressed", "true");

  // Choosing a kind from the row filters the results and the sidebar shows the same choice.
  await page.getByRole("button", { name: "Spells", exact: true }).click();
  await expect(page.getByRole("button", { name: "Spells", exact: true })).toHaveAttribute("aria-pressed", "true");
  await expect(await kindRow(page, "Spells")).toBeChecked();
  await expect(page.locator("#filters-panel")).toBeVisible();
});

// ---- Did you mean (#166) -----------------------------------------------------------------

installedTest("A misspelled query offers one correction, and tapping it finds Magic Missile in the same scope", async ({ page }) => {
  await installLibrary(page);
  // Before the correction: the typed query finds no entry named Magic Missile.
  await page.goto("#/search?q=magic%20missle&kind=spell");
  await waitResults(page, "magic missle");
  expect(await hitTitles(page)).not.toContain("Magic Missile");
  const hint = page.getByTestId("did-you-mean");
  await expect(hint).toHaveText("Did you mean magic missile?");
  // The correction is a link, not a pill: underlined accent text with no border.
  const link = hint.getByRole("link", { name: "magic missile" });
  // The correction replaces the generic advice's "Check the spelling"; a miss with no near
  // name keeps it.
  await expect(page.locator(".empty")).not.toContainText("Check the spelling");
  await expect(page.locator(".empty")).toContainText("Use fewer words, or clear a filter.");
  // The word pair is one line of text, so the 44 px target is the link's hit area (DESIGN.md):
  // the pseudo-element is 44 px high, and a point 21 px above or below the line still hits it.
  const target = await link.evaluate((el) => {
    const box = el.getBoundingClientRect();
    const x = box.left + box.width / 2;
    const y = box.top + box.height / 2;
    const hit = (dy: number) => document.elementFromPoint(x, y + dy)?.closest("a") === el;
    return {
      height: parseFloat(getComputedStyle(el, "::after").height),
      above: hit(-21),
      below: hit(21),
    };
  });
  expect(target.height).toBeGreaterThanOrEqual(44);
  expect(target.above).toBe(true);
  expect(target.below).toBe(true);
  await expect(link).toHaveCSS("text-decoration-line", "underline");
  await expect(link).toHaveCSS("border-top-width", "0px");

  // Tapping runs the corrected query and keeps the Spells scope.
  await link.click();
  await waitResults(page, "magic missile");
  expect(new URL(page.url()).hash).toBe("#/search?q=magic%20missile&kind=spell");
  await expect(page.locator("#search-input")).toHaveValue("magic missile");
  expect(await hitTitles(page)).toContain("Magic Missile");
  await expect(page.getByRole("button", { name: "Spells", exact: true })).toHaveAttribute("aria-pressed", "true");
  // The corrected query is strong, so no second correction follows it.
  await expect(page.getByTestId("did-you-mean")).toHaveCount(0);

  // A miss that has no near name keeps the generic advice and shows no correction.
  await page.goto("#/search?q=zzzzqqqq");
  await waitResults(page, "zzzzqqqq");
  await expect(page.getByTestId("did-you-mean")).toHaveCount(0);
  await expect(page.locator(".empty")).toContainText("Check the spelling, or use fewer words.");

  // Queries that find results, and a word that is spelled right, get none.
  for (const text of ["fireball", "magic", "firebal"]) {
    await page.goto(`#/search?q=${encodeURIComponent(text)}`);
    await waitResults(page, text);
    await expect(page.getByTestId("did-you-mean")).toHaveCount(0);
  }
});

installedTest("Quick search offers the same correction as a row, and tapping it opens the corrected results", async ({ page }) => {
  await installLibrary(page);
  await page.goto("#/browse/kind/spell");
  await openQuickSearch(page);
  await quickField(page).fill("magic missle");
  const row = quickSearch(page).getByRole("option", { name: "Did you mean magic missile?" });
  await expect(row).toBeVisible();
  // The row leads the "See all" row, and is not counted as an entry suggestion.
  await expect(quickOptions(page).last()).toHaveText(/See all results for/);
  expect(await suggestionTitles(page)).not.toContain("Did you mean magic missile?");
  await row.click();
  await waitResults(page, "magic missile");
  expect(new URL(page.url()).hash).toContain("q=magic%20missile");
  expect(new URL(page.url()).hash).toContain("kind=spell");
  expect(await hitTitles(page)).toContain("Magic Missile");

  // A query with real suggestions offers no row.
  await page.goto("#/");
  await openQuickSearch(page);
  await quickField(page).fill("fireball");
  await expect(quickOptions(page).first()).toBeVisible();
  await expect(quickSearch(page).getByRole("option", { name: /^Did you mean/ })).toHaveCount(0);
});

installedTest("A weak query that still finds a few entries shows the correction above them", async ({ page }) => {
  await installLibrary(page);
  // "sprit summoner" matches one or two entries by body text only, none named for it.
  await page.goto("#/search?q=sprit%20summoner");
  await waitResults(page, "sprit summoner");
  const hint = page.getByTestId("did-you-mean");
  await expect(hint).toHaveText("Did you mean spirit summoner?");
  expect(await page.locator(".results > .hit").count()).toBeGreaterThan(0);
  expect(await page.locator(".results > .hit").count()).toBeLessThanOrEqual(3);
  // The hint comes before the list in the page, not after it.
  const above = await hint.evaluate((el) => {
    const list = document.querySelector(".results")!;
    return !!(el.compareDocumentPosition(list) & Node.DOCUMENT_POSITION_FOLLOWING);
  });
  expect(above).toBe(true);
  // No generic advice box is shown while there are results.
  await expect(page.locator(".empty")).toHaveCount(0);

  await hint.getByRole("link", { name: "spirit summoner" }).click();
  await waitResults(page, "spirit summoner");
  await expect(page.getByTestId("did-you-mean")).toHaveCount(0);
  expect(await page.locator(".results > .hit").count()).toBeGreaterThan(0);
});

/** Turns every book off but the Core Rulebook, so most matches are hidden. */
async function onlyCoreRulebook(page: Page) {
  await installLibrary(page);
  await page.goto("#/");
  await waitHomeIdle(page);
  await writeMeta(page, "disabled_books", bookSources().filter((id) => id !== "core-rulebook"));
  await page.reload();
}

installedTest("Publication filter stays named above the results of a new query, and one tap removes it (#974)", async ({ page }) => {
  const core = corpus.catalog.sources.find((source: any) => source.id === "core-rulebook")!;
  const sources = () => new URLSearchParams(new URL(page.url()).hash.split("?")[1] ?? "").getAll("source");
  await installLibrary(page);
  await page.goto("#/search?q=fireball&source=core-rulebook");
  await waitResults(page, "fireball");
  const pill = page.locator(".search-page").getByRole("button", { name: `Remove filter: ${core.title}`, exact: true });
  await expect(pill).toBeVisible();
  await expect(page.locator(".result-count")).toContainText(`in ${core.title}`);

  // A new query and "All entries" both keep the publication, and the page still names it.
  await page.locator("#search-input").fill("cure");
  await waitResults(page, "cure");
  await page.locator("#scope-all").click();
  expect(sources()).toEqual(["core-rulebook"]);
  await expect(pill).toBeVisible();
  await pill.click();
  await expect(pill).toHaveCount(0);
  await expect(page.locator("#scope-all")).toBeFocused();
  await expect.poll(sources).toEqual([]);

  // A phone types the curly apostrophe; the name box folds it as the search does (#975).
  await waitResults(page, "cure");
  const group = page.locator('.filters .filter-group:has(legend:text-is("Publication"))');
  await group.getByRole("searchbox", { name: "Filter publications by name" }).fill("adventurer\u2019s");
  await expect(group.locator(".chip").first()).toContainText("Adventurer");

  // Escape in the results field keeps the query. The clear button is the way to drop it.
  await page.locator("#search-input").press("Escape");
  await expect(page.locator("#search-input")).toHaveValue("cure");
  expect(new URL(page.url()).hash).toContain("q=cure");
});

installedTest("The line for hidden matches says that more books hold some (#974)", async ({ page }) => {
  await onlyCoreRulebook(page);
  await page.goto("#/search?q=fireball");
  await waitResults(page, "fireball");
  await expect(page.locator(".inactive-books-hint")).toContainText(/matches in inactive books \(.+ and [\d,]+ others\)\./);
  const group = page.locator('.filters .filter-group:has(legend:text-is("Publication"))');
  await group.getByRole("searchbox", { name: "Filter publications by name" }).fill("zzzz");
  await expect(group.locator(".publication-summary")).toHaveText("No publication in your active results matches “zzzz”.");
});

installedTest("Quick search opens a rule at the section that its row names (#974)", async ({ page }) => {
  await installLibrary(page);
  await page.goto("#/");
  await openQuickSearch(page);
  await quickField(page).fill("flaming burst");
  await quickOptions(page).filter({ hasText: "Rule — Flaming Burst" }).first().click();
  await expect(quickSearch(page)).toBeHidden();
  await expect(page.locator("main").getByRole("heading", { name: /^Flaming Burst/i }).first()).toBeInViewport();
  expect(await page.evaluate(() => window.scrollY)).toBeGreaterThan(0);
});

installedTest("Quick search says when nothing matches, and Escape returns focus to the field (#974)", async ({ page }) => {
  await onlyCoreRulebook(page);
  await waitHomeIdle(page);
  const layer = await openQuickSearch(page);
  const field = quickField(page);
  await field.fill("xyzzyq");
  await expect(layer.getByText("No matches.", { exact: true })).toBeVisible();

  // Escape folds the list that holds the focused button, so the focus goes back to the field.
  await field.fill("fireball");
  const show = layer.getByRole("button", { name: /^Show .*from inactive books$/ });
  await show.focus();
  await page.keyboard.press("Escape");
  await expect(layer).toBeVisible();
  await expect(show).toHaveCount(0);
  await expect(field).toBeFocused();
});

installedTest("A scope without a match offers the kind that has an entry of the typed name first (#974)", async ({ page }) => {
  await installLibrary(page);
  await page.goto("#/search?q=spring%20attack&kind=haunt");
  await waitResults(page, "spring attack");
  await expect(page.getByTestId("empty-recovery").getByRole("link").first()).toHaveText(/^[\d,]+ Feat$/);
});

installedTest("One name typed as two words gets a correction, although other entries match (#975)", async ({ page }) => {
  await installLibrary(page);
  await page.goto("#/search?q=long%20sword");
  await waitResults(page, "long sword");
  expect(await page.locator(".results > .hit").count()).toBeGreaterThan(3);
  await expect(page.getByTestId("did-you-mean")).toHaveText("Did you mean longsword?");
});

installedTest("Equal relevance puts the latest printing of a rule first in its result group (#619)", async ({ page }) => {
  const group = latestPrintingGroup(corpus, thirdParty);
  expect(group, "the library must keep one rule in several books of one product line, with distinct dates").toBeTruthy();
  const { stubs, newest } = group;
  const title = newest.title as string;
  await installLibrary(page);
  await page.goto(`#/search?q=${encodeURIComponent(title)}&kind=${newest.kind}`);
  await waitResults(page, title);
  const fold = page.locator(".results > .hit-group").filter({ has: page.locator(`a[href="#/entry/${newest.id}"]`) });
  await expect(fold).toHaveCount(1);
  await fold.locator("summary").press("Enter");
  const listed = await fold.locator("ul a.hit-link").evaluateAll((links) => links.map((link) => link.getAttribute("href")));
  const ids = stubs.map((stub: any) => `#/entry/${stub.id}`);
  for (const id of ids) expect(listed).toContain(id);
  // Within the fold the printings run newest first: the lead row is the one whose books are newest.
  const wanted = [...stubs]
    .sort((a: any, b: any) => {
      const date = (stub: any) =>
        memberBooks(stub)
          .map((book) => corpus.catalog.sources.find((source: any) => source.id === book)?.publication_date)
          .filter((value: any) => !!value)
          .sort()
          .at(-1) as string;
      return date(b).localeCompare(date(a));
    })
    .map((stub: any) => `#/entry/${stub.id}`);
  expect(listed.filter((href) => ids.includes(href!))).toEqual(wanted);
  expect(listed[0]).toBe(`#/entry/${newest.id}`);
});

installedTest("Desktop results page shows facet tags, zero-result recovery, keyboard navigation, and Quick search highlights (#794)", async ({ page }) => {
  await installLibrary(page);
  await page.goto("#/");
  await openQuickSearch(page);
  await quickField(page).fill("fireball");
  await expect(quickOptions(page).first().locator(".quick-search-name mark")).toBeVisible();

  await page.goto("#/search?q=fireball&kind=spell");
  await waitResults(page, "fireball");
  // The tags name a spell level, and a match in a title keeps the color of the title (#986).
  await expect(page.locator(".results .hit-tags .hit-tag").first()).toBeVisible();
  await expect(page.locator(".results .hit-tag").filter({ hasText: /^Level [1-9]$/ }).first()).toBeVisible();
  await expect(page.locator(".results .hit-tag").filter({ hasText: /^\d+$/ })).toHaveCount(0);
  for (const colorScheme of ["light", "dark"] as const) {
    await page.emulateMedia({ colorScheme });
    const contrast = await page.locator(".results .hit-title mark").first().evaluate((mark) => {
      const parts = (color: string) => color.match(/[\d.]+/g)!.slice(0, 3).map(Number);
      const luminance = (color: string) => {
        const [r, g, b] = parts(color).map((value) => {
          const c = value / 255;
          return c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4;
        });
        return 0.2126 * r + 0.7152 * g + 0.0722 * b;
      };
      const css = getComputedStyle(mark);
      const [low, high] = [luminance(css.color), luminance(css.backgroundColor)].sort((a, b) => a - b);
      return { ratio: (high + 0.05) / (low + 0.05), same: css.color === getComputedStyle(mark.parentElement!).color };
    });
    expect(contrast.same, colorScheme).toBe(true);
    expect(contrast.ratio, colorScheme).toBeGreaterThanOrEqual(4.5);
  }

  // ArrowDown from #search-input moves focus into .results .hit-link, and ArrowUp returns.
  await page.locator("#search-input").focus();
  await page.keyboard.press("ArrowDown");
  await expect(page.locator(".results .hit-link").first()).toBeFocused();
  await page.keyboard.press("ArrowUp");
  await expect(page.locator("#search-input")).toBeFocused();

  // Zero-result filtered search offers one-click kind recovery chips backed by FilterCounts.
  await page.goto("#/search?q=fireball&kind=haunt");
  await waitResults(page, "fireball");
  const recovery = page.getByTestId("empty-recovery");
  await expect(recovery).toBeVisible();
  await expect(recovery.getByRole("link", { name: /\d+ Creature/ })).toBeVisible();
  await recovery.getByRole("link", { name: "All entries" }).click();
  await expect(page.locator(".results > .hit").first()).toBeVisible();
});

installedTest("Offline hidden matches beyond page one and inactive notices at 390px", async ({ page }) => {
  await checkInactiveResults(page, 390);
});

installedTest("Offline hidden matches beyond page one and inactive notices at 1280px", async ({ page }) => {
  await checkInactiveResults(page, 1280);
});

async function checkInactiveResults(page: Page, width: number) {
  await page.setViewportSize({ width, height: 844 });
  await installLibrary(page);
  await waitHomeIdle(page);
  await writeMeta(page, "disabled_books", ["core-rulebook", "advanced-class-origins"]);
  await waitControlled(page);
  await page.context().setOffline(true);
  await page.reload();
  const capture = async (surface: string) => {
    if (!process.env.PR_SHOTS) return;
    for (const colorScheme of ["light", "dark"] as const) {
      await page.emulateMedia({ colorScheme });
      await page.screenshot({ path: `${process.env.PR_SHOTS}/${surface}-${width}-${colorScheme}.png` });
      expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(width);
    }
  };
  const saved = await storedMeta(page, "disabled_books");
  await page.goto("#/search?q=magic%20missile");
  await waitResults(page, "magic missile");
  const active = await hitTitles(page);
  expect(active).toHaveLength(50);
  const show = page.getByRole("button", { name: "Show inactive matches" });
  const hide = page.getByRole("button", { name: "Hide inactive matches" });
  const missile = page.locator('.results a[href="#/entry/ref/spell/magic-missile"]');
  await show.press("Enter");
  await expect(hide).toBeFocused();
  const more = page.getByRole("button", { name: "Show more results" });
  const jump = page.getByRole("button", { name: "Jump to inactive matches" });
  await expect(missile).toContainText("Core Rulebook · Inactive");
  expect((await hitTitles(page)).slice(0, 50)).toEqual(active);
  await page.keyboard.press("Tab");
  await expect(jump).toBeFocused();
  await capture("hint");
  await page.keyboard.press("Enter");
  const first = page.locator(".results > .inactive-hit").first();
  await expect(first).toBeInViewport();
  await expect(first.locator(":focus")).toHaveCount(1);
  await capture("jump");
  const revealed = await page.locator(".results > .inactive-hit").allTextContents();
  await more.click();
  const activeRows = page.locator(".results > .hit:not(.inactive-hit)");
  await expect(activeRows).toHaveCount(100);
  expect(await page.locator(".results > .inactive-hit").allTextContents()).toEqual(revealed);
  await hide.press("Space");
  await expect(jump).toHaveCount(0);
  await expect(missile).toHaveCount(0);
  await expect(activeRows).toHaveCount(100);
  expect(await storedMeta(page, "disabled_books")).toEqual(saved);

  const address = "#/entry/ref/invtalent/domino-effect";
  const checkNotice = async () => {
    await expect(page).toHaveURL(new RegExp(address + "$"));
    const notice = page.locator(".disabled-book-notice");
    await expect(notice).toHaveText(`${offNotice("ref/invtalent/domino-effect").text} Manage books`);
    await expect(notice.getByRole("link", { name: "Manage books" })).toHaveAttribute("href", offNotice("ref/invtalent/domino-effect").href);
    expect(await storedMeta(page, "disabled_books")).toEqual(saved);
  };
  await page.goto(address);
  await checkNotice();
  await capture("notice");
  await page.goto("#/search?q=domino%20effect");
  await waitResults(page, "domino effect");
  await show.click();
  await expect(more).toHaveCount(0);
  await page.locator(`.results a[href="${address}"]`).click();
  await checkNotice();
  await page.goto("#/");
  const layer = await openQuickSearch(page, { keyboard: true });
  await quickField(page).fill("Domino Effect");
  await layer.getByRole("button", { name: /^Show (1 match|([\d,]+ )?matches) from inactive books$/ }).click();
  await layer.locator(".quick-search-row.inactive-hit").filter({ hasText: "Domino Effect" }).click();
  await checkNotice();
}

installedTest("Back to results shows the pages that Show more results added, at the same row (#956)", async ({ page }) => {
  await installLibrary(page);
  await page.goto("#/search?q=fire");
  await waitResults(page, "fire");
  const hits = page.locator(".results > .hit");
  const offset = () => page.evaluate(() => Math.round(window.scrollY));
  await expect(hits).toHaveCount(50);
  await page.getByRole("button", { name: "Show more results" }).click();
  await expect(hits).toHaveCount(100);
  const row = hits.nth(80);
  await row.scrollIntoViewIfNeeded();
  await page.evaluate(() => new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done))));
  const left = await offset();
  expect(left).toBeGreaterThan(1000);

  await page.goto("#/settings");
  await expect(page.getByRole("heading", { level: 1, name: "Settings" })).toBeVisible();
  await page.goBack();
  await waitResults(page, "fire");
  await expect(hits).toHaveCount(100);
  await expect.poll(offset).toBe(left);
  await expect(row).toBeInViewport();

  // Another search starts at its first page.
  await page.locator("#search-input").fill("ice");
  await waitResults(page, "ice");
  await expect(hits).toHaveCount(50);
});
