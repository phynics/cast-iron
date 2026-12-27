import fs from "node:fs";
import path from "node:path";
import type { Page } from "@playwright/test";
import { GENERATED, installedTest as test, expect, loadCorpus } from "./fixtures";
import { installLibrary, openManagedGroup, visibleWithout, waitControlled } from "./helpers";

// The Options section of a class page (#739): a stop between Features and Archetypes when the class
// has an option group, one chip per group, the group's options as rows with a name field and a
// book menu, and a row under the feature that grants the choice. Expectations come from the
// compiled corpus (docs/decisions/2026-11-27-class-options-section.md).

const corpus = loadCorpus();
const groups: { slug: string; label: string; singular: string; level?: number; feature_by_class?: Record<string, string>; classes: string[]; entries: string[] }[] = JSON.parse(
  fs.readFileSync(path.join(GENERATED, corpus.version, "option-groups.json"), "utf8"),
).groups;
const stubs = new Map<string, any>(corpus.catalog.entries.map((stub: any) => [stub.id, stub]));

const ROGUE = "ref/class/rogue";
const WIZARD = "ref/class/wizard";
const FIGHTER = "ref/class/fighter";
const KINETICIST = "ref/class/kineticist";
const WITCH = "ref/class/witch";
const talents = groups.find((group) => group.slug === "rogue-talent")!;
const advanced = groups.find((group) => group.slug === "advanced-rogue-talent")!;

const index = (page: Page) => page.locator("#page-index-panel");
/** The parts of the page in its index, without the features under Class features. */
const parts = (page: Page) => index(page).locator(":scope > ol > li > a");
const chips = (page: Page) => page.getByRole("navigation", { name: "Option groups" });
/** The chip or the link row of a group: its label from the start, so `Rogue talents` is not `Advanced rogue talents`. */
const labelled = (label: string) => new RegExp(`^\\s*${label}`);
const rows = (page: Page) => page.locator(".opt-rows > li");
const countLine = (page: Page) => page.locator(".opt-list .list-count");

async function openClass(page: Page, id: string, query = "", width = 1280) {
  await page.setViewportSize({ width, height: width === 390 ? 844 : 900 });
  await installLibrary(page);
  await page.goto(`#/entry/${id}${query}`);
  await expect(page.getByRole("heading", { level: 1, name: corpus.entries.get(id)!.title })).toBeVisible();
}

