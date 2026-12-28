import { readFileSync } from "node:fs";
import { join } from "node:path";
import type { Page } from "@playwright/test";
import { installedTest as test, expect, goOffline, GENERATED, loadCorpus } from "./fixtures";
import { searchField, searchFromHeader, waitControlled, waitResults } from "./helpers";

const frightened = "#/entry/ref/misc/frightened";
const shaken = "#/entry/ref/misc/shaken";
const panicked = "#/entry/ref/misc/panicked";
const excerpt = "A shaken character takes a -2 penalty on attack rolls, saving throws, skill checks, and ability checks.";

function bodyLink(page: Page, href: string) {
  return page.locator('.entry > .rich a[href="' + href + '"]').first();
}

test.beforeEach(async ({ page, context, server }) => {
  await page.goto(frightened);
  await waitControlled(page);
  // A copied profile can already have a controller while the first app boot
  // is still loading. Let it finish before cutting the connection in WebKit.
  const heading = page.getByRole("heading", { level: 1, name: "Frightened" });
  await expect(heading).toBeVisible();
  await goOffline(context, server);
  await page.reload();
  await expect(heading).toBeVisible();
  await server.clearLog();
});

test("Rule previews survive slow pointer travel and leave navigation to the link", async ({ page, context, hasTouch, server }) => {
  test.skip(hasTouch, "Mouse interaction");
  const link = bodyLink(page, shaken);
  const note = page.getByRole("tooltip");
  const requests: string[] = [];
  page.on("request", request => requests.push(request.url()));

  await link.hover();
  await expect(note).toBeHidden();
  await expect(note).toContainText("Shaken");
  await expect(page.locator('.rich [role="tooltip"]')).toHaveCount(0);
  await expect(note).toContainText("Rule · Core Rulebook p. 568");
  await expect(note.locator(":scope > span")).toHaveText(excerpt);
  await expect(note.getByRole("link")).toHaveCount(0);
  await expect(link).toHaveAccessibleName("shaken");
  await expect(link).toHaveAccessibleDescription(new RegExp(excerpt.slice(0, -1)));

  const trigger = (await link.boundingBox())!;
  const panel = (await note.boundingBox())!;
  const x = trigger.x + trigger.width / 2;
  await page.mouse.move(x, (panel.y + trigger.y + trigger.height) / 2);
  await page.waitForTimeout(450); // Longer than the leave grace period.
  await expect(note).toBeVisible();
  await page.mouse.move(x, panel.y + panel.height / 2);
  await page.waitForTimeout(450);
  await expect(note).toBeVisible();
  await page.mouse.move(1, 1);
  await expect(note).toBeHidden();

  for (let i = 0; i < 5; i++) {
    await link.hover();
    await bodyLink(page, panicked).hover();
  }
  await expect(note.locator("strong")).toHaveText("Panicked");
  await page.waitForTimeout(450);
  await expect(note.locator("strong")).toHaveText("Panicked");
  await page.keyboard.press("Escape");
  await expect(note).toBeHidden();
  expect(requests).toEqual([]);
  // The browser can check for service-worker updates after an offline reload.
  expect((await server.requests()).filter(path => !path.startsWith("sw.js"))).toEqual([]);

  const popup = context.waitForEvent("page");
  await link.click({ modifiers: ["ControlOrMeta"] });
  const opened = await popup;
  await expect(opened.getByRole("heading", { level: 1, name: "Shaken" })).toBeVisible();
  await opened.close();
  await expect(page).toHaveURL(new RegExp(frightened + "$"));
  await link.click();
  await expect(page.getByRole("heading", { level: 1, name: "Shaken" })).toBeVisible();
  await page.goBack();
  await expect(page.getByRole("heading", { level: 1, name: "Frightened" })).toBeVisible();
  await expect(note).toBeHidden();
});

