import fs from "node:fs";
import path from "node:path";
import type { Locator } from "@playwright/test";
import { installedTest as test, distManifest, expect, loadCorpus, ROOT, type Page } from "./fixtures";
import {
  buildLibraryWithEntryPatch, closeQuickSearch, findLibraryFile, inlineText, installLibrary, offNotice,
  openQuickSearch, quickAllOptions, quickField, quickSearch, tableRows, waitControlled,
} from "./helpers";

const corpus = loadCorpus();

interface Rule {
  group: string;
  label: string;
  id: string;
  /** The heading of the section that the name shows. */
  section?: string;
  /** Where `Open the page` goes inside the entry. */
  anchor?: string;
  /** The bold words that the shown paragraphs start with. */
  lead?: string;
}

/**
 * The names as `crates/web/src/quick_reference.rs` lists them, read from the source so that the
 * spec follows the constant instead of repeating it. A change to the shape of the constant
 * breaks the count below, and the spec with it.
 */
function quickRules(): Rule[] {
  const source = fs.readFileSync(path.join(ROOT, "crates/web/src/quick_reference.rs"), "utf8");
  const constants = new Map<string, Omit<Rule, "group">[]>();
  const constant = /const (CONDITIONS|ACTIONS|COMBAT_MODIFIERS|EVERY_SESSION): &\[Rule\] = &\[([\s\S]*?)\n\];/g;
  for (const [, name, body] of source.matchAll(constant)) {
    const rules = [...body.matchAll(/rule(_at|_table|_from)?\(\s*"([^"]+)",\s*"([^"]+)"(?:,\s*"([^"]+)")?\s*,?\s*\)/g)].map(
      ([, form, label, id, part]) => ({
        label,
        id,
        section: form === "_from" ? undefined : part,
        anchor: form === "_at" ? part : undefined,
        lead: form === "_from" ? part : undefined,
      }),
    );
    constants.set(name, rules);
  }
  const groups: [string, string][] = [
    ["Conditions", "CONDITIONS"],
    ["Actions", "ACTIONS"],
    ["Combat modifiers", "COMBAT_MODIFIERS"],
    ["Every session", "EVERY_SESSION"],
  ];
  return groups.flatMap(([group, name]) => (constants.get(name) ?? []).map((rule) => ({ group, ...rule })));
}

const rules = quickRules();
const groupNames = ["Conditions", "Actions", "Combat modifiers", "Every session"];
const groupSizes = [35, 7, 6, 9];
const slug = (text: string) => text.toLowerCase().replace(/[^a-z0-9]+/g, "-");
const reference = "#/quick/reference";
const place = (rule: Rule) => `${reference}/${slug(rule.group)}/${slug(rule.label)}`;
const pageOf = (rule: Rule) => `#/entry/${rule.id}${rule.anchor ? `?a=${rule.anchor}` : ""}`;
const names = (page: Page) => page.locator("main .quick-name");
const name = (page: Page, label: string) => page.locator("main").getByRole("button", { name: label, exact: true });
const text = (page: Page, label: string) => page.locator("main").getByRole("group", { name: label, exact: true });
const group = (page: Page, label: string) =>
  page.getByRole("group", { name: "Group", exact: true }).getByRole("radio", { name: label, exact: true });
const top = async (locator: Locator) => (await locator.boundingBox())!.y;

test.beforeEach(async ({ page, context }) => {
  await installLibrary(page);
  await waitControlled(page);
  await context.setOffline(true);
});

const tools = [
  { name: "Attack routine", href: "#/quick/attack-routine" },
  { name: "Dice", href: "#/quick/dice" },
  { name: "Spellcasting", href: "#/quick/spellcasting" },
  { name: "Fractional bonuses", href: "#/quick/fractional-bonuses" },
] as const;

test("Tools has a row for each tool and for each group of Quick reference", async ({ page }) => {
  await page.goto("#/quick");
  await expect(page.getByRole("heading", { name: "Tools", level: 1 })).toBeVisible();
  await expect(page).toHaveTitle(/^Tools · Cast Iron$/);
  await expect(page.locator("main h2")).toHaveText(["Quick reference"]);
  const breadcrumb = page.getByRole("navigation", { name: "Breadcrumb", exact: true });
  await expect(breadcrumb).toHaveCount(0);
  // A tool without saved work has its name and nothing else.
  const rows = page.locator("main a.tool-row");
  await expect(rows).toHaveText([...tools.map((tool) => tool.name), ...groupNames]);

  for (const tool of tools) {
    const row = page.locator("main").getByRole("link", { name: tool.name, exact: true });
    await expect(row).toHaveAttribute("href", tool.href);
    await row.click();
    await expect(page).toHaveURL(new RegExp(`${escapeRegExp(tool.href)}$`));
    await expect(page.getByRole("heading", { name: tool.name, level: 1 })).toBeVisible();
    await expect(page.getByRole("navigation", { name: "Primary" }).getByRole("link", { name: "Tools", exact: true }))
      .toHaveAttribute("aria-current", "page");
    await expect(page.locator("main")).toBeFocused();
    await expect(breadcrumb.getByRole("link")).toHaveText(["Tools"]);
    await breadcrumb.getByRole("link", { name: "Tools", exact: true }).click();
    await expect(page).toHaveURL(/#\/quick$/);
  }
  for (const label of groupNames) {
    await page.locator("main").getByRole("link", { name: label, exact: true }).click();
    await expect(page).toHaveURL(new RegExp(`${reference}/${slug(label)}$`));
    await expect(page.getByRole("heading", { name: "Quick reference", level: 1 })).toBeVisible();
    await expect(page).toHaveTitle(/^Quick reference · Cast Iron$/);
    await expect(group(page, label)).toBeChecked();
    await expect(names(page)).toHaveText(rules.filter((rule) => rule.group === label).map((rule) => rule.label));
    await breadcrumb.getByRole("link", { name: "Tools", exact: true }).click();
    await expect(page).toHaveURL(/#\/quick$/);
  }
});

test("Tools shows the saved work of a tool, also after a reload", async ({ page }) => {
  await page.goto("#/quick/attack-routine");
  await page.getByRole("button", { name: "Add weapon", exact: true }).click();
  const form = page.getByRole("dialog");
  const weapon = "Longsword of the very long and winding name";
  await form.getByLabel("Weapon name").fill(weapon);
  await form.getByLabel("Base damage").fill("1d8");
  await form.getByRole("button", { name: "Save", exact: true }).click();
  await expect(form).toBeHidden();

  await page.goto("#/quick/spellcasting");
  await setUpCleric(page);
  await page.goto("#/quick");
  const row = (label: string) => page.locator("main a.tool-row").filter({ hasText: label });
  const value = (label: string) => row(label).locator(".tool-row-value");
  const check = async () => {
    await expect(value("Attack routine")).toHaveText(weapon);
    await expect(value("Spellcasting")).toHaveText("Cleric");
    await expect(value("Dice")).toBeEmpty();
    await expect(value("Fractional bonuses")).toBeEmpty();
  };
  await check();
  await page.reload();
  await check();
  await page.setViewportSize({ width: 320, height: 800 });
  expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(320);
});

async function setUpCleric(page: Page) {
  const dialog = page.getByRole("dialog");
  await page.getByRole("button", { name: "Set up worksheet", exact: true }).click();
  await dialog.getByRole("radio", { name: /^Prepared/ }).check();
  await dialog.getByRole("spinbutton", { name: /Slots/i }).fill("1");
  await dialog.getByRole("button", { name: /^Class \(spell list\) ·/ }).click();
  await dialog.getByRole("button", { name: "Cleric", exact: true }).click();
  await dialog.getByRole("button", { name: "Create worksheet", exact: true }).click();
  await expect(dialog).toBeHidden();
}

async function checkDisclosure(summary: Locator, content: Locator) {
  const chevron = summary.locator("svg.disclosure-chevron");
  await expect(chevron).toHaveAttribute("aria-hidden", "true");
  await expect(summary).toHaveCSS("list-style-type", "none");
  expect((await summary.boundingBox())!.height).toBeGreaterThanOrEqual(44);
  await expect(content).toBeHidden();
  await summary.focus();
  await summary.press("Enter");
  await expect(content).toBeVisible();
  await expect(summary).toBeFocused();
  await summary.press("Space");
  await expect(content).toBeHidden();
  await expect(summary).toBeFocused();
}

test("Spell review offers a keyboard disclosure and keeps focus on return from the spell page offline", async ({ page }) => {
  await page.goto("#/quick/spellcasting");
  const dialog = page.getByRole("dialog");
  await setUpCleric(page);
  // A quiet button is accent text, so it does not read as one of the muted labels (#986).
  // The pointer stays where `Create worksheet` was, and a hovered quiet button is body text.
  await page.mouse.move(0, 0);
  const colors = await page.getByRole("button", { name: "Transfer worksheet", exact: true }).evaluate((el) => {
    const probe = el.parentElement!.appendChild(document.createElement("span"));
    probe.style.color = "var(--accent)";
    const accent = getComputedStyle(probe).color;
    probe.remove();
    return { button: getComputedStyle(el).color, accent };
  });
  expect(colors.button).toBe(colors.accent);

  const level = page.getByRole("region", { name: "1st level", exact: true });
  await level.getByRole("button", { name: /^Prepare / }).click();
  await dialog.getByRole("searchbox", { name: "Find a spell" }).fill("Bless");
  await dialog.getByRole("button", { name: "Bless", exact: true }).click();
  await dialog.getByRole("button", { name: "Prepare spell", exact: true }).click();
  await page.getByRole("button", { name: "In play", exact: true }).click();
  const spell = level.getByRole("button", { name: /^Bless ·/ });
  await spell.click();
  const lists = dialog.locator(".worksheet-spell-lists");
  await checkDisclosure(
    lists.locator("summary", { hasText: /^School and spell lists$/ }),
    lists.locator("p").first(),
  );

  const openSpell = dialog.getByRole("link", { name: "Open spell page", exact: true });
  await expect(openSpell.locator("svg")).toHaveAttribute("aria-hidden", "true");
  await openSpell.press("Enter");
  await expect(page.getByRole("heading", { name: "Bless", level: 1, exact: true })).toBeVisible();
  const back = page.getByRole("link", { name: "Back to Spellcasting", exact: true });
  await expect(back.locator("svg")).toHaveAttribute("aria-hidden", "true");
  await back.press("Enter");
  await expect(spell).toBeFocused();
});

test("Tools and Quick reference fit the screen and keep 44 px targets with enlarged text", async ({ page }, info) => {
  const sizes = info.project.name === "mobile-chromium"
    ? [[390, "100%"], [320, "100%"], [390, "150%"], [390, "200%"], [320, "200%"]] as const
    : [[1280, "150%"], [1280, "200%"], [768, "200%"]] as const;
  for (const address of ["#/quick", `${reference}/conditions/shaken`]) {
    await page.goto(address);
    await expect(page.locator("main :is(a.tool-row, .quick-panel .rich)").first()).toBeVisible();
    for (const [width, fontSize] of sizes) {
      await page.setViewportSize({ width, height: 844 });
      const problems = await page.evaluate((size) => {
        document.documentElement.style.fontSize = size;
        const vw = document.documentElement.clientWidth;
        const over = document.documentElement.scrollWidth - vw;
        const problems = over > 0 ? [`page: ${over} px too wide`] : [];
        for (const el of document.querySelectorAll<HTMLElement>("main :is(a.tool-row, .quick-name, .tool-segments label, .quick-page-link a)")) {
          const { height, left, right } = el.getBoundingClientRect();
          if (height < 44) problems.push(`${el.textContent}: height ${height}`);
          if (left < -1 || right > vw + 1) problems.push(`${el.textContent}: ${left} to ${right}`);
          if (el.scrollWidth > el.clientWidth + 1) problems.push(`${el.textContent}: ${el.scrollWidth} in ${el.clientWidth}`);
        }
        // Something at the end that has no room beside the name goes below it. The chevron stays.
        for (const el of document.querySelectorAll<HTMLElement>("main a.tool-row")) {
          const chevron = el.querySelector(".tool-row-chevron")!.getBoundingClientRect();
          const name = el.querySelector(".tool-row-name")!.getBoundingClientRect();
          if (chevron.left < name.right || chevron.top > el.getBoundingClientRect().top + el.clientHeight / 2) {
            problems.push(`${el.textContent}: the chevron is not beside the name`);
          }
        }
        return problems;
      }, fontSize);
      expect(problems, `${address} at ${width}px, ${fontSize}`).toEqual([]);
    }
    await page.evaluate(() => { document.documentElement.style.fontSize = ""; });
  }
});

/** The words that a name must show: the start of its entry, its section or its paragraphs. */
function firstWords(rule: Rule): string {
  const body = corpus.entries.get(rule.id)!.body as any[];
  let start = 0;
  if (rule.section) start = body.findIndex((block) => block.t === "heading" && `sec-${slug(inlineText(block.content))}` === rule.section) + 1;
  if (rule.lead) start = body.findIndex((block) => block.t === "paragraph" && inlineText(block.content).startsWith(rule.lead!));
  expect(start, `${rule.label}: no such place`).toBeGreaterThanOrEqual(rule.section ? 1 : 0);
  const block = body[start];
  const content = block.t === "table" ? tableRows(block)[0].cells[0].content : block.t === "list" ? block.items[0][0].content : block.content;
  return inlineText(content).replace(/\s+/g, " ").trim().slice(0, 40);
}

test("Every name opens its text on a phone, with tables that fit and a link to its page, offline", async ({ page }) => {
  test.setTimeout(120_000);
  const width = 320;
  expect(rules.length).toBe(groupSizes.reduce((a, b) => a + b, 0));
  await page.setViewportSize({ width, height: 700 });
  for (const [index, label] of groupNames.entries()) {
    const own = rules.filter((rule) => rule.group === label);
    expect(own).toHaveLength(groupSizes[index]);
    await page.goto(`${reference}/${slug(label)}`);
    for (const rule of own) {
      expect(corpus.entries.has(rule.id), `${rule.label}: ${rule.id} is not in the library`).toBe(true);
      await name(page, rule.label).click();
      const panel = text(page, rule.label);
      await expect(name(page, rule.label)).toHaveAttribute("aria-expanded", "true");
      await expect(panel.locator(".rich"), rule.label).toContainText(firstWords(rule));
      await expect(page.locator(".quick-panel")).toHaveCount(1);
      await expect(panel.getByRole("link", { name: "Open the page", exact: true })).toHaveAttribute("href", pageOf(rule));
      const wide = await panel.locator(".table-wrap").evaluateAll((tables) =>
        tables.map((table) => table.scrollWidth - table.clientWidth).filter((over) => over > 0));
      expect(wide, `${rule.label}: a table scrolls sideways`).toEqual([]);
      expect(await page.evaluate(() => document.documentElement.scrollWidth), rule.label).toBeLessThanOrEqual(width);
    }
  }
});

/**
 * The names whose text is not the whole of an obvious entry, written out here and not read from
 * the constant: a wrong but valid id would otherwise pass the sweep above, because the sweep takes
 * its expectations from the same constant. `anchorText` is the heading that `Open the page` reaches.
 */
const SPECIAL: { label: string; id: string; title: string; has: string; lacks: string; anchorText?: string }[] = [
  { label: "Broken", id: "ref/rule/broken-and-fragile", title: "Broken and Fragile", has: "Broken", lacks: "Fragile:" },
  { label: "Dead", id: "ref/misc/dead", title: "Dead", has: "hit points", lacks: "More" },
  { label: "Grappled", id: "ref/rule/grapple-conditions", title: "Grapple Conditions", has: "Grappled", lacks: "Pinned:" },
  { label: "Pinned", id: "ref/rule/grapple-conditions", title: "Grapple Conditions", has: "Pinned", lacks: "Grappled:" },
  { label: "Attack roll modifiers", id: "ref/rule/combat-modifiers", title: "Combat Modifiers", has: "On higher ground", lacks: "Behind cover" },
  {
    label: "AC modifiers", id: "ref/rule/combat-modifiers", title: "Combat Modifiers", has: "Behind cover", lacks: "On higher ground",
    anchorText: "Table 8-6: Armor Class Modifiers",
  },
  {
    label: "What provokes", id: "ref/rule/attacks-of-opportunity", title: "Attacks of Opportunity", has: "Drink a potion", lacks: "Combat Reflexes",
    anchorText: "Actions That Provoke Attacks of Opportunity",
  },
  {
    label: "Two-weapon fighting", id: "ref/rule/two-weapon-fighting", title: "Two-Weapon Fighting", has: "Normal penalties", lacks: "Double Weapons",
    anchorText: "Table 8-7: Two-Weapon Fighting Penalties",
  },
  { label: "Concentration", id: "ref/rule/concentration", title: "Concentration", has: "Cast defensively", lacks: "Injury" },
];

test("The special names show their own part, and their page opens there", async ({ page }) => {
  for (const want of SPECIAL) {
    const rule = rules.find((rule) => rule.label === want.label);
    expect(rule, `${want.label} is not in the constant`).toBeTruthy();
    expect(rule!.id, `${want.label}: id`).toBe(want.id);
    expect(corpus.entries.get(want.id)?.title, `${want.id} in the library`).toBe(want.title);
    // The address of a name is a shared link too.
    await page.goto(place(rule!));
    const panel = text(page, want.label);
    await expect(panel.locator(".rich"), want.label).toContainText(want.has);
    await expect(panel.locator(".rich"), want.label).not.toContainText(want.lacks);
    await expect(name(page, want.label), want.label).toBeInViewport();
    await panel.getByRole("link", { name: "Open the page", exact: true }).click();
    await expect(page.getByRole("heading", { name: want.title, level: 1 }), want.label).toBeVisible();
    if (want.anchorText) {
      const heading = page.locator(`#h-${rule!.anchor}`);
      await expect(heading, want.label).toHaveText(want.anchorText);
      await expect(heading, want.label).toBeInViewport();
    }
  }
});

test("Back, Forward and a reload keep the group, the open name and the place", async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 });
  await page.goto("#/quick");
  await page.locator("main").getByRole("link", { name: "Conditions", exact: true }).click();
  await group(page, "Combat modifiers").check();
  await expect(page).toHaveURL(new RegExp(`${reference}/combat-modifiers$`));
  await name(page, "Cover").click();
  const panel = text(page, "Cover");
  // A long text shows its start. More shows the rest here.
  const more = panel.getByRole("button", { name: "More", exact: true });
  const start = (await panel.locator(".rich").innerText()).length;
  await more.click();
  await expect(more).toHaveCount(0);
  expect((await panel.locator(".rich").innerText()).length).toBeGreaterThan(2 * start);
  await expect(page).toHaveURL(new RegExp(`${reference}/combat-modifiers/cover\\?all=1$`));

  const link = panel.getByRole("link", { name: "Open the page", exact: true });
  await link.scrollIntoViewIfNeeded();
  const y = await page.evaluate(() => scrollY);
  expect(y).toBeGreaterThan(300);
  await link.click();
  await expect(page.getByRole("heading", { name: "Cover", level: 1 })).toBeVisible();
  await page.goBack();
  await expect(panel).toBeVisible();
  await expect(group(page, "Combat modifiers")).toBeChecked();
  await expect.poll(async () => Math.abs(await page.evaluate(() => scrollY) - y)).toBeLessThanOrEqual(2);
  await page.goForward();
  await expect(page.getByRole("heading", { name: "Cover", level: 1 })).toBeVisible();
  await page.goBack();
  await expect(panel).toBeVisible();
  await page.reload();
  await expect(group(page, "Combat modifiers")).toBeChecked();
  await expect(panel).toBeVisible();
  await expect(more).toHaveCount(0);
  await expect.poll(async () => Math.abs(await page.evaluate(() => scrollY) - y)).toBeLessThanOrEqual(2);
  // Everything on the page was one step of the history.
  await page.goBack();
  await expect(page).toHaveURL(/#\/quick$/);

  // A link from another version opens the group. One to no group is no page.
  await page.goto(`${reference}/actions/no-such-rule`);
  await expect(group(page, "Actions")).toBeChecked();
  await expect(page.locator(".quick-panel")).toHaveCount(0);
  await page.goto(`${reference}/no-such-group`);
  await expect(page.getByRole("heading", { name: "Page not found", level: 1 })).toBeVisible();
  await page.goto(reference);
  await expect(group(page, "Conditions")).toBeChecked();
});

test("A name stays under the finger, opens one text at a time and closes again", async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 });
  await page.goto(`${reference}/conditions/blinded`);
  await expect(text(page, "Blinded").locator(".rich")).toBeVisible();
  // The text of Blinded closes above it.
  const dazed = name(page, "Dazed");
  await dazed.scrollIntoViewIfNeeded();
  await page.evaluate(() => scrollBy(0, 150));
  const before = await top(dazed);
  await dazed.click();
  await expect(text(page, "Dazed").locator(".rich")).toBeInViewport({ ratio: 0.99 });
  await expect(page.locator(".quick-panel")).toHaveCount(1);
  expect(Math.abs(await top(dazed) - before)).toBeLessThanOrEqual(1);

  // The last name of the view: the page moves so far that its text is in view.
  const unconscious = name(page, "Unconscious");
  await unconscious.scrollIntoViewIfNeeded();
  await unconscious.click();
  await expect(text(page, "Unconscious").getByRole("link", { name: "Open the page" })).toBeInViewport({ ratio: 0.99 });
  await expect(unconscious).toBeInViewport({ ratio: 0.9 });
  await unconscious.click();
  await expect(page.locator(".quick-panel")).toHaveCount(0);
  await expect(unconscious).toHaveAttribute("aria-expanded", "false");
  await expect(page).toHaveURL(new RegExp(`${reference}/conditions$`));

  // Another group starts at its first name, and the groups stay in view.
  await group(page, "Actions").check();
  await expect(name(page, "Action types")).toBeInViewport({ ratio: 0.9 });
  await expect(group(page, "Actions")).toBeInViewport({ ratio: 0.99 });
});

