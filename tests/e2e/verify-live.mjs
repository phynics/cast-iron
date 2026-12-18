// Live check of a published Pages site in a fresh Chromium profile. Usage: node tests/e2e/verify-live.mjs [base-url]
import { chromium } from "@playwright/test";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";

const base = process.argv[2] ?? "https://phynics.github.io/cast-iron/";
const profile = fs.mkdtempSync(path.join(os.tmpdir(), "cast-iron-live-fresh-"));
const context = await chromium.launchPersistentContext(profile, {
  headless: true,
  viewport: { width: 1280, height: 900 },
  serviceWorkers: "allow",
});

const page = context.pages()[0] ?? await context.newPage();
const consoleErrors = [];
const pageErrors = [];
const failedRequests = [];
const requests = [];
const hosts = new Set();
page.on("console", (m) => { if (m.type() === "error") consoleErrors.push(m.text()); });
page.on("pageerror", (e) => pageErrors.push(e.message));
page.on("requestfailed", (r) => failedRequests.push(`${r.method()} ${r.url()} ${r.failure()?.errorText ?? ""}`));
context.on("request", (r) => {
  requests.push(r.url());
  try { hosts.add(new URL(r.url()).host); } catch {}
});
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const assert = (cond, msg) => { if (!cond) throw new Error(msg); };

async function waitControlled(p) {
  await p.evaluate(() => navigator.serviceWorker.ready);
  const claimed = await p.waitForFunction(() => !!navigator.serviceWorker.controller, undefined, { timeout: 10000 }).then(() => true).catch(() => false);
  if (!claimed) {
    await p.reload();
    await p.waitForFunction(() => !!navigator.serviceWorker.controller);
  }
}

