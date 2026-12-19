import { installedTest as test, expect, type Page } from "./fixtures";
import { installLibrary, openQuickSearch, quickAllOptions, waitControlled } from "./helpers";

const byLabel = (page: Page, name: string) => page.getByLabel(name, { exact: true });
const selectBox = (page: Page, name: string) => page.getByRole("combobox", { name, exact: true });
const button = (page: Page, name: string) => page.getByRole("button", { name, exact: true });
const rows = (page: Page) => page.locator(".attack-rolls > li");
const copied = (page: Page) => page.getByLabel("Summary to copy");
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
  await page.locator(details("Base values")).click();
  await byLabel(page, "Base attack bonus (BAB)").fill(bab);
  await byLabel(page, "STR modifier").fill(str);
  await byLabel(page, "DEX modifier").fill(dex);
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
  await expect(shortcut.locator(".quick-search-meta")).toHaveText("Attack routine · Spellcasting · Quick reference");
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
  await button(page, "Roll 2 use, Melee").click();
  await expect(rows(page).nth(1)).toContainText("Improvised −4");
  await expect(rows(page).nth(1)).toContainText("+0 · 1d6 +4");
  await page.getByLabel("Power Attack", { exact: true }).check();
  await page.getByLabel("Extra attack", { exact: true }).check();
  await expect(rows(page)).toHaveCount(3);
  await expect(rows(page).nth(2)).toContainText("Thrown · Improvised −4");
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
  await expect(last).toContainText("Melee");
  await expect(last.getByText("Power Attack", { exact: true }).first()).toBeVisible();

  await button(page, "Clear turn").click();
  await expect(rows(page)).toHaveCount(2);
  await expect(rows(page).nth(0)).toContainText("+10 · 1d6 +4");

  await page.evaluate(() => Object.defineProperty(navigator, "clipboard", { configurable: true, value: undefined }));
  await button(page, "Copy routine").click();
  await expect(page.getByText("Copy the text from the routine summary below.", { exact: true })).toBeVisible();
  await expect(copied(page)).toBeVisible();
  await page.reload();
  await expect(page.getByRole("heading", { name: "Attack routine", level: 1 })).toBeVisible();
  await expect(copied(page)).toContainText("Choose a weapon");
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
  await expect(rapid.getByRole("button", { name: /use, Thrown/ })).toBeDisabled();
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
  await rapid.getByRole("button", { name: /use, Projectile/ }).click();
  await rapid.getByRole("button", { name: /use, Thrown/ }).click();
  await rapid.locator(".attack-calculation > summary").click();
  await rapid.getByRole("button", { name: "Edit weapon", exact: true }).click();
  await editor(page).getByLabel("Weapon type").selectOption({ label: "Ordinary" });
  await button(page, "Save changes").click();
  await expect(rapid.getByRole("button", { name: /use, Thrown · Improvised −4/ })).toBeDisabled();
  await expect(copied(page)).toContainText("Crossbow [Thrown, Improvised −4]");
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

  // Natural attacks full routine omits forced BAB iteratives, and secondary naturals work.
  await selectBox(page, "Routine").selectOption({ label: "Full attack · Natural attacks" });
  await expect(rows(page)).toHaveCount(1);
  const exceptions = page.locator(details("Exceptions and weapon profiles"));
  await exceptions.click();
  await button(page, "Add secondary natural attack").click();
  await button(page, "Add secondary natural attack").click();
  await selectBox(page, "Secondary natural weapon 1").selectOption({ label: "Wing · 1d6 · Ordinary" });
  await selectBox(page, "Secondary natural weapon 2").selectOption({ label: "Wing · 1d6 · Ordinary" });
  await expect(rows(page)).toHaveCount(3);
  await button(page, "Remove secondary attack 1").click();
  await expect(button(page, "Remove secondary attack 1")).toBeFocused();
  await button(page, "Remove secondary attack 1").click();
  await expect(button(page, "Add secondary natural attack")).toBeFocused();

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
  await button(page, "Add secondary natural attack").click();
  await selectBox(page, "Secondary natural weapon 1").selectOption({ label: "Wing · 1d6 · Ordinary" });
  await expect(rows(page)).toHaveCount(4);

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
  const reset = button(page, "Reset worksheet");
  await expect(reset).toHaveAttribute("aria-controls", "attack-reset-confirm");
  await reset.click();
  await button(page, "Clear worksheet and profiles").click();
  await expect(reset).toBeFocused();
  await expect(copied(page)).toContainText("Choose a weapon");
});
