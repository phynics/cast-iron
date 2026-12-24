import { installedTest as test, expect, type Locator, type Page } from "./fixtures";
import { activeLibrary, buildUpdatedLibrary, installLibrary, openQuickSearch, quickAllOptions, waitControlled } from "./helpers";

const byLabel = (page: Page, name: string) => page.getByLabel(name, { exact: true });
const selectBox = (page: Page, name: string) => page.getByRole("combobox", { name, exact: true });
const button = (page: Page, name: string) => page.getByRole("button", { name, exact: true });
const rows = (page: Page) => page.locator(".attack-rolls > li");
const copied = (page: Page) => page.getByLabel("Summary to copy");
/** The visible choices of a roll's use, or of a weapon's default use. */
const use = (page: Page, group: string, name: string) =>
  page.getByRole("group", { name: group, exact: true }).getByRole("radio", { name, exact: true });
const improvised = "Thrown · Improvised −4";
const result = (page: Page) => page.locator(".attack-result");
const editor = (page: Page) => page.getByRole("dialog");
const details = (section: string) => `summary:has-text("${section}")`;

const screenshotDir = process.env.CAST_IRON_ATTACK_SCREENSHOTS;

async function captureWorksheet(page: Page, name: string, colorScheme: "light" | "dark", fullPage = false) {
  if (!screenshotDir) return;
  await page.emulateMedia({ colorScheme });
  await page.evaluate(() => window.scrollTo(0, 0));
  await page.screenshot({ path: `${screenshotDir}/${name}.png`, fullPage });
}

