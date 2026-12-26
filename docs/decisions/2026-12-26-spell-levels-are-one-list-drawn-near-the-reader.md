---
title: "Spell levels are one list, drawn near the reader"
date: 2026-12-26
status: partly-superseded
superseded_by: ["2026-12-26-named-fields-on-a-phone"]
issues: [1041, 1182]
prs: []
area: ui
---

# Spell levels are one list, drawn near the reader, 2026-12-26

The owner chose one list that goes on over all levels, with a strip that jumps (#1041). The longest is
Wizard with 1,219 spells. The owner allowed one level at a time as a fallback if one list was too slow.

The fallback is not used. Chromium at 390 × 844 with the processor slowed 6 times, four runs of each build
in turn, on a host with other work:

| | All levels before | One list now |
|---|---|---|
| First rows | 148 to 199 ms | 132 to 181 ms |
| All 1,219 rows | 5.8 to 6.3 s, mean 6.0 | 5.5 to 7.1 s, mean 6.4 |
| Longest task | 267 to 389 ms | 331 to 441 ms |
| Frame while scrolling, median | 117 to 136 ms | 118 to 150 ms |

Measure each build in a browser profile of its own: the service worker of a profile goes on with the build
that it installed.

- **40 rows in each frame.** With 24 the first rows were as fast, but the whole list took 8 s where the old
  page took 5: the cost goes with the number of frames more than with the rows.
- **All rows are drawn in the end.** Rows that exist only near the view would break Find in page, printing
  and the list of links of a screen reader.
- **The page corrects its own scroll.** Scroll anchoring is off for this list, because the page must
  hold in a browser without it too. `views/list_parts.rs` does the work. It carries the part of a pixel that a browser rounds away; without this the text moved by
  4 px over a whole list.

## What it replaces

In [2026-11-15 Spell hub, class lists and the school multi-select](2026-11-15-spell-hub-class-lists-and-the-school-multi-select.md):
the level bar that does not stay on screen, `All levels`, and a level as a list of its own. The address of
a level is the same and opens the list at that level. The schools in the route and the hub stay.
