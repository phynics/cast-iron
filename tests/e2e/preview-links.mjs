// Development experiment for #789. Inject into a disposable, offline Chromium page only.
// Run from the repo root after building dist/ and installing the e2e dependencies.
import { chromium } from "playwright";
import { startServer } from "./server.mjs";
import { dist, installLibrary, settle, waitControlled } from "./capture-lib.mjs";
import { mkdir } from "node:fs/promises";
import { once } from "node:events";
import { pathToFileURL } from "node:url";

export async function installPreview() {
  if (!matchMedia("(hover: hover) and (pointer: fine)").matches) return;

  // This fresh test profile has exactly one installed library. Production would use
  // Library::entry and its shard cache instead of reading and parsing gzip here.
  const names = (await caches.keys()).filter(name => name.startsWith("cast-iron-content-"));
  if (names.length !== 1) throw new Error("Expected one installed library");
  const cache = await caches.open(names[0]);
  const version = names[0].slice("cast-iron-content-".length);
  async function read(file) {
    const response = await cache.match(new URL(`content/${version}/${file}.gz`, document.baseURI));
    if (!response) throw new Error(`Missing installed file: ${file}`);
    return new Response(response.body.pipeThrough(new DecompressionStream("gzip"))).json();
  }
  const catalog = await read("catalog.json");
  const entries = new Map(catalog.entries.map(row => [row.id, row]));
  const books = new Map(catalog.sources.map(row => [row.id, row.title]));

  const sheet = new CSSStyleSheet();
  sheet.replaceSync(`
    #link-preview {
      position: fixed;
      z-index: 9;
      width: min(23rem, 100vw - 2rem);
      padding: var(--space-3) var(--space-4) var(--space-4);
      background: var(--surface);
      color: var(--ink);
      border: var(--border);
      border-radius: var(--radius);
      box-shadow: 0 var(--space-1) var(--space-3) var(--shadow-edge);
      overflow-wrap: anywhere;
      line-height: var(--leading);
    }
    #link-preview strong {
      display: block;
      font: bold var(--step-1)/var(--leading-tight) var(--font-display);
      text-wrap: balance;
    }
    #link-preview small {
      display: block;
      font-size: var(--step--1);
      color: var(--ink-muted);
      margin: var(--space-1) 0 var(--space-2);
    }
    /* Keep the gap traversable even with very slow pointer movement. */
    #link-preview::before { content: ""; position: absolute; }
    #link-preview[data-side="below"]::before { inset: -10px 0 100%; }
    #link-preview[data-side="above"]::before { inset: 100% 0 -10px; }
    #link-preview[data-side="right"]::before { inset: 0 100% 0 -10px; }
  `);
  document.adoptedStyleSheets.push(sheet);
  const note = document.createElement("div");
  note.id = "link-preview";
  note.setAttribute("role", "tooltip");
  const title = document.createElement("strong");
  const credit = document.createElement("small");
  const excerpt = document.createElement("span");
  note.append(title, credit, excerpt);

  function text(parts) {
    return parts.map(part => part.v ?? (part.c ? text(part.c) : " ")).join("");
  }

  function place(link) {
    const rect = link.getBoundingClientRect();
    const top = document.querySelector(".app-header").getBoundingClientRect().bottom + 8;
    const { width, height } = note.getBoundingClientRect();
    const item = link.closest(".rich li");
    const beside = item?.textContent.trim() === link.textContent.trim()
      && rect.right + width + 16 <= innerWidth;
    const below = rect.bottom + 8 + height <= innerHeight - 8;
    let y = below ? rect.bottom + 8 : rect.top - 8 - height;
    if (beside) y = Math.min(rect.top - 12, innerHeight - height - 8);
    if (y < top) return false;
    note.dataset.side = beside ? "right" : below ? "below" : "above";
    note.style.left = (beside ? rect.right + 8 : Math.max(8, Math.min(rect.left, innerWidth - width - 8))) + "px";
    note.style.top = y + "px";
    return true;
  }

  let current, opening, closing;
  function dismiss() {
    clearTimeout(opening);
    clearTimeout(closing);
    if (current?.link.getAttribute("aria-describedby") === note.id) {
      current.link.removeAttribute("aria-describedby");
    }
    current = undefined;
    note.remove();
  }

  async function show(request) {
    const { link, stub, start } = request;
    const begin = performance.now();
    const shard = await read(stub.shard);
    const entry = shard.find(row => row.id === stub.id);
    if (current !== request || !link.isConnected) return;
    const paragraph = entry?.body.find(block => block.t === "paragraph");
    if (!paragraph) return dismiss();
    const body = text(paragraph.content).replace(/\s+/g, " ").trim();
    const page = entry.sources?.find(row => row.publication === stub.source)?.page;
    title.textContent = stub.title;
    const kind = stub.kind[0].toUpperCase() + stub.kind.slice(1).replaceAll("_", " ");
    credit.textContent = `${kind} · ${books.get(stub.source)}${page ? " p. " + page : ""}`;
    excerpt.textContent = body.length <= 200 ? body : body.slice(0, 200).replace(/\s+\S*$/, "") + "…";
    document.body.append(note);
    if (!place(link)) return dismiss();
    link.setAttribute("aria-describedby", note.id);
    const end = performance.now();
    console.info(`${stub.title}: ${(end - begin).toFixed(1)} ms read to layout, ${(end - start).toFixed(1)} ms total`);
  }

  function enter(event) {
    if (event.type === "pointerover" && event.pointerType !== "mouse") return;
    if (note.contains(event.target)) return clearTimeout(closing);
    const link = event.target.closest('.rich a.xref, .entry-links a, .entry-list a');
    if (!link?.hash.startsWith("#/entry/") || link.hash.includes("?")) return;
    if (event.type === "focusin" && !link.matches(":focus-visible")) return;
    if (current?.link === link) return clearTimeout(closing);
    dismiss();
    if (link.hasAttribute("aria-describedby")) return;
    const stub = entries.get(link.hash.slice("#/entry/".length));
    if (!stub) return;
    const request = { link, stub, start: performance.now() };
    current = request;
    opening = setTimeout(() => show(request).catch(error => {
      console.warn(error);
      if (current === request) dismiss();
    }), event.type === "focusin" ? 0 : 350);
  }

  document.addEventListener("focusin", enter);
  document.addEventListener("focusout", event => {
    if (current?.link === event.target) dismiss();
  });
  document.addEventListener("pointerover", enter);
  document.addEventListener("pointerout", event => {
    if (!current || event.pointerType !== "mouse") return;
    if (!current.link.contains(event.target) && !note.contains(event.target)) return;
    if (current.link.contains(event.relatedTarget) || note.contains(event.relatedTarget)) return;
    if (!note.isConnected) dismiss();
    else closing = setTimeout(dismiss, 180);
  });
  document.addEventListener("keydown", event => {
    if (event.key === "Escape") dismiss();
  });
  document.addEventListener("pointerdown", event => {
    if (!note.contains(event.target)) dismiss();
  });
  for (const event of ["scroll", "resize", "hashchange", "blur"]) window.addEventListener(event, dismiss);
}

