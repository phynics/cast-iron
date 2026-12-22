import type { Locator, Page } from "@playwright/test";
import { installedTest as test, test as cleanTest, expect, loadCorpus } from "./fixtures";
import { buildLibraryWithImportBodies, importFormBodies, inlineText, installLibrary, waitControlled } from "./helpers";

// The class-option power layout (#537; decisions 2026-11-20-class-option-power-layout and
// 2026-11-21-class-option-power-owner-cases): a power reads as printed prose, one head per power
// on a page of several, the power folded into the entry head on a one-power page, and today's
// labeled rows for anything that is not a validated power.
//
// The class-option phase of #540 converts every option to printed prose, and a converted option no
// longer goes through this layout. Every test of the layout itself (Evil Eye, Flight, Auspicious
// Mark, the Flame mystery, Natural Spell Combat) takes its import-form bodies from
// `tests/e2e/fixtures/import-form-options.json` through an overlay of the served library, so it does
// not depend on which options are still in that form.

const corpus = loadCorpus();

/** The text of a `.power`, one entry per paragraph after its head and meta line, in page order. */
const paragraphs = (power: Locator) => power.locator(":scope > p:not(.power-meta)").allInnerTexts();

const power = (page: Page, name: string) =>
  page.locator(".rich .power").filter({
    has: page.getByRole("heading", { name, exact: true }),
  });

async function open(page: Page, id: string, width = 1280) {
  await page.setViewportSize({ width, height: width === 390 ? 844 : 900 });
  await page.goto(`#/entry/${id}`);
  // The loading view shows the stub's title in an `h1` too. The entry itself is up when its own
  // title (`data-testid`) and its head are there, so a later `allInnerTexts` never reads a stub.
  await expect(page.getByTestId("entry-title")).toHaveText(corpus.entries.get(id)!.title);
  await expect(page.locator(".entry-head")).toBeVisible();
}

const overflow = (page: Page) =>
  page.evaluate(() => Math.max(document.documentElement.scrollWidth, document.body.scrollWidth) - window.innerWidth);

