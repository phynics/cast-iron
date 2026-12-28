import type { Locator, Page } from "@playwright/test";
import { installedTest as test, expect, goOffline, loadCorpus } from "./fixtures";
import { withFailureTimeline } from "./failure-timeline";
import {
  afterRouteFrame,
  allSpellRows,
  bodyHeadings,
  bodyLinks,
  bookReadingOrder,
  bookSources,
  bookTrees,
  chapterLinks,
  corpusEntry,
  firstEntry,
  homeStars,
  installLibrary,
  leaveSearch,
  letterId,
  openBookEntry,
  openSearch,
  openSearchFilter,
  pathToEntry,
  searchField,
  searchIcon,
  searchStrip,
  seedHome,
  showAllStars,
  waitControlled,
  waitHomeIdle,
  waitReady,
  writeMeta,
} from "./helpers";

/**
 * A placed rule article long enough for the keyboard walk: more than ten headings, at
 * least one typed cross-reference, and a following entry in its book. The ids and chapter
 * structure change with the corpus, so the test asks the compiled library for the article
 * instead of naming one. Take the shortest such article: the walk visits every section, and
 * the longest subsystem took several minutes under WebKit.
 */
function readingTarget() {
  const entries = [...loadCorpus().entries.values()];
  const books = bookTrees();
  const place = new Map<string, { book: (typeof books)[number]; order: string[] }>();
  for (const book of books) {
    const order = bookReadingOrder(book);
    for (const id of order) if (!place.has(id)) place.set(id, { book, order });
  }
  const candidates = entries
    .filter((entry) =>
      entry.kind === "rule" &&
      bodyHeadings(entry).filter((heading) => heading.text.trim()).length > 10 &&
      bodyLinks(entry.body).length > 0 &&
      place.has(entry.id) &&
      place.get(entry.id)!.order.indexOf(entry.id) < place.get(entry.id)!.order.length - 1)
    .sort((a, b) => bodyHeadings(a).length - bodyHeadings(b).length);
  const target = candidates[0];
  if (!target) throw new Error("The compiled corpus has no placed rule article for the keyboard reading test.");
  return { target, book: place.get(target.id)!.book };
}

test("Keyboard reading traverses a complete subsystem offline and preserves book history", async ({ page, context, server }) => {
  // The walk visits every contents stop, then goes forward and back in the book. On the
  // canonical library it takes about 100-115 s on a quiet machine and up to about 200 s under
  // load; the shortest candidate still walks more than ten sections, and the ceiling keeps
  // headroom for the chapter page that now precedes the article.
  // The per-step assertions still fail fast; only the whole-walk ceiling moves.
  test.setTimeout(300_000);
  await installLibrary(page); await waitControlled(page); await goOffline(context, server);
  const { target, book } = readingTarget();
  expect(pathToEntry(book.chapters, target.id)).not.toBeNull();

  // Follow the visible book tree, rather than inventing a category rules route.
  await openBookEntry(page, book, target.id, { keys: true });
  await expect(page.locator("h1")).toHaveText(target.title);
  const start = page.url();
  // The index is a column beside the text at this width. Its first row is the top of the page.
  const contents = page.locator("#page-index-panel");
  await expect(contents.getByRole("link").first()).toBeVisible();
  // The reader derives a heading id even when the compiler stored no explicit anchor.
  const ids = await page.locator(".rich :is(h2,h3,h4,h5,h6)[id]").evaluateAll((els) => els.map((el) => el.id));
  const links = await contents.locator("a[href*='a=']").evaluateAll((els) => els.map((a) => ({ href: a.getAttribute("href")!, text: a.textContent! })));
  expect(ids.length).toBeGreaterThan(10);
  // The reader namespaces every rendered id, and derives one for an unanchored heading.
  const anchors = links.map((link) => new URLSearchParams(link.href.split("?")[1]).get("a")!);
  expect(anchors).toEqual(ids.map((id) => (id.startsWith("h-") ? id.slice(2) : id)));
  // Every row of the index must reach a uniquely rendered section of this subsystem.
  for (const [index] of links.entries()) {
    await contents.locator(`a[href="${links[index].href}"]`).press("Enter");
    await expect.poll(() => page.evaluate((anchor) => {
      const el = document.getElementById(`h-${anchor}`);
      if (!el) return false;
      const top = el.getBoundingClientRect().top;
      return top >= 0 && top < innerHeight;
    }, anchors[index])).toBe(true);
  }
  await page.keyboard.press("ControlOrMeta+End");
  const next = page.locator('.book-steps a[rel="next"]');
  await expect(next).toBeVisible();
  const nextTitle = (await next.locator(".step-title").innerText()).trim();
  await next.press("Enter");
  await expect(page.locator("h1")).not.toHaveText(target.title);
  await expect(page.locator("h1")).toHaveText(nextTitle);
  // Same focus move as below: wait for it, or the Enter on "previous" lands on <main>.
  await expect(page.locator("main#main")).toBeFocused();
  await page.locator('.book-steps a[rel="prev"]').press("Enter");
  await expect(page.locator("h1")).toHaveText(target.title);
  // The route change moves focus to <main> on the next frame. Wait for it before the next key,
  // or the Enter can land on <main> instead of the cross-reference link.
  await expect(page.locator("main#main")).toBeFocused();
  // Follow an actual typed cross-reference from this article.
  const cross = page.locator('.entry > .rich a[href^="#/entry/"]').first();
  await expect(cross).toBeAttached();
  await cross.press("Enter");
  const other = page.url();
  expect(other).not.toBe(start);
  await page.goBack(); await expect(page.locator("h1")).toHaveText(target.title);
  await page.goForward(); await expect.poll(() => page.url()).toBe(other);
});

