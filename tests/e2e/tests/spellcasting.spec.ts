import { expect, installedTest as test, loadCorpus, type Page } from "./fixtures";
import { activeLibrary, buildUpdatedLibrary, corpusEntry, installLibrary, waitControlled } from "./helpers";

const bless = corpusEntry("spell", "Bless");
const sanctuary = corpusEntry("spell", "Sanctuary");
const light = corpusEntry("spell", "Light");
const command = corpusEntry("spell", "Command");
const antHaul = corpusEntry("spell", "Ant Haul");
const magicMissile = corpusEntry("spell", "Magic Missile");
const alchemicalTinkering = corpusEntry("spell", "Alchemical Tinkering");
const hideousLaughter = corpusEntry("spell", "Hideous Laughter");
const invisibility = corpusEntry("spell", "Invisibility");
const fireball = corpusEntry("spell", "Fireball");
const spellcasting = "#/quick/spellcasting";

const dialog = (page: Page) => page.getByRole("dialog");
const button = (page: Page, name: string) => page.getByRole("button", { name, exact: true });
const modalButton = (page: Page, name: string) => dialog(page).getByRole("button", { name, exact: true });
const level = (page: Page, name: string) => page.getByRole("region", { name, exact: true });
const slotAt = (page: Page, name: string, number: number) => level(page, name).locator("[data-slot]").nth(number - 1);
const slot = (page: Page, number: number) => slotAt(page, "1st level", number);

async function setup(page: Page, style = "Prepared", count = "2", book = false, list = "Cleric") {
  await button(page, "Set up worksheet").click();
  await dialog(page).getByRole("radio", { name: new RegExp(style) }).check();
  await dialog(page).getByRole("spinbutton", { name: /Slots/i }).fill(count);
  if (book) await dialog(page).getByRole("checkbox", { name: "Track a spellbook" }).check();
  await dialog(page).getByRole("button", { name: /^Class \(spell list\) ·/ }).click();
  await modalButton(page, list).click();
  await modalButton(page, "Create worksheet").click();
  await expect(button(page, "Prepare")).toHaveAttribute("aria-pressed", "true");
}

async function candidate(page: Page, name: string) {
  await dialog(page).getByRole("searchbox", { name: "Find a spell" }).fill(name);
  await modalButton(page, name).click();
  await expect(dialog(page).getByRole("heading", { name, exact: true })).toBeVisible();
}

async function assign(page: Page, number: number, name: string, action = "Prepare spell") {
  await slot(page, number).getByRole("button", { name: /^(Prepare|Swap) / }).click();
  await candidate(page, name);
  await modalButton(page, action).click();
  await expect(slot(page, number)).toContainText(name);
}

async function leaveWorksheet(page: Page) {
  await page.goto("#/quick");
  await expect(page.getByRole("heading", { name: "Tools", level: 1 })).toBeVisible();
}

test.beforeEach(async ({ page, context }) => {
  await installLibrary(page);
  await waitControlled(page);
  await context.setOffline(true);
});

test("individual slots keep stable duplicates, restrictions and the originating row offline", async ({ page, context }, info) => {
  await page.emulateMedia({ colorScheme: "dark" });
  if (info.project.name === "mobile-chromium") await page.setViewportSize({ width: 320, height: 810 });
  await page.goto("#/quick");
  await page.getByRole("link", { name: "Spellcasting", exact: true }).click();
  await expect(page.getByRole("navigation", { name: "Primary" }).getByRole("link", { name: "Tools" })).toHaveAttribute("aria-current", "page");
  await setup(page);
  await slot(page, 2).getByRole("button", { name: /^Edit / }).click();
  await dialog(page).getByRole("textbox", { name: "Slot label" }).fill("Domain");
  await dialog(page).getByRole("checkbox", { name: "Mark as nonconvertible" }).check();
  await modalButton(page, "Save row").click();
  await expect(slot(page, 2)).toContainText("Domain · No conversion");

  await assign(page, 1, bless.title);
  await slot(page, 2).getByRole("button", { name: /^Prepare / }).click();
  await candidate(page, bless.title);
  await expect(dialog(page).getByText("Duration", { exact: true })).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(dialog(page).getByRole("searchbox")).toHaveValue(bless.title);
  await expect(modalButton(page, bless.title)).toBeFocused();
  await modalButton(page, "Close").click();
  await expect(slot(page, 2)).toContainText("Open slot");
  await assign(page, 2, bless.title);

  await button(page, "Add a starting list").click();
  await modalButton(page, "Cleric cure").click();
  const conversions = level(page, "Conversions");
  await expect(conversions.getByRole("button", { name: "Cure Light Wounds", exact: true })).toBeVisible();
  await expect(conversions.getByRole("button", { name: "Cure Critical Wounds", exact: true })).toHaveCount(0);
  await button(page, "Add a conversion").click();
  await candidate(page, command.title);
  await modalButton(page, "Use for conversion").click();
  await dialog(page).getByRole("textbox", { name: "Source" }).fill("Evangelist");
  await dialog(page).getByRole("textbox", { name: "Conditions" }).fill("Replaces the normal cure choices");
  await modalButton(page, "Save conversion").click();
  await expect(conversions).toContainText("Evangelist");
  await button(page, "In play").click();
  const firstLevelBox = await level(page, "1st level").boundingBox();
  const conversionsBox = await conversions.boundingBox();
  expect(firstLevelBox!.y).toBeLessThan(conversionsBox!.y);
  await conversions.getByRole("button", { name: "Command", exact: true }).click();
  await expect(dialog(page)).toContainText("Evangelist");
  await dialog(page).getByRole("link", { name: "Open spell page", exact: true }).click();
  await expect(page).toHaveURL(new RegExp(command.id + "$"));
  await page.goBack();
  await expect(conversions.getByRole("button", { name: "Command", exact: true })).toBeFocused();
  await expect(level(page, "1st level")).toContainText("2 ready, 0 open, 0 spent");

  const second = slot(page, 2).getByRole("button", { name: /^Bless ·/ });
  const sameKey = await slot(page, 2).getAttribute("data-slot");
  await expect(slot(page, 2).locator(".worksheet-target")).toContainText(/all allies within a 50-ft\. burst/);
  await second.click();
  await expect(dialog(page)).toContainText("Slot 2");
  const worksheetScroll = await page.evaluate(() => window.scrollY);
  const openPage = dialog(page).getByRole("link", { name: "Open spell page", exact: true });
  const href = await openPage.getAttribute("href");
  const other = await context.newPage();
  await other.goto(href!);
  await expect(other.getByRole("heading", { level: 1, name: bless.title })).toBeVisible();
  await expect(other.getByRole("link", { name: "Back to Spellcasting", exact: true })).toHaveCount(0);
  await other.close();
  await openPage.click();
  const back = page.getByRole("link", { name: "Back to Spellcasting", exact: true });
  await expect(back).toBeVisible();
  await back.click();
  await expect(second).toBeFocused();
  await expect(button(page, "In play")).toHaveAttribute("aria-pressed", "true");
  await expect.poll(async () => Math.abs(await page.evaluate(() => window.scrollY) - worksheetScroll)).toBeLessThanOrEqual(2);
  await page.goForward();
  await expect(back).toBeVisible();
  await page.goBack();
  await expect(page.locator("main#main")).toBeFocused();

  const spend = slot(page, 2).getByRole("button", { name: /^Expend / });
  expect((await spend.boundingBox())!.height).toBeGreaterThanOrEqual(44);
  expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(page.viewportSize()!.width);
  if (info.project.name !== "webkit") await info.attach("spellcasting-dark", { body: await page.screenshot(), contentType: "image/png" });
  await spend.click();
  await expect(slot(page, 2).getByRole("button", { name: /^Restore / })).toBeFocused();
  await expect(slot(page, 1)).not.toContainText("Expended");
  await button(page, "Prepare").click();
  await assign(page, 2, sanctuary.title, "Swap spell");
  await expect(slot(page, 2)).toHaveAttribute("data-slot", sameKey!);
  await expect(slot(page, 2)).toContainText("Expended · Domain · No conversion");
  await button(page, "Restore all").click();
  await expect(dialog(page)).toContainText("Restore 1 spent");
  await modalButton(page, "Restore all").click();
  await expect(slot(page, 2)).not.toContainText("Expended");
  await slot(page, 2).getByRole("button", { name: /^Swap / }).click();
  await modalButton(page, "Leave slot open").click();
  await expect(level(page, "1st level")).toContainText("1 ready, 1 open, 0 spent");
  await expect(slot(page, 2)).toHaveAttribute("data-slot", sameKey!);
  await slot(page, 2).getByRole("button", { name: "Undo last change" }).click();
  await expect(slot(page, 2)).toContainText(sanctuary.title);

  await page.locator(".crumbs").getByRole("link", { name: "Tools", exact: true }).click();
  // The row also says the classes of the worksheet.
  await page.getByRole("link", { name: /^Spellcasting/ }).click();
  await expect(slot(page, 2)).toContainText(sanctuary.title);
  await button(page, "Prepare").click();
  await slot(page, 2).getByRole("button", { name: /^Sanctuary ·/ }).click();
  await dialog(page).getByRole("link", { name: "Open spell page", exact: true }).click();
  await expect(back).toBeVisible();
  await page.goBack();
  await slot(page, 2).getByRole("button", { name: /^Edit / }).click();
  await modalButton(page, "Remove slot").click();
  await modalButton(page, "Remove slot").click();
  await expect(slot(page, 2)).toHaveCount(0);
  // The dialog took the place of the spell page in the history. Forward opens no dialog again.
  await expect.poll(() => page.evaluate(() => Boolean(history.state?.dialog))).toBe(false);
  await page.goForward();
  await expect.poll(() => page.evaluate(() => Boolean(history.state?.dialog))).toBe(false);
  await expect(dialog(page)).toBeHidden();
  await expect(page.getByRole("heading", { level: 1, name: "Spellcasting" })).toBeVisible();
});

