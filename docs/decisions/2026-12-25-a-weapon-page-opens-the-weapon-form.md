---
title: "The page of a weapon opens the weapon form"
date: 2026-12-25
status: current
superseded_by: []
issues: [1018]
prs: []
area: ui
---

# The page of a weapon opens the weapon form, 2026-12-25

Adds to [the weapon form that starts from the library](2026-12-25-the-weapon-form-starts-from-the-library.md).

- **The address asks for the weapon:** `#/quick/attack-routine?weapon=<entry id>`. The weapon is no part of
  the route, so a version that does not know it opens the tool. A reload fills in the form again. When the
  form closes by a button, the request leaves the address, so that a reload does not open the form twice.
- **The form takes the history entry of the tool,** in place of an entry of its own. One Back returns to the
  page of the weapon, because the reader opened the tool for this form. `Cancel` and `Save` stay in the tool.
- **The input of the weapon form outlives the page of the tool.** Back now leads out of the tool, and input
  must not go with it. The form that was put away opens before the weapon of another page and says why, as
  within the tool. A reload still drops it.
- **A form that the page of a weapon filled in has no input until the reader changes it.** Else a look at one
  weapon would stand in the way of the next.
- **The picker and the action use one test:** a damage and a critical in the values of the entry. The page
  reads these values only for an id that can hold a weapon.
- **The book does not matter for the action,** because the reader is looking at the weapon. The picker lists
  only the books that are on and says `Not in your books` when it finds nothing. The owner chose these words.
