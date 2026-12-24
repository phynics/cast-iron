import type { Page } from "@playwright/test";
import { installedTest as test, expect } from "./fixtures";
import { installLibrary } from "./helpers";

// Relationship panels are sections with label counts (#573). Refers to and Mentioned in fold
// below 64 rem, and a long relationship list shows 8 rows and then `Show all {N}` (#572).

const POWER_ATTACK = "#/entry/ref/feat/power-attack";
const LEADS = 'section[aria-labelledby="rel-leads"]';

async function open(page: Page, hash: string, width: number, height: number) {
  await page.setViewportSize({ width, height });
  await installLibrary(page);
  await page.goto(hash);
  await expect(page.getByTestId("entry-title")).toBeVisible();
}

test("Relationship panels on Power Attack are unboxed sections with Label counts", async ({ page }) => {
  await open(page, POWER_ATTACK, 1280, 900);
  await expect(page.locator(LEADS)).toBeVisible();
  const page_bg = await page.evaluate(() => getComputedStyle(document.body).backgroundColor);
  const panels = await page.locator(".rel").evaluateAll((nodes) =>
    nodes.map((node) => {
      const style = getComputedStyle(node);
      return { border: style.borderTopWidth, background: style.backgroundColor };
    }),
  );
  expect(panels.length).toBeGreaterThan(0);
  for (const panel of panels) {
    expect(panel.border).toBe("0px");
    expect(panel.background).toBe(page_bg);
  }
  const counts = await page.locator(".rel-count").evaluateAll((nodes) =>
    nodes.map((node) => {
      const style = getComputedStyle(node);
      return { border: style.borderTopWidth, radius: style.borderTopLeftRadius, weight: style.fontWeight };
    }),
  );
  expect(counts.length).toBeGreaterThan(0);
  for (const count of counts) {
    expect(count.border).toBe("0px");
    expect(count.radius).not.toBe("999px");
    expect(count.weight).toBe("400");
  }
  // The count stays in the heading, so its accessible name keeps it.
  await expect(page.getByRole("heading", { level: 2, name: /^Leads to [\d,]+$/ })).toBeVisible();
  // The body prints the prerequisites and names no feat, so there is no Requirements panel.
  await expect(page.locator("#rel-prereq")).toHaveCount(0);
});

test("Class page fold counts have no border", async ({ page }) => {
  await open(page, "#/entry/ref/class/wizard", 1280, 900);
  const counts = page.locator(".ref-fold > summary .rel-count");
  await expect(counts.first()).toBeVisible();
  for (const count of await counts.all()) {
    await expect(count).toHaveCSS("border-top-width", "0px");
  }
});

test("Mentioned in folds below 64 rem and Leads to shows 8 rows with Show all", async ({ page }) => {
  await open(page, POWER_ATTACK, 390, 844);
  const refs = page.locator("#entry-backlinks");
  await expect(refs).toBeVisible();
  expect(await refs.evaluate((node) => node.tagName)).toBe("DETAILS");
  await expect(refs).not.toHaveAttribute("open", "");
  await expect(refs.locator("> summary")).toHaveText(/Mentioned in\s*[\d,]+/);
  for (const fold of await page.locator(".entry-refs details.ref-fold").all()) {
    await expect(fold).not.toHaveAttribute("open", "");
  }

  const leads = page.locator(LEADS);
  await expect(leads.locator("ul.rel-list > li")).toHaveCount(8);
  const more = leads.locator("details.backlink-more");
  await expect(more).toHaveCount(1);
  const summary = more.locator("> summary");
  const label = (await summary.textContent())!.trim();
  expect(label).toMatch(/^Show all [\d,]+$/);
  const total = Number(label.replace("Show all ", "").replace(/,/g, ""));
  // The closed row holds no rows.
  await expect(more.locator("li")).toHaveCount(0);
  await summary.click();
  await expect(more.locator("li")).toHaveCount(total - 8);
  await expect(summary).toBeFocused();

  // The same page without the open row stays short on a phone.
  await summary.click();
  const height = await page.evaluate(() => document.documentElement.scrollHeight);
  expect(height).toBeLessThan(4000);
});

test("Power Attack shows both lists open beside the body from 64 rem", async ({ page }) => {
  await open(page, POWER_ATTACK, 1280, 900);
  const panel = page.locator(".entry > .entry-refs");
  await expect(panel).toBeVisible();
  const folds = panel.locator("details.ref-fold");
  await expect(folds.filter({ hasText: /^Mentioned in/ })).toHaveCount(1);
  for (const fold of await folds.all()) await expect(fold).toHaveAttribute("open", "");
  const body = (await page.locator(".entry > .rich").first().boundingBox())!;
  const box = (await panel.boundingBox())!;
  expect(box.x).toBeGreaterThan(body.x + body.width - 1);
  expect(Math.abs(box.y - body.y)).toBeLessThan(48);
  // Going narrow folds them; a reader's own toggle survives until the width crosses 64 rem.
  await page.setViewportSize({ width: 390, height: 844 });
  for (const fold of await folds.all()) await expect(fold).not.toHaveAttribute("open", "");
});