test("shared and hybrid pools, reusable cantrips, spellbook and recoverable transfers", async ({ page }, info) => {
  await page.emulateMedia({ colorScheme: "light" });
  await page.goto(spellcasting);
  await setup(page, "Hybrid", "1", true);
  await button(page, "Spellbook").click();
  await button(page, "Record a spell").click();
  await candidate(page, bless.title);
  await modalButton(page, "Record spell").click();
  await expect(level(page, "Spellbook").getByRole("button", { name: bless.title, exact: true })).toBeVisible();
  await button(page, "Prepare").click();
  await button(page, "Prepare a spell").click();
  await expect(modalButton(page, "Spell list · My spellbook · 1st level")).toBeVisible();
  await candidate(page, bless.title);
  await modalButton(page, "Add spell").click();
  await expect(slot(page, 1)).toContainText(bless.title);
  await button(page, "Add cantrip").click();
  await dialog(page).getByRole("button", { name: /^Spell list ·/ }).click();
  await modalButton(page, "All spells").click();
  await candidate(page, light.title);
  await modalButton(page, "Add spell").click();
  await button(page, "In play").click();
  await expect(level(page, "Cantrips").getByRole("button", { name: /^Light ·/ })).toBeVisible();
  await expect(level(page, "Cantrips").getByRole("button", { name: /^Expend/ })).toHaveCount(0);
  await slot(page, 1).getByRole("button", { name: /^Expend / }).click();
  await expect(button(page, "Restore one")).toBeFocused();
  await expect(slot(page, 1).getByRole("button", { name: /^Expend / })).toBeDisabled();
  await page.reload();
  await expect(level(page, "1st level")).toContainText("0 of 1 slots available");
  if (info.project.name !== "webkit") await info.attach("spellcasting-light", { body: await page.screenshot(), contentType: "image/png" });

  await button(page, "Transfer worksheet").click();
  const exportField = dialog(page).getByRole("textbox", { name: "Export worksheet" });
  const original = await exportField.inputValue();
  const edited = JSON.parse(original);
  edited.worksheet.levels[0].rows[0].spell = "core-rulebook/spells/bless";
  edited.worksheet.classes[0].style = "known";
  edited.worksheet.levels[0].pools[0].used = 0;
  const importField = dialog(page).getByRole("textbox", { name: "Import worksheet data" });
  await importField.fill(original.replace('"version":2', '"version":3'));
  await modalButton(page, "Review import").click();
  await expect(dialog(page).getByRole("alert")).toContainText("Unsupported");
  await importField.fill(JSON.stringify(edited));
  await modalButton(page, "Review import").click();
  await expect(dialog(page)).toContainText("Spontaneous");
  await modalButton(page, "Close").click();
  await expect(level(page, "1st level")).toContainText("0 of 1 slots available");

  await button(page, "Transfer worksheet").click();
  await importField.fill(JSON.stringify(edited));
  await modalButton(page, "Review import").click();
  await modalButton(page, "Replace worksheet").click();
  await expect(level(page, "1st level")).toContainText("1 of 1 slots available");
  await expect(slot(page, 1)).toContainText(bless.title);
  await slot(page, 1).getByRole("button", { name: /^Expend / }).click();
  await expect(button(page, "Restore one")).toBeFocused();
  await button(page, "Restore one").click();
  await expect(level(page, "1st level")).toContainText("1 of 1 slots available");

  await page.reload();
  await button(page, "Transfer worksheet").click();
  await modalButton(page, "Restore previous worksheet").click();
  await modalButton(page, "Restore").click();
  await expect(level(page, "1st level")).toContainText("0 of 1 slots available");
  await button(page, "Transfer worksheet").click();
  await expect(exportField).toHaveValue(original);
});

test("the worksheet survives failed writes, a conflicting tab and library replacement", async ({ page, context, server }) => {
  test.setTimeout(300_000);
  await page.goto(spellcasting);
  await setup(page);
  await assign(page, 1, bless.title);
  const second = await context.newPage();
  await second.goto(spellcasting);
  await expect(slot(second, 1).getByRole("button", { name: /^Expend / })).toBeVisible();
  await button(page, "In play").click();
  await page.evaluate(() => {
    const put = IDBObjectStore.prototype.put;
    IDBObjectStore.prototype.put = function (value: unknown, key?: IDBValidKey) {
      if (this.name === "meta" && key === "spellcasting_worksheet") {
        IDBObjectStore.prototype.put = put;
        throw new DOMException("Test storage pressure", "QuotaExceededError");
      }
      return put.call(this, value, key);
    };
  });
  await slot(page, 1).getByRole("button", { name: /^Expend / }).click();
  await expect(page.getByRole("alert")).toContainText("Could not save the worksheet");
  await expect(slot(page, 1)).not.toContainText("Expended");
  await leaveWorksheet(page);
  await page.goBack();
  await expect(page.getByRole("alert")).toContainText("Could not save the worksheet");
  await button(page, "Retry").click();
  await expect(slot(page, 1)).toContainText("Expended");
  await slot(second, 1).getByRole("button", { name: /^Expend / }).click();
  await expect(second.getByRole("alert")).toContainText("changed in another tab");
  await button(second, "Retry").click();
  await expect(slot(second, 1)).toContainText("Expended");
  await second.close();

  const replacement = buildUpdatedLibrary("SPELLCASTING-UPDATE");
  try {
    await server.overlay(replacement.dir);
    await context.setOffline(false);
    await page.goto("#/settings");
    await button(page, "Check now").click();
    await button(page, "Download library update").click();
    await expect.poll(async () => (await activeLibrary(page))?.content_version, { timeout: 120_000 }).toBe(replacement.version);
    await context.setOffline(true);
    await page.goto(spellcasting);
    await expect(slot(page, 1)).toContainText(bless.title);
    await expect(slot(page, 1)).toContainText("Expended");
    await expect(slot(page, 2)).toContainText("Open slot");
  } finally {
    replacement.cleanup();
  }
});

test("returning reads the saved worksheet and keeps Undo only while it is current", async ({ page, context }) => {
  await page.goto(spellcasting);
  await setup(page);
  await assign(page, 1, bless.title);
  await expect(button(page, "Undo last change")).toBeVisible();

  await leaveWorksheet(page);
  await page.goBack();
  await expect(button(page, "Undo last change")).toBeEnabled();
  await expect(page.getByRole("status").filter({ hasText: "Bless saved." })).toHaveCount(0);

  await leaveWorksheet(page);
  const second = await context.newPage();
  await second.goto(spellcasting);
  await slot(second, 1).getByRole("button", { name: /^Expend / }).click();
  await expect(slot(second, 1)).toContainText("Expended");
  await second.close();

  await page.evaluate(() => {
    const get = IDBObjectStore.prototype.get;
    IDBObjectStore.prototype.get = function (key: IDBValidKey | IDBKeyRange) {
      if (this.name === "meta" && key === "spellcasting_worksheet") {
        IDBObjectStore.prototype.get = get;
        throw new DOMException("Test read failure", "UnknownError");
      }
      return get.call(this, key);
    };
  });
  await page.goBack();
  await expect(page.getByRole("alert")).toContainText("Could not read the saved worksheet");
  await expect(slot(page, 1)).toHaveCount(0);
  await button(page, "Retry").click();
  await expect(slot(page, 1)).toContainText("Expended");
  await expect(button(page, "Undo last change")).toHaveCount(0);
});

test("a failed spell summary is retried when the set of prepared spells changes", async ({ page }) => {
  await writeWorksheetMeta(page, JSON.stringify({
    current: { version: 1, worksheet: {
      style: "individual", list: "Cleric", show_book: false,
      levels: [{ number: 1, capacity: 0, used: 0, rows: [
        { key: 1, spell: bless.id, spent: false, notes: { label: "", nonconvertible: false } },
        { key: 2, spell: null, spent: false, notes: { label: "", nonconvertible: false } },
      ] }],
      book: [], conversions: [], next_key: 3,
    } },
    before_import: null,
  }));
  await page.evaluate(() => {
    const match = Cache.prototype.match;
    let failed = 0;
    Cache.prototype.match = function (request, options) {
      if (typeof request === "string" && request.includes("/entries/spell-")) {
        document.documentElement.dataset.summaryFailures = String(++failed);
        if (failed === 2) Cache.prototype.match = match;
        return Promise.resolve(undefined);
      }
      return match.call(this, request, options);
    };
  });
  await page.goto(spellcasting);
  await expect(page.locator("html")).toHaveAttribute("data-summary-failures", "2");
  await expect(slot(page, 1).locator(".worksheet-target")).toBeEmpty();
  await button(page, "Prepare").click();
  await assign(page, 2, sanctuary.title);
  await expect(slot(page, 1).locator(".worksheet-target")).toContainText("all allies within a 50-ft. burst");
});

test("conversion review uses the spell level and keeps an edited draft through a spell change", async ({ page }) => {
  await page.goto(spellcasting);
  await setup(page, "Prepared", "2", true, "Wizard");
  await button(page, "Add a conversion").click();
  await candidate(page, fireball.title);
  await modalButton(page, "Use for conversion").click();
  await expect(modalButton(page, "Minimum slot level · 3rd level")).toBeVisible();
  await dialog(page).getByRole("textbox", { name: "Source" }).fill("Initial source");
  await modalButton(page, "Save conversion").click();
  await level(page, "Conversions").getByRole("button", { name: "Edit conversion for Fireball · Initial source", exact: true }).click();
  await dialog(page).getByRole("textbox", { name: "Source" }).fill("  Draft source  ");
  await dialog(page).getByRole("textbox", { name: "Conditions" }).fill("Draft conditions");
  await modalButton(page, "Minimum slot level · 3rd level").click();
  await modalButton(page, "2nd level").click();
  await modalButton(page, "Change spell").click();
  await candidate(page, magicMissile.title);
  await modalButton(page, "Back to results").click();
  await candidate(page, magicMissile.title);
  await modalButton(page, "Use for conversion").click();
  await expect(dialog(page).getByRole("textbox", { name: "Source" })).toHaveValue("  Draft source  ");
  await expect(dialog(page).getByRole("textbox", { name: "Conditions" })).toHaveValue("Draft conditions");
  await expect(modalButton(page, "Minimum slot level · 2nd level")).toBeVisible();
  await modalButton(page, "Save conversion").click();
  await expect(level(page, "Conversions")).toContainText(magicMissile.title);
  await expect(level(page, "Conversions")).toContainText("Draft source");
});

