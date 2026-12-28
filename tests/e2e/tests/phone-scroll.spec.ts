import { expect, installedTest as test, loadCorpus, type Locator, type Page } from "./fixtures";
import { afterRouteFrame, installLibrary, searchField, searchIcon, searchStrip, waitControlled, waitResults } from "./helpers";

test.use({ viewport: { width: 402, height: 874 }, hasTouch: true });

const { entries } = loadCorpus();
const offset = (page: Page) => page.evaluate(() => scrollY);
const top = (row: Locator) => row.evaluate(el => el.getBoundingClientRect().top);

test.beforeEach(async ({ page, context }) => {
  await installLibrary(page);
  await waitControlled(page);
  await context.setOffline(true);
});

// A locator tap can scroll a sticky control into view before pressing it, hiding the jump.
async function tap(page: Page, control: Locator) {
  const { x, y, width, height } = (await control.boundingBox())!;
  await page.touchscreen.tap(x + width / 2, y + height / 2);
}

test("Switching Known back to Per day keeps the last rows under the pinned strip (#1267)", async ({ page }) => {
  const id = "ref/class/sorcerer";
  expect(entries.has(id)).toBe(true);
  await page.goto(`#/entry/${id}?s=spell-table`);
  await expect(page.locator("#spell-table")).toBeInViewport();
  await expect(page.locator(".opt-rows > li").first()).toBeAttached();
  const strip = page.locator(".spell-strip");
  const panels = page.locator(".spell-panels");
  const visible = panels.locator(".spell-panel:not([hidden])");
  const row = (level: string) => visible.getByRole("button", { name: level + " level", exact: true });
  const last = row("20th");
  await last.evaluate(el => scrollBy(0, el.getBoundingClientRect().top - 446));
  await afterRouteFrame(page);
  const y = await offset(page);
  const at = await top(last);
  expect(Math.abs(at - 446)).toBeLessThan(2);
  expect(await top(panels)).toBeLessThan(0);
  await expect(row("17th")).toBeInViewport();
  await expect(strip).toHaveCSS("position", "sticky");
  // The rest of the page must still anchor. Check the scope even on engines that
  // don't reproduce the iPhone's shift after the outgoing panel becomes hidden.
  await expect(page.locator("html")).not.toHaveAttribute("data-restoring");
  if (await page.evaluate(() => CSS.supports("overflow-anchor", "none"))) {
    await expect(panels).toHaveCSS("overflow-anchor", "none");
    await expect(page.locator("html")).toHaveCSS("overflow-anchor", "auto");
  }
  for (const level of [1, 20]) {
    if (level === 20) await tap(page, last);
    for (const name of ["Known", "Per day", "Known", "Per day"]) {
      const button = strip.getByRole("button", { name, exact: true });
      await tap(page, button);
      await expect(button).toHaveAttribute("aria-pressed", "true");
      await afterRouteFrame(page);
      await expect(strip.locator("thead th").first()).toHaveText(`Level ${level}`);
      await expect(visible.locator(".table-wrap")).toHaveAttribute("aria-label", name === "Known" ? "Spells known" : "Spells per day");
      await expect(panels.locator("[hidden=until-found]")).toHaveCount(1);
      expect(Math.abs(await offset(page) - y)).toBeLessThan(2);
      expect(Math.abs(await top(last) - at)).toBeLessThan(2);
      // A hidden grid item after the visible one must not intercept taps either.
      expect(await last.evaluate(el => {
        const box = el.getBoundingClientRect();
        return el.contains(document.elementFromPoint(box.x + box.width / 2, box.y + box.height / 2));
      })).toBe(true);
    }
  }
  await last.focus();
  await page.keyboard.press("ArrowUp");
  await expect(row("19th")).toBeFocused();
  await expect(row("19th")).toHaveAttribute("aria-pressed", "true");

  // Large text scrolls horizontally. Exercise the Find in page handler with a
  // beforematch event on the hidden panel, then switch back with the keyboard.
  await page.evaluate(() => { document.documentElement.style.fontSize = "200%"; });
  await strip.locator(".table-wrap").evaluate(el => { el.scrollLeft = 90; });
  const left = () => visible.locator(".table-wrap").evaluate(el => el.scrollLeft);
  await expect.poll(left).toBe(90);
  await panels.locator("[hidden=until-found]").dispatchEvent("beforematch");
  await expect(strip.getByRole("button", { name: "Known" })).toHaveAttribute("aria-pressed", "true");
  await expect.poll(left).toBe(90);
  const daily = strip.getByRole("button", { name: "Per day" });
  await daily.press("Enter");
  await expect(daily).toHaveAttribute("aria-pressed", "true");
  await expect(row("19th")).toHaveAttribute("aria-pressed", "true");
  await expect.poll(left).toBe(90);
});