const summary = { profile };
try {
  await page.goto(base, { waitUntil: "domcontentloaded", timeout: 120000 });
  const nav = page.getByRole("navigation", { name: "Primary" });
  const download = page.getByRole("button", { name: "Download", exact: true });
  await nav.or(download).first().waitFor({ state: "visible", timeout: 120000 });
  const offered = await download.isVisible();
  summary.installOffered = offered;
  if (offered) await download.click();
  await nav.waitFor({ state: "visible", timeout: 180000 });
  await page.locator("section[aria-labelledby=by-kind] a.cat").first().waitFor({ state: "visible", timeout: 120000 });
  await waitControlled(page);
  summary.controlled = true;

  // Settings: shell and library versions.
  await nav.getByRole("link", { name: "Settings", exact: true }).click();
  const shell = page.getByTestId("shell-version");
  const library = page.getByTestId("library-version");
  await shell.waitFor({ state: "visible", timeout: 60000 });
  await page.waitForFunction(() => !document.querySelector('[data-testid="shell-version"]')?.textContent?.includes("Checking"), undefined, { timeout: 60000 });
  summary.shellVersionText = (await shell.innerText()).trim();
  summary.libraryVersionText = (await library.innerText()).trim();
  assert(summary.shellVersionText.includes("4050dd10"), `shell version mismatch: ${summary.shellVersionText}`);
  assert(summary.libraryVersionText.includes("v0.1.77"), `library version mismatch: ${summary.libraryVersionText}`);
  assert(summary.libraryVersionText.includes("v6d02df0"), `library hash mismatch: ${summary.libraryVersionText}`);

  // Tools landing page.
  await nav.getByRole("link", { name: "Tools", exact: true }).click();
  await page.getByRole("heading", { name: "Tools", level: 1 }).waitFor({ state: "visible", timeout: 60000 });
  const tools = page.getByRole("region", { name: "Interactive tools", exact: true }).getByRole("link");
  summary.toolCards = await tools.allInnerTexts();
  assert(summary.toolCards.length === 3, `expected 3 tool cards, saw ${summary.toolCards.length}`);
  summary.toolsH2 = await page.locator("main h2").allInnerTexts();
  assert(JSON.stringify(summary.toolsH2) === JSON.stringify(["Interactive tools", "Quick reference"]), `Tools h2: ${summary.toolsH2}`);

  // Fractional bonuses: choose Wizard, check Will, add Rogue, check BAB.
  await page.getByRole("link", { name: "Fractional bonuses", exact: true }).click();
  await page.getByRole("heading", { name: "Fractional bonuses", level: 1 }).waitFor({ state: "visible", timeout: 60000 });
  const row = (i) => page.locator(".fractional-row").nth(i - 1);
  const total = (name) => page.getByRole("region", { name: "Combined base bonuses" }).locator(".fractional-values > div").filter({ has: page.locator("dt", { hasText: name }) });
  async function chooseClass(i, title) {
    const r = row(i);
    await r.locator(".fractional-picker > .fractional-picker-actions > button").click();
    const search = r.getByRole("searchbox", { name: "Find a class" });
    await search.fill(title);
    await r.locator(".worksheet-choice-list button").filter({ has: page.locator(".quick-search-name", { hasText: new RegExp(`^${title}$`) }) }).first().click();
    await r.getByRole("heading", { name: title }).waitFor({ state: "visible", timeout: 30000 });
  }
  await chooseClass(1, "Wizard");
  for (let i = 0; i < 50; i++) {
    summary.fractionalWill = await total("Will").locator("dd").allInnerTexts();
    if (JSON.stringify(summary.fractionalWill) === JSON.stringify(["+2", "2 1/2 · Includes +2 once"])) break;
    await sleep(100);
  }
  assert(JSON.stringify(summary.fractionalWill) === JSON.stringify(["+2", "2 1/2 · Includes +2 once"]), `Will: ${JSON.stringify(summary.fractionalWill)}`);
  await page.getByRole("button", { name: "Add class", exact: true }).click();
  await chooseClass(2, "Rogue");
  for (let i = 0; i < 50; i++) {
    summary.fractionalBab = await total("BAB").locator("dd").allInnerTexts();
    if (JSON.stringify(summary.fractionalBab) === JSON.stringify(["+1", "1 1/4"])) break;
    await sleep(100);
  }
  summary.fractionalReflex = await total("Reflex").locator("dd").allInnerTexts();
  assert(JSON.stringify(summary.fractionalBab) === JSON.stringify(["+1", "1 1/4"]), `BAB: ${JSON.stringify(summary.fractionalBab)}`);
  assert(JSON.stringify(summary.fractionalReflex) === JSON.stringify(["+2", "2 5/6 · Includes +2 once"]), `Reflex: ${JSON.stringify(summary.fractionalReflex)}`);

  // Spellcasting: set up a Cleric worksheet and prepare Bless.
  await nav.getByRole("link", { name: "Tools", exact: true }).click();
  await page.getByRole("link", { name: "Spellcasting", exact: true }).click();
  await page.getByRole("heading", { name: "Spellcasting", level: 1 }).waitFor({ state: "visible", timeout: 60000 });
  await page.getByRole("button", { name: "Set up worksheet", exact: true }).click();
  let dialog = page.getByRole("dialog");
  await dialog.getByRole("radio", { name: /Individual slots/ }).check();
  await dialog.getByRole("spinbutton", { name: /Slots/i }).fill("2");
  await dialog.getByRole("button", { name: /^Default spell list ·/ }).click();
  await dialog.getByRole("button", { name: "Cleric", exact: true }).click();
  await dialog.getByRole("button", { name: "Create worksheet", exact: true }).click();
  const firstSlot = page.getByRole("region", { name: "1st level", exact: true }).locator("[data-slot]").first();
  await firstSlot.getByRole("button", { name: /^Prepare / }).click();
  dialog = page.getByRole("dialog");
  await dialog.getByRole("searchbox", { name: "Find a spell" }).fill("Bless");
  await dialog.getByRole("button", { name: "Bless", exact: true }).click();
  await dialog.getByRole("heading", { name: "Bless", exact: true }).waitFor({ state: "visible", timeout: 30000 });
  await dialog.getByRole("button", { name: "Prepare spell", exact: true }).click();
  for (let i = 0; i < 50; i++) {
    summary.spellcastingSlot1 = (await firstSlot.innerText()).replace(/\s+/g, " ").trim();
    if (summary.spellcastingSlot1.includes("Bless")) break;
    await sleep(100);
  }
  assert(summary.spellcastingSlot1.includes("Bless"), `slot 1: ${summary.spellcastingSlot1}`);

  // Attack routine: add a weapon and generate a roll.
  await nav.getByRole("link", { name: "Tools", exact: true }).click();
  await page.getByRole("link", { name: "Attack routine", exact: true }).click();
  await page.getByRole("heading", { name: "Attack routine", level: 1 }).waitFor({ state: "visible", timeout: 60000 });
  await page.locator('summary:has-text("Base values")').click();
  await page.getByLabel("Base attack bonus (BAB)", { exact: true }).fill("6");
  await page.getByLabel("STR modifier", { exact: true }).fill("4");
  await page.getByRole("button", { name: "Add weapon", exact: true }).click();
  dialog = page.getByRole("dialog");
  await dialog.getByLabel("Weapon name").fill("Axe");
  await dialog.getByLabel("Weapon type").selectOption({ label: "Ordinary" });
  await dialog.getByLabel("Base damage").fill("1d6");
  await dialog.getByLabel("Assign on save").selectOption({ label: "Primary weapon" });
  await dialog.getByRole("button", { name: "Save weapon", exact: true }).click();
  const rolls = page.locator(".attack-rolls > li");
  await rolls.first().waitFor({ state: "visible", timeout: 60000 });
  summary.attackRolls = await rolls.allInnerTexts();

  // Offline reload, search, open Fireball, star it, and check Home.
  await context.setOffline(true);
  await page.reload({ waitUntil: "domcontentloaded", timeout: 60000 });
  await page.getByRole("heading", { name: "Attack routine", level: 1 }).waitFor({ state: "visible", timeout: 60000 });
  summary.offlineReload = true;
  await page.goto(base + "#/search", { waitUntil: "domcontentloaded" });
  const search = page.locator("#search-input");
  await search.fill("Fireball");
  await page.locator(".results .hit-title").first().waitFor({ state: "visible", timeout: 120000 });
  summary.searchTop = await page.locator(".results .hit-title").allInnerTexts();
  assert(summary.searchTop[0] === "Fireball", `search top: ${JSON.stringify(summary.searchTop.slice(0, 5))}`);
  await page.locator(".results .hit-link").first().click();
  await page.getByRole("heading", { name: "Fireball", level: 1 }).waitFor({ state: "visible", timeout: 60000 });
  const star = page.locator(".bookmark-toggle");
  await star.click();
  await page.waitForFunction(() => document.querySelector(".bookmark-toggle")?.getAttribute("aria-pressed") === "true", null, { timeout: 15000 });
  await nav.getByRole("link", { name: "Home", exact: true }).click();
  const homeStar = page.locator(".home-bookmarks").getByRole("link", { name: /Fireball/ });
  await homeStar.waitFor({ state: "visible", timeout: 60000 });
  summary.offlineHomeStar = await homeStar.innerText();
  await page.reload({ waitUntil: "domcontentloaded", timeout: 60000 });
  await page.locator(".home-bookmarks").getByRole("link", { name: /Fireball/ }).waitFor({ state: "visible", timeout: 60000 });
  summary.offlineStarAfterReload = true;
  await page.getByRole("link", { name: /Fireball/ }).first().click();
  await page.getByRole("heading", { name: "Fireball", level: 1 }).waitFor({ state: "visible", timeout: 60000 });
  summary.offlineEntry = true;

  await sleep(500);
} catch (error) {
  summary.error = error.stack ?? String(error);
  summary.pageUrl = page.url();
} finally {
  summary.consoleErrors = consoleErrors;
  summary.pageErrors = pageErrors;
  summary.failedRequests = failedRequests;
  summary.requestCount = requests.length;
  summary.requestHosts = [...hosts].sort();
  summary.thirdPartyHosts = summary.requestHosts.filter((h) => h !== "phynics.github.io");
  await context.close();
  console.log(JSON.stringify(summary, null, 2));
  if (summary.error || consoleErrors.length || pageErrors.length || summary.thirdPartyHosts.length) process.exitCode = 1;
}