test("a field focused before the dialog's own focus move keeps focus and its text", async ({ page }) => {
  await page.goto(spellcasting);
  await setup(page, "Prepared", "2", false, "Wizard");
  await button(page, "Add a conversion").click();
  await candidate(page, fireball.title);
  // Hold the frame that moves focus to the dialog title, so that the field always gets focus first.
  await page.evaluate(() => {
    const original = window.requestAnimationFrame;
    const held: FrameRequestCallback[] = [];
    window.requestAnimationFrame = callback => held.push(callback);
    Object.assign(window, { release: () => {
      window.requestAnimationFrame = original;
      for (const callback of held.splice(0)) callback(performance.now());
      return document.activeElement?.tagName;
    } });
  });
  await modalButton(page, "Use for conversion").click();
  const source = dialog(page).getByRole("textbox", { name: "Source" });
  await source.focus();
  expect(await page.evaluate(() => (window as unknown as { release: () => string }).release())).toBe("INPUT");
  await page.keyboard.type("Typed early");
  await expect(source).toHaveValue("Typed early");
  await modalButton(page, "Save conversion").click();
  await expect(level(page, "Conversions")).toContainText("Typed early");
});

test("validation offers no retry and a conflicting tab cannot carry Undo across reload", async ({ page, context }) => {
  await page.goto(spellcasting);
  await setup(page);
  await assign(page, 1, bless.title);
  await expect(button(page, "Undo last change")).toBeVisible();

  const other = await context.newPage();
  await other.goto(spellcasting);
  await slot(other, 1).getByRole("button", { name: /^Expend / }).click();
  await expect(slot(other, 1)).toContainText("Expended");

  await button(page, "Add a conversion").click();
  await candidate(page, command.title);
  await modalButton(page, "Use for conversion").click();
  await dialog(page).getByRole("textbox", { name: "Source" }).fill("   ");
  await dialog(page).getByRole("textbox", { name: "Conditions" }).fill("Preserved condition text");
  await modalButton(page, "Save conversion").click();
  await expect(dialog(page)).toBeVisible();
  await expect(dialog(page).getByRole("alert")).toHaveText("Invalid conversion reference.");
  await expect(dialog(page).getByRole("textbox", { name: "Source" })).toHaveValue("   ");
  await expect(dialog(page).getByRole("textbox", { name: "Conditions" })).toHaveValue("Preserved condition text");
  await modalButton(page, "Close").click();
  await expect(button(page, "Retry")).toHaveCount(0);

  await button(page, "Undo last change").click();
  await expect(page.getByRole("alert")).toContainText("changed in another tab");
  await expect(button(page, "Undo last change")).toHaveCount(0);
  await button(page, "Retry").click();
  await expect(slot(page, 1)).toContainText("Expended");
  await expect(button(page, "Undo last change")).toHaveCount(0);
  await page.reload();
  await expect(slot(page, 1)).toContainText(bless.title);
  await expect(slot(page, 1)).toContainText("Expended");
  await expect(button(page, "Undo last change")).toHaveCount(0);
});

test("a pending first import blocks blank actions and long spell context scrolls", async ({ page, context }, info) => {
  await page.goto(spellcasting);
  const stale = await context.newPage();
  await stale.goto(spellcasting);
  await button(stale, "Set up worksheet").click();

  const source = "S".repeat(100);
  const conditions = "C".repeat(500);
  const label = "L".repeat(100);
  const missing = "ref/spell/" + "z".repeat(190);
  await button(page, "Import worksheet").click();
  await dialog(page).getByRole("textbox", { name: "Import worksheet data" }).fill(JSON.stringify({
    version: 1,
    worksheet: {
      style: "individual",
      list: "Cleric",
      show_book: false,
      levels: [{ number: 1, capacity: 0, used: 0, rows: [
        { key: 1, spell: bless.id, spent: false, notes: { label, nonconvertible: false } },
      ] }],
      book: [],
      conversions: [
        { key: 2, spell: command.id, minimum: 1, source, conditions },
        { key: 3, spell: missing, minimum: 1, source, conditions },
      ],
      next_key: 4,
    },
  }));
  await modalButton(page, "Review import").click();

  // Keep the real transaction alive after the put request succeeds, until the test lets it commit.
  await page.evaluate(() => {
    const put = IDBObjectStore.prototype.put;
    IDBObjectStore.prototype.put = function (value: unknown, key?: IDBValidKey) {
      const request = put.call(this, value, key);
      if (this.name === "meta" && key === "spellcasting_worksheet") {
        IDBObjectStore.prototype.put = put;
        let held = true;
        document.documentElement.dataset.testWorksheetCommit = "held";
        document.addEventListener("release-worksheet-commit", () => { held = false; }, { once: true });
        const until = performance.now() + 10_000;
        const keepAlive = () => {
          if (held && performance.now() < until) this.count().onsuccess = keepAlive;
        };
        keepAlive();
      }
      return request;
    };
  });
  await modalButton(page, "Replace worksheet").click();
  try {
    await expect(page.locator("html")).toHaveAttribute("data-test-worksheet-commit", "held");
    for (const name of ["Set up worksheet", "Import worksheet"]) {
      await expect(button(page, name)).toBeDisabled();
      await button(page, name).dispatchEvent("click");
    }
    await expect(dialog(page)).toBeHidden();
    await leaveWorksheet(page);
    await page.goBack();
    await expect(button(page, "Set up worksheet")).toBeDisabled();
    await expect(slot(page, 1)).toHaveCount(0);
  } finally {
    await page.evaluate(() => document.dispatchEvent(new Event("release-worksheet-commit")));
  }
  await expect(slot(page, 1)).toContainText(bless.title);
  await expect(button(page, "Set up worksheet")).toHaveCount(0);

  await modalButton(stale, "Create worksheet").click();
  await expect(stale.getByRole("alert")).toContainText("changed in another tab");
  await button(stale, "Retry").click();
  await expect(slot(stale, 1)).toContainText(bless.title);
  await expect(slot(stale, 2)).toHaveCount(0);
  await stale.close();

  await page.setViewportSize({ width: 320, height: 330 });
  await page.evaluate(() => { document.documentElement.style.fontSize = "200%"; });
  // At large text the mode bar wraps. A real pointer must reach the row between
  // the header and navigation, even when the remaining screen is very short.
  expect(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth)).toBe(true);
  const readBless = slot(page, 1).getByRole("button", { name: /^Bless ·/ });
  if (info.project.name === "mobile-chromium") await readBless.tap();
  else await readBless.click();
  const body = dialog(page).locator(".quick-search-body");
  await expect(body.locator(".worksheet-context")).toContainText(label);
  expect((await modalButton(page, "Close").boundingBox())!.height).toBeGreaterThanOrEqual(44);
  await modalButton(page, "Close").click();

  const unavailable = "Unavailable spell (" + missing + ")";
  await level(page, "Conversions").getByRole("button", { name: unavailable, exact: true }).press("Enter");
  await expect(body.getByRole("heading", { name: unavailable, exact: true })).toBeVisible();
  await expect(body.locator(".worksheet-context")).toContainText(conditions);
  const notice = body.getByText(/Spell details are unavailable/);
  await notice.scrollIntoViewIfNeeded();
  await expect(notice).toBeInViewport();
  expect(await body.evaluate((el) => el.scrollWidth <= el.clientWidth)).toBe(true);
  await expect(modalButton(page, "Close")).toBeInViewport();
  await modalButton(page, "Close").click();

  await level(page, "Conversions").getByRole("button", { name: command.title, exact: true }).press("Enter");
  await expect(body.locator(".worksheet-context")).toContainText(source);
  await expect(body.locator(".worksheet-context")).toContainText(conditions);
  await expect(dialog(page).locator("header")).not.toContainText(source);
  expect(await body.evaluate((el) => el.clientHeight)).toBeGreaterThan(0);
  const duration = body.getByText("Duration", { exact: true });
  await duration.scrollIntoViewIfNeeded();
  await expect(duration).toBeInViewport();
  const openPage = body.getByRole("link", { name: "Open spell page", exact: true });
  await openPage.scrollIntoViewIfNeeded();
  await expect(openPage).toBeInViewport();
  await expect(modalButton(page, "Close")).toBeInViewport();
  if (info.project.name !== "webkit") await info.attach("worksheet-short-viewport", { body: await page.screenshot(), contentType: "image/png" });
  await openPage.click();
  await expect(page).toHaveURL(new RegExp(command.id + "$"));

  // Focus Prepare as the return schedules its second frame, after its focus ticket was taken.
  await page.evaluate(() => {
    const frame = window.requestAnimationFrame;
    let inFrame = false;
    window.requestAnimationFrame = (callback) => {
      const prepare = document.querySelector<HTMLButtonElement>("#worksheet-prepare");
      if (inFrame && prepare) {
        window.requestAnimationFrame = frame;
        prepare.focus({ preventScroll: true });
      }
      return frame.call(window, (time) => {
        inFrame = true;
        try {
          callback(time);
        } finally {
          inFrame = false;
        }
      });
    };
  });
  await page.goBack();
  await expect(button(page, "Prepare")).toBeFocused();
  await page.evaluate(() => new Promise<void>((resolve) => requestAnimationFrame(() => requestAnimationFrame(() => resolve()))));
  await expect(button(page, "Prepare")).toBeFocused();
});

async function writeWorksheetMeta(page: Page, raw: string) {
  await page.evaluate(async (value) => {
    const db = await new Promise<IDBDatabase>((resolve, reject) => {
      const req = indexedDB.open("cast-iron");
      req.onsuccess = () => resolve(req.result);
      req.onerror = () => reject(req.error);
    });
    await new Promise<void>((resolve, reject) => {
      const tx = db.transaction("meta", "readwrite");
      tx.objectStore("meta").put(value, "spellcasting_worksheet");
      tx.oncomplete = () => resolve();
      tx.onerror = () => reject(tx.error);
    });
    db.close();
  }, raw);
}

