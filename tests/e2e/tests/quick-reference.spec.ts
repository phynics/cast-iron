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
  await form.getByRole("radio", { name: "My own", exact: true }).check();
  await form.getByLabel("Name", { exact: true }).fill(weapon);
  await form.getByLabel("Damage", { exact: true }).fill("1d8");
  await form.getByRole("button", { name: /^Kind/ }).click();
  await form.getByRole("radio", { name: "One-handed melee", exact: true }).check();
  await form.getByRole("button", { name: "Back", exact: true }).click();
  await form.getByRole("button", { name: "Save", exact: true }).click();
  await expect(form).toBeHidden();

  await page.goto("#/quick/spellcasting");
  await setUpCleric(page);
  await page.goto(fractional);
  await addClass(page, "Fighter", 6);
  await expectTotals(page, ["+6", "+5", "+2", "+2"]);
  await page.goto("#/quick");
  const row = (label: string) => page.locator("main a.tool-row").filter({ hasText: label });
  const value = (label: string) => row(label).locator(".tool-row-value");
  const check = async () => {
    await expect(value("Attack routine")).toHaveText(weapon);
    await expect(value("Spellcasting")).toHaveText("Cleric");
    await expect(value("Dice")).toBeEmpty();
    await expect(value("Fractional bonuses")).toHaveText("BAB +6");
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
const fractional = "#/quick/fractional-bonuses";
/** The sheet on top. */
const toolSheet = (page: Page) => page.locator(".tool-sheet:not([hidden])");
const pressButton = (area: Page | Locator, name: string) => area.getByRole("button", { name, exact: true }).click();
/** The button of a class, which opens how it advances. Its note goes on after the name. */
const classButton = (page: Page, name: string) =>
  page.locator(".fractional-name").filter({ has: page.getByText(name, { exact: true }) });
const level = (page: Page, name: string) => page.getByRole("spinbutton", { name: `${name} level`, exact: true });
const choice = (area: Page | Locator, group: string, name: string) =>
  area.getByRole("group", { name: group, exact: true }).getByRole("radio", { name, exact: true });

/** The four totals, which stand in a table where the sum of each class has room. */
async function expectTotals(page: Page, totals: string[]) {
  await expect.poll(async () => {
    const numbers = page.locator(".fractional-result > dl dd");
    return (await numbers.first().isVisible() ? numbers : page.locator(".fractional-result .fractional-total td"))
      .allTextContents();
  }).toEqual(totals);
}

async function findClass(page: Page, title: string) {
  await pressButton(page, "Add a class");
  const find = toolSheet(page).getByRole("searchbox", { name: "Find a class" });
  await expect(find).toBeFocused();
  await find.fill(title);
  return toolSheet(page).locator("button.tool-row")
    .filter({ hasText: new RegExp(`^${escapeRegExp(title)}(Class|Prestige class) · `) }).first();
}

async function addClass(page: Page, title: string, levels = 1) {
  await (await findClass(page, title)).click();
  await expect(page.getByRole("dialog")).toBeHidden();
  await expect(classButton(page, title)).toBeVisible();
  if (levels > 1) await level(page, title).fill(String(levels));
}

/** Opens how a class advances: a sheet on a phone, rows below the class on a wide screen. */
async function openClass(page: Page, name: string) {
  await classButton(page, name).click();
  const form = page.locator(".fractional-form");
  await expect(form).toBeVisible();
  return form;
}

async function closeClass(page: Page, name: string) {
  if (await page.getByRole("dialog").isVisible()) await pressButton(toolSheet(page), "Done");
  else await classButton(page, name).click();
  await expect(page.locator(".fractional-form")).toHaveCount(0);
}

/** The saved classes. With a value it is stored first. */
const classRecord = (page: Page, value?: string) => page.evaluate((next) => new Promise<string | null>((resolve, reject) => {
  const open = indexedDB.open("cast-iron");
  open.onerror = () => reject(open.error);
  open.onsuccess = () => {
    const tx = open.result.transaction("meta", "readwrite");
    const store = tx.objectStore("meta");
    if (next !== undefined) store.put(next, "fractional_bonuses");
    const get = store.get("fractional_bonuses");
    tx.oncomplete = () => { open.result.close(); resolve(get.result ?? null); };
  };
}), value);

function classShard(id: string) {
  const entry = corpus.catalog.entries.find((entry) => entry.id === id);
  if (!entry) throw new Error(`Missing class fixture: ${id}`);
  return findLibraryFile(distManifest(), entry.shard).path;
}

test("Fractional bonuses adds the fractions of the classes, saves them and shows the sum", async ({ page }) => {
  const problems: string[] = [];
  page.on("pageerror", (error) => problems.push(error.message));
  await page.goto(fractional);
  await expect(page.getByRole("heading", { name: "Fractional bonuses", level: 1 })).toBeVisible();
  await expectTotals(page, ["—", "—", "—", "—"]);
  await expect(page.getByRole("button", { name: "Reset", exact: true })).toBeHidden();
  await expect(page.getByRole("button", { name: /^Sum of each class/ })).toBeHidden();

  await addClass(page, "Wizard", 5);
  // The next class is one press away.
  await addClass(page, "Rogue", 3);
  await addClass(page, "Eldritch Knight", 2);
  await expectTotals(page, ["+6", "+5", "+5", "+6"]);
  await expect(page.locator(".tool-rows-head").getByText("Level 10", { exact: true })).toBeVisible();
  await expect(page.locator("#fractional-announcement"))
    .toHaveText("Level 10. Base attack +6, Fortitude +5, Reflex +5, Will +6.");

  // Beside the classes the sum needs no tap.
  const row = page.getByRole("button", { name: /^Sum of each class/ });
  const inSheet = await row.isVisible();
  if (inSheet) await row.click();
  const table = (inSheet ? toolSheet(page) : page.locator(".fractional-result")).getByRole("table");
  const line = (name: string) => table.getByRole("row").filter({ has: page.getByRole("rowheader", { name, exact: true }) }).locator("td");
  await expect(line("Wizard 5")).toHaveText(["2 1/2", "1 2/3", "1 2/3", "2 1/2"]);
  await expect(line("Rogue 3")).toHaveText(["2 1/4", "1", "1 1/2", "1"]);
  await expect(line("Eldritch Knight 2")).toHaveText(["2", "1", "2/3", "2/3"]);
  await expect(line("Good save, once")).toHaveText(["", "2", "2", "2"]);
  await expect(line("Sum")).toHaveText(["6 3/4", "5 2/3", "5 5/6", "6 1/6"]);
  if (inSheet) {
    await pressButton(toolSheet(page), "Done");
    await expect(row).toBeFocused();
  }

  // One tap says what the next level gives.
  await pressButton(page, "Eldritch Knight level: one more");
  await expectTotals(page, ["+7", "+6", "+6", "+6"]);
  await pressButton(page, "Eldritch Knight level: one less");
  await expectTotals(page, ["+6", "+5", "+5", "+6"]);

  await expect.poll(async () => JSON.parse((await classRecord(page))!).classes.map((one: any) => one.levels)).toEqual([5, 3, 2]);
  await page.reload();
  await expectTotals(page, ["+6", "+5", "+5", "+6"]);
  await page.getByRole("link", { name: /^Rule: fractional base bonuses/ }).click();
  await expect(page.getByRole("heading", { name: "Fractional Base Bonuses", level: 1 })).toBeVisible();
  await page.goBack();
  await expectTotals(page, ["+6", "+5", "+5", "+6"]);
  expect(problems).toEqual([]);
});

test("Fractional bonuses keeps the totals in view and fits small and large text", async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 500 });
  await page.goto(fractional);
  for (const [name, levels] of [["Wizard", 5], ["Rogue", 3], ["Eldritch Knight", 2], ["Unchained Barbarian", 4]] as const) {
    await addClass(page, name, levels);
  }
  const totals = page.locator(".fractional-result > dl");
  await page.evaluate(() => window.scrollTo(0, document.documentElement.scrollHeight));
  await expect.poll(() => page.evaluate(() => scrollY)).toBeGreaterThan(50);
  await expect(totals).toBeInViewport({ ratio: 1 });
  const covered = await totals.evaluate((el) => {
    const box = el.getBoundingClientRect();
    return !el.contains(document.elementFromPoint(box.x + 5, box.y + box.height / 2));
  });
  expect(covered).toBe(false);

  for (const [width, height, size] of [[320, 700, ""], [320, 700, "200%"], [844, 390, ""], [1280, 800, ""]] as const) {
    await page.setViewportSize({ width, height });
    await page.evaluate((size) => { document.documentElement.style.fontSize = size; }, size);
    await expect.poll(() => page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(width);
    await expect(level(page, "Eldritch Knight")).toBeVisible();
    // Two columns show the sum beside the classes.
    await expect(page.locator(".fractional-result table")).toBeVisible({ visible: width > 800 });
  }
});