test("Rule previews follow keyboard focus, fit above a low link, and dismiss on scroll", async ({ page, hasTouch }) => {
  test.skip(hasTouch, "Keyboard and mouse interaction");
  const first = bodyLink(page, shaken);
  const second = bodyLink(page, panicked);
  const note = page.getByRole("tooltip");
  await page.keyboard.press("Tab");
  await second.focus();
  await page.keyboard.press("Shift+Tab");
  await expect(first).toBeFocused();
  await expect(note.locator("strong")).toHaveText("Shaken");
  await expect(first).toHaveAccessibleDescription(new RegExp(excerpt.slice(0, -1)));
  await page.keyboard.press("Escape");
  await expect(note).toBeHidden();
  await expect(first).toBeFocused();
  await expect(first).toHaveAccessibleDescription("");
  await page.keyboard.press("Tab");
  await expect(second).toBeFocused();
  await expect(note.locator("strong")).toHaveText("Panicked");
  await page.keyboard.press("Tab");
  await expect(note).toBeHidden();
  await page.keyboard.press("Shift+Tab");
  await expect(second).toBeFocused();
  await expect(note.locator("strong")).toHaveText("Panicked");
  await page.keyboard.press("Enter");
  await expect(page.getByRole("heading", { level: 1, name: "Panicked" })).toBeVisible();
  await page.goBack();
  await expect(page.getByRole("heading", { level: 1, name: "Frightened" })).toBeVisible();
  await expect(note).toBeHidden();

  await page.setViewportSize({ width: 860, height: 900 });
  await page.evaluate(() => scrollTo(0, 0));
  const initial = (await second.boundingBox())!;
  const height = Math.ceil(initial.y + initial.height + 16);
  await page.setViewportSize({ width: 860, height });
  await second.hover();
  await expect(note).toHaveAttribute("data-side", "above");
  const anchor = (await second.boundingBox())!;
  const panel = (await note.boundingBox())!;
  expect(panel.x).toBeGreaterThanOrEqual(8);
  expect(panel.x + panel.width).toBeLessThanOrEqual(852);
  expect(panel.y + panel.height).toBeLessThan(anchor.y);
  await page.mouse.wheel(0, 100);
  await expect(note).toBeHidden();
});

test("Rule previews omit section links, options, and opening sentences that are too long", async ({ page, hasTouch }) => {
  test.skip(hasTouch, "Mouse interaction");
  const note = page.getByRole("tooltip");
  for (const [from, to] of [
    ["#/entry/ref/arc-warpriest/proselytizer", "#/entry/ref/rule/converting-npcs?a=successful-conversion"],
    ["#/entry/ref/class/rogue", "#/entry/ref/talent/fast-stealth"],
    ["#/entry/ref/misc/blinded", "#/entry/ref/rule/darkness"],
  ]) {
    await page.goto(from);
    await bodyLink(page, to).hover();
    await page.waitForTimeout(500); // Let an erroneous hover preview open.
    await expect(note).toBeHidden();
  }
});

test("A wrapped rule link stays usable without a broken hover path", async ({ page, hasTouch }) => {
  test.skip(hasTouch, "Mouse interaction");
  await page.goto("#/entry/ref/umr/ink-cloud");
  const link = bodyLink(page, "#/entry/ref/rule/concealment");
  await expect(link).toHaveText("total concealment");
  // Find a wrap with the current font metrics, then hover the first fragment.
  const first = await link.evaluate(el => {
    const paragraph = el.closest("p")!;
    for (let width = 520; width >= 240; width -= 5) {
      paragraph.style.width = width + "px";
      const rects = el.getClientRects();
      if (rects.length === 2) {
        const rect = rects[0];
        return { x: rect.left + rect.width / 2, y: rect.top + rect.height / 2 };
      }
    }
    throw new Error("Could not wrap total concealment");
  });
  await page.mouse.move(first.x, first.y);
  expect(await link.evaluate(el => el.matches(":hover"))).toBe(true);
  await page.waitForTimeout(550);
  await expect(page.getByRole("tooltip")).toBeHidden();
  await page.mouse.click(first.x, first.y);
  await expect(page.getByRole("heading", { level: 1, name: "Concealment" })).toBeVisible();
});

async function holdConcealmentRead(page: Page) {
  await page.goto("#/entry/ref/misc/blinded");
  await expect(page.getByRole("heading", { level: 1, name: "Blinded" })).toBeVisible();
  const shard = loadCorpus().catalog.entries.find(entry => entry.id === "ref/rule/concealment")!.shard;
  // Hold the Cache.match response after the dwell expires so navigation can invalidate the read.
  await page.evaluate(shard => {
    const match = Cache.prototype.match;
    Cache.prototype.match = async function (request, options) {
      const response = await match.call(this, request, options);
      if (String(request).includes(shard)) {
        await new Promise<void>(resume => Reflect.set(window, "resumePreviewRead", resume));
      }
      return response;
    };
  }, shard);
}

test("Scrolling during a delayed keyboard lookup cancels the preview", async ({ page, hasTouch }) => {
  test.skip(hasTouch, "Keyboard interaction");
  await holdConcealmentRead(page);
  await page.evaluate(() => { document.body.style.minHeight = "200vh"; });
  const link = bodyLink(page, "#/entry/ref/rule/concealment");
  await page.keyboard.press("Tab");
  await link.focus();
  await page.waitForFunction(() => Boolean(Reflect.get(window, "resumePreviewRead")));
  await page.evaluate(async () => {
    await new Promise(requestAnimationFrame);
    const scrolled = new Promise(resolve => window.addEventListener("scroll", resolve, { once: true }));
    window.scrollBy(0, 12);
    await scrolled;
    Reflect.get(window, "resumePreviewRead")();
  });
  await expect(link).toBeFocused();
  await expect(link).toBeInViewport({ ratio: 1 });
  await page.waitForTimeout(450);
  await expect(page.getByRole("tooltip")).toBeHidden();
  await expect(link).toHaveAccessibleDescription("");
});

