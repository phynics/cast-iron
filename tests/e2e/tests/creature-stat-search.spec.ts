import { installedTest as test, expect, loadCorpus } from "./fixtures";
import { inlineText, installLibrary, openManagedGroup, visibleWithout, waitControlled } from "./helpers";

const list = "#/browse/kind/creature";
const rider = "ref/npc/mammoth-rider";
const kaminari = "ref/monster/kami-kaminari";
const elephant = "ref/monster/elephant";
const cavalry = "ref/carried/game-mastery-guide/monsters/military/cavalry";
const guard = "ref/carried/game-mastery-guide/monsters/mercenaries/caravan-guard";

// An independent scan of the compiled rows. Include the words of links, never their targets.
// Compare every field and named set so two errors cannot cancel out in the count.
function trample(off: string[] = []) {
  const { catalog, entries } = loadCorpus();
  const disabled = [...off, ...catalog.sources.filter((book) => book.third_party).map((book) => book.id)];
  const results = [];
  for (const stub of catalog.entries) {
    if (stub.kind !== "creature" || !visibleWithout(stub, disabled)) continue;
    const entry = entries.get(stub.id)!;
    const sets = (entry as { stat_sets?: { title: string; anchor: string }[] }).stat_sets;
    let current = { title: "", href: "", fields: [] as string[] };
    const matches = [];
    for (const block of entry.body) {
      if (sets?.length && block.t === "heading" && block.level === 2) {
        const set = sets.find((s) => s.anchor === block.anchor)!;
        current = { title: set.title, href: `#/entry/${stub.id}?a=${set.anchor}`, fields: [] };
      }
      if (block.t !== "stat_block") continue;
      for (const row of block.rows) {
        const hit = /\btrample\w*/i.exec(row.label + " " + inlineText(row.value));
        if (!hit) continue;
        if (!current.fields.length) matches.push(current);
        const label = row.label === "Spec Att" ? "Special Attacks" : row.label;
        current.fields.push(`${label}: ${hit[0]}`);
      }
    }
    if (matches.length) results.push({ id: stub.id, matches });
  }
  return results.sort((a, b) => a.id.localeCompare(b.id));
}

test("Stat block search retries a failed offline read on reselecting the scope", async ({ page, context }) => {
  await installLibrary(page);
  await waitControlled(page);
  await context.setOffline(true);
  await page.goto(list + "?name=trample");
  const main = page.locator("main");
  await expect(main.getByRole("button", { name: "Search stat blocks" })).toBeVisible();
  await page.evaluate(() => {
    const match = Cache.prototype.match;
    Cache.prototype.match = function (request, options) {
      const address = request instanceof Request ? request.url : String(request);
      if (address.includes("/entries/creature-")) {
        Cache.prototype.match = match;
        return Promise.resolve(undefined);
      }
      return match.call(this, request, options);
    };
  });
  const scope = main.getByRole("radio", { name: "Stat block" });
  await scope.check();
  await expect(main.getByRole("alert")).toContainText("retry");
  await expect(main.locator(".list-count")).not.toContainText("Loading");
  await main.getByRole("radio", { name: "Name", exact: true }).check();
  await scope.check();
  await expect(main.locator(".list-count")).toHaveText(new RegExp(`^${trample().length} of`), { timeout: 30_000 });
  await expect(main.getByRole("alert")).toHaveCount(0);
  await expect(main.getByRole("searchbox")).toHaveValue("trample");
});