test("a slot button changes its row in place and keeps the page still", async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 });
  await page.goto(spellcasting);
  await expect(button(page, "Set up worksheet")).toBeVisible();
  await writeWorksheetMeta(page, JSON.stringify({
    current: {
      version: 2,
      worksheet: {
        classes: [{ id: 1, name: "Cleric", style: "individual", list: "Cleric", show_book: false }],
        levels: [1, 2, 3, 4].map(number => ({
          number, pools: [],
          rows: [0, 1, 2, 3].map(index => ({
            key: number * 10 + index, class_id: 1, spell: bless.id, spent: false,
            notes: { label: "", nonconvertible: false, kind: "standard" },
          })),
        })),
        book: [], conversions: [], next_key: 50,
      },
    },
  }));
  await page.reload();
  const row = slotAt(page, "3rd level", 2);
  await expect(row.locator(".worksheet-target")).toContainText("burst");
  await row.evaluate(element => {
    element.scrollIntoView({ block: "center" });
    // Record every frame: the page can jump and come back before an assertion runs.
    const frames: { scroll: number; top: number }[] = [];
    Object.assign(window, { heldRow: element, frames });
    const record = () => {
      frames.push({ scroll: scrollY, top: element.getBoundingClientRect().top });
      requestAnimationFrame(record);
    };
    record();
  });
  expect(await page.evaluate(() => scrollY)).toBeGreaterThan(0);

  for (const [from, to] of [["Expend", "Restore"], ["Restore", "Expend"]]) {
    await row.getByRole("button", { name: new RegExp(`^${from} `) }).click();
    await expect(row.getByRole("button", { name: new RegExp(`^${to} `) })).toBeFocused();
    await expect(page.locator(".worksheet-status")).toContainText("3rd level");
  }
  const result = await row.evaluate(element => {
    const { heldRow, frames } = window as unknown as { heldRow: Element; frames: { scroll: number; top: number }[] };
    const spread = (values: number[]) => Math.max(...values) - Math.min(...values);
    return {
      sameRow: heldRow === element,
      scroll: spread(frames.map(frame => frame.scroll)),
      top: spread(frames.map(frame => frame.top)),
    };
  });
  expect.soft(result.sameRow).toBe(true);
  expect.soft(result.scroll).toBeLessThanOrEqual(1);
  expect.soft(result.top).toBeLessThanOrEqual(1);
});

test("corrupt and future-version IndexedDB records recover cleanly", async ({ page }) => {
  await page.goto(spellcasting);
  await expect(button(page, "Set up worksheet")).toBeVisible();

  for (const [label, raw, snippet] of [
    ["malformed JSON", "{not-json", "{not-json"],
    [
      "version 3",
      JSON.stringify({
        current: {
          version: 3,
          worksheet: {
            classes: [],
            levels: [],
            book: [],
            conversions: [],
            next_key: 1,
          },
        },
      }),
      '"version":3',
    ],
  ] as const) {
    await writeWorksheetMeta(page, raw);
    await page.reload();
    await expect(page.getByRole("heading", { name: "Your saved worksheet can't be read" })).toBeVisible();
    await expect(page.getByRole("alert")).toContainText("couldn't read your saved spellcasting worksheet");
    await page.locator("details.recovery-details summary").click();
    await expect(page.locator("details.recovery-details")).toContainText(snippet);
    if (label === "version 3") {
      await expect(page.locator("details.recovery-details")).toContainText("Unsupported worksheet version.");
    }
    await button(page, "Reset worksheet").click();
    if (label === "version 3") {
      await writeWorksheetMeta(page, JSON.stringify({ current: null, before_import: null }));
    }
    await modalButton(page, "Reset worksheet").click();
    if (label === "version 3") {
      await expect(page.getByRole("alert")).toContainText("changed in another tab");
      await button(page, "Retry").click();
    }
    await expect(button(page, "Set up worksheet")).toBeVisible();
  }

  await setup(page);
  await page.reload();
  await expect(level(page, "1st level")).toBeVisible();
});

test("active-book filter, lower-level prep, RemoveLevel, pool Expend one and setup reset work", async ({ page }) => {
  await page.goto(spellcasting);
  await setup(page, "Prepared", "2", true);
  await assign(page, 1, antHaul.title);
  await button(page, "Spellbook").click();
  await button(page, "Record a spell").click();
  await candidate(page, antHaul.title);
  await modalButton(page, "Record spell").click();

  // Turning off Advanced Player's Guide hides its spells from Picker (except My spellbook) while keeping saved slots.
  await page.goto("#/books/manage");
  await page.getByRole("checkbox", { name: "Active Advanced Player's Guide" }).uncheck();
  await page.goto(spellcasting);
  await expect(slot(page, 1)).toContainText(antHaul.title);
  await button(page, "Prepare").click();
  await slot(page, 2).getByRole("button", { name: /^Prepare / }).click();
  await dialog(page).getByRole("button", { name: /^Spell list ·/ }).click();
  await modalButton(page, "All spells").click();
  await dialog(page).getByRole("searchbox", { name: "Find a spell" }).fill(antHaul.title);
  await expect(modalButton(page, antHaul.title)).toHaveCount(0);
  await dialog(page).getByRole("button", { name: /^Spell list ·/ }).click();
  await modalButton(page, "My spellbook · 1st level").click();
  await expect(modalButton(page, antHaul.title)).toBeVisible();
  await modalButton(page, "Close").click();

  // Add 2nd level and prepare a 1st-level Cleric spell using "Cleric · 2nd level or lower".
  await button(page, "Add a spell level").click();
  await dialog(page).getByRole("button", { name: /^Spell level ·/ }).click();
  await modalButton(page, "2nd level").click();
  await dialog(page).getByRole("spinbutton", { name: /Slots/i }).fill("1");
  await modalButton(page, "Add spell level").click();
  await expect(level(page, "2nd level")).toBeVisible();

  await level(page, "2nd level").locator("[data-slot]").first().getByRole("button", { name: /^Prepare / }).click();
  await dialog(page).getByRole("button", { name: /^Spell list ·/ }).click();
  await modalButton(page, "Cleric · 2nd level").click();
  await dialog(page).getByRole("searchbox", { name: "Find a spell" }).fill(bless.title);
  await expect(modalButton(page, bless.title)).toHaveCount(0);
  await dialog(page).getByRole("button", { name: /^Spell list ·/ }).click();
  await modalButton(page, "Cleric · 2nd level or lower").click();
  await modalButton(page, bless.title).click();
  await modalButton(page, "Prepare spell").click();
  await expect(level(page, "2nd level")).toContainText(bless.title);

  // RemoveLevel is blocked while spent, succeeds once restored, supports Undo, and protects the last leveled slot.
  await button(page, "In play").click();
  await level(page, "2nd level").locator("[data-slot]").first().getByRole("button", { name: /^Expend / }).click();
  await button(page, "Prepare").click();
  await expect(level(page, "2nd level").getByRole("button", { name: "Remove spell level" })).toBeDisabled();
  await button(page, "In play").click();
  await level(page, "2nd level").locator("[data-slot]").first().getByRole("button", { name: /^Restore / }).click();
  await button(page, "Prepare").click();
  await level(page, "2nd level").getByRole("button", { name: "Remove spell level" }).click();
  await modalButton(page, "Remove spell level").click();
  await expect(level(page, "2nd level")).toHaveCount(0);
  await expect(level(page, "1st level").getByRole("button", { name: "Remove spell level" })).toBeDisabled();
  await button(page, "Undo last change").click();
  await expect(level(page, "2nd level")).toBeVisible();

  // Confirmed Reset worksheet in Casting setup resets cleanly while keeping backup available.
  await button(page, "Casting setup").click();
  await modalButton(page, "Reset worksheet").click();
  await modalButton(page, "Reset worksheet").click();
  await expect(button(page, "Set up worksheet")).toBeVisible();
  await expect(button(page, "Transfer worksheet")).toBeVisible();

  // Shared-pool Expend one beside Restore one works for Known spells even with an empty repertoire.
  await setup(page, "Spontaneous", "2", false);
  await button(page, "In play").click();
  await button(page, "Expend one").click();
  await expect(level(page, "1st level")).toContainText("1 of 2 slots available");
  await expect(button(page, "Expend one")).toBeFocused();
  await button(page, "Expend one").click();
  await expect(level(page, "1st level")).toContainText("0 of 2 slots available");
  await expect(button(page, "Expend one")).toBeDisabled();
  await expect(button(page, "Restore one")).toBeFocused();
});

test("level-1 slot picker excludes higher-level spells for the selected caster while preserving explicit overrides", async ({ page }) => {
  await page.goto(spellcasting);
  await setup(page, "Prepared", "2", true, "Wizard");

  for (const [levelName, count] of [["2nd level", "1"], ["3rd level", "1"]] as const) {
    await button(page, "Add a spell level").click();
    await dialog(page).getByRole("button", { name: /^Spell level ·/ }).click();
    await modalButton(page, levelName).click();
    await dialog(page).getByRole("spinbutton", { name: /Slots/i }).fill(count);
    await modalButton(page, "Add spell level").click();
    await expect(level(page, levelName)).toBeVisible();
  }

  await button(page, "Spellbook").click();
  for (const spell of [magicMissile, alchemicalTinkering, hideousLaughter, invisibility, fireball]) {
    await button(page, "Record a spell").click();
    await candidate(page, spell.title);
    await modalButton(page, "Record spell").click();
    await expect(level(page, "Spellbook").getByRole("button", { name: spell.title, exact: true })).toBeVisible();
  }

  await button(page, "Prepare").click();
  for (const [levelName, spell] of [["2nd level", invisibility], ["3rd level", fireball]] as const) {
    await slotAt(page, levelName, 1).getByRole("button", { name: /^Prepare / }).click();
    await candidate(page, spell.title);
    await modalButton(page, "Prepare spell").click();
    await expect(slotAt(page, levelName, 1)).toContainText(spell.title);
  }

  // Default 1st-level picker uses the spellbook scoped to Wizard 1st level.
  await slot(page, 1).getByRole("button", { name: /^Prepare / }).click();
  await expect(dialog(page).locator(".worksheet-context")).toContainText("1st level · Slot 1");
  await expect(modalButton(page, "Spell list · My spellbook · 1st level")).toBeVisible();
  await expect(modalButton(page, magicMissile.title)).toBeVisible();
  await expect(modalButton(page, alchemicalTinkering.title)).toBeVisible();
  for (const higher of [hideousLaughter, invisibility, fireball]) {
    await expect(modalButton(page, higher.title)).toHaveCount(0);
  }

  // Class-list scope at 1st level uses Wizard's level (includes Wizard 1 / Cleric 2, excludes Wizard 2 / Bard 1 and Wizard 3).
  await modalButton(page, "Spell list · My spellbook · 1st level").click();
  await modalButton(page, "Wizard · 1st level").click();
  await expect(modalButton(page, "Spell list · Wizard · 1st level")).toBeVisible();
  await expect(dialog(page).locator(".worksheet-context")).toContainText("1st level · Slot 1");
  await dialog(page).getByRole("searchbox", { name: "Find a spell" }).fill(alchemicalTinkering.title);
  await expect(modalButton(page, alchemicalTinkering.title)).toBeVisible();
  await dialog(page).getByRole("searchbox", { name: "Find a spell" }).fill(hideousLaughter.title);
  await expect(modalButton(page, hideousLaughter.title)).toHaveCount(0);
  await dialog(page).getByRole("searchbox", { name: "Find a spell" }).fill(fireball.title);
  await expect(modalButton(page, fireball.title)).toHaveCount(0);
  await dialog(page).getByRole("searchbox", { name: "Find a spell" }).fill("");

  // Explicit unfiltered overrides keep the chosen slot level visible and surface higher-level spells.
  await modalButton(page, "Spell list · Wizard · 1st level").click();
  await modalButton(page, "My spellbook · All levels").click();
  await expect(modalButton(page, "Spell list · My spellbook · All levels")).toBeVisible();
  await expect(dialog(page).locator(".worksheet-context")).toContainText("1st level · Slot 1");
  await expect(modalButton(page, invisibility.title)).toBeVisible();
  await expect(modalButton(page, fireball.title)).toBeVisible();

  await modalButton(page, "Spell list · My spellbook · All levels").click();
  await modalButton(page, "All spells").click();
  await expect(modalButton(page, "Spell list · All spells")).toBeVisible();
  await expect(dialog(page).locator(".worksheet-context")).toContainText("1st level · Slot 1");
  await dialog(page).getByRole("searchbox", { name: "Find a spell" }).fill(fireball.title);
  await expect(modalButton(page, fireball.title)).toBeVisible();

  // Switch back to the default 1st-level spellbook scope and prepare into slot 1 only.
  await dialog(page).getByRole("searchbox", { name: "Find a spell" }).fill("");
  await modalButton(page, "Spell list · All spells").click();
  await modalButton(page, "My spellbook · 1st level").click();
  await candidate(page, alchemicalTinkering.title);
  await modalButton(page, "Prepare spell").click();

  await expect(slot(page, 1)).toContainText(alchemicalTinkering.title);
  await expect(slot(page, 2)).toContainText("Open slot");
  await expect(slotAt(page, "2nd level", 1)).toContainText(invisibility.title);
  await expect(slotAt(page, "3rd level", 1)).toContainText(fireball.title);
});