test("The name of a long text stays in view, and a mark of a note stays on the page", async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 });
  await page.goto(`${reference}/actions/standard`);
  const panel = text(page, "Standard");
  const table = panel.locator("table").first();
  await expect(table).toBeVisible();
  const again = panel.locator(".quick-again");
  // Behind the name while the name is there.
  expect(await again.evaluate((el) => {
    const { left, top, height } = el.getBoundingClientRect();
    return document.elementFromPoint(left + 20, top + height / 2) === el;
  })).toBe(false);
  await panel.locator("tbody tr").nth(12).evaluate((row) => row.scrollIntoView({ block: "center" }));
  await expect(name(page, "Standard")).not.toBeInViewport();
  await expect(again).toBeInViewport({ ratio: 0.99 });
  const bar = (await page.locator("#quick-bar").boundingBox())!;
  expect(Math.abs(await top(again) - bar.y - bar.height)).toBeLessThanOrEqual(1);

  const mark = panel.locator("sup a").first();
  const note = panel.locator(".note").first();
  await mark.click();
  await expect(note).toBeInViewport();
  await note.getByRole("link", { name: /^Back to note/ }).first().click();
  await expect(mark).toBeInViewport();
  await expect(page).toHaveURL(new RegExp(`${reference}/actions/standard$`));

  // Another link of the text goes to its page, as on the page of the rule.
  await page.goto(`${reference}/conditions/shaken`);
  const link = text(page, "Shaken").locator(".rich a[href^='#/entry/']").first();
  const href = (await link.getAttribute("href"))!;
  await link.click();
  await expect(page).toHaveURL(new RegExp(`${escapeRegExp(href)}$`));
});

