import { goneAddress, remappedAddress } from "./legacy-addresses";
import type { Page } from "@playwright/test";
import { test, installedTest, expect, loadCorpus } from "./fixtures";
import { goOffline } from "./fixtures";
import { afterRouteFrame, aliasOf, bodyText, bookTrees, chapterIds, corpusEntry, count, expectOnStrip, hitTitles, installLibrary, latestPrintingGroup, leaveSearch, listedChapters, memberBooks, visibleWithout, num, offNotice, openSearch, openSearchFilter, pct, searchField, searchFilter, searchFromHeader, searchIcon, searchKind, searchKindCount, searchRows, searchStrip, seedHome, showAllResults, startRows, storedMeta, storedRecentCount, waitControlled, waitHomeIdle, waitResults, writeMeta, bookSources, openManagedGroup } from "./helpers";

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

/** The values of a menu's rows with the group prefix and the count taken off: `Size Huge, 3 creatures` is `Huge`. */
async function menuValues(menu: ReturnType<Page["locator"]>, group: string) {
  const names = await menu.getByRole("checkbox").evaluateAll((inputs) => inputs.map((input) => input.getAttribute("aria-label") ?? ""));
  return names.map((name) => name.replace(new RegExp(`^${group} `), "").replace(/, [\d,]+ [a-z ]+$/, ""));
}

/** The panel of the Book menu, open. */
const openBooks = (page: Page) => openSearchFilter(page, "book");

/** The rows of the list, after every page of it. */
async function listedRows(page: Page) {
  const more = page.getByRole("button", { name: "Show more results" });
  while (await more.isVisible()) await more.click();
  return page.locator(".results > .hit").count();
}

/** Every entry that the results list renders, after opening all pages and publication groups. */
async function renderedEntries(page: Page) {
  const more = page.getByRole("button", { name: "Show more results" });
  while (await more.isVisible()) await more.click();
  return page.locator(".results li.hit:not(.hit-group)").count();
}

installedTest("Search: Enter in the field puts focus on the count, so the first result is a few Tabs away; result links and chips keep short names (#12)", async ({ page }) => {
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
  expect(tabs, "Tab presses from the count to the first result").toBeLessThanOrEqual(2);
  await expect(page.locator(".results").locator(":focus")).toHaveCount(1);

  // A result link is named by its title and the kind. The excerpt is its description.
  const link = page.locator(".results > .hit > .hit-link:has(.hit-snippet)").first();
  const title = (await link.locator(".hit-title").innerText()).trim();
  const snippet = (await link.locator(".hit-snippet").textContent())!.replace(/\s+/g, " ").trim();
  expect(snippet.length).toBeGreaterThan(10);
  await expect(link).not.toHaveAttribute("aria-label");
  await expect(link).toHaveAccessibleName(new RegExp(`^${escape(title)}`));
  await expect(link).not.toHaveAccessibleName(new RegExp(escape(snippet.slice(0, 20))));
  await expect(link).toHaveAccessibleDescription(new RegExp(escape(snippet.slice(0, 20))));
  await expect(link.locator(".hit-snippet")).toBeVisible();

  // A row of the Book menu is one name: the checkbox's label. Its visible text is not read again.
  const chip = (await openBooks(page)).locator(".chip").first();
  const label = (await chip.locator("input").getAttribute("aria-label"))!;
  expect(label).toMatch(/, [\d,]+ entr(y|ies)$/);
  await expect(chip).toMatchAriaSnapshot(`- checkbox "${label}"`);
  await expect(chip.locator("span")).toHaveAttribute("aria-hidden", "true");
});

installedTest("The strip counts the rows of each kind, and a filter counts the entries that choosing it shows", async ({ page }) => {
  await installLibrary(page);
  await page.goto("#/search");
  // Before a search the strip offers the kinds, without counts.
  await expect(searchKind(page, "Spells")).toBeVisible();
  await expect(searchStrip(page).locator(".jump-count")).toHaveCount(0);

  await searchField(page).fill("fire");
  await waitResults(page, "fire");
  const all = await searchKindCount(page, "All");
  const spells = await searchKindCount(page, "Spells");
  const rules = await searchKindCount(page, "Rules");
  expect(spells).toBeGreaterThan(0);
  // One name in several books is one row, and the count is the count of the rows (#1081).
  await searchKind(page, "Rules").click();
  await expect.poll(() => page.url()).toContain("kind=rule");
  await expect(page.locator(".result-count")).toContainText(`${count(rules)} results`);
  await expect.poll(() => listedRows(page)).toBe(rules);
  await searchKind(page, "Spells").click();
  await expect(page.locator(".result-count")).toContainText(`${count(spells)} results`);
  await expect(page.locator(".result-count")).not.toContainText(/\d ms/);
  await expect.poll(() => listedRows(page)).toBe(spells);
  // The strip counts the whole search, so another kind keeps its count.
  expect(await searchKindCount(page, "All")).toBe(all);
  expect(await searchKindCount(page, "Rules")).toBe(rules);

  // A school counts the entries of choosing it, on top of the words and the kind.
  const schools = await openSearchFilter(page, "school");
  const school = schools.getByRole("checkbox", { name: /^School Evocation, / });
  await expect(school).toHaveAccessibleName(/, [\d,]+ spells?$/);
  const evocation = num(await school.locator("xpath=..").locator(".choice-count").innerText());
  expect(evocation).toBeGreaterThan(0);
  await school.check();
  await expect.poll(() => page.url()).toContain("school:evocation");
  await expect.poll(() => renderedEntries(page)).toBe(evocation);
  // A book now counts what it adds to the same choice.
  const books = await openBooks(page);
  const labels = await books.locator(".chip input").evaluateAll((inputs) =>
    inputs.slice(0, 4).map((input) => input.getAttribute("aria-label")),
  );
  for (const label of labels) {
    const box = books.getByRole("checkbox", { name: label!, exact: true });
    const n = num(await box.locator("xpath=..").locator(".chip-count").innerText());
    await box.click();
    await expect.poll(() => renderedEntries(page)).toBe(n);
    await box.click();
    await expect.poll(() => renderedEntries(page)).toBe(evocation);
  }
});

installedTest("The Size filter lists each creature size once, from Fine to Colossal, and an old capitalised link still narrows (#593)", async ({ page }) => {
  await installLibrary(page);
  await page.goto("#/search?q=dragon&kind=creature");
  const group = await openSearchFilter(page, "size");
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
  await expect(searchFilter(page, "size")).toHaveText("Size Huge");
  await expect(huge.locator("xpath=..").locator(".choice-count")).toHaveText(lowerCount);
  await expect.poll(() => new URL(page.url()).hash).toContain("size:");
});

installedTest("Filter menus: Slot holds the common slots, never the printed text (phynics/cast-iron-data#171, #1170)", async ({ page }) => {
  await installLibrary(page);
  await page.goto("#/search?q=cloak&kind=item");
  const group = await openSearchFilter(page, "slot");
  await expect(group.getByRole("checkbox").first()).toBeVisible();
  const labels = await menuValues(group, "Slot");
  expect(labels).toContain("Shoulders");
  const slots = ["Armor", "Belt", "Body", "Chest", "Eyes", "Feet", "Hands", "Head", "Headband", "Neck", "Ring", "Shield", "Shoulders", "Wrists", "Other slots"];
  // The common slots from A to Z, then the others.
  expect(labels).toEqual(slots.filter((slot) => labels.includes(slot)));
});

