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

- Printed statistics are a `::: statblock` in the corpus, for spells, creatures, items, afflictions,
  traps and skills. Before, the dataset that an entry came from decided whether it had one.
- A creature has one lead block without a title. Each printed section (`Defense`, `Offense`,
  `Statistics`, `Ecology`) is a `###` heading with an untitled block below it. The headings feed "On
  this page", so a block does not repeat them as its title.
- Spells and spell-like abilities of a creature are a block of their own, titled with the printed
  label. Its first rows are `Caster level` and `Concentration`.
- An entry with several stat sets, such as a rider and a mount, gives each set a `##` heading and its
  own `Challenge rating` row. A template or a trap printed inside a creature is a titled block and
  not a set.
- Several sizes or variants of one item are titled blocks, each below its own prose.
- Prose never sits inside a block.
- The conversion changed the layout only. The order of the rows and labels such as `Spec Att` are
  those of the old text and were not all compared with print.

## What stays prose

The prices of flawed and cracked ioun stones, the affliction lines at the end of some poisons, and a
few single items. `scripts/stat-blocks-review-166.tsv` in the data repository lists them with the
reason.
