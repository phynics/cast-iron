---
title: "The Legal page gives plain exclusion reasons"
date: 2026-12-23
status: partly-superseded
superseded_by: ["2026-12-29-keep-exclusion-excerpts-out-of-downloads"]
issues: [995]
prs: []
area: licensing
---

# The Legal page gives plain exclusion reasons, 2026-12-23

- **The public table uses a few plain reasons.** The recorded reasons had grown to 257 rows, with record ids, issue numbers and converter terms. `plain_reason` in `views/legal.rs` puts each recorded reason in one of eight groups by its first words. This replaces the rule of [2026-11-05](2026-11-05-legal-coverage-summary-and-publication-filter.md) that an unrelated reason stays whole in the public table.
- **Content that the library holds is not counted as left out.** The rows `PSRD carry-over` and `legacy alias` record content that came from an earlier data source. They stay in the maintainer details only. The public counts add up to all the other rows.
- **A new reason never shows its text there.** A reason that no group names counts under `Other reasons`. A corpus update can so make the row larger, but it cannot put maintainer text on the page.
- **The recorded text stays in the app.** `Details for maintainers` holds the grouped recorded reasons (`Reasons as recorded`) and every excluded path with its reason. `coverage.json` did not change.
