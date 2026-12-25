---
title: "The spell table of a class is its own control"
date: 2026-12-25
status: current
superseded_by: []
issues: [1159]
prs: []
area: ui
---

# The spell table of a class is its own control, 2026-12-25

The spells per day of a class were folded under its class table, and the spells known stood open under a
heading of their own. A reader looks both up by the same class level. The owner chose one of nine drawings.

- **One part, `Spell Table`, for every class with spell columns.** The name is the same for each class. The
  strip says `Per day`, and `Known` or `Prepared`.
- **The table is the control.** A row sets the level, and a name in the strip changes the table. A stepper, a
  level menu or a second list of levels would repeat what the table already shows.
- **A row is 32 px high**, which is less than the usual 44 px. Twenty rows stay short enough to scroll, and a
  wrong tap costs one more tap.
- **The level is not kept.** The page starts at the 1st level on each visit. Nothing goes into the storage or
  the backup file, and the level saved in Spellcasting does not fill it.
- **From 64rem both tables show**, side by side, with one marked line across them. The strip has no use there.
- **A prestige class keeps its printed table**, open and without a control. It has the same heading, because
  many of these classes print a feature with the name `Spells per Day`, and the index would name two places
  alike.
- **The data does not change.** The client takes the columns and the second table from the typed tables. A
  native test reads every class of the library. A table that holds more than plain text, or whose levels do
  not match, stays in the text as printed.
- **The old address of the second table works.** `?a=sec-spells-known` opens the part with that table shown.

A rule that reprints a class is no class page and keeps the fold of 2026-11-15.
