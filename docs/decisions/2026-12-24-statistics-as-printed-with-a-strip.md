---
title: "Statistics as printed, closed by a strip of play values"
date: 2026-12-24
status: current
superseded_by: []
issues: [911, 1013]
prs: []
area: ui
---

# Statistics as printed, closed by a strip of play values, 2026-12-24

The owner chose this design from drawings of real entries. It replaces the ledger (one ruled row for each
value) of every stat block and of the class summary card.

- **The left accent bar goes.** DESIGN.md called it a part of the identity. Two accent rules, above and
  below the block, take over that role. No box and no tint remain. This changes the look that
  [the class summary card](2026-11-17-class-pages-summary-card-and-folded-references.md) describes; the rest
  of that decision stands.
- **Lines as in the books, then a strip.** The values used in play stand in the strip, last in the block, so
  they are in one place on every page and close to the rules text. The rest are run-in lines.
- **The client arranges, the corpus words.** The client groups, orders and moves typed rows. It does not
  shorten or reword a value. Three changes of form are allowed, because the books print them so: the case of
  a first letter, the unit `ft.` after a creature's bare distance, and one form for a label that the corpus
  writes in two ways. Other label spellings (`Regen`, `Fh`, `Br Weap`) and rows that hold two values are
  work for the corpus.
- **Labels decide the layout, not the kind of entry.** A block with a save and an onset is an affliction
  wherever it stands, as the poison of an animal companion does. A row that no rule knows is a line.
- **A check over the library, not a sample.** `cargo xtask stat-blocks` compares every word, link and raised
  mark of the source rows with the layout. It runs in `cargo xtask content`.
- **Two forms of paragraph move into the block:** the class and type lines above an NPC's statistics, and
  the bold-label lines (`Save:`, `Onset:`) below the price of a poison. They are statistics that the corpus
  still keeps as text.
- **Spell levels keep their form** (`3: Arcanist, Wizard`, `Cantrips: Bard`), one line for each level, as on
  the spell lists.
