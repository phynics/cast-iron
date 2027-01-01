import fs from "node:fs";
import path from "node:path";
import { installedTest as test, expect, GENERATED, goOffline, goOnline, loadCorpus } from "./fixtures";
import { corpusEntry, installLibrary } from "./helpers";

const { version, catalog } = loadCorpus();
const legal = JSON.parse(fs.readFileSync(path.join(GENERATED, version, "legal.json"), "utf8"));
const coverage = JSON.parse(fs.readFileSync(path.join(GENERATED, version, "coverage.json"), "utf8"));
const entry = corpusEntry("spell", "Fireball");
const stub = catalog.entries.find((candidate: any) => candidate.id === entry.id)!;

/** The group of a recorded coverage reason in the maintainer details. */
function reasonGroup(reason: string) {
  for (const group of ["converter derived exclusion", "converter native exclusion"]) {
    if (reason.startsWith(group)) return group;
  }
  if (reason.startsWith("no publication with a Section 15 notice")) {
    return "no publication with a Section 15 notice or a notice-pending decision";
  }
  if (reason.startsWith("converter coverage [")) {
    const end = reason.indexOf("]");
    if (end >= 0) return reason.slice(0, end + 1);
  }
  if (reason.startsWith("rights basis `")) {
    const end = reason.indexOf("`", "rights basis `".length);
    if (end >= 0) return reason.slice(0, end + 1);
  }
  return reason;
}

async function tableTotals(page: import("@playwright/test").Page, caption: string) {
  const table = page.locator("table", { has: page.locator("caption", { hasText: caption }) });
  return table.locator("tbody tr").evaluateAll((rows) =>
    rows.map((row) => [...row.children].slice(1).map((cell) => Number((cell.textContent ?? "0").replace(/,/g, "")))),
  );
}