test("A core race prints its standard traits, and each alternate one says what it replaces", async ({ page }) => {
  await open(page, "#/entry/ref/race/half-elf", 390, 844);
  // The list of links in the text carries the text of each trait (#985).
  const standard = page.locator(".rich ul.race-traits > li");
  await expect(standard.filter({ hasText: "Keen Senses" })).toHaveText(
    "Keen Senses: Half-Elves receive a +2 racial bonus on Perception skill checks.",
  );
  expect(await standard.count()).toBeGreaterThan(5);
  const keenSenses = 'a[href="#/entry/ref/racial-trait/half-elf/keen-senses"]';
  await expect(standard.locator(keenSenses)).toHaveCount(1);
  // The panel below the text holds the alternate traits only.
  await expect(page.locator("#rel-traits")).toHaveText(/^Alternate racial traits [\d,]+$/);
  const traits = page.locator('section[aria-labelledby="rel-traits"]');
  await expect(traits.locator(keenSenses)).toHaveCount(0);
  const arms = traits.locator("li").filter({
    has: page.locator('a[href$="/advanced-players-guide/rules/races/half-elves/alternate-racial-traits/ancestral-arms"]'),
  });
  await expect(arms.locator(".rel-meta")).toHaveText("Replaces the adaptability racial trait");

  // The link of a trait still opens its own page, and Back returns to the race.
  // The app records an offset in the frame after a scroll, so the press waits for two frames.
  await standard.locator(keenSenses).scrollIntoViewIfNeeded();
  await page.evaluate(() => new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done))));
  await standard.locator(keenSenses).click();
  await expect(page.getByTestId("entry-title")).toHaveText("Keen Senses");
  await page.goBack();
  await expect(page.getByTestId("entry-title")).toHaveText("Half-Elf");
  await expect(standard.locator(keenSenses)).toBeInViewport();

  // Long names wrap at 320 px with text at 200%, in the trait list and in the lists of the panel.
  await page.setViewportSize({ width: 320, height: 640 });
  for (const [race, title] of [["half-elf", "Half-Elf"], ["dwarf", "Dwarf"]]) {
    await page.goto(`#/entry/ref/race/${race}`);
    await expect(page.getByTestId("entry-title")).toHaveText(title);
    await expect(standard.first()).toContainText(": ");
    await page.evaluate(() => { document.documentElement.style.fontSize = "200%"; });
    await expect.poll(() => page.evaluate(() => document.documentElement.scrollWidth - innerWidth), race).toBeLessThanOrEqual(0);
    await page.evaluate(() => { document.documentElement.style.fontSize = ""; });
  }
});

test("A reference panel names a short kind in one line and no book", async ({ page }) => {
  await open(page, "#/entry/ref/class/wizard", 390, 844);
  const refs = page.locator("#entry-references");
  await refs.locator("> summary").click();
  const line = refs.locator(".ref-line").first();
  await expect(line.locator("li a").first()).toBeVisible();
  await expect(refs.locator(".rel-meta")).toHaveCount(0);
  const kind = (await line.locator(".ref-kind").boundingBox())!;
  const name = (await line.locator("li a").first().boundingBox())!;
  expect(name.x).toBeGreaterThan(kind.x + kind.width - 1);
  expect(name.y).toBeLessThan(kind.y + kind.height);
});

test("A race caps each long Racial traits group at 8 rows", async ({ page }) => {
  await open(page, "#/entry/ref/race/dwarf", 390, 844);
  const traits = page.locator('section[aria-labelledby="rel-traits"]');
  await expect(traits).toBeVisible();
  const groups = traits.locator("details.rel-group");
  const capped = groups.filter({ has: page.locator("details.backlink-more") });
  expect(await capped.count()).toBeGreaterThan(0);
  const group = capped.first();
  if (!(await group.evaluate((node) => (node as HTMLDetailsElement).open))) await group.locator("> summary").click();
  await expect(group.locator("> ul > li")).toHaveCount(8);
  const more = group.locator("details.backlink-more");
  await expect(more.locator("> summary")).toHaveText(/^Show all [\d,]+$/);
  await expect(more.locator("li")).toHaveCount(0);
});

test("A mythic feat that prints its prerequisites in the body does not repeat them", async ({ page }) => {
  // Since corpus v0.1.39 no feat prints a `Prerequisites` heading, so this reads the bold line.
  await open(page, "#/entry/ref/carried/mythic-adventures/feats/arcane-blast/mythic", 1280, 900);
  await expect(page.locator(".rich").getByText("Prerequisites:", { exact: false }).first()).toBeVisible();
  await expect(page.getByRole("heading", { level: 2, name: "Prerequisites" })).toHaveCount(0);
  await expect(page.locator(".prereq-text")).toHaveCount(0);
});
