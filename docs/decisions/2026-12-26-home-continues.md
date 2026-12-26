---
title: "Home starts with what the reader was doing"
date: 2026-12-26
status: current
superseded_by: []
issues: [1085]
prs: []
area: ui
---

# Home starts with what the reader was doing, 2026-12-26

Closes [#1085](https://github.com/phynics/cast-iron/issues/1085). The owner chose this drawing from three.
DESIGN.md, "Home", has the form. These points are not in the code:

- **Continue holds single places, not a history.** It has the entry that was open last, the place in the
  book that was read last, and each tool with saved work. The list of what was viewed stays on the empty
  Search page, where a reader looks for something.
- **An entry stands there without its book**, because the place in the book is a line of its own.
- **Every category is on one level.** The two groups, the cards and their descriptions are gone. The names
  say enough, and a reader who scans for `Traps` should not have to know which group it is in.
- **The stars come with the whole list.** Six names stand on Home without a button, so a tap cannot remove
  one by mistake. `All` shows the rest and gives each a star. The button also shows with six or fewer,
  because it is the only way to the stars.
- **The categories wait a moment for the parts above them** (at most 150 ms), so that they do not move under
  a finger. A slower device shows them first.
- **No entry file is read for Home.** The names come from the catalog and the lines of the tools from the
  records of the device, so Home does not wait for the content.