async function setup(page: Page, bab: string, str: string, dex: string) {
  await expect(page).toHaveURL(/#\/quick\/attack-routine$/);
  const worksheet = page.getByRole("region", { name: "Worksheet", exact: true });
  await expect(worksheet).toBeVisible();
  const baseValues = worksheet.locator("details").filter({ has: page.locator(details("Base values")) });
  await expect(baseValues).toHaveJSProperty("open", true);
  await baseValues.getByLabel("Base attack bonus (BAB)", { exact: true }).fill(bab);
  await baseValues.getByLabel("STR modifier", { exact: true }).fill(str);
  await baseValues.getByLabel("DEX modifier", { exact: true }).fill(dex);
}

async function add(page: Page, name: string, type: string, assignment: string) {
  await button(page, "Add weapon").click();
  await editor(page).getByLabel("Weapon name").fill(name);
  await editor(page).getByLabel("Weapon type").selectOption({ label: type });
  await editor(page).getByLabel("Base damage").fill("1d6");
  await editor(page).getByLabel("Assign on save").selectOption({ label: assignment });
  await button(page, "Save weapon").click();
  await expect(editor(page)).toBeHidden();
}

test.beforeEach(async ({ page, context }) => {
  await installLibrary(page);
  await waitControlled(page);
  await context.setOffline(true);
  const tools = page.getByRole("navigation", { name: "Primary" }).getByRole("link", { name: "Tools", exact: true });
  await expect(tools).toHaveAttribute("href", "#/quick");
  await tools.click();
  await expect(page.getByRole("heading", { name: "Tools", exact: true, level: 1 })).toBeVisible();
  await expect(page).toHaveTitle("Tools · Cast Iron");
  await expect(tools).toHaveAttribute("aria-current", "page");
  await page.getByRole("link", { name: "Attack routine", exact: true }).click();
  await expect(page.getByRole("heading", { name: "Attack routine", level: 1 })).toBeVisible();
  await expect(tools).toHaveAttribute("aria-current", "page");
});

test("Cold setup, critical text, and follow-up rules work at the table", async ({ page }, info) => {
  const bab = byLabel(page, "Base attack bonus (BAB)");
  await expect(bab).toBeVisible();
  await expect(bab).toHaveAttribute("inputmode", "numeric");
  await expect(bab).toHaveAttribute("step", "1");
  await bab.fill("6");
  await button(page, "Add weapon").click();
  const dialog = editor(page);
  const name = dialog.getByLabel("Weapon name");
  const damage = dialog.getByLabel("Base damage");
  const crit = dialog.getByLabel("Critical range and multiplier (optional)");
  const save = button(page, "Save weapon");
  await expect(dialog.getByLabel("Assign on save")).toHaveValue("primary");
  await name.fill("   ");
  await damage.fill("1d8");
  await save.click();
  await expect(name).toBeFocused();
  await expect(name).toHaveAccessibleDescription("Enter a weapon name.");
  await expect(dialog.getByText("Enter a weapon name.")).toBeVisible();
  await name.fill("Longsword");
  await damage.fill("   ");
  await save.click();
  await expect(damage).toBeFocused();
  await expect(damage).toHaveAccessibleDescription("Enter base damage.");
  await damage.fill("1d8");
  await crit.fill(" 19–20/×2 ");
  await expect(dialog.getByLabel("Weapon preview")).toHaveText("+6 · 1d8 · 19–20/×2");
  await save.click();
  await expect(button(page, "Add weapon")).toBeFocused();

  const first = rows(page).first();
  const headline = first.locator(".attack-calculation > summary");
  await expect(headline).toContainText("+6 · 1d8 · 19–20/×2");
  const [summaryBox, overrideBox] = await Promise.all([
    headline.boundingBox(),
    first.getByLabel("Roll 1 weapon").boundingBox(),
  ]);
  expect(summaryBox!.y + summaryBox!.height).toBeLessThanOrEqual(overrideBox!.y);
  await expect(copied(page)).toContainText("Longsword [Melee] +6 (1d8 · 19–20/×2)");
  await page.evaluate(() => {
    Object.defineProperty(navigator, "clipboard", {
      configurable: true,
      value: { writeText: async (text: string) => { document.body.dataset.attackCopy = text; } },
    });
  });
  await button(page, "Copy routine").click();
  await expect(page.getByText("Routine copied.")).toBeVisible();
  await expect(page.locator("body")).toHaveAttribute("data-attack-copy", await copied(page).innerText());

  const routine = selectBox(page, "Routine");
  await selectBox(page, "Grip").selectOption({ label: "Two weapons" });
  const off = selectBox(page, "Off hand");
  await off.selectOption(await selectBox(page, "Primary weapon").inputValue());
  const baseSummary = page.locator(details("Base values"));
  const baseValues = baseSummary.locator("..");
  for (const label of ["Single attack", "Flurry · Original monk", "Flurry · Unchained monk", "Spell Combat"]) {
    await expect(baseValues).toHaveJSProperty("open", true);
    // Close and choose the routine in one browser task, before the queued toggle event.
    const closedBeforeChange = await routine.evaluate((element, { summary, label }) => {
      const select = element as HTMLSelectElement;
      const base = summary.parentElement as HTMLDetailsElement;
      (summary as HTMLElement).click();
      const closed = !base.open;
      select.value = Array.from(select.options).find(option => option.label === label)!.value;
      select.dispatchEvent(new Event("change", { bubbles: true }));
      return closed;
    }, { summary: (await baseSummary.elementHandle())!, label });
    expect(closedBeforeChange).toBe(true);
    await expect(off).toHaveCount(0);
    await expect(button(page, "Swap hands")).toBeHidden();
    if (label.startsWith("Flurry")) {
      await expect(byLabel(page, "Monk level")).toBeVisible();
    } else {
      await expect(baseValues).toHaveJSProperty("open", false);
      // Let the manual reopen deliver its toggle before the next switch.
      await baseSummary.evaluate(summary => new Promise<void>(resolve => {
        summary.parentElement!.addEventListener("toggle", () => resolve(), { once: true });
        (summary as HTMLElement).click();
      }));
      // A character that is a monk stays one in the other routines.
      await expect(byLabel(page, "Monk level")).toBeVisible({ visible: label === "Spell Combat" });
    }
  }
  await selectBox(page, "Flurry of blows").selectOption({ label: "None" });
  await expect(byLabel(page, "Monk level")).toBeHidden();
  await expect(bab).toHaveValue("6");
  const rapid = byLabel(page, "Rapid Shot");
  await expect(rapid).toBeDisabled();
  await expect(rapid).toHaveAccessibleDescription("Unavailable during Spell Combat.");
  await routine.selectOption({ label: "Full attack" });
  await expect(rapid).toHaveAccessibleDescription("Requires a full attack with a ranged roll.");
  await expect(off).toHaveValue(await selectBox(page, "Primary weapon").inputValue());

  const follow = page.locator(".attack-follow-up");
  await expect(follow.getByRole("heading", { name: "Attack of opportunity", level: 2 })).toBeVisible();
  await follow.locator(".attack-calculation > summary").press("Enter");
  await expect(follow.getByRole("heading", { name: "Damage", level: 3 })).toBeVisible();
  await expect(follow.getByRole("link", { name: "Attacks of opportunity", includeHidden: true })).toHaveCount(0);
  await follow.locator(details("Rules")).click();
  await follow.getByRole("link", { name: "Attacks of opportunity", exact: true }).click();
  await expect(page).toHaveURL(/#\/entry\/ref\/rule\/attacks-of-opportunity$/);
  await page.goBack();
  await expect(follow.getByRole("heading", { name: "Damage", level: 3 })).toBeVisible();

  await page.locator(details("Exceptions and weapon profiles")).click();
  await button(page, "Add named attack").click();
  const manual = rows(page).filter({ hasText: "Additional attack" });
  await manual.locator(".attack-calculation > summary").click();
  await expect(manual.locator(".attack-calculation")).toHaveAttribute("open", "");
  await button(page, "Add hand or weapon modifier").click();
  const modifier = page.getByRole("group", { name: "Scoped modifier 1" });
  await modifier.getByLabel("Modifier name").fill("Sneak attack");
  await modifier.getByLabel("Extra damage").fill("2d6 sneak attack");
  await expect(copied(page)).toContainText("2d6 sneak attack");
  await expect(copied(page)).not.toContainText("sneak attack Sneak attack");
  await first.getByLabel("Roll 1 weapon").selectOption({ label: "Longsword · 1d8 · Ordinary" });
  const clear = button(page, "Clear turn");
  await expect(clear).toHaveAccessibleDescription(/removes combat options, turn modifiers, and named attacks/);
  await clear.click();
  await expect(manual).toHaveCount(0);
  await expect(modifier).toHaveCount(0);
  const undo = button(page, "Undo: Turn cleared.");
  await undo.click();
  await expect(manual).toHaveCount(1);
  await expect(undo).toBeHidden();
  await clear.click();
  await expect(manual).toHaveCount(0);
  await expect(first.getByLabel("Roll 1 weapon")).toHaveValue(await selectBox(page, "Primary weapon").inputValue());
  await button(page, "Add named attack").click();
  await expect(manual.locator(".attack-calculation")).not.toHaveAttribute("open");
  await button(page, "Remove named attack 1").click();

  await button(page, "Edit primary weapon").click();
  await dialog.getByLabel("Weapon type").selectOption({ label: "Bow" });
  await crit.fill("");
  await button(page, "Save changes").click();
  await expect(headline).not.toContainText("19–20/×2");
  await expect(copied(page)).not.toContainText("19–20/×2");
  await expect(follow.getByRole("heading", { name: "Single attack", level: 2 })).toBeVisible();
  await follow.locator(details("Rules")).click();
  await expect(follow.getByRole("link", { name: "Weapons", exact: true })).toBeVisible();
  await expect(follow.getByRole("link", { name: "Attacks of opportunity", includeHidden: true })).toHaveCount(0);

  if (screenshotDir) {
    await button(page, "Edit primary weapon").click();
    await crit.fill("×3");
    await button(page, "Save changes").click();
    for (const theme of ["light", "dark"] as const) {
      await captureWorksheet(page, `${info.project.name}-table-play-${theme}`, theme, true);
    }
  }
});

test("Mixed attack routine stays offline, keeps its role overrides, and survives reading a rule", async ({ page }, info) => {
  if (info.project.name === "chromium") {
    const original = page.viewportSize()!;
    for (const width of [1152, 1280, 1440]) {
      await page.setViewportSize({ width, height: 800 });
      const frame = await page.evaluate(() => ({
        scrollWidth: document.documentElement.scrollWidth,
        viewportWidth: document.documentElement.clientWidth,
        brandLeft: document.querySelector(".app-header > a")!.getBoundingClientRect().left,
        titleLeft: document.querySelector(".attack-worksheet h1")!.getBoundingClientRect().left,
      }));
      expect(frame.scrollWidth, `document width at ${width} px`).toBe(frame.viewportWidth);
      expect(Math.abs(frame.titleLeft - frame.brandLeft), `header alignment at ${width} px`).toBeLessThan(1);
    }
    await page.setViewportSize(original);
  }
  const layer = await openQuickSearch(page, { keyboard: true });
  const shortcut = quickAllOptions(page).first();
  await expect(layer.getByRole("listbox", { name: "Tools", exact: true })).toBeVisible();
  await expect(shortcut.locator(".quick-search-name")).toHaveText("Tools");
  await expect(shortcut.locator(".quick-search-meta"))
    .toHaveText("Attack routine · Dice · Spellcasting · Fractional bonuses · Quick reference");
  await page.keyboard.press("ArrowDown");
  await page.keyboard.press("Enter");
  await expect(page).toHaveURL(/#\/quick$/);
  await page.getByRole("link", { name: "Spellcasting", exact: true }).click();
  await expect(page).toHaveURL(/#\/quick\/spellcasting$/);
  await expect(page.getByRole("heading", { name: "Spellcasting", level: 1 })).toBeVisible();
  await expect(page.getByRole("navigation", { name: "Primary" }).getByRole("link", { name: "Tools", exact: true })).toHaveAttribute("aria-current", "page");
  await page.locator(".crumbs").getByRole("link", { name: "Tools", exact: true }).click();
  await expect(page).toHaveURL(/#\/quick$/);
  await page.getByRole("link", { name: "Attack routine", exact: true }).click();
  await setup(page, "0", "4", "3");
  await add(page, "Axe", "Ordinary", "Primary weapon");
  const expertise = byLabel(page, "Combat Expertise");
  await expertise.check();
  await expect(page.getByLabel("Dodge AC bonus")).toContainText("+1 dodge AC");
  await expect(page.locator(".attack-follow-up")).toContainText("+3 · 1d6 +4");
  await expertise.uncheck();
  await byLabel(page, "Base attack bonus (BAB)").fill("6");
  await expect(rows(page)).toHaveCount(2);
  await expect(rows(page).nth(0)).toContainText("+10 · 1d6 +4");
  // Both uses are in view, and the penalty is stated before the choice.
  await expect(use(page, "Roll 2 use", "Melee")).toBeChecked();
  await expect(use(page, "Roll 2 use", improvised)).toBeVisible();
  await use(page, "Roll 2 use", improvised).check();
  await expect(rows(page).nth(1)).toContainText("+0 · 1d6 +4");
  await page.getByLabel("Power Attack", { exact: true }).check();
  await page.getByLabel("Extra attack", { exact: true }).check();
  await expect(rows(page)).toHaveCount(3);
  await expect(use(page, "Roll 3 use", improvised)).toBeChecked();
  await expect(use(page, "Roll 2 use", "Melee")).toBeChecked();
  await expect(rows(page).nth(0)).toContainText("+8 · 1d6 +8");
  await expect(page.locator(".attack-follow-up")).toContainText("+8 · 1d6 +8");
  await expect(copied(page)).toContainText("Axe [Thrown, Improvised −4]");
  if (info.project.name === "chromium") {
    await captureWorksheet(page, "desktop-1280-attack-routine-light", "light", true);
  }
  const strength = byLabel(page, "STR modifier");
  await strength.press("Control+a");
  await strength.pressSequentially("-3");
  await expect(strength).toHaveValue("-3");
  await expect(rows(page).nth(0)).toContainText("+1 · 1d6 +1");
  await strength.fill("4");
  expect((await copied(page).innerText()).split("\n")).toHaveLength(3);

  const last = rows(page).nth(2);
  await last.locator(".attack-calculation > summary").click();
  await expect(last.getByText("Improvised throw", { exact: true })).toBeVisible();
  await last.locator(details("Rules")).click();
  await last.getByRole("link", { name: "Power Attack", exact: true }).click();
  await expect(page.getByRole("heading", { name: "Power Attack", level: 1 })).toBeVisible();
  await page.goBack();
  await expect(copied(page)).toContainText("Axe [Thrown, Improvised −4]");
  await expect(last.getByText("Improvised throw", { exact: true })).toBeVisible();
  await button(page, "Restore assignments").click();
  await expect(use(page, "Roll 3 use", "Melee")).toBeChecked();
  await expect(last.getByText("Power Attack", { exact: true }).first()).toBeVisible();

  await button(page, "Clear turn").click();
  await expect(rows(page)).toHaveCount(2);
  await expect(rows(page).nth(0)).toContainText("+10 · 1d6 +4");

  await page.evaluate(() => Object.defineProperty(navigator, "clipboard", { configurable: true, value: undefined }));
  await button(page, "Copy routine").click();
  await expect(page.getByText("Copy the text from the routine summary below.", { exact: true })).toBeVisible();
  await expect(copied(page)).toBeVisible();
  if (screenshotDir) {
    await page.addInitScript(() => {
      const observer = new MutationObserver(() => {
        if (document.querySelector(".attack-worksheet h1")) {
          performance.mark("attack-worksheet-ready");
          observer.disconnect();
        }
      });
      observer.observe(document, { childList: true, subtree: true });
    });
  }
  await page.reload();
  await expect(page.getByRole("heading", { name: "Attack routine", level: 1 })).toBeVisible();
  // The weapon in hand and the base values are saved. The turn is not.
  await expect(copied(page)).toHaveText("1. Axe [Melee] +10 (1d6 +4) · Primary\n2. Axe [Melee] +5 (1d6 +4) · Iterative");
  if (screenshotDir) {
    const initial = await page.locator(".attack-worksheet").evaluate((worksheet: HTMLElement) => {
      const walker = document.createTreeWalker(worksheet, NodeFilter.SHOW_ALL);
      let domNodes = 1;
      while (walker.nextNode()) domNodes += 1;
      return {
        width: innerWidth,
        renderedTextLength: worksheet.innerText.length,
        domNodes,
        readyMs: Math.round(performance.getEntriesByName("attack-worksheet-ready")[0].startTime),
      };
    });
    console.log(`Attack routine initial render (${info.project.name}) ${JSON.stringify(initial)}`);
  }
});

test("Weapon editor keeps a protected draft with keyboard focus and two hands side by side", async ({ page }, info) => {
  await setup(page, "6", "4", "3");
  await page.getByRole("combobox", { name: "Grip", exact: true }).selectOption({ label: "Two weapons" });
  await add(page, "Shared axe", "Thrown-capable", "Primary weapon");
  const primary = byLabel(page, "Primary weapon");
  const off = byLabel(page, "Off hand");
  await off.selectOption(await primary.inputValue());
  const mainBox = await primary.boundingBox();
  const offBox = await off.boundingBox();
  expect(mainBox).toBeTruthy();
  expect(offBox).toBeTruthy();
  expect(Math.abs(mainBox!.y - offBox!.y)).toBeLessThan(2);
  expect(offBox!.x).toBeGreaterThan(mainBox!.x);
  if (info.project.name === "mobile-chromium") {
    const labels = await page.locator(".attack-hands .attack-heading > span").evaluateAll((elements) =>
      elements.map((element) => {
        const { top, bottom } = element.getBoundingClientRect();
        return { top, bottom };
      }),
    );
    const primaryEdit = (await button(page, "Edit primary weapon").boundingBox())!;
    const offEdit = (await button(page, "Edit off-hand weapon").boundingBox())!;
    expect(labels).toHaveLength(2);
    expect(Math.abs(labels[0].top - labels[1].top)).toBeLessThan(2);
    expect(Math.abs(primaryEdit.y - offEdit.y)).toBeLessThan(2);
    expect(primaryEdit.y).toBeGreaterThanOrEqual(labels[0].bottom);
    expect(offEdit.y).toBeGreaterThanOrEqual(labels[1].bottom);
    await captureWorksheet(page, "mobile-390-two-weapons-dark", "dark");
  }

  const edit = button(page, "Edit off-hand weapon");
  const before = await copied(page).innerText();
  await edit.focus();
  await page.keyboard.press("Enter");
  await expect(editor(page).getByLabel("Weapon name")).toBeFocused();
  await expect(editor(page).getByText("Used in 3 rolls. Saving updates all uses.")).toBeVisible();
  await expect(editor(page).getByText("This edit opened from the off hand.")).toBeVisible();
  await editor(page).getByLabel("Enhancement").fill("3");
  await expect(copied(page)).toHaveText(before);
  await page.keyboard.press("Escape");
  await expect(editor(page)).toBeHidden();
  await expect(edit).toBeFocused();
  await expect(copied(page)).toHaveText(before);

  if (info.project.name === "mobile-chromium") await edit.tap();
  else await edit.click();
  await editor(page).getByLabel("Weapon type").selectOption({ label: "Composite bow" });
  const rating = editor(page).getByLabel("STR dmg cap");
  await expect(rating).toHaveAccessibleDescription("Enter the bow’s printed rating, such as +2.");
  await rating.fill("2");
  const abilities = editor(page).locator(details("Ability modifiers"));
  await abilities.click();
  await expect(editor(page).getByRole("combobox", { name: "Attack uses" }).locator("option")).toHaveText(["Auto", "STR", "DEX", "None"]);
  await abilities.click();
  await expect(editor(page).getByLabel("Weapon preview")).toContainText("1d6 +2");
  await expect(editor(page).getByText("Composite bow caps STR damage at its rating.")).toBeVisible();
  await editor(page).getByLabel("Weapon type").selectOption({ label: "Crossbow" });
  await expect(editor(page).getByLabel("STR dmg cap")).toBeHidden();
  await editor(page).getByLabel("Weapon type").selectOption({ label: "Composite bow" });
  await expect(editor(page).getByLabel("STR dmg cap")).toHaveValue("0");

  await rating.fill("2");
  const focusClearsRatingHelp = await rating.evaluate((input) => {
    const help = document.getElementById(input.getAttribute("aria-describedby") ?? "");
    const style = getComputedStyle(input);
    const outlineWidth = parseFloat(style.outlineWidth);
    const outlineOffset = parseFloat(style.outlineOffset);
    return help !== null && outlineWidth > 0
      && help.getBoundingClientRect().top > input.getBoundingClientRect().bottom + outlineWidth + outlineOffset;
  });
  expect(focusClearsRatingHelp).toBeTruthy();
  for (const [colorScheme, border] of [
    ["light", "rgb(133, 122, 109)"],
    ["dark", "rgb(133, 122, 110)"],
  ] as const) {
    await page.emulateMedia({ colorScheme });
    await expect(rating).toHaveCSS("border-top-color", border);
    await expect(editor(page).getByRole("combobox", { name: "Weapon type" })).toHaveCSS("border-top-color", border);
    if (screenshotDir) await page.screenshot({ path: `${screenshotDir}/${info.project.name}-weapon-editor-${colorScheme}.png` });
  }
  await page.setViewportSize({ width: 320, height: 430 });
  await page.evaluate(() => document.documentElement.style.fontSize = "150%");
  await expect(button(page, "Cancel")).toBeInViewport();
  await expect(button(page, "Save changes")).toBeInViewport();
  const fits = await editor(page).evaluate((dialog) => dialog.scrollWidth <= dialog.clientWidth
    && document.documentElement.scrollWidth <= window.innerWidth);
  expect(fits).toBeTruthy();
  await button(page, "Save changes").focus();
  await page.keyboard.press("Tab");
  // Browsers may put focus on browser chrome on the first Tab after the last element.
  if (!await editor(page).evaluate((dialog) => dialog.contains(document.activeElement))) {
    await page.keyboard.press("Tab");
  }
  expect(await editor(page).evaluate((dialog) => dialog.contains(document.activeElement))).toBeTruthy();
  await button(page, "Cancel").click();
  await expect(edit).toBeFocused();
  await expect(copied(page)).toHaveText(before);

  await edit.click();
  await editor(page).getByLabel("Enhancement").fill("2");
  await button(page, "Save changes").click();
  await expect(edit).toBeFocused();
  expect((await copied(page).innerText()).match(/1d6 \+\d+/g)).toHaveLength(3);
  expect(await copied(page).innerText()).not.toBe(before);

  await edit.click();
  await button(page, "Duplicate").click();
  await editor(page).getByLabel("Weapon name").fill("Copy");
  await editor(page).getByLabel("Assign on save").selectOption({ label: "Off hand" });
  await button(page, "Save weapon").click();
  await expect(copied(page)).toContainText("Copy [Thrown]");
  await expect(copied(page)).toContainText("Shared axe [Thrown]");
  await edit.click();
  await button(page, "Remove weapon").click();
  await expect(button(page, "Remove and leave gaps")).toBeFocused();
  await button(page, "Remove and leave gaps").click();
  await expect(off).toHaveValue("removed");
  await expect(copied(page)).toContainText("Choose a weapon");
  await expect(button(page, "Add weapon")).toBeFocused();
});

test("Rapid Shot stays ranged and Manyshot requires a bow projectile on the first roll", async ({ page }, info) => {
  await setup(page, "6", "4", "4");
  await add(page, "Bow", "Bow", "Primary weapon");
  await button(page, "Edit primary weapon").click();
  await editor(page).locator(details("Other bonuses")).click();
  await button(page, "Add extra damage").click();
  await editor(page).getByLabel("Extra damage", { exact: true }).fill("2d6 precision");
  await editor(page).getByLabel("When it applies").selectOption({ label: "Once per roll" });
  await button(page, "Save changes").click();
  await add(page, "Crossbow", "Crossbow", "Keep current assignments");
  await add(page, "Axe", "Ordinary", "Keep current assignments");
  const rapidShot = page.getByLabel("Rapid Shot", { exact: false });
  const manyshot = page.getByLabel("Manyshot", { exact: false });
  const primary = byLabel(page, "Primary weapon");
  const bow = await primary.inputValue();
  await rapidShot.check();
  await manyshot.check();
  await page.getByLabel("Extra attack", { exact: true }).check();
  await byLabel(page, "Attack adjustment").fill("1");
  await expect(rows(page)).toHaveCount(4);
  await expect(rows(page).first()).toContainText("+9 · 2 × (1d6) + 2d6 precision (once per roll)");
  await expect(rows(page).last()).toContainText("+4 · 1d6");
  const rapid = rows(page).filter({ has: page.locator(".attack-role", { hasText: /^Rapid Shot$/ }) });
  await rapid.getByLabel(/^Roll \d weapon$/).selectOption({ label: "Axe · 1d6 · Ordinary" });
  // One possible use is no choice.
  await expect(rapid.locator(".attack-use")).toHaveText(improvised);
  await expect(rapid.getByRole("radio")).toHaveCount(0);
  await byLabel(page, "Roll 1 weapon").selectOption({ label: "Crossbow · 1d6 · Crossbow" });
  await expect(manyshot).toBeDisabled();
  await expect(manyshot).not.toBeChecked();
  await expect(rows(page).first()).not.toContainText("2 ×");
  await byLabel(page, "Roll 1 weapon").selectOption({ label: "Axe · 1d6 · Ordinary" });
  await expect(manyshot).toBeDisabled();
  await expect(rows(page).nth(1)).toContainText("Bow");
  await expect(copied(page)).not.toContainText("2 ×");
  await button(page, "Restore assignments").click();
  await expect(manyshot).toBeChecked();
  await expect(rows(page).first()).toContainText("2 ×");

  await primary.selectOption({ label: "Axe · 1d6 · Ordinary" });
  await expect(rapidShot).toBeDisabled();
  await expect(rapidShot).not.toBeChecked();
  await expect(rows(page)).toHaveCount(3);
  if (info.project.name === "chromium") {
    await captureWorksheet(page, "desktop-1280-unavailable-combat-options-dark", "dark");
  }
  await primary.selectOption(bow);
  await expect(rapidShot).toBeChecked();
  await expect(rows(page)).toHaveCount(4);

  await button(page, "Edit primary weapon").click();
  await editor(page).getByLabel("Weapon type").selectOption({ label: "Crossbow" });
  await button(page, "Save changes").click();
  await expect(manyshot).toBeDisabled();
  await expect(manyshot).not.toBeChecked();
  await expect(rows(page).first()).not.toContainText("2 ×");
  await button(page, "Edit primary weapon").click();
  await editor(page).getByLabel("Weapon type").selectOption({ label: "Composite bow" });
  await button(page, "Save changes").click();
  await expect(manyshot).toBeChecked();
  await expect(rows(page).first()).toContainText("2 ×");

  // An explicit projectile choice can outlive an edit to the assigned profile.
  await rapid.getByLabel(/^Roll \d weapon$/).selectOption({ label: "Crossbow · 1d6 · Crossbow" });
  await expect(rapid.getByRole("radio", { name: "Projectile", exact: true })).toBeChecked();
  await rapid.getByRole("radio", { name: improvised, exact: true }).check();
  await rapid.getByRole("radio", { name: "Projectile", exact: true }).check();
  await rapid.locator(".attack-calculation > summary").click();
  await rapid.getByRole("button", { name: "Edit weapon", exact: true }).click();
  await editor(page).getByLabel("Weapon type").selectOption({ label: "Ordinary" });
  await button(page, "Save changes").click();
  await expect(rapid.locator(".attack-use")).toHaveText(improvised);
  await expect(copied(page)).toContainText("Crossbow [Thrown, Improvised −4]");
});

test("Bow STR limits agree in the editor preview, roll breakdown, and copy", async ({ page }) => {
  await setup(page, "6", "4", "3");
  await add(page, "Bow", "Bow", "Primary weapon");
  const first = rows(page).first();
  const calculation = first.locator(".attack-calculation");
  await calculation.locator("summary").first().click();

  for (const [type, ability, str, attack, damage, dice] of [
    ["Bow", "Auto", "4", "+9", "+0", "1d6"],
    ["Bow", "STR", "4", "+9", "+0", "1d6"],
    ["Bow", "STR", "-3", "+9", "-3", "1d6 -3"],
    ["Composite bow", "Auto", "4", "+9", "+2", "1d6 +2"],
    ["Composite bow", "STR", "4", "+9", "+2", "1d6 +2"],
    ["Composite bow", "STR", "1", "+7", "+1", "1d6 +1"],
    ["Composite bow", "STR", "-3", "+7", "-3", "1d6 -3"],
  ] as const) {
    await byLabel(page, "STR modifier").fill(str);
    await button(page, "Edit primary weapon").click();
    await editor(page).getByLabel("Weapon type").selectOption({ label: type });
    if (type === "Composite bow") await editor(page).getByLabel("STR dmg cap").fill("2");
    await editor(page).locator(details("Ability modifiers")).click();
    await editor(page).getByLabel("Damage uses").selectOption({ label: ability });
    const headline = `${attack} · ${dice}`;
    await expect(editor(page).getByLabel("Weapon preview")).toHaveText(headline);
    await button(page, "Save changes").click();

    await expect(calculation.locator("summary strong").first()).toHaveText(headline);
    const term = type === "Bow" ? "Bow STR (penalty only)" : "Composite STR (rating cap)";
    await expect(first.getByText(term, { exact: true }).locator("..").locator("dd")).toHaveText(damage);
    if (attack === "+7") {
      await expect(first.getByText("Below composite STR rating", { exact: true }).locator("..").locator("dd")).toHaveText("-2");
    }
    await expect(copied(page)).toContainText(`1. Bow [Projectile] ${attack} (${dice}) · Primary`);
  }
});

test("Changing weapon family resets scaling for every use", async ({ page }) => {
  await setup(page, "6", "4", "3");
  await add(page, "Bow", "Bow", "Primary weapon");
  await button(page, "Edit primary weapon").click();
  const dialog = editor(page);
  await dialog.locator(details("Ability modifiers")).click();
  const scaling = dialog.getByLabel("Damage scaling");
  await scaling.selectOption({ label: "Half" });
  await use(page, "Default use", "Melee").check();
  await scaling.selectOption({ label: "1½ ×" });
  await expect(dialog.getByLabel("Weapon preview")).toHaveText("+10 · 1d6 +6");
  await use(page, "Default use", improvised).check();
  await scaling.selectOption({ label: "Half" });
  await expect(dialog.getByLabel("Weapon preview")).toHaveText("+5 · 1d6 +2");

  await dialog.getByLabel("Weapon type").selectOption({ label: "Composite bow" });
  await dialog.getByLabel("STR dmg cap").fill("2");
  await expect(scaling.locator("option:checked")).toHaveText("Auto");
  await expect(dialog.getByLabel("Weapon preview")).toHaveText("+9 · 1d6 +2");
  await use(page, "Default use", "Melee").check();
  await expect(scaling.locator("option:checked")).toHaveText("Auto");
  await expect(dialog.getByLabel("Weapon preview")).toHaveText("+10 · 1d6 +4");
  await use(page, "Default use", improvised).check();
  await expect(scaling.locator("option:checked")).toHaveText("Auto");
  await expect(dialog.getByLabel("Weapon preview")).toHaveText("+5 · 1d6 +4");
  await button(page, "Save changes").click();
  await expect(copied(page)).toContainText("1. Bow [Thrown, Improvised −4] +5 (1d6 +4)");
});

test("Named off-hand rolls receive off-hand modifiers in both Flurry routines", async ({ page }) => {
  await setup(page, "6", "4", "3");
  await add(page, "Staff", "Monk weapon", "Primary weapon");
  await page.locator(details("Exceptions and weapon profiles")).click();
  for (const [index, hand, name, attack, damage] of [
    [1, "Primary hand", "Primary training", "1", "2"],
    [2, "Off hand", "Off-hand training", "3", "5"],
  ] as const) {
    await button(page, "Add hand or weapon modifier").click();
    const modifier = page.getByRole("group", { name: `Scoped modifier ${index}` });
    await modifier.getByLabel("Applies to").selectOption({ label: hand });
    await modifier.getByLabel("Modifier name").fill(name);
    await modifier.getByLabel("Modifier attack").fill(attack);
    await modifier.getByLabel("Modifier damage").fill(damage);
  }
  for (const [routine, primary, off] of [
    ["Flurry · Original monk", "+5", "+7"],
    ["Flurry · Unchained monk", "+7", "+9"],
  ] as const) {
    await selectBox(page, "Routine").selectOption({ label: routine });
    await byLabel(page, "Monk level").fill("3");
    await selectBox(page, "Grip").selectOption({ label: "Two-handed" });
    await byLabel(page, "Power Attack").check();
    await button(page, "Add named attack").click();
    const named = page.getByRole("group", { name: "Named attack 1" });
    const hand = named.getByRole("combobox", { name: "Hand", exact: true });
    await named.getByLabel("Attack name").fill("Named strike");
    await named.getByLabel("Named attack 1 weapon").selectOption({ label: "Staff · 1d6 · Monk weapon" });
    await expect(hand).toBeVisible();
    await hand.selectOption({ label: "Off hand" });

    const roll = rows(page).filter({ hasText: "Additional attack" });
    await expect(rows(page).first().locator("summary strong").first()).toHaveText(`${primary} · 1d6 +9`);
    await expect(roll.locator("summary strong").first()).toHaveText(`${off} · 1d6 +12`);
    await roll.locator(".attack-calculation > summary").click();
    await expect(roll.locator("dt").filter({ hasText: /^Off-hand training$/ })).toHaveCount(2);
    await expect(roll.locator("dt").filter({ hasText: /^Primary training$/ })).toHaveCount(0);
    await expect(copied(page)).toContainText(`Named strike · Staff [Melee] ${off} (1d6 +12)`);

    await hand.selectOption({ label: "Primary" });
    await expect(roll.locator("summary strong").first()).toHaveText(`${primary} · 1d6 +9`);
    await expect(roll.locator("dt").filter({ hasText: /^Primary training$/ })).toHaveCount(2);
  }
});

test("Extra damage rows, natural attacks, focus preservation, and 200% mobile layout", async ({ page }) => {
  await setup(page, "11", "4", "3");
  await add(page, "Bite", "Ordinary", "Primary weapon");
  await add(page, "Wing", "Ordinary", "Keep current assignments");

  // Extra damage add/remove keeps stable IDs, wraps in fieldsets, and moves focus without panicking.
  await button(page, "Edit primary weapon").click();
  await editor(page).locator(details("Other bonuses")).click();
  await button(page, "Add extra damage").click();
  await button(page, "Add extra damage").click();
  const extraGroup1 = editor(page).getByRole("group", { name: "Extra damage 1" });
  const extraGroup2 = editor(page).getByRole("group", { name: "Extra damage 2" });
  await extraGroup1.getByLabel("Extra damage", { exact: true }).fill("1d6 fire");
  await extraGroup2.getByLabel("Extra damage", { exact: true }).fill("1d6 acid");
  await button(page, "Remove extra damage 1").click();
  await expect(editor(page).getByRole("group", { name: /^Extra damage \d+$/ })).toHaveCount(1);
  await expect(extraGroup1.getByLabel("Extra damage", { exact: true })).toHaveValue("1d6 acid");
  await expect(button(page, "Remove extra damage 1")).toBeFocused();
  await button(page, "Remove extra damage 1").click();
  await expect(button(page, "Add extra damage")).toBeFocused();
  await button(page, "Save changes").click();

  // Natural attacks have no iterative attacks. With a weapon they are secondary, and fewer.
  await selectBox(page, "Routine").selectOption({ label: "Full attack · Natural attacks" });
  await expect(rows(page)).toHaveCount(1);
  const exceptions = page.locator(details("Exceptions and weapon profiles"));
  await exceptions.click();
  await page.locator(details("Weapon profiles")).last().click();
  await button(page, "Edit Wing").click();
  await editor(page).locator(details("Weapon traits")).click();
  await editor(page).getByLabel("Natural attack", { exact: true }).check();
  await editor(page).getByLabel("Attacks", { exact: true }).fill("2");
  await editor(page).getByLabel("Attacks with a weapon in hand").fill("1");
  await button(page, "Save changes").click();
  await expect(rows(page)).toHaveCount(2);
  await expect(rows(page).nth(1)).toContainText("+15 · 1d6 +4");
  await selectBox(page, "Routine").selectOption({ label: "Full attack" });
  await expect(rows(page)).toHaveCount(3);
  await byLabel(page, "Natural attacks too").check();
  await expect(rows(page)).toHaveCount(4);
  await expect(rows(page).last()).toContainText("Secondary natural");
  await expect(rows(page).last()).toContainText("+10 · 1d6 +2");
  // Haste is one more roll and +1 on each. An extra attack does not add to it.
  await byLabel(page, "Haste").check();
  await expect(rows(page)).toHaveCount(5);
  await expect(rows(page).last()).toContainText("+11 · 1d6 +2");
  await expect(byLabel(page, "Extra attack")).toHaveAccessibleDescription("Does not add to haste.");

  // Named attack & scoped modifier disambiguation and focus preservation.
  await button(page, "Add named attack").click();
  await button(page, "Add named attack").click();
  await expect(page.getByRole("group", { name: "Named attack 2" })).toBeVisible();
  await button(page, "Remove named attack 1").click();
  await expect(button(page, "Remove named attack 1")).toBeFocused();
  await button(page, "Remove named attack 1").click();
  await expect(button(page, "Add named attack")).toBeFocused();

  await button(page, "Add hand or weapon modifier").click();
  await button(page, "Add hand or weapon modifier").click();
  await expect(page.getByRole("group", { name: "Scoped modifier 2" })).toBeVisible();
  await button(page, "Remove scoped modifier 1").click();
  await expect(button(page, "Remove scoped modifier 1")).toBeFocused();
  await button(page, "Remove scoped modifier 1").click();
  await expect(button(page, "Add hand or weapon modifier")).toBeFocused();

  // Spell Combat allows secondary natural attacks when active.
  await selectBox(page, "Routine").selectOption({ label: "Spell Combat" });
  await expect(rows(page)).toHaveCount(5);

  // Mobile 320px and 390px at 200% text enlargement have no horizontal overflow.
  await selectBox(page, "Routine").selectOption({ label: "Full attack" });
  await selectBox(page, "Grip").selectOption({ label: "Two weapons" });
  await rows(page).first().locator(".attack-calculation > summary").click();
  await page.evaluate(() => { document.documentElement.style.fontSize = "200%"; });
  for (const width of [320, 390]) {
    await page.setViewportSize({ width, height: 844 });
    const overflow = await page.evaluate(() => ({
      scrollWidth: document.documentElement.scrollWidth,
      clientWidth: document.documentElement.clientWidth,
    }));
    expect(overflow.scrollWidth, `overflow at ${width}px @ 200%`).toBeLessThanOrEqual(overflow.clientWidth);
  }
  await page.evaluate(() => { document.documentElement.style.fontSize = ""; });

  // Reset worksheet links confirmation with aria-controls and restores focus after confirm.
  const baseSummary = page.locator(details("Base values"));
  const baseValues = baseSummary.locator("..");
  await baseSummary.click();
  await expect(baseValues).toHaveJSProperty("open", false);
  const reset = button(page, "Reset worksheet");
  await expect(reset).toHaveAttribute("aria-controls", "attack-reset-confirm");
  await reset.click();
  await button(page, "Clear worksheet and weapons").click();
  await expect(baseValues).toHaveJSProperty("open", true);
  await expect(reset).toBeFocused();
  await expect(copied(page)).toContainText("Choose a weapon");
});

test("The result line stays in view while an option changes, covers no control, and is announced once", async ({ page }) => {
  await setup(page, "11", "4", "3");
  await add(page, "Longsword", "Ordinary", "Primary weapon");
  // The mobile project starts narrow. On a wide screen the rolls stand beside the options and show it.
  await page.setViewportSize({ width: 1280, height: 720 });
  await expect(result(page)).toBeHidden();
  const said = page.locator("#attack-announcement");
  await expect(said).toHaveText("Attack +15/+10/+5, damage 1d6 +4");
  await page.evaluate(() => {
    const log: string[] = [];
    (window as any).attackAnnouncements = log;
    const region = document.getElementById("attack-announcement")!;
    new MutationObserver(() => log.push(region.textContent!)).observe(region, { childList: true, characterData: true, subtree: true });
  });
  const announced = () => page.evaluate(() => (window as any).attackAnnouncements as string[]);

  // WebKit scrolls to the focused control after the call returns.
  const focusAndSettle = async (control: Locator) => {
    await control.focus();
    await expect(control).toBeInViewport();
    let last = NaN;
    await expect.poll(async () => {
      const [was, now] = [last, await page.evaluate(() => new Promise<number>((done) => {
        requestAnimationFrame(() => requestAnimationFrame(() => done(window.scrollY)));
      }))];
      last = now;
      return now === was;
    }).toBe(true);
  };
  const power = byLabel(page, "Power Attack");
  for (const { width, height, text } of [
    { width: 390, height: 844, text: "" },
    { width: 320, height: 640, text: "" },
    { width: 320, height: 640, text: "200%" },
    { width: 844, height: 390, text: "" },
  ]) {
    const at = `${width}x${height} ${text}`;
    await page.setViewportSize({ width, height });
    await page.evaluate((size) => { document.documentElement.style.fontSize = size; }, text);
    await expect(result(page)).toHaveText("+15/+10/+5 1d6 +4");
    // A control that already has the focus would not scroll.
    await page.evaluate(() => { (document.activeElement as HTMLElement).blur(); window.scrollTo(0, 0); });
    for (const control of [power, byLabel(page, "Attack adjustment"), byLabel(page, "Extra attack"), button(page, "Clear turn")]) {
      await focusAndSettle(control);
      const [bar, box, nav] = await Promise.all([
        result(page).boundingBox(), control.boundingBox(),
        page.getByRole("navigation", { name: "Primary" }).boundingBox(),
      ]);
      const onScreen = nav!.y > height / 2 ? nav!.y : height;
      expect(bar!.y, `line below the top edge at ${at}`).toBeGreaterThanOrEqual(-1);
      expect(bar!.y + bar!.height, `line on screen at ${at}`).toBeLessThanOrEqual(onScreen);
      const clear = box!.y >= bar!.y + bar!.height - 1 || box!.y + box!.height <= bar!.y + 1;
      expect(clear, `line clear of the control at ${at}`).toBe(true);
    }
    await focusAndSettle(power);
    const before = await page.evaluate(() => window.scrollY);
    await page.keyboard.press("Space");
    await expect(result(page)).toHaveText("+12/+7/+2 1d6 +10");
    await expect(result(page)).toBeInViewport({ ratio: 0.99 });
    await expect(power).toBeFocused();
    expect(await page.evaluate(() => window.scrollY), `scroll at ${at}`).toBe(before);
    const clipped = await result(page).locator("strong, span").evaluateAll((parts) => parts.some((el) => el.scrollWidth > el.clientWidth + 1));
    expect(clipped, `attack and damage whole at ${at}`).toBe(false);
    await page.keyboard.press("Space");
    await expect(result(page)).toHaveText("+15/+10/+5 1d6 +4");
  }
  await page.evaluate(() => { document.documentElement.style.fontSize = ""; });
  await page.setViewportSize({ width: 390, height: 844 });

  // Typing two digits is one announcement, and there is none for a change that is taken back.
  await page.waitForTimeout(1200);
  const earlier = (await announced()).length;
  await byLabel(page, "Damage adjustment").fill("");
  await byLabel(page, "Damage adjustment").pressSequentially("12", { delay: 60 });
  await expect(said).toHaveText("Attack +15/+10/+5, damage 1d6 +16");
  expect((await announced()).length).toBe(earlier + 1);

  // The line leaves where the rolls begin.
  await rows(page).last().scrollIntoViewIfNeeded();
  await button(page, "Copy routine").scrollIntoViewIfNeeded();
  await expect(result(page)).not.toBeInViewport();
});

// #977: the line under the masthead was cut at 390 px and left out the rolls without a weapon.
test("The result line is whole on a phone, and a roll without a weapon is a dash", async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 });
  await setup(page, "20", "5", "2");
  const [bab, str] = [await byLabel(page, "Base attack bonus (BAB)").boundingBox(), await byLabel(page, "STR modifier").boundingBox()];
  expect(str!.x, "BAB and STR side by side").toBeGreaterThan(bab!.x);
  expect(Math.abs(str!.y - bab!.y), "fields of one row on one line").toBeLessThan(1);

  await add(page, "Longsword", "Ordinary", "Primary weapon");
  await selectBox(page, "Grip").selectOption({ label: "Two weapons" });
  await selectBox(page, "Two-weapon feats").selectOption({ label: "Greater TWF" });
  // The empty off hand takes the new weapon. The closed traits say that it is not light.
  await button(page, "Add weapon").click();
  await expect(editor(page).getByLabel("Assign on save")).toHaveValue("off");
  await expect(editor(page).locator(details("Weapon traits"))).toContainText("One-handed");
  await editor(page).getByLabel("Weapon name").fill("Short sword");
  const damage = editor(page).getByLabel("Base damage");
  await damage.fill("banana");
  await expect(damage).toHaveAccessibleDescription("Usually dice or a number, such as 1d6.");
  await damage.fill("1d4");
  await expect(damage).toHaveAccessibleDescription("");
  await editor(page).getByLabel("Critical range and multiplier (optional)").fill("19–20/×2");
  await button(page, "Save weapon").click();
  await expect(copied(page)).toContainText("Short sword");
  await byLabel(page, "Extra attack").check();
  await byLabel(page, "Power Attack").check();

  const bonuses = async () => (await result(page).locator("strong").innerText()).split("/");
  await expect(rows(page)).toHaveCount(8);
  expect(await bonuses()).toHaveLength(8);
  await expect(result(page)).toContainText("(roll 1)");
  const cut = await result(page).evaluate((line) => [line, ...line.children].some((el) => el.scrollWidth > el.clientWidth + 1));
  expect(cut, "nothing of the result is cut").toBe(false);

  await button(page, "Edit primary weapon").click();
  await button(page, "Remove weapon").click();
  await button(page, "Remove and leave gaps").click();
  await expect(result(page)).toContainText("—");
  const left = await bonuses();
  expect(left).toHaveLength(8);
  expect(left.filter((bonus) => bonus === "—")).toHaveLength(5);
});

// #967 and #977.
test("The totals leave out what a condition adds, and a stale message or a moved button does not mislead", async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 });
  await setup(page, "11", "5", "2");
  await add(page, "Greatsword", "Ordinary", "Primary weapon");
  await button(page, "Edit primary weapon").click();
  await editor(page).getByLabel("Critical range and multiplier (optional)").fill("19-20/x2");
  await editor(page).locator(details("Weapon traits")).click();
  await editor(page).getByLabel("Profile handedness").selectOption({ label: "Two-handed" });
  await button(page, "Save changes").click();
  const first = rows(page).first().locator(".attack-calculation > summary strong");
  const gripNote = page.getByText("Two-handed weapon in a One-handed grip", { exact: false });
  await expect(gripNote).toBeVisible();
  await expect(first).toHaveText("+16 · 1d6 +5 · 19-20/x2");
  await expect(byLabel(page, "Deadly Aim")).toBeDisabled();
  await expect(byLabel(page, "Deadly Aim")).toHaveAccessibleDescription("Requires a ranged roll.");

  // The message is about the text that was copied, so it goes when the text changes.
  await page.evaluate(() => Object.defineProperty(navigator, "clipboard", {
    configurable: true, value: { writeText: async () => {} },
  }));
  await button(page, "Copy routine").click();
  await expect(page.getByText("Routine copied.")).toBeVisible();
  await selectBox(page, "Grip").selectOption({ label: "Two-handed" });
  await expect(page.getByText("Routine copied.")).toHaveCount(0);
  await expect(gripNote).toHaveCount(0);

  await use(page, "Roll 1 use", improvised).check();
  await expect(rows(page).filter({ hasText: "Primary" }).first()).toContainText("1d6 +5 · ×2");
  await expect(byLabel(page, "Deadly Aim")).toBeEnabled();
  await button(page, "Restore assignments").click();

  await page.locator(details("Exceptions and weapon profiles")).click();
  await button(page, "Add hand or weapon modifier").click();
  const modifier = page.getByRole("group", { name: "Scoped modifier 1" });
  await modifier.getByLabel("Modifier name").fill("Smite");
  await modifier.getByLabel("Modifier attack").fill("4");
  await modifier.getByLabel("Modifier damage").fill("3");
  await modifier.getByLabel("Extra damage").fill("1d6");
  await modifier.getByLabel("When it applies").selectOption({ label: "Conditional" });
  await expect(first).toHaveText("+16, +4 Smite (conditional) · 1d6 +7 +3 Smite (conditional) + 1d6 Smite (conditional) · 19-20/x2");
  await expect(result(page)).toContainText("+16/+11/+6, +4 Smite (conditional)");

  // The modifier goes from above the button, and the button stays under the finger.
  const clear = button(page, "Clear turn");
  await clear.evaluate((el) => el.scrollIntoView({ block: "center" }));
  const before = (await clear.boundingBox())!.y;
  await clear.click();
  await expect(modifier).toHaveCount(0);
  await expect.poll(async () => Math.abs((await clear.boundingBox())!.y - before)).toBeLessThan(2);

  const reset = button(page, "Reset worksheet");
  await reset.click();
  await button(page, "Cancel").click();
  await expect(button(page, "Clear worksheet and weapons")).toBeHidden();
  await expect(reset).toBeFocused();
  await expect(copied(page)).toContainText("Greatsword");
});

