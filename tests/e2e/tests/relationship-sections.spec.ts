import type { Page } from "@playwright/test";
import { installedTest as test, expect } from "./fixtures";
import { installLibrary } from "./helpers";

// Relationship panels are sections with label counts (#573). Feat links fold at every width (#1268).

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
  await expect(page.getByRole("heading", { level: 2, name: /^Next in the chain [\d,]+$/ })).toBeVisible();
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

test("Mentioned in folds on a phone and Next in the chain shows 3 rows with Show all", async ({ page }) => {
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
  await expect(leads.locator("ul.rel-list > li")).toHaveCount(3);
  const more = leads.locator("details.backlink-more");
  await expect(more).toHaveCount(1);
  const summary = more.locator("> summary");
  const label = (await summary.textContent())!.trim();
  expect(label).toMatch(/^Show all [\d,]+$/);
  const total = Number(label.replace("Show all ", "").replace(/,/g, ""));
  // The closed row holds no rows.
  await expect(more.locator("li")).toHaveCount(0);
  await summary.click();
  await expect(more.locator("li")).toHaveCount(total - 3);
  await expect(summary).toBeFocused();

  // The same page without the open row stays short on a phone.
  await summary.click();
  const height = await page.evaluate(() => document.documentElement.scrollHeight);
  expect(height).toBeLessThan(4000);
});

test("Power Attack folds references below the rules on desktop too", async ({ page }) => {
  await open(page, POWER_ATTACK, 1280, 900);
  const panel = page.locator(".entry > .entry-refs");
  await expect(panel.locator("#entry-backlinks > summary")).toBeVisible();
  for (const fold of await panel.locator("details.ref-fold").all()) {
    await expect(fold).toHaveJSProperty("open", false);
  }
  const box = (await page.locator(LEADS).boundingBox())!;
  expect((await panel.boundingBox())!.y).toBeGreaterThanOrEqual(box.y + box.height);
});

test("The panel of a race holds the alternate traits only, and each says what it replaces", async ({ page }) => {
  await open(page, "#/entry/ref/race/half-elf", 390, 844);
  await expect(page.locator("#rel-traits")).toHaveText(/^Alternate racial traits [\d,]+$/);
  const traits = page.locator('section[aria-labelledby="rel-traits"]');
  // The text prints the standard ones (race-page.spec.ts).
  await expect(traits.locator('a[href="#/entry/ref/racial-trait/half-elf/keen-senses"]')).toHaveCount(0);
  const arms = traits.locator("li").filter({
    has: page.locator('a[href$="/advanced-players-guide/rules/races/half-elves/alternate-racial-traits/ancestral-arms"]'),
  });
  await expect(arms.locator(".alt-name small")).toHaveText(/^Replaces Adaptability · Advanced Player.s Guide$/);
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

test("A mythic feat that prints its prerequisites in the body does not repeat them", async ({ page }) => {
  // Since corpus v0.1.39 no feat prints a `Prerequisites` heading, so this reads the bold line.
  await open(page, "#/entry/ref/carried/mythic-adventures/feats/arcane-blast/mythic", 1280, 900);
  await expect(page.locator(".rich").getByText("Prerequisites:", { exact: false }).first()).toBeVisible();
  await expect(page.getByRole("heading", { level: 2, name: "Prerequisites" })).toHaveCount(0);
  await expect(page.locator(".prereq-text")).toHaveCount(0);
});