// This guards the structure from the iPhone experiment. Safari can still hit
// invisible links, so verifying the paint itself needs screenshots on iPhone.
async function phoneBars(page: Page, topBar: "search" | "header") {
  const nav = page.getByRole("navigation", { name: "Primary" });
  await expect(page.locator('nav[aria-label="Primary"]')).toHaveCount(1);
  await expect(page.locator('.app > header.app-header + nav[aria-label="Primary"]')).toHaveCSS("position", "fixed");
  await expect(nav).toBeInViewport({ ratio: 1 });
  await expect(nav.getByRole("link")).toHaveText(["Home", "Books", "Tools", "Settings"]);
  if (topBar === "search") {
    await expect(page.locator("header.app-header")).toBeHidden();
    await expect(searchField(page)).toBeInViewport();
  } else {
    await expect(searchField(page)).toBeHidden();
    await expect(searchIcon(page)).toBeInViewport();
  }
}

test("Primary tabs keep focus across the header breakpoint and work in Search (#1292)", async ({ page, browserName }) => {
  await page.goto("#/quick");
  await expect(page.getByRole("heading", { name: "Tools", level: 1 })).toBeVisible();
  await afterRouteFrame(page);
  const nav = page.getByRole("navigation", { name: "Primary" });
  const tools = nav.getByRole("link", { name: "Tools" });
  await tools.focus();
  await page.setViewportSize({ width: 768, height: 844 });
  await expect(page.locator('header.app-header > .brand + nav[aria-label="Primary"]')).toBeVisible();
  await expect(tools).toBeFocused();
  const tab = browserName === "webkit" ? "Alt+Tab" : "Tab";
  await page.keyboard.press(tab);
  const settings = nav.getByRole("link", { name: "Settings" });
  await expect(settings).toBeFocused();
  await page.keyboard.press(tab);
  const action = page.locator("header .header-action-btn");
  if (await action.isVisible()) {
    await expect(action).toBeFocused();
    await page.keyboard.press(tab);
  }
  await expect(searchIcon(page)).toBeFocused();
  await settings.focus();
  await page.setViewportSize({ width: 390, height: 844 });
  await phoneBars(page, "header");
  await expect(settings).toBeFocused();
  await page.keyboard.press("/");
  await expect(searchField(page)).toBeFocused();
  await phoneBars(page, "search");
  await settings.tap();
  await expect(settings).toHaveAttribute("aria-current", "page");
  await phoneBars(page, "header");
});

async function holdSpellText(page: Page) {
  await page.evaluate(() => {
    const match = Cache.prototype.match;
    const wait = new Promise<void>(resolve => window.addEventListener("resume-entry", () => resolve(), { once: true }));
    Cache.prototype.match = async function (request, options) {
      const url = request instanceof Request ? request.url : String(request);
      if (url.includes("/entries/spell-")) {
        Cache.prototype.match = match;
        await wait;
      }
      return match.call(this, request, options);
    };
  });
}