test("The keyboard goes from a name to its text and on to the next name", async ({ page }) => {
  await page.goto(`${reference}/combat-modifiers`);
  await group(page, "Combat modifiers").focus();
  await page.keyboard.press("Tab");
  await expect(name(page, "Attack roll modifiers")).toBeFocused();
  await name(page, "Cover").focus();
  await page.keyboard.press("Enter");
  const panel = text(page, "Cover");
  await expect(panel.locator(".rich")).toBeVisible();
  await expect(name(page, "Cover")).toBeFocused();
  const more = panel.getByRole("button", { name: "More", exact: true });
  await more.focus();
  await page.keyboard.press("Enter");
  await expect(panel).toBeFocused();
  await panel.getByRole("link", { name: "Open the page", exact: true }).focus();
  await page.keyboard.press("Tab");
  await expect(name(page, "Concealment")).toBeFocused();
});

test("A rule of a book that is off says so, and a text that cannot be read says so", async ({ page }) => {
  const id = "ref/misc/shaken";
  await page.goto(`${reference}/conditions`);
  const shard = corpus.catalog.entries.find((entry) => entry.id === id)!.shard;
  const file = findLibraryFile(distManifest(), shard).path;
  await page.evaluate(async (path) => {
    for (const key of await caches.keys()) await (await caches.open(key)).delete(`content/${path}`);
  }, file);
  await name(page, "Shaken").click();
  await expect(text(page, "Shaken").getByRole("alert")).toContainText("Part of the library can't be read on this device.");
  await expect(text(page, "Shaken").getByRole("link", { name: "Open the page" })).toBeVisible();

  await page.goto("#/books/manage");
  const book = page.locator(".book-directory-item[data-book-id='core-rulebook']").getByRole("checkbox");
  await book.uncheck();
  await expect(book).not.toBeChecked();
  await expect(book).toBeEnabled();
  await page.goto(`${reference}/conditions/shaken`);
  const { text: off } = offNotice(id);
  await expect(text(page, "Shaken").locator(".disabled-book-notice")).toHaveText(`${off} Manage books`);
});