// #968: a tap put the caret behind the 0, so `-2` became `0-2` and changed nothing.
test("Typing into a tapped number field replaces its value, and a second tap places the caret", async ({ page }, info) => {
  const tap = (field: Locator) => info.project.name === "mobile-chromium" ? field.tap() : field.click();
  await setup(page, "6", "4", "3");
  await add(page, "Bow", "Composite bow", "Primary weapon");
  const adjustment = byLabel(page, "Attack adjustment");
  await tap(adjustment);
  await page.keyboard.type("-2");
  await expect(adjustment).toHaveValue("-2");
  await expect(rows(page).first()).toContainText("+7 · 1d6");
  // Not a double tap, which selects the number.
  await page.waitForTimeout(600);
  await tap(adjustment);
  await page.keyboard.press("End");
  await page.keyboard.type("5");
  await expect(adjustment).toHaveValue("-25");
  // Text that is no number leaves the last number.
  await page.keyboard.type("-");
  await page.keyboard.press("Tab");
  await expect(adjustment).toHaveValue("-25");
  await page.keyboard.type("3");
  await expect(byLabel(page, "Damage adjustment")).toHaveValue("3");

  await button(page, "Edit primary weapon").click();
  const cap = editor(page).getByLabel("STR dmg cap");
  await tap(cap);
  await page.keyboard.type("+2");
  await expect(cap).toHaveValue("2");
  await expect(editor(page).getByLabel("Weapon preview")).toContainText("1d6 +5");
  await button(page, "Cancel").click();
});