test("Keyboard controls expose focus and native disclosure state at phone and desktop widths", async ({ page, browserName }) => {
  await installLibrary(page);
  // A letter the compiled spell list has, so the jump control exists in both libraries.
  const letter = firstEntry("a spell", (entry) => entry.kind === "spell").title[0].toUpperCase();
  // WebKit on macOS uses Option-Tab to include buttons in sequential navigation.
  const tabKey = browserName === "webkit" ? "Alt+Tab" : "Tab";
  for (const width of [390, 1280]) {
    await page.setViewportSize({ width, height: 844 });
    await page.goto("#/");
    // Route changes focus the reading area on the next frame. Test controls after that settles.
    await page.evaluate(() => new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(() => resolve(null)))));
    await searchIcon(page).focus();
    await page.keyboard.press(tabKey);
    const focused = page.locator(":focus");
    await expect(focused).toHaveCount(1);
    expect(await focused.evaluate(el => {
      const s = getComputedStyle(el);
      return s.outlineStyle !== "none" && parseFloat(s.outlineWidth) >= 2;
    })).toBe(true);
    await expect(page.getByRole("navigation", { name: "Primary" }).getByRole("link", { name: "Home", exact: true })).toHaveAttribute("aria-current", "page");
    await page.goto("#/browse/kind/spell");
    await expect(page.locator(".entry-list a").first()).toBeVisible();
    const jump = page.getByRole("link", { name: `Jump to ${letter}`, exact: true });
    if (width < 1024) {
      // On a phone the letters are in a sheet, and each is a full touch target.
      const open = page.locator(".group-jump");
      await open.focus(); await page.keyboard.press("Enter");
      await expect(jump).toBeVisible();
      const rect = await jump.boundingBox();
      expect(rect!.width).toBeGreaterThanOrEqual(44); expect(rect!.height).toBeGreaterThanOrEqual(44);
    }
    await jump.focus(); await page.keyboard.press("Enter");
    const group = page.locator(`#${letterId(letter)}`);
    await expect.poll(() => group.evaluate(el => el.getBoundingClientRect().top)).toBeGreaterThanOrEqual(0);
    await expect(group.locator(".letter-head")).toBeFocused();
    expect(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth)).toBe(true);
  }
});

test("Keyboard focus stays clear of the fixed bars and small links keep a 44 px target at phone width (#12)", async ({ page, browserName, context, server }) => {
  await installLibrary(page);
  await waitControlled(page);
  await goOffline(context, server);
  const tabKey = browserName === "webkit" ? "Alt+Tab" : "Tab";
  await page.setViewportSize({ width: 390, height: 844 });
  const settle = () => page.evaluate(() => new Promise((resolve) => requestAnimationFrame(() => requestAnimationFrame(() => resolve(null)))));

  // H1: walking a book's chapters, a focused control never sits under the bottom tab bar.
  await page.goto("#/browse/book/core-rulebook");
  // The heading appears before the cached chapters load. Starting there can tab into the
  // footer while the list is still empty, and rendering it then pushes the focused link down.
  await expect(chapterLinks(page).first()).toBeVisible();
  await expect(page.locator("main#main")).toBeFocused();
  await searchIcon(page).focus();
  const nav = page.getByRole("navigation", { name: "Primary" });
  await expect(nav).toBeVisible();
  let scrolled = 0;
  let reachedChapters = false;
  let reachedLastChapter = false;
  for (let step = 0; step < 40; step++) {
    await page.keyboard.press(tabKey);
    const state = await page.evaluate(() => {
      const el = document.activeElement as HTMLElement;
      const bar = document.querySelector('nav[aria-label="Primary"]')!.getBoundingClientRect();
      return {
        // Past the last control the focus leaves the page.
        left: el === document.body,
        inBar: !!el.closest('nav[aria-label="Primary"]'),
        inChapters: !!el.closest("ol.book-rows"),
        atLastChapter: el === [...document.querySelectorAll("ol.book-rows a")].at(-1),
        bottom: el.getBoundingClientRect().bottom,
        barTop: bar.top,
        scrollY: window.scrollY,
        name: (el.textContent ?? "").trim().slice(0, 40),
      };
    });
    if (state.left) break;
    if (state.inBar) continue;
    expect(state.bottom, `focus step ${step} ("${state.name}") ends above the bottom tab bar`).toBeLessThanOrEqual(state.barTop + 0.5);
    scrolled = Math.max(scrolled, state.scrollY);
    reachedChapters ||= state.inChapters;
    reachedLastChapter ||= state.atLastChapter;
  }
  expect(reachedChapters, "keyboard focus reaches the chapters of the book").toBe(true);
  // A focus that drops to <body> on the way ends the walk too.
  expect(reachedLastChapter, "the walk goes through all the chapters before it ends").toBe(true);
  expect(scrolled).toBeGreaterThan(0);

  // M2: a focused kind of the search is fully visible in its sheet.
  await page.goto("#/search?q=fire");
  await searchStrip(page).getByRole("button").click();
  const strip = page.locator("dialog[open] .single-choices .jump");
  const spells = strip.nth(1);
  await expect(spells).toBeVisible();
  await strip.first().focus();
  for (let step = 0; step < 6; step++) {
    if (await spells.evaluate((el) => el === document.activeElement)) break;
    await page.keyboard.press(tabKey);
  }
  await expect(spells).toBeFocused();
  // Scrolling into view runs on the next frame.
  await settle();
  await expect.poll(async () => {
    const pill = (await spells.boundingBox())!;
    const scroller = (await page.locator("dialog[open] .tool-sheet-body").boundingBox())!;
    return {
      insideScroller: pill.x >= scroller.x - 0.5 && pill.x + pill.width <= scroller.x + scroller.width + 0.5,
    };
  }).toEqual({ insideScroller: true });
  await page.keyboard.press("Escape");
  // Escape closes the sheet before its history step finishes. A late Back would leave
  // Diagnostics for Search while we measure the link.
  await expect(page.getByRole("dialog")).toHaveCount(0);
  await expect.poll(() => page.evaluate(() => history.state?.dialog)).toBeFalsy();

  // L7: the diagnostics way back and the book page's legal line keep a 44 px target. The hit
  // area is the link's box including its ::after, so probe the point 20 px below the text's
  // centre: it must still land on the link.
  const reaches = async (link: ReturnType<typeof page.locator>) => {
    await link.scrollIntoViewIfNeeded();
    const box = (await link.boundingBox())!;
    const x = box.x + box.width / 2;
    const cy = box.y + box.height / 2;
    return page.evaluate(([px, py]) => {
      const hit = (dy: number) => !!document.elementFromPoint(px, py + dy)?.closest("a");
      return { above: hit(-20), below: hit(20) };
    }, [x, cy]);
  };
  await page.goto("#/settings/diagnostics");
  await expect(page.getByRole("link", { name: "About Cast Iron" })).toBeVisible();
  expect(await reaches(page.getByRole("link", { name: "About Cast Iron" }))).toEqual({ above: true, below: true });
  await page.goto("#/browse/book/core-rulebook");
  const legal = page.locator("footer.colophon").getByRole("link", { name: "Legal and attribution" });
  await expect(legal).toBeVisible();
  expect(await reaches(legal)).toEqual({ above: true, below: true });
});