test("multiclass class fill-in shows ability bonus, domain and school slots with overrides", async ({ page, context }) => {
  await page.goto(spellcasting);
  await button(page, "Set up worksheet").click();
  await dialog(page).getByRole("button", { name: /^Class \(spell list\) ·/ }).click();
  await modalButton(page, "Cleric").click();
  await expect(dialog(page).getByRole("checkbox", { name: "Fill slots from class progression" })).toBeChecked();
  await dialog(page).getByRole("spinbutton", { name: "Class level" }).fill("3");
  await dialog(page).getByRole("spinbutton", { name: /Wisdom score|Ability score/i }).fill("18");
  await expect(dialog(page).getByRole("spinbutton", { name: "1st level base slots" })).toHaveValue("2");
  await expect(dialog(page).getByRole("spinbutton", { name: "1st level bonus slots" })).toHaveValue("1");
  await expect(dialog(page).getByRole("spinbutton", { name: "2nd level base slots" })).toHaveValue("1");
  // Override 1st-level base slots from 2 to 3.
  await dialog(page).getByRole("spinbutton", { name: "1st level base slots" }).fill("3");
  await modalButton(page, "Create worksheet").click();

  // 1st level has 3 base + 1 bonus + 1 domain = 5 open slots; 2nd level has 1 base + 1 bonus + 1 domain = 3.
  await expect(level(page, "1st level").locator("[data-slot]")).toHaveCount(5);
  await expect(level(page, "1st level")).toContainText("Bonus");
  await expect(level(page, "1st level")).toContainText("Domain · No conversion");
  await expect(level(page, "2nd level").locator("[data-slot]")).toHaveCount(3);

  // Add Wizard 1 as a second casting class with Int 16 (+1 1st-level bonus) and School slot.
  await button(page, "Add class").click();
  await dialog(page).getByRole("button", { name: /^Class \(spell list\) ·/ }).click();
  await modalButton(page, "Wizard").click();
  await expect(dialog(page).getByRole("checkbox", { name: "Fill slots from class progression" })).toBeChecked();
  await dialog(page).getByRole("spinbutton", { name: /Intelligence score|Ability score/i }).fill("16");
  await modalButton(page, "Add class").click();

  await expect(page.locator(".worksheet-roster")).toContainText("Cleric 3 · Wizard 1");
  await expect(level(page, "1st level")).toContainText("Wizard · Bonus");
  await expect(level(page, "1st level")).toContainText("Wizard · School");
  await expect(level(page, "1st level")).toContainText("Cleric · Domain · No conversion");

  await button(page, "Add a starting list").click();
  await modalButton(page, "Cleric cure").click();
  await expect(level(page, "Conversions")).toContainText("Cure Light Wounds");
  await button(page, "Spellbook").click();
  await expect(button(page, "Spellbook")).toHaveAttribute("aria-pressed", "true");
  await leaveWorksheet(page);
  const second = await context.newPage();
  await second.goto(spellcasting);
  await button(second, "Prepare").click();
  await button(second, "Casting setup").click();
  await dialog(second).locator("li").filter({ hasText: "Wizard" }).getByRole("button", { name: "Edit", exact: true }).click();
  await modalButton(second, "Remove class").click();
  await modalButton(second, "Remove class").click();
  await expect(button(second, "Spellbook")).toHaveCount(0);
  await second.close();
  await page.goBack();
  await expect(button(page, "In play")).toHaveAttribute("aria-pressed", "true");
  await expect(button(page, "Spellbook")).toHaveCount(0);
  await expect(level(page, "Conversions")).toContainText("Cure Light Wounds");

  // Manual setup at 5th level also creates 1st through 5th level.
  await button(page, "Prepare").click();
  await button(page, "Casting setup").click();
  await modalButton(page, "Reset worksheet").click();
  await modalButton(page, "Reset worksheet").click();
  await button(page, "Set up worksheet").click();
  await dialog(page).getByRole("button", { name: /^Highest spell level ·/ }).click();
  await modalButton(page, "5th level").click();
  await expect(dialog(page)).toContainText("Includes 1st through 5th level.");
  await dialog(page).getByRole("spinbutton", { name: /^Slots$/ }).fill("1");
  const label = dialog(page).getByRole("textbox", { name: "Class label" });
  await label.evaluate((input: HTMLInputElement) => {
    input.value = "X".repeat(61);
    input.dispatchEvent(new Event("input", { bubbles: true }));
  });
  await modalButton(page, "Create worksheet").click();
  await expect(dialog(page).getByRole("alert")).toHaveText("Invalid class configuration.");
  await label.fill("Custom caster");
  await modalButton(page, "Create worksheet").click();
  for (const name of ["1st level", "2nd level", "3rd level", "4th level", "5th level"]) {
    await expect(level(page, name)).toBeVisible();
  }
});

test("spell details wrap and the saved slot keeps Undo and focus clear of navigation", async ({ page }, info) => {
  const mobile = info.project.name === "mobile-chromium";
  await page.emulateMedia({ colorScheme: mobile ? "dark" : "light" });
  await page.goto(spellcasting);
  await expect(button(page, "Set up worksheet")).toBeVisible();
  const burning = corpusEntry("spell", "Burning Disarm");
  const peril = corpusEntry("spell", "Anticipate Peril");
  await writeWorksheetMeta(page, JSON.stringify({
    current: {
      version: 2,
      worksheet: {
        classes: [{ id: 1, name: "Elementalist Wizard", style: "individual", list: "Wizard", show_book: false }],
        levels: [{
          number: 1, pools: [],
          rows: [2, 3, 4, 5, 6].map(key => ({
            key, class_id: 1, spell: key === 2 ? burning.id : null, spent: false,
            notes: { label: "", nonconvertible: false, kind: key === 5 ? "bonus" : "standard" },
          })),
        }],
        book: [], conversions: [], next_key: 7,
      },
    },
  }));
  await page.reload();
  await assign(page, 2, peril.title);
  const saved = slot(page, 2);
  const undo = saved.getByRole("button", { name: "Undo last change" });
  await expect(saved.getByRole("button", { name: /^Anticipate Peril ·/ })).toBeFocused();
  await expect(saved).toContainText("Anticipate Peril saved.");
  await expect(undo).toBeVisible();
  await expect(slot(page, 1).locator(".worksheet-target")).toContainText("unattended metal");
  await expect(slot(page, 1).locator(".worksheet-gist")).toContainText("instantly become red hot");
  await expect(slot(page, 2)).not.toContainText("…");
  const rows = level(page, "1st level");
  const checkLayout = async () => {
    const problems = await rows.locator(".worksheet-target, .worksheet-gist, button").evaluateAll(elements =>
      elements.filter(el => {
        const { width, height } = el.getBoundingClientRect();
        if (!width && !height) return false;
        return el.scrollWidth > el.clientWidth || el.scrollHeight > el.clientHeight ||
          (el.matches("button") && (height < 44 || width < 44));
      }).map(el => el.textContent));
    expect(problems).toEqual([]);
    expect(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth)).toBe(true);
  };
  await checkLayout();
  if (info.project.name !== "webkit") {
    await info.attach("worksheet-inline-undo", { body: await page.screenshot(), contentType: "image/png" });
  }
  if (mobile) {
    await page.evaluate(() => window.scrollTo(0, document.body.scrollHeight));
    const first = slot(page, 1).getByRole("button", { name: /^Burning Disarm ·/ });
    await first.focus();
    const modes = (await page.locator(".worksheet-modes").boundingBox())!;
    expect((await first.boundingBox())!.y).toBeGreaterThanOrEqual(modes.y + modes.height);
    await page.emulateMedia({ colorScheme: "light" });
    await checkLayout();
    await page.setViewportSize({ width: 320, height: 700 });
    await page.evaluate(() => { document.documentElement.style.fontSize = "200%"; });
    const last = slot(page, 5).getByRole("button", { name: /^Prepare / });
    for (const theme of ["light", "dark"] as const) {
      await page.emulateMedia({ colorScheme: theme });
      await checkLayout();
      await last.focus();
      const box = (await last.boundingBox())!;
      const nav = (await page.getByRole("navigation", { name: "Primary" }).boundingBox())!;
      expect(box.y + box.height).toBeLessThanOrEqual(nav.y);
    }
  }
  await undo.press("Enter");
  await expect(saved).toContainText("Open slot");
  await expect(saved.getByRole("button", { name: /^Prepare Open slot/ })).toBeFocused();
  await expect(undo).toHaveCount(0);
});

