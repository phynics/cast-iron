---
title: "Printed statistics are stat blocks"
date: 2026-12-22
status: current
superseded_by: []
issues: [447, 594]
prs: []
area: corpus
---

# Printed statistics are stat blocks, 2026-12-22

The owner accepted this on 2026-11-22 (phynics/cast-iron-data#166). The corpus work ran until
phynics/cast-iron-data#595. This entry records the result.

## Decision

- Printed statistics belong in a `::: statblock` in the corpus, for spells, creatures, items, afflictions,
  traps and skills. Before, the dataset that an entry came from decided whether it had one.
- A creature has one lead block without a title. Each printed section (`Defense`, `Offense`,
  `Statistics`, `Ecology`) is a `###` heading with an untitled block below it. The headings feed "On
  this page", so a block does not repeat them as its title.
- Spells and spell-like abilities of a creature are a block of their own, titled with the printed
  label. Its first row is `Caster level`, then `Concentration` where the
  entry states it.
- An entry with several stat sets, such as a rider and a mount, gives each set a `##` heading and its
  own `Challenge rating` row. A template or a trap printed inside a creature is a titled block and
  not a set.
- Several sizes or variants of one item are separate blocks, each below its own heading or prose.
- Prose never sits inside a block.
- The conversion changed the layout only. The order of the rows and labels such as `Spec Att` are
  those of the old text and were not all compared with print.

## Not converted yet

At corpus v0.1.81, every spell and skill has a stat block. These entries do not:

- 47 of 60 traps, 278 of 462 afflictions and all 45 haunts. Their statistics are bold-label
  paragraphs, or they have none. The compiler reads both forms
  ([affliction and trap statistics](2026-12-22-affliction-and-trap-statistics.md)).
- Three NPCs whose spell headers the script could not parse: Celestial Theurge, Death Master and
  Savage Plant Sage.
- The animal companions, which are class options.

phynics/cast-iron-data#601 holds this work.

## What stays prose

The prices of flawed and cracked ioun stones, the affliction lines at the end of some poisons, and a
few single items. `scripts/stat-blocks-review-166.tsv` in the data repository lists them with the
reason.