test("Licensing information is preserved and accessible", async ({ page }) => {
  await installLibrary(page);
  // Reachable from the settings screen and from every entry.
  await page.goto("#/settings");
  await page.getByRole("main").getByRole("link", { name: "Legal and attribution", exact: true }).click();
  await expect(page.getByRole("heading", { level: 1, name: "Legal and attribution" })).toBeVisible();
  await expect(page.getByRole("main").getByRole("link", { name: "GitHub Issues", exact: true }))
    .toHaveAttribute("href", "https://github.com/phynics/cast-iron/issues");

  await expect(page.getByRole("main").getByRole("link", { name: "Settings", exact: true })).toHaveAttribute("href", "#/settings");

  // The index names every section, in page order, and a link moves focus to its heading.
  const contents = page.getByRole("navigation", { name: "Sections" });
  const headings = await page.locator("main h2[id]").evaluateAll((nodes) =>
    nodes.map((node) => ({ id: node.id, text: node.textContent })),
  );
  expect(headings.map((heading) => heading.id)).toContain("coverage");
  await expect(contents.getByRole("link")).toHaveText(headings.map((heading) => heading.text!));
  await contents.getByRole("link", { name: "Dataset" }).click();
  await expect(page.locator("#dataset")).toBeFocused();
  await expect(contents.locator("[aria-current]")).toHaveText("Dataset");
  await expect(page).toHaveURL(/#\/legal$/);

  // Nothing that a notice needs is folded: the Community Use notice and the Product Identity
  // declaration are open, and every licence starts closed but stays in the page.
  await expect(page.locator("#community-use + .legal-text")).toBeVisible();
  await expect(page.locator("#product-identity + .legal-text")).toBeVisible();
  const licences = page.locator("details.legal-license");
  await expect(licences).toHaveCount(legal.licenses.length);
  for (let index = 0; index < legal.licenses.length; index += 1) {
    await expect(licences.nth(index)).not.toHaveAttribute("open", "");
  }
  // No commit hash shows on load; the maintainer details hold them.
  await expect(page.locator("main")).not.toHaveText(/\b[0-9a-f]{40}\b/, { useInnerText: true });
  const maintainers = page.locator('details.coverage-more[data-detail="maintainers"]');
  await expect(maintainers.locator(":scope > summary")).toHaveText("Details for maintainers");
  await expect(maintainers).not.toHaveAttribute("open", "");
  await expect(page.getByText("Upstream path", { exact: true })).toHaveCount(0);

  const text = page.locator(".legal-text");
  await expect(text.filter({ hasText: "15. COPYRIGHT NOTICE" })).toHaveCount(1);
  await expect(text.filter({ hasText: "OPEN GAME LICENSE Version 1.0a" })).toHaveCount(1);
  expect(legal.licenses[0].text).toContain("15. COPYRIGHT NOTICE");
  await expect(page.getByRole("heading", { name: "Community Use notice" })).toBeVisible();
  await expect(page.locator("#community-use + .legal-text")).toHaveText(legal.community_use_notice);
  await expect(page.getByRole("heading", { name: "Product Identity declaration" })).toBeVisible();

  // Explicit CUP source bases are disclosed separately from the global notice. The pinned
  // library may predate these additive corpus records; once present, verify every title.
  const cupSources = (legal.publication_licenses ?? []).filter((basis: any) =>
    basis.license_refs.includes("legal#community-use"),
  );
  if (cupSources.length) {
    await expect(page.getByRole("heading", { name: "Sources using the Community Use Policy" })).toBeVisible();
    const sources = page.locator("#community-use-sources ~ .legal-list > li");
    await expect(sources).toHaveCount(cupSources.length);
    for (const basis of cupSources) await expect(sources.filter({ hasText: basis.title })).toHaveCount(1);
  } else {
    await expect(page.getByRole("heading", { name: "Sources using the Community Use Policy" })).toHaveCount(0);
  }

  // The reviewed records of #36 ship since corpus v0.1.27: none is excluded, each has its entry.
  const issue36ExcludedPaths = [
    "json/spells2.json#breeze",
    "json/spells13.json#drench",
    "json/spells6.json#jolt",
    "json/spells7.json#penumbra",
    "json/spells8.json#root",
    "json/spells8.json#scoop",
    "json/races2.json#primitive_human",
  ];
  for (const sourcePath of issue36ExcludedPaths) {
    expect(coverage.excluded.some((row: any) => row.path === sourcePath), sourcePath).toBe(false);
  }
  for (const id of [
    "ref/pclass/thought-thief-arcane-trickster",
    "ref/spell/breeze",
    "ref/spell/drench",
    "ref/spell/jolt",
    "ref/spell/penumbra",
    "ref/spell/root",
    "ref/spell/scoop",
    "ref/race/primitive-human",
  ]) {
    expect(catalog.entries.some((candidate: any) => candidate.id === id), id).toBe(true);
  }

  // Both dataset pins are shown with their repository, whichever library is installed. Their
  // commits are in the maintainer details, checked below.
  const datasets = page.locator("#dataset ~ .legal-list > li");
  await expect(datasets).toHaveCount(legal.datasets.length);
  for (const dataset of legal.datasets) {
    await expect(datasets.filter({ hasText: dataset.id })).toHaveCount(1);
    await expect(datasets.filter({ hasText: dataset.repository })).toHaveCount(1);
    await expect(datasets.filter({ hasText: dataset.commit })).toHaveCount(0);
  }

  // Every Section 15 line the compiler collected is shown.
  const lines = page.locator("#section-15 ~ .legal-list > li");
  await expect(lines).toHaveCount(legal.section_15.length);
  await expect(lines.first()).toContainText(legal.section_15[0].title);
  await expect(lines.last()).toContainText(legal.section_15.at(-1).title);

  // Publications shipped with a reviewed notice-pending decision are disclosed
  // separately, never as a fabricated Section 15 line.
  // A title whose reviewed basis does not name the OGL is a Community Use source, listed above
  // and not as an assumed Open Game License publication.
  const cupOnlyTitles = new Set(
    (legal.publication_licenses ?? [])
      .filter((basis: any) => !basis.license_refs.includes("ogl-1.0a"))
      .map((basis: any) => basis.title),
  );
  const pendingTitles: string[] = (legal.notice_pending ?? []).filter((title: string) => !cupOnlyTitles.has(title));
  if (legal.notice_pending?.length) {
    await expect(page.getByRole("heading", { name: "Section 15 notice pending" })).toBeVisible();
    const pending = page.locator("#notice-pending ~ .legal-list > li");
    await expect(pending).toHaveCount(pendingTitles.length);
    for (const title of pendingTitles) {
      await expect(pending.filter({ hasText: title })).toHaveCount(1);
    }
    for (const title of cupOnlyTitles) await expect(pending.filter({ hasText: title as string })).toHaveCount(0);
    expect(legal.section_15.map((line: any) => line.title)).not.toContain(legal.notice_pending[0]);
  }

  // Coverage opens with counts, not with every upstream path. The initial page stays small
  // enough for a phone, and each full table is built only when its disclosure opens.
  await expect(page.locator("[data-coverage-summary]")).toBeVisible();
  const renderedText = await page.evaluate(() => document.body.innerText.length);
  expect(renderedText, "the initial legal page must not carry the full coverage dump").toBeLessThan(600_000);
  await expect(page.locator('[data-detail="excluded"] table')).toHaveCount(0);
  await expect(page.locator('[data-detail="publications"] table')).toHaveCount(0);

  const contributing = coverage.by_publication.filter((row: any) => row.included_entries > 0);
  await expect(page.locator("#coverage-publications + p")).toContainText(
    `Entries from ${contributing.length.toLocaleString("en-US")} publications`,
  );
  const byKind = page.locator("table", { has: page.locator("caption", { hasText: "By category" }) });
  await expect(byKind.locator("tbody tr")).toHaveCount(Object.keys(coverage.by_kind).length);

  // The exclusion summary gives each reason in plain words: no record id, issue number or
  // converter term (#995). The rows and records must add back to the compiled report, without the
  // rows that the library holds from an earlier data source.
  const exclusionGroups = new Set(coverage.excluded.map((row: any) => reasonGroup(row.reason)));
  const exclusionSummary = page.locator("table", { has: page.locator("caption", { hasText: "Exclusions by reason" }) });
  const plainReasons = await exclusionSummary.locator("tbody th").allTextContents();
  expect(plainReasons.length).toBeGreaterThan(1);
  expect(plainReasons.length).toBeLessThan(12);
  for (const reason of plainReasons) expect(reason).not.toMatch(/ref\/|#\d|[`[\]]|converter|PSRD/);
  const leftOut = coverage.excluded.filter((row: any) => !/^(PSRD carry-over|legacy alias)/.test(row.reason));
  expect(leftOut.length).toBeLessThan(coverage.excluded.length);
  const paths = new Set(leftOut.map((row: any) => row.path));
  const overview = page.locator("#coverage-excluded + p");
  await expect(overview).toContainText(
    `${leftOut.length.toLocaleString("en-US")} exclusions across ${paths.size.toLocaleString("en-US")} distinct source paths`,
  );
  await expect(exclusionSummary.locator("thead th")).toHaveText(["Reason", "Exclusions", "Records"]);
  const exclusionTotals = await tableTotals(page, "Exclusions by reason");
  expect(exclusionTotals.reduce((sum, [rows]) => sum + rows, 0)).toBe(leftOut.length);
  expect(exclusionTotals.reduce((sum, [, records]) => sum + records, 0)).toBe(
    leftOut.reduce((sum: number, row: any) => sum + row.records, 0),
  );

  // The full tables remain available on demand. The record-level tables sit in the maintainer
  // details, which build their content when they first open.
  await maintainers.locator(":scope > summary").click();
  const commits = maintainers.locator("#coverage-datasets + .legal-list > li");
  await expect(commits).toHaveCount(legal.datasets.length);
  for (const dataset of legal.datasets) {
    await expect(commits.filter({ hasText: dataset.id }).filter({ hasText: dataset.commit })).toHaveCount(1);
  }
  const publications = page.locator('[data-detail="publications"]');
  await publications.locator("summary").click();
  const byPublication = publications.locator("table", { has: page.locator("caption", { hasText: "By publication" }) });
  await expect(byPublication.locator("tbody tr")).toHaveCount(coverage.by_publication.length);
  await expect(byPublication).toContainText(String(coverage.by_publication[0].included_entries));

  const recorded = maintainers.locator('[data-detail="excluded-reasons"]');
  await recorded.locator("summary").click();
  await expect(recorded.locator("tbody tr")).toHaveCount(exclusionGroups.size);
  const excluded = maintainers.locator('[data-detail="excluded"]');
  await expect(excluded.locator("summary")).toContainText(`All log rows (${coverage.excluded.length.toLocaleString("en-US")})`);
  await excluded.locator("summary").click();
  await expect(excluded.getByText("Upstream path", { exact: true })).toBeVisible();
  const excludedTable = excluded.locator("table", { has: page.locator("caption", { hasText: "Excluded from this library" }) });
  await expect(excludedTable.locator("tbody tr")).toHaveCount(coverage.excluded.length);
  await expect(excludedTable).toContainText(coverage.excluded[0].path);
  // The rows are built once: closing the disclosure hides them but keeps them mounted.
  await excluded.locator("summary").click();
  await expect(excluded).not.toHaveAttribute("open", "");
  await expect(excludedTable.locator("tbody tr")).toHaveCount(coverage.excluded.length);

  if (coverage.rejected.length) {
    const rejectedGroups = new Set(coverage.rejected.map((row: any) => reasonGroup(row.reason)));
    const rejectedSummary = page.locator("table", { has: page.locator("caption", { hasText: "Rejected records by reason" }) });
    await expect(rejectedSummary.locator("tbody tr")).toHaveCount(rejectedGroups.size);
    const rejected = maintainers.locator('[data-detail="rejected"]');
    await rejected.locator("summary").click();
    await expect(rejected.locator("table").locator("tbody tr")).toHaveCount(coverage.rejected.length);
  }

  await expect(maintainers.locator("table", { has: page.locator("caption", { hasText: "Link coverage" }) })).toBeVisible();

  // An entry carries the Section 15 line of every publication it came from, and a link back here.
  const sourceIds: string[] = (entry as any).source_ids ?? [stub.source];
  const copyrights = [...new Set(sourceIds.map((id) => catalog.sources.find((candidate: any) => candidate.id === id)?.copyright).filter(Boolean))];
  await page.goto(`#/entry/${entry.id}`);
  await expect(page.locator(".entry-foot .copyright")).toHaveCount(copyrights.length);
  for (const copyright of copyrights) {
    await expect(page.locator(".entry-foot .copyright").filter({ hasText: copyright })).toHaveCount(1);
  }
  // The licence line follows the entry's own `license_refs`.
  const refs: string[] = (entry as any).license_refs ?? [];
  const foot = page.locator(".entry-foot .muted").first();
  if (refs.includes("ogl-1.0a")) await expect(foot).toContainText("Open Game License content.");
  const cupOnly = [...loadCorpus().entries.values()].find(
    (candidate: any) =>
      (candidate.license_refs ?? []).length > 0 &&
      !candidate.license_refs.includes("ogl-1.0a") &&
      candidate.license_refs.includes("legal#community-use"),
  );
  if (cupOnly) {
    await page.goto(`#/entry/${cupOnly.id}`);
    await expect(page.locator(".entry-foot .muted").first()).toContainText("Used under Paizo's Community Use Policy.");
    await expect(page.locator(".entry-foot .muted").first()).not.toContainText("Open Game License content.");
    await page.goto(`#/entry/${entry.id}`);
  }
  await page.locator(".entry-foot a[href='#/legal']").click();
  await expect(page.getByRole("heading", { level: 1, name: "Legal and attribution" })).toBeVisible();
});

test("The license notices of the Rust libraries open offline", async ({ page, context, server }) => {
  await installLibrary(page);
  await goOffline(context, server);
  await page.goto("#/legal");
  await page.reload();
  const notices = page.locator('details[data-detail="crate-licenses"]');
  await expect(notices.locator("pre")).toHaveCount(0);
  await notices.locator(":scope > summary").click();
  const text = notices.locator("pre");
  await expect(text).toContainText("license notices of the Rust code in the app");
  await expect(text).toContainText("Copyright (c) 2022 Greg Johnston");
  await expect(text).toContainText("Permission is hereby granted");
  // Some crates publish no copyright line. The notices say so and name the authors (#1418).
  await expect(text).toContainText("Its sources have no copyright line.");
  await goOnline(context, server);
});
