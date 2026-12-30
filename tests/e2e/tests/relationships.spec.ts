import { installedTest as test, expect, loadCorpus } from "./fixtures";
import { bookSources, writeMeta, waitReady, allSpellRows, bookReadingOrder, bookTrees, chapterLinks, firstBookPlacement, installLibrary, leaveSearch, levelHead, listedChapterTitles, openBookContents, openBookEntry, openSearch, searchKind, stripLink, waitControlled, waitHomeIdle, spellChoices, spellSeries } from "./helpers";

const corpus = loadCorpus();
const entries = [...corpus.entries.values()];
/** The text of inline nodes, like `plain_text` in the client. */
const plainText = (inlines: any[] = []): string =>
  inlines.map((inline) => (inline.t === "text" ? inline.v : plainText(inline.c))).join("");
const related = (entry: (typeof entries)[number], kind: string) =>
  entry.relations?.filter((r: any) => r.kind === kind) ?? [];

test.beforeEach(async ({ page, context }) => {
  await installLibrary(page);
  await waitControlled(page);
  await context.setOffline(true);
});

test("race racial traits and class archetypes link in both directions", async ({ page }) => {
  const trait = entries.find((e) => e.kind === "racial_trait" && related(e, "part").length > 0)!;
  const traitId = trait.id;
  const race = corpus.entries.get(related(trait, "part")[0].target)!;
  await page.goto(`#/entry/${race.id}`);
  await expect(page.getByRole("heading", { name: race.title, level: 1 })).toBeVisible();
  await expect(page.locator("#rel-traits")).toHaveText(/^(Alternate racial|Racial) traits [\d,]+$/);
  // A race can list one trait from two books, so pick the link by the exact entry, not by its title.
  // Its row opens the text, and the link to its own page is in there.
  const own = page.locator(`.alt-row a[href="#/entry/${traitId}"]`);
  await page.locator(".alt-row").filter({ has: page.locator(`a[href="#/entry/${traitId}"]`) }).locator("> summary").click();
  await own.click();
  await expect(page).toHaveURL(new RegExp(`#/entry/${traitId.replaceAll("/", "\\/")}$`));
  await expect(page.getByRole("heading", { name: trait.title, level: 1 })).toBeVisible();
  // The racial trait names its kind and its race in the metadata line (#574); no end panel does.
  const traitMeta = page.locator(".entry-meta");
  await expect(traitMeta.getByRole("link", { name: /^(Alternate|Standard) racial trait$/ })).toBeVisible();
  await expect(page.locator("#rel-part")).toHaveCount(0);
  await traitMeta.locator(`a[href="#/entry/${race.id}"]`).click();
  await expect(page).toHaveURL(new RegExp(`#/entry/${race.id.replaceAll("/", "\\/")}$`));

  const classEntry = entries.find((e) => e.kind === "class" &&
    entries.some((a) => a.kind === "archetype" && related(a, "archetype").some((r: any) => r.target === e.id)))!;
  const archetype = entries.find((a) => a.kind === "archetype" && related(a, "archetype").some((r: any) => r.target === classEntry.id))!;
  await page.goto(`#/entry/${classEntry.id}`);
  // The class page lists its archetypes in the Archetypes section (#170, part D).
  await page.locator(".arch-list").waitFor();
  await page.locator(`.arch-list a[href="#/entry/${archetype.id}"]`).click();
  await expect(page).toHaveURL(new RegExp(`#/entry/${archetype.id.replaceAll("/", "\\/")}$`));
  // The archetype names its class in the metadata line (#574); no end panel does.
  const archetypeMeta = page.locator(".entry-meta");
  await expect(archetypeMeta.getByRole("link", { name: "Archetype", exact: true })).toBeVisible();
  await expect(page.locator("#rel-archetype-of")).toHaveCount(0);
  await archetypeMeta.locator(`a[href="#/entry/${classEntry.id}"]`).click();
  await expect(page).toHaveURL(new RegExp(`#/entry/${classEntry.id.replaceAll("/", "\\/")}$`));
});

