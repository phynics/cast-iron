---
title: "Tables keep their column and row names in view"
date: 2026-12-23
status: current
superseded_by: []
issues: [981]
prs: []
area: ui
---

# Tables keep their column and row names in view, 2026-12-23

A class table lost its column names after a few levels, and every other wide table lost its row names when
it scrolled sideways.

**Class tables repeat the names above every fifth level.** A table scrolls sideways inside its own box, and
a sticky header row sticks to the nearest box that scrolls. That is the table's box, which does not scroll
down, so the row would never stick to the page. The two other ways were rejected:

- A box with a height limit makes the header stick, but puts a second vertical scroll in the page. A finger
  that scrolls the page stops in the table, and Find in page and an arrival at a section must scroll two boxes.
- A copy of the header that a script moves over the page costs code on each scroll and must follow the
  sideways scroll and the widths of the columns.

The repeated rows cost no script, work in every engine and move with their columns. They are `aria-hidden`
and hold no text: the stylesheet writes the names from `data-label`. Find in page, a copy of the table and a
screen reader meet each name once. Print hides the rows, because the header row repeats on each page.

**Every other table wraps its text, and pins its first column.** It took the width of its longest lines
before and so scrolled on a phone when its text could have wrapped. The first column names the rows. It is
sticky, opaque and at most 45% of the box, so a value always has room beside it. A table whose first column
has a cell over several rows is not pinned: the cells of the second column would then be first in their row.
