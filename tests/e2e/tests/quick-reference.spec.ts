import fs from "node:fs";
import path from "node:path";
import type { Locator } from "@playwright/test";
import { installedTest as test, distManifest, expect, loadCorpus, ROOT, type Page } from "./fixtures";
import {
  buildLibraryWithEntryPatch, closeQuickSearch, findLibraryFile, inlineText, installLibrary,
  openQuickSearch, quickAllOptions, quickField, quickSearch, waitControlled,
} from "./helpers";

const corpus = loadCorpus();

interface Chip {
  group: string;
  label: string;
  id: string;
  anchor?: string;
}

/**
 * The chips as `crates/web/src/views/quick.rs` lists them, read from the source so that the
 * spec follows the constant instead of repeating it. A change to the shape of the constant
 * breaks the count below, and the spec with it.
 */
function quickChips(): Chip[] {
  const source = fs.readFileSync(path.join(ROOT, "crates/web/src/views/quick.rs"), "utf8");
  const constants = new Map<string, Omit<Chip, "group">[]>();
  const constant = /const (CONDITIONS|ACTIONS|COMBAT_MODIFIERS|EVERY_SESSION): &\[Chip\] = &\[([\s\S]*?)\n\];/g;
  for (const [, name, body] of source.matchAll(constant)) {
    const chips = [...body.matchAll(/chip(?:_at)?\(\s*"([^"]+)",\s*"([^"]+)"(?:,\s*"([^"]+)")?\s*,?\s*\)/g)].map(
      ([, label, id, anchor]) => ({ label, id, anchor }),
    );
    constants.set(name, chips);
  }
  const groups: [string, string][] = [
    ["Conditions", "CONDITIONS"],
    ["Actions", "ACTIONS"],
    ["Combat modifiers", "COMBAT_MODIFIERS"],
    ["Every session", "EVERY_SESSION"],
  ];
  return groups.flatMap(([group, name]) => (constants.get(name) ?? []).map((chip) => ({ group, ...chip })));
}

const chips = quickChips();
const groupNames = ["Conditions", "Actions", "Combat modifiers", "Every session"];
const groupSizes = [35, 7, 6, 9];

test.beforeEach(async ({ page, context }) => {
  await installLibrary(page);
  await waitControlled(page);
  await context.setOffline(true);
});

const interactiveTools = [
  {
    name: "Attack routine",
    description: "Build full-attack rolls, weapon profiles, and combat options.",
    href: "#/quick/attack-routine",
    heading: "Attack routine",
  },
  {
    name: "Dice",
    description: "Roll individual dice or a pool.",
    href: "#/quick/dice",
    heading: "Dice",
  },
  {
    name: "Spellcasting",
    description: "Prepare spells, track daily slots, and check spells in play.",
    href: "#/quick/spellcasting",
    heading: "Spellcasting",
  },
  {
    name: "Fractional bonuses",
    description: "Combine multiclass BAB and base saves using fractional progressions.",
    href: "#/quick/fractional-bonuses",
    heading: "Fractional bonuses",
  },
] as const;

test("Tools lists its rule groups in order with chips from the source constant", async ({ page }) => {
  expect(chips.length).toBe(groupSizes.reduce((a, b) => a + b, 0));
  await page.goto("#/quick");
  await expect(page.getByRole("heading", { name: "Tools", level: 1 })).toBeVisible();
  await expect(page).toHaveTitle(/^Tools · Cast Iron$/);
  await expect(page.locator("main h2")).toHaveText(["Interactive tools", "Quick reference"]);
  const reference = page.getByRole("region", { name: "Quick reference", exact: true });
  await expect(reference.locator("h3.sub-head")).toHaveText(groupNames);
  for (const [i, name] of groupNames.entries()) {
    const section = reference.locator("section", { has: page.getByRole("heading", { name, level: 3, exact: true }) });
    const list = section.locator("ul.jump-list");
    await expect(list.locator("a.jump")).toHaveCount(groupSizes[i]);
    await expect(list.locator("a.jump")).toHaveText(chips.filter((c) => c.group === name).map((c) => c.label));
    // A chip is a rectangle with an edge, so it looks like a control (#986).
    await expect(list.locator("a.jump").first()).toHaveCSS("border-top-width", "1px");
  }
  // A page of links: it copies no rule text.
  expect(await page.locator("main").innerText()).not.toMatch(/penalty|DC \d/i);
});

test("Tools gives interactive tools a dedicated section with descriptions and opens each offline", async ({ page }) => {
  await page.goto("#/quick");
  const toolsSection = page.getByRole("region", { name: "Interactive tools", exact: true });
  const referenceSection = page.getByRole("region", { name: "Quick reference", exact: true });
  await expect(toolsSection).toBeVisible();
  await expect(referenceSection).toBeVisible();

  // Interactive tools sit in their own section above Quick reference, visually distinct from rule chips.
  const toolsBox = (await toolsSection.boundingBox())!;
  const refBox = (await referenceSection.boundingBox())!;
  expect(toolsBox.y + toolsBox.height).toBeLessThanOrEqual(refBox.y + 1);
  await expect(toolsSection.locator("a.tool-card")).toHaveCount(interactiveTools.length);
  await expect(toolsSection.locator("a.jump")).toHaveCount(0);
  await expect(referenceSection.locator("a.tool-card")).toHaveCount(0);
  const breadcrumb = page.getByRole("navigation", { name: "Breadcrumb", exact: true });
  await expect(breadcrumb).toHaveCount(0);

  for (const tool of interactiveTools) {
    await page.goto("#/quick");
    const card = toolsSection.getByRole("link", { name: tool.name, exact: true });
    await expect(card).toBeVisible();
    await expect(card).toHaveAttribute("href", tool.href);
    await expect(card).toHaveAccessibleDescription(tool.description);
    await expect(card.locator(".tool-name")).toHaveText(tool.name);
    await expect(card.locator(".tool-desc")).toHaveText(tool.description);
    await card.click();
    await expect(page).toHaveURL(new RegExp(`${tool.href.replace(/[.*+?^${}()|[\]\\]/g, "\\$&")}$`));
    await expect(page.getByRole("heading", { name: tool.heading, level: 1 })).toBeVisible();
    await expect(page.getByRole("navigation", { name: "Primary" }).getByRole("link", { name: "Tools", exact: true }))
      .toHaveAttribute("aria-current", "page");
    await expect(page.locator("main")).toBeFocused();
    if (tool.name === "Dice") {
      await expect(breadcrumb).toHaveCount(0);
      continue;
    }
    await expect(breadcrumb.getByRole("link")).toHaveText(["Tools"]);
    const toolsCrumb = breadcrumb.getByRole("link", { name: "Tools", exact: true });
    await expect(toolsCrumb).toHaveAttribute("href", "#/quick");
    await toolsCrumb.click();
    await expect(page).toHaveURL(/#\/quick$/);
    await expect(breadcrumb).toHaveCount(0);
  }
});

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

test("Attack routine uses the shared Rules disclosure and weapon editor backdrop offline", async ({ page }) => {
  await page.goto("#/quick/attack-routine");
  // The two buttons that add an exception do not touch (#986).
  await page.locator("summary", { hasText: /^Exceptions and weapon profiles$/ }).click();
  const secondary = (await page.locator("#attack-add-secondary").boundingBox())!;
  const named = (await page.locator("#attack-add-named").boundingBox())!;
  expect(named.y - (secondary.y + secondary.height)).toBeGreaterThanOrEqual(4);
  const addWeapon = page.getByRole("button", { name: "Add weapon", exact: true });
  await addWeapon.click();
  const editor = page.getByRole("dialog");
  expect(await editor.evaluate((el) => getComputedStyle(el, "::backdrop").backgroundColor))
    .toBe("rgba(0, 0, 0, 0.45)");
  await editor.getByLabel("Weapon name").fill("Dagger");
  await editor.getByLabel("Base damage").fill("1d4");
  await editor.getByLabel("Assign on save").selectOption({ label: "Primary weapon" });
  await editor.getByRole("button", { name: "Save weapon", exact: true }).click();
  await expect(editor).toBeHidden();

  const roll = page.locator(".attack-roll").first();
  await roll.locator(".attack-calculation > summary").click();
  const rules = roll.locator(".attack-rules");
  await checkDisclosure(
    rules.locator("summary", { hasText: /^Rules$/ }),
    rules.getByRole("link", { name: "Full attack", exact: true }),
  );
});

test("Spell review offers a keyboard disclosure and keeps focus on return from the spell page offline", async ({ page }) => {
  await page.goto("#/quick/spellcasting");
  const dialog = page.getByRole("dialog");
  await page.getByRole("button", { name: "Set up worksheet", exact: true }).click();
  await dialog.getByRole("radio", { name: /^Prepared/ }).check();
  await dialog.getByRole("spinbutton", { name: /Slots/i }).fill("1");
  await dialog.getByRole("button", { name: /^Class \(spell list\) ·/ }).click();
  await dialog.getByRole("button", { name: "Cleric", exact: true }).click();
  await dialog.getByRole("button", { name: "Create worksheet", exact: true }).click();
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

test("Keyboard focus on Tools follows the visible order across interactive tools and quick reference", async ({ page }) => {
  await page.goto("#/quick");
  await expect(page.getByRole("heading", { name: "Tools", level: 1 })).toBeVisible();
  await page.locator("main").focus();

  const expectedOrder = [
    ...interactiveTools.map((tool) => tool.name),
    ...chips.slice(0, 5).map((chip) => chip.label),
  ];
  const positions: { name: string; x: number; y: number }[] = [];

  for (const expected of expectedOrder) {
    await page.keyboard.press("Tab");
    const focused = await page.evaluate(() => {
      const el = document.activeElement as HTMLElement | null;
      if (!el) return null;
      const nameEl = el.querySelector(".tool-name");
      const r = el.getBoundingClientRect();
      return {
        tag: el.tagName,
        name: ((nameEl ?? el).textContent ?? "").trim(),
        x: r.left + window.scrollX,
        y: r.top + window.scrollY,
      };
    });
    expect(focused).not.toBeNull();
    expect(focused!.tag).toBe("A");
    expect(focused!.name).toBe(expected);
    positions.push({ name: focused!.name, x: focused!.x, y: focused!.y });
  }

  // Every step advances in visible reading order (same row left-to-right, or lower row).
  for (let i = 1; i < positions.length; i++) {
    const prev = positions[i - 1];
    const curr = positions[i];
    const sameRow = Math.abs(curr.y - prev.y) < 12;
    if (sameRow) {
      expect(curr.x, `${curr.name} sits to the right of ${prev.name}`).toBeGreaterThan(prev.x);
    } else {
      expect(curr.y, `${curr.name} sits below ${prev.name}`).toBeGreaterThan(prev.y);
    }
  }
});

test("Tools has no horizontal overflow or clipped controls at enlarged text on desktop and phone", async ({ page }, info) => {
  const sizes =
    info.project.name === "mobile-chromium"
      ? [
          { width: 390, height: 844, fontSize: "150%" },
          { width: 390, height: 844, fontSize: "200%" },
          { width: 320, height: 844, fontSize: "200%" },
        ]
      : [
          { width: 1280, height: 800, fontSize: "150%" },
          { width: 1280, height: 800, fontSize: "200%" },
        ];

  await page.goto("#/quick");
  await expect(page.getByRole("heading", { name: "Tools", level: 1 })).toBeVisible();

  for (const { width, height, fontSize } of sizes) {
    await page.setViewportSize({ width, height });
    await page.evaluate((size) => {
      document.documentElement.style.fontSize = size;
    }, fontSize);

    const check = await page.evaluate(() => {
      const vw = document.documentElement.clientWidth;
      const overflow = document.documentElement.scrollWidth - vw;
      const problems: string[] = [];
      const controls = [...document.querySelectorAll<HTMLElement>("main a.tool-card, main a.jump")];
      for (const el of controls) {
        const label = (el.querySelector(".tool-name")?.textContent ?? el.textContent ?? "").trim();
        const r = el.getBoundingClientRect();
        if (r.height < 44) problems.push(`${label}: height ${r.height.toFixed(1)} < 44`);
        if (r.left < -1) problems.push(`${label}: left ${r.left.toFixed(1)} < 0`);
        if (r.right > vw + 1) problems.push(`${label}: right ${r.right.toFixed(1)} > ${vw}`);
        if (el.scrollWidth > el.clientWidth + 1) {
          problems.push(`${label}: scrollWidth ${el.scrollWidth} > clientWidth ${el.clientWidth}`);
        }
        if (el.classList.contains("tool-card")) {
          for (const part of el.querySelectorAll<HTMLElement>(".tool-name, .tool-desc")) {
            const pr = part.getBoundingClientRect();
            if (pr.right > r.right + 1 || pr.bottom > r.bottom + 1) {
              problems.push(`${label} (${part.className}): extends past card`);
            }
            if (part.scrollWidth > part.clientWidth + 1) {
              problems.push(`${label} (${part.className}): clipped horizontally`);
            }
          }
        }
      }
      return { overflow, count: controls.length, problems };
    });

    expect(check.count, `${width}px @ ${fontSize}`).toBe(interactiveTools.length + chips.length);
    expect(check.overflow, `horizontal overflow at ${width}px @ ${fontSize}`).toBeLessThanOrEqual(0);
    expect(check.problems, `control checks at ${width}px @ ${fontSize}`).toEqual([]);
  }
});

test("Every chip opens its entry, and its anchor where it has one, offline", async ({ page }) => {
  test.setTimeout(240_000);
  for (const chip of chips) {
    const entry = corpus.entries.get(chip.id);
    expect(entry, `${chip.label}: ${chip.id} is not in the library`).toBeTruthy();
    await page.goto("#/quick");
    const link = page.locator("main .jump-list").getByRole("link", { name: chip.label, exact: true });
    await expect(link, chip.label).toHaveCount(1);
    const expected = chip.anchor ? `#/entry/${chip.id}?a=${chip.anchor}` : `#/entry/${chip.id}`;
    await expect(link).toHaveAttribute("href", expected);
    await link.click();
    await expect(page, chip.label).toHaveURL(new RegExp(`${expected.replace(/[.*+?^${}()|[\]\\]/g, "\\$&")}$`));
    await expect(page.getByRole("heading", { name: entry!.title, level: 1 }), chip.label).toBeVisible();
    if (chip.anchor) {
      const heading = page.locator(`#h-${chip.anchor}`);
      await expect(heading, `${chip.label}: no heading ${chip.anchor} in ${entry!.title}`).toBeVisible();
      await expect(heading, chip.label).toBeInViewport();
    }
  }
});

/**
 * The chips whose target is not the obvious entry, written out here and not read from
 * `quick.rs`: a wrong but valid id in the constant would otherwise pass the sweep above,
 * because the sweep takes its expectations from the same constant. `title` is the entry's
 * heading, `anchorText` the heading that the anchor must reach.
 */
const SPECIAL: { label: string; id: string; title: string; anchor?: string; anchorText?: string }[] = [
  { label: "Broken", id: "ref/rule/broken-and-fragile", title: "Broken and Fragile" },
  { label: "Dead", id: "ref/misc/dead", title: "Dead" },
  { label: "Grappled", id: "ref/rule/grapple-conditions", title: "Grapple Conditions" },
  { label: "Pinned", id: "ref/rule/grapple-conditions", title: "Grapple Conditions" },
  { label: "Ability damage and drain", id: "ref/rule/ability-damage-drain", title: "Ability Score Damage, Penalty, and Drain" },
  {
    label: "AC modifiers",
    id: "ref/rule/combat-modifiers",
    title: "Combat Modifiers",
    anchor: "sec-table-8-6-armor-class-modifiers",
    anchorText: "Table 8-6: Armor Class Modifiers",
  },
  {
    label: "What provokes",
    id: "ref/rule/attacks-of-opportunity",
    title: "Attacks of Opportunity",
    anchor: "sec-actions-that-provoke-attacks-of-opportunity",
    anchorText: "Actions That Provoke Attacks of Opportunity",
  },
  {
    label: "Two-weapon fighting",
    id: "ref/rule/two-weapon-fighting",
    title: "Two-Weapon Fighting",
    anchor: "sec-table-8-7-two-weapon-fighting-penalties",
    anchorText: "Table 8-7: Two-Weapon Fighting Penalties",
  },
];

test("The special chips open the entries and headings that the design names", async ({ page }) => {
  for (const want of SPECIAL) {
    const chip = chips.find((c) => c.label === want.label);
    expect(chip, `${want.label} is not in quick.rs`).toBeTruthy();
    expect(chip!.id, `${want.label}: id in quick.rs`).toBe(want.id);
    expect(chip!.anchor, `${want.label}: anchor in quick.rs`).toBe(want.anchor);
    expect(corpus.entries.get(want.id)?.title, `${want.id} in the library`).toBe(want.title);
    await page.goto("#/quick");
    await page.locator("main .jump-list").getByRole("link", { name: want.label, exact: true }).click();
    const url = want.anchor ? `#/entry/${want.id}?a=${want.anchor}` : `#/entry/${want.id}`;
    await expect(page, want.label).toHaveURL(new RegExp(`${url.replace(/[.*+?^${}()|[\]\\]/g, "\\$&")}$`));
    await expect(page.getByRole("heading", { name: want.title, level: 1 }), want.label).toBeVisible();
    if (want.anchor) {
      const heading = page.locator(`#h-${want.anchor}`);
      await expect(heading, want.label).toHaveText(want.anchorText!);
      await expect(heading, want.label).toBeInViewport();
    }
  }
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
  // The last chip of the page is not hidden behind the bar.
  const last = page.locator("main .jump-list a.jump").last();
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