test("The Tools tab is the third primary tab and shows its state on the quick page", async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 800 });
  await page.goto("#/quick");
  const tabs = page.getByRole("navigation", { name: "Primary" }).getByRole("link");
  await expect(tabs).toHaveText(["Home", "Books", "Tools", "Settings"]);
  await expect(tabs.nth(2)).toHaveAttribute("href", "#/quick");
  await expect(tabs.nth(2)).toHaveAttribute("aria-current", "page");
  for (const i of [0, 1, 3]) await expect(tabs.nth(i)).not.toHaveAttribute("aria-current", "page");
  for (const i of [0, 1, 2, 3]) await expect(tabs.nth(i).locator(".nav-icon svg")).toBeVisible();
  await tabs.nth(1).click();
  await expect(page).toHaveURL(/#\/books$/);
  await expect(tabs.nth(1)).toHaveAttribute("aria-current", "page");
  await expect(tabs.nth(2)).not.toHaveAttribute("aria-current", "page");
  await tabs.nth(2).click();
  await expect(page).toHaveURL(/#\/quick$/);
  await expect(tabs.nth(2)).toHaveAttribute("aria-current", "page");
  await expect(page.getByRole("heading", { name: "Tools", level: 1 })).toBeVisible();
});

test("At 390 px the bottom bar holds four equal targets of at least 44 px, Tools third", async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 });
  await page.goto("#/quick");
  await expect(page.getByRole("heading", { name: "Tools", level: 1 })).toBeVisible();
  const boxes = await page.locator("header.app-header nav a.nav-link").evaluateAll((links) =>
    links.map((a) => {
      const r = a.getBoundingClientRect();
      return { text: (a.textContent ?? "").trim(), x: r.x, y: r.y, width: r.width, height: r.height };
    }),
  );
  expect(boxes.map((b) => b.text)).toEqual(["Home", "Books", "Tools", "Settings"]);
  for (const box of boxes) {
    expect(box.width, box.text).toBeGreaterThanOrEqual(44);
    expect(box.height, box.text).toBeGreaterThanOrEqual(44);
    expect(box.y + box.height, `${box.text} is inside the window`).toBeLessThanOrEqual(844);
    expect(box.y, `${box.text} is at the bottom`).toBeGreaterThan(844 - 120);
    expect(Math.abs(box.width - boxes[0].width), `${box.text} has the width of the others`).toBeLessThanOrEqual(1);
  }
  for (let i = 1; i < boxes.length; i++) expect(boxes[i].x).toBeGreaterThanOrEqual(boxes[i - 1].x + boxes[i - 1].width - 1);
  await expect(page.locator("header.app-header nav a[aria-current=page]")).toHaveText("Tools");
  const overflow = await page.evaluate(() => document.documentElement.scrollWidth - document.documentElement.clientWidth);
  expect(overflow).toBeLessThanOrEqual(0);
  // The last row of the page is not hidden behind the bar.
  const last = page.locator("main a.tool-row").last();
  await last.scrollIntoViewIfNeeded();
  const lastBox = (await last.boundingBox())!;
  expect(lastBox.y + lastBox.height).toBeLessThanOrEqual(boxes[0].y);
});

test("At 390 px the bottom bar stays pinned to the bottom after scrolling down and back up", async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 });
  await page.goto("#/quick");
  await expect(page.getByRole("heading", { name: "Tools", level: 1 })).toBeVisible();
  const bar = page.locator("header.app-header nav");
  await page.evaluate(() => window.scrollTo(0, 1200));
  const down = (await bar.boundingBox())!;
  expect(Math.round(down.y + down.height)).toBe(844);
  await page.evaluate(() => window.scrollTo(0, 300));
  const up = (await bar.boundingBox())!;
  expect(Math.round(up.y + up.height)).toBe(844);
});

async function expectHeaderFits(page: Page, width: number) {
  {
    await page.setViewportSize({ width, height: 800 });
    await page.goto("#/quick");
    await expect(page.getByRole("heading", { name: "Tools", level: 1 })).toBeVisible();
    const measure = () =>
      page.evaluate(() => {
        const header = document.querySelector("header.app-header")!;
        // The visually hidden status element has no box of its own to place.
        const items = [...header.children].filter((el) => !el.classList.contains("sr-only")).map((el) => {
          const r = el.getBoundingClientRect();
          return { cls: el.className || el.tagName, left: r.left, right: r.right, top: r.top, bottom: r.bottom };
        });
        const nav = header.querySelector("nav")!;
        const links = [...nav.querySelectorAll("a")].map((a) => {
          const r = a.getBoundingClientRect();
          return { text: (a.textContent ?? "").trim(), top: r.top, bottom: r.bottom, height: r.height };
        });
        const h1 = document.querySelector("main h1")!.getBoundingClientRect();
        return {
          items,
          links,
          headerHeight: header.getBoundingClientRect().height,
          h1Left: h1.left,
          overflow: document.documentElement.scrollWidth - document.documentElement.clientWidth,
        };
      });
    const quick = await measure();
    expect(quick.overflow).toBeLessThanOrEqual(0);
    // One row: every header control is centred on the same line, and the header is as tall as
    // it is with one row of 44 px targets, not two.
    const centres = quick.items.map((i) => (i.top + i.bottom) / 2);
    expect(Math.max(...centres) - Math.min(...centres), JSON.stringify(quick.items)).toBeLessThanOrEqual(2);
    expect(quick.links.map((l) => l.text)).toEqual(["Home", "Books", "Tools", "Settings"]);
    expect(Math.max(...quick.links.map((l) => l.top)) - Math.min(...quick.links.map((l) => l.top))).toBeLessThanOrEqual(1);
    expect(quick.headerHeight).toBeLessThan(80);
    // The controls do not overlap each other.
    for (let i = 1; i < quick.items.length; i++) expect(quick.items[i].left).toBeGreaterThanOrEqual(quick.items[i - 1].right - 1);

    // The header sits in the same place on every page: the brand at the page column's left
    // edge, and the last control at the same right edge as on Home.
    const brandLeft = quick.items[0].left;
    const lastRight = quick.items[quick.items.length - 1].right;
    expect(Math.abs(quick.h1Left - brandLeft), "the heading and the brand share a left edge").toBeLessThanOrEqual(1);
    await page.goto("#/");
    await expect(page.locator("section[aria-labelledby=by-kind] a.cat").first()).toBeVisible();
    const home = await measure();
    expect(Math.abs(home.items[0].left - brandLeft)).toBeLessThanOrEqual(1);
    expect(Math.abs(home.items[home.items.length - 1].right - lastRight)).toBeLessThanOrEqual(1);
    expect(home.h1Left, "Home's heading starts at the brand's edge").toBeCloseTo(brandLeft, 0);
    const categories = await page.locator("section[aria-labelledby=by-kind] ul.cats").evaluate((el) => el.getBoundingClientRect().right);
    expect(Math.abs(categories - lastRight), "the last header control ends at the category grid's right edge").toBeLessThanOrEqual(1);
  }
}

