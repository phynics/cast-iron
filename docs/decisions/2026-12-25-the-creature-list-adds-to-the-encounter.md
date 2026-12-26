---
title: "The creature list itself adds to the encounter, and several encounters share one record"
date: 2026-12-25
status: partly-superseded
superseded_by: ["2026-12-26-creature-habitats"]
issues: [912]
prs: []
area: ui
---

# The creature list itself adds to the encounter, and several encounters share one record, 2026-12-25

Completes [the encounter page](2026-12-25-the-encounter-page-asks-for-a-missing-cr.md). Its find field was for
now, and this list takes its place.

- **One list, two addresses.** `#/quick/encounter/creatures` is the creature list with the route flag `adds`. A
  second list would need its own filters, letters, order and text for missing data. The flag changes the title,
  the rows and the last line, and nothing for a reader who only browses.
- **A row adds and its name leads to the page.** In the find field a press on the name added one. In a list the
  name of an entry is a link everywhere else in the app, so plus is the only control that adds.
- **The name field finds words in any order here,** so that `air elemental` finds `Elemental, Air, Large`, as the
  find field did. The list to browse keeps its rule.
- **The goal sets the CR filter once, when the list opens.** It does not follow each press: rows that go away
  under the finger would be worse than a heading that says `1,600 over`.
- **`Done` goes back, not on.** Each choice in the list is a history entry, as in every list. The entries count
  from the encounter on in their history state, and `Done` goes back over all of them. So the encounter has its
  place on the page, and Back from it does not open the list again.
- **The record keeps version 1.** It held a list of encounters from the start, so version 1.4.0 reads it too, and
  one record is all that a backup needs.
- **A mark needs the former ids.** An entry can have moved to another id, which is not a missing creature. The app
  reads the list of former ids only when the catalog does not have a creature, and shows no mark before that.