test("spell lists filter by class, level, and query; search supports source filters", async ({ page }) => {
  const classLevels = new Map<string, number>();
  for (const entry of entries) {
    for (const level of entry.fields?.levels ?? []) classLevels.set(level.class, (classLevels.get(level.class) ?? 0) + 1);
  }
  const listClass = [...classLevels.entries()].sort((a, b) => b[1] - a[1])[0][0];
  const spell = entries.find((entry) => entry.kind === "spell" &&
    entry.fields?.levels?.some((level: any) => level.class === listClass))!;
  const level = spell.fields.levels.find((level: any) => level.class === listClass).level;
  await page.goto(`#/spells/${encodeURIComponent(listClass)}`);
  await expect(page.getByRole("heading", { name: `${listClass} spells`, level: 1 })).toBeVisible();
  await page.locator("#list-filter").fill(spell.title);
  await expect(page.locator(`.spell-rows a[href="#/entry/${spell.id}"]`)).toBeVisible();
  const matching = entries.filter((entry) => entry.kind === "spell" &&
    entry.title.toLowerCase().includes(spell.title.toLowerCase()) &&
    entry.fields?.levels?.some((level: any) => level.class === listClass));
  await expect(page.locator('.spell-row:not(.mythic-row) a.spell-name')).toHaveCount(matching.length);
  // The name field is route state (#581): typing replaces the history entry, so the typed
  // states add none.
  const hash = () => decodeURIComponent(new URL(page.url()).hash);
  await expect.poll(hash).toContain(`name=${spell.title}`);
  // The write to the address leaves focus in the field.
  await expect(page.locator("#list-filter")).toBeFocused();
  const narrowedCount = (await page.locator(".list-count").innerText()).trim();
  expect(narrowedCount).toMatch(/ of /);
  // Back from a spell shows the typed name and the narrowed count.
  await page.locator(`.spell-rows a[href="#/entry/${spell.id}"]`).click();
  await expect(page).toHaveURL(/#\/entry\//);
  await page.goBack();
  await expect(page.locator("#list-filter")).toHaveValue(spell.title);
  await expect(page.locator(".list-count")).toHaveText(narrowedCount);
  // A school chosen in the filter menu keeps the name. It is the school of the spell: a level that
  // holds no row has no link to press.
  const schoolMenu = page.getByRole("button", { name: /^School: / });
  await schoolMenu.click();
  await page.locator(`#${await schoolMenu.getAttribute("aria-controls")}`).getByRole("checkbox", { name: /, [1-9][\d,]* spells?$/ }).first().check();
  await expect.poll(hash).toMatch(/school=/);
  expect(hash()).toContain(`name=${spell.title}`);
  // A level link, clicked, keeps the name and the school.
  await stripLink(page, level === 0 ? "Cantrips" : `Level ${level}`).click();
  await expect.poll(hash).toContain(`/${level}?`);
  expect(hash()).toContain(`name=${spell.title}`);
  expect(hash()).toMatch(/school=/);
  // The page is the same list, at the heading of the level.
  await expect(levelHead(page, level)).toBeFocused();
  await expect(page.locator("#list-filter")).toHaveValue(spell.title);
  const entriesBefore = await page.evaluate(() => history.length);
  const field = page.locator("#list-filter");
  await field.fill("no-such-spell");
  await expect(field).toHaveValue("no-such-spell");
  // Let that frame write first, so the next check sees only the two events below.
  await expect.poll(hash).toMatch(/name=no-such-spell(&|$)/);
  // Two input events in one frame: the address ends with the last text (#616).
  await field.evaluate((el: HTMLInputElement) => {
    for (const text of ["no-such", "no-such-spell-last"]) {
      el.value = text;
      el.dispatchEvent(new Event("input", { bubbles: true }));
    }
  });
  await expect.poll(hash).toContain("name=no-such-spell-last");
  await field.fill("no-such-spell");
  await expect.poll(hash).toMatch(/name=no-such-spell(&|$)/);
  await expect(page.getByRole("status").filter({ hasText: /No spell on this list matches/ })).toBeVisible();
  await expect(page).toHaveURL(/name=no-such-spell/);
  expect(await page.evaluate(() => history.length)).toBe(entriesBefore);
  // A reload reads the name back from the address.
  await page.reload();
  await expect(page.locator("#list-filter")).toHaveValue("no-such-spell");
  await expect(page.getByRole("status").filter({ hasText: /No spell on this list matches/ })).toBeVisible();
  // Show all clears the name, and Back returns to the narrowed list.
  await page.getByRole("link", { name: "Show all spells" }).click();
  await expect(page).not.toHaveURL(/name=/);
  await expect(page.locator("#list-filter")).toHaveValue("");
  await page.goBack();
  await expect(page).toHaveURL(/name=no-such-spell/);
  await expect(page.locator("#list-filter")).toHaveValue("no-such-spell");

  // From another page: on the list itself, an address that drops only the filters keeps the place.
  await page.goto("#/");
  await waitHomeIdle(page);
  await page.goto(`#/spells/${encodeURIComponent(listClass)}/${level}`);
  await expect(levelHead(page, level)).toBeInViewport();
  await expect(page.locator(`.spell-rows a[href="#/entry/${spell.id}"]`)).toBeVisible();

  const stub = corpus.catalog.entries.find((candidate) => candidate.id === spell.id)!;
  await page.goto(`#/search?q=${encodeURIComponent(spell.title)}&kind=spell&source=${encodeURIComponent(stub.source)}`);
  await expect(page.locator(".results-region")).toHaveAttribute("data-query", spell.title);
  await expect(page.locator(".results .hit").first()).toBeVisible();
  await expect(page.locator(".results .hit-title").filter({ hasText: new RegExp(`^${spell.title.replace(/[.*+?^${}()|[\]\\]/g, "\\$&")}$`) }).first()).toBeVisible();
  const resultHrefs = await page.locator(".results a[href^='#/entry/']").evaluateAll((nodes) => nodes.map((n) => (n as HTMLAnchorElement).hash));
  expect(resultHrefs.length).toBeGreaterThan(0);
  for (const href of resultHrefs) {
    const id = href.replace(/^#\/entry\//, "").split("?")[0];
    expect(corpus.catalog.entries.find((e) => e.id === id)?.source).toBe(stub.source);
  }
});

test("numbered spell series list each member at its own level (#402)", async ({ page }) => {
  const sna = (n: number) => `ref/spell/summon-natures-ally-${n}`;
  const sm = (n: number) => `ref/spell/summon-monster-${n}`;
  const levelOf = (id: string, cls: string) =>
    corpus.entries.get(id)!.fields.levels.find((row: any) => row.class === cls)?.level;
  // The compiled corpus must already hold the printed levels, not the base spell's.
  expect(levelOf(sna(2), "Druid")).toBe(2);
  expect(levelOf(sna(5), "Druid")).toBe(5);
  expect(levelOf(sna(9), "Druid")).toBe(9);
  expect(levelOf(sm(2), "Wizard")).toBe(2);

  // A spell row at a level, selected by the exact entry, since titles repeat across books.
  const row = (level: number, id: string) =>
    page.locator(`.level-group:has(> #level-${level}) .spell-rows a[href="#/entry/${id}"]`);
  const openLevel = async (cls: string, level: number) => {
    await page.goto(`#/spells/${cls}/${level}`);
    await expect(page.getByRole("heading", { name: `${cls} spells`, level: 1, exact: true })).toBeVisible();
    await expect(levelHead(page, level)).toBeInViewport();
    await allSpellRows(page);
  };

  // Druid: each Summon Nature's Ally sits at its own level only.
  await openLevel("Druid", 1);
  await expect(row(1, sna(1))).toHaveCount(1);
  for (const n of [2, 5, 9]) await expect(row(1, sna(n))).toHaveCount(0);
  await openLevel("Druid", 2);
  await expect(row(2, sna(2))).toHaveCount(1);
  await openLevel("Druid", 5);
  await expect(row(5, sna(5))).toHaveCount(1);
  await openLevel("Druid", 9);
  await expect(row(9, sna(9))).toHaveCount(1);

  // Wizard: Summon Monster II sits at level 2 and not at level 1.
  await openLevel("Wizard", 1);
  await expect(row(1, sm(1))).toHaveCount(1);
  await expect(row(1, sm(2))).toHaveCount(0);
  await openLevel("Wizard", 2);
  await expect(row(2, sm(2))).toHaveCount(1);

  // The base spell's Variants panel names each variant with its own levels.
  await page.goto(`#/entry/${sna(1)}`);
  const section = page.locator(".rel-variants");
  await expect(section.getByRole("heading", { name: "Variants", level: 2 })).toBeVisible();
  for (const [id, level] of [[sna(2), 2], [sna(5), 5], [sna(9), 9]] as const) {
    const variant = section.locator(".rel-list li").filter({ has: page.locator(`a[href="#/entry/${id}"]`) });
    await expect(variant).toHaveCount(1);
    await expect(variant.locator(".rel-meta")).toHaveText(new RegExp(`^Druid ${level}(,| ·)`));
  }
});

test("feat pages put the printed rules before the same next steps as the selected chain", async ({ page }) => {
  const power = "ref/feat/power-attack";
  const cleave = "ref/feat/cleave";
  const dodge = "ref/feat/dodge";
  const inactive = corpus.catalog.sources.filter(s => s.third_party || s.category !== "RPG").map(s => s.id);
  await writeMeta(page, "disabled_books", inactive);
  await page.reload();
  await waitReady(page);
  const rich = page.locator(".entry > .rich");
  const next = page.locator('section[aria-labelledby="rel-leads"]');
  const crumbs = page.locator(".entry .crumbs a");
  for (const id of [dodge, cleave, power]) {
    const feat = corpus.entries.get(id)!;
    expect(feat.kind).toBe("feat");
    await page.goto(`#/entry/${id}`);
    await expect(page.getByTestId("entry-title")).toHaveText(feat.title);
    await expect(crumbs).toHaveText(["Feats"]);
    await expect(page.locator(".entry-meta a")).toHaveText(["Combat feat", "Core Rulebook"]);
    await expect(rich.locator(".feat-flavour")).toHaveText(feat.body[0].content[0].v);
    await expect(rich.locator(".feat-flavour + .feat-prereq")).toHaveText(`Prerequisites: ${feat.fields.prerequisites}`);
    await expect(rich.locator(".feat-prereq + h2")).toHaveText("Benefit");
    await expect(rich.locator("h2 + p")).toHaveText(feat.fields.benefit);
    await expect(page.locator(".entry > .rich ~ .sources-line")).toContainText(`Core Rulebook p. ${feat.sources![0].page}`);
    await expect(page.locator("#rel-prereq")).toHaveCount(0);
    if (id === cleave) {
      await expect(rich.getByRole("link", { name: "Power Attack" })).toHaveAttribute("href", `#/entry/${power}`);
      await next.getByRole("link", { name: "Whole chain, 11" }).click();
      await expect(page.locator("#chain-title")).toHaveText("Cleave");
      await expect(page.locator(".chain-meta")).toContainText("11 feats build on it");
      await page.goBack();
      await expect(page.getByTestId("entry-title")).toHaveText("Cleave");
    }
  }
  await expect(next.getByRole("heading")).toHaveText("Next in the chain 25");
  const links = next.locator("li a");
  await expect(links).toHaveText(["Cleave", "Demonic Style", "Furious Focus"]);
  for (const fold of [".rel-mythic", ".rel-stamina", "#entry-backlinks"]) {
    await expect(page.locator(fold)).toHaveJSProperty("open", false);
  }
  const more = next.locator("summary");
  await expect(more).toHaveText("Show all 25");
  await more.press("Space");
  await expect(links).toHaveCount(25);
  await expect(more).toBeFocused();
  const titles = await links.allTextContents();
  await next.getByRole("link", { name: "Whole chain, 70" }).press("Enter");
  const pane = page.locator(".chain-pane");
  await expect(pane.locator(".chain-meta")).toContainText("70 feats build on it, 25 next.");
  const shown = await pane.locator("> ul > li").evaluateAll(rows =>
    rows.map(row => row.querySelector(".chain-name")!.firstChild!.textContent));
  expect(titles).toEqual(shown);

  await page.setViewportSize({ width: 320, height: 640 });
  const branch = pane.getByRole("link", { name: "Open Cleave", exact: true });
  await branch.locator("xpath=../details/summary").press("Space");
  await expect(pane.locator("details[open]")).toHaveCount(1);
  await branch.press("Enter");
  const shared = `#/entry/${cleave}?chain=${encodeURIComponent(power)}`;
  await expect(page).toHaveURL(url => url.hash === shared);
  await expect(crumbs).toHaveText(["Feats", "Feat chains", "Power Attack"]);
  await expect(crumbs.last()).toHaveAttribute("href", `#/feats/chains?open=${encodeURIComponent(power)}`);
  await page.goBack();
  await expect(branch).toBeFocused();
  await expect(branch).toBeInViewport();
  await expect(pane.locator("details[open] > summary .chain-name")).toHaveText(["Cleave"]);
  await page.goto(shared);
  await page.reload();
  await expect(crumbs).toHaveText(["Feats", "Feat chains", "Power Attack"]);
  await page.evaluate(() => { document.documentElement.style.fontSize = "200%"; });
  await expect(rich.locator(".feat-prereq a")).toBeVisible();
  expect(await page.evaluate(() => document.documentElement.scrollWidth - innerWidth)).toBeLessThanOrEqual(0);
  await page.goto(`#/entry/${cleave}?chain=${encodeURIComponent(dodge)}`);
  await expect(crumbs).toHaveText(["Feats"]);
  await page.goto(`#/entry/${cleave}?book=core-rulebook`);
  await expect(crumbs.first()).toHaveText("Core Rulebook");
});

test("feat pages keep the filtered list position and follow the active books", async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 });
  const list = "#/browse/kind/feat?facet=feat_type:Combat&name=attack";
  await page.goto(list);
  const row = page.locator('.entry-list a[href="#/entry/ref/feat/power-attack"]');
  await row.evaluate(node => node.scrollIntoView({ block: "center" }));
  const top = () => row.evaluate(node => Math.round(node.getBoundingClientRect().top));
  const before = await top();
  expect(await page.evaluate(() => scrollY)).toBeGreaterThan(0);
  await row.press("Enter");
  await expect(page.getByTestId("entry-title")).toHaveText("Power Attack");
  await page.goBack();
  await expect(page).toHaveURL(url => url.hash === list);
  await expect(row).toBeFocused();
  await expect.poll(top).toBeCloseTo(before, 0);

  await writeMeta(page, "disabled_books", bookSources().filter(id => id !== "core-rulebook"));
  await page.reload();
  await waitReady(page);
  await page.goto("#/entry/ref/feat/power-attack");
  const panel = page.locator('section[aria-labelledby="rel-leads"]');
  await expect(panel).toBeVisible();
  await expect(page.locator(".rel-mythic, .rel-stamina")).toHaveCount(0);
  const n = Number(await panel.locator("h2 .rel-count").textContent());
  const whole = panel.locator(".page-link");
  const total = Number((await whole.innerText()).replace(/\D/g, ""));
  expect(n).toBe(4);
  expect(total).toBe(9);
  await whole.click();
  await expect(page.locator(".chain-meta")).toContainText(`${total} feats build on it, ${n} next.`);
  await page.goto("#/entry/ref/feat/great-cleave");
  await expect(page.getByTestId("entry-title")).toHaveText("Great Cleave");
  await expect(panel).toHaveCount(0);

  // Multiple paragraphs, embedded links and the later Normal and Special fields stay in order.
  const blind = corpus.entries.get("ref/feat/blind-fight")!;
  await page.goto(`#/entry/${blind.id}`);
  await expect(page.getByTestId("entry-title")).toHaveText(blind.title);
  const rich = page.locator(".entry > .rich");
  await expect(rich.locator(".feat-prereq")).toHaveCount(0);
  const printed = blind.body.map(block => plainText(block.content)).join("").replace("Benefit:", "Benefit");
  expect((await rich.textContent())!.replace(/\s/g, "")).toBe(printed.replace(/\s/g, ""));
  await expect(rich.locator("a")).toHaveText(["concealment", "blink"]);
});