test("A deep spell result opens at the title and Back restores the filtered row (#1272)", async ({ page }) => {
  const search = "#/search?q=fire&kind=spell";
  await page.goto(search);
  await waitResults(page, "fire");
  await afterRouteFrame(page);
  // The first fifty hits depend on the active books. Remember the actual link,
  // so Back must find the same spell even if another row takes its place.
  const deep = page.locator('.results a.hit-link[href^="#/entry/ref/spell/"]:not([href*="?"])').nth(40);
  const href = (await deep.getAttribute("href"))!;
  const entry = entries.get(href.slice("#/entry/".length))!;
  expect(entry).toBeDefined();
  const link = page.locator(`.results a[href="${href}"]`);
  await link.evaluate(el => el.scrollIntoView({ block: "center" }));
  await afterRouteFrame(page);
  const searchY = await offset(page);
  expect(searchY).toBeGreaterThan(1500);
  await phoneBars(page, "search");
  const at = await top(link);
  const searchId = await page.evaluate(() => history.state.scrollId);
  // Safari can report zero on the loading view, then bring the old offset back.
  // Check that the app moves the still-scrollable list before replacing it.
  const early = () => page.evaluate(() => (window as unknown as { listResets: number[] }).listResets);
  await page.evaluate(() => {
    const resets: number[] = [];
    Object.assign(window, { listResets: resets });
    const scroll = window.scrollTo.bind(window);
    window.scrollTo = ((...args: unknown[]) => {
      if (args[1] === 0 && location.hash.startsWith("#/entry/") && document.querySelector(".results")) {
        resets.push(scrollY);
      }
      return (scroll as (...args: unknown[]) => void)(...args);
    }) as typeof window.scrollTo;
  });
  // Hold the actual cached text until the short loading page has painted. This
  // makes the guard observable even where the browser never follows the footer.
  await holdSpellText(page);
  await tap(page, link);
  await expect(page.locator("article.entry .status")).toHaveText("Loading entry…");
  await expect(page.locator("main")).toBeFocused();
  await afterRouteFrame(page);
  const root = page.locator("html");
  await expect(root).toHaveAttribute("data-restoring", "");
  expect(await offset(page)).toBe(0);
  expect(await early()).toEqual([searchY]);
  const saved = await page.evaluate(id => {
    const places = JSON.parse(sessionStorage.getItem("cast-iron.places")!);
    return new Map(places.entries).get(id);
  }, searchId);
  expect(saved).toMatchObject({ y: searchY, control: { selector: `[id="hit-${entry.id}"]`, top: at } });
  await page.evaluate(() => window.dispatchEvent(new Event("resume-entry")));
  const title = page.getByTestId("entry-title");
  await expect(title).toHaveText(entry.title);
  await afterRouteFrame(page);
  await expect(title).toBeInViewport();
  await phoneBars(page, "header");
  expect(await offset(page)).toBe(0);
  await expect(root).toHaveAttribute("data-restoring", "");

  await page.evaluate(() => scrollBy(0, 120));
  await expect(root).not.toHaveAttribute("data-restoring");
  await afterRouteFrame(page);
  expect(await offset(page)).toBe(120);
  await page.goBack();
  await expect.poll(() => new URL(page.url()).hash).toBe(search);
  await expect(link).toBeFocused();
  await expect(searchStrip(page).getByRole("button")).toContainText("Spells");
  await phoneBars(page, "search");
  await afterRouteFrame(page);
  expect(Math.abs(await top(link) - at)).toBeLessThan(2);
  await page.goForward();
  await expect(title).toHaveText(entry.title);
  await expect.poll(() => offset(page)).toBe(120);
  await phoneBars(page, "header");
  expect(await early()).toEqual([searchY]);

  // Forward left Search without pressing a link. Only its position is restored.
  await page.goBack();
  await expect.poll(() => new URL(page.url()).hash).toBe(search);
  await waitResults(page, "fire");
  await afterRouteFrame(page);
  expect(Math.abs(await offset(page) - searchY)).toBeLessThan(2);
  expect(Math.abs(await top(link) - at)).toBeLessThan(2);
  await page.goto("#/entry/ref/class/sorcerer?s=spell-table");
  await expect(page.locator("#spell-table")).toBeInViewport();
  expect(await early()).toEqual([searchY]);
});

