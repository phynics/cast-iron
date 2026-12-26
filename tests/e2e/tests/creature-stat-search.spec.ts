import { installedTest as test, expect, loadCorpus } from "./fixtures";
import { inlineText, installLibrary, openManagedGroup, visibleWithout, waitControlled } from "./helpers";

const list = "#/browse/kind/creature";
const rider = "ref/npc/mammoth-rider";
const elephant = "ref/monster/elephant";
const cavalry = "ref/carried/game-mastery-guide/monsters/military/cavalry";
const guard = "ref/carried/game-mastery-guide/monsters/mercenaries/caravan-guard";

// An independent scan of the compiled rows. Include the words of links, never their targets.
// The GM's whole-word count for 1.5.0 was 141. Compare ids so two errors cannot cancel out.
function trample(off: string[] = []) {
  const { catalog, entries } = loadCorpus();
  const disabled = [...off, ...catalog.sources.filter((book) => book.third_party).map((book) => book.id)];
  return catalog.entries.filter((stub) => {
    if (stub.kind !== "creature" || !visibleWithout(stub, disabled)) return false;
    return entries.get(stub.id)!.body.some((block) =>
      block.t === "stat_block" && block.rows.some((row: any) =>
        /\btrample/i.test(row.label + " " + inlineText(row.value))));
  }).map((stub) => stub.id).sort();
}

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
    const results = async (expected: string[]) => {
      await expect(count).toHaveText(new RegExp(`^${expected.length} of`), { timeout: 30_000 });
      const ids = await main.locator(".kind-row > a").evaluateAll((links) =>
        links.map((link) => link.getAttribute("href")!.slice("#/entry/".length)).sort());
      expect(ids).toEqual(expected);
    };
    const all = trample();
    expect(all).toContain(rider);
    expect(all).not.toContain(guard);

    await main.getByRole("searchbox", { name: "Find by name" }).fill("TrAmPlE");
    await main.getByRole("button", { name: "Search stat blocks" }).click();
    await expect(scope).toBeChecked();
    await expect(query).toHaveValue("TrAmPlE");
    await results(all);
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
    await expect(count).toHaveText(new RegExp(`^${all.length} of`));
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