test("numbered spell series use the linked versions and keep separate spells and return paths (#1271)", async ({ page }) => {
  let duplicates = 0;
  for (const [base, n] of spellSeries) {
    const index = corpus.entries.get(base)!;
    const links = index.body.filter((b) => b.t === "list").flatMap((b) =>
      b.items.flatMap((item: any[]) => item[0].content.map((link: any) => link.target)));
    const members = Array.from({ length: n }, (_, i) => `${base}-${i + 1}`);
    for (const [i, member] of members.entries()) {
      expect(links).toContain(member);
      if (i) expect(related(corpus.entries.get(member)!, "variant").some((r: any) =>
        members.slice(0, i).includes(r.target))).toBe(true);
    }
    for (const pair of index.fields.levels) {
      if (members.some((id) => corpus.entries.get(id)!.fields.levels.some((l: any) =>
        l.class === pair.class && l.level === pair.level))) duplicates++;
    }
    const cls = base.endsWith("ally") ? "Druid" : base.endsWith("shape") ? "Alchemist" : "Wizard";
    await page.goto(`#/spells/${cls}?name=${encodeURIComponent(index.title)}`);
    const names = page.locator(".spell-row:not(.mythic-row) .spell-name");
    // Two consecutive series can have the same row count while navigation settles.
    await expect.poll(() => names.evaluateAll((nodes) => nodes.map((a) => a.getAttribute("href"))))
      .toEqual(members.map((id) => `#/entry/${id}`));
    await expect(page.locator(`.spell-versions[href="#/entry/${base}"]`)).toHaveCount(n);
    await expect(page.locator(".list-count")).toContainText(`${n} of `);
  }
  expect(duplicates).toBe(40);

  await page.goto("#/spells/Druid?name=summon");
  for (const slug of ["summon-kami", "summon-minor-ally"]) {
    const own = page.locator(`.spell-row:has(.spell-name[href="#/entry/ref/spell/${slug}"])`);
    await expect(own).toHaveCount(1);
    await expect(own.locator(".spell-versions")).toHaveCount(0);
  }

  await page.setViewportSize({ width: 390, height: 844 });
  await page.goto("#/spells/Ranger/1?school=conjuration");
  const base = "ref/spell/summon-natures-ally";
  const spell = page.locator(`.spell-name[href="#/entry/${base}-1"]`);
  const versions = spell.locator("..").getByRole("link", { name: /^All 9 versions/ });
  await expect(versions).toBeVisible();
  await allSpellRows(page);
  await spell.evaluate((a) => a.scrollIntoView({ block: "center" }));
  const top = () => spell.evaluate((a) => a.getBoundingClientRect().top);
  const before = await top();
  for (const link of [versions, spell]) {
    if (link === versions) expect((await link.boundingBox())!.height).toBeGreaterThanOrEqual(44);
    await link.click();
    if (link === spell) {
      await expect(page.getByTestId("entry-title")).toHaveText(corpus.entries.get(base + "-1")!.title);
      const onPage = page.locator(".entry-head .spell-versions");
      expect((await onPage.boundingBox())!.height).toBeGreaterThanOrEqual(44);
      await onPage.click();
    }
    await expect(page.getByTestId("entry-title")).toHaveText(corpus.entries.get(base)!.title);
    await expect(page.locator(`.rich li:has(a[href="#/entry/${base}-1"])`).first()).toContainText("Ranger 1");
    await page.goBack();
    if (link === spell) await page.goBack();
    await expect(page).toHaveURL(/spells\/Ranger\/1\?school=conjuration$/);
    await expect.poll(async () => Math.abs(await top() - before)).toBeLessThanOrEqual(2);
  }

  await writeMeta(page, "disabled_books", bookSources().filter((id) => id !== "core-rulebook"));
  await page.reload();
  await waitReady(page);
  await page.goto("#/spells/Ranger?name=summon");
  const core = entries.filter((e) => e.kind === "spell" && e.source_ids.includes("core-rulebook") &&
    e.fields.levels?.some((l: any) => l.class === "Ranger"));
  const choices = [1, 2, 3, 4].flatMap((level) => spellChoices(core.filter((e) =>
    e.fields.levels.some((l: any) => l.class === "Ranger" && l.level === level)), (e) => e.id));
  const matches = choices.filter((e) => /summon/i.test(e.title));
  await expect(page.locator(".spell-name")).toHaveCount(matches.length);
  await expect(page.locator(".list-count")).toContainText(`${matches.length} of ${choices.length} spells`);
  await expect(versions).toBeVisible();
});