installedTest("Filter menus: ticking two ratings keeps the focus on the row, and the cross takes them away (#579)", async ({ page }) => {
  await installLibrary(page);
  await page.goto("#/search?q=dragon&kind=creature");
  await waitResults(page, "dragon");
  const button = searchFilter(page, "cr");
  await expect(button).toHaveText("CR");
  await expect(button).toHaveAccessibleName("CR: All CRs");
  await expect(searchFilter(page, "creature_type")).toHaveAccessibleName("Type: All types");
  await expect(searchFilter(page, "size")).toHaveAccessibleName("Size: All sizes");

  await button.click();
  const panel = page.locator(`#${await button.getAttribute("aria-controls")}`);
  // More than ten ratings: opening focuses the find field.
  await expect(panel.getByRole("searchbox", { name: "Find a CR" })).toBeFocused();
  const ten = panel.getByRole("checkbox", { name: /^CR 10, / });
  await expect(ten).toHaveAccessibleName(/^CR 10, [\d,]+ creatures?$/);
  await ten.check();
  await expect(button).toHaveText("CR 10");
  const eleven = panel.getByRole("checkbox", { name: /^CR 11, / });
  await eleven.check();
  await expect(button).toHaveText("CR 10 to 11");
  const hash = new URL(page.url()).hash;
  expect(hash).toContain("facet=cr:10");
  expect(hash).toContain("facet=cr:11");
  // The panel stays open and the tick stays under the reader's finger.
  await expect(panel).toBeVisible();
  await expect(eleven).toBeChecked();
  await expect(eleven).toBeFocused();
  await expect(ten).toBeChecked();

  // The first Escape closes the menu and returns the focus to its button. The page stays.
  await page.keyboard.press("Escape");
  await expect(panel).toBeHidden();
  await expect(button).toBeFocused();
  await expect(button).toHaveAttribute("aria-expanded", "false");
  await page.getByRole("button", { name: "Clear CR 10 to 11", exact: true }).click();
  await expect(button).toHaveText("CR");
  await expect(button).toBeFocused();
  expect(new URL(page.url()).hash).toBe("#/search?q=dragon&kind=creature");
});

installedTest("Filter menus: a saved address with two kinds shows two menus with different names (#579)", async ({ page }) => {
  await installLibrary(page);
  await page.goto("#/search?q=poison&kind=creature&kind=affliction");
  await waitResults(page, "poison");
  // One kind says `Type`; here each button names its kind.
  await expect(searchFilter(page, "creature_type")).toHaveAccessibleName("Creature type: All types");
  await expect(searchFilter(page, "affliction_type")).toHaveAccessibleName("Affliction type: All types");
  await expect(searchKind(page, "Creatures")).toHaveAttribute("aria-current", "true");
  await expect(searchKind(page, "Afflictions")).toHaveAttribute("aria-current", "true");
  await expect(searchKind(page, "All")).not.toHaveAttribute("aria-current");
  // The rows carry the same prefix.
  const menu = await openSearchFilter(page, "affliction_type");
  await expect(menu.getByRole("checkbox", { name: /^Affliction type Poison, [\d,]+ afflictions?$/ })).toBeVisible();
});

installedTest("The strip holds every kind with a match, and another kind drops the filters of the last one and keeps the words (#1081)", async ({ page }) => {
  await installLibrary(page);
  await page.goto("#/search?q=fire");
  await waitResults(page, "fire");
  await expect(searchKind(page, "All")).toHaveAttribute("aria-current", "true");
  const names = await searchStrip(page).locator(".jump > span:first-child").allInnerTexts();
  const order = [
    "All", "Spells", "Creatures", "Feats", "Rules", "Items", "Classes", "Prestige classes", "Class options", "Races", "Traits",
    "Archetypes", "Racial traits", "Skills", "Afflictions", "Traps", "Haunts", "Deities", "Templates", "Book sections",
  ];
  expect(names.map((name) => name.trim())).toEqual(order.filter((name) => names.includes(name)));
  expect(names.length).toBeGreaterThan(12);

  await searchKind(page, "Spells").click();
  await expect(searchKind(page, "Spells")).toHaveAttribute("aria-current", "true");
  await (await openSearchFilter(page, "school")).getByRole("checkbox", { name: /^School Evocation, / }).check();
  await expect.poll(() => page.url()).toContain("school:evocation");
  await searchKind(page, "Feats").click();
  await expect.poll(() => new URL(page.url()).hash).toBe("#/search?q=fire&kind=feat");
  await searchKind(page, "All").click();
  await expect.poll(() => new URL(page.url()).hash).toBe("#/search?q=fire");
  await expect(searchField(page)).toHaveValue("fire");
  // Each choice of a kind is a step, so Back undoes it.
  await page.goBack();
  await expect(searchKind(page, "Feats")).toHaveAttribute("aria-current", "true");
});

installedTest("Filter menus: with one open the page does not scroll sideways, and opening another closes it (#579)", async ({ page }) => {
  await installLibrary(page);
  await page.goto("#/search?q=elf&kind=race");
  await waitResults(page, "elf");
  await expect((await openSearchFilter(page, "race_group")).getByRole("checkbox").first()).toBeVisible();

  await page.goto("#/search?q=dragon&kind=creature");
  await waitResults(page, "dragon");
  const type = await openSearchFilter(page, "creature_type");
  const cr = await openSearchFilter(page, "cr");
  await expect(type).toBeHidden();
  const books = await openBooks(page);
  await expect(cr).toBeHidden();
  await expect(books).toBeVisible();
  expect(await page.evaluate(() => document.documentElement.scrollWidth - document.documentElement.clientWidth)).toBeLessThanOrEqual(0);
});

installedTest("Publication filter hides empty books, pages the rest, and keeps selections in the URL", async ({ page }) => {
  await installLibrary(page);
  await page.goto("#/search");
  await page.locator("#search-input").fill("fire");
  await waitResults(page, "fire");

  const group = await openBooks(page);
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
  await expect(page.locator(".result-count")).toContainText(/^[\d,]+ results?/);
  await expect(searchFilter(page, "book")).toHaveText(chosenTitle);

  await page.reload();
  await waitResults(page, "fire");
  await openBooks(page);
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
  await expect.poll(() => new URL(page.url()).hash).not.toContain("source=");
});

installedTest("The Book menu keeps the focus on a ticked book and shows the start of the new results (#976)", async ({ page }) => {
  await installLibrary(page);
  await page.goto("#/search?q=power&kind=feat");
  await waitResults(page, "power");
  const before = await page.locator(".result-count").innerText();
  const box = (await openBooks(page)).getByRole("checkbox", { name: /^Core Rulebook, / });
  await box.focus();
  await page.keyboard.press("Space");
  await expect.poll(() => page.url()).toContain("source=core-rulebook");
  await expect(box).toBeChecked();
  await expect(page.locator(".result-count")).not.toHaveText(before);
  // The box moves to the head of its group, and again when the counts arrive.
  await expect(box).toBeFocused();
  await expect(box).toBeInViewport();
  await expect(searchFilter(page, "book")).toHaveText("Core Rulebook");
  // Back undoes the choice.
  await page.goBack();
  await expect(box).not.toBeChecked();
});