test("At 768 px the header stays on one row with the column alignment of #409", async ({ page }) => {
  await expectHeaderFits(page, 768);
});

test("At 1024 px the header stays on one row with the column alignment of #409", async ({ page }) => {
  await expectHeaderFits(page, 1024);
});

test("At 1280 px the header stays on one row with the column alignment of #409", async ({ page }) => {
  await expectHeaderFits(page, 1280);
});

const referenceRow = (page: Page) => quickAllOptions(page).filter({ hasText: "Tools" });

test("An empty unscoped Quick search leads with the Tools row, which typing and a scope hide", async ({ page }) => {
  await page.goto("#/");
  await expect(page.locator("#home-title")).toBeVisible();
  const layer = await openQuickSearch(page);

  // Empty and unscoped: the first option, with the muted line, in the existing row form.
  const first = quickAllOptions(page).first();
  await expect(first).toHaveText("ToolsAttack routine · Dice · Spellcasting · Fractional bonuses · Quick reference");
  await expect(first.locator(".quick-search-name")).toHaveText("Tools");
  await expect(first.locator(".quick-search-meta"))
    .toHaveText("Attack routine · Dice · Spellcasting · Fractional bonuses · Quick reference");
  await expect(referenceRow(page)).toHaveCount(1);
  // Nothing else is highlighted until a key moves the highlight.
  await expect(quickAllOptions(page).locator("xpath=self::*[@aria-selected='true']")).toHaveCount(0);

  // Typed text hides it, and clearing the text brings it back.
  await quickField(page).fill("fire");
  await expect(layer.getByRole("option", { name: /^See all results for/ })).toBeVisible();
  await expect(referenceRow(page)).toHaveCount(0);
  await quickField(page).fill("");
  await expect(referenceRow(page)).toHaveCount(1);
  await expect(quickAllOptions(page).first()).toContainText("Tools");
  // Whitespace is not text.
  await quickField(page).fill("   ");
  await expect(quickAllOptions(page).first()).toContainText("Tools");
  await closeQuickSearch(page);

  // A scope hides it too, and removing the scope brings it back.
  await page.goto("#/browse/kind/feat");
  await expect(page.getByRole("heading", { level: 1, name: "Feats" })).toBeVisible();
  await openQuickSearch(page);
  const pill = page.getByRole("button", { name: "Remove scope: Feats", exact: true });
  await expect(pill).toBeVisible();
  await expect(referenceRow(page)).toHaveCount(0);
  await pill.click();
  await expect(pill).toHaveCount(0);
  await expect(quickAllOptions(page).first()).toContainText("Tools");
});

