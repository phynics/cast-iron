import { test, installedTest, expect, loadCorpus } from "./fixtures";
import {
  afterRouteFrame, buildLibraryWithEntryPatch, buildUpdatedLibrary, corpusEntry, headingKeys, homeStars,
  installLibrary, showAllStars, waitControlled, waitHomeIdle, waitReady, writeMeta,
} from "./helpers";

const corpus = loadCorpus();
/** Ordinary entries the compiled library holds, so the test does not name one dataset's ids. */
const spells = corpus.catalog.entries.filter((entry) => entry.kind === "spell");
/** Distinct titles keep the Home list's link names unambiguous. */
const distinctSpells = spells.filter((entry, index) =>
  spells.findIndex((candidate) => candidate.title === entry.title) === index);
const legacyRows = [
  { entry_id: distinctSpells[0].id, title_snapshot: distinctSpells[0].title },
  { entry_id: distinctSpells[1].id, title_snapshot: distinctSpells[1].title },
  { entry_id: "missing-source/old-rule", title_snapshot: "Remembered Rule" },
];

const legacyProfile = async (page: import("./fixtures").Page) => {
  await page.evaluate((rows) => new Promise<void>((resolve, reject) => {
    const open = indexedDB.open("cast-iron", 1);
    open.onupgradeneeded = () => {
      const db = open.result;
      db.createObjectStore("meta");
      db.createObjectStore("bookmarks", { keyPath: "entry_id" });
      db.createObjectStore("collections", { keyPath: "id" });
    };
    open.onerror = () => reject(open.error);
    open.onsuccess = () => {
      const db = open.result;
      const tx = db.transaction(["bookmarks", "collections"], "readwrite");
      rows.forEach((row, i) => tx.objectStore("bookmarks").put({
        entry_id: row.entry_id, title_snapshot: row.title_snapshot,
        kind: row.entry_id.startsWith("missing-") ? "rule" : "spell", added_at: 10 + i,
        collection_ids: i < 2 ? ["old-collection"] : [],
      }));
      tx.objectStore("collections").put({ id: "old-collection", name: "Campaign notes", created_at: 1 });
      tx.oncomplete = () => { db.close(); resolve(); };
      tx.onerror = () => reject(tx.error);
    };
  }), legacyRows);
};

