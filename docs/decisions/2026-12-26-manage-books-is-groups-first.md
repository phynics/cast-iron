---
title: "Manage books is groups first"
date: 2026-12-26
status: current
superseded_by: []
issues: [1184]
prs: []
area: ui
---

# Manage books is groups first, 2026-12-26

Refs [#1184](https://github.com/phynics/cast-iron/issues/1184), decision M3 of the owner. The page was one
list of 445 rows under folds. It is now the presets, six groups with a switch each, and sharing; the books
of a group have an address of their own, `#/books/manage/<group>`.

- **A group with only some books on is mixed, and its switch then turns all of them on.** The next press
  turns them all off. `Undo` brings back the choice before it, so the reader's own mix is not lost.
- **An entry of the history counts how far it is above Books.** `Done` leaves for Books in one step from
  the groups and from the books of a group, and never stacks a second Books entry.
- **A search has no button for a whole series.** A button beside two matches that turned off six books was
  easy to misread. The series and their buttons are one tap away, in Adventures.