test("Touch of Combustion returns to its row when the results arrive late (#1272)", async ({ page }) => {
  const id = "ref/spell/touch-of-combustion";
  const spell = entries.get(id)!;
  expect(spell).toBeDefined();
  await page.goto("#/books/manage");
  await page.getByRole("button", { name: "Paizo Rulebooks", exact: true }).click();
  await expect(page.getByRole("status").filter({ hasText: "Applied Paizo Rulebooks." })).toBeVisible();
  const search = "#/search?q=fire&kind=spell";
  await page.setViewportSize({ width: 402, height: 754 });
  await page.goto(search);
  await waitResults(page, "fire");
  const hit = page.locator(`.results a[href="#/entry/${id}"]`);
  await expect(hit).toBeAttached();
  await afterRouteFrame(page);
  await page.evaluate(() => scrollTo(0, document.documentElement.scrollHeight));
  await afterRouteFrame(page);
  const y = await offset(page);
  const rowTop = await top(hit);
  const key = await page.evaluate(() => history.state.scrollId);
  expect(y).toBeGreaterThan(1500);
  await expect(hit).toBeInViewport();
  await tap(page, hit);
  await expect(page.getByTestId("entry-title")).toHaveText(spell.title);
  await afterRouteFrame(page);
  expect(await offset(page)).toBe(0);
  await page.setViewportSize({ width: 402, height: 714 });

  // Hold the paint yield in ensure_index through both arrival and settle.
  // On iPhone a positive request into the empty list can clamp back to zero
  // even *after* the loaded row receives focus. Observe writes, not scrollY.
  const gate = await page.evaluateHandle(({ search, id }) => {
    const schedule = window.setTimeout;
    const scroll = window.scrollTo.bind(window);
    const queued: (() => void)[] = [];
    const writes: { top: number; loaded: boolean }[] = [];
    window.setTimeout = ((callback: TimerHandler, ms?: number, ...args: unknown[]) => {
      if (ms === 0 && location.hash === search && typeof callback === "function") {
        queued.push(() => callback(...args));
        return -1;
      }
      return schedule(callback, ms, ...args);
    }) as typeof window.setTimeout;
    window.scrollTo = ((...args: unknown[]) => {
      const top = typeof args[0] === "number" ? args[1] : (args[0] as ScrollToOptions)?.top;
      if (location.hash === search && typeof top === "number" && top > 0) {
        writes.push({ top, loaded: !!document.getElementById("hit-" + id) });
      }
      (scroll as (...args: unknown[]) => void)(...args);
    }) as typeof window.scrollTo;
    return {
      writes,
      resume() {
        window.setTimeout = schedule;
        for (const run of queued) run();
      },
    };
  }, { search, id });
  await page.goBack();
  await expect(page.locator(".results-region .result-count")).toContainText("Loading search index…");
  await afterRouteFrame(page);
  await expect(hit).not.toBeAttached();
  await expect(page.locator("html")).toHaveAttribute("data-restoring", "");
  expect(await page.evaluate(() => history.state.scrollId)).toBe(key);
  expect(await gate.evaluate(g => g.writes)).toEqual([]);
  await gate.evaluate(g => g.resume());
  await waitResults(page, "fire");
  await afterRouteFrame(page);
  const writes = await gate.evaluate(g => g.writes);
  expect(writes).toContainEqual({ top: y, loaded: true });
  expect(writes.filter(write => !write.loaded)).toEqual([]);
  expect(Math.abs(await offset(page) - y)).toBeLessThan(2);
  await expect(hit).toBeFocused();
  expect(Math.abs(await top(hit) - rowTop)).toBeLessThan(2);

  // A scroll without a preceding input event after handoff is the reader's.
  await page.evaluate(() => scrollTo(0, 0));
  await expect(page.locator("html")).not.toHaveAttribute("data-restoring");
  await afterRouteFrame(page);
  expect(await offset(page)).toBe(0);
});

