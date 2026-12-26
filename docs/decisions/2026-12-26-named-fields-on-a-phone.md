---
title: "Named fields on a phone"
date: 2026-12-26
status: current
superseded_by: []
issues: [1230]
prs: []
area: ui
---

# Named fields on a phone, 2026-12-26

The owner chose B in the second round of designs for #1230. A strip that scrolls sideways
hides choices, including the choice in a shared address. A field keeps both its name and the
current value in sight. The cost is opening the sheet even for a common choice. From 64rem
there is room for the existing column of links.

The action depends on what the reader wants to do.

- **Keep several values.** A type, category or group opens checkboxes. The reader can search
  a long list of labels and change more than one field before leaving. The counts follow the
  draft. Only `Show N` changes the list, so Back undoes the whole choice in one step.
- **Replace one value.** Search shows `Kind` and a book shows `Section`. A check marks the
  current row. A press switches to that row and closes the sheet. There is no draft to confirm.
  Search keeps its separate Book filter.
- **Jump.** A spell level names a place in one continuous list. Its heading opens all the
  levels with their counts. Arrows go to the previous or next heading, skipping levels with
  no rows. Choosing a level leaves all the other spells on the page.

For Creatures and Add creatures the owner chose T1. Type, Terrain and CR each have a direct
control because readers often combine all three. Terrain stays out of More. The creature
controls are a separate part of #1230.

This replaces only the phone strips in the decisions on
[kind lists](2026-12-26-a-list-has-a-strip-and-one-row-of-controls.md),
[spell lists](2026-12-26-spell-levels-are-one-list-drawn-near-the-reader.md),
[Search](2026-12-26-search-is-one-place.md) and
[book pages](2026-12-24-a-book-page-lists-its-entries.md).
The addresses and the distinction between a filter by book and a list from one book stay.