installedTest("Publication filter groups publications by product line with Adventures collapsed", async ({ page }) => {
  await installLibrary(page);
  await page.goto("#/search");
  await page.locator("#search-input").fill("fire");
  await waitResults(page, "fire");

  const group = await openBooks(page);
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
  await expect(searchFilter(page, "book")).toHaveText(title);
  await expect(adventures).toHaveAttribute("open", "");
  await expect(adventures.getByRole("checkbox", { name: label, exact: true })).toBeChecked();
  inOrder(await shownTiers());

  // A selected Adventure keeps its group open, even after a reload, and cannot be closed.
  await page.reload();
  await waitResults(page, "fire");
  await openBooks(page);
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

  const group = await openBooks(page);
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
  await expect(searchFilter(page, "book")).toHaveText(title);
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

  const group = await openBooks(page);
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

installedTest("Counts keep their last value while a query is pending", async ({ page }) => {
  await installLibrary(page);
  await page.goto("#/search");
  await searchField(page).fill("fire");
  await waitResults(page, "fire");
  await openBooks(page);
  const read = () => [...document.querySelectorAll(".search-strip .jump-count, .search-books .chip-count")].map((el) => el.textContent);
  const before = await page.evaluate(read);
  expect(before.length).toBeGreaterThan(3);
  expect(before.every((text) => /^[\d,]+$/.test(text ?? ""))).toBe(true);
  // The run for the new words has not started when this script reads the counts back.
  const during = await page.evaluate(() => {
    const input = document.getElementById("search-input") as HTMLInputElement;
    input.value = "fireb";
    input.dispatchEvent(new Event("input", { bubbles: true }));
    return [...document.querySelectorAll(".search-strip .jump-count, .search-books .chip-count")].map((el) => el.textContent);
  });
  expect(during).toEqual(before);
  await waitResults(page, "fireb");
  await expect.poll(() => page.evaluate(read)).not.toEqual(before);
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
  await expect(searchField(page)).toBeFocused();
  await page.keyboard.type(prefix);
  await page.keyboard.press("Enter");
  await expect(page.locator(".search-page")).toBeVisible();
  await expect(page.locator("#search-input")).toHaveValue(prefix);
  // Playwright's own focus in WebKit moves the caret to the start, so go to the end.
  await page.locator("#search-input").press("End");
  await page.locator("#search-input").pressSequentially(spell.title.slice(prefix.length).toLowerCase());
  await waitResults(page, spell.title.toLowerCase());
  const titles = await hitTitles(page);
  expect(titles).toContain(spell.title);
  expect(titles.slice(0, 5).some(title => title.toLowerCase().startsWith(prefix))).toBe(true);
  await expect(page.locator(".results .hit-title mark").first()).toBeVisible();
  await expect(page.locator(".results-region > [role=status]").first()).toHaveText(/^[\d,]+ results?/);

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
  await searchKind(page, "Spells").click();
  const schoolRow = (await openSearchFilter(page, "school")).getByRole("checkbox", { name: new RegExp(`^School ${escape(chosen.school)}, `, "i") });
  await expect(schoolRow).toBeVisible();
  await schoolRow.check();
  const levelText = chosen.level === 0 ? "Cantrips" : String(chosen.level);
  const levelRow = (await openSearchFilter(page, "spell_level")).getByRole("checkbox", { name: new RegExp(`^Level ${escape(levelText)}, `) });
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
  expect(metas.every((m) => m.toLowerCase().startsWith(chosen.school.toLowerCase())), metas.join(" | ")).toBe(true);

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

// ---- Search as one place (#1081) ---------------------------------------------------------

installedTest("The header icon opens the Search page with its field ready, and there is one field", async ({ page }) => {
  await installLibrary(page);
  await expect(page.locator("#home-title")).toBeVisible();

  const icon = searchIcon(page);
  const box = (await icon.boundingBox())!;
  expect(Math.round(box.width)).toBeGreaterThanOrEqual(44);
  expect(Math.round(box.height)).toBeGreaterThanOrEqual(44);
  await expect(page.locator("input[type=search]:visible")).toHaveCount(0);

  // A phone shows its keyboard only when the field has the focus before the tap has ended.
  const focused = await icon.evaluate((button) => {
    (button as HTMLElement).click();
    return document.activeElement?.id;
  });
  expect(focused).toBe("search-input");
  await expect(page.locator(".search-page")).toBeVisible();
  expect(new URL(page.url()).hash).toBe("#/search");
  await expect(page.locator("input[type=search]:visible")).toHaveCount(1);
  await expect(page.getByRole("searchbox", { name: "Search the rules" })).toBeFocused();

  // Typing is enough: the results are there without a submit.
  await searchField(page).fill("grapple");
  await waitResults(page, "grapple");
  await expect(searchField(page)).toBeFocused();
  await expect.poll(() => new URL(page.url()).hash).toBe("#/search?q=grapple");

  // Back from the results is the page that Search was opened from.
  await page.goBack();
  await expect(page.locator("#home-title")).toBeVisible();
  await expect(searchField(page)).toBeHidden();
});

installedTest("Typing adds one step to the history, and an entry's Back returns to the results at the same row", async ({ page }) => {
  await installLibrary(page);
  const before = await page.evaluate(() => history.length);
  await openSearch(page);
  await searchField(page).pressSequentially("dragon", { delay: 40 });
  await waitResults(page, "dragon");
  await searchField(page).fill("fire");
  await waitResults(page, "fire");
  expect(await page.evaluate(() => history.length)).toBe(before + 1);

  const row = page.locator(".results > .hit > a.hit-link").nth(30);
  await row.scrollIntoViewIfNeeded();
  await page.evaluate(() => new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done))));
  const offset = () => page.evaluate(() => Math.round(window.scrollY));
  const left = await offset();
  expect(left).toBeGreaterThan(200);
  const id = (await row.getAttribute("id"))!;
  await row.focus();
  await page.keyboard.press("Enter");
  await expect(page.getByTestId("entry-title")).toBeVisible();
  await page.goBack();
  await waitResults(page, "fire");
  await expect(page.locator(`[id="${id}"]`)).toBeFocused();
  await expect.poll(async () => Math.abs((await offset()) - left)).toBeLessThanOrEqual(2);
  await leaveSearch(page);
  await expect(page.locator("#home-title")).toBeVisible();
});

installedTest("The clear button empties the field and an empty Enter stays on the page", async ({ page }) => {
  await installLibrary(page);
  await openSearch(page);
  await page.keyboard.press("Enter");
  await expect(page.locator(".search-page")).toBeVisible();
  await searchField(page).fill("fire");
  await waitResults(page, "fire");
  await page.getByRole("button", { name: "Clear search" }).click();
  await expect(searchField(page)).toHaveValue("");
  await expect(searchField(page)).toBeFocused();
  await expect(page.getByRole("button", { name: "Clear search" })).toHaveCount(0);
  await expect(page.locator(".results > .hit")).toHaveCount(0);
});

installedTest("Search opens empty after a search and an entry", async ({ page }) => {
  await installLibrary(page);
  await searchFromHeader(page, "ancient red dragon");
  await page.locator(".results .hit-link").first().click();
  await expect(page.locator("h1").first()).toBeVisible();
  await expect(searchField(page)).toBeHidden();
  await openSearch(page);
  await expect(searchField(page)).toHaveValue("");
});

installedTest("Escape and Back leave Search for the same page, scroll and focus", async ({ page }) => {
  await installLibrary(page);
  await page.goto("#/books");
  await expect(page.locator(".book-directory-row").first()).toBeVisible();
  await page.evaluate(() => window.scrollTo(0, 600));
  const before = await page.evaluate(() => Math.round(window.scrollY));
  expect(before).toBeGreaterThan(200);
  const url = page.url();
  const leave: [string, () => Promise<unknown>][] = [
    ["Escape", () => page.keyboard.press("Escape")],
    ["Back", () => page.goBack()],
  ];
  for (const [name, act] of leave) {
    await openSearch(page, { keyboard: true });
    await searchField(page).fill("fire");
    await waitResults(page, "fire");
    await act();
    await expect(page.locator(".search-page"), name).toHaveCount(0);
    expect(page.url(), name).toBe(url);
    await expect.poll(() => page.evaluate(() => Math.round(window.scrollY)), name).toBe(before);
    await expect(searchIcon(page), name).toBeFocused();
  }
  // One Back leaves the page that Search was opened on.
  await page.goBack();
  expect(page.url()).not.toBe(url);
});

installedTest("The header icon and the / key on the Search page go to its field", async ({ page }) => {
  await installLibrary(page);
  await page.goto("#/search?q=fire");
  await waitResults(page, "fire");
  await searchField(page).blur();
  await searchIcon(page).click();
  await expect(searchField(page)).toBeFocused();
  await expect(searchField(page)).toHaveValue("fire");
  await searchField(page).blur();
  await page.keyboard.press("/");
  await expect(searchField(page)).toBeFocused();
  await expect(searchField(page)).toHaveValue("fire");
});

installedTest("The keyboard goes from the field through the rows, and Enter opens one", async ({ page }) => {
  await installLibrary(page);
  const spell = corpusEntry("spell", "Fireball");
  await openSearch(page);
  await searchField(page).fill("fireball");
  await waitResults(page, "fireball");
  const rows = searchRows(page);
  await expect(rows.first().locator(".hit-title")).toHaveText(spell.title);
  await expect(rows.first().locator(".hit-meta")).toHaveText(/^Spell/);
  await page.keyboard.press("ArrowDown");
  await expect(rows.first()).toBeFocused();
  await page.keyboard.press("ArrowDown");
  await expect(rows.nth(1)).toBeFocused();
  await page.keyboard.press("ArrowUp");
  await page.keyboard.press("ArrowUp");
  await expect(searchField(page)).toBeFocused();
  await page.keyboard.press("ArrowDown");
  await page.keyboard.press("Enter");
  await expect(page.getByRole("heading", { level: 1, name: spell.title })).toBeVisible();
  expect(page.url()).toContain(`#/entry/${spell.id}`);
  await page.goBack();
  await waitResults(page, "fireball");
  await expect(searchField(page)).toHaveValue("fireball");
});

installedTest("The empty Search page tells a new reader how to start, and offers the kinds", async ({ page }) => {
  await installLibrary(page);
  await openSearch(page);
  await expect(page.getByText("Choose a kind, or type a name or words from the text.")).toBeVisible();
  await expect(page.getByRole("heading", { name: "Recent searches" })).toHaveCount(0);
  await expect(page.getByRole("heading", { name: "Recently viewed" })).toHaveCount(0);
  // A kind without words lists the entries of the kind.
  await searchKind(page, "Skills").click();
  await expect(page.locator(".results > .hit").first()).toBeVisible();
  await expect(searchField(page)).toHaveValue("");
});

installedTest("Recent searches persist offline, stay unique and newest first, and Clear empties them", async ({ page, context, server }) => {
  await installLibrary(page);
  await waitControlled(page);
  for (const query of ["grapple", "fireball", "dragon"]) {
    await searchFromHeader(page, query);
  }
  // The same words in another case move to the front and do not repeat.
  await searchFromHeader(page, "Grapple");

  await goOffline(context, server);
  await page.goto("#/");
  await waitHomeIdle(page);
  await page.reload();
  await expect(page.locator("#home-title")).toBeVisible();
  await waitHomeIdle(page);
  await openSearch(page);
  const recent = startRows(page, "Recent searches");
  await expect(recent).toHaveText(["Grapple", "dragon", "fireball"]);

  // A tap runs the search again.
  await recent.nth(1).getByRole("link").click();
  await waitResults(page, "dragon");
  await expect(searchField(page)).toHaveValue("dragon");
  await page.goto("#/");
  await openSearch(page);
  await expect(recent).toHaveCount(3);
  await page.getByRole("button", { name: "Clear recent searches" }).click();
  await expect(recent).toHaveCount(0);
  await expect(searchField(page)).toBeFocused();
  // The rows go at once, and the stored list follows: a reload in the same moment would stop it.
  await expect.poll(() => storedMeta(page, "recent_searches")).toEqual([]);
  await page.reload();
  // The page says this only after it has read the stored list, and found nothing in it.
  await expect(page.getByText("Choose a kind, or type a name or words from the text.")).toBeVisible();
  await expect(recent).toHaveCount(0);
});

// ---- Recently viewed on the empty page (#356) --------------------------------------------

/** Active spell stubs with distinct titles, ready to be seeded as visits. */
const activeSpells = activeStubs
  .filter((entry: any) => entry.kind === "spell" && memberBooks(entry).length === 1)
  .filter((entry: any, i: number, all: any[]) => all.findIndex((c) => c.title === entry.title) === i);
const activeVisits = activeSpells.slice(0, 2).map((entry: any) => ({ id: entry.id as string, title: entry.title as string }));

installedTest("The empty Search page lists recent searches above what was viewed, with the place in a book first", async ({ page }) => {
  await installLibrary(page);
  const visit = activeVisits[0];
  const source = activeSpells.find((stub: any) => stub.id === visit.id)!.source as string;
  const bookTitle = corpus.catalog.sources.find((s: any) => s.id === source)!.title as string;
  await seedHome(page, {
    recents: activeVisits,
    continuePoints: [{ source, entry_id: visit.id, read_at: 1 }],
  });
  await searchFromHeader(page, "grapple");
  await page.goto("#/");
  await waitHomeIdle(page);
  await openSearch(page);
  const recent = startRows(page, "Recent searches");
  const viewed = startRows(page, "Recently viewed");
  await expect(recent).toHaveText(["grapple"]);
  await expect(viewed.first().locator(".hit-title")).toHaveText(`Continue ${bookTitle}`);
  await expect(viewed.first().locator(".hit-meta")).toHaveText(visit.title);
  expect((await recent.first().boundingBox())!.y).toBeLessThan((await viewed.first().boundingBox())!.y);

  // Down goes from the field to the rows, and Enter keeps the book.
  await page.keyboard.press("ArrowDown");
  await expect(viewed.first().getByRole("link")).toBeFocused();
  await page.keyboard.press("Enter");
  await expect(page.getByRole("heading", { level: 1, name: visit.title })).toBeVisible();
  await expect(page).toHaveURL(new RegExp(`[?&]book=${source}`));
});

installedTest("Recently viewed lists the visits, and its Clear leaves the recent searches", async ({ page }) => {
  await installLibrary(page);
  expect(activeSpells.length).toBeGreaterThanOrEqual(12);
  const visits = activeSpells.slice(0, 12).map((entry: any) => ({ id: entry.id as string, title: entry.title as string }));
  await seedHome(page, { recents: visits });
  await searchFromHeader(page, "grapple");
  await page.goto("#/");
  await waitHomeIdle(page);
  await openSearch(page);
  const viewed = startRows(page, "Recently viewed");
  await expect(viewed).toHaveCount(12);
  await expect(viewed.first().locator(".hit-title")).toHaveText(visits[0].title);
  await page.getByRole("button", { name: "Clear recently viewed" }).click();
  await expect(viewed).toHaveCount(0);
  await expect(startRows(page, "Recent searches")).toHaveText(["grapple"]);
  await expect.poll(() => storedRecentCount(page)).toBe(0);
});

installedTest("Recently viewed hides a missing entry and an entry from an inactive book", async ({ page }) => {
  await installLibrary(page);
  const visit = activeVisits[1];
  const source = activeSpells.find((stub: any) => stub.id === visit.id)!.source as string;
  const book = corpus.catalog.sources.find((s: any) => s.id === source)!;
  await openManagedGroup(page, source);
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
  await openSearch(page);
  await expect(page.getByText("Choose a kind, or type a name or words from the text.")).toBeVisible();
  // Both stored ids are hidden: one is unknown, the other belongs to a book that is off.
  await expect(page.getByRole("heading", { name: "Recently viewed" })).toHaveCount(0);
  await expect(page.locator(".hit-title", { hasText: "Gone Rule" })).toHaveCount(0);
  await expect(page.locator(".hit-title", { hasText: visit.title })).toHaveCount(0);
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
  await openSearch(page);
  const viewed = startRows(page, "Recently viewed");
  // The legacy id and its saved title resolve to the kept entry; the unknown id is dropped.
  await expect(viewed).toHaveCount(1);
  await expect(viewed.first().locator(".hit-title")).toHaveText(target!.title);
  // The row opens the canonical entry, not the legacy id.
  await viewed.first().getByRole("link").click();
  await expect(page).toHaveURL(new RegExp(`#/entry/${escape(legacy.target)}$`));
  await expect(page.getByRole("heading", { level: 1, name: target!.title })).toBeVisible();
});

installedTest("The count is announced once, after the typing", async ({ page }) => {
  await installLibrary(page);
  await openSearch(page);
  const status = page.locator(".results-region > [role=status]").first();
  await searchField(page).pressSequentially("fireb", { delay: 60 });
  await expect(status).toHaveText(/^[\d,]+ results?$/);
  await searchKind(page, "Spells").click();
  await expect(status).toHaveText(/^[\d,]+ results? in Spells$/);
  await searchField(page).fill("zzzzqqqq");
  await expect(status).toHaveText("No results in Spells");
});

// ---- Search from a list page (#193) -----------------------------------------------------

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

installedTest("Search from a list page stays in that kind, and All widens it with the same words", async ({ page }) => {
  await installLibrary(page);
  const word = sharedWord();
  await page.goto("#/browse/kind/feat");
  await expect(page.getByRole("heading", { level: 1, name: "Feats" })).toBeVisible();
  await openSearch(page);
  expect(new URL(page.url()).hash).toBe("#/search?kind=feat");
  await expect(searchKind(page, "Feats")).toHaveAttribute("aria-current", "true");

  await searchField(page).fill(word);
  await waitResults(page, word);
  expect(new URL(page.url()).hash).toBe(`#/search?q=${word}&kind=feat`);
  const feats = await searchKindCount(page, "Feats");
  await expect(page.locator(".results > .hit")).toHaveCount(feats);
  for (const href of await page.locator(".results a.hit-link").evaluateAll((links) => links.map((link) => link.getAttribute("href")!))) {
    const id = decodeURIComponent(href.slice("#/entry/".length).split("?")[0]);
    expect(corpus.entries.get(id)?.kind, id).toBe("feat");
  }

  // One tap searches everything for the same words.
  await searchKind(page, "All").click();
  await expect.poll(() => new URL(page.url()).hash).toBe(`#/search?q=${word}`);
  await expect(searchField(page)).toHaveValue(word);
  await expect.poll(async () => (await page.locator(".results .hit-meta").allInnerTexts()).some((meta) => !meta.startsWith("Feat"))).toBe(true);
});

installedTest.describe("Touch Search", () => {
  installedTest.use({ hasTouch: true, viewport: { width: 390, height: 844 } });

  installedTest("A tap opens the spell at the top and Back to results restores the filtered row (#1272)", async ({ page }) => {
    const spell = corpusEntry("spell", "Fireball");
    await installLibrary(page);
    await searchIcon(page).tap();
    await searchField(page).fill("fire");
    await waitResults(page, "fire");
    const kind = page.getByRole("navigation", { name: "Kinds" }).getByRole("button");
    await kind.tap();
    await searchKind(page, "Spells").tap();
    await expect(kind).toContainText("Spells");
    const row = page.locator(`.results a.hit-link[href="#/entry/${spell.id}"]`);
    // Let the filter's scroll reset finish before positioning the result off center.
    await waitResults(page, "fire");
    await afterRouteFrame(page);
    await row.evaluate(el => window.scrollBy(0, el.getBoundingClientRect().top - innerHeight * 0.6));
    await afterRouteFrame(page);
    const top = () => row.evaluate(el => el.getBoundingClientRect().top);
    const before = await top();
    expect(await page.evaluate(() => scrollY)).toBeGreaterThan(200);

    await row.tap();
    // The loading heading is replaced when the spell arrives. Check the complete entry.
    const heading = page.getByTestId("entry-title");
    await expect(heading).toHaveText(spell.title);
    await expect(heading).toBeInViewport({ ratio: 1 });
    await expect(page.locator(".entry > .rich")).toBeVisible();
    await expect.poll(() => page.evaluate(() => scrollY)).toBe(0);

    await page.goBack();
    await waitResults(page, "fire");
    await expect(kind).toContainText("Spells");
    await expect(row).toBeFocused();
    await expect.poll(async () => Math.abs(await top() - before)).toBeLessThanOrEqual(2);
  });
});

installedTest("Back to results gives the focus to the rule that was opened, though its link was completed after the row", async ({ page }) => {
  await installLibrary(page);
  await page.goto("#/search?q=dragon&kind=rule");
  await waitResults(page, "dragon");
  // The row comes first. A link to a heading key is the one that the text of the rule completed.
  const completed = page.locator(".results .hit-link[href*='?a=sec-']:visible").first();
  await expect(completed).toBeVisible();
  const id = (await completed.getAttribute("id"))!;
  const anchor = new URLSearchParams((await completed.getAttribute("href"))!.split("?")[1]).get("a")!;
  await completed.focus();
  await page.keyboard.press("Enter");
  await expect(page.locator("article h1")).toBeVisible();
  await expect(page.locator(`[id="h-${anchor}"]`)).toBeInViewport();
  await page.goBack();
  await waitResults(page, "dragon");
  await expect(page.locator(`[id="${id}"]`)).toBeFocused();
});

installedTest("Back from a search of a list returns to the list, and a page without a kind searches everything", async ({ page }) => {
  await installLibrary(page);
  await page.goto("#/browse/kind/feat");
  await searchFromHeader(page, "grapple");
  await page.goBack();
  await expect.poll(() => new URL(page.url()).hash).toBe("#/browse/kind/feat");
  await page.goto("#/");
  await openSearch(page);
  expect(new URL(page.url()).hash).toBe("#/search");
  await expect(searchKind(page, "All")).toHaveAttribute("aria-current", "true");
});

installedTest("The / key on a list page searches that list too", async ({ page }) => {
  await installLibrary(page);
  await page.goto("#/browse/kind/spell");
  await expect(page.getByRole("heading", { level: 1, name: "Spells" })).toBeVisible();
  await page.locator("main").focus();
  await page.keyboard.press("/");
  await expect(searchField(page)).toBeFocused();
  await expect(searchField(page)).toHaveValue("");
  await expect(searchKind(page, "Spells")).toHaveAttribute("aria-current", "true");
});

installedTest("Search from a filtered list keeps the filter, and its cross widens it to the kind", async ({ page }) => {
  await installLibrary(page);
  await page.goto("#/browse/kind/feat?facet=feat_type:Combat");
  await expectOnStrip(page, "Combat");
  await openSearch(page);
  await searchField(page).fill("grapple");
  await waitResults(page, "grapple");
  await expect.poll(() => new URL(page.url()).hash).toBe("#/search?q=grapple&kind=feat&facet=feat_type:Combat");
  const type = searchFilter(page, "feat_type");
  await expect(type).toHaveText("Type Combat");
  const narrowed = num((await page.locator(".result-count").innerText()).split(" ")[0]);
  await page.getByRole("button", { name: "Clear Type Combat" }).click();
  await expect.poll(() => new URL(page.url()).hash).toBe("#/search?q=grapple&kind=feat");
  await expect(type).toHaveText("Type");
  await expect.poll(async () => num((await page.locator(".result-count").innerText()).split(" ")[0])).toBeGreaterThan(narrowed);
});

installedTest("Search from a group of class options keeps the group", async ({ page }) => {
  await installLibrary(page);
  await page.goto("#/browse/kind/class_option?facet=group:rage-power");
  await expect(page.locator("main .list-count")).toBeVisible();
  await searchFromHeader(page, "strength");
  const hash = new URL(page.url()).hash;
  expect(hash).toContain("kind=class_option");
  expect(hash).toContain("facet=group:rage-power");
  await expect(searchKind(page, "Class options")).toHaveAttribute("aria-current", "true");
  await expect(searchFilter(page, "group")).toHaveText(/Rage power/i);
  await expect(page.locator(".results > .hit").first()).toBeVisible();
});

installedTest("A recent search remembers its kind and filters, and the same words elsewhere are another search", async ({ page }) => {
  await installLibrary(page);
  await waitControlled(page);
  for (const from of ["#/browse/kind/feat?facet=feat_type:Combat", "#/browse/kind/feat", "#/"]) {
    await page.goto(from);
    await openSearch(page);
    await searchField(page).fill("grapple");
    await waitResults(page, "grapple");
    await page.keyboard.press("Enter");
  }
  await page.goto("#/");
  await waitHomeIdle(page);
  await page.reload();
  await openSearch(page);
  const recent = startRows(page, "Recent searches").getByRole("link");
  await expect(recent).toHaveCount(3);
  await expect(recent.nth(0)).toHaveText("grapple");
  await expect(recent.nth(1)).toHaveText(/^grapple\s*Feats$/);
  await expect(recent.nth(2)).toHaveText(/^grapple\s*Combat feats$/);
  await recent.nth(2).click();
  await waitResults(page, "grapple");
  expect(new URL(page.url()).hash).toBe("#/search?q=grapple&kind=feat&facet=feat_type:Combat");
});

installedTest("A row names the active book when the first book of its entry is inactive", async ({ page }) => {
  const sourceTitle = (id: string) =>
    corpus.catalog.sources.find((source: any) => source.id === id)?.title as string | undefined;
  // A feat printed in exactly two books: the second is the one that stays on. The rows of a search
  // for one kind name the book, but the spells name their school.
  const candidate = entries.find((entry: any) => {
    if (entry.kind !== "feat") return false;
    const stub = corpus.catalog.entries.find((row: any) => row.id === entry.id);
    const members = stub ? memberBooks(stub) : [];
    return members.length === 2 && members.every((id) => sourceTitle(id) && !thirdParty.has(id));
  });
  expect(candidate, "a feat printed in two books").toBeTruthy();
  const entry = candidate!;
  const [first, owner] = memberBooks(corpus.catalog.entries.find((row: any) => row.id === entry.id)!);
  const firstTitle = sourceTitle(first)!;
  const ownerTitle = sourceTitle(owner)!;
  const row = page.locator(`.results a.hit-link[href="#/entry/${entry.id}"], .results a.hit-link[href^="#/entry/${entry.id}?"]`).first();

  await installLibrary(page);
  await page.goto(`#/search?q=${encodeURIComponent(entry.title)}&kind=feat`);
  await waitResults(page, entry.title);
  await showAllResults(page);
  await expect(row.locator(".hit-meta")).toHaveText(firstTitle);

  await openManagedGroup(page, first);
  const toggle = page.locator(`.book-directory-item[data-book-id="${first}"]`)
    .getByRole("checkbox", { name: `Active ${firstTitle}`, exact: true });
  await toggle.uncheck();
  await expect(toggle).not.toBeChecked();

  await page.goto(`#/search?q=${encodeURIComponent(entry.title)}&kind=feat`);
  await waitResults(page, entry.title);
  await showAllResults(page);
  await expect(row.locator(".hit-meta")).toHaveText(ownerTitle);
  await row.evaluate((link) => (link as HTMLElement).click());
  // Name the book link instead of counting links: racial traits and archetypes put their parent
  // before the book in the metadata line (#574).
  await expect(page.locator(".entry-meta").getByRole("link", { name: ownerTitle, exact: true })).toBeVisible();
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
  await page.getByRole("button", { name: /^\+[\d,]+ in inactive books$/ }).click();
  await expect(hits).toHaveCount(50);
  await page.getByRole("button", { name: "Show more results" }).click();
  await expect(page.locator(".results > .inactive-hit")).toHaveCount(100);
  await searchKind(page, "Spells").click();
  await expect(hits).toHaveCount(50);
  await expect(hits.first()).toContainText("Inactive");
  await expect(page.getByRole("button", { name: "Hide inactive books" })).toBeVisible();
  await page.locator("#search-input").fill("ice");
  await waitResults(page, "ice");
  await expect(hits).toHaveCount(0);
  await expect(page.getByRole("button", { name: /^\+[\d,]+ in inactive books$/ })).toBeVisible();
});

installedTest("Search reveals hidden matches without changing saved books", async ({ page }) => {
  // The corpus merged the separate "Ancient Red Dragon" into its Bestiary twin.
  const dragon = corpusEntry("creature", "Dragon, Chromatic, Red, Ancient");
  const bookId = dragon.source_ids[0];
  const book = corpus.catalog.sources.find((source: any) => source.id === bookId)!;
  expect(book, "the dragon's placement book is in the catalog").toBeTruthy();

  await installLibrary(page);
  await openManagedGroup(page, bookId);
  const toggle = page.locator(`.book-directory-item[data-book-id="${bookId}"]`)
    .getByRole("checkbox", { name: `Active ${book.title}`, exact: true });
  await toggle.uncheck();
  await expect(toggle).not.toBeChecked();

  await page.goto("#/search");
  await page.locator("#search-input").fill("ancient red dragon");
  await waitResults(page, "ancient red dragon");
  const saved = await storedMeta(page, "disabled_books");
  expect(saved).toContain(bookId);
  const action = page.locator("#inactive-matches");
  await expect(action).toHaveText(/^\+[\d,]+ in inactive books$/);
  const result = page.locator(`.results a[href="#/entry/${dragon.id}"]`);
  await expect(result).toHaveCount(0);
  const active = await page.locator(".results > .hit").count() ? await hitTitles(page) : [];
  await expect(action).toHaveAttribute("aria-expanded", "false");
  await action.press("Enter");
  await expect(action).toBeFocused();
  await expect(result).toContainText("Creature · Inactive");
  expect((await hitTitles(page)).slice(0, active.length)).toEqual(active);
  await expect(action).toHaveAccessibleName("Hide inactive books");
  await action.press("Space");
  await expect(result).toHaveCount(0);
  await action.click();
  await expect(result).toBeVisible();
  await result.click();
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

  // The sections are the last stop of the strip, and each names its book.
  await searchKind(page, "Book sections").click();
  await expect(page).toHaveURL(/sections=1/);
  const sections = page.getByTestId("book-sections");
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

  // Back returns to the book sections, so the next section is one tap away.
  await page.goBack();
  await expect(page.locator("#search-input")).toHaveValue(query);
  await expect(searchKind(page, "Book sections")).toHaveAttribute("aria-current", "true");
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

installedTest("A query that matches only book sections lists them, with the count and the next page", async ({ page }) => {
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
  await expect(searchKind(page, "Book sections")).toHaveAttribute("aria-current", "true");
  const total = await searchKindCount(page, "Book sections");
  const sections = page.locator(".results > .hit-section");
  await expect(sections).toHaveCount(Math.min(total, 50));
  expect(await listedRows(page)).toBe(total);
  await expect(page.getByRole("button", { name: "Show more results" })).toHaveCount(0);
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

installedTest("On a desktop the kinds stand in a column beside the list", async ({ page }) => {
  await installLibrary(page);
  await page.setViewportSize({ width: 1280, height: 900 });
  await page.goto("#/search?q=fireball");
  await waitResults(page, "fireball");
  const stops = await searchStrip(page).locator(".jump").evaluateAll((links) => links.map((link) => {
    const box = link.getBoundingClientRect();
    return { left: Math.round(box.left), top: Math.round(box.top) };
  }));
  expect(new Set(stops.map((stop) => stop.left)).size).toBe(1);
  expect(new Set(stops.map((stop) => stop.top)).size).toBe(stops.length);
  const strip = (await searchStrip(page).boundingBox())!;
  const list = (await page.locator(".results").boundingBox())!;
  expect(strip.x + strip.width).toBeLessThanOrEqual(list.x);
  // The excerpt stands in the row, so a row is one line.
  const row = page.locator(".results > .hit").first();
  expect((await row.boundingBox())!.height).toBeLessThan(50);
  await searchKind(page, "Spells").click();
  await expect(searchKind(page, "Spells")).toHaveAttribute("aria-current", "true");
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
  await expect(page.locator(".search-none")).not.toContainText("Check the spelling");
  await expect(page.locator(".search-none")).toContainText("Use fewer words, or clear a filter.");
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
  await expect(searchKind(page, "Spells")).toHaveAttribute("aria-current", "true");
  // The corrected query is strong, so no second correction follows it.
  await expect(page.getByTestId("did-you-mean")).toHaveCount(0);

  // A miss that has no near name keeps the generic advice and shows no correction.
  await page.goto("#/search?q=zzzzqqqq");
  await waitResults(page, "zzzzqqqq");
  await expect(page.getByTestId("did-you-mean")).toHaveCount(0);
  await expect(page.locator(".search-none")).toContainText("Check the spelling, or use fewer words.");

  // Queries that find results, and a word that is spelled right, get none.
  for (const text of ["fireball", "magic", "firebal"]) {
    await page.goto(`#/search?q=${encodeURIComponent(text)}`);
    await waitResults(page, text);
    await expect(page.getByTestId("did-you-mean")).toHaveCount(0);
  }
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
  await expect(page.locator(".search-none")).toHaveCount(0);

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

installedTest("The Book button names the book above the results of a new query, and one tap removes it (#974)", async ({ page }) => {
  const core = corpus.catalog.sources.find((source: any) => source.id === "core-rulebook")!;
  const sources = () => new URLSearchParams(new URL(page.url()).hash.split("?")[1] ?? "").getAll("source");
  await installLibrary(page);
  await page.goto("#/search?q=fireball&source=core-rulebook");
  await waitResults(page, "fireball");
  const button = searchFilter(page, "book");
  await expect(button).toHaveText(core.title);

  // A new query and "All" both keep the book, and the page still names it.
  await page.locator("#search-input").fill("cure");
  await waitResults(page, "cure");
  await searchKind(page, "Spells").click();
  await expect.poll(sources).toEqual(["core-rulebook"]);
  await searchKind(page, "All").click();
  await expect.poll(sources).toEqual(["core-rulebook"]);
  await expect(button).toHaveText(core.title);
  await page.getByRole("button", { name: `Clear ${core.title}`, exact: true }).click();
  await expect(button).toBeFocused();
  await expect.poll(sources).toEqual([]);

  // A phone types the curly apostrophe; the name box folds it as the search does (#975).
  await waitResults(page, "cure");
  const group = await openBooks(page);
  await group.getByRole("searchbox", { name: "Filter publications by name" }).fill("adventurer\u2019s");
  await expect(group.locator(".chip").first()).toContainText("Adventurer");
});

installedTest("The Book menu says when no book of the results has the typed name (#974)", async ({ page }) => {
  await onlyCoreRulebook(page);
  await page.goto("#/search?q=fireball");
  await waitResults(page, "fireball");
  await expect(page.locator("#inactive-matches")).toHaveText(/^\+[\d,]+ in inactive books$/);
  const group = await openBooks(page);
  await group.getByRole("searchbox", { name: "Filter publications by name" }).fill("zzzz");
  await expect(group.locator(".publication-summary")).toHaveText("No publication in your active results matches “zzzz”.");
});

installedTest("Search opens a rule at the section that the words name (#974)", async ({ page }) => {
  await installLibrary(page);
  await searchFromHeader(page, "flaming burst");
  // The sections of one name are one row, which opens in place.
  const fold = page.locator(".results > .hit-group").filter({ has: page.locator("summary .hit-meta", { hasText: /^Rule/ }) }).first();
  await fold.locator("summary").click();
  const row = fold.locator("a.hit-link[href*='?a=']").first();
  await expect(row).toBeVisible();
  await row.click();
  await expect(page.locator("main").getByRole("heading", { name: /^Flaming Burst/i }).first()).toBeInViewport();
  expect(await page.evaluate(() => window.scrollY)).toBeGreaterThan(0);
});

installedTest("A kind without a match keeps the strip, whose counts lead to the kinds that have some (#974)", async ({ page }) => {
  await installLibrary(page);
  await page.goto("#/search?q=spring%20attack&kind=haunt");
  await waitResults(page, "spring attack");
  await expect(page.locator(".search-none")).toBeVisible();
  await expect(searchKind(page, "Haunts")).toHaveAttribute("aria-current", "true");
  expect(await searchKindCount(page, "Haunts")).toBe(0);
  expect(await searchKindCount(page, "Feats")).toBeGreaterThan(0);
  await searchKind(page, "Feats").click();
  await expect(page.locator(".results .hit-title").first()).toHaveText("Spring Attack");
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

installedTest("A match in a title keeps the color of the title, in light and dark (#986)", async ({ page }) => {
  await installLibrary(page);
  await page.goto("#/search?q=fireball&kind=spell");
  await waitResults(page, "fireball");
  for (const colorScheme of ["light", "dark"] as const) {
    await page.emulateMedia({ colorScheme });
    // The mark has no background of its own, so its contrast is that with the page behind it.
    const contrast = await page.locator(".results .hit-title mark").first().evaluate((mark) => {
      const clear = (el: Element) => /^(transparent|rgba\(.*, 0\))$/.test(getComputedStyle(el).backgroundColor);
      let behind: Element = mark;
      while (clear(behind) && behind.parentElement) behind = behind.parentElement;
      const parts = (color: string) => color.match(/[\d.]+/g)!.slice(0, 3).map(Number);
      const luminance = (color: string) => {
        const [r, g, b] = parts(color).map((value) => {
          const c = value / 255;
          return c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4;
        });
        return 0.2126 * r + 0.7152 * g + 0.0722 * b;
      };
      const css = getComputedStyle(mark);
      const [low, high] = [luminance(css.color), luminance(getComputedStyle(behind).backgroundColor)].sort((a, b) => a - b);
      return { ratio: (high + 0.05) / (low + 0.05), same: css.color === getComputedStyle(mark.parentElement!).color };
    });
    expect(contrast.same, colorScheme).toBe(true);
    expect(contrast.ratio, colorScheme).toBeGreaterThanOrEqual(4.5);
  }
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
  const show = page.getByRole("button", { name: /^\+[\d,]+ in inactive books$/ });
  const hide = page.getByRole("button", { name: "Hide inactive books" });
  const missile = page.locator('.results a[href="#/entry/ref/spell/magic-missile"]');
  await show.press("Enter");
  await expect(hide).toBeFocused();
  const more = page.getByRole("button", { name: "Show more results" });
  const jump = page.getByRole("button", { name: "Jump to inactive matches" });
  await expect(missile).toContainText("Inactive");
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

test("A link that follows the typing at once opens its page, and Back keeps the words (#1431)", async ({ page }) => {
  // The page hears of a new address one event after the click. Hold that event back, so the pause
  // after the last key always ends in the gap.
  await page.addInitScript(() => {
    window.addEventListener("hashchange", (event) => {
      if (!event.isTrusted) return;
      event.stopImmediatePropagation();
      const { oldURL, newURL } = event;
      setTimeout(() => window.dispatchEvent(new HashChangeEvent("hashchange", { oldURL, newURL })), 400);
    }, true);
  });
  await installLibrary(page);
  // Types and follows the link in one task, or as soon as the link is there.
  const typeAndFollow = (field: string, text: string, link: string) =>
    page.evaluate(async ([field, text, link]) => {
      const input = document.querySelector<HTMLInputElement>(field)!;
      input.value = text;
      input.dispatchEvent(new Event("input", { bubbles: true }));
      while (!document.querySelector(link)) await new Promise(requestAnimationFrame);
      document.querySelector<HTMLElement>(link)!.click();
    }, [field, text, link]);

  await page.goto("#/search?q=fir");
  await waitResults(page, "fir");
  await typeAndFollow("#search-input", "fireball", '.results a[href="#/entry/ref/spell/fireball"]');
  await expect(page.getByTestId("entry-title")).toHaveText("Fireball");
  await page.goBack();
  await expect(searchField(page)).toHaveValue("fireball");
  await waitResults(page, "fireball");

  await typeAndFollow("#search-input", "fireballs", 'header a[href="#/books"]');
  await expect(page.getByRole("heading", { name: "Books", level: 1 })).toBeVisible();

  await page.goto("#/browse/kind/feat");
  await expect(page.locator("#list-filter")).toBeVisible();
  await typeAndFollow("#list-filter", "dodge", 'header a[href="#/books"]');
  await expect(page.getByRole("heading", { name: "Books", level: 1 })).toBeVisible();
  await page.waitForTimeout(500);
  await expect(page).toHaveURL(/#\/books$/);

  await typeAndFollow("#book-find", "core", 'header a[href="#/settings"]');
  await expect(page.getByRole("heading", { name: "Settings", level: 1 })).toBeVisible();
});

test("German discovery offline keeps English search and canonical filters and sort keys", async ({ page, context, server }) => {
  test.setTimeout(300_000);
  await page.setViewportSize({ width: 390, height: 844 });
  await installLibrary(page);
  await waitControlled(page);
  await page.evaluate(() => localStorage.setItem("cast-iron-ui-language", "de"));
  await goOffline(context, server);
  await page.reload();
  await expect(page.locator("html")).toHaveAttribute("lang", "de");
  await expect(page.locator("#header-search")).toHaveAccessibleName("Suche");
  const spells = page.getByRole("link", { name: /^Zauber(?: [\d,]+)?$/ }).first();
  await expect(spells).toBeVisible();

  await page.goto("#/search?q=fireball");
  await waitResults(page, "fireball");
  await expect(searchField(page)).toHaveAttribute("placeholder", "Suchen oder Link einfügen");
  await expect(searchField(page)).toHaveAccessibleName("Regeln durchsuchen");
  await expect(page.locator(".search-clear")).toHaveAccessibleName("Suche leeren");
  await expect(page.locator(".search-cancel")).toHaveAccessibleName("Abbrechen");
  await page.locator("#part-choice .named-field").click();
  await searchKind(page, "Zauber").click();
  const schools = await openSearchFilter(page, "school");
  const evocation = schools.getByRole("checkbox", { name: /^Schule Hervorrufung, / });
  await evocation.check();
  await expect.poll(() => page.evaluate(() => decodeURIComponent(location.hash))).toMatch(/facet=school:evocation/i);
  await expect.poll(() => hitTitles(page)).toContain("Fireball");
  const sharedHash = new URL(page.url()).hash;
  await page.reload();
  await waitResults(page, "fireball");
  expect(new URL(page.url()).hash).toBe(sharedHash);
  await expect.poll(() => hitTitles(page)).toContain("Fireball");

  await page.getByRole("button", { name: "Liste teilen" }).click();
  const link = page.getByRole("textbox", { name: "Cast-Iron-Link" });
  await expect(link).toBeVisible();
  expect(decodeURIComponent(new URL(await link.inputValue()).hash)).toContain("school:evocation");
  await page.getByRole("button", { name: "Liste teilen" }).click();

  await page.getByRole("button", { name: "Suche speichern" }).click();
  const editor = page.locator(".search-editor");
  await editor.getByRole("textbox", { name: "Name der Suche" }).fill("   ");
  await editor.getByRole("button", { name: "Speichern", exact: true }).click();
  await expect(editor.getByRole("alert")).toHaveText("Gib einen Namen für diese Suche ein.");
  await editor.getByRole("button", { name: "Abbrechen", exact: true }).click();

  await page.goto("#/search?q=fireball&source=no-such-book");
  const missing = page.getByTestId("missing-book-hint");
  await expect(missing).toContainText("Ein Buch in diesem Link fehlt in deiner Bibliothek.");
  const remove = missing.getByRole("button", { name: "Fehlendes Buch aus der Suche entfernen" });
  await expect(remove).toHaveText("Buchfilter entfernen");
  await remove.click();
  await expect(missing).toHaveCount(0);

  await page.goto("#/browse/kind/spell?source=no-such-book");
  await expect(page.getByText("Dieses Buch fehlt in deiner Bibliothek. Die Liste zeigt daher alle Zauber.")).toBeVisible();
  await page.goto("#/browse/kind/feat?name=no-such-feat-1486");
  await expect(page.getByText("Talente: Keine Treffer für „no-such-feat-1486“.")).toBeVisible();

  await page.goto("#/browse/kind/creature?sort=cr");
  await expect(page.getByRole("heading", { name: "Kreaturen", exact: true })).toBeVisible();
  await expect(page.locator(".creature-bar")).toContainText("HG");
  await page.locator("#creature-terrain").click();
  const terrain = page.locator("dialog[open]");
  await expect(terrain.getByText("Klima", { exact: true })).toBeVisible();
  await terrain.getByRole("button", { name: "Kalt", exact: true }).click();
  await expect(terrain.getByText("Allgemeine Lebensräume", { exact: true })).toBeVisible();
  await terrain.getByRole("button", { name: /Kreaturen anzeigen$/ }).click();
  await expect.poll(() => decodeURIComponent(new URL(page.url()).hash)).toContain("climate:cold");

  await page.setViewportSize({ width: 1280, height: 900 });
  await page.goto("#/browse/kind/item");
  await expect(page.getByRole("heading", { name: "Gegenstände", exact: true })).toBeVisible();
  const sort = page.getByRole("combobox", { name: "Sortieren" });
  await sort.selectOption({ label: "Niedrigster Preis" });
  await expect(sort).toHaveValue("price");
  await expect.poll(() => new URL(page.url()).hash).toContain("sort=price");
  await page.setViewportSize({ width: 390, height: 844 });

  await page.goto("#/books");
  await expect(page.getByRole("heading", { name: "Bücher", exact: true })).toBeVisible();
  await expect(page.getByRole("searchbox", { name: "Buch suchen" })).toBeVisible();
  expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(390);
  expect(corpus.catalog.sources.some((book: any) => book.id === "core-rulebook")).toBe(true);
  const core = page.locator('[data-book-id="core-rulebook"] a.book-directory-row');
  await expect(core).toHaveAttribute("href", "#/browse/book/core-rulebook");
  await core.click();
  await expect(page.locator("#part-choice")).toContainText("Kapitel");
  await page.goto("#/browse/book/core-rulebook/no-such-chapter");
  await expect(page.getByRole("heading", { name: "Kapitel nicht verfügbar", exact: true })).toBeVisible();
  await expect(page.getByRole("link", { name: "Buch öffnen", exact: true })).toHaveAttribute("href", "#/browse/book/core-rulebook");

  await page.evaluate(() => localStorage.setItem("cast-iron-ui-language", "en"));
  await page.goto(sharedHash);
  await page.reload();
  await waitResults(page, "fireball");
  await expect(page.locator("html")).toHaveAttribute("lang", "en");
  await expect(searchField(page)).toHaveAttribute("placeholder", "Search or paste a link");
  await expect.poll(() => hitTitles(page)).toContain("Fireball");
});