test("Keyboard and touch readers get a 44 px original-text disclosure on a revision in force (#12)", async ({ page }) => {
  await installLibrary(page);
  await waitControlled(page);
  await page.setViewportSize({ width: 390, height: 844 });
  await page.goto("#/browse/book/core-rulebook");
  const all = bookSources();
  await page.goto("#/");
  await waitHomeIdle(page);
  await writeMeta(page, "disabled_books", all.filter((id) => id !== "core-rulebook" && id !== "the-elephant-in-the-room-feat-taxes-in-pathfinder"));
  await page.reload();
  await waitReady(page);
  await waitHomeIdle(page);
  await page.goto("#/entry/ref/feat/dodge");
  const summary = page.locator("details.rel-original > summary");
  await expect(summary).toContainText("Original text");
  expect((await summary.boundingBox())!.height).toBeGreaterThanOrEqual(43.5);
});

// A word is split when a client rect of it sits on two lines although it would fit a line. Hyphens and slashes are
// legitimate break points, so a token is the run between whitespace, hyphens and slashes.
const splitWords = (page: Page, selector: string) => page.evaluate((sel) => {
  const split: string[] = [];
  for (const root of Array.from(document.querySelectorAll(sel))) {
    const walker = document.createTreeWalker(root, NodeFilter.SHOW_TEXT);
    for (let node = walker.nextNode() as Text | null; node; node = walker.nextNode() as Text | null) {
      for (const match of node.data.matchAll(/[^\s\-\u2010-\u2015/]+/g)) {
        const range = document.createRange();
        range.setStart(node, match.index!);
        range.setEnd(node, match.index! + match[0].length);
        const lines = new Set(Array.from(range.getClientRects()).filter((r) => r.width > 0).map((r) => Math.round(r.top)));
        // Superscript markers sit a few pixels higher than the line; compare line boxes only.
        if (lines.size < 2 || node.parentElement!.closest("sup")) continue;
        // A word wider than its whole line has to split; only a word that would have fit is a failure.
        const whole = Array.from(range.getClientRects()).reduce((sum, r) => sum + r.width, 0);
        const line = node.parentElement!.closest("dd, dt, p, li, div")!.getBoundingClientRect().width;
        if (whole <= line) split.push(match[0]);
      }
    }
  }
  return split;
}, selector);

