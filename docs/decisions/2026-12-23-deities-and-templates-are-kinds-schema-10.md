---
title: "Deities and templates are kinds, and SCHEMA_VERSION is 10"
date: 2026-12-23
status: current
superseded_by: []
issues: [673]
prs: []
area: content
---

# Deities and templates are kinds, and SCHEMA_VERSION is 10, 2026-12-23

The owner chose the shape in
[the body owns printed values](2026-12-22-body-owns-printed-values.md): a kind for deities and a kind
for templates, in one schema increase. This entry records the choices that the design note left open.

## What changes

- `EntryKind::Deity` (`deity`, `Deities`) and `EntryKind::Template` (`template`, `Templates`) have no
  typed fields. The enum declares them last; `EntryKind::ALL` lists them after `Haunt`.
- `SCHEMA_VERSION` is 10, because an older client fails on an unknown kind. The new client reads
  schemas 1 to 10. `INDEX_FORMAT_VERSION` and the corpus format do not change.
- The list filters come from the printed rows (`docs/corpus-format.md`): alignment, domain and
  pantheon for a deity; acquired, inherited or simple for a template. The challenge rating change of
  a template is not a filter.
- The Kind menu of the search page lists only the kinds that the library holds, so a library whose
  deities are still rules shows no empty kind.
- Link previews cover the two kinds. A deity and a template open with labelled rows, so the preview
  reads the first paragraph without a label, for a deity the one under `Description`.
- The two kinds keep no heading aliases in search, like every kind but `Rules`. Most of their headings
  repeat across entries (`Details`, `Description`, `Follower Options`).

## Old addresses

Both kinds leave book Contents, as every kind with a list page does. An address that was saved before
would lose its row, so:

- an address of a deity or template row, or of a heading under one, opens that entry;
- an address of a chapter that now holds only list-page kinds opens the book page, which links the
  lists.

A row that was listed only as the parent of such rows opens its chapter. The compile notes still count
those rows as not opening their row.

A search address with `kind=rule` no longer finds deities and templates.

## Order of the changes

As for haunts (#618): this app change merges first, because the check of the data repository builds
the tools from the app's `main`; then the data change sets the two kinds
(`cargo xtask corpus-migrate-family-kinds`) and is tagged; then a pin brings it to the app. The app
change waits for a release on schema 9. Between this change and the pin, do not promote `main`: the
release would force a schema upgrade and show nothing new. The pin pull request needs the upgrade
check of [releasing.md](../releasing.md).