test("Saved weapons survive a reload and a library update, and one tab never overwrites another", async ({ page, context, server }) => {
  test.setTimeout(240_000);
  await setup(page, "6", "4", "3");
  await add(page, "Axe", "Thrown-capable", "Primary weapon");
  await button(page, "Edit primary weapon").click();
  await use(page, "Default use", "Thrown").check();
  await button(page, "Save changes").click();
  await add(page, "Bow", "Bow", "Keep current assignments");
  const saved = () => page.evaluate(() => new Promise<string | null>((resolve, reject) => {
    const open = indexedDB.open("cast-iron");
    open.onerror = () => reject(open.error);
    open.onsuccess = () => {
      const get = open.result.transaction("meta").objectStore("meta").get("attack_routine_weapons");
      get.onsuccess = () => { open.result.close(); resolve(get.result ?? null); };
    };
  }));
  await expect.poll(async () => JSON.parse((await saved())!).characters[0].weapons.length).toBe(2);
  const { version, characters } = JSON.parse((await saved())!);
  expect([version, characters[0].values.bab, characters[0].values.strength]).toEqual([2, 6, 4]);

  await page.reload();
  await expect(copied(page)).toContainText("1. Axe [Thrown]");
  await expect(byLabel(page, "Primary weapon").locator("option")).toContainText(["Choose a weapon", "Removed weapon", "Axe", "Bow"]);

  // Another tab adds a weapon. This tab's next change is refused, and Retry loads the other tab's.
  const other = await context.newPage();
  await other.goto("#/quick/attack-routine");
  await add(other, "Club", "Ordinary", "Keep current assignments");
  await expect.poll(async () => (await saved())!.includes("Club")).toBe(true);
  await add(page, "Dagger", "Ordinary", "Keep current assignments");
  await expect(page.getByRole("alert").filter({ hasText: "changed in another tab" })).toBeVisible();
  await expect(button(page, "Add weapon")).toBeDisabled();
  expect((await saved())!).not.toContain("Dagger");
  await button(page, "Retry").click();
  await expect(button(page, "Add weapon")).toBeEnabled();
  await expect(byLabel(page, "Primary weapon")).toContainText("Club");
  await expect(byLabel(page, "Primary weapon")).not.toContainText("Dagger");
  await other.close();

  const replacement = buildUpdatedLibrary("ATTACK-UPDATE");
  try {
    await server.overlay(replacement.dir);
    await context.setOffline(false);
    await page.goto("#/settings");
    await button(page, "Check now").click();
    await button(page, "Download library update").click();
    await expect.poll(async () => (await activeLibrary(page))?.content_version, { timeout: 120_000 }).toBe(replacement.version);
    await context.setOffline(true);
    await page.goto("#/quick/attack-routine");
    await page.reload();
    await expect(copied(page)).toContainText("1. Axe [Thrown]");
    await expect(byLabel(page, "Primary weapon")).toContainText("Club");
  } finally {
    replacement.cleanup();
  }

  // The reader clears them, after a question.
  await button(page, "Reset worksheet").click();
  await expect(page.getByText("Clear the worksheet and delete all saved weapons and base values? You cannot undo this.")).toBeVisible();
  await button(page, "Clear worksheet and weapons").click();
  await expect.poll(async () => JSON.parse((await saved())!).characters[0].weapons).toEqual([]);
  await page.reload();
  await expect(copied(page)).toContainText("Choose a weapon");
});