test("Keyboard and touch readers keep the tab bar and stat values usable at 200 % text (#12 L6)", async ({ page }) => {
  await installLibrary(page);
  await waitControlled(page);
  const settle = () => page.evaluate(() => new Promise((resolve) => requestAnimationFrame(() => requestAnimationFrame(() => resolve(null)))));
  const setRoot = async (percent: number) => {
    await page.evaluate((value) => { document.documentElement.style.fontSize = `${value}%`; }, percent);
    await settle();
  };
  const overflow = () => page.evaluate(() => document.documentElement.scrollWidth - innerWidth);
  // The widest offenders, so a failure names the element that pushes the page sideways.
  const offenders = () => page.evaluate(() => Array.from(document.body.querySelectorAll("*"))
    .map((el) => ({ el, right: el.getBoundingClientRect().right }))
    .filter((hit) => hit.right > innerWidth + 0.5 && !hit.el.closest(".table-wrap"))
    .slice(0, 8)
    .map((hit) => `${hit.el.tagName.toLowerCase()}.${hit.el.className} right=${Math.round(hit.right)}`));
  // Each tab of the bottom bar is inside the viewport, at least 44 px each way, and keeps its
  // accessible name and the current marker whether its label shows or not.
  const tabs = async () => {
    const nav = page.getByRole("navigation", { name: "Primary" });
    for (const name of ["Home", "Books", "Tools", "Settings"]) {
      const link = nav.getByRole("link", { name, exact: true });
      const box = (await link.boundingBox())!;
      const width = await page.evaluate(() => innerWidth);
      expect(box, `${name} tab`).toBeTruthy();
      expect(box.x, `${name} tab left edge`).toBeGreaterThanOrEqual(-0.5);
      expect(box.x + box.width, `${name} tab right edge`).toBeLessThanOrEqual(width + 0.5);
      expect(box.width, `${name} tab width`).toBeGreaterThanOrEqual(43.5);
      expect(box.height, `${name} tab height`).toBeGreaterThanOrEqual(43.5);
    }
    await expect(nav.locator('a[aria-current="page"]')).toHaveCount(1);
  };
  const labelWidth = () => page.locator('nav[aria-label="Primary"] .nav-label').first().evaluate((el) => el.getBoundingClientRect().width);

  const viewports = [{ width: 390, height: 844 }, { width: 320, height: 700 }];
  const pages = [
    { name: "Fireball", route: `#/entry/${corpusEntry("spell", "Fireball").id}` },
    { name: "Goblin", route: `#/entry/${corpusEntry("creature", "Goblin").id}` },
    { name: "Wizard", route: "#/entry/ref/class/wizard" },
  ];
  for (const viewport of viewports) {
    await page.setViewportSize(viewport);
    await page.goto("#/");
    await waitHomeIdle(page);
    await setRoot(100);
    await tabs();
    expect(await labelWidth(), `${viewport.width} px at 100 %: the labels show`).toBeGreaterThan(10);
    for (const percent of [125, 150, 175, 200]) {
      await setRoot(percent);
      await tabs();
      expect(await overflow(), `${viewport.width} px at ${percent} %: home scrolls sideways: ${await offenders()}`).toBeLessThanOrEqual(0);
    }
    expect(await labelWidth(), `${viewport.width} px at 200 %: the labels are hidden, the icons stay`).toBeLessThanOrEqual(1);

    const skip = page.getByRole("link", { name: "Skip to content", exact: true });
    expect(await skip.evaluate(el => el.getBoundingClientRect().bottom)).toBeLessThanOrEqual(0);
    const homeUrl = page.url();
    await skip.focus();
    const skipBox = (await skip.boundingBox())!;
    expect(skipBox.y).toBeGreaterThanOrEqual(0);
    expect(skipBox.x + skipBox.width).toBeLessThanOrEqual(viewport.width);
    expect(skipBox.height).toBeGreaterThanOrEqual(44);
    await page.keyboard.press("Enter");
    await expect(page.locator("main#main")).toBeFocused();
    expect(page.url()).toBe(homeUrl);

    for (const { name, route } of pages) {
      await page.goto(route);
      await expect(page.locator("h1")).toBeVisible();
      await setRoot(200);
      const blocks = page.locator(".stat-block");
      await expect(blocks.first(), `${name} has a stat block`).toBeVisible();
      expect(await overflow(), `${viewport.width} px at 200 %: ${name} scrolls sideways: ${await offenders()}`).toBeLessThanOrEqual(0);
      expect(await splitWords(page, ".stat-block"), `${viewport.width} px at 200 %: ${name} splits words`).toEqual([]);
      await tabs();
    }
    await setRoot(100);
  }
});

// Relative luminance and contrast ratio of two `rgb()` colours, as WCAG defines them.
function contrastRatio(a: string, b: string): number {
  const luminance = (css: string) => {
    const [r, g, b] = css.match(/[\d.]+/g)!.slice(0, 3).map((v) => {
      const c = Number(v) / 255;
      return c <= 0.03928 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4;
    });
    return 0.2126 * r + 0.7152 * g + 0.0722 * b;
  };
  const [hi, lo] = [luminance(a), luminance(b)].sort((x, y) => y - x);
  return (hi + 0.05) / (lo + 0.05);
}