for (const width of [390, 1280]) {
  test(`Stat block search offline at ${width} px keeps the creature, set and encounter controls`, async ({ page, context }) => {
    await page.setViewportSize({ width, height: 844 });
    await installLibrary(page);
    await waitControlled(page);
    await context.setOffline(true);
    await page.goto(list);
    const main = page.locator("main");
    const query = main.getByRole("searchbox", { name: "Find in stat blocks" });
    const scope = main.getByRole("radio", { name: "Stat block" });
    const row = (id: string) => main.locator(`.kind-row:has(> a[href="#/entry/${id}"])`);
    const count = main.locator(".list-count");
    const results = async (expected: ReturnType<typeof trample>) => {
      await expect(count).toHaveText(new RegExp(`^${expected.length} of`), { timeout: 30_000 });
      const actual = await main.locator(".stat-matches").evaluateAll((rows) => rows.map((row) => {
        const li = row.closest("li")!;
        const id = li.querySelector(".encounter-sets")?.getAttribute("data-keep") ??
          li.querySelector(":scope > a, a.encounter-name")!.getAttribute("href")!.slice("#/entry/".length);
        const links = [...row.querySelectorAll("a")];
        const matches = (links.length ? links : [row]).map((set) => ({
          title: set.querySelector("strong")?.textContent ?? "",
          href: set.getAttribute("href") ?? "",
          fields: [...set.querySelectorAll(".stat-excerpt")].map((field) =>
            `${field.querySelector("b")!.textContent}: ${field.querySelector("mark")!.textContent}`),
        }));
        return { id, matches };
      }));
      expect(actual.sort((a, b) => a.id.localeCompare(b.id))).toEqual(expected);
    };
    const all = trample();
    const ids = all.map((result) => result.id);
    expect(ids).toContain(rider);
    expect(ids).not.toContain(guard);

    await main.getByRole("searchbox", { name: "Find by name" }).fill("TrAmPlE");
    await main.getByRole("button", { name: "Search stat blocks" }).click();
    await expect(scope).toBeChecked();
    await expect(query).toHaveValue("TrAmPlE");
    await results(all);
    await expect(row(kaminari)).toHaveCount(1);
    await expect(row(kaminari).locator(".stat-excerpt b")).toHaveText(["Special Attacks", "Feats"]);
    await expect(row(kaminari).locator("mark")).toHaveText(["trample", "Trample"]);
    await expect(row(elephant).locator(".stat-matches")).toContainText("Special Attacks");
    await expect(row(cavalry).locator(".stat-matches")).toContainText("Feats");
    await expect(row(cavalry).locator("mark")).toHaveText("Trample");
    await expect(row(rider).locator(".stat-matches a")).toHaveText([
      /Mammoth Rider.*Feats.*Trample/, /Mammoth Steed.*Special Attacks.*trample/,
    ]);
    await expect(row(rider).locator("mark")).toHaveText(["Trample", "trample"]);
    const set = row(rider).getByRole("link", { name: /Mammoth Steed/ });
    await set.evaluate((el) => el.scrollIntoView({ block: "center" }));
    await expect(set).toBeInViewport();
    const place = await page.evaluate(() => window.scrollY);
    await set.click();
    await expect(page.locator("#h-stat-mammoth-steed")).toBeInViewport();
    await page.goBack();
    await expect(query).toHaveValue("TrAmPlE");
    await expect.poll(async () => Math.abs(await page.evaluate(() => window.scrollY) - place)).toBeLessThan(5);
    await expect(set).toBeInViewport();

    await query.fill("11d8+44");
    await expect(row(elephant).locator(".stat-excerpt")).toContainText(/hp .*11d8\+44/);
    await query.fill("fast healing 15");
    // More than 200 matches open in A to Z groups on this pin.
    const group = main.getByRole("link", { name: /^K, .*creatures/ });
    await expect(group.or(row(kaminari))).toBeVisible();
    if (await group.isVisible()) await group.click();
    await expect(row(kaminari).locator(".stat-excerpt").filter({ hasText: "fast healing 15" })).toContainText(/^hp /);
    await query.fill("trample ac hp");
    // A disclosure belongs to one set. It must not turn a third field into another link.
    await expect(row(rider).locator(".stat-matches a")).toHaveCount(2);
    const sets = row(rider).locator(".stat-matches details");
    await expect(sets).toHaveCount(2);
    // A query replacement discards the rider's expansion even if the same
    // words return later in this history entry.
    await sets.first().locator("summary").click();
    await expect(sets.first()).toHaveJSProperty("open", true);
    await query.fill("trample");
    await expect(sets).toHaveCount(0);
    await query.fill("trample ac hp");
    await expect(sets).toHaveCount(2);
    await expect(sets.first()).toHaveJSProperty("open", false);
    const extra = row(kaminari).locator("details");
    await expect(row(kaminari).locator(".stat-excerpt:visible")).toHaveCount(2);
    const more = extra.locator("summary");
    await expect(more).toBeVisible();
    expect((await more.boundingBox())!.height).toBeGreaterThanOrEqual(44);
    await more.click();
    await expect(extra.locator(".stat-excerpt").first()).toBeVisible();
    await expect(row(kaminari).locator(".stat-excerpt b")).toContainText(["AC", "hp", "Special Attacks", "Feats"]);
    await expect.poll(() => page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(width);

    // Back restores both the entry and the particular set whose fields were open.
    await sets.last().locator("summary").click();
    await expect(sets.last()).toHaveJSProperty("open", true);
    await row(kaminari).locator(":scope > a").click();
    await expect(page).toHaveURL(new RegExp(`#/entry/${kaminari}$`));
    await page.goBack();
    await expect(query).toHaveValue("trample ac hp");
    await expect(extra.locator(".stat-excerpt").first()).toBeVisible();
    await expect(sets.first()).toHaveJSProperty("open", false);
    await expect(sets.last()).toHaveJSProperty("open", true);

    // A label and a linked value in the rider, not the steed. Neither set has both
    // Spirited Charge and the steed's Diehard.
    await query.fill("fea spiri tram");
    await expect(row(rider).locator(".stat-matches a")).toHaveCount(1);
    await expect(row(rider).locator(".stat-matches a")).toHaveAttribute("href", `#/entry/${rider}?a=stat-mammoth-rider`);
    await query.fill("spirited diehard trample");
    await expect(row(rider)).toHaveCount(0);
    await page.goto(list + "?facet=creature_type:animal&facet=cr:7&name=trample");
    await scope.check();
    await expect(row(elephant)).toBeVisible();
    await expect(row(cavalry)).toHaveCount(0);
    await query.clear();
    await expect(page).toHaveURL(/\?facet=creature_type:animal&facet=cr:7&scope=stat$/);
    await expect(row(elephant).locator(".stat-matches")).toHaveCount(0);

    await page.goto("#/quick/encounter/creatures");
    await scope.check();
    await query.fill("trample");
    await results(all);
    await main.getByRole("button", { name: "Elephant: one more", exact: true }).click();
    await expect(main.getByRole("spinbutton", { name: "Elephant", exact: true })).toHaveValue("1");
    // The mount prints no CR. It has a direct link, while the rider keeps its quantity.
    await expect(main.getByRole("button", { name: "Mammoth Rider: one more" })).toBeVisible();
    await expect(main.locator(`.stat-matches a[href="#/entry/${rider}?a=stat-mammoth-steed"]`)).toBeVisible();
    await query.fill("tramp");
    await expect(page).toHaveURL(/name=tramp$/);
    await expect(main.getByRole("spinbutton", { name: "Elephant", exact: true })).toHaveValue("1");
    await expect.poll(() => page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(width);

    await openManagedGroup(page, "bestiary");
    await page.locator('.manage-books [data-book-id="bestiary"] input').uncheck();
    await page.goto(list + "?scope=stat&name=trample");
    await results(trample(["bestiary"]));
    await expect(row(elephant)).toHaveCount(0);
  });
}