test("Down then Enter on the Tools row opens the page, and Back returns to where the reader was", async ({ page }) => {
  await page.goto("#/books");
  await expect(page.getByRole("heading", { level: 1, name: "Books", exact: true })).toBeVisible();
  const before = page.url();
  await openQuickSearch(page, { keyboard: true });
  await expect(referenceRow(page)).toHaveCount(1);

  // The first Down highlights it, the field keeps focus, and Enter opens the page.
  await page.keyboard.press("ArrowDown");
  const row = quickAllOptions(page).first();
  await expect(row).toHaveAttribute("aria-selected", "true");
  await expect(quickField(page)).toHaveAttribute("aria-activedescendant", (await row.getAttribute("id"))!);
  await expect(quickField(page)).toBeFocused();
  // Up leaves the row and Down comes back to it.
  await page.keyboard.press("ArrowUp");
  await expect(row).toHaveAttribute("aria-selected", "false");
  await page.keyboard.press("ArrowDown");
  await expect(row).toHaveAttribute("aria-selected", "true");
  await page.keyboard.press("Enter");

  await expect(page).toHaveURL(/#\/quick$/);
  await expect(quickSearch(page)).toBeHidden();
  await expect(page.getByRole("heading", { name: "Tools", level: 1 })).toBeVisible();

  // The layer's history entry became the page, so one Back returns to the page before it.
  await page.goBack();
  await expect(page).toHaveURL(before);
  await expect(page.getByRole("heading", { level: 1, name: "Books", exact: true })).toBeVisible();
});

test("Tapping the Tools row opens the page", async ({ page }) => {
  await page.goto("#/");
  await expect(page.locator("#home-title")).toBeVisible();
  await openQuickSearch(page);
  await referenceRow(page).click();
  await expect(page).toHaveURL(/#\/quick$/);
  await expect(quickSearch(page)).toBeHidden();
  await expect(page.getByRole("heading", { name: "Tools", level: 1 })).toBeVisible();
});

const escapeRegExp = (text: string) => text.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
const fractionalRow = (page: Page, index: number) => page.locator(".fractional-row").nth(index - 1);
const fractionalTotal = (page: Page, name: string) => page.getByRole("region", { name: "Combined base bonuses" })
  .locator(".fractional-values > div").filter({ has: page.locator("dt", { hasText: name }) });

async function chooseClass(page: Page, index: number, title: string, waitForTable = true) {
  const row = fractionalRow(page, index);
  const picker = row.locator(".fractional-picker > .fractional-picker-actions > button");
  await picker.click();
  const search = row.getByRole("searchbox", { name: "Find a class" });
  await expect(search).toBeFocused();
  await search.fill(title);
  await row.locator(".worksheet-choice-list button")
    .filter({ has: page.locator(".quick-search-name", { hasText: new RegExp(`^${escapeRegExp(title)}$`) }) })
    .first()
    .click();
  await expect(picker).toHaveText("Change class");
  await expect(row.getByRole("heading", { name: title })).toBeVisible();
  if (waitForTable) await expect(row.locator(".fractional-status")).not.toHaveText("Reading the class table…");
}

function classShard(id: string) {
  const entry = corpus.catalog.entries.find((entry) => entry.id === id);
  if (!entry) throw new Error(`Missing class fixture: ${id}`);
  return findLibraryFile(distManifest(), entry.shard).path;
}

interface ClassRead {
  path: string;
  finish: (missing: boolean) => Promise<void>;
}

type ClassReadWindow = Window & { classReads: ClassRead[] };

test("Fractional bonuses preserves manual edits and ignores stale and removed class reads", async ({ page }) => {
  const wizard = classShard("ref/class/wizard");
  const knight = classShard("ref/pclass/eldritch-knight");
  await page.goto("#/quick/fractional-bonuses");
  const delayClassReads = (shards: string[]) => {
    const reads: ClassRead[] = [];
    (window as ClassReadWindow).classReads = reads;
    const match = Cache.prototype.match;
    Cache.prototype.match = function (request, options) {
      const path = typeof request === "string" ? request : request.url;
      if (!shards.some((shard) => path.endsWith(`/content/${shard}`) || path === `content/${shard}`)) {
        return match.call(this, request, options);
      }
      return new Promise((resolve) => {
        const finish = async (missing: boolean) => resolve(missing ? undefined : await match.call(this, request, options));
        reads.push({ path, finish });
      });
    };
  };
  await page.evaluate(delayClassReads, [wizard, knight]);
  async function waitForRead(index: number, shard: string) {
    await expect.poll(() => page.evaluate((index) => (window as ClassReadWindow).classReads[index]?.path ?? "", index))
      .toMatch(new RegExp(`${escapeRegExp(shard)}$`));
  }
  async function finishRead(index: number, missing: boolean) {
    await page.evaluate(async ({ index, missing }) => {
      await (window as ClassReadWindow).classReads[index].finish(missing);
      // Allow the released promise and any resulting render to settle before testing stale reads.
      await new Promise<void>((resolve) => requestAnimationFrame(() => requestAnimationFrame(() => resolve())));
    }, { index, missing });
  }
  const row = fractionalRow(page, 1);
  const status = row.locator(".fractional-status");
  await chooseClass(page, 1, "Wizard", false);
  await waitForRead(0, wizard);
  await chooseClass(page, 1, "Eldritch Knight", false);
  await waitForRead(1, knight);
  await chooseClass(page, 1, "Wizard", false);
  await waitForRead(2, wizard);
  await finishRead(1, true);
  await expect(status).toHaveText("Reading the class table…");

  await row.getByRole("spinbutton", { name: "Levels" }).fill("3");
  await row.getByRole("radio", { name: "Three-quarter", exact: true }).check();
  await row.getByRole("group", { name: "Will", exact: true }).getByRole("radio", { name: "Poor" }).check();
  await finishRead(2, false);
  const bab = fractionalTotal(page, "BAB").locator("dd");
  await expect(bab).toHaveText(["+2", "Exact 2 1/4"]);
  await expect(fractionalTotal(page, "Will").locator("dd")).toHaveText(["+1", "Exact 1"]);
  await finishRead(0, true);
  await expect(status).toBeEmpty();
  await expect(bab).toHaveText(["+2", "Exact 2 1/4"]);

  await page.getByRole("button", { name: "Add class" }).click();
  const second = fractionalRow(page, 2);
  await chooseClass(page, 2, "Eldritch Knight", false);
  await waitForRead(3, knight);
  const attack = second.getByRole("radio", { name: "Full", exact: true });
  await attack.check();
  await finishRead(3, true);
  await expect(second.getByRole("status")).toContainText("Couldn’t read the class table.");
  await expect(attack).toBeChecked();

  await chooseClass(page, 2, "Eldritch Knight", false);
  await waitForRead(4, knight);
  await expect(second.getByRole("status")).toHaveText("Reading the class table…");
  await second.getByRole("button", { name: "Remove Eldritch Knight" }).click();
  await page.getByRole("button", { name: "Add class" }).click();
  await finishRead(4, false);
  await expect(second.getByRole("heading", { name: "Class 2", exact: true })).toBeVisible();
  await expect(second.locator("input[type=radio]:checked")).toHaveCount(0);
  await expect(second.locator(".fractional-status")).toBeEmpty();

  // Start with an uncached class and the worksheet's original row key.
  await page.reload();
  await page.evaluate(delayClassReads, [knight]);
  await chooseClass(page, 1, "Eldritch Knight", false);
  await waitForRead(0, knight);
  await page.getByRole("button", { name: "Reset", exact: true }).click();
  await expect(page.locator(".fractional-row")).toHaveCount(1);
  await chooseClass(page, 1, "Eldritch Knight", false);
  await waitForRead(1, knight);
  await finishRead(0, true);
  await expect(status).toHaveText("Reading the class table…");
  await finishRead(1, false);
  await expect(status).toBeEmpty();
  await expect(bab).toHaveText(["+1", "Exact 1"]);
});

test("Fractional bonuses keeps two known saves when one progression is unknown", async ({ page }) => {
  const id = "ref/class/wizard";
  const shard = classShard(id);
  const variant = buildLibraryWithEntryPatch("ambiguous-save", [id], (entry) => {
    const table = entry.body.find((block: any) => block.t === "table" &&
      block.head?.[0]?.cells.some((cell: any) => inlineText(cell.content) === "Base Attack Bonus"));
    expect(table, "Wizard progression table").toBeDefined();
    const reflex = table.head[0].cells.findIndex((cell: any) => inlineText(cell.content) === "Ref Save");
    expect(reflex, "Wizard Reflex column").toBeGreaterThanOrEqual(0);
    table.body[0].cells[reflex].content = [{ t: "text", v: "+9" }];
  });
  try {
    const version = corpus.version;
    const manifest = fs.readFileSync(path.join(variant.dir, "content/manifest.json"), "utf8");
    const bytes = fs.readFileSync(path.join(variant.dir, "content", shard)).toString("base64");
    // Replace the class fixture and its manifest together in this test's offline profile.
    await page.evaluate(async ({ shard, version, manifest, bytes }) => {
      const cache = await caches.open(`cast-iron-content-${version}`);
      await cache.put(`content/${shard}`, new Response(Uint8Array.from(atob(bytes), (byte) => byte.charCodeAt(0))));
      await cache.put(`content/${version}/manifest.json`, new Response(manifest));
    }, { shard, version, manifest, bytes });
    await page.reload();
    await page.goto("#/quick/fractional-bonuses");
    await chooseClass(page, 1, "Wizard");
    const row = fractionalRow(page, 1);
    const save = (name: string) => row.getByRole("group", { name, exact: true });
    await expect(row.getByRole("status")).toHaveText("Choose the remaining progressions from the class rules.");
    await expect(save("Fortitude").getByRole("radio", { name: "Poor" })).toBeChecked();
    await expect(save("Will").getByRole("radio", { name: "Good" })).toBeChecked();
    await expect(save("Reflex").locator("input:checked")).toHaveCount(0);
    await save("Reflex").getByRole("radio", { name: "Poor" }).check();
    await expect(fractionalTotal(page, "Will").locator("dd")).toHaveText(["+2", "Exact 2 1/2 · Includes +2 once"]);
  } finally {
    variant.cleanup();
  }
});

test("Fractional bonuses combines class defaults exactly, with edits and rule navigation offline", async ({ page }, info) => {
  await page.goto("#/quick");
  await page.getByRole("link", { name: "Fractional bonuses", exact: true }).click();
  await expect(page.getByRole("heading", { name: "Fractional bonuses", level: 1 })).toBeVisible();
  await expect(page.getByRole("navigation", { name: "Primary" }).getByRole("link", { name: "Tools" }))
    .toHaveAttribute("aria-current", "page");

  await expect(page.getByRole("region", { name: "Class 1", exact: true })).toBeVisible();
  await expect(fractionalRow(page, 1).getByRole("button", { name: "Remove Class 1", exact: true })).toBeVisible();
  await chooseClass(page, 1, "Wizard");
  await expect(page.getByRole("region", { name: "Wizard", exact: true })).toBeVisible();
  await expect(fractionalRow(page, 1).getByRole("button", { name: "Remove Wizard", exact: true })).toBeVisible();
  const wizardLink = fractionalRow(page, 1).getByRole("link", { name: "Open Wizard rules", exact: true });
  await expect(wizardLink).toHaveAttribute("href", "#/entry/ref/class/wizard");
  await expect(page.locator(".fractional-total-level")).toHaveText("Total level: 1");
  await expect(fractionalTotal(page, "Will").locator("dd")).toHaveText(["+2", "Exact 2 1/2 · Includes +2 once"]);

  await page.getByRole("button", { name: "Add class" }).click();
  await expect(page.getByRole("region", { name: "Class 2", exact: true })).toBeVisible();
  await expect(fractionalRow(page, 2).getByRole("button", { name: "Choose a class", exact: true })).toBeFocused();
  await chooseClass(page, 2, "Rogue");
  await expect(page.locator(".fractional-total-level")).toHaveText("Total level: 2");
  const bab = fractionalTotal(page, "BAB").locator("dd");
  await expect(bab).toHaveText(["+1", "Exact 1 1/4"]);
  await expect(fractionalTotal(page, "Fortitude").locator("dd")).toHaveText(["+0", "Exact 2/3"]);
  await expect(fractionalTotal(page, "Reflex").locator("dd")).toHaveText(["+2", "Exact 2 5/6 · Includes +2 once"]);
  const totals = page.getByRole("region", { name: "Combined base bonuses", exact: true });
  await expect(totals.getByRole("status")).toHaveText("Level 2. Base attack +1, Fortitude +0, Reflex +2, Will +2.");
  await expect(totals.locator("[aria-live]")).toHaveCount(0);

  await wizardLink.click();
  await expect(page.getByRole("heading", { name: "Wizard", level: 1 })).toBeVisible();
  await page.goBack();
  await expect(page.locator(".fractional-total-level")).toHaveText("Total level: 2");
  await expect(bab).toHaveText(["+1", "Exact 1 1/4"]);

  const rule = page.getByRole("link", { name: "Read the rule" });
  await rule.click();
  await expect(page.getByRole("heading", { name: "Fractional Base Bonuses", level: 1 })).toBeVisible();
  await page.goBack();
  await expect(bab).toHaveText(["+1", "Exact 1 1/4"]);

  await fractionalRow(page, 2).getByRole("button", { name: "Remove Rogue", exact: true }).click();
  await expect(fractionalRow(page, 1).getByRole("button", { name: "Change class", exact: true })).toBeFocused();
  await expect(page.locator(".fractional-total-level")).toHaveText("Total level: 1");
  await expect(bab).toHaveText(["+0", "Exact 1/2"]);
  await chooseClass(page, 1, "Barbarian");
  await page.getByRole("button", { name: "Add class" }).click();
  // Position-based fallback numbering reuses "Class 2" even though the internal key incremented.
  await expect(page.getByRole("region", { name: "Class 2", exact: true })).toBeVisible();
  await expect(fractionalRow(page, 2).getByRole("button", { name: "Choose a class", exact: true })).toBeFocused();
  await chooseClass(page, 2, "Fighter");
  const fortitude = fractionalTotal(page, "Fortitude").locator("dd");
  await expect(fortitude).toHaveText(["+3", "Exact 3 · Includes +2 once"]);

  await chooseClass(page, 1, "Cleric");
  await fractionalRow(page, 1).getByRole("spinbutton", { name: "Levels" }).fill("5");
  await fractionalRow(page, 2).getByRole("spinbutton", { name: "Levels" }).fill("2");
  await expect(page.locator(".fractional-total-level")).toHaveText("Total level: 7");
  await expect(fortitude.first()).toHaveText("+5");
  await expect(fractionalTotal(page, "Reflex").locator("dd").first()).toHaveText("+2");
  await expect(fractionalTotal(page, "Will").locator("dd").first()).toHaveText("+5");

  if (info.project.name !== "webkit") {
    await page.evaluate(() => window.scrollTo(0, 0));
    await page.screenshot({ path: info.outputPath("fractional-bonuses.png") });
  }
  if (info.project.name === "mobile-chromium") {
    await page.setViewportSize({ width: 320, height: 844 });
    await page.evaluate(() => { document.documentElement.style.fontSize = "200%"; });
  }
  expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(page.viewportSize()!.width);

  if (info.project.name !== "mobile-chromium") {
    await fractionalRow(page, 1).getByRole("button", { name: "Remove Cleric", exact: true }).click();
    await expect(fractionalRow(page, 1).getByRole("button", { name: "Change class", exact: true })).toBeFocused();
    await fractionalRow(page, 1).getByRole("button", { name: "Remove Fighter", exact: true }).click();
    await expect(page.getByRole("button", { name: "Add class", exact: true })).toBeFocused();
  }
});

test("Fractional bonuses handles a prestige class and manual progressions without assuming a missing rate", async ({ page }) => {
  await page.goto("#/quick/fractional-bonuses");
  const row = fractionalRow(page, 1);
  const fortitude = fractionalTotal(page, "Fortitude").locator("dd");
  await expect(fortitude.first()).toHaveText("—");

  await chooseClass(page, 1, "Eldritch Knight");
  await expect(row.getByRole("radio", { name: "Full", exact: true })).toBeChecked();
  const fortitudeRate = row.getByRole("group", { name: "Fortitude", exact: true });
  await expect(fortitudeRate.getByRole("radio", { name: "Good" })).toBeChecked();
  await expect(fortitude).toHaveText(["+2", "Exact 2 1/2 · Includes +2 once"]);
  await fortitudeRate.getByRole("radio", { name: "Poor" }).check();
  await expect(fortitude).toHaveText(["+0", "Exact 1/3"]);

  const levels = row.getByRole("spinbutton", { name: "Levels" });
  const hint = row.getByText("Enter a whole number of levels (1 or more).", { exact: true });
  await levels.fill("");
  await expect(levels).toHaveValue("");
  await expect(levels).toHaveAttribute("aria-invalid", "false");
  await expect(hint).toBeHidden();
  await expect(fortitude.first()).toHaveText("—");
  await levels.press("Tab");
  await expect(hint).toBeVisible();
  await expect(levels).toHaveAttribute("aria-invalid", "true");

  await levels.fill("0");
  await expect(levels).toHaveAttribute("aria-invalid", "true");
  await expect(levels).toHaveAccessibleDescription("Enter a whole number of levels (1 or more).");
  await expect(row.getByRole("alert")).toHaveCount(0);
  await levels.fill("65536");
  await expect(levels).toHaveAccessibleDescription("That’s too many levels. Enter a smaller number.");
  await expect(fortitude.first()).toHaveText("—");
  await levels.fill("3");
  await expect(levels).toHaveAttribute("aria-invalid", "false");
  await expect(levels).not.toHaveAttribute("aria-describedby");
  await expect(fortitude).toHaveText(["+1", "Exact 1"]);
});

test("Fractional bonuses keeps custom labels until Reset or reload and restores focus after the last removal", async ({ page }) => {
  await page.goto("#/quick/fractional-bonuses");
  await expect(page.getByText("This worksheet clears on reload.")).toBeVisible();
  const row = fractionalRow(page, 1);
  const label = row.getByRole("textbox", { name: "Label (optional)" });
  const levels = row.getByRole("spinbutton", { name: "Levels" });
  const choose = row.getByRole("button", { name: "Choose a class", exact: true });
  const add = page.getByRole("button", { name: "Add class", exact: true });
  await label.fill("  Racial HD  ");
  await expect(row.getByRole("heading", { name: "Racial HD", exact: true })).toBeVisible();
  await levels.fill("4");
  await row.getByRole("radio", { name: "Half", exact: true }).check();
  for (const save of ["Fortitude", "Reflex", "Will"]) {
    await row.getByRole("group", { name: save, exact: true }).getByRole("radio", { name: "Poor" }).check();
  }
  const bab = fractionalTotal(page, "BAB").locator("dd");
  await expect(bab).toHaveText(["+2", "Exact 2"]);

  await page.getByRole("link", { name: "Read the rule", exact: true }).click();
  await expect(page.getByRole("heading", { name: "Fractional Base Bonuses", level: 1 })).toBeVisible();
  await page.goBack();
  await expect(label).toHaveValue("  Racial HD  ");
  await expect(bab).toHaveText(["+2", "Exact 2"]);

  await row.getByRole("button", { name: "Remove Racial HD", exact: true }).click();
  await expect(row).toHaveCount(0);
  await expect(add).toBeFocused();
  await expect(page.locator(".fractional-total p.subtle").filter({ hasText: "No classes yet. Add a class to get started." })).toBeVisible();
  await expect(bab.first()).toHaveText("—");

  await add.click();
  await expect(choose).toBeFocused();
  await chooseClass(page, 1, "Fighter");
  await label.fill("Homebrew fighter");
  await expect(row.getByRole("heading", { name: "Homebrew fighter", exact: true })).toBeVisible();
  await expect(row.getByRole("link", { name: "Open Fighter rules", exact: true })).toBeVisible();
  await label.fill("");
  await expect(row.getByRole("heading", { name: "Fighter", exact: true })).toBeVisible();
  await label.fill("Homebrew fighter");
  await levels.fill("5");
  await add.click();
  await page.getByRole("button", { name: "Reset", exact: true }).click();
  await expect(page.locator(".fractional-row")).toHaveCount(1);
  await expect(row.getByRole("heading", { name: "Class 1", exact: true })).toBeVisible();
  await expect(choose).toBeFocused();
  await expect(label).toHaveValue("");
  await expect(levels).toHaveValue("1");
  await expect(row.locator("input[type=radio]:checked")).toHaveCount(0);
  await expect(bab.first()).toHaveText("—");

  await label.fill("Session only");
  await add.click();
  await page.reload();
  await expect(page.locator(".fractional-row")).toHaveCount(1);
  await expect(label).toHaveValue("");
  await expect(levels).toHaveValue("1");
});

// #982: an unfinished class took the totals away, and one press deleted filled classes for good.
test("Fractional bonuses counts complete classes, names the others and offers Undo", async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 });
  await page.goto("#/quick/fractional-bonuses");
  const add = page.getByRole("button", { name: "Add class", exact: true });
  const reset = page.getByRole("button", { name: "Reset", exact: true });
  const undo = page.getByRole("button", { name: "Undo", exact: true });
  const level = page.locator(".fractional-total-level");
  const missing = page.locator(".fractional-total .fractional-status");
  const bab = fractionalTotal(page, "BAB").locator("dd");
  const line = page.locator(".fractional-result > p");

  await chooseClass(page, 1, "Rogue");
  await fractionalRow(page, 1).getByRole("spinbutton", { name: "Levels" }).fill("3");
  await expect(bab).toHaveText(["+2", "Exact 2 1/4"]);
  await expect(missing).toBeEmpty();

  // Add class stands after the last card. The new card is named, and the totals stay.
  const last = (await fractionalRow(page, 1).boundingBox())!;
  expect((await add.boundingBox())!.y).toBeGreaterThanOrEqual(last.y + last.height);
  await add.click();
  await expect(level).toHaveText("Total level: 3");
  await expect(bab).toHaveText(["+2", "Exact 2 1/4"]);
  await expect(missing).toHaveText("Not counted yet: Class 2. Enter its levels and progressions.");
  await expect(page.getByRole("region", { name: "Combined base bonuses" }).getByRole("status"))
    .toContainText("1 class is not counted.");

  // Down among the cards the totals are one line, clear of the masthead. At the top the section hides it.
  await add.scrollIntoViewIfNeeded();
  await expect(line).toHaveText("BAB +2 · Fortitude +1 · Reflex +3 · Will +1 · 1 not counted");
  const onTop = () => line.evaluate((el) => {
    const box = el.getBoundingClientRect();
    return el.contains(document.elementFromPoint(box.x + box.width / 2, box.y + box.height / 2));
  });
  expect(await onTop()).toBe(true);
  await page.evaluate(() => window.scrollTo(0, 0));
  await expect.poll(onTop).toBe(false);

  // A choice that differs from the class table says so, until it is put back.
  const attack = fractionalRow(page, 1).getByRole("group", { name: "Base attack", exact: true });
  await attack.getByRole("radio", { name: "Full", exact: true }).check();
  await expect(attack.getByText("Changed. The class table says Three-quarter.", { exact: true })).toBeVisible();
  await expect(bab.first()).toHaveText("+3");

  // Undo after Reset and after Remove class brings back the classes and the changes to them.
  await reset.click();
  await expect(page.locator(".fractional-row")).toHaveCount(1);
  await expect(bab.first()).toHaveText("—");
  await expect(undo).toBeInViewport({ ratio: 1 });
  await undo.click();
  await expect(page.locator(".fractional-row")).toHaveCount(2);
  await expect(bab.first()).toHaveText("+3");
  await expect(undo).toBeHidden();
  await expect(fractionalRow(page, 1).getByRole("button", { name: "Change class", exact: true })).toBeFocused();
  await fractionalRow(page, 1).getByRole("button", { name: "Remove Rogue", exact: true }).click();
  await expect(page.locator(".fractional-row")).toHaveCount(1);
  await undo.click();
  await expect(fractionalRow(page, 1).getByRole("heading", { name: "Rogue", exact: true })).toBeVisible();
  await expect(bab.first()).toHaveText("+3");

  // Nothing is lost with an empty class, so nothing is offered.
  await fractionalRow(page, 2).getByRole("button", { name: "Remove Class 2", exact: true }).click();
  await expect(undo).toBeHidden();
});