test("Keyboard users get a fixed star name, 3:1 control edges and an answer to the storage request (#12 L2, L4, L5)", async ({ page }) => {
  await installLibrary(page);
  await waitControlled(page);

  // L4: the star keeps its name; aria-pressed alone carries the state.
  const spell = firstEntry("a spell", (entry) => entry.kind === "spell");
  await page.goto(`#/entry/${spell.id}`);
  const star = page.locator(".bookmark-toggle");
  await expect(star).toBeEnabled();
  await expect(star).toHaveAccessibleName(`Star ${spell.title}`);
  await expect(star).toHaveAttribute("aria-pressed", "false");
  await star.focus();
  await page.keyboard.press("Enter");
  await expect(star).toHaveAttribute("aria-pressed", "true");
  await expect(star).toHaveAccessibleName(`Star ${spell.title}`);
  await expect(star).toBeFocused();
  await page.keyboard.press("Enter");
  await expect(star).toHaveAttribute("aria-pressed", "false");
  await expect(star).toHaveAccessibleName(`Star ${spell.title}`);

  // L5: the border of a control is at least 3:1 against the page, in both themes.
  const edge = (selector: string) => page.locator(selector).first().evaluate((el) => {
    const css = getComputedStyle(el);
    return { border: css.borderTopColor, width: css.borderTopWidth };
  });
  const pageGround = () => page.evaluate(() => getComputedStyle(document.documentElement).backgroundColor);
  // At phone width: from 64rem a strip is a column of rows, which have no edge.
  const wide = page.viewportSize()!;
  await page.setViewportSize({ width: 390, height: 844 });
  for (const scheme of ["light", "dark"] as const) {
    await page.emulateMedia({ colorScheme: scheme });
    await page.goto("#/spells/Wizard/3");
    await expect(page.locator(".named-field").first()).toBeVisible();
    await expect(page.locator(".level-pick").first()).toBeVisible();
    const controls: Record<string, string> = { "school field": ".named-fields > .field-row", "level picker": ".level-pick" };
    for (const [name, selector] of Object.entries(controls)) {
      const { border, width } = await edge(selector);
      expect(width, `${name} has a border`).not.toBe("0px");
      const ratio = contrastRatio(border, await pageGround());
      expect(ratio, `${name} edge ${border} in ${scheme}: ${ratio.toFixed(2)}:1`).toBeGreaterThanOrEqual(3);
    }
    await page.goto("#/search?q=fire");
    const pill = page.locator(".part-choice .named-field").first();
    await expect(pill).toBeVisible();
    const { border } = await edge(".part-choice .named-field");
    const ratio = contrastRatio(border, await pageGround());
    expect(ratio, `kind edge ${border} in ${scheme}: ${ratio.toFixed(2)}:1`).toBeGreaterThanOrEqual(3);
  }
  await page.emulateMedia({ colorScheme: null });
  await page.setViewportSize(wide);

  // L2: the storage request answers. Chromium refuses it in tests; the answer is a status line.
  await page.goto("#/settings/about");
  const request = page.getByRole("button", { name: "Request persistent storage" });
  await expect(request).toBeVisible();
  const status = page.getByTestId("storage-request-status");
  await expect(status).toHaveAttribute("role", "status");
  await expect(status).toHaveText("");
  await request.focus();
  await page.keyboard.press("Enter");
  await expect(status).toHaveText(/^(Granted\. The browser will not clear|Not granted, so the browser may clear .* add Cast Iron to the Home Screen)/);
  if (/^Not granted/.test(await status.innerText())) await expect(request).toBeFocused();
  else await expect(page.locator("#storage-persistent")).toBeFocused();
});

test("Manage books leaves the focus on a control that the reader focused as the page opened", async ({ page }) => {
  await installLibrary(page);
  const open = (id: string | null) => page.evaluate(async (id) => {
    const frame = () => new Promise((done) => requestAnimationFrame(done));
    location.hash = "#/";
    while (document.getElementById("manage-books-heading")) await frame();
    const built = new Promise<void>((done) => {
      const seen = new MutationObserver(() => {
        if (!document.getElementById("manage-books-heading")) return;
        seen.disconnect();
        if (id) document.getElementById(id)!.focus();
        done();
      });
      seen.observe(document.body, { childList: true, subtree: true });
    });
    location.hash = "#/books/manage";
    await built;
    for (let frames = 0; frames < 5; frames += 1) await frame();
    return document.activeElement?.id;
  }, id);
  expect(await open(null)).toBe("manage-books-heading");
  expect(await open("preset-0")).toBe("preset-0");
});

test("Keyboard Undo in Manage books wins over late heading focus and respects a later choice", async ({ page }) => {
  await installLibrary(page);
  const preset = (name: string) => page.getByRole("button", { name, exact: true });
  const restored = preset("Paizo Everything");
  const undo = page.getByRole("button", { name: "Undo", exact: true });

  // Run the shell's arrival frame, but hold the next one until Undo has disappeared (#1221).
  const frame = await page.evaluateHandle(() => {
    const original = window.requestAnimationFrame.bind(window);
    const held: FrameRequestCallback[] = [];
    window.requestAnimationFrame = (callback) => held.push(callback);
    location.hash = "#/books/manage";
    return (release: boolean) => {
      if (release) window.requestAnimationFrame = original;
      for (const callback of held.splice(0)) callback(performance.now());
    };
  });
  await expect(restored).toHaveAttribute("aria-pressed", "true");
  await frame.evaluate((run) => run(false));
  await preset("Paizo Rulebooks").press("Space");
  await expect(restored).toHaveAttribute("aria-pressed", "false");
  await undo.press("Enter");
  await expect(undo).toHaveCount(0);
  await frame.evaluate((run) => run(true));
  await expect(restored).toBeFocused();
  await expect(restored).toHaveAttribute("aria-pressed", "true");

  // Move away while the storage write is pending. Undo must leave that control alone.
  await preset("Paizo Rulebooks").press("Space");
  await undo.evaluate((button: HTMLButtonElement) => {
    button.focus();
    button.click();
    document.querySelector<HTMLElement>(".manage-bar button.text-btn")!.focus();
  });
  await expect(undo).toHaveCount(0);
  await expect(restored).toHaveAttribute("aria-pressed", "true");
  await expect(page.getByRole("button", { name: "Done", exact: true })).toBeFocused();
});

