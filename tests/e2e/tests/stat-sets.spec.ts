import { installedTest as test, expect, loadCorpus } from "./fixtures";
import { installLibrary } from "./helpers";

// A creature that prints several stat sets lists them on its entry page (#166). The pinned corpus
// has real sets (corpus v0.1.90: the Aether Elemental and the other elementals, Waldgeist, Benaioh and
// the goblin vulture pilot), so the spec reads the compiled library with no overlay. The
// derivation, the drift rule and the CR facet are the native tests' business
// (`cast_iron_schema::stat_sets`, the compiler's corpus tests).

const corpus = loadCorpus();
const TARGET = "ref/monster/aether-elemental";
const SECOND = "ref/monster/waldgeist";
const CONTROL = [...corpus.entries.values()].find(
  (entry) => entry.kind === "creature" && entry.id !== TARGET && !((entry as any).stat_sets ?? []).length,
);

test.beforeEach(async ({ page }) => {
  await installLibrary(page);
});

test("a creature with several stat sets lists them with their rating and jumps to a set", async ({ page }) => {
  const sets: any[] = (corpus.entries.get(TARGET) as any)?.stat_sets ?? [];
  expect(sets.map((set) => set.anchor), "Aether Elemental has its six sets in the compiled library").toEqual([
    "stat-small",
    "stat-medium",
    "stat-large",
    "stat-huge",
    "stat-greater",
    "stat-elder",
  ]);

  const list = page.getByRole("navigation", { name: "Stat sets" });

  await test.step("the sets are listed above the body, in order, with CR and size, named as one", async () => {
    await page.goto(`#/entry/${TARGET}`);
    await expect(page.getByTestId("entry-title")).toBeVisible();
    await expect(list).toHaveCount(1);
    const links = list.getByRole("link");
    await expect(links).toHaveCount(6);
    await expect(links.nth(0)).toHaveAccessibleName("Small Aether Elemental, CR 1 · Small");
    await expect(links.nth(1)).toHaveAccessibleName("Medium Aether Elemental, CR 3 · Medium");
    await expect(links.nth(2)).toHaveAccessibleName("Large Aether Elemental, CR 5 · Large");
    await expect(links.nth(3)).toHaveAccessibleName("Huge Aether Elemental, CR 7 · Huge");
    await expect(links.nth(4)).toHaveAccessibleName("Greater Aether Elemental, CR 9 · Huge");
    await expect(links.nth(5)).toHaveAccessibleName("Elder Aether Elemental, CR 11 · Huge");
    await expect(links.nth(5)).toHaveAttribute("href", `#/entry/${TARGET}?a=stat-elder`);
    // The list comes before the body it points into.
    const listTop = (await list.boundingBox())!.y;
    const bodyTop = (await page.locator(".rich").first().boundingBox())!.y;
    expect(listTop).toBeLessThan(bodyTop);
  });

  await test.step("a link scrolls to its heading and the list keeps working after it", async () => {
    await list.getByRole("link", { name: /Elder Aether Elemental/ }).click();
    await expect(page).toHaveURL(new RegExp(`#/entry/${TARGET}\\?a=stat-elder$`));
    await expect(page.locator("#h-stat-elder")).toBeInViewport();
    await list.getByRole("link", { name: /Large Aether Elemental/ }).click();
    await expect(page.locator("#h-stat-large")).toBeInViewport();
  });

  await test.step("a set with a rating and no size is named by its rating alone", async () => {
    await page.goto(`#/entry/${SECOND}`);
    await expect(page.getByTestId("entry-title")).toBeVisible();
    const links = list.getByRole("link");
    await expect(links).toHaveCount(2);
    await expect(links.nth(0)).toHaveAccessibleName("Waldgeist, CR 8 · Small");
    await expect(links.nth(1)).toHaveAccessibleName("Possessed Tree, CR 5");
  });

  await test.step("a creature with no stat sets shows no list", async () => {
    expect(CONTROL, "the compiled library has a creature without derived stat sets").toBeTruthy();
    await page.goto(`#/entry/${CONTROL!.id}`);
    await expect(page.getByTestId("entry-title")).toBeVisible();
    await expect(page.getByRole("navigation", { name: "Stat sets" })).toHaveCount(0);
  });
});

// The stat block of a creature (#911): lines between two rules, closed by the strip of play values.
// The arrangement and the proof that no row is lost are native (`cast_iron_schema::stat_layout`,
// `cargo xtask stat-blocks`); this reads what the browser draws.
for (const { id, strip } of [
  { id: "ref/monster/owlbear", strip: ["AC", "hp", "Init", "Fort", "Ref", "Will"] },
  { id: "ref/npc/cautious-archer", strip: ["AC", "hp", "Init", "Fort", "Ref", "Will", "Fort, Ref, Will"] },
]) {
  test(`a creature's statistics close with one strip and lose no value: ${id.split("/").pop()}`, async ({ page }) => {
    await page.setViewportSize({ width: 390, height: 844 });
    await page.goto(`#/entry/${id}`);
    await expect(page.getByTestId("entry-title")).toBeVisible();
    await expect(page.locator(".strip-vitals")).toHaveCount(1);
    await expect(page.locator(".strip-vitals dt")).toHaveText(strip);
    await expect(page.locator(".strip-abilities dt")).toHaveText(["Str", "Dex", "Con", "Int", "Wis", "Cha"]);

    // Each word of each printed value stands in the statistics, whatever part of them holds it.
    const drawn = (await page.locator(".stat-block").allTextContents()).join(" ").toLowerCase();
    const text = (nodes: any[]): string => nodes.map((node) => node.v ?? (node.c ? text(node.c) : " ")).join("");
    for (const block of (corpus.entries.get(id) as any).body.filter((block: any) => block.t === "stat_block")) {
      for (const row of block.rows) {
        for (const word of text(row.value).split(/[\s()[\],;]+/).filter(Boolean)) {
          expect(drawn, `${row.label}: ${word}`).toContain(word.toLowerCase());
        }
      }
    }

    // The strip stands above the attacks, and the page never scrolls sideways, at 200% text too.
    for (const [width, size] of [[390, 100], [320, 100], [390, 200], [320, 200]]) {
      await page.setViewportSize({ width, height: 844 });
      await page.evaluate((size) => { document.documentElement.style.fontSize = `${size}%`; }, size);
      const cut = await page.evaluate(() => [...document.querySelectorAll(".stat-block dt:not(.sr-only), .stat-block dd")]
        .filter((el) => el.getBoundingClientRect().right > innerWidth + 0.5).length);
      expect(cut, `${width} px at ${size}%`).toBe(0);
      expect(await page.evaluate(() => document.documentElement.scrollWidth - innerWidth), `${width} px at ${size}%`)
        .toBeLessThanOrEqual(0);
    }
  });
}