// #968: typing 3 into the field that held 1 gave 13.
test("Fractional bonuses replaces the levels when the reader taps the field and types", async ({ page }, info) => {
  await page.goto("#/quick/fractional-bonuses");
  await chooseClass(page, 1, "Rogue");
  const levels = fractionalRow(page, 1).getByRole("spinbutton", { name: "Levels" });
  if (info.project.name === "mobile-chromium") await levels.tap();
  else await levels.click();
  await page.keyboard.type("3");
  await expect(levels).toHaveValue("3");
  await expect(fractionalTotal(page, "BAB").locator("dd").first()).toHaveText("+2");
});

test("Fractional bonuses filters inactive books, shows Kind · Book, and handles Escape and query clearing", async ({ page }) => {
  await page.goto("#/quick/fractional-bonuses");

  const row = fractionalRow(page, 1);
  const choose = row.getByRole("button", { name: "Choose a class", exact: true });
  await choose.click();
  const search = row.getByRole("searchbox", { name: "Find a class" });
  await expect(search).toBeFocused();
  await expect(search).toHaveAttribute("autocomplete", "off");
  const matchCount = row.locator(".fractional-picker-panel").getByRole("status");
  await expect(matchCount).toHaveText(/^[\d,]+ matching classes$/);

  await search.fill("Wizard");
  const wizardChoice = row.locator(".worksheet-choice-list button")
    .filter({ has: page.locator(".quick-search-name", { hasText: /^Wizard$/ }) })
    .first();
  await expect(wizardChoice.locator(".quick-search-meta")).toHaveText("Class · Core Rulebook");
  const wizardButton = await wizardChoice.elementHandle();
  await search.fill("Wizar");
  await expect(wizardChoice).toBeVisible();
  expect(await wizardButton.evaluate((button) => button.isConnected)).toBe(true);

  await search.fill("Eldritch Knight");
  const ekChoice = row.locator(".worksheet-choice-list button")
    .filter({ has: page.locator(".quick-search-name", { hasText: /^Eldritch Knight$/ }) })
    .first();
  await expect(ekChoice.locator(".quick-search-meta")).toHaveText("Prestige class · Core Rulebook");
  await expect(matchCount).toHaveText("1 matching class");

  await search.fill("Arclord of Nex");
  await expect(row.locator(".worksheet-choice-list button")
    .filter({ has: page.locator(".quick-search-name", { hasText: /^Arclord of Nex$/ }) })).toHaveCount(1);

  await page.keyboard.press("Escape");
  await expect(search).toHaveCount(0);
  await expect(choose).toBeFocused();
  await choose.click();
  await expect(search).toBeFocused();
  await expect(search).toHaveValue("");

  await page.goto("#/books/manage");
  await page.getByRole("button", { name: "Paizo Rulebooks", exact: true }).click();
  await expect(page.locator(".undo-line.has-status")).toContainText("Paizo Rulebooks");

  await page.goto("#/quick/fractional-bonuses");
  const filteredRow = fractionalRow(page, 1);
  await filteredRow.getByRole("button", { name: "Choose a class", exact: true }).click();
  const filteredSearch = filteredRow.getByRole("searchbox", { name: "Find a class" });
  await expect(filteredSearch).toBeFocused();
  await filteredSearch.fill("Arclord of Nex");
  await expect(filteredRow.locator(".fractional-picker-panel").getByRole("status")).toHaveText("No matching classes.");
  await expect(filteredRow.locator(".worksheet-choice-list button")).toHaveCount(0);
  await filteredSearch.fill("Wizard");
  await expect(filteredRow.locator(".worksheet-choice-list button")
    .filter({ has: page.locator(".quick-search-name", { hasText: /^Wizard$/ }) })
    .first()
    .locator(".quick-search-meta")).toHaveText("Class · Core Rulebook");
});