test("A late offline rule read cannot replace a preview on the next entry", async ({ page, hasTouch }) => {
  test.skip(hasTouch, "Mouse interaction");
  await holdConcealmentRead(page);
  await bodyLink(page, "#/entry/ref/rule/concealment").hover();
  await page.waitForFunction(() => Boolean(Reflect.get(window, "resumePreviewRead")));
  await page.mouse.move(1, 1);
  await page.goto(frightened);
  await bodyLink(page, shaken).hover();
  const note = page.getByRole("tooltip");
  await expect(note.locator("strong")).toHaveText("Shaken");
  await page.evaluate(() => Reflect.get(window, "resumePreviewRead")());
  await page.waitForTimeout(450);
  await expect(note.locator("strong")).toHaveText("Shaken");
  await expect(note).toHaveCount(1);
});

test("A touch tap opens the rule directly, even after a mouse preview", async ({ page, hasTouch, server }) => {
  test.skip(!hasTouch, "Touch interaction");
  const link = bodyLink(page, shaken);
  const note = page.getByRole("tooltip");
  await link.tap();
  await expect(page.getByRole("heading", { level: 1, name: "Shaken" })).toBeVisible();
  await expect(note).toBeHidden();
  await page.goBack();
  await expect(page.getByRole("heading", { level: 1, name: "Frightened" })).toBeVisible();
  await link.hover(); // A mouse still works on a touch-first device.
  await expect(note.locator("strong")).toHaveText("Shaken");
  await link.tap();
  await expect(page.getByRole("heading", { level: 1, name: "Shaken" })).toBeVisible();
  await expect(note).toBeHidden();
  expect((await server.requests()).filter(path => !path.startsWith("sw.js"))).toEqual([]);
});