test("Keyboard focus stays on the page when a press takes its button away or keeps it busy (#983)", async ({ page }) => {
  await installLibrary(page);
  await waitControlled(page);
  await page.setViewportSize({ width: 1280, height: 900 });

  // Home: Undo goes away and the star that it put back has the focus.
  const spell = corpusEntry("spell", "Fireball");
  const other = corpusEntry("feat", "Dodge");
  await seedHome(page, { stars: [spell, other].map(({ id, title, kind }) => ({ id, title, kind })) });
  await showAllStars(page);
  const star = homeStars(page).getByRole("button", { name: `Star ${spell.title}`, exact: true });
  await star.focus();
  await page.keyboard.press("Space");
  await expect(star).toHaveCount(0);
  await expect(homeStars(page).locator(".star-btn")).toBeFocused();
  const undo = page.getByRole("button", { name: "Undo", exact: true });
  await undo.focus();
  await page.keyboard.press("Enter");
  await expect(star).toBeFocused();
  await expect(undo).toBeHidden();
  await expect(page.getByRole("status").filter({ hasText: `Restored “${spell.title}” to Starred.` })).toHaveCount(1);

  // Manage books: the preset that is current again.
  await withFailureTimeline(page, "books-undo", async () => {
    await page.goto("#/books/manage");
    const preset = (name: string) => page.getByRole("button", { name, exact: true });
    await expect(preset("Paizo Everything")).toHaveAttribute("aria-pressed", "true");
    await preset("Paizo Rulebooks").focus();
    await page.keyboard.press("Space");
    await expect(preset("Paizo Rulebooks")).toHaveAttribute("aria-pressed", "true");
    await undo.focus();
    await page.keyboard.press("Enter");
    await expect(preset("Paizo Everything")).toBeFocused();
    await expect(preset("Paizo Everything")).toHaveAttribute("aria-pressed", "true");
  });

  // About: a busy button ignores presses and keeps the focus.
  await page.goto("#/settings/about");
  const check = page.getByRole("button", { name: "Check now", exact: true });
  await expect(check).toBeEnabled();
  await check.focus();
  await page.keyboard.press("Enter");
  await expect(page.getByTestId("update-status")).toHaveText("Up to date today");
  await expect(check).toBeEnabled({ timeout: 40_000 });
  await expect(check).toBeFocused();
  const verify = page.getByRole("button", { name: "Verify library", exact: true });
  await verify.focus();
  await page.keyboard.press("Enter");
  await expect(page.getByTestId("verify-status")).toContainText("Library verified.", { timeout: 120_000 });
  await expect(verify).toBeEnabled();
  await expect(verify).toBeFocused();
});

test("Keyboard focus going up a letter page stays clear of the bar over the rows (#983)", async ({ page, browserName }) => {
  test.skip(browserName === "webkit", "WebKit leaves links out of the Tab order by default.");
  await installLibrary(page);
  await waitControlled(page);
  for (const [width, height] of [[390, 844], [1280, 900]]) {
    await page.setViewportSize({ width, height });
    await page.goto("#/browse/kind/feat?l=C");
    const rows = page.locator(`#${letterId("C")} .entry-list a`);
    await expect(rows.first()).toBeVisible();
    // The arrival moves the focus to the heading of the letter. Wait for it.
    await expect(page.locator(`#${letterId("C")} .letter-head`)).toBeFocused();
    await rows.nth(40).focus();
    await expect(rows.nth(40)).toBeFocused();
    for (let step = 0; step < 30; step++) {
      await page.keyboard.press("Shift+Tab");
      const { top, bar } = await page.evaluate(() => ({
        top: document.activeElement!.getBoundingClientRect().top,
        bar: document.querySelector(innerWidth < 1024 ? ".named-fields" : "header.app-header")!.getBoundingClientRect().bottom,
      }));
      expect(top, `step ${step} at ${width} px`).toBeGreaterThanOrEqual(bar - 1);
    }
    await page.goto("#/legal");
  }
});

// The levels of the headings of the page, in document order. The masthead is no part of it.
const outline = (page: Page) =>
  page.locator("main").locator("h1, h2, h3, h4, h5, h6").evaluateAll((els) =>
    els.map((el) => ({ level: Number(el.tagName.slice(1)), text: (el.textContent ?? "").trim().slice(0, 60) })),
  );

/** The first heading that sits more than one level below the heading before it, or `null`. */
function firstSkip(headings: { level: number; text: string }[]) {
  for (let i = 1; i < headings.length; i++) {
    if (headings[i].level > headings[i - 1].level + 1) return { before: headings[i - 1], at: headings[i] };
  }
  return null;
}