test("Rogue has an Options row in the index with a chip for each group of talents and the options as rows", async ({ page }) => {
  await openClass(page, ROGUE);
  await expect(parts(page).locator("> span:first-child"))
    .toHaveText(["Rogue", "Class table", "Class features", "Alternate Capstones", "Options", "Archetypes", "Favored class options"]);
  await expect(parts(page).nth(4)).toHaveAttribute("href", `#/entry/${ROGUE}?s=options`);
  await expect(parts(page).nth(4).locator(".jump-count")).toHaveText(`${talents.entries.length} + ${advanced.entries.length}`);
  await expect(page.locator('h2[data-class-section="options"]')).toHaveText("Options");

  // A chip for each group, with its label and its count. The talents of every level come first and
  // are shown; the advanced talents, which start at level 10, come after them (#993).
  const chip = chips(page).getByRole("link");
  await expect(chip).toHaveText([talents, advanced].map((group) => `${group.label}${group.entries.length}`));
  await expect(chip.first()).toHaveAttribute("aria-current", "true");
  await expect(chip.last()).not.toHaveAttribute("aria-current");

  // The list: a count line, then a row for each option, A to Z, each opening its own page.
  await expect(countLine(page)).toHaveText(`${talents.entries.length} rogue talents`);
  await expect(rows(page)).toHaveCount(talents.entries.length);
  const titles = talents.entries.map((id) => stubs.get(id).title as string);
  const first = [...titles].sort((a, b) => a.toLowerCase().localeCompare(b.toLowerCase()))[0];
  await expect(rows(page).first().locator("a .opt-name")).toHaveText(first);
  // Rogue talents print no level, so the group has no Level menu.
  await expect(page.getByRole("button", { name: /^Level:/ })).toHaveCount(0);
  // Each row names its book on a muted line.
  await expect(rows(page).first().locator(".opt-meta")).not.toBeEmpty();

  // An option with a printed ability tag shows it, in italics, after the name.
  await expect(page.locator(".opt-rows .opt-tag").first()).toHaveText(/^\((Ex|Su|Sp)/);
  await expect(page.locator(".opt-rows .opt-tag").first()).toHaveCSS("font-style", "italic");

  // Typing narrows the list in place, and the text is the address's (`find=`).
  await page.locator(".opt-list").getByRole("searchbox", { name: "Find by name" }).fill("bleed");
  const wanted = titles.filter((title) => title.toLowerCase().includes("bleed")).length;
  expect(wanted).toBeGreaterThan(0);
  await expect(rows(page)).toHaveCount(wanted);
  await expect(countLine(page)).toContainText(`${wanted} of ${talents.entries.length} rogue talents`);
  await expect.poll(() => page.evaluate(() => location.hash)).toContain("find=bleed");
  await expect.poll(() => page.evaluate(() => location.hash)).toContain("group=rogue-talent");

  // The book menu narrows by one book, and its count is the library's.
  const sources = new Map<string, number>();
  for (const id of talents.entries) sources.set(stubs.get(id).source, (sources.get(stubs.get(id).source) ?? 0) + 1);
  await countLine(page).getByRole("button", { name: "Show all" }).click();
  await expect(rows(page)).toHaveCount(talents.entries.length);
  await page.getByRole("button", { name: "Book: All books" }).click();
  const [book, expected] = [...sources.entries()].find(([, n]) => n > 1)!;
  const bookTitle = corpus.catalog.sources.find((source: any) => source.id === book).title as string;
  await page.getByRole("link", { name: `${bookTitle}, ${expected}`, exact: true }).click();
  await expect(rows(page)).toHaveCount(expected);
  await expect.poll(() => page.evaluate(() => location.hash)).toContain(`source=${book}`);

  // A row opens the option's page.
  await countLine(page).getByRole("button", { name: "Show all" }).click();
  const row = rows(page).first();
  const name = (await row.locator(".opt-name").textContent())!;
  await row.locator("a").click();
  await expect(page.getByRole("heading", { level: 1, name })).toBeVisible();
});

test("The feature that grants rogue talents has a row that opens the section at that group", async ({ page }) => {
  await openClass(page, ROGUE);
  await expect(page.locator(".opt-link a")).toHaveCount(2);
  const link = page.locator(".opt-link a", { hasText: labelled(talents.label) });
  await expect(link).toHaveCount(1);
  await expect(link).toContainText(`${talents.label} · ${talents.entries.length}`);
  // The row sits under the text of the feature it belongs to.
  const heading = page.getByRole("heading", { name: /^Rogue Talents/ }).first();
  const headingBox = (await heading.boundingBox())!;
  const linkBox = (await link.boundingBox())!;
  expect(linkBox.y).toBeGreaterThan(headingBox.y);

  await link.click();
  await expect.poll(() => page.evaluate(() => location.hash)).toBe(`#/entry/${ROGUE}?s=options&group=rogue-talent`);
  await expect(parts(page).nth(4)).toHaveAttribute("aria-current", "true");
  await expect(chips(page).getByRole("link", { name: labelled(talents.label) })).toHaveAttribute("aria-current", "true");
  await expect(page.locator('h2[data-class-section="options"]')).toBeInViewport();
});

// A group that sets `feature` (#754, `option-groups.toml` of the corpus) is chosen at the heading with
// that explicit anchor, whatever the heading is called: the Inquisitor's Domain, the Witch's Patron
// Spells and the Summoner's Eidolon. The row goes after all the text under the heading and before the
// next heading of the same or a higher level.
const KEYED: { classId: string; slug: string; anchor: string }[] = [
  { classId: "ref/class/inquisitor", slug: "inquisition", anchor: "domain" },
  { classId: "ref/class/witch", slug: "witch-patron", anchor: "patron-spells" },
  { classId: "ref/class/summoner", slug: "summoner-evolution", anchor: "eidolon" },
  { classId: "ref/class/unchained-rogue", slug: "advanced-rogue-talent", anchor: "advanced-talents" },
  { classId: WITCH, slug: "witch-major-hex", anchor: "major-hex" },
  { classId: WITCH, slug: "witch-grand-hex", anchor: "grand-hex" },
];

// The current pin predates the Skald mapping. Exercise it as soon as the corpus supplies it.
const skald = "ref/class/skald";
if (groups.find((group) => group.slug === "bardic-masterpiece")?.feature_by_class?.[skald]) {
  KEYED.push({ classId: skald, slug: "bardic-masterpiece", anchor: "raging-song" });
}

for (const { classId, slug, anchor } of KEYED) {
  test(`The ${slug} row sits under the #${anchor} heading of ${classId}`, async ({ page }) => {
    const group = groups.find((candidate) => candidate.slug === slug)!;
    expect(group.classes, "the group belongs to the class").toContain(classId);
    await openClass(page, classId);

    const link = page.locator(".opt-link").filter({ has: page.locator("a", { hasText: group.label }) });
    await expect(link).toHaveCount(1);
    await expect(link.locator("a")).toContainText(`${group.label} · ${group.entries.length}`);

    const heading = page.locator(`#h-${anchor}`);
    await expect(heading).toHaveCount(1);
    await expect(heading).toBeAttached();

    // In the document, the row is after the keyed heading and before the next heading that closes
    // its section (one of the same or a higher level), so no later heading of the page holds it.
    const place = await heading.evaluate(
      (head, label) => {
        const follows = (from: Element, to: Element) => Boolean(from.compareDocumentPosition(to) & Node.DOCUMENT_POSITION_FOLLOWING);
        const level = Number(head.tagName.slice(1));
        const row = [...document.querySelectorAll(".opt-link")].find((el) => el.textContent?.includes(label));
        const next = [...document.querySelectorAll("h1, h2, h3, h4, h5, h6")].find(
          (el) => follows(head, el) && Number(el.tagName.slice(1)) <= level,
        );
        return {
          after: Boolean(row) && follows(head, row!),
          beforeNext: Boolean(row) && (!next || follows(row!, next)),
          // Text sits between the heading and the row: the row is not the heading's next sibling.
          afterText: Boolean(row) && head.nextElementSibling !== row,
        };
      },
      group.label,
    );
    expect(place).toEqual({ after: true, beforeNext: true, afterText: true });

    // On screen the row is below the heading and above the heading that follows it.
    const headingBox = (await heading.boundingBox())!;
    const linkBox = (await link.boundingBox())!;
    expect(linkBox.y).toBeGreaterThan(headingBox.y);
  });
}

test("A class with two groups has a chip each, and the address names the group that is shown", async ({ page }) => {
  const wizard = groups.filter((group) => group.classes.includes(WIZARD));
  expect(wizard.length).toBe(2);
  await openClass(page, WIZARD, `?s=options&group=${wizard[1].slug}`);
  await expect(chips(page).getByRole("link")).toHaveCount(2);
  await expect(chips(page).getByRole("link", { name: new RegExp(`^${wizard[1].label}`) })).toHaveAttribute(
    "aria-current",
    "true",
  );
  await expect(rows(page)).toHaveCount(wizard[1].entries.length);

  // The other chip shows its own list, resets the filters, and is one more history entry.
  await chips(page).getByRole("link", { name: new RegExp(`^${wizard[0].label}`) }).click();
  await expect(rows(page)).toHaveCount(wizard[0].entries.length);
  await expect.poll(() => page.evaluate(() => location.hash)).toContain(`group=${wizard[0].slug}`);
  await page.goBack();
  await expect(rows(page)).toHaveCount(wizard[1].entries.length);

  // An unknown group shows the class's first.
  await page.goto(`#/entry/${WIZARD}?s=options&group=nope`);
  await expect(chips(page).getByRole("link").first()).toHaveAttribute("aria-current", "true");
});

test("The options of a higher tier have their own group, which says from which level they open", async ({ page }) => {
  const tiers = ["witch-hex", "witch-major-hex", "witch-grand-hex"].map((slug) => groups.find((group) => group.slug === slug)!);
  const [hexes, major] = tiers;
  expect(tiers.map((group) => group.level)).toEqual([undefined, 10, 18]);
  // The hexes come first, whatever the order of the groups in the library, and state no level.
  await openClass(page, WITCH, "?s=options", 390);
  const picker = chips(page).getByRole("button");
  await picker.press("Enter");
  const sheet = page.getByRole("dialog", { name: "Option groups" });
  await expect(sheet.getByRole("link").first()).toBeVisible();
  const labels = await sheet.getByRole("link").allTextContents();
  const place = tiers.map((group) => labels.findIndex((text) => labelled(group.label).test(text)));
  expect(place).toEqual([...place].sort((a, b) => a - b));
  expect(place[0]).toBeGreaterThanOrEqual(0);
  await page.keyboard.press("Escape");
  await expect(picker).toBeFocused();
  const level = page.locator(".opt-level");
  await page.goto(`#/entry/${WITCH}?s=options&group=${hexes.slug}`);
  await expect(rows(page)).toHaveCount(hexes.entries.length);
  await expect(level).toHaveCount(0);

  // A direct link names the active group in the field, even for the last tier.
  const last = tiers[2];
  for (const group of [major, last]) {
    await page.goto(`#/entry/${WITCH}?s=options&group=${group.slug}`);
    await expect(rows(page)).toHaveCount(group.entries.length);
    await expect(level).toHaveText(`From level ${group.level}`);
    await expect(picker).toHaveAccessibleName(`Group ${group.label} ${group.entries.length}`);
    await expect(picker).toBeInViewport({ ratio: 0.99 });
  }

  // The option's own page says it too.
  const name = (await rows(page).first().locator(".opt-name").textContent())!;
  await rows(page).first().locator("a").click();
  await expect(page.getByRole("heading", { level: 1, name })).toBeVisible();
  await expect(page.locator(".entry-meta")).toContainText(`From level ${last.level}`);

  // An advanced talent is in its own list and not among the talents of every level.
  const opportunist = "ref/talent/opportunist";
  expect(advanced.entries).toContain(opportunist);
  expect(talents.entries).not.toContain(opportunist);
});

test("A class with no option group has no Options row in the index and drops an address that names it", async ({ page }) => {
  expect(groups.some((group) => group.classes.includes(FIGHTER))).toBe(false);
  await openClass(page, FIGHTER, "?s=options");
  await expect(parts(page).locator("> span:first-child"))
    .toHaveText(["Fighter", "Class table", "Class features", "Alternate Capstones", "Archetypes", "Favored class options"]);
  await expect(page.locator('[data-class-section="options"]')).toHaveCount(0);
  await expect(page.locator(".opt-section")).toHaveCount(0);
  await expect.poll(() => page.evaluate(() => location.hash)).toBe(`#/entry/${FIGHTER}`);
});

test("At 390 px the group picker fits and switches groups in one step", async ({ page }) => {
  await openClass(page, ROGUE, "?s=options&group=rogue-talent", 390);
  await expect(rows(page).first()).toBeVisible();
  const overflow = await page.evaluate(
    () => Math.max(document.documentElement.scrollWidth, document.body.scrollWidth) - window.innerWidth,
  );
  expect(overflow).toBeLessThanOrEqual(0);
  // The bar is one line, so it keeps the height every section's scroll margin assumes.
  expect((await page.locator(".page-index-bar").boundingBox())!.height).toBeLessThan(64);
  const picker = chips(page).getByRole("button");
  const box = (await picker.boundingBox())!;
  expect(box.height).toBeGreaterThanOrEqual(44);
  expect(box.x + box.width).toBeLessThanOrEqual(390);
  await picker.press("Enter");
  const sheet = page.getByRole("dialog", { name: "Option groups" });
  await expect(sheet.getByRole("link", { name: labelled(talents.label) })).toHaveAttribute("aria-current", "true");
  await sheet.getByRole("link", { name: labelled(advanced.label) }).press("Enter");
  await expect(picker).toHaveAccessibleName(`Group ${advanced.label} ${advanced.entries.length}`);
  await expect(picker).toBeFocused();
  await expect(rows(page)).toHaveCount(advanced.entries.length);
  await page.goBack();
  await expect(picker).toHaveAccessibleName(`Group ${talents.label} ${talents.entries.length}`);
});

/** The number of an option's `Level:` row, or undefined when it prints none. */
function printedLevel(id: string): number | undefined {
  for (const block of corpus.entries.get(id)!.body as any[]) {
    const first = block.t === "paragraph" ? block.content[0] : undefined;
    if (first?.t !== "strong") continue;
    const label = first.c.map((item: any) => item.v ?? "").join("").trim();
    if (label !== "Level:") continue;
    const rest = block.content
      .slice(1)
      .map((item: any) => item.v ?? "")
      .join("")
      .trim();
    return /^\d+$/.test(rest) ? Number(rest) : undefined;
  }
  return undefined;
}

test("Kineticist wild talents print a level, so the list has a Level menu that narrows it", async ({ page }) => {
  const wild = groups.find((group) => group.slug === "kineticist-wild-talent")!;
  expect(wild.classes).toContain(KINETICIST);
  const levels = new Map<number, number>();
  for (const id of wild.entries) {
    const level = printedLevel(id);
    if (level !== undefined) levels.set(level, (levels.get(level) ?? 0) + 1);
  }
  expect(levels.size).toBeGreaterThan(1);
  await openClass(page, KINETICIST, "?s=options");
  await expect(rows(page)).toHaveCount(wild.entries.length);
  // The right of a row shows the level it prints.
  await expect(page.locator(".opt-rows .opt-aside").first()).toHaveText(/^Level \d+$/);

  const [level, expected] = [...levels.entries()].find(([, n]) => n > 1)!;
  await page.getByRole("button", { name: "Level: All levels" }).click();
  await page.getByRole("link", { name: `${level}, ${expected}`, exact: true }).click();
  await expect(rows(page)).toHaveCount(expected);
  await expect(countLine(page)).toContainText(`${expected} of ${wild.entries.length} kineticist wild talents`);
  await expect.poll(() => page.evaluate(() => location.hash)).toContain(`level=${level}`);
  await expect(page.getByRole("button", { name: `Level: ${level}` })).toBeVisible();
  for (const text of await page.locator(".opt-rows .opt-aside").allTextContents()) expect(text).toBe(`Level ${level}`);

  // Show all clears it.
  await countLine(page).getByRole("button", { name: "Show all" }).click();
  await expect(rows(page)).toHaveCount(wild.entries.length);
});

test("With a book turned off, its options leave the chip count and the list", async ({ page }) => {
  // A book that holds some rogue talents and not all of them, and that no talent shares with another book.
  const bySource = new Map<string, string[]>();
  for (const id of talents.entries) {
    const stub = stubs.get(id);
    bySource.set(stub.source, [...(bySource.get(stub.source) ?? []), id]);
  }
  const book = [...bySource.entries()].find(
    ([source, ids]) => ids.length > 1 && ids.every((id) => !visibleWithout(stubs.get(id), [source])),
  )![0];
  const bookTitle = corpus.catalog.sources.find((source: any) => source.id === book).title as string;
  const kept = talents.entries.filter((id) => visibleWithout(stubs.get(id), [book]));
  expect(kept.length).toBeLessThan(talents.entries.length);

  await installLibrary(page);
  await waitControlled(page);
  await openManagedGroup(page, book);
  const toggle = page
    .locator(`.book-directory-item[data-book-id="${book}"]`)
    .getByRole("checkbox", { name: `Active ${bookTitle}`, exact: true });
  await toggle.uncheck();
  await expect(toggle).not.toBeChecked();

  await page.goto(`#/entry/${ROGUE}?s=options`);
  await expect(chips(page).getByRole("link", { name: labelled(talents.label) })).toHaveText(`${talents.label}${kept.length}`);
  await expect(countLine(page)).toHaveText(`${kept.length} rogue talents`);
  await expect(rows(page)).toHaveCount(kept.length);
  // The link row counts the same, and the book is not in the book menu.
  await expect(page.locator(".opt-link a", { hasText: labelled(talents.label) })).toContainText(`${talents.label} · ${kept.length}`);
  await page.getByRole("button", { name: "Book: All books" }).click();
  await expect(page.getByRole("link", { name: new RegExp(`^${bookTitle}, `) })).toHaveCount(0);
});

// A jump to something below the Options section must survive the section's rows arriving late: the
// section grows from one `Loading` line to the whole list, and the page holds what sits below it
// where it was. The test holds the class-option shard reads until it has seen the `Loading` line and
// measured the jump, then releases them, so the rows always arrive after the jump.

/**
 * Holds every Cache API read of a class-option shard made on a class page until `releaseShards`. A release lets the reads
 * through for two seconds (a group reads its shards one after another) and then holds new reads
 * again, so each jump of a test can hold and release once.
 */
async function holdShards(page: Page) {
  await page.addInitScript(() => {
    const match = Cache.prototype.match;
    let release = () => {};
    let gate = new Promise<void>((resolve) => (release = resolve));
    let open = false;
    (window as unknown as { __releaseShards: () => void }).__releaseShards = () => {
      open = true;
      release();
      setTimeout(() => {
        open = false;
        gate = new Promise<void>((resolve) => (release = resolve));
      }, 2000);
    };
    Cache.prototype.match = function (this: Cache, ...args: Parameters<Cache["match"]>) {
      const request = args[0] as Request | string;
      const url = typeof request === "string" ? request : request.url;
      // Only on a class page: installing the library reads the same shards, and must not wait.
      const onClass = location.hash.includes("/entry/ref/class/");
      if (!/\/entries\/class_option-/.test(url) || open || !onClass) return match.apply(this, args);
      return gate.then(() => match.apply(this, args));
    };
  });
}

const releaseShards = (page: Page) =>
  page.evaluate(() => (window as unknown as { __releaseShards: () => void }).__releaseShards());

const nextFrames = (page: Page) =>
  page.evaluate(() => new Promise<void>((done) => requestAnimationFrame(() => requestAnimationFrame(() => done()))));

/** The top of an element in the view, and the bottom of the masthead: a wide page has no bar. */
const viewTop = (page: Page, selector: string) =>
  page.locator(selector).evaluate((el) => Math.round(el.getBoundingClientRect().top));
const barBottom = (page: Page) => page.locator("header.app-header").evaluate((el) => Math.round(el.getBoundingClientRect().bottom));

/** Waits until two reads a frame apart agree, and returns that read. */
async function settled(page: Page, read: () => Promise<number>): Promise<number> {
  let last: number | undefined;
  await expect
    .poll(async () => {
      await nextFrames(page);
      const now = await read();
      const same = now === last;
      last = now;
      return same;
    })
    .toBe(true);
  return last!;
}

/**
 * The read is within 1 px of `before` once the rows are in, and stays there for several more frames.
 * The hold ignores a drift of up to 1.5 px (`option_list.rs`), so a rounded read may differ by one.
 */
async function expectStays(page: Page, read: () => Promise<number>, before: number, label: string) {
  const near = async () => Math.abs((await read()) - before) <= 1;
  await expect.poll(near, { message: label }).toBe(true);
  for (let frame = 0; frame < 6; frame++) {
    await nextFrames(page);
    await expect.poll(near, { message: `${label}, frame ${frame}`, timeout: 2000 }).toBe(true);
  }
}

const wizardRows = () => groups.find((group) => group.classes.includes(WIZARD))!.entries.length;

test("A jump to a later part stays put when the section's rows arrive", async ({ page }) => {
  await holdShards(page);
  for (const target of ["archetypes", "favored-class-bonuses"]) {
    await openClass(page, WIZARD, `?s=${target}`);
    // The section is still its `Loading` line when the page has jumped.
    await expect(countLine(page)).toContainText("Loading");
    const read = () => viewTop(page, `[data-class-section="${target}"]`);
    const before = await settled(page, read);
    if (target === "archetypes") {
      const bar = await barBottom(page);
      expect(before, "under the sticky bar").toBeGreaterThanOrEqual(bar - 1);
      expect(before, "near the top").toBeLessThan(bar + 120);
    }
    await releaseShards(page);
    await expect(rows(page)).toHaveCount(wizardRows());
    await expectStays(page, read, before, target);
  }
});

test("A heading anchor below the section stays put when the section's rows arrive", async ({ page }) => {
  await holdShards(page);
  // The Favored Class Bonuses heading comes after Archetypes, so after Options.
  await openClass(page, WIZARD, "?a=sec-favored-class-bonuses");
  await expect(page.locator("#h-sec-favored-class-bonuses")).toBeAttached();
  await expect(countLine(page)).toContainText("Loading");
  const read = () => viewTop(page, "#h-sec-favored-class-bonuses");
  const before = await settled(page, read);
  expect(before, "in the view").toBeGreaterThanOrEqual(0);
  await releaseShards(page);
  await expect(rows(page)).toHaveCount(wizardRows());
  await expectStays(page, read, before, "anchor");
});

test("A quick jump to Archetypes before the rows arrive stays put when they do", async ({ page }) => {
  await holdShards(page);
  await openClass(page, WIZARD);
  await parts(page).filter({ hasText: "Archetypes" }).click();
  await expect(countLine(page)).toContainText("Loading");
  const read = () => viewTop(page, '[data-class-section="archetypes"]');
  const before = await settled(page, read);
  const bar = await barBottom(page);
  expect(before, "under the sticky bar").toBeGreaterThanOrEqual(bar - 1);
  expect(before, "near the top").toBeLessThan(bar + 120);
  await releaseShards(page);
  await expect(rows(page)).toHaveCount(wizardRows());
  await expectStays(page, read, before, "quick jump");
});

test("A reader who has scrolled on is held where they are, not sent back to the jump", async ({ page }) => {
  await holdShards(page);
  await openClass(page, WIZARD, "?s=archetypes");
  await expect(countLine(page)).toContainText("Loading");
  await settled(page, () => viewTop(page, '[data-class-section="archetypes"]'));
  // The reader moves on to the Archetypes list and stays on what they chose to look at.
  await page.mouse.wheel(0, 400);
  const read = () => viewTop(page, '[data-class-section="archetypes"]');
  const before = await settled(page, read);
  expect(before).toBeLessThan(0);
  await releaseShards(page);
  await expect(rows(page)).toHaveCount(wizardRows());
  await expectStays(page, read, before, "scrolled reader");
});