test("keyboard choices and multiclass spellbook filters keep their context offline", async ({ page, context, browserName }, info) => {
  if (info.project.name === "chromium") await page.setViewportSize({ width: 1280, height: 900 });
  const haste = corpusEntry("spell", "Haste");
  const grease = corpusEntry("spell", "Grease");
  await page.goto(spellcasting);
  await setup(page, "Prepared", "2", true, "Wizard");

  const addClass = button(page, "Add class");
  await addClass.press("Enter");
  await expect(dialog(page).getByRole("heading", { name: "Add a casting class" })).toBeFocused();
  await page.keyboard.press("Escape");
  await expect(addClass).toBeFocused();
  await addClass.click();
  const trigger = dialog(page).getByRole("button", { name: /^Class \(spell list\) ·/ });
  await trigger.press("ArrowDown");
  await expect(modalButton(page, "All spells")).toBeFocused();
  await expect(dialog(page).getByText("Common classes", { exact: true })).toBeVisible();
  await expect(dialog(page).getByText("Other classes", { exact: true })).toBeVisible();
  const classFilter = dialog(page).getByRole("searchbox", { name: "Find a class" });
  await classFilter.fill("nothing matches this");
  await expect(dialog(page).getByText("No matching choices.")).toBeVisible();
  await classFilter.fill("sUmMoNeR");
  const summoner = modalButton(page, "Summoner");
  await classFilter.press("ArrowDown");
  await expect(summoner).toBeFocused();
  await summoner.press("Enter");
  await expect(trigger).toBeFocused();
  await expect(trigger).toHaveText(/Summoner/);
  await trigger.click();
  await classFilter.fill("Summoner");
  await expect(summoner).toHaveAttribute("aria-pressed", "true");
  await expect(summoner.locator(".choice-check")).toBeVisible();
  await page.emulateMedia({ forcedColors: "active" });
  await expect(summoner).toHaveCSS("outline-style", "solid");
  await classFilter.press("Escape");
  await expect(trigger).toBeFocused();
  await page.emulateMedia({ forcedColors: "none" });
  await dialog(page).getByRole("radio", { name: /Spontaneous/ }).check();
  await modalButton(page, "Add class").click();
  await expect(page.locator(".worksheet-roster")).toContainText(/Wizard.*Summoner/);

  await button(page, "Spellbook").click();
  const book = level(page, "Spellbook");
  const record = button(page, "Record a spell");
  await expect(button(page, "Restore all")).toHaveCount(0);
  await expect(book).toContainText("Your spellbook is empty");
  for (const entry of [haste, invisibility, magicMissile, light]) {
    await record.click();
    await expect(dialog(page).getByRole("heading", { name: "Record a spell" })).toBeFocused();
    const search = dialog(page).getByRole("searchbox", { name: "Find a spell" });
    await search.fill("No spell has this name");
    await expect(dialog(page).getByText(/No matching spells/)).toBeVisible();
    await search.fill(entry.title);
    const result = modalButton(page, entry.title);
    await expect(result.locator(".worksheet-school")).not.toBeEmpty();
    await expect(result.locator(".worksheet-gist")).not.toBeEmpty();
    if (entry === haste && browserName === "chromium") {
      await info.attach("multiclass-spell-picker", { body: await page.screenshot(), contentType: "image/png" });
    }
    await result.click();
    await expect(dialog(page).getByRole("heading", { name: entry.title, exact: true })).toBeFocused();
    await modalButton(page, "Record spell").click();
    await expect(book.getByRole("button", { name: entry.title, exact: true })).toBeVisible();
    await expect(record).toBeFocused();
  }
  const names = book.locator(".worksheet-name");
  await expect(names).toHaveText([light.title, magicMissile.title, haste.title, invisibility.title]);
  const hasteRow = book.getByRole("listitem").filter({ has: button(page, haste.title) });
  await expect(hasteRow.locator(".worksheet-school")).toContainText("2nd level");
  await button(page, "Class · All classes").click();
  await book.getByRole("button", { name: "Wizard", exact: true }).click();
  await expect(names).toHaveText([light.title, magicMissile.title, invisibility.title, haste.title]);
  await expect(hasteRow.locator(".worksheet-school")).toContainText("3rd level");

  const bookFind = book.getByRole("searchbox", { name: "Find in spellbook" });
  await bookFind.fill("hAsTe");
  await expect(book.getByRole("status")).toHaveText("1 spell");
  await button(page, "Spell level · All levels").click();
  await book.getByRole("button", { name: "2nd level", exact: true }).click();
  await expect(book.getByRole("status")).toContainText("No spells match");
  await button(page, "Spell level · 2nd level").click();
  await book.getByRole("button", { name: "3rd level", exact: true }).click();
  const readHaste = book.getByRole("button", { name: haste.title, exact: true });
  await readHaste.click();
  await dialog(page).getByRole("link", { name: "Open spell page", exact: true }).click();
  await expect(page).toHaveURL(new RegExp(haste.id + "$"));
  await page.goBack();
  await expect(readHaste).toBeFocused();
  await expect(bookFind).toHaveValue("hAsTe");

  const remove = book.getByRole("button", { name: "Remove Haste from spellbook", exact: true });
  await remove.click();
  await expect(dialog(page).getByRole("heading", { name: "Remove from spellbook?" })).toBeFocused();
  await modalButton(page, "Close").click();
  await expect(remove).toBeFocused();
  await bookFind.fill("");
  await button(page, "Spell level · 3rd level").click();
  await book.getByRole("button", { name: "All levels", exact: true }).click();
  if (browserName === "chromium") {
    for (const theme of ["light", "dark"] as const) {
      await page.emulateMedia({ colorScheme: theme });
      await book.getByRole("heading").scrollIntoViewIfNeeded();
      await info.attach("multiclass-spellbook-" + theme, { body: await page.screenshot(), contentType: "image/png" });
    }
  }

  await button(page, "Prepare").click();
  const wizard = level(page, "1st level").locator("[data-slot]").filter({ hasText: "Wizard" }).first();
  await wizard.getByRole("button", { name: /^Prepare / }).click();
  await expect(modalButton(page, "Spell list · My spellbook · 1st level")).toBeVisible();
  await candidate(page, magicMissile.title);
  await modalButton(page, "Prepare spell").click();
  await wizard.getByRole("button", { name: /^Swap / }).click();
  await candidate(page, magicMissile.title);
  await expect(modalButton(page, "Swap spell")).toBeDisabled();
  await expect(modalButton(page, "Swap spell")).toHaveAccessibleDescription(/already in this slot/);
  await modalButton(page, "Close").click();

  await button(page, "Add known spell (Summoner)").click();
  await expect(modalButton(page, "Spell list · Summoner · 1st level")).toBeVisible();
  await dialog(page).getByRole("searchbox", { name: "Find a spell" }).fill(magicMissile.title);
  await expect(dialog(page).getByText("0 spells", { exact: true })).toBeVisible();
  await candidate(page, grease.title);
  await modalButton(page, "Add spell").click();
  const shared = level(page, "1st level").locator("[data-slot]").filter({ hasText: grease.title });
  await shared.getByRole("button", { name: /^Edit / }).click();
  await dialog(page).getByRole("textbox", { name: "Spell note" }).fill("Summoner repertoire");
  await modalButton(page, "Save row").click();
  await button(page, "In play").click();
  await shared.getByRole("button", { name: /^Expend / }).click();
  await expect(level(page, "1st level").locator(".worksheet-pool-bar").filter({ hasText: "Summoner" })
    .getByRole("button", { name: "Restore one" })).toBeEnabled();
  await expect(level(page, "1st level")).toContainText("Summoner repertoire");
  await expect(wizard).toContainText(magicMissile.title);
  await expect(wizard).not.toContainText("Expended");

  await button(page, "Transfer worksheet").click();
  const exportField = dialog(page).getByRole("textbox", { name: "Export worksheet" });
  if (browserName === "chromium") {
    await context.grantPermissions(["clipboard-read", "clipboard-write"]);
    await modalButton(page, "Copy").click();
    await expect(dialog(page).getByRole("status")).toHaveText("Worksheet copied.");
    expect(await page.evaluate(() => navigator.clipboard.readText())).toBe(await exportField.inputValue());
  }
});

test("spellbook explains the record limit and allows removal from a full book", async ({ page }) => {
  await page.goto(spellcasting);
  await setup(page, "Prepared", "1", true, "Wizard");
  await button(page, "Transfer worksheet").click();
  const transfer = JSON.parse(await dialog(page).getByRole("textbox", { name: "Export worksheet" }).inputValue());
  transfer.worksheet.book = [...loadCorpus().entries.values()]
    .filter(entry => entry.kind === "spell" && entry.id !== magicMissile.id)
    .slice(0, 511).map(entry => entry.id).concat(magicMissile.id);
  expect(transfer.worksheet.book).toHaveLength(512);
  await dialog(page).getByRole("textbox", { name: "Import worksheet data" }).fill(JSON.stringify(transfer));
  await modalButton(page, "Review import").click();
  await modalButton(page, "Replace worksheet").click();
  await button(page, "Spellbook").click();
  const record = button(page, "Record a spell");
  await expect(record).toBeDisabled();
  await expect(record).toHaveAccessibleDescription(/up to 512 spells/);
  await level(page, "Spellbook").getByRole("searchbox", { name: "Find in spellbook" }).fill(magicMissile.title);
  await button(page, "Remove Magic Missile from spellbook").click();
  await modalButton(page, "Remove").click();
  await expect(record).toBeEnabled();
  await expect(record).toBeFocused();
});

async function pickClass(page: Page, name: string) {
  await dialog(page).getByRole("button", { name: /^Class \(spell list\) ·/ }).click();
  await modalButton(page, name).click();
}

