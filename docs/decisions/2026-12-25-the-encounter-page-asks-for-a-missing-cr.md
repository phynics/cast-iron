---
title: "The encounter page asks for a missing CR and saves the CR with each creature"
date: 2026-12-25
status: current
superseded_by: []
issues: [912]
prs: []
area: ui
---

# The encounter page asks for a missing CR and saves the CR with each creature, 2026-12-25

Adds the first page to [the encounter rules](2026-12-24-encounter-rules.md). The owner chose the design in
issue #912.

- **The record** has the key `tool:encounter_builder` and a version. It holds a list of encounters and the one that is open,
  although the first page shows only one, so that several encounters need no other format. `Keeper` keeps its
  rules, as it does for [Fractional bonuses](2026-12-24-fractional-bonuses-saves-its-classes.md).
- **The name, the printed CR and the CR that counts are saved with a creature.** The result needs no read of the
  library, and a creature of a book that is off, or that has gone, still counts. A later correction in the
  library does not change a saved creature.
- **A creature without a CR is a row that asks.** It says `Not counted: choose a CR`, and the result says how many
  are not counted. The tool does not ask while the reader adds creatures, because that would stop them.
- **A CR of the reader's own makes the row another creature.** An ogre with a template is not the printed ogre,
  so the next ogre of the library gets a row of its own.
- **The CR goes along the printed scale,** 1/8 to 30, with minus and plus or from the list of the system. A number
  field has no fractions.
- **The CR of the list comes from the search index.** The catalog has the names only. An entry file is read only
  for a creature that prints several ratings, to name its stat sets.
- **Only the first line of the result stays in view on a phone.** With the budgets it would take a third of a small
  screen.
- **The find field for creatures is for now.** The creature list with its filters takes its place.