test("Saved weapons of version 1.0 open, and data that cannot be read is kept until the reader deletes it", async ({ page }) => {
  const newer = JSON.stringify({ version: 9, weapons: [{ name: "Future blade" }] });
  const record = (value?: string) => page.evaluate((next) => new Promise<string | null>((resolve, reject) => {
    const open = indexedDB.open("cast-iron");
    open.onerror = () => reject(open.error);
    open.onsuccess = () => {
      const tx = open.result.transaction("meta", "readwrite");
      const store = tx.objectStore("meta");
      if (next !== undefined) store.put(next, "attack_routine_weapons");
      const get = store.get("attack_routine_weapons");
      tx.oncomplete = () => { open.result.close(); resolve(get.result ?? null); };
    };
  }), value);
  // What version 1.0.0 stored.
  const first = JSON.stringify({ version: 1, last_id: 3, weapons: [
    { id: 3, profile: { name: "Old sword", base: "1d8", crit: "19-20/x2", enhancement: 1 } },
  ] });
  await record(first);
  await page.reload();
  await expect(copied(page)).toContainText("1. Old sword [Melee] +1 (1d8 +1 · 19-20/x2)");
  // It is written in the new form with the first change.
  expect(await record()).toBe(first);
  await byLabel(page, "STR modifier").fill("2");
  await expect.poll(async () => JSON.parse((await record())!).characters?.[0].values.strength).toBe(2);
  expect(JSON.parse((await record())!).characters[0].weapons[0].profile.name).toBe("Old sword");
  await record(newer);
  await page.reload();
  await expect(page.getByRole("heading", { name: "Your saved characters can't be read" })).toBeVisible();
  await expect(page.getByRole("region", { name: "Worksheet", exact: true })).toBeHidden();
  await page.getByText("Details for a bug report").click();
  await expect(page.locator(".recovery-details")).toContainText("Future blade");
  expect(await record()).toBe(newer);

  await button(page, "Delete saved characters").click();
  await button(page, "Delete characters").click();
  await expect(button(page, "Add weapon")).toBeFocused();
  await expect(page.getByRole("heading", { name: "Your saved characters can't be read" })).toHaveCount(0);
  await add(page, "Axe", "Ordinary", "Primary weapon");
  await expect.poll(async () => (await record())!.includes("Axe")).toBe(true);
});

