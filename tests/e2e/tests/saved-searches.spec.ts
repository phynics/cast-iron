import { test, installedTest, expect, goOffline, loadCorpus, type Page } from "./fixtures";
import { allSpellRows, installLibrary, levelHead, openSearchFilter, searchFilter, spellChoices, storedMeta, visibleWithout, waitControlled, waitHomeIdle, waitReady, waitResults, writeMeta } from "./helpers";

const creatures = "#/browse/kind/creature?facet=creature_type:undead&facet=creature_type:aberration&facet=cr:3&facet=cr:4&facet=cr:5&facet=cr:6&sort=cr";
const spells = "#/spells/Wizard?spell_level=3&school=evocation";
const corpus = loadCorpus();
const button = (page: Page, name: string) => page.getByRole("button", { name, exact: true });
const saved = (page: Page) => page.getByRole("region", { name: "Saved searches" });
const phone = { width: 390, height: 844 };
const backupNote = "Saved searches stay in this browser profile. Backups don’t include them.";

async function save(page: Page, name: string) {
  await button(page, "Save search").press("Enter");
  const input = page.getByLabel("Search name");
  await expect(input).toBeFocused();
  await expect(page.getByText(backupNote, { exact: true })).toBeVisible();
  await expect(input).toHaveAccessibleDescription(backupNote);
  await input.fill(name);
  await input.press("Enter");
  await expect(page.getByText("Saved in Search.")).toBeVisible();
  await expect(button(page, "Save search")).toBeFocused();
}

async function checkCreatures(page: Page) {
  const off: string[] = await storedMeta(page, "disabled_books") ?? [];
  const expected = corpus.catalog.entries.filter(stub => {
    if (stub.kind !== "creature" || !visibleWithout(stub, off)) return false;
    const entry: any = corpus.entries.get(stub.id);
    return ["undead", "aberration"].includes(entry.fields.creature_type) &&
      [entry.fields, ...(entry.stat_sets ?? [])].some(row => row.cr?.twenty_fourths >= 72 && row.cr.twenty_fourths <= 144);
  }).map(stub => stub.id).sort();
  expect(expected.length).toBeGreaterThan(0);
  await expect(button(page, "CR: 3 to 6")).toBeVisible();
  await expect.poll(() => page.locator('main .entry-list a[href^="#/entry/"]').evaluateAll(
    links => links.map(link => (link as HTMLAnchorElement).hash.slice("#/entry/".length)).sort(),
  )).toEqual(expected);
  await expect(page.locator("main .letter-head").first()).toContainText("CR 3");
  await expect(page.locator("main .letter-head").last()).toContainText("CR 6");
}