test("Expanded spell facts follow the effect on phones and use desktop columns (#1270)", async ({ page }) => {
  await page.goto("#/spells/Ranger/1");
  await allSpellRows(page);
  const examples = [
    ["Detect the Faithful", "Find others of the same faith", "No save"],
    ["Dream Feast", "Target's next sleep feeds them like a good meal", "Will save (harmless)"],
    ["Entangle", "Plants entangle everyone in 40-ft. radius", "Reflex save, partial"],
  ];
  const row = (name: string) => page.locator(".spell-row").filter({ has: page.getByRole("link", { name, exact: true }) });
  for (const width of [320, 390]) {
    await page.setViewportSize({ width, height: 844 });
    for (const size of ["", "200%"]) {
      await page.evaluate((value) => { document.documentElement.style.fontSize = value; }, size);
      const series = row("Summon Nature's Ally I");
      const link = series.locator(".spell-versions");
      await expect(link).toHaveAccessibleName("All 9 versions of Summon Nature's Ally");
      expect(await series.locator(".spell-name").evaluate((a) => a.scrollWidth - a.clientWidth)).toBeLessThanOrEqual(1);
      expect((await link.boundingBox())!.height).toBeGreaterThanOrEqual(44);
      if (width === 320 && !size) expect(await link.innerText()).toBe("Versions");
      await expect(series.locator(".spell-cast")).toHaveCSS("font-weight", "600");
      for (const [name, effect, save] of examples) {
        const spell = row(name);
        expect(await spell.locator(".spell-gist").innerText()).toBe(effect);
        await expect(spell.locator(".spell-save")).toHaveText(save);
        const [title, gist, fact] = await Promise.all([".spell-name", ".spell-gist", ".spell-save"]
          .map(async (selector) => (await spell.locator(selector).boundingBox())!));
        expect(Math.abs(gist.x - title.x)).toBeLessThan(1);
        expect(Math.abs(fact.x - title.x)).toBeLessThan(1);
        expect(gist.y).toBeGreaterThan(title.y);
        expect(fact.y).toBeGreaterThan(gist.y);
        if (!size) expect((await spell.boundingBox())!.height).toBeLessThan(90);
      }
      expect(await page.evaluate(() => document.documentElement.scrollWidth - innerWidth)).toBeLessThanOrEqual(0);
    }
  }
  await page.evaluate(() => { document.documentElement.style.fontSize = ""; });
  await page.setViewportSize({ width: 1280, height: 900 });
  const dream = row("Dream Feast");
  expect(await dream.locator(".spell-gist").innerText()).toContain("It takes at least 1 hour");
  expect((await dream.locator(".spell-save").boundingBox())!.x)
    .toBeGreaterThan((await dream.locator(".spell-name").boundingBox())!.x);
  await page.getByRole("button", { name: "Compact rows" }).click();
  await expect(dream.locator(".spell-save")).toBeHidden();
  await expect(dream.locator(".spell-school")).toBeVisible();
});