async function run() {
  const interactive = process.argv.includes("--interactive");
  const browser = await chromium.launch({ headless: !interactive });
  const { server, port } = await startServer({ dist, port: 0 });
  try {
    const context = await browser.newContext({
      baseURL: `http://127.0.0.1:${port}/cast-iron/`,
      viewport: { width: 1280, height: 900 },
    });
    const page = await context.newPage();
    page.on("console", msg => console.log(msg.text()));
    await installLibrary(page);
    await waitControlled(page);
    await context.setOffline(true);
    await page.evaluate(installPreview);
    await page.goto("#/entry/ref/misc/frightened");
    if (interactive) {
      console.log("Hover over shaken or Tab to it. Close the window to finish.");
      await once(page, "close");
      return;
    }
    const out = "target/link-previews";
    await mkdir(out, { recursive: true });
    for (const [route, target] of [
      ["entry/ref/misc/frightened", "misc/shaken"],
      ["entry/ref/class/rogue", "talent/fast-stealth"],
      ["entry/ref/class/rogue", "talent/bleeding-attack"],
      ["browse/kind/feat", "feat/alertness"],
      ["browse/kind/item", "magic-wondrous/amulet-of-proof-against-detection-and-location"],
    ]) {
      await page.mouse.move(1, 1);
      await page.goto("#/" + route);
      const selector = `:is(.rich, .entry-list) a[href="#/entry/ref/${target}"]`;
      await settle(page, selector);
      const link = page.locator(selector).first();
      await link.evaluate(el => el.scrollIntoView({ block: "center" }));
      await settle(page, selector);
      for (const colorScheme of ["light", "dark"]) {
        await page.emulateMedia({ colorScheme });
        await link.hover();
        await page.locator("#link-preview").waitFor({ timeout: 3000 });
        await page.screenshot({ path: `${out}/${target.split("/")[1]}-${colorScheme}.png` });
        await page.keyboard.press("Escape");
        await page.mouse.move(1, 1);
      }
    }
  } finally {
    await browser.close();
    server.close();
  }
}

if (import.meta.url === pathToFileURL(process.argv[1]).href) await run();