// A top-level `beforeEach` runs for every test of the file, so the tests that start from the stock
// library own their hook inside this group, and the overlay tests below install their own library.
test.describe("from the library as pinned", () => {
  test.beforeEach(async ({ page }) => {
    await installLibrary(page);
  });

  test("A converted arcane school renders its printed prose without power layout", async ({ page }) => {
    await open(page, "ref/arcaneschool/abjuration");
    const resistance = page.getByRole("heading", { name: "Resistance (Ex)", exact: true });
    await expect(resistance).toBeVisible();
    await expect(resistance.locator("xpath=ancestor::div[contains(@class,'feature-head')]")).toHaveCount(1);
    await expect(page.locator(".rich")).toContainText("At 11th level, this resistance increases to 10.");
    await expect(page.locator(".rich")).toContainText("You can use this ability a number of times per day");
    await expect(page.getByRole("heading", { name: "Banishment School", exact: true })).toBeVisible();
  });

  test("A converted domain renders prose and its spell list without power layout", async ({ page }) => {
    await open(page, "ref/domain/fire");
    const resistance = page.getByRole("heading", { name: "Fire Resistance (Ex)", exact: true });
    await expect(resistance).toBeVisible();
    await expect(resistance.locator("xpath=ancestor::div[contains(@class,'feature-head')]")).toHaveCount(1);
    await expect(page.locator(".rich")).toContainText("This resistance increases to 20 at 12th level.");
    await expect(page.locator(".rich")).toContainText("Domain Spells");
    await expect(page.locator(".rich")).toContainText("burning hands");
  });

  test("A converted option is printed prose: the ability type in the title, no power layout", async ({ page }) => {
    // Evil Eye since corpus v0.1.63: printed prose, `fields.ability_type` and no import rows.
    const evil = corpus.entries.get("ref/hex/evil-eye")!;
    expect(evil.fields.ability_type, "the compiled Evil Eye has an ability type").toBe("Su");
    expect(evil.fields.features, "the compiled Evil Eye has no feature list").toBeUndefined();
    await page.setViewportSize({ width: 1280, height: 900 });
    await page.goto(`#/entry/${evil.id}`);
    const title = page.getByTestId("entry-title");
    await expect(title).toHaveText(`${evil.title} (Su)`);
    await expect(page.getByRole("heading", { level: 1 })).toHaveText(`${evil.title} (Su)`);
    await expect(title.locator(".ability-tag")).toHaveText("(Su)");

    // None of the layout of a power: no head, no meta line, no facts line of the layout.
    await expect(page.locator(".rich .power")).toHaveCount(0);
    await expect(page.locator(".rich .power-head, .rich .power-name, .rich .power-meta")).toHaveCount(0);

    // The prose is the compiled body. Its first paragraph starts with the flavor, and the sentence
    // of the upgrade sits inside that paragraph, not in a row of its own.
    const first = inlineText(evil.body[0].content);
    expect(first).toMatch(/^The witch can cause doubt to creep into the mind of a foe within 30 feet/);
    expect(first).toContain("At 8th level");
    const rich = page.locator(".rich");
    await expect(rich.locator("p").first()).toHaveText(first);
    await expect(rich.locator("p").filter({ hasText: "At 8th level" })).toHaveCount(1);
    await expect(rich.locator("p").filter({ hasText: "At 8th level" })).toHaveText(first);
  });

  test("A converted divination school renders its printed prose at mobile width", async ({ page }) => {
    await open(page, "ref/arcaneschool/divination", 390);
    expect(await overflow(page)).toBeLessThanOrEqual(0);
    const forewarned = page.getByRole("heading", { name: "Forewarned (Su)", exact: true });
    await expect(forewarned).toBeVisible();
    await expect(forewarned.locator("xpath=ancestor::div[contains(@class,'feature-head')]")).toHaveCount(1);
    await expect(page.locator(".rich")).toContainText("At 8th level, you are always aware");
  });

  // phynics/cast-iron-data#165: the printed text of the Linnorm ray names no table, so the corpus
  // compiles one from the linnorm monsters and says so under a heading of its own before it.
  test("The Linnorm ray table of the Draconic bloodline says that it is compiled and links each linnorm", async ({ page }) => {
    await open(page, "ref/sorcbloodline/draconic");
    await expect(page.locator(".rich").getByRole("heading", { name: "Compiled Linnorm table", exact: true })).toHaveCount(1);
    await expect(page.locator(".rich p", { hasText: "It prints no table" })).toHaveCount(1);
    const table = page.locator(".rules-table").filter({ has: page.getByRole("link", { name: "Cairn Linnorm", exact: true }) });
    await expect(table).toHaveCount(1);
    await expect(table.locator("thead th")).toHaveText(["Linnorm", "Energy Type", "Shape", "Printed in"]);
    await expect(table.locator("tbody tr")).toHaveCount(9);
    await expect(table.getByRole("link", { name: "Cairn Linnorm", exact: true })).toHaveAttribute("href", /linnorm-cairn-linnorm/);
  });
});

// The overlay and the first install of the library take longer than the default budget.
const OVERLAY_TIMEOUT = 300_000;