test("Keyboard and screen reader users read entry headings that never skip a level (#12 L3)", async ({ page }) => {
  test.setTimeout(120_000);
  await installLibrary(page);
  await waitControlled(page);
  await page.setViewportSize({ width: 1280, height: 900 });
  const corpus = loadCorpus();
  const pages = [
    { what: "a class", entry: corpusEntry("class", "Wizard"), minHeadings: 5 },
    { what: "a creature", entry: corpusEntry("creature", "Goblin"), minHeadings: 2 },
    { what: "a spell", entry: firstEntry("a spell", (entry) => entry.kind === "spell"), minHeadings: 0 },
    { what: "a class option with powers", entry: corpus.entries.get("ref/arcaneschool/abjuration")!, minHeadings: 2 },
  ];
  for (const { what, entry, minHeadings } of pages) {
    await page.goto(`#/entry/${entry.id}`);
    await expect(page.getByTestId("entry-title")).toHaveText(entry.title);
    await expect(page.locator(".entry-head")).toBeVisible();
    await expect(page.locator(".rich").first()).toBeVisible();
    // The page fills in as the related sections load, so check until the outline is complete.
    await expect.poll(async () => (await outline(page)).length, { message: `${what} has its headings` })
      .toBeGreaterThan(minHeadings);
    const headings = await outline(page);
    expect(headings[0], `${what}: the page opens with its h1`).toMatchObject({ level: 1, text: entry.title });
    expect(headings.filter((heading) => heading.level === 1), `${what}: one h1`).toHaveLength(1);
    expect(firstSkip(headings), `${what} (${entry.title}) skips a heading level`).toBeNull();
    // The body starts at h2 (an entry with a body heading) and keeps its nesting below it.
    const body = await page.locator(".rich").first().locator("h2, h3, h4, h5, h6").evaluateAll((els) =>
      els.map((el) => Number(el.tagName.slice(1))),
    );
    if (body.length) expect(Math.min(...body), `${what}: the body's shallowest heading is h2`).toBe(2);
  }

  // A shifted heading keeps the look of the level the corpus stored: Wizard's `Class Features`
  // sections were h3 and still read at the h3 size, below an h2 of the same page.
  await page.goto("#/entry/ref/class/wizard");
  const sized = await page.locator(".rich [data-printed-level]:not(.power-name)").evaluateAll((els) =>
    els.map((el) => ({
      printed: el.getAttribute("data-printed-level"),
      tag: el.tagName,
      size: getComputedStyle(el).fontSize,
    })),
  );
  expect(sized.length).toBeGreaterThan(0);
  const sizes = new Map<string, Set<string>>();
  for (const { printed, size } of sized) sizes.set(printed!, (sizes.get(printed!) ?? new Set()).add(size));
  for (const [printed, set] of sizes) expect(set.size, `printed level ${printed} has one size`).toBe(1);
});

/** The root font size that a reader sets, once the page has laid out for it. */
async function setText(page: Page, size: string) {
  await page.evaluate((value) => { document.documentElement.style.fontSize = value; }, size);
  await page.evaluate(() => new Promise((resolve) => requestAnimationFrame(() => requestAnimationFrame(() => resolve(null)))));
}

test("Large text gives a field and a name the room that the control beside it took (#979)", async ({ page }) => {
  test.setTimeout(180_000);
  await installLibrary(page);
  await waitControlled(page);
  await page.setViewportSize({ width: 320, height: 640 });
  await page.goto("#/");
  await waitHomeIdle(page);
  await setText(page, "200%");
  const overflow = () => page.evaluate(() => document.documentElement.scrollWidth - innerWidth);
  // The part of a field that can show text. Chromium's `clientWidth` of a search field leaves the
  // padding out, so the box is measured.
  const room = (field: Locator) => field.evaluate((el) => {
    const css = getComputedStyle(el);
    return el.getBoundingClientRect().width - parseFloat(css.paddingLeft) - parseFloat(css.paddingRight);
  });
  // The names whose words reach outside their box, or that end in an ellipsis.
  const cut = (selector: string) => page.locator(selector).evaluateAll((els) => els
    .filter((el) => el.getClientRects().length > 0 && el.scrollWidth > el.clientWidth + 1)
    .map((el) => el.textContent));

  // Search: the typed word is readable, and Cancel is clear of the field.
  await openSearch(page);
  await searchField(page).fill("fireball");
  expect(await room(searchField(page)), "room for the typed words").toBeGreaterThan(110);
  const [field, cancel] = [
    (await searchField(page).boundingBox())!,
    (await page.getByRole("button", { name: "Cancel", exact: true }).boundingBox())!,
  ];
  // A narrow bar draws Cancel as an arrow before the field.
  const beside = cancel.x + cancel.width <= field.x + 0.5 || cancel.x >= field.x + field.width - 0.5;
  expect(cancel.y >= field.y + field.height - 0.5 || beside, "Cancel is clear of the field").toBe(true);
  expect(cancel.x).toBeGreaterThanOrEqual(0);
  expect(cancel.x + cancel.width).toBeLessThanOrEqual(320);
  await leaveSearch(page);

  // A class spell list, in both row forms: every name is whole.
  await page.goto("#/spells/Wizard");
  const list = page.locator(".spell-list");
  const checkSpellNames = async (density: "wide" | "compact") => {
    await expect(list).toHaveAttribute("data-density", density);
    await expect(list.locator(".spell-name").first()).toBeVisible();
    // At 200% the Wizard list can take many frames to replace its last placeholder.
    await expect(list.locator(".rows-to-come")).toHaveCount(0, { timeout: 60_000 });
    await allSpellRows(page);
    await afterRouteFrame(page);
    await expect(list.locator(".spell-name:visible")).toHaveCount(await list.locator(".spell-row").count());
    expect(await cut(".spell-name"), density).toEqual([]);
    expect(await overflow(), density).toBeLessThanOrEqual(0);
  };
  await checkSpellNames("wide");
  await page.locator(".named-fields").getByRole("button", { name: /^More/ }).click();
  const sheet = page.locator("dialog[open]");
  await sheet.getByRole("button", { name: "Compact", exact: true }).click();
  await sheet.getByRole("button", { name: /^Show [\d,]+ spells$/ }).click();
  await expect(sheet).toHaveCount(0);
  await checkSpellNames("compact");

  // Manage books: the presets, and a code of nine characters.
  await page.goto("#/books/manage");
  await expect(page.locator(".preset-row").first()).toBeVisible();
  expect(await cut(".preset-row > .tool-row-name")).toEqual([]);
  await page.locator(".share-take > summary").click();
  const code = page.getByRole("textbox", { name: "Enter a code" });
  await code.fill("ABC123XYZ");
  expect(await code.evaluate((el) => el.scrollWidth - el.clientWidth), "the whole code shows").toBeLessThanOrEqual(1);
  expect(await splitWords(page, "h1")).toEqual([]);

  // Rows of a name and a count, and the title beside the star.
  await page.goto("#/feats/chains");
  await expect(page.locator(".chain-name").first()).toBeVisible();
  expect(await overflow(), "Feat chains").toBeLessThanOrEqual(0);
  expect(await cut(".chain-name")).toEqual([]);
  await page.goto("#/browse/book/core-rulebook");
  await expect(chapterLinks(page).first()).toBeVisible();
  expect(await overflow(), "a book of chapters").toBeLessThanOrEqual(0);
  expect(await cut(".book-rows a > span")).toEqual([]);
  await page.locator(".part-choice button").click();
  await expect(page.locator("dialog[open] .jump").first()).toBeVisible();
  expect(await cut(".single-choices .jump > span")).toEqual([]);
  await page.keyboard.press("Escape");
  await page.goto("#/entry/ref/class/wizard");
  await expect(page.locator("h1")).toBeVisible();
  expect(await splitWords(page, "h1")).toEqual([]);

  // Search: the strip has the width of the page, and an open menu stays inside it.
  await page.goto("#/search?q=fire");
  await expect(page.locator(".results > .hit").first()).toBeVisible();
  expect((await searchStrip(page).boundingBox())!.width).toBeGreaterThan(200);
  await openSearchFilter(page, "book");
  expect(await overflow(), "open menu").toBeLessThanOrEqual(0);

  // The sheet of the filters shows its first choice.
  await page.goto("#/browse/kind/spell");
  await page.locator(".named-fields").getByRole("button", { name: /^School/ }).click();
  // The top pixel of the first row lies under the border of its list.
  await expect(page.locator("dialog[open]").locator(".choice-row").first()).toBeInViewport({ ratio: 0.98 });
});