async function checkSpells(page: Page) {
  const off: string[] = await storedMeta(page, "disabled_books") ?? [];
  const ids = new Set(corpus.catalog.entries.filter(stub => visibleWithout(stub, off)).map(stub => stub.id));
  const level = [...corpus.entries.values()].filter(entry => entry.kind === "spell" && ids.has(entry.id) &&
    entry.fields?.levels?.some((l: any) => l.class === "Wizard" && l.level === 3));
  const expected = spellChoices(level, entry => entry.id)
    .filter(entry => String(entry.fields?.school ?? "").toLowerCase().split(/[[(]/)[0].trim() === "evocation")
    .map(entry => entry.title).sort();
  expect(expected.length).toBeGreaterThan(0);
  await expect(page.locator("main .spell-name").first()).toBeVisible();
  await allSpellRows(page);
  await expect(levelHead(page, 3)).toBeVisible();
  await expect(page.locator("main .level-head")).toHaveCount(1);
  const titles = await page.locator("main .spell-row:not(.mythic-row) .spell-name").allInnerTexts();
  expect(titles.sort()).toEqual(expected);
  return titles;
}

test("Named lists survive an offline restart, Back, clearing recents, a rename and a removal", async ({ openProfile }) => {
  let context = await openProfile();
  let page = await context.newPage();
  await page.setViewportSize(phone);
  await installLibrary(page);
  await waitControlled(page);
  await page.goto(creatures);
  await checkCreatures(page);
  await save(page, "Dungeon");
  await page.goto(spells);
  const titles = await checkSpells(page);
  await save(page, "Hot spells");
  await writeMeta(page, "recent_searches", ["wolf"]);
  await context.close();

  context = await openProfile({ offline: true });
  page = await context.newPage();
  await page.setViewportSize(phone);
  await page.goto("#/settings");
  await expect(button(page, "Save a backup")).toHaveAccessibleDescription(backupNote);
  await expect(page.getByText(backupNote, { exact: true })).toBeVisible();
  await page.goto("#/search");
  await waitReady(page);
  await button(page, "Clear recent searches").click();
  await expect(saved(page).getByRole("link")).toHaveCount(2);
  await saved(page).getByText("Dungeon").click();
  await expect.poll(() => new URL(page.url()).hash).toBe(creatures);
  await checkCreatures(page);
  await page.locator("main .entry-list > li > a").first().click();
  await expect(page.getByTestId("entry-title")).toBeVisible();
  await page.goBack();
  await checkCreatures(page);
  await page.goto("#/search");
  await button(page, "Edit Dungeon").click();
  await expect(page.getByLabel("Search name")).toHaveAccessibleDescription(backupNote);
  await page.getByLabel("Search name").fill("Crypt");
  await button(page, "Rename").click();
  await expect(button(page, "Edit Crypt")).toBeFocused();
  await button(page, "Edit Crypt").click();
  await button(page, "Remove search").click();
  await expect(saved(page).getByRole("link")).toHaveCount(1);
  await page.reload();
  await saved(page).getByText("Hot spells").click();
  await expect.poll(() => new URL(page.url()).hash).toBe(spells);
  expect(await checkSpells(page)).toEqual(titles);
});

installedTest("Saving before the debounce keeps the latest search and scope, and a duplicate name cannot replace it", async ({ page }) => {
  await installLibrary(page);
  await page.goto("#/search?q=ice&kind=spell");
  await waitResults(page, "ice");
  await page.locator("#search-input").evaluate((node: HTMLInputElement) => {
    node.value = "fire";
    node.dispatchEvent(new Event("input", { bubbles: true }));
    document.querySelector<HTMLButtonElement>("#save-search")!.click();
  });
  await page.getByLabel("Search name").fill("Flame");
  await button(page, "Save").click();
  await expect(page.getByText("Saved in Search.")).toBeVisible();
  await page.goto("#/search?q=wind");
  await waitResults(page, "wind");
  await button(page, "Save search").click();
  await page.getByLabel("Search name").fill("Flame");
  await button(page, "Save").click();
  await expect(page.getByText(/already taken/)).toBeVisible();
  await expect(page.getByLabel("Search name")).toBeFocused();
  await page.keyboard.press("Escape");
  await expect(button(page, "Save search")).toBeFocused();
  await page.goto("#/search");
  await saved(page).getByText("Flame").press("Enter");
  await waitResults(page, "fire");
  await expect(page).toHaveURL(/#\/search\?q=fire&kind=spell$/);
});

test("A copied list survives setup in another profile and uses its books offline", async ({ page, openProfile, baseURL, server }) => {
  await page.addInitScript(() => {
    Object.defineProperties(navigator, {
      share: { value: undefined },
      clipboard: { value: { writeText: async (link: string) => { (window as any).copied = link; } } },
    });
  });
  await installLibrary(page);
  const copy = async (path: string) => {
    await button(page, "Share list").press("Enter");
    await expect(button(page, "Share…")).toHaveCount(0);
    await button(page, "Copy Cast Iron link").click();
    await expect(page.getByText("Link copied.")).toBeVisible();
    const link = await page.evaluate(() => (window as any).copied);
    expect(link).toBe(baseURL + path + "&shared=1");
    return link;
  };
  await page.goto(creatures);
  await checkCreatures(page);
  await save(page, "Private campaign");
  const creatureLink = await copy(creatures);
  await page.goto(spells);
  const titles = await checkSpells(page);
  const spellLink = await copy(spells);

  const other = await openProfile();
  const reader = await other.newPage();
  await reader.setViewportSize(phone);
  await reader.goto(creatureLink);
  await expect(button(reader, "Download")).toBeVisible();
  await writeMeta(reader, "book_defaults", "done");
  await button(reader, "Download").click();
  await waitReady(reader);
  await waitControlled(reader);
  await expect(reader).toHaveURL(creatureLink);
  await expect(reader.getByText(/This list uses your active books/)).toBeVisible();
  await checkCreatures(reader);
  await goOffline(other, server);
  await reader.goto(spellLink);
  expect(await checkSpells(reader)).toEqual(titles);
  await reader.locator("main .spell-name").first().click();
  await expect(reader.getByTestId("entry-title")).toBeVisible();
  await reader.goBack();
  await expect(reader).toHaveURL(spellLink);
  expect(await checkSpells(reader)).toEqual(titles);
  await writeMeta(reader, "disabled_books", ["core-rulebook"]);
  await reader.reload();
  await expect(reader.getByText(/This list uses your active books/)).toBeVisible();
  await expect(reader.locator("main .list-count")).toContainText("spells");
  expect((await checkSpells(reader)).length).toBeLessThan(titles.length);
  expect(await storedMeta(reader, "disabled_books")).toEqual(["core-rulebook"]);
  await writeMeta(reader, "disabled_books", corpus.catalog.sources.filter(b => b.id !== "core-rulebook").map(b => b.id));
  await reader.reload();
  await waitReady(reader);
  await reader.goto(spells + "&book=core-rulebook&shared=1");
  await checkSpells(reader);
  await expect(reader.getByText(/Some filters are unavailable/)).toHaveCount(0);
});

installedTest("Native sharing keeps only list criteria and obsolete filters are visible", async ({ page, baseURL }) => {
  await page.addInitScript(() => {
    Object.defineProperties(navigator, {
      canShare: { value: () => true },
      share: { value: async (payload: ShareData) => { (window as any).shared = payload; } },
    });
  });
  await installLibrary(page);
  await page.goto(creatures + "&pick=private&tracking=chat");
  await button(page, "Share list").click();
  await expect(page.getByText(/Some filters are unavailable/)).toHaveCount(0);
  await button(page, "Share…").click();
  expect(await page.evaluate(() => (window as any).shared)).toEqual({ url: baseURL + creatures + "&shared=1" });
  await page.goto("#/spells/Wizard?school=obsolete&shared=1");
  await expect(page.getByText(/Some filters are unavailable/)).toBeVisible();
  await page.goto("#/");
  await page.getByText("Open a Cast Iron link").click();
  const field = page.getByLabel("Paste an entry link");
  await field.fill(baseURL + "#/browse/kind/creature?sort=obsolete&shared=1");
  await field.press("Enter");
  await expect(page.getByText(/Some filters are unavailable/)).toBeVisible();
});

installedTest("Changing the query hides a previous share link immediately", async ({ page, baseURL }) => {
  await installLibrary(page);
  await page.goto("#/search?q=ice&kind=spell");
  await waitResults(page, "ice");
  await button(page, "Share list").click();
  const link = page.getByLabel("Cast Iron link", { exact: true });
  await expect(link).toHaveValue(baseURL + "#/search?q=ice&kind=spell&shared=1");
  // Click before the DOM has time to remove the stale panel.
  await page.locator("#search-input").evaluate((node: HTMLInputElement) => {
    Object.defineProperty(navigator, "clipboard", {
      value: { writeText: async (url: string) => { (window as any).copied = url; } },
    });
    const copy = document.querySelector<HTMLButtonElement>(".search-actions .entry-sharing button:not(.btn-primary)")!;
    node.value = "fire";
    node.dispatchEvent(new Event("input", { bubbles: true }));
    copy.click();
  });
  await expect(link).toHaveCount(0);
  expect(await page.evaluate(() => (window as any).copied)).toBeUndefined();
  await button(page, "Share list").click();
  const updated = baseURL + "#/search?q=fire&kind=spell&shared=1";
  await expect(link).toHaveValue(updated);
  await button(page, "Copy Cast Iron link").click();
  await expect.poll(() => page.evaluate(() => (window as any).copied)).toBe(updated);
});

installedTest("A filter-only search reopens with editable scope and level", async ({ page }) => {
  await installLibrary(page);
  const path = "#/search?kind=spell&facet=spell_level:3";
  await page.goto(path);
  await waitResults(page, "");
  await expect(searchFilter(page, "spell_level")).toHaveText("Level 3");
  await save(page, "Third level");
  await page.goto("#/search");
  await saved(page).getByText("Third level").press("Enter");
  await waitResults(page, "");
  expect(new URL(page.url()).hash).toBe(path);
  const panel = await openSearchFilter(page, "spell_level");
  await panel.getByRole("checkbox", { name: /^Level 3,/ }).uncheck();
  await expect(page).toHaveURL(/#\/search\?kind=spell$/);
});

installedTest("A list opened from a book saves and shares an editable active-book filter", async ({ page, baseURL }) => {
  await installLibrary(page);
  await page.goto("#/browse/kind/creature?source=bestiary&facet=creature_type:dragon");
  const target = "#/browse/kind/creature?facet=creature_type:dragon&facet=book:bestiary";
  await save(page, "Bestiary dragons");
  await button(page, "Share list").click();
  await expect(page.getByLabel("Cast Iron link", { exact: true })).toHaveValue(baseURL + target + "&shared=1");
  await page.goto("#/search");
  await saved(page).getByText("Bestiary dragons").click();
  await expect.poll(() => new URL(page.url()).hash).toBe(target);
  await expect(page.locator("main .entry-list a").first()).toBeVisible();
  await expect(page.getByText(/Some filters are unavailable/)).toHaveCount(0);
  await writeMeta(page, "disabled_books", ["bestiary"]);
  await page.reload();
  await expect(page.getByText(/Some filters are unavailable/)).toBeVisible();
  await expect(page.locator("main .entry-list a")).toHaveCount(0);
  // Even if the reader has no books with creatures, the chosen book must be removable.
  await page.setViewportSize(phone);
  await writeMeta(page, "disabled_books", corpus.catalog.sources.map(b => b.id));
  await page.reload();
  await page.getByRole("button", { name: /^More filters/ }).click();
  const book = page.getByRole("dialog").getByRole("group", { name: "Book", exact: true }).getByRole("button");
  await expect(book).toHaveAttribute("aria-pressed", "true");
  await book.click();
  await expect(book).toHaveAttribute("aria-pressed", "false");
});

installedTest("Share and Star offer rendered headings and only Star includes personal picks", async ({ page, baseURL, openProfile, server }) => {
  await installLibrary(page);
  await writeMeta(page, "disabled_books", []);
  await page.reload();
  await waitHomeIdle(page);
  const share = page.getByRole("combobox", { name: "Link to" });
  const star = page.getByRole("combobox", { name: "Heading to star" });
  const keys = (picker: typeof share) => picker.locator("option").evaluateAll(
    options => options.map(option => (option as HTMLOptionElement).value).filter(Boolean),
  );

  await page.goto("#/entry/ref/class/wizard");
  await button(page, "Share Wizard").click();
  await button(page, "Star a heading").click();
  await expect(share).toBeVisible();
  await expect(star).toBeVisible();
  expect(await keys(share)).toEqual(await keys(star));
  await expect(share.locator("option").filter({ hasText: /archetypes by feature/i })).toHaveCount(0);

  await page.setViewportSize(phone);
  const elf = "#/entry/ref/race/elf";
  await page.goto(elf);
  const alternate = page.locator(".alt-list li").filter({ has: page.locator(".alt-name > b", { hasText: /^Darkvision$/ }) });
  await alternate.locator(".alt-btn").click();
  await expect(page.locator("#h-pick-darkvision")).toBeVisible();
  await button(page, "Share Elf").click();
  await button(page, "Star a heading").click();
  await expect(star).toBeVisible();
  await share.selectOption("trait-keen-senses");
  const target = elf + "?a=trait-keen-senses";
  await expect(page.getByLabel("Cast Iron link", { exact: true })).toHaveValue(baseURL + target);
  // An uninstalled visitor can reach this trait without fetching its separate entry.
  const visitor = await (await openProfile()).newPage();
  await server.clearLog();
  await visitor.goto(await page.getByLabel("Cast Iron link", { exact: true }).inputValue());
  await expect(visitor.locator("#h-trait-keen-senses")).toBeInViewport();
  await expect(visitor.locator("#h-trait-keen-senses a")).toContainText("Keen Senses");
  await expect(visitor.getByText(/linked heading is missing/)).toHaveCount(0);
  expect((await server.requests()).filter(path => path.includes("/entries/"))).toHaveLength(1);
  const personal = await keys(star);
  expect(personal).toContain("pick-darkvision");
  expect(await keys(share)).toEqual(personal.filter(key => !key.startsWith("pick-")));
  await star.selectOption("trait-keen-senses");
  const saveHeading = page.locator(".heading-star .star-btn");
  await expect(saveHeading).not.toHaveAttribute("aria-disabled", "true");
  await saveHeading.click();
  await expect(saveHeading).toHaveAttribute("aria-pressed", "true");
  // Capture the very first render, before Home finishes checking the heading.
  await page.evaluate(() => {
    const observer = new MutationObserver(() => {
      const link = document.querySelector(".home-heading");
      if (link) {
        (window as any).firstHref = link.getAttribute("href");
        observer.disconnect();
      }
    });
    observer.observe(document.body, { childList: true, subtree: true });
  });
  await page.goto("#/");
  const savedLink = page.locator(".home-heading").filter({ hasText: /Keen Senses/i });
  await expect(savedLink).toHaveAttribute("href", target);
  expect(await page.evaluate(() => (window as any).firstHref)).toBe(target);
  await savedLink.click();
  await expect(page.locator("#h-trait-keen-senses")).toBeFocused();
});