test.describe("Spell lists overview", () => {
  test.use({ hasTouch: true });

  test("one open class, direct levels, whole list and Back by keyboard and touch (#1269)", async ({ page }) => {
    await page.setViewportSize({ width: 390, height: 844 });
    await page.goto("#/spells");
    const picker = page.locator(".class-picker");
    // Check every class and level against the enabled corpus, including all 40 overlaps.
    const groups = new Map<string, string[]>();
    for (const spell of entries) {
      if (spell.kind !== "spell") continue;
      for (const pair of spell.fields.levels ?? []) {
        const key = `${pair.class}/${pair.level}`;
        if (!groups.has(key)) groups.set(key, []);
        groups.get(key)!.push(spell.id);
      }
    }
    await expect(picker.locator(".lvl-count")).toHaveCount(groups.size);
    const cells = await picker.locator(".lvl").evaluateAll((links) => links.map((link) => [
      decodeURIComponent(link.getAttribute("href")!.slice("#/spells/".length)),
      Number(link.querySelector(".lvl-count")!.textContent!.replaceAll(",", "")),
    ] as const));
    for (const [key, total] of cells) {
      expect(total, key).toBe(spellChoices(groups.get(key)!, (id) => id).length);
    }
    const ranger = picker.locator('details[data-keep="Ranger"]');
    const summary = ranger.locator("summary");
    await picker.locator('details[data-keep="Wizard"] summary').tap();
    await expect(picker.locator("details[open]")).toHaveAttribute("data-keep", "Wizard");
    await summary.press("Enter");
    await expect(picker.locator("details[open]")).toHaveAttribute("data-keep", "Ranger");
    const level = ranger.getByRole("link", { name: /^Ranger level 1,/ });
    const arrow = picker.getByRole("link", { name: /^Ranger spells,/ });
    for (const target of [summary, level, arrow]) {
      const box = (await target.boundingBox())!;
      expect(Math.min(box.width, box.height)).toBeGreaterThanOrEqual(44);
    }
    const count = await level.locator(".lvl-count").innerText();
    await level.tap();
    await expect(page).toHaveURL(/spells\/Ranger\/1$/);
    await expect(levelHead(page, 1)).toBeInViewport();
    await expect(levelHead(page, 1)).toContainText(`${count} spells`);
    await page.goBack();
    await expect(level).toBeVisible();
    await expect(level).toBeInViewport();
    await arrow.press("Enter");
    await expect(page).toHaveURL(/spells\/Ranger$/);
    await expect(page.locator(".spell-row").first()).toBeVisible();
    await page.goBack();
    await expect(level).toBeVisible();
    await page.setViewportSize({ width: 320, height: 844 });
    await page.evaluate(() => { document.documentElement.style.fontSize = "200%"; });
    await picker.locator('details[data-keep="Wizard"] summary').tap();
    await expect(picker.locator("details[open] .lvl")).toHaveCount(10);
    expect(await page.evaluate(() => document.documentElement.scrollWidth - innerWidth)).toBeLessThanOrEqual(0);
  });
});

test("feat pages preserve printed prerequisites and label alternatives honestly", async ({ page }) => {
  const dependedOn = new Set(entries.flatMap((e) => related(e, "prerequisite").map((r: any) => r.target)));
  const feat = entries.find((e) => e.kind === "feat" && e.fields.prerequisites &&
    related(e, "prerequisite").some((r: any) => r.label === "or") && dependedOn.has(e.id))!;
  expect(feat, "a feat with an either-or prerequisite that other feats name").toBeTruthy();
  await page.goto(`#/entry/${feat.id}`);
  await expect(page.locator("#rel-prereq")).toHaveText("Requirements");
  // The body prints the `Prerequisites` line once. The panel repeats it only when the body has none.
  const printsPrerequisites = feat.body.some((block: any) =>
    (block.t === "paragraph" && block.content?.some((inline: any) =>
      inline.t === "strong" && plainText(inline.c).trimStart().startsWith("Prerequisite"))) ||
    (block.t === "heading" && plainText(block.content).trimStart().startsWith("Prerequisite")));
  if (printsPrerequisites) await expect(page.locator(".prereq-text")).toHaveCount(0);
  else await expect(page.locator(".prereq-text")).toContainText(feat.fields.prerequisites);
  await expect(page.getByText("Feats it names", { exact: true })).toBeVisible();
  const expected = related(feat, "prerequisite");
  for (const edge of expected) {
    const target = corpus.entries.get(edge.target)!;
    const link = page.locator(`.rel-prereq a[href="#/entry/${target.id}"]`);
    await expect(link).toBeVisible();
    if (edge.label === "or") await expect(link.locator("xpath=..")).toContainText("or");
  }
  await expect(page.getByRole("heading", { name: /Next in the chain/ })).toBeVisible();

  const chain = page.locator(".entry-rel .chain").first();
  if (await chain.count()) {
    await page.locator("#rel-chain").click();
    const labels = await chain.getByRole("link").allInnerTexts();
    expect(labels.length).toBeGreaterThan(0);
  }
});