test("Large text in a short view lets the pinned bars scroll away with the page (#979)", async ({ page }) => {
  await installLibrary(page);
  await waitControlled(page);
  // A wide window with large text keeps the narrow form of a spell row, which cuts nothing off the page.
  await page.setViewportSize({ width: 640, height: 320 });
  await setText(page, "200%");
  await page.goto("#/spells/Wizard");
  await expect(page.locator(".spell-name").first()).toBeVisible();
  expect(await page.evaluate(() => document.documentElement.scrollWidth - innerWidth), "spell list").toBeLessThanOrEqual(0);
  // The share of the view that no bar covers, once the page has scrolled.
  const free = (bar: string) => page.evaluate((selector) => {
    scrollTo(0, 3000);
    const covered = ["header.app-header", selector, 'nav[aria-label="Primary"]'].map((each) => {
      const element = document.querySelector(each)!;
      if (element.matches("header.app-header nav")) return 0; // Already counted in the wide header.
      const box = element.getBoundingClientRect();
      return Math.max(0, Math.min(box.bottom, innerHeight) - Math.max(box.top, 0));
    });
    return 1 - covered.reduce((sum, each) => sum + each, 0) / innerHeight;
  }, bar);
  const pages = [
    { route: "#/browse/kind/spell", ready: ".entry-list li", bar: ".named-fields" },
    { route: "#/entry/ref/class/wizard", ready: ".progression-table", bar: ".page-index-bar" },
  ];
  for (const { route, ready, bar } of pages) {
    await page.goto(route);
    await expect(page.locator(ready).first()).toBeVisible();
    for (const { width, height, size, atLeast } of [
      { width: 640, height: 320, size: "200%", atLeast: 0.6 },
      { width: 844, height: 390, size: "200%", atLeast: 0.9 },
      { width: 320, height: 640, size: "200%", atLeast: 0.6 },
    ]) {
      await page.setViewportSize({ width, height });
      await setText(page, size);
      await expect.poll(() => free(bar), `${route} at ${width}x${height}, ${size}`).toBeGreaterThanOrEqual(atLeast);
    }
    // One row of controls in the wide masthead.
    await page.setViewportSize({ width: 844, height: 390 });
    await setText(page, "200%");
    expect((await page.locator("header.app-header").boundingBox())!.height).toBeLessThan(150);
    // The usual size keeps both bars, on a phone upright and sideways.
    for (const [width, height] of [[390, 844], [844, 390]]) {
      await page.setViewportSize({ width, height });
      await setText(page, "");
      await page.evaluate(() => scrollTo(0, 3000));
      await expect.poll(async () => Math.round((await page.locator("header.app-header").boundingBox())!.y)).toBe(0);
      const [head, sub] = [(await page.locator("header.app-header").boundingBox())!, (await page.locator(bar).boundingBox())!];
      expect(Math.abs(sub.y - (head.y + head.height))).toBeLessThanOrEqual(1);
    }
  }
});