test.describe("Short spell lines", () => {
  const corpus = loadCorpus();
  const lists = JSON.parse(readFileSync(join(GENERATED, corpus.version, "lists.json"), "utf8"));
  function gist(id: string): string {
    const at = lists.spells.findIndex(([key]: string[]) => key === id);
    expect(at).toBeGreaterThanOrEqual(0);
    return lists.details[at][3];
  }

  test("a prose preview gives both sentences and the entry keeps its printed text", async ({ page, hasTouch }) => {
    test.skip(hasTouch, "Mouse preview");
    const id = "ref/spell/abeyance";
    const full = gist(id) + ".";
    expect(full).toContain(". ");
    await page.goto("#/entry/ref/spell/bestow-curse-greater");
    const link = bodyLink(page, "#/entry/" + id);
    // Scrolling cancels an in-flight preview. Finish it before hovering.
    await link.scrollIntoViewIfNeeded();
    await link.hover();
    await expect(page.getByRole("tooltip").locator(":scope > span")).toHaveText(full);
    await expect(link).toHaveAccessibleName("abeyance");
    await expect(link).toHaveAccessibleDescription(/Each curse only once per creature/);
    await link.click();
    await expect(page.getByTestId("entry-title")).toHaveText("Abeyance");
    await expect(page.locator(".entry")).toContainText("Abeyance suppresses the effects");
    await expect(page.locator(".entry")).not.toContainText(full);
  });

  test("a preview without list details skips the spell statistics", async ({ page, hasTouch }) => {
    test.skip(hasTouch, "Mouse preview");
    // Simulate an installed library with no readable list. No network fallback.
    await page.evaluate(() => {
      const match = Cache.prototype.match;
      Cache.prototype.match = function (request, options) {
        if (String(request).includes("/lists.json")) return Promise.resolve(undefined);
        return match.call(this, request, options);
      };
    });
    await page.goto("#/entry/ref/spell/bestow-curse-greater");
    const link = bodyLink(page, "#/entry/ref/spell/abeyance");
    await link.scrollIntoViewIfNeeded();
    await link.hover();
    await expect(page.getByRole("tooltip").locator(":scope > span")).toHaveText(
      "Abeyance suppresses the effects of a single curse on a creature.",
    );
  });

  test("All versions adds each numbered effect only to its own printed row", async ({ page }) => {
    for (const [family, count] of [
      ["beast-shape", 4], ["contact-entity", 4], ["summon-monster", 9], ["summon-natures-ally", 9],
    ] as const) {
      const base = "ref/spell/" + family;
      await page.goto("#/entry/" + base);
      await expect(page.getByTestId("entry-title")).toHaveText(corpus.entries.get(base)!.title);
      for (let number = 1; number <= count; number++) {
        const id = base + "-" + number;
        const row = page.locator(`.entry > .rich li:has(a[href="#/entry/${id}"])`).first();
        await expect(row).toContainText(gist(id) + ".");
        await expect(row.locator("a").first()).toHaveAccessibleName(corpus.entries.get(id)!.title);
        await expect(row).toContainText(/ · [A-Z].* [1-9]/);
      }
      if (family === "beast-shape") {
        const other = "ref/spell/magical-beast-shape";
        await expect(page.locator(`.entry > .rich li:has(a[href="#/entry/${other}"])`).first())
          .toHaveText(corpus.entries.get(other)!.title);
      }
    }
  });

  test("a mythic title and body match shows the matching words even on a phone", async ({ page }) => {
    await searchFromHeader(page, "fireball mythic extinguished");
    const link = page.locator('.results a[href^="#/entry/ref/spell/fireball/mythic"]');
    await expect(link.locator(".hit-snippet mark").filter({ hasText: /extinguished/i })).toBeVisible();
    await expect(link.locator(".hit-gist")).toHaveCount(0);
  });

  test("a title keeps ordinary excerpt styling until its effect arrives", async ({ page }) => {
    await page.evaluate(() => {
      const match = Cache.prototype.match;
      const ready = new Promise<void>(resolve => {
        window.addEventListener("release-lists", () => resolve(), { once: true });
      });
      Cache.prototype.match = async function (request, options) {
        if (String(request).includes("/lists.json")) await ready;
        return match.call(this, request, options);
      };
    });
    await searchFromHeader(page, "ironbeard");
    const link = page.locator('.results a[href="#/entry/ref/spell/ironbeard"]');
    await expect(link.locator(".hit-snippet")).toHaveCount(1);
    await expect(link.locator(".hit-gist")).toHaveCount(0);
    await page.evaluate(() => window.dispatchEvent(new Event("release-lists")));
    await expect(link.locator(".hit-gist")).toHaveText(gist("ref/spell/ironbeard").split(". ")[0] + ".");
  });

  test("a name and prepared slot show the effect and a body match keeps its words", async ({ page, server }) => {
    const requests: string[] = [];
    page.on("request", request => requests.push(request.url()));
    const id = "ref/spell/ironbeard";
    const main = gist(id).split(". ")[0] + ".";
    expect(gist(id)).toContain(". ");
    await searchFromHeader(page, "ironbea");
    const link = page.locator(`.results a[href="#/entry/${id}"]`);
    await expect(link.locator(".hit-snippet")).toHaveText(main);
    await expect(link.locator(".hit-snippet")).toBeVisible();
    await expect(link).toHaveAccessibleDescription(main);
    await expect(link).toHaveAccessibleName(/^Ironbeard\s*Spell$/);
    for (const query of ["ironbeard brushy", "brushy"]) {
      await searchField(page).fill(query);
      await waitResults(page, query);
      await expect(link.locator(".hit-snippet mark").filter({ hasText: /brushy/i })).toBeVisible();
      await expect(link.locator(".hit-snippet")).not.toContainText(main);
    }

    await page.goto("#/quick/spellcasting");
    await page.getByRole("combobox", { name: "Class", exact: true }).selectOption({ label: "Cleric" });
    await page.getByRole("spinbutton", { name: "Level", exact: true }).fill("3");
    await page.getByRole("spinbutton", { name: "Wisdom", exact: true }).fill("16");
    await page.getByRole("button", { name: "Create", exact: true }).click();
    const first = page.getByRole("region", { name: "1st level", exact: true });
    await first.getByRole("button", { name: "Prepare Open slot" }).first().click();
    await page.getByRole("searchbox", { name: "Find a spell" }).fill("Ironbeard");
    const pick = page.locator(".cast-pick .tool-row-name");
    await expect(pick).toHaveAccessibleDescription(main);
    await expect(pick).toHaveAccessibleName(/^Ironbeard.*Fort save/);
    await expect(pick.getByText(main, { exact: true })).toBeVisible();
    await pick.click();
    await page.keyboard.press("Escape");
    const prepared = first.locator(".cast-row .tool-row-name").first();
    await expect(prepared.getByText(main, { exact: true })).toBeVisible();
    await expect(prepared).toHaveAccessibleDescription(main);
    await expect(prepared).toHaveAccessibleName("Ironbeard Touch · Fort save (harmless)");
    expect(requests).toEqual([]);
    expect((await server.requests()).filter(path => !path.startsWith("sw.js"))).toEqual([]);
  });
});
