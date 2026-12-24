---
title: "Statistics as printed, closed by a strip of play values"
date: 2026-12-24
status: current
superseded_by: []
issues: [911, 1013]
prs: [1021]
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
- **A dash is no play value.** A value that is only a dash stands as a line, so the strip has no empty cell.
  A creature keeps its fixed places: the books print the six scores with a dash for a missing one, and a
  save or an armor class would be missed if it moved.
- **The first section has no hairline.** The lower accent rule stands right above it.
- **The client arranges, the corpus words.** The client groups, orders and moves typed rows. It does not
  shorten or reword a value. Three changes of form are allowed, because the books print them so: the case of
  a first letter, the unit `ft.` after a creature's bare distance, and one form for a label that the corpus
  writes in two ways. Other label spellings (`Regen`, `Fh`, `Br Weap`) and rows that hold two values are
  work for the corpus.
- **Labels decide the layout, not the kind of entry.** A block with a save and an onset is an affliction
  wherever it stands, as the poison of an animal companion does. A row that no rule knows is a line.
- **A check over the library, not a sample.** `cargo xtask stat-blocks` runs in `cargo xtask content`. For
  each part of a page (between two headings of level 1 or 2, so for each stat set) it proves that every
  word, link and raised mark of a row is drawn as often as the corpus has it, in a pair that belongs to a
  row of the same label; that the label drawn is that label or its listed short form; and that no heading
  stays over nothing or goes without its text. It does not prove the order of rows or words, punctuation,
  brackets or case, nor that two rows with one label in one part keep their own values, nor whether a value
  belongs in the strip. It ends at the layout: the renderer, the `changed` tags and a body that the client
  changes before it draws it are outside it.
- **A heading goes when the strip took all its rows.** Its address stays, so a saved link still works.
- **Two forms of paragraph move into the block:** the class and type lines above an NPC's statistics, and
  the bold-label lines (`Save:`, `Onset:`) below the price of a poison. They are statistics that the corpus
  still keeps as text.
- **Spell levels keep their form** (`3: Arcanist, Wizard`, `Cantrips: Bard`), one line for each level, as on
  the spell lists.