cleanTest("A one-power page folds the head into the title and shows a facts line", async ({ page, server }) => {
  cleanTest.setTimeout(OVERLAY_TIMEOUT);
  const bodies = importFormBodies();
  const variant = buildLibraryWithImportBodies({ "ref/hex/evil-eye": bodies["ref/hex/evil-eye"] });
  try {
    await server.overlay(variant.dir);
    await installLibrary(page);
    await waitControlled(page);
    // The overlay has no `ability_type`, so the title is the bare name, as the entry's title says.
    const evil = corpus.entries.get("ref/hex/evil-eye")!;
    const title = evil.title.replace(/ \([^)]*\)$/, "");
    await page.setViewportSize({ width: 1280, height: 900 });
    await page.goto(`#/entry/${evil.id}`);
    await expect(page.getByTestId("entry-title")).toHaveText(title);
    await expect(page.locator(".entry-head")).toBeVisible();

    // The title is the entry title, never the name with its tag.
    await expect(page.getByRole("heading", { level: 1 })).toHaveText(title);
    // No power head repeats it.
    await expect(page.locator(".rich .power-head, .rich .power-name, .rich .power-meta")).toHaveCount(0);
    // The metadata line keeps kind and book; the facts line follows it and holds only text.
    const facts = page.locator(".entry-head > .entry-facts");
    await expect(facts).toHaveText("Supernatural (Su)");
    await expect(facts.getByRole("link")).toHaveCount(0);
    const order = await page.locator(".entry-head").evaluate((head) => Array.from(head.children).map((c) => c.className));
    expect(order.indexOf("entry-meta")).toBeLessThan(order.indexOf("entry-facts"));

    // The body starts with Flavor, without its label, then the effect, the upgrade and the rest.
    const lines = await paragraphs(page.locator(".rich .power"));
    expect(lines[0]).toBe("The witch can cause doubt to creep into the mind of a foe within 30 feet that she can see.");
    expect(lines[1]).toMatch(/^The target takes a -2 penalty/);
    expect(lines[2]).toMatch(/^At 8th level, the penalty increases to -4\./);
    expect(lines[3]).toMatch(/^Special: This hex lasts for a number of rounds/);
  } finally {
    await server.overlay(null);
    variant.cleanup();
  }
});

cleanTest("The facts line carries the action and the uses, and the level of a power with upgrades", async ({ page, server }) => {
  cleanTest.setTimeout(OVERLAY_TIMEOUT);
  const bodies = importFormBodies();
  const ids = ["ref/ragepower/auspicious-mark", "ref/hex/flight"];
  const variant = buildLibraryWithImportBodies(Object.fromEntries(ids.map((id) => [id, bodies[id]])));
  try {
    await server.overlay(variant.dir);
    await installLibrary(page);
    await waitControlled(page);
    await page.setViewportSize({ width: 1280, height: 900 });

    // Auspicious Mark: Flavor, a Swift effect, Usage, Special. The `_rage_` of the corpus is
    // emphasis in the typed text; the facts line holds plain text.
    await open(page, "ref/ragepower/auspicious-mark");
    const facts = page.locator(".entry-head > .entry-facts");
    expect(await facts.locator("span:not(.meta-sep):not(.sr-only)").allInnerTexts()).toEqual([
      "Supernatural (Su)",
      "Swift action",
      "Once per rage",
    ]);
    await expect(facts.locator("em, strong, a")).toHaveCount(0);
    const mark = await paragraphs(page.locator(".rich .power"));
    expect(mark[0]).toMatch(/^The barbarian has been marked by the spirits/); // Flavor, without its label
    expect(mark[1]).toMatch(/^By spending 2 rounds of rage/);
    expect(mark.at(-1)).toMatch(/^Special: She can call on the auspicious mark/);
    expect(mark.join("\n")).not.toContain("Once per rage"); // Usage is in the facts line only

    // Flight: gained at 1st level, two upgrades after the effect.
    await open(page, "ref/hex/flight");
    expect(await page.locator(".entry-head > .entry-facts span:not(.meta-sep):not(.sr-only)").allInnerTexts()).toEqual([
      "Supernatural (Su)",
      "Level 1",
    ]);
    const flight = await paragraphs(page.locator(".rich .power"));
    expect(flight[0]).toMatch(/^The witch grows lighter as she gains power/);
    expect(flight[1]).toMatch(/^The witch can use feather fall at will/);
    expect(flight[2]).toMatch(/^At 3rd level, she can cast levitate once per day\./);
    expect(flight[3]).toMatch(/^At 5th level, she can fly/);
    expect(flight[4]).toMatch(/^Special: This hex only affects the witch\./);
  } finally {
    await server.overlay(null);
    variant.cleanup();
  }
});