test("Fractional bonuses marks a choice that the class table does not have, and puts it back", async ({ page }) => {
  await page.goto(fractional);
  await addClass(page, "Rogue", 3);
  await expectTotals(page, ["+2", "+1", "+3", "+1"]);
  let form = await openClass(page, "Rogue");
  await expect(choice(form, "Base attack", "Three-quarter")).toBeChecked();
  await expect(choice(form, "Reflex", "Good")).toBeChecked();
  const back = form.getByRole("button", { name: "Back to the class table", exact: true });
  await expect(back).toBeHidden();
  await choice(form, "Fortitude", "Good").check();
  await expect(form.getByRole("group", { name: "Fortitude", exact: true })).toHaveAccessibleDescription("The class table says Poor");
  await expectTotals(page, ["+2", "+3", "+3", "+1"]);
  const said = page.locator(await page.getByRole("dialog").isVisible() ? ".tool-spoken" : "#fractional-announcement");
  await expect(said).toHaveText("Level 3. Base attack +2, Fortitude +3, Reflex +3, Will +1.");
  await back.focus();
  await back.press("Enter");
  await expect(choice(form, "Fortitude", "Poor")).toBeChecked();
  await expect(back).toBeHidden();
  // The button is gone, so a neighbor has the focus.
  await expect(form.getByRole("button", { name: "Remove class", exact: true })).toBeFocused();
  await expectTotals(page, ["+2", "+1", "+3", "+1"]);

  // The name is the reader's. Without one the class has its own.
  const name = form.getByRole("textbox", { name: "Name" });
  await expect(name).toHaveValue("Rogue");
  await name.fill("Scout");
  await expect(level(page, "Scout")).toBeAttached();
  await choice(form, "Will", "Good").check();

  // Back from the page of the class finds the form as it was.
  await form.getByRole("link", { name: "Open the class page", exact: true }).click();
  await expect(page.getByRole("heading", { name: "Rogue", level: 1 })).toBeVisible();
  await page.goBack();
  form = page.locator(".fractional-form");
  await expect(form.getByRole("textbox", { name: "Name" })).toHaveValue("Scout");
  await expect(choice(form, "Will", "Good")).toBeChecked();
  await closeClass(page, "Scout");
  await expect(page).toHaveURL(/#\/quick\/fractional-bonuses$/);
  await page.reload();
  await expect(classButton(page, "Scout")).toBeVisible();
  await expectTotals(page, ["+2", "+1", "+3", "+3"]);
  form = await openClass(page, "Scout");
  await expect(form.getByRole("group", { name: "Will", exact: true })).toHaveAccessibleDescription("The class table says Poor");
  await form.getByRole("textbox", { name: "Name" }).fill("");
  await closeClass(page, "Rogue");
});

test("Fractional bonuses counts a class of the reader's own when it says how it advances", async ({ page }) => {
  await page.goto(fractional);
  await addClass(page, "Fighter", 2);
  await expectTotals(page, ["+2", "+3", "+0", "+0"]);
  await pressButton(page, "Add a class");
  await toolSheet(page).getByRole("button", { name: /^Another class/ }).click();
  const form = page.locator(".fractional-form");
  const name = form.getByRole("textbox", { name: "Name" });
  await expect(name).toBeFocused();
  await expect(form.getByRole("link")).toHaveCount(0);
  await expect(form.getByRole("radio", { checked: true })).toHaveCount(0);
  await expect(page.locator(".fractional-name small").nth(1)).toHaveText("Not counted: choose how it advances");
  await expect(page.locator("#fractional-announcement")).toHaveText(/ 1 class is not counted\.$/);
  await name.fill("Racial HD");
  await choice(form, "Base attack", "Half").check();
  for (const save of ["Fortitude", "Reflex"]) await choice(form, save, "Poor").check();
  await expectTotals(page, ["+2", "+3", "+0", "+0"]);
  await choice(form, "Will", "Good").check();
  await closeClass(page, "Racial HD");
  await expect(page.locator(".fractional-name small").nth(1)).toBeEmpty();
  await level(page, "Racial HD").fill("4");
  await expectTotals(page, ["+4", "+4", "+2", "+4"]);
});

test("Fractional bonuses takes typed levels in their range", async ({ page }, info) => {
  await page.goto(fractional);
  await addClass(page, "Rogue");
  const levels = level(page, "Rogue");
  // #968: typing 3 into the field that held 1 gave 13.
  if (info.project.name === "mobile-chromium") await levels.tap();
  else await levels.click();
  await page.keyboard.type("3");
  await expect(levels).toHaveValue("3");
  await expectTotals(page, ["+2", "+1", "+3", "+1"]);
  await levels.fill("");
  await levels.press("Tab");
  await expect(levels).toHaveValue("1");
  await levels.fill("400");
  await levels.press("Tab");
  await expect(levels).toHaveValue("99");
});

test("Fractional bonuses removes at once and offers Undo", async ({ page }) => {
  await page.goto(fractional);
  await addClass(page, "Wizard", 5);
  await addClass(page, "Rogue", 3);
  const toast = page.locator(".fractional-view > .tool-toast");
  const names = page.locator(".fractional-name > span");
  let form = await openClass(page, "Wizard");
  await pressButton(form, "Remove class");
  await expect(page.getByRole("dialog")).toBeHidden();
  await expect(names).toHaveText(["Rogue"]);
  await expect(toast).toContainText("Removed Wizard");
  await expect(toast).toBeInViewport({ ratio: 1 });
  await expect.poll(() => page.evaluate(() => document.activeElement?.closest(".tool-rows") !== null)).toBe(true);
  await pressButton(toast, "Undo");
  await expect(names).toHaveText(["Wizard", "Rogue"]);
  await expectTotals(page, ["+4", "+2", "+5", "+5"]);

  await pressButton(page, "Reset");
  await expect(names).toHaveCount(0);
  await expectTotals(page, ["—", "—", "—", "—"]);
  await pressButton(toast, "Undo");
  await expect(names).toHaveText(["Wizard", "Rogue"]);

  // A later change ends the offer.
  form = await openClass(page, "Rogue");
  await pressButton(form, "Remove class");
  await pressButton(page, "Wizard level: one more");
  await expect(toast.getByRole("button", { name: "Undo" })).toHaveCount(0);
  await expect(names).toHaveText(["Wizard"]);
});

test("Fractional bonuses finds the classes of the books that are on", async ({ page }) => {
  await page.goto(fractional);
  const rogue = await findClass(page, "Rogue");
  await expect(rogue.locator("small")).toHaveText("Class · Core Rulebook");
  // A name that starts with the text comes first.
  await expect(toolSheet(page).locator("button.tool-row .tool-row-name").first()).toContainText(/^Rogue/);
  const find = toolSheet(page).getByRole("searchbox", { name: "Find a class" });
  const top = (await find.boundingBox())!.y;
  await find.fill("Eldritch Knight");
  await expect(toolSheet(page).getByRole("status").first()).toHaveText("1 matching class");
  await expect(toolSheet(page).locator("button.tool-row small").first()).toHaveText("Prestige class · Core Rulebook");
  expect((await find.boundingBox())!.y).toBe(top);
  await find.fill("No such class");
  await expect(toolSheet(page).getByText("No matching classes.")).toBeVisible();
  await expect(toolSheet(page).getByRole("button", { name: /^Another class/ })).toBeVisible();
  await find.fill("Arclord of Nex");
  await expect(toolSheet(page).locator("button.tool-row")).toHaveCount(2);
  await page.goBack();
  await expect(page.getByRole("dialog")).toBeHidden();
  await expect(page).toHaveURL(/#\/quick\/fractional-bonuses$/);

  await page.goto("#/books/manage");
  await page.getByRole("button", { name: "Paizo Rulebooks", exact: true }).click();
  await expect(page.locator(".undo-line.has-status")).toContainText("Paizo Rulebooks");
  await page.goto(fractional);
  await findClass(page, "Arclord of Nex");
  await expect(toolSheet(page).getByText("No matching classes.")).toBeVisible();
});

interface ClassRead {
  path: string;
  finish: (missing: boolean) => Promise<void>;
}

type ClassReadWindow = Window & { classReads: ClassRead[] };

test("Fractional bonuses reads a class table late, not at all, or after the class has gone", async ({ page }) => {
  const wizard = classShard("ref/class/wizard");
  const knight = classShard("ref/pclass/eldritch-knight");
  await page.goto(fractional);
  await page.evaluate((shards) => {
    const reads: ClassRead[] = [];
    (window as unknown as ClassReadWindow).classReads = reads;
    const match = Cache.prototype.match;
    Cache.prototype.match = function (request, options) {
      const path = typeof request === "string" ? request : (request as Request).url;
      if (!shards.some((shard) => path.endsWith(`/content/${shard}`) || path === `content/${shard}`)) {
        return match.call(this, request, options);
      }
      return new Promise((resolve) => {
        const finish = async (missing: boolean) => resolve(missing ? undefined : await match.call(this, request, options));
        reads.push({ path, finish });
      });
    };
  }, [wizard, knight]);
  async function finishRead(index: number, shard: string, missing: boolean) {
    await expect.poll(() => page.evaluate((index) => (window as unknown as ClassReadWindow).classReads[index]?.path ?? "", index))
      .toMatch(new RegExp(`${escapeRegExp(shard)}$`));
    await page.evaluate(async ({ index, missing }) => {
      await (window as unknown as ClassReadWindow).classReads[index].finish(missing);
      await new Promise<void>((resolve) => requestAnimationFrame(() => requestAnimationFrame(() => resolve())));
    }, { index, missing });
  }
  const note = (index: number) => page.locator(".fractional-name small").nth(index);

  // What the reader chooses before the table comes stays.
  await addClass(page, "Wizard", 3);
  await expect(note(0)).toHaveText("Reading the class table…");
  let form = await openClass(page, "Wizard");
  await choice(form, "Base attack", "Three-quarter").check();
  await finishRead(0, wizard, false);
  await expect(choice(form, "Will", "Good")).toBeChecked();
  await expect(choice(form, "Base attack", "Three-quarter")).toBeChecked();
  await expect(form.getByRole("group", { name: "Base attack", exact: true })).toHaveAccessibleDescription("The class table says Half");
  await closeClass(page, "Wizard");
  await expect(note(0)).toBeEmpty();
  await expectTotals(page, ["+2", "+1", "+1", "+3"]);

  // A table that cannot be read says so, and the form tries again.
  await addClass(page, "Eldritch Knight");
  await finishRead(1, knight, true);
  await expect(note(1)).toHaveText("Couldn’t read the class table. Choose how it advances.");
  await expectTotals(page, ["+2", "+1", "+1", "+3"]);
  form = await openClass(page, "Eldritch Knight");
  const again = form.getByRole("button", { name: "Read the class table again", exact: true });
  await again.press("Enter");
  await expect(again).toBeHidden();
  await expect.poll(() => page.evaluate(() => document.activeElement?.closest(".fractional-form") !== null)).toBe(true);

  // The class goes while its table is read. Undo brings it back with it.
  await pressButton(form, "Remove class");
  await finishRead(2, knight, false);
  await expect(page.locator(".fractional-name")).toHaveCount(1);
  await pressButton(page.locator(".fractional-view > .tool-toast"), "Undo");
  await expect(note(1)).toBeEmpty();
  await expectTotals(page, ["+3", "+3", "+1", "+3"]);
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
    await page.goto(fractional);
    await addClass(page, "Wizard");
    await expect(page.locator(".fractional-name small")).toHaveText("Not counted: choose how it advances");
    const form = await openClass(page, "Wizard");
    await expect(choice(form, "Fortitude", "Poor")).toBeChecked();
    await expect(choice(form, "Will", "Good")).toBeChecked();
    await expect(form.getByRole("group", { name: "Reflex", exact: true }).getByRole("radio", { checked: true })).toHaveCount(0);
    await choice(form, "Reflex", "Poor").check();
    await expectTotals(page, ["+0", "+0", "+0", "+2"]);
  } finally {
    variant.cleanup();
  }
});

test("Fractional bonuses never overwrites another tab, and keeps data that it cannot read", async ({ page, context }) => {
  await page.goto(fractional);
  await addClass(page, "Wizard", 5);
  await expect.poll(async () => JSON.parse((await classRecord(page))!).classes[0].table?.attack).toBe("Poor");
  const other = await context.newPage();
  await other.goto(fractional);
  await addClass(other, "Rogue", 3);
  await expect.poll(async () => JSON.parse((await classRecord(page))!).classes[1]?.table?.attack).toBe("Medium");
  await level(page, "Wizard").fill("7");
  await expect(page.getByRole("alert").filter({ hasText: "The classes changed in another tab" })).toBeVisible();
  await expect(page.getByRole("button", { name: "Retry", exact: true })).toBeHidden();
  await expect(classButton(page, "Rogue")).toBeVisible();
  await expect(level(page, "Wizard")).toHaveValue("5");
  // The page shows what is saved, so the next change is saved without `Retry`.
  await level(page, "Wizard").fill("6");
  await expect(page.getByRole("alert").filter({ hasText: "changed in another tab" })).toBeHidden();
  const levels = async () => JSON.parse((await classRecord(page))!).classes.map((row: { levels: number }) => row.levels);
  await expect.poll(levels).toEqual([6, 3]);
  // A later visit whose read fails closes the tool until `Retry`, so nothing is typed in vain.
  await page.evaluate(() => {
    const get = IDBObjectStore.prototype.get;
    IDBObjectStore.prototype.get = function (key: IDBValidKey) {
      if (key === "fractional_bonuses") {
        IDBObjectStore.prototype.get = get;
        throw new DOMException("Test read failure", "UnknownError");
      }
      return get.call(this, key);
    };
    document.dispatchEvent(new Event("visibilitychange", { bubbles: true }));
  });
  await expect(page.getByRole("alert").filter({ hasText: "Could not read the saved classes" })).toBeVisible();
  await expect(level(page, "Wizard")).toHaveCount(0);
  await pressButton(page, "Retry");
  await expect(page.getByRole("alert").filter({ hasText: "Could not read the saved classes" })).toBeHidden();
  await expect(level(page, "Wizard")).toHaveValue("6");
  await level(page, "Wizard").fill("5");
  await expect.poll(levels).toEqual([5, 3]);
  // The class whose form is open goes in the other tab.
  await openClass(page, "Wizard");
  await other.reload();
  await openClass(other, "Wizard");
  await pressButton(other.locator(".fractional-form"), "Remove class");
  await expect.poll(async () => JSON.parse((await classRecord(page))!).classes.length).toBe(1);
  await page.evaluate(() => document.dispatchEvent(new Event("visibilitychange", { bubbles: true })));
  await expect(classButton(page, "Wizard")).toHaveCount(0);
  await expect(page.getByRole("dialog")).toBeHidden();
  await expect(page.locator(".fractional-form")).toHaveCount(0);
  await other.close();

  // Nothing can be added before the saved classes are read: `Retry` would replace it.
  await page.addInitScript(() => {
    const get = IDBObjectStore.prototype.get;
    let fails = sessionStorage.getItem("read") !== "tried";
    IDBObjectStore.prototype.get = function (key: IDBValidKey) {
      if (key === "fractional_bonuses" && fails) {
        fails = false;
        sessionStorage.setItem("read", "tried");
        throw new DOMException("Test read failure", "UnknownError");
      }
      return get.call(this, key as IDBValidKey);
    };
  });
  await page.reload();
  await expect(page.getByRole("alert").filter({ hasText: "Could not read the saved classes" })).toBeVisible();
  await expect(page.getByRole("button", { name: "Add a class", exact: true })).toHaveCount(0);
  await pressButton(page, "Retry");
  await expect(classButton(page, "Rogue")).toBeVisible();

  const newer = JSON.stringify({ version: 9, classes: [{ name: "Future class" }] });
  await classRecord(page, newer);
  await page.reload();
  await expect(page.getByRole("heading", { name: "Your saved classes can't be read" })).toBeVisible();
  await expect(page.getByRole("button", { name: "Add a class", exact: true })).toHaveCount(0);
  await page.getByText("Details for a bug report").click();
  await expect(page.locator(".recovery-details")).toContainText("Future class");
  expect(await classRecord(page)).toBe(newer);
  await pressButton(page, "Delete saved classes");
  await expect(toolSheet(page).getByText("Delete every class on this device? You cannot undo this.")).toBeVisible();
  await pressButton(toolSheet(page), "Delete");
  await expect(page.getByRole("heading", { name: "Your saved classes can't be read" })).toHaveCount(0);
  await addClass(page, "Fighter");
  await expect.poll(async () => (await classRecord(page))!.includes("Fighter")).toBe(true);
});