test("spontaneous classes start with shared pools, and Edit class corrects a sorcerer saved as prepared", async ({ page }) => {
  await page.goto(spellcasting);
  await button(page, "Set up worksheet").click();
  const style = (name: string) => dialog(page).getByRole("radio", { name: new RegExp("^" + name) });
  // Each class differs in style from the one before it, so each check waits for its own class table.
  for (const [name, expected] of [
    ["Bard", "Spontaneous"], ["Cleric", "Prepared"], ["Oracle", "Spontaneous"], ["Arcanist", "Hybrid"],
    ["Summoner", "Spontaneous"], ["Wizard", "Prepared"], ["Red Mantis Assassin", "Spontaneous"],
    ["Investigator", "Prepared"], ["Inquisitor", "Spontaneous"], ["Druid", "Prepared"],
    ["Sorcerer", "Spontaneous"],
  ] as const) {
    await pickClass(page, name);
    await expect(style(expected), name).toBeChecked();
  }
  await expect(dialog(page).getByRole("checkbox", { name: "Include reusable cantrips" })).toBeChecked();
  await dialog(page).getByRole("spinbutton", { name: "Charisma score" }).fill("14");
  await modalButton(page, "Create worksheet").click();
  await expect(level(page, "Cantrips")).toBeVisible();

  // The row says what is left, because the pool's own line can be off screen.
  await button(page, "Add known spell").click();
  await candidate(page, magicMissile.title);
  await modalButton(page, "Add spell").click();
  await button(page, "In play").click();
  await expect(slot(page, 1)).toContainText("4 of 4 slots left");
  for (const left of [3, 2, 1, 0]) {
    await slot(page, 1).getByRole("button", { name: /^Expend / }).click();
    await expect(slot(page, 1)).toContainText(`${left} of 4 slots left`);
  }
  await expect(level(page, "1st level")).toContainText("0 of 4 slots available (4 includes 1 bonus)");

  const notes = { label: "", nonconvertible: false, kind: "standard" };
  await writeWorksheetMeta(page, JSON.stringify({
    current: {
      version: 2,
      worksheet: {
        classes: [{ id: 1, name: "Sorcerer", style: "individual", list: "Sorcerer", show_book: false, class_level: 1 }],
        levels: [{ number: 1, pools: [], rows: [
          { key: 2, class_id: 1, spell: magicMissile.id, spent: true, notes },
          { key: 3, class_id: 1, spell: corpusEntry("spell", "Grease").id, spent: false, notes },
          { key: 4, class_id: 1, spell: null, spent: false, notes },
        ] }],
        book: [], conversions: [], next_key: 5,
      },
    },
  }));
  await page.reload();
  await expect(level(page, "1st level")).toContainText("1 ready, 1 open, 1 spent");
  await button(page, "Prepare").click();
  await button(page, "Casting setup").click();
  await modalButton(page, "Edit").click();
  await expect(style("Prepared")).toBeChecked();
  await style("Spontaneous").check();
  await expect(dialog(page)).toContainText("Your slots become shared pools of the same size.");
  await modalButton(page, "Save").click();
  await expect(level(page, "1st level")).toContainText("2 of 3 slots available");
  await expect(slot(page, 1)).toContainText(magicMissile.title);
  await expect(slot(page, 2)).toContainText("Grease");
  await expect(slot(page, 3)).toHaveCount(0);
  await expect(button(page, "Undo last change")).toBeVisible();
});

test("the class table counts the slots that a class has at its level, and no others (#998)", async ({ page }) => {
  const field = (name: string) => dialog(page).getByRole("spinbutton", { name });
  const style = (name: string) => dialog(page).getByRole("radio", { name: new RegExp("^" + name) });
  const fromTable = dialog(page).getByRole("checkbox", { name: "Fill slots from class progression" });
  const reset = async () => {
    await button(page, "Casting setup").click();
    await modalButton(page, "Reset worksheet").click();
    await modalButton(page, "Reset worksheet").click();
    await button(page, "Set up worksheet").click();
  };
  await page.goto(spellcasting);
  await button(page, "Set up worksheet").click();

  // A paladin has no slots before level 4, and at level 4 only a bonus slot.
  await pickClass(page, "Paladin");
  const reason = dialog(page).getByRole("status").filter({ hasText: "spell slots" });
  await expect(reason).toHaveText("This class has no spell slots before level 4.");
  await modalButton(page, "Create worksheet").click();
  await expect(dialog(page).getByRole("alert")).toHaveText("This class has no spell slots before level 4.");
  await field("Class level").fill("4");
  await expect(reason).toHaveText("At class level 4, only an ability score of 12 or higher gives spell slots.");
  await field("Charisma score").fill("14");
  await expect(reason).toHaveCount(0);
  await modalButton(page, "Create worksheet").click();
  await expect(level(page, "1st level").locator("[data-slot]")).toHaveCount(1);
  await expect(level(page, "1st level")).toContainText("Bonus");

  // A domain slot belongs to prepared slots only, so it leaves the shared pool.
  await reset();
  await pickClass(page, "Cleric");
  await expect(style("Prepared")).toBeChecked();
  await field("Class level").fill("5");
  await field("Wisdom score").fill("18");
  await expect(dialog(page).getByRole("checkbox", { name: "Domain" })).toHaveCount(3);
  // A typed count stays when the style changes.
  await field("2nd level base slots").fill("6");
  await style("Spontaneous").check();
  await expect(dialog(page).getByRole("checkbox", { name: "Domain" })).toHaveCount(0);
  await expect(field("2nd level base slots")).toHaveValue("6");
  await modalButton(page, "Create worksheet").click();
  await expect(level(page, "1st level")).toContainText("4 of 4 slots available (4 includes 1 bonus)");
  await expect(level(page, "2nd level")).toContainText("7 of 7 slots available (7 includes 1 bonus)");

  // A style chosen before the class stays, and the class still fills the slots.
  await reset();
  await style("Hybrid").check();
  await pickClass(page, "Oracle");
  await expect(fromTable).toBeChecked();
  await expect(style("Hybrid")).toBeChecked();
  await field("Class level").fill("5");
  await modalButton(page, "Create worksheet").click();
  await expect(level(page, "1st level")).toContainText("6 of 6 slots available");
  await expect(level(page, "2nd level")).toContainText("4 of 4 slots available");

  // A shaman has one spirit magic slot for each spell level.
  await reset();
  await pickClass(page, "Shaman");
  await field("Class level").fill("3");
  await expect(dialog(page).getByRole("checkbox", { name: "Spirit" })).toHaveCount(2);
  await modalButton(page, "Create worksheet").click();
  await expect(level(page, "1st level").locator("[data-slot]")).toHaveText([/Open slot/, /Open slot/, /Spirit/]);
  await expect(level(page, "2nd level").locator("[data-slot]")).toHaveText([/Open slot/, /Spirit/]);
  await page.reload();
  await expect(level(page, "2nd level")).toContainText("Spirit");
});

test("a corrected level, a cantrip's class and the previous worksheet stay right on a multiclass sheet", async ({ page }) => {
  const rayOfFrost = corpusEntry("spell", "Ray of Frost");
  const burningHands = corpusEntry("spell", "Burning Hands");
  const roster = page.locator(".worksheet-roster");
  const setLevel = async (name: string, value: string) => {
    await button(page, "Casting setup").click();
    await dialog(page).locator("li").filter({ hasText: name }).getByRole("button", { name: "Level and slots", exact: true }).click();
    await dialog(page).getByRole("spinbutton", { name: "Class level" }).fill(value);
    await modalButton(page, "Apply slots").click();
    await expect(roster).toContainText(`${name} ${value}`);
  };
  await page.goto(spellcasting);
  await button(page, "Set up worksheet").click();
  await pickClass(page, "Cleric");
  await expect(dialog(page).getByRole("checkbox", { name: "Fill slots from class progression" })).toBeChecked();
  await dialog(page).getByRole("spinbutton", { name: "Class level" }).fill("15");
  await modalButton(page, "Create worksheet").click();
  await expect(level(page, "8th level")).toBeVisible();
  await setLevel("Cleric", "5");
  await expect(level(page, "3rd level").locator("[data-slot]")).toHaveCount(2);
  for (const name of ["4th level", "5th level", "6th level", "7th level", "8th level"]) {
    await expect(level(page, name)).toHaveCount(0);
  }

  await button(page, "Add class").click();
  await pickClass(page, "Wizard");
  await expect(dialog(page).getByRole("checkbox", { name: "Fill slots from class progression" })).toBeChecked();
  await dialog(page).getByRole("spinbutton", { name: "Class level" }).fill("3");
  await modalButton(page, "Add class").click();
  await expect(level(page, "1st level").locator(".worksheet-balance")).toHaveText("Cleric: 4 open · Wizard: 3 open");
  await setLevel("Cleric", "6");
  const second = level(page, "2nd level").locator("[data-slot]");
  await expect(second).toHaveText([/Cleric/, /Cleric/, /Cleric/, /Cleric/, /Wizard/, /Wizard/]);

  await level(page, "1st level").locator("[data-slot]").filter({ hasText: "Domain" }).getByRole("button", { name: /^Prepare / }).click();
  await dialog(page).getByRole("searchbox", { name: "Find a spell" }).fill(burningHands.title);
  await expect(dialog(page).getByText(/No matching spells/)).toBeVisible();
  await modalButton(page, "Search all spells").click();
  await expect(modalButton(page, burningHands.title)).toBeVisible();
  await expect(modalButton(page, "Spell list · All spells")).toBeFocused();
  await modalButton(page, "Close").click();

  await button(page, "Add cantrip").click();
  await dialog(page).getByRole("button", { name: /^Class ·/ }).click();
  await modalButton(page, "Wizard 3").click();
  await modalButton(page, "Choose a cantrip").click();
  await expect(modalButton(page, "Spell list · Wizard · Cantrips")).toBeVisible();
  await candidate(page, rayOfFrost.title);
  await modalButton(page, "Add spell").click();
  const frost = level(page, "Cantrips").locator("[data-slot]").filter({ hasText: rayOfFrost.title });
  await expect(frost.locator(".worksheet-note")).toHaveText("Wizard");
  await frost.getByRole("button", { name: /^Edit / }).click();
  await modalButton(page, "Class · Wizard 3").click();
  await modalButton(page, "Cleric 6").click();
  await modalButton(page, "Save row").click();
  await expect(frost.locator(".worksheet-note")).toHaveText("Cleric");

  // A reset keeps one copy. Restoring it exchanges the two worksheets, in both directions.
  await button(page, "Casting setup").click();
  await modalButton(page, "Reset worksheet").click();
  await modalButton(page, "Reset worksheet").click();
  await expect(page.getByText("Your previous worksheet, Cleric 6 · Wizard 3, is in Transfer worksheet.")).toBeVisible();
  await button(page, "Set up worksheet").click();
  await pickClass(page, "Sorcerer");
  await expect(dialog(page).getByRole("radio", { name: /^Spontaneous/ })).toBeChecked();
  await modalButton(page, "Create worksheet").click();
  await expect(roster).toHaveText("Sorcerer 1");
  for (const [previous, current] of [["Cleric 6 · Wizard 3", "Sorcerer 1"], ["Sorcerer 1", "Cleric 6 · Wizard 3"]]) {
    await button(page, "Transfer worksheet").click();
    await expect(dialog(page)).toContainText(`Previous worksheet: ${previous}.`);
    await modalButton(page, "Restore previous worksheet").click();
    await expect(dialog(page)).toContainText(`The current worksheet, ${current}, is kept`);
    await modalButton(page, "Restore").click();
    await expect(roster).toHaveText(previous);
  }
});