cleanTest("A mystery keeps the Prereq row and shows no level where Gained is absent", async ({ page, server }) => {
  cleanTest.setTimeout(OVERLAY_TIMEOUT);
  const bodies = importFormBodies();
  const variant = buildLibraryWithImportBodies({ "ref/mystery/flame": bodies["ref/mystery/flame"] });
  try {
    await server.overlay(variant.dir);
    await installLibrary(page);
    await waitControlled(page);
    await open(page, "ref/mystery/flame");

    const firestorm = power(page, "Firestorm (Su)");
    await expect(firestorm.locator(".power-level")).toHaveCount(0);
    await expect(firestorm.locator(".power-leader")).toHaveCount(0);
    expect(await firestorm.locator(".power-meta span:not(.meta-sep):not(.sr-only)").allInnerTexts()).toEqual([
      "Standard action",
      "Once per day.",
    ]);
    const lines = await paragraphs(firestorm);
    expect(lines[0]).toBe("You can cause fire to erupt around you."); // Flavor, without its label
    expect(lines[1]).toMatch(/^You can create one 10-foot cube of fire per oracle level/);
    // The level of the prerequisite never becomes the level of the power.
    expect(lines.at(-1)).toBe("Prereq: 11th-level oracle");

    // The base effect, then the upgrades in ascending level, then the other rows.
    const form = power(page, "Form of Flame (Su)");
    const formLines = await paragraphs(form);
    expect(formLines[0]).toMatch(/^You can assume the form of a Small fire elemental/);
    expect(formLines.slice(1, 4).map((line) => line.slice(0, 14))).toEqual([
      "At 9th level, ",
      "At 11th level,",
      "At 13th level,",
    ]);
    // Prereq and the other rows come after the upgrades, with their bold labels.
    expect(formLines.slice(4).map((line) => line.split(":")[0])).toEqual(["Prereq", "Special"]);

    // Special keeps its bold label and stays after the effect.
    const burning = power(page, "Burning Magic (Su)");
    const burningLines = await paragraphs(burning);
    // The effect's continuation paragraph stays directly after the effect.
    expect(burningLines[0]).toMatch(/^Whenever a creature fails a saving throw and takes fire damage/);
    expect(burningLines[1]).toMatch(/^The fire lasts for 1d4 rounds/);
    expect(burningLines.at(-1)).toMatch(/^Special: Spells that do not grant a save/);
    await expect(burning.locator(":scope > p").last().locator("strong")).toHaveText("Special:");
  } finally {
    await server.overlay(null);
    variant.cleanup();
  }
});

cleanTest("Continuation paragraphs stay with their row, in print order", async ({ page, server }) => {
  cleanTest.setTimeout(OVERLAY_TIMEOUT);
  const bodies = importFormBodies();
  const variant = buildLibraryWithImportBodies({ "ref/arcana/natural-spell-combat": bodies["ref/arcana/natural-spell-combat"] });
  try {
    await server.overlay(variant.dir);
    await installLibrary(page);
    await waitControlled(page);
    await open(page, "ref/arcana/natural-spell-combat");
    const lines = await paragraphs(page.locator(".rich .power"));
    expect(lines).toHaveLength(5);
    expect(lines[0]).toMatch(/^The magus can use his spell combat class feature with a natural attack/); // the effect
    expect(lines[1]).toMatch(/^If the natural attack is made with an appendage/); // the effect's continuation
    expect(lines[2]).toMatch(/^Special: A magus can select this arcana more than once\./);
    expect(lines[3]).toMatch(/^Each time he selects this arcana/); // the Special's continuation
    expect(lines[4]).toMatch(/^This arcana otherwise functions exactly like the spell combat class feature\./);
    // Only the Special row carries a label.
    expect(await page.locator(".rich .power > p strong").allInnerTexts()).toEqual(["Special:"]);
  } finally {
    await server.overlay(null);
    variant.cleanup();
  }
});
