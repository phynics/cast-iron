---
title: "A list has a strip and one row of controls"
date: 2026-12-26
status: partly-superseded
superseded_by: ["2026-12-26-named-fields-on-a-phone"]
issues: [1041, 1182]
prs: []
area: ui
---

# A list has a strip and one row of controls, 2026-12-26

The owner chose the strip of the book page for the lists of one kind (#1182) and the spell lists (#1041).
DESIGN.md, "List pages" and "Filter menu", has the form. These points are not in the code:

- **The filters on a phone are a draft until `Show N`.** The sheet covers the list, so a reader does not see
  a change behind it, and each choice would be a step of Back. On a wide screen the list is beside the menu,
  so each choice applies at once, as before.
- **The strip takes one value, and several stay possible.** One press on the strip replaces the value, as on
  the book page. Lists of two types are in saved addresses, so `Choose several` and the sheet keep them.
- **`CR` is always a range of two presses.** Single ratings with a gap can still come from an old address,
  which the grid shows; a new press starts a new range.
- **`Book` is a filter of its own (`facet=book:`).** `?source=` stays the list of one book, which the Books
  pages lead to: it names its book in a pill and has no `Book` filter.

## What it replaces

- In [2026-12-22 The creature list has more filters](2026-12-22-the-creature-list-has-more-filters-and-an-order-by-cr.md):
  the `More filters` button, the `From` and `To` selects, and ticks for single ratings.
- In [2026-11-22 Spell row density is one text toggle](2026-11-22-spell-row-density-is-a-text-toggle.md):
  the place at the end of the level bar. The toggle stands beside the title on a wide screen, and a phone has
  two chips in the `Filter` sheet.