test("An iPhone replay of the Search offset leaves the entry at its title (#1320)", async ({ page }) => {
  await checkSearchReplay(page, "scroll");
});

test("Safari can expose the Search offset only at scrollend before clamping it (#1320)", async ({ page }) => {
  await checkSearchReplay(page, "scrollend");
});

async function checkSearchReplay(page: Page, event: "scroll" | "scrollend") {
  await page.goto("#/books/manage");
  await page.getByRole("button", { name: "Paizo Rulebooks", exact: true }).click();
  await expect(page.getByRole("status").filter({ hasText: "Applied Paizo Rulebooks." })).toBeVisible();
  await page.setViewportSize({ width: 402, height: 748 });
  await page.evaluate(() => document.documentElement.style.fontSize = "135%");
  const search = "#/search?q=fire&kind=spell";
  await page.goto(search);
  await waitResults(page, "fire");
  const link = page.locator('.results a[href="#/entry/ref/spell/touch-of-combustion"]');
  await link.evaluate(el => scrollBy(0, el.getBoundingClientRect().top - 365));
  await afterRouteFrame(page);
  const y = await offset(page);
  const at = await top(link);
  expect(y).toBeGreaterThan(1500);
  // Keep the synthetic replay within the browser's correction window even on a slow runner.
  const start = Date.now();
  await page.clock.setFixedTime(start);
  if (event === "scrollend") await holdSpellText(page);
  await tap(page, link);
  if (event === "scrollend") {
    // Make the cold load take 2.5 seconds before the text mounts. Advancing
    // time after mount would simulate a reader scrolling after the deadline.
    await expect(page.locator("article.entry .status")).toHaveText("Loading entry…");
    await afterRouteFrame(page);
    await page.clock.setFixedTime(start + 2500);
    await page.evaluate(() => window.dispatchEvent(new Event("resume-entry")));
  }
  const title = page.getByTestId("entry-title");
  await expect(title).toHaveText("Touch of Combustion");
  await afterRouteFrame(page);
  await expect(title).toBeInViewport();

  // iOS reported the old Search offset on the first unsolicited scroll,
  // even beyond the bottom of this entry. Desktop engines clamp immediately.
  const bottom = await page.evaluate(({ oldY, event }) => {
    scrollTo(0, oldY);
    const clamped = scrollY;
    const original = Object.getOwnPropertyDescriptor(window, "scrollY");
    Object.defineProperty(window, "scrollY", { configurable: true, value: oldY });
    try {
      document.dispatchEvent(new Event(event, { bubbles: true }));
    } finally {
      if (original) Object.defineProperty(window, "scrollY", original);
      else Reflect.deleteProperty(window, "scrollY");
    }
    return clamped;
  }, { oldY: y, event });
  expect(bottom).toBeGreaterThan(0);
  expect(bottom).toBeLessThan(y);
  await afterRouteFrame(page);
  expect(await offset(page)).toBe(0);
  await expect(title).toBeInViewport();

  await page.evaluate(() => scrollBy(0, 120));
  await afterRouteFrame(page);
  expect(await offset(page)).toBe(120);
  await page.goBack();
  await expect(page).toHaveURL(url => url.hash === search);
  await expect(link).toBeFocused();
  await expect.poll(async () => Math.abs(await top(link) - at)).toBeLessThan(2);
  await page.goForward();
  await expect(title).toHaveText("Touch of Combustion");
  await expect.poll(() => offset(page)).toBe(120);
}