test("Back closes the weapon form, stays in the tool and keeps the input (#971)", async ({ page }) => {
  const tool = /#\/quick\/attack-routine$/;
  const name = editor(page).getByLabel("Weapon name");
  await setup(page, "1", "3", "1");
  const base = await page.evaluate(() => history.length);

  // An untouched form closes and leaves nothing behind.
  await button(page, "Add weapon").click();
  await expect(name).toBeFocused();
  await page.goBack();
  await expect(editor(page)).toBeHidden();
  await expect(page).toHaveURL(tool);
  await expect(button(page, "Continue editing")).toBeHidden();

  // A form with input is put away. The same button, the notice and Forward show it again.
  await button(page, "Add weapon").click();
  await name.fill("Longsword");
  await page.goBack();
  await expect(editor(page)).toBeHidden();
  await expect(page).toHaveURL(tool);
  await button(page, "Add weapon").click();
  await expect(name).toHaveValue("Longsword");
  await page.goBack();
  await expect(editor(page)).toBeHidden();
  await button(page, "Continue editing").click();
  await expect(name).toHaveValue("Longsword");
  await page.goBack();
  await expect(editor(page)).toBeHidden();
  await page.goForward();
  await expect(name).toHaveValue("Longsword");
  await expect(editor(page).getByText("This weapon is not saved yet.")).toBeVisible();

  // Escape drops the input. It takes the history entry of the form with it.
  await page.keyboard.press("Escape");
  await expect(editor(page)).toBeHidden();
  await expect(button(page, "Continue editing")).toBeHidden();
  await expect.poll(() => page.evaluate(() => Boolean(history.state?.dialog))).toBe(false);

  // So does Save: one Back leaves the tool.
  await add(page, "Longsword", "Ordinary", "Primary weapon");
  await expect(rows(page).first()).toContainText("1d6");
  await expect.poll(() => page.evaluate(() => Boolean(history.state?.dialog))).toBe(false);
  expect(await page.evaluate(() => history.length)).toBe(base + 1);
  await page.goBack();
  await expect(page.getByRole("heading", { name: "Tools", exact: true, level: 1 })).toBeVisible();
});