test("every feat chain page follows the list-page head and scopes the search to feats", async ({ page }) => {
  await page.goto("#/feats/chains");
  const main = page.locator("main");
  const h1 = main.getByRole("heading", { name: "Feat chains", level: 1 });
  await expect(h1).toBeVisible();
  await expect(h1).toHaveAttribute("tabindex", "-1");
  await expect(main.locator(".wide.list-page")).toHaveCount(1);

  const heads = main.locator(".chain-heads");
  await expect(heads.locator(".chain-head").first()).toBeVisible();
  await expect(main.locator(".list-total")).toHaveText((await main.locator(".chain-head").count()).toLocaleString("en-US"));
  await expect(main.locator(".chain-note")).toContainText("A chain starts at a feat with no feat prerequisite.");
  const list = (await main.locator(".chain-side").boundingBox())!;
  const pane = (await main.locator(".chain-pane").boundingBox())!;
  expect(list.x + list.width).toBeLessThan(pane.x);
  await expect(main.locator("#chain-title")).toHaveText(await heads.locator(".chain-name").first().innerText());
  await expect(main.locator(".chain-short")).toHaveJSProperty("open", false);
  await main.locator(".chain-short summary").click();
  await expect(main.locator(".chain-short .chain-head").first()).toBeVisible();
  await page.setViewportSize({ width: 1280, height: 600 });
  await expect(main.locator(".chain-side")).toHaveCSS("position", "static");

  // A chain-head name uses the row type of the other lists.
  const headFont = await heads.locator(".chain-name").first().evaluate((el) => getComputedStyle(el).fontFamily);

  // The header search searches the feats.
  await openSearch(page);
  await expect(searchKind(page, "Feats")).toHaveAttribute("aria-current", "true");
  await leaveSearch(page);

  await page.goto("#/browse/kind/feat");
  const rowLink = main.locator(".entry-list a").first();
  await expect(rowLink).toBeVisible();
  expect(await rowLink.evaluate((el) => getComputedStyle(el).fontFamily)).toBe(headFont);
});

test("every feat chain opens from the same row, separately from its keyboard disclosure", async ({ page }) => {
  await page.goto("#/feats/chains");
  const pane = page.locator(".chain-pane");
  const branches = pane.locator("> .chain-rows > .chain-branch");
  const first = branches.first();
  const summary = first.locator("> details > summary");
  await expect(summary).toBeVisible();
  await expect(first.locator("ul")).toHaveCount(0);
  await expect(pane.locator("summary a, button a, .chain-go")).toHaveCount(0);
  await expect(pane.getByText("Open the feat")).toHaveCount(0);
  const targets = await pane.locator(".chain-open").evaluateAll((links) =>
    links.map((link) => {
      const row = link.parentElement!.querySelector("h2, summary")!;
      const title = row.querySelector(".chain-name") ?? row;
      const r = row.getBoundingClientRect(), a = link.getBoundingClientRect();
      return {
        label: link.getAttribute("aria-label"),
        name: title.firstChild!.textContent!.trim(),
        overlap: a.top < r.bottom && r.top < a.bottom && r.right <= a.left + 1,
        size: Math.min(a.width, a.height, row.matches("summary") ? r.height : a.height),
      };
    }));
  expect(targets.length).toBeGreaterThan(2);
  for (const { label, name, overlap, size } of targets) {
    expect(label).toBe("Open " + name);
    expect(overlap).toBe(true);
    expect(size).toBeGreaterThanOrEqual(44);
  }
  await summary.press("Enter");
  await expect(first.locator("ul").first()).toBeVisible();
  await branches.nth(1).locator("> details > summary").press("Space");
  await expect(first.locator("> details")).toHaveJSProperty("open", false);
  await expect(branches.nth(1).locator("> details")).toHaveJSProperty("open", true);
  await expect(first.locator("ul").first()).toBeAttached();
});