test("recording keeps the spellbook's class list and marks a recorded spell", async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 });
  await page.goto(spellcasting);
  await setup(page, "Prepared", "1", true, "Wizard");
  await button(page, "Spellbook").click();
  await button(page, "Record a spell").click();
  await expect(modalButton(page, "Spell list · Wizard")).toBeVisible();
  await candidate(page, magicMissile.title);
  // The dialog draws the same block as the spell's page: the strip holds the values used in play,
  // spell resistance stands under the saving throw, and nothing is cut at the edge.
  const cell = (label: string) => dialog(page).locator(".stat-strip .stat-cell")
    .filter({ has: page.locator("dt", { hasText: new RegExp(`^${label}$`) }) });
  await expect(cell("Casting time")).toBeVisible();
  await expect(cell("Saving throw")).toContainText("Spell resistance");
  const edges = await dialog(page).locator(".stat-block").first().evaluate((block) => {
    const right = block.getBoundingClientRect().right;
    return [...block.querySelectorAll("dt, dd")].filter((el) => el.getBoundingClientRect().right > right + 1).length;
  });
  expect(edges).toBe(0);
  await modalButton(page, "Record spell").click();
  await expect(level(page, "Spellbook").getByRole("button", { name: magicMissile.title, exact: true })).toBeVisible();

  await button(page, "Record a spell").click();
  await expect(modalButton(page, "Spell list · Wizard")).toBeVisible();
  await dialog(page).getByRole("searchbox", { name: "Find a spell" }).fill(magicMissile.title);
  await expect(modalButton(page, magicMissile.title).locator(".worksheet-school")).toContainText("In spellbook");
  await modalButton(page, magicMissile.title).click();
  await expect(modalButton(page, "Record spell")).toBeDisabled();
  await expect(modalButton(page, "Record spell")).toHaveAccessibleDescription("This spell is already in your spellbook.");
  await modalButton(page, "Close").click();

  await button(page, "Prepare").click();
  await button(page, "Add a starting list").click();
  await modalButton(page, "Cleric cure").click();
  await button(page, "In play").click();
  await expect(level(page, "Conversions")).toContainText("To convert, use the Expend action of the slot.");
});

test("a phone held sideways shows the first result of the picker and the error of an import (#980)", async ({ page }) => {
  await page.setViewportSize({ width: 844, height: 390 });
  await page.goto(spellcasting);
  await setup(page);
  await slot(page, 1).getByRole("button", { name: /^Prepare / }).click();
  await dialog(page).getByRole("searchbox", { name: "Find a spell" }).fill(bless.title);
  await expect(modalButton(page, bless.title)).toBeInViewport({ ratio: 0.99 });
  await modalButton(page, "Close").click();

  await button(page, "Transfer worksheet").click();
  await dialog(page).getByRole("textbox", { name: "Import worksheet data" }).fill("garbage");
  const alert = dialog(page).getByRole("alert");
  // A second try with the same text sets the same message, and must show it again.
  for (let attempt = 0; attempt < 2; attempt++) {
    const review = modalButton(page, "Review import");
    await review.evaluate((el) => el.scrollIntoView({ block: "end" }));
    await review.click();
    await expect(alert).not.toBeEmpty();
    await expect(alert).toBeInViewport({ ratio: 0.99 });
  }
});

test("Back closes one level of the dialog, stays in the tool and keeps a form's input (#971)", async ({ page }) => {
  const tool = /#\/quick\/spellcasting$/;
  const plain = () => expect.poll(() => page.evaluate(() => Boolean(history.state?.dialog))).toBe(false);
  await page.goto("#/quick");
  await page.getByRole("link", { name: "Spellcasting", exact: true }).click();

  // An untouched form closes.
  const count = dialog(page).getByRole("spinbutton", { name: /Slots/i });
  await button(page, "Set up worksheet").click();
  await expect(count).toBeVisible();
  await page.goBack();
  await expect(dialog(page)).toBeHidden();
  await expect(page).toHaveURL(tool);
  await expect(button(page, "Continue editing")).toHaveCount(0);

  // A form with input is put away, and comes back with it.
  await button(page, "Set up worksheet").click();
  await dialog(page).getByRole("radio", { name: /Prepared/ }).check();
  await count.fill("3");
  await page.goBack();
  await expect(dialog(page)).toBeHidden();
  await expect(page).toHaveURL(tool);
  await expect(page.getByRole("status").filter({ hasText: "Your changes are not saved yet." })).toBeVisible();
  await button(page, "Continue editing").click();
  await expect(count).toHaveValue("3");
  await page.goBack();
  await expect(dialog(page)).toBeHidden();
  await page.goForward();
  await expect(count).toHaveValue("3");
  await modalButton(page, "Close").click();
  await expect(dialog(page)).toBeHidden();
  await expect(button(page, "Continue editing")).toHaveCount(0);
  await plain();

  // The rules of a spell lie over the search that found it.
  await setup(page);
  await plain();
  await slot(page, 1).getByRole("button", { name: /^Prepare / }).click();
  await candidate(page, bless.title);
  await page.goBack();
  await expect(dialog(page).getByRole("searchbox", { name: "Find a spell" })).toHaveValue(bless.title);
  await page.goBack();
  await expect(dialog(page)).toBeHidden();
  await expect(page).toHaveURL(tool);

  // A save from the second level takes both history entries with it: one Back leaves the tool.
  await assign(page, 1, bless.title);
  await expect(dialog(page)).toBeHidden();
  await plain();
  await page.goBack();
  await expect(page.getByRole("heading", { name: "Tools", level: 1 })).toBeVisible();
});

/**
 * Stops each save that `arm()` announces when it is half done: the page's own transaction stays open
 * until `settle()`. `settle("fail")` aborts it, as a store that gives up does. `saves()` counts every
 * save since the call.
 */
async function holdSaves(page: Page) {
  await page.evaluate(() => {
    const w = window as any;
    const put = IDBObjectStore.prototype.put;
    w.saves = 0;
    IDBObjectStore.prototype.put = function (value: unknown, key?: IDBValidKey) {
      const request = put.call(this, value, key);
      if (this.name === "meta" && key === "spellcasting_worksheet") {
        w.saves++;
        if (w.armed) {
          w.armed = false;
          w.held = this.transaction;
          const until = performance.now() + 10_000;
          const keepAlive = () => {
            if (w.held && performance.now() < until) this.count().onsuccess = keepAlive;
          };
          keepAlive();
        }
      }
      return request;
    };
  });
  return {
    arm: () => page.evaluate(() => { (window as any).armed = true; }),
    held: () => page.waitForFunction(() => Boolean((window as any).held)),
    settle: (result: "fail" | "save") => page.evaluate((result) => {
      const w = window as any;
      const transaction = w.held;
      w.held = null;
      if (result === "fail") transaction.abort();
    }, result),
    saves: (): Promise<number> => page.evaluate(() => (window as any).saves),
  };
}

test("a failed save keeps the focus and a press during a save changes nothing (#991)", async ({ page }) => {
  await page.goto(spellcasting);
  await setup(page);
  await expect(button(page, "Prepare")).toBeFocused();
  const slots = level(page, "1st level").locator("[data-slot]");
  const add = level(page, "1st level").getByRole("button", { name: "Add open slot", exact: true });
  const edit = slot(page, 1).getByRole("button", { name: /^Edit / });
  const retry = button(page, "Retry");
  const alert = page.getByRole("alert");
  const heading = page.getByRole("heading", { name: "Spellcasting", level: 1 });
  const store = await holdSaves(page);

  // The pressed button waits with the focus. It and the other buttons ignore a press.
  await store.arm();
  await add.press("Enter");
  await store.held();
  await expect(add).toHaveAttribute("aria-disabled", "true");
  await page.keyboard.press("Enter");
  await edit.dispatchEvent("click");
  await expect(dialog(page)).toBeHidden();
  await expect(add).toBeFocused();
  await store.settle("fail");
  await expect(alert).toContainText("Could not save the worksheet");
  await expect(add).toBeEnabled();
  await expect(add).toBeFocused();
  await expect(slots).toHaveCount(2);

  // Retry stays for a second failure, and gives the focus to the heading when it goes.
  await store.arm();
  await retry.press("Enter");
  await store.held();
  await expect(retry).toHaveAttribute("aria-disabled", "true");
  await page.keyboard.press("Enter");
  await store.settle("fail");
  await expect(alert).toContainText("Could not save the worksheet");
  await expect(retry).toBeEnabled();
  await expect(retry).toBeFocused();
  await page.keyboard.press("Enter");
  await expect(slots).toHaveCount(3);
  await expect(retry).toHaveCount(0);
  await expect(heading).toBeFocused();
  expect(await store.saves()).toBe(3);

  // A form closes for its save. The button that opened it has the focus, and Retry has the input.
  await edit.press("Enter");
  await dialog(page).getByRole("textbox", { name: "Slot label" }).fill("Kept label");
  await store.arm();
  await page.keyboard.press("Enter");
  await store.held();
  await expect(dialog(page)).toBeHidden();
  await store.settle("fail");
  await expect(alert).toContainText("Could not save the worksheet");
  await expect(edit).toBeFocused();
  await retry.press("Enter");
  await expect(slot(page, 1)).toContainText("Kept label");

  // A save that finds the worksheet of another tab takes the page's buttons away.
  await writeWorksheetMeta(page, JSON.stringify({
    current: {
      version: 2,
      worksheet: {
        classes: [{ id: 1, name: "Cleric", style: "individual", list: "Cleric", show_book: false }],
        levels: [{
          number: 1, pools: [],
          rows: [{ key: 2, class_id: 1, spell: bless.id, spent: false, notes: { label: "", nonconvertible: false, kind: "standard" } }],
        }],
        book: [], conversions: [], next_key: 3,
      },
    },
  }));
  await add.press("Enter");
  await expect(alert).toContainText("changed in another tab");
  await expect(slots).toHaveCount(0);
  await expect(alert).toBeFocused();
  await retry.press("Enter");
  await expect(slot(page, 1)).toContainText(bless.title);
  await expect(retry).toHaveCount(0);
  await expect(heading).toBeFocused();
});