// Plain `test`: it writes a legacy profile before the install and restarts the profile offline.
test("Home keeps legacy collection members as unique stars across offline restart", async ({ openProfile }) => {
  let context = await openProfile();
  let page = await context.newPage();
  await page.goto("./");
  // Finish the initial manifest request before the next navigation. WebKit reports an
  // aborted in-flight fetch as a page error even though this is only fixture setup.
  await expect(page.getByRole("button", { name: "Download", exact: true })).toBeVisible();
  await legacyProfile(page);
  await installLibrary(page);
  await waitControlled(page);
  await context.close();

  context = await openProfile({ offline: true });
  page = await context.newPage();
  await page.goto("#/bookmarks");
  await waitReady(page);
  const rows = homeStars(page).getByRole("listitem");
  await expect(rows).toHaveCount(3);
  await expect(rows).toContainText(["Remembered Rule", distinctSpells[1].title, distinctSpells[0].title]);
  await expect(rows.filter({ hasText: "Remembered Rule" })).toContainText("Not in this library");
  await expect(page.getByRole("link", { name: "Books", exact: true })).toBeVisible();

  // The missing item has a usable Star control; it must not navigate away from Home.
  await showAllStars(page);
  await rows.filter({ hasText: "Remembered Rule" }).getByRole("button", { name: "Star Remembered Rule", exact: true }).click();
  await expect(rows).toHaveCount(2);
  await expect(page).toHaveURL(/#\/?$/);

  // Star state remains shared with the entry page.
  await page.goto(`#/entry/${distinctSpells[0].id}`);
  await expect(page.locator(".bookmark-toggle")).toHaveAttribute("aria-pressed", "true");
  await expect(page.locator(".bookmark-toggle")).toHaveAccessibleName(`Star ${distinctSpells[0].title}`);
});

installedTest("More than six starred entries stay independently openable and removable", async ({ page }) => {
  await installLibrary(page);
  await waitControlled(page);
  const distinct = distinctSpells.slice(0, 7);
  expect(distinct).toHaveLength(7);
  for (const stub of distinct) {
    await page.goto(`#/entry/${stub.id}`);
    await expect(page.locator(".bookmark-toggle")).toBeVisible();
    await page.locator(".bookmark-toggle").click();
    await expect(page.locator(".bookmark-toggle")).toHaveAttribute("aria-pressed", "true");
  }
  await page.goto("#/");
  const rows = homeStars(page).getByRole("listitem");
  await expect(rows).toHaveCount(6);
  const showAll = page.getByRole("button", { name: "All 7" });
  await expect(showAll).toHaveAttribute("aria-expanded", "false");
  await expect(showAll).toHaveAttribute("aria-controls", "home-bookmarks-list");
  await showAll.click();
  await expect(rows).toHaveCount(7);
  const showFewer = page.getByRole("button", { name: "Done" });
  await expect(showFewer).toHaveAttribute("aria-expanded", "true");
  await showFewer.click();
  await expect(rows).toHaveCount(6);
  await page.getByRole("button", { name: "All 7" }).click();
  await expect(rows).toHaveCount(7);
  const first = rows.filter({ has: page.getByRole("link", { name: distinct[0].title, exact: true }) });
  await first.getByRole("button", { name: `Star ${distinct[0].title}`, exact: true }).click();
  await expect(rows).toHaveCount(6);
  const last = distinct[6];
  await rows.filter({ has: page.getByRole("link", { name: last.title, exact: true }) })
    .getByRole("link", { name: last.title, exact: true }).click();
  await expect(page.getByRole("heading", { level: 1, name: last.title, exact: true })).toBeVisible();
  await expect(page.locator(".bookmark-toggle")).toHaveAttribute("aria-pressed", "true");
});

async function focusUndoWhenShown(page: import("./fixtures").Page) {
  // Take focus as soon as Undo appears, before the delayed move to the next star.
  await page.evaluate(() => {
    const undo = document.querySelector<HTMLButtonElement>(".home-undo button")!;
    const observer = new MutationObserver(() => {
      if (!undo.hidden) {
        observer.disconnect();
        undo.focus();
      }
    });
    observer.observe(undo, { attributes: true, attributeFilter: ["hidden"] });
  });
}

test("Heading stars distinguish repeated names, survive offline restart and keep keyboard focus", async ({ openProfile }) => {
  const entry = corpusEntry("rule", "Example Races");
  const hash = "#/entry/" + entry.id;
  const names = ["Dwarves", "Elves"].map(parent => parent + " › Defense Racial Traits");
  const keys = headingKeys(entry).filter(h => h.text === "Defense Racial Traits").map(h => h.key);
  expect(keys.slice(0, 2)).toEqual(["defense-racial-traits", "defense-racial-traits-2"]);
  let context = await openProfile();
  let page = await context.newPage();
  await installLibrary(page);
  await waitControlled(page);
  await page.goto(hash);
  const whole = page.locator(".bookmark-toggle");
  await expect(whole).not.toHaveAttribute("aria-disabled", "true");
  await whole.press("Enter");
  await expect(whole).toHaveAttribute("aria-pressed", "true");
  const trigger = page.getByRole("button", { name: "Star a heading", exact: true });
  await trigger.press("Enter");
  const picker = page.getByRole("combobox", { name: "Heading to star" });
  for (const [i, label] of names.entries()) {
    await picker.selectOption({ label });
    await expect(picker).toHaveValue(keys[i]!);
    const star = page.getByRole("button", { name: "Star " + entry.title + " › " + label, exact: true });
    await expect(star).toHaveAttribute("aria-pressed", "false");
    await picker.press("Tab");
    await expect(star).toBeFocused();
    await star.press("Space");
    await expect(star).toHaveAttribute("aria-pressed", "true");
    await expect(star).toBeFocused();
    await expect(whole).toHaveAttribute("aria-pressed", "true");
  }
  await picker.press("Escape");
  await expect(trigger).toBeFocused();
  await context.close();

  context = await openProfile({ offline: true });
  page = await context.newPage();
  await page.goto("#/");
  await waitReady(page);
  const section = homeStars(page);
  const link = (name: string) => section.getByRole("link", { name, exact: true });
  await expect(link(entry.title)).toHaveAttribute("href", hash);
  for (const [i, label] of names.entries()) {
    const row = link(entry.title + " › " + label);
    await expect(row).toHaveAttribute("href", hash + "?a=" + keys[i]);
    await row.press("Enter");
    const heading = page.locator("#h-" + keys[i]);
    await expect(heading).toBeFocused();
    await expect(heading).toBeInViewport();
    await expect.poll(() => heading.evaluate(node => {
      const top = Math.max(...[".app-header", ".page-index-bar"].map(selector =>
        document.querySelector(selector)?.getBoundingClientRect().bottom ?? 0));
      return node.getBoundingClientRect().top >= top - 1;
    })).toBe(true);
    await page.getByRole("button", { name: "Star a heading", exact: true }).click();
    await expect(page.getByRole("combobox", { name: "Heading to star" })).toHaveValue(keys[i]!);
    await expect(page.locator(".heading-star .star-btn")).toHaveAttribute("aria-pressed", "true");
    await page.goto("#/");
  }
  await showAllStars(page);
  const first = entry.title + " › " + names[0];
  await focusUndoWhenShown(page);
  await section.getByRole("button", { name: "Star " + first, exact: true }).press("Enter");
  await expect(link(first)).toHaveCount(0);
  await expect(link(entry.title)).toBeVisible();
  await expect(link(entry.title + " › " + names[1])).toBeVisible();
  await afterRouteFrame(page);
  await expect(page.getByRole("button", { name: "Undo", exact: true })).toBeFocused();
  await page.keyboard.press("Enter");
  await expect(link(first)).toHaveAttribute("href", hash + "?a=" + keys[0]);
  await expect(section.getByRole("button", { name: "Star " + first, exact: true })).toBeFocused();
});

test("Heading stars follow the rendered race traits, folded class and active revision", async ({ page, server }) => {
  test.setTimeout(180_000);
  const dodge = "ref/feat/dodge";
  const revision = buildLibraryWithEntryPatch("revised-heading", [dodge + "/teitr"], entry => {
    entry.body.push({ t: "heading", level: 3, anchor: "revised-only", content: [{ t: "text", v: "Revised only" }] });
  });
  try {
    await server.overlay(revision.dir);
    await installLibrary(page);
    await waitControlled(page);
    await page.goto("#/");
    await waitHomeIdle(page);
    await writeMeta(page, "disabled_books", []);
    await page.reload();
    await waitHomeIdle(page);

    const trigger = page.getByRole("button", { name: "Star a heading", exact: true });
    const picker = page.getByRole("combobox", { name: "Heading to star" });
    const wizard = corpusEntry("class", "Wizard");
    expect(headingKeys(wizard).some(h => h.text.toLowerCase() === "archetypes by feature")).toBe(true);
    await page.goto("#/entry/" + wizard.id);
    await trigger.click();
    await expect(picker).toBeVisible();
    await expect(picker.locator("option").filter({ hasText: /archetypes by feature/i })).toHaveCount(0);

    for (const [id, key, title] of [
      ["ref/race/elf", "trait-keen-senses", /Elf › .*Keen Senses/i],
      ["ref/race/elf", "pick-darkvision", /Elf › .*Darkvision/i],
      [dodge, "revised-only", /Dodge › Revised only/],
    ] as const) {
      const href = "#/entry/" + id;
      await page.goto(href);
      if (key === "pick-darkvision") {
        const alternate = page.locator(".alt-list li").filter({ has: page.locator(".alt-name > b", { hasText: /^Darkvision$/ }) });
        await alternate.locator(".alt-btn").click();
        await expect(page.locator("#h-pick-darkvision")).toBeVisible();
      }
      await trigger.click();
      await picker.selectOption(key);
      const star = page.locator(".heading-star .star-btn");
      await expect(star).not.toHaveAttribute("aria-disabled", "true");
      await star.click();
      await expect(star).toHaveAttribute("aria-pressed", "true");
      await page.goto("#/");
      const link = homeStars(page).getByRole("link", { name: title });
      await expect(link).toHaveAttribute("href", href + "?a=" + key);
      await link.press("Enter");
      await expect(page.locator("#h-" + key)).toBeFocused();
      await expect(page.locator("#h-" + key)).toBeInViewport();
      if (key === "pick-darkvision") {
        await page.locator(".feature-head").filter({ has: page.locator("#h-pick-darkvision") }).getByRole("button", { name: "Remove Darkvision" }).click();
        await expect(page.locator("#h-pick-darkvision")).toHaveCount(0);
        await page.goto("#/");
        await expect(link).toHaveAttribute("href", href);
        await expect(link).toContainText("Open Elf.");
      }
    }
    await page.goto("#/");
    await waitHomeIdle(page);
    await writeMeta(page, "disabled_books", ["the-elephant-in-the-room-feat-taxes-in-pathfinder"]);
    await page.reload();
    const gone = homeStars(page).getByRole("link", { name: /Dodge › Revised only/ });
    await expect(gone).toHaveAttribute("href", "#/entry/" + dodge);
    await expect(gone).toContainText("Open Dodge.");
  } finally {
    revision.cleanup();
  }
});

installedTest("Heading stars leave focus on Undo when the last star goes away", async ({ page }) => {
  await installLibrary(page);
  await waitControlled(page);
  await page.goto("#/entry/ref/class/wizard");
  await page.getByRole("button", { name: "Star a heading", exact: true }).click();
  await page.getByRole("combobox", { name: "Heading to star" }).selectOption("arcane-bond");
  const star = page.locator(".heading-star .star-btn");
  await expect(star).not.toHaveAttribute("aria-disabled", "true");
  await star.click();
  await expect(star).toHaveAttribute("aria-pressed", "true");
  await page.goto("#/");
  await showAllStars(page);
  await focusUndoWhenShown(page);
  await homeStars(page).getByRole("button", { name: /Star Wizard › Arcane Bond/ }).press("Enter");
  await expect(homeStars(page)).toHaveCount(0);
  await afterRouteFrame(page);
  await expect(page.getByRole("button", { name: "Undo", exact: true })).toBeFocused();
  await page.keyboard.press("Enter");
  await expect(homeStars(page).getByRole("link", { name: /Wizard › Arcane Bond/ })).toBeVisible();
});

test("Heading stars keep a missing heading and offer the parent after a library update", async ({ page, server }) => {
  test.setTimeout(300_000);
  const wizard = corpusEntry("class", "Wizard");
  const hash = "#/entry/" + wizard.id;
  const bond = headingKeys(wizard).find(h => h.key === "arcane-bond")!;
  expect(bond.text).toContain("Arcane Bond");
  const old = buildLibraryWithEntryPatch("old-heading", [wizard.id], entry => {
    entry.body.push({ t: "heading", level: 3, anchor: "former", content: [{ t: "text", v: "Former heading" }] });
  });
  const next = buildUpdatedLibrary("Heading removed");
  try {
    await server.overlay(old.dir);
    await installLibrary(page);
    await waitControlled(page);
    await page.goto(hash);
    await page.getByRole("button", { name: "Star a heading", exact: true }).click();
    for (const anchor of ["former", "arcane-bond"]) {
      await page.getByRole("combobox", { name: "Heading to star" }).selectOption(anchor);
      const star = page.locator(".heading-star .star-btn");
      await expect(star).not.toHaveAttribute("aria-disabled", "true");
      await star.click();
      await expect(star).toHaveAttribute("aria-pressed", "true");
      await expect(page.locator(".bookmark-toggle")).toHaveAttribute("aria-pressed", "false");
    }
    await server.overlay(next.dir);
    await page.goto("#/settings/about");
    await page.getByRole("button", { name: "Check now", exact: true }).click();
    await page.getByRole("button", { name: "Download library update" }).click();
    await expect(page.getByTestId("library-version")).toHaveAttribute("data-build", next.version, { timeout: 120_000 });
    await page.goto("#/");
    const stars = homeStars(page);
    const former = stars.getByRole("link", { name: /Wizard › Former heading/ });
    await expect(former).toContainText("Heading no longer in this library. Open Wizard.");
    await expect(former).toHaveAttribute("href", hash);
    await former.click();
    await expect(page.getByTestId("entry-title")).toBeInViewport();
    await page.goto("#/");
    await expect(former).toBeVisible();
    await stars.getByRole("link", { name: /Wizard › Arcane Bond/ }).click();
    await expect(page.locator("#h-arcane-bond")).toBeFocused();
    await expect(page.locator("#h-arcane-bond")).toBeInViewport();
  } finally {
    old.cleanup();
    next.cleanup();
  }
});