test("every feat chain lists every distinct descendant, keeping independent routes", async ({ page }) => {
  // The feats that name each feat as a prerequisite, from the compiled corpus. A revision row
  // is not a feat of its own in the chains: the page shows the feat it revises.
  const followers = new Map<string, string[]>();
  for (const entry of entries) {
    if (entry.kind !== "feat" || related(entry, "revision").length > 0) continue;
    for (const edge of related(entry, "prerequisite")) {
      if (!followers.has(edge.target)) followers.set(edge.target, []);
      followers.get(edge.target)!.push(entry.id);
    }
  }
  const descendantsOf = (start: string): Set<string> => {
    const seen = new Set<string>([start]);
    const queue = [start];
    for (let i = 0; i < queue.length; i++) {
      for (const next of followers.get(queue[i]) ?? []) {
        if (!seen.has(next)) {
          seen.add(next);
          queue.push(next);
        }
      }
    }
    seen.delete(start);
    return seen;
  };
  const head = entries.find((e) => e.kind === "feat" && e.title === "Improved Unarmed Strike" &&
    followers.has(e.id) && related(e, "prerequisite").length === 0)!;
  expect(head, "Improved Unarmed Strike heads a chain").toBeTruthy();
  const expected = descendantsOf(head.id);
  // The old page stopped at 200 rows; the chain is well past that.
  expect(expected.size).toBeGreaterThan(200);

  await page.goto("#/feats/chains");
  const item = page.locator(".chain-head").filter({ hasText: head.title }).first();
  await expect(item.locator(".chain-count")).toHaveText(String(expected.size));
  await item.getByRole("button").click();
  const pane = page.locator(".chain-pane");
  await expect(pane.locator("#chain-title")).toHaveText(head.title);

  // Each branch builds its children once. Visit siblings in turn, since opening one closes another.
  await pane.evaluate(async (root) => {
    const visit = async (parent: Element) => {
      for (const branch of parent.querySelectorAll<HTMLDetailsElement>(":scope > ul > li > details")) {
        const toggled = new Promise<void>((done) => branch.addEventListener("toggle", () => done(), { once: true }));
        branch.open = true;
        await toggled;
        await new Promise(requestAnimationFrame);
        await visit(branch.querySelector(".chain-sub")!);
      }
    };
    await visit(root);
  });
  await expect(pane.locator(".chain-cut")).toHaveCount(0);
  const hrefs = await pane.locator("ul a").evaluateAll((links) => links.map((a) => a.getAttribute("href")!));
  const shown = new Set(hrefs.map((href) => decodeURIComponent(href.split("?")[0].replace(/^#\/entry\//, ""))));
  expect([...expected].filter((id) => !shown.has(id))).toEqual([]);
  expect([...shown].filter((id) => !expected.has(id))).toEqual([]);
  expect(hrefs.length).toBeGreaterThanOrEqual(expected.size);
  const titles = await pane.locator("ul").evaluateAll((lists) => lists.map((list) =>
    [...list.children].map((li) => li.querySelector(".chain-name")!.firstChild!.textContent!.trim().toLowerCase())));
  for (const siblings of titles) expect(siblings).toEqual([...siblings].sort());
});

test("every feat chain can be found by a follower, including on a narrow phone with large text", async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 });
  await page.goto("#/feats/chains");
  const find = page.getByRole("searchbox", { name: "Find a feat" });
  await expect(find).toBeVisible();
  await expect(page.locator(".chain-pane")).toHaveCount(0);
  await expect(page.getByRole("navigation", { name: "Primary" }).getByRole("link", { name: "Home" })).toHaveAttribute("aria-current", "page");
  const name = page.locator(".chain-head .chain-name").filter({ hasText: /^Improved Unarmed Strike$/ });
  expect((await name.boundingBox())!.height).toBeLessThan(30);
  await find.fill("not a feat in these chains");
  await expect(page.locator(".chain-side")).toContainText("No feat in a chain matches");
  await page.getByRole("button", { name: "Show all chains" }).click();
  await expect(find).toBeFocused();
  await find.fill("Spring Att");
  const match = page.locator(".chain-results button").filter({ hasText: /^Spring AttackDodge/ });
  await expect(match).toContainText("Dodge › Mobility");
  await match.press("Enter");
  await expect(page.getByRole("heading", { level: 1, name: "Dodge" })).toBeVisible();
  await expect(find).toBeHidden();
  await expect(page.locator(".chain-hit")).toBeFocused();
  await expect(page.locator(".chain-hit")).toBeInViewport();
  const open = page.locator(".chain-pane details[open]");
  await expect(open).toHaveCount(2);
  await expect(page.locator(".chain-pane > ul > li > details > summary").filter({ hasText: /^Spring Attack/ })).toHaveCount(0);
  const improved = page.locator(".chain-hit + .chain-sub summary").filter({ hasText: /^Improved Spring Attack/ });
  await expect(improved).toContainText("Also needs Nimble Moves");
  await page.setViewportSize({ width: 320, height: 640 });
  await page.evaluate(() => { document.documentElement.style.fontSize = "200%"; });
  await improved.press("Space");
  await expect(open).toHaveCount(3);
  const greater = page.locator(".chain-hit + .chain-sub .chain-row").filter({ hasText: /^Greater Spring Attack/ });
  await expect(greater).toContainText("Also needs Acrobatic Steps");
  expect((await greater.boundingBox())!.width).toBeGreaterThan(200);
  expect(await page.evaluate(() => document.documentElement.scrollWidth - innerWidth)).toBeLessThanOrEqual(0);
  await page.evaluate(() => { document.documentElement.style.fontSize = ""; });
  const link = page.getByRole("link", { name: "Open Spring Attack", exact: true });
  await link.click();
  await expect(page.locator(".entry .crumbs a")).toHaveText(["Feats", "Feat chains", "Dodge"]);
  await page.locator("#rel-chain").click();
  await expect(page.locator(".chain-self")).toHaveText("Spring Attack");
  await page.goBack();
  await expect(open).toHaveCount(3);
  await expect(link).toBeFocused();
  await expect(link).toBeInViewport();
  const size = await page.evaluate(() => history.length);
  await page.getByRole("link", { name: "Feat chains", exact: true }).click();
  await expect(find).toBeFocused();
  await expect(page).toHaveURL(/#\/feats\/chains$/);
  expect(await page.evaluate(() => history.length)).toBe(size);
});

test("every feat chain opens from ?open= and replaces the address on selection and close", async ({ page }) => {
  const encoded = encodeURIComponent("ref/feat/dodge");
  await page.goto(`#/feats/chains?open=${encoded}`);
  const title = page.locator("#chain-title");
  await expect(title).toHaveText("Dodge");
  await page.getByRole("link", { name: "Open Dodge", exact: true }).click();
  await expect(page.getByRole("heading", { name: "Dodge", level: 1 })).toBeVisible();
  await page.goBack();
  await expect(title).toHaveText("Dodge");
  await page.evaluate(() => {
    location.hash = "#/browse";
    location.hash = "#/feats/chains";
  });
  await expect(title).not.toHaveText("Dodge");
  const length = await page.evaluate(() => history.length);
  const find = page.getByRole("searchbox", { name: "Find a feat" });
  await find.fill("dodge");
  await page.locator(".chain-results button").filter({ hasText: /^DodgeStarts a chain/ }).click();
  await expect(page).toHaveURL(new RegExp(`#/feats/chains\\?open=${encoded}$`));
  await expect(title).toHaveText("Dodge");
  // A second search within the same chain must not compete with the old
  // disclosure group as the new pane replaces it.
  await page.locator(".chain-pane summary").filter({ hasText: /^Mobility/ }).first().click();
  await find.fill("spring attack");
  await page.locator(".chain-results button").first().click();
  await expect(page.locator(".chain-hit")).toBeFocused();
  await expect(page.locator(".chain-pane details[open]")).toHaveCount(2);
  await page.locator(".chain-head button[aria-current]").click();
  await expect(page).toHaveURL(/#\/feats\/chains$/);
  expect(await page.evaluate(() => history.length)).toBe(length);
});

test("every feat chain search replaces old siblings and restores a searched leaf on Back", async ({ page }) => {
  await page.goto("#/feats/chains?open=" + encodeURIComponent("ref/feat/dodge"));
  const pane = page.locator(".chain-pane");
  const wind = pane.locator("summary").filter({ hasText: /^Wind Stance/ });
  await wind.click();
  await expect(pane.locator("details[open] > summary")).toHaveText([/^Wind Stance/]);
  const find = page.getByRole("searchbox", { name: "Find a feat" });
  await find.fill("Spring Attack");
  await page.locator(".chain-results button").filter({ hasText: /^Spring AttackDodge/ }).click();
  const arrow = pane.getByRole("link", { name: "Open Spring Attack", exact: true });
  await arrow.click();
  await expect(page.getByRole("heading", { name: "Spring Attack", level: 1 })).toBeVisible();
  await page.goBack();
  await expect(arrow).toBeFocused();
  await expect(pane.locator("details[open] > summary")).toHaveText([/^Mobility/, /^Spring Attack/]);

  await find.fill("Greater Spring Attack");
  await page.locator(".chain-results button").filter({ hasText: /^Greater Spring Attack/ }).click();
  const leaf = pane.getByRole("link", { name: /^Greater Spring Attack/ });
  await expect(leaf).toBeFocused();
  await leaf.press("Enter");
  await expect(page.getByRole("heading", { name: "Greater Spring Attack", level: 1 })).toBeVisible();
  await page.goBack();
  await expect(leaf).toBeFocused();
  await expect(leaf).toBeInViewport();

  // Closing the selected head on desktop still shows the first chain.
  const head = page.locator(".chain-head button").filter({ hasText: /^Improved Unarmed Strike/ }).first();
  await head.click();
  await pane.locator("summary").filter({ hasText: /^Dragon Style/ }).click();
  await expect(pane.locator("details[open] > summary")).toHaveText([/^Dragon Style/]);
  await head.click();
  await expect(page).toHaveURL(/#\/feats\/chains$/);
  await expect(pane.locator("details[open]")).toHaveCount(0);
  await pane.locator("summary").filter({ hasText: /^Crane Style/ }).click();
  const wing = pane.getByRole("link", { name: "Open Crane Wing", exact: true });
  await wing.click();
  await expect(page.getByRole("heading", { name: "Crane Wing", level: 1 })).toBeVisible();
  await page.goBack();
  await expect(wing).toBeFocused();
  await expect(pane.locator("details[open] > summary")).toHaveText([/^Crane Style/]);
});

test("every feat chain search uses the revised graph and hides merged and removed feats", async ({ page }) => {
  await page.goto("#/");
  await waitHomeIdle(page);
  const active = ["core-rulebook", "advanced-class-guide", "the-elephant-in-the-room-feat-taxes-in-pathfinder"];
  await writeMeta(page, "disabled_books", bookSources().filter((id) => !active.includes(id)));
  await page.reload();
  await waitReady(page);
  await page.goto("#/feats/chains");
  const find = page.getByRole("searchbox", { name: "Find a feat" });
  for (const name of ["Mobility", "Power Attack"]) {
    await find.fill(name);
    await expect(page.locator(".chain-side")).toContainText("No feat in a chain matches");
  }
  // Mobility merges into Dodge. Anticipate Dodge names both prerequisites.
  await find.fill("Anticipate Dodge");
  await page.locator(".chain-results button").click();
  await expect(page.locator("#chain-title")).toHaveText("Dodge");
  await expect(page.locator(".chain-pane .chain-row").filter({ hasText: /^Anticipate Dodge/ })).toHaveCount(1);
  await expect(page.locator(".chain-hit")).toBeFocused();
  await find.fill("Point Blank Shot");
  const match = page.locator(".chain-results button");
  await expect(match).toHaveCount(1);
  await expect(match).toContainText("Precise Shot");
  await match.click();
  await expect(page.locator("#chain-title")).toHaveText("Precise Shot");
  await expect(page.locator(".chain-hit")).toContainText("Point-Blank Shot");
});

test("category hub exposes requested reference areas and dedicated lenses", async ({ page }) => {
  await page.goto("#/browse");
  const names = ["Spells", "Creatures", "Feats", "Items", "Classes", "Prestige classes", "Class options", "Races", "Traits"];
  for (const name of names) await expect(page.getByRole("link", { name: new RegExp(name) }).first()).toBeVisible();
  await page.goto("#/browse/kind/creature");
  await expect(page.getByRole("heading", { name: "Creatures", level: 1 })).toBeVisible();
  await expect(page.locator(".entry-list li").first()).toBeVisible();
  await page.goto("#/browse/kind/trait");
  await expect(page.getByRole("heading", { name: "Traits", level: 1 })).toBeVisible();
  await expect(page.locator(".entry-list li").first()).toBeVisible();
  for (const [slug, title] of [["item", "Items"], ["prestige_class", "Prestige classes"]]) {
    await page.goto(`#/browse/kind/${slug}`);
    await expect(page.getByRole("heading", { name: title, level: 1 })).toBeVisible();
    await expect(page.locator(".entry-list li").first()).toBeVisible();
  }
  await page.goto("#/feats/chains");
  await expect(page.getByRole("heading", { name: "Feat chains", level: 1 })).toBeVisible();
  await expect(page.locator(".chain-heads .chain-head").first()).toBeVisible();
});

test("a book lists its chapters in order and marks the one in the address", async ({ page }) => {
  const book = bookTrees().find((candidate) => candidate.chapters.some((chapter) => chapter.children?.length))!;
  await page.goto("#/browse/books");
  await openBookContents(page, book.title);
  await expect(page.getByText(/draft|checked against/i).first()).toBeVisible();
  await expect(chapterLinks(page)).toHaveText(listedChapterTitles(book));

  // A chapter path in the address still marks the row it names, and Back walks the history.
  const selectedUrl = `${page.url()}?c=1`;
  await page.goto(selectedUrl);
  await expect(page.locator("#toc-1")).toHaveAttribute("aria-current", "location");
  await page.goBack();
  await expect.poll(() => new URL(page.url()).hash).not.toContain("?c=");
  await page.goForward();
  await expect(page.locator("#toc-1")).toHaveAttribute("aria-current", "location");
});

test("a book bar steps from a contents entry through the book, and Back returns", async ({ page }) => {
  // Pick a rules entry that a chapter lists, with a neighbour on each side in the same book and
  // whose book bar follows that book (the first placement).
  let found: { book: ReturnType<typeof bookTrees>[number]; order: string[]; index: number } | undefined;
  for (const book of bookTrees()) {
    const order = bookReadingOrder(book);
    for (let index = 1; index < order.length - 1; index++) {
      const entry = corpus.entries.get(order[index]);
      if (entry?.kind !== "rule") continue;
      if (firstBookPlacement(entry.id)?.source !== book.source) continue;
      found = { book, order, index };
      break;
    }
    if (found) break;
  }
  if (!found) throw new Error("The compiled corpus has no book with a rules entry between two neighbours.");
  const { book, order, index } = found;
  const current = corpus.entries.get(order[index])!;
  const previous = corpus.entries.get(order[index - 1])!;
  const next = corpus.entries.get(order[index + 1])!;

  // Open the entry from the contents, not by typing its address.
  await openBookEntry(page, book, current.id);
  await expect(page.getByRole("heading", { level: 1, name: current.title, exact: true })).toBeVisible();
  await expect(page.getByTestId("book-bar")).toBeVisible();

  // Next follows the book's contents order, and the next page names this entry as Previous.
  const nextLink = page.locator('.book-steps a[rel="next"]');
  await expect(nextLink).toContainText(next.title);
  await nextLink.click();
  await expect(page.getByRole("heading", { level: 1, name: next.title, exact: true })).toBeVisible();
  await expect(page.locator('.book-steps a[rel="prev"]')).toContainText(current.title);
  await page.goBack();
  await expect(page).toHaveURL(new RegExp(`#/entry/${current.id.replaceAll("/", "\\/")}(\\?book=[^&]+)?$`));
  await expect(page.getByRole("heading", { level: 1, name: current.title, exact: true })).toBeVisible();

  // Previous walks the other way, and Back returns to this entry again.
  const prevLink = page.locator('.book-steps a[rel="prev"]');
  await expect(prevLink).toContainText(previous.title);
  await prevLink.click();
  await expect(page.getByRole("heading", { level: 1, name: previous.title, exact: true })).toBeVisible();
  await expect(page.locator('.book-steps a[rel="next"]')).toContainText(current.title);
  await page.goBack();
  await expect(page).toHaveURL(new RegExp(`#/entry/${current.id.replaceAll("/", "\\/")}(\\?book=[^&]+)?$`));
  await expect(page.getByRole("heading", { level: 1, name: current.title, exact: true })).toBeVisible();

  // The neighbours are adjacent in the contents order, which is what the bar stepped through.
  expect(order.indexOf(previous.id) + 1).toBe(index);
  expect(order.indexOf(next.id) - 1).toBe(index);
});
