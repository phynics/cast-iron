---
title: "The encounter builder reads open rules one way, orders by CR and keeps a party for each encounter"
date: 2026-12-24
status: current
superseded_by: []
issues: [912]
prs: []
area: ui
---

# The encounter builder reads open rules one way, orders by CR and keeps a party for each encounter, 2026-12-24

The owner approved these answers. The calculation is in `crates/web/src/encounter.rs`.

## Rules

| Question | Answer | Printed reason |
|---|---|---|
| A total between two rows of the XP table | The highest CR whose XP the total reaches | Core Rulebook, Table 12-3, in "Designing Encounters" from page 397: this gives the printed result for every CR from 1 up. Rounding up does not. The same section says that the XP must not exceed the budget |
| Each character's share | The total divided by the number of characters, rounded down | Core Rulebook 399, "Exact XP". The printed columns are the "Abstract XP" method for 3, 4 and 6 characters, so five characters would get more than the total |
| Fractional CR | A row of the table like any other. Below CR 1 one step of difficulty is one row | Core Rulebook 398, "Adding NPCs" |
| Below Easy or above Epic | The words `Below easy` and `Beyond epic`, with CR and XP as usual and no warning | GameMastery Guide 41, "High- and Low-CR Encounters" |
| CR 26 to 30 | XP from Table 4-1 | Mythic Adventures 129 |
| Average party level | The average rounded to the nearest whole number, a half up; then +1 for six or more characters, −1 for three or fewer | Core Rulebook 397, Step 1. It does not say how to round a half |
| Above CR 30 | CR 30 | No printed table goes further |

The advice to award no XP for a challenge 10 or more below the average party level (Core Rulebook
399) is about the award after the fight. The builder counts such a creature.

## The page

- **The creatures are ordered by CR, the highest first.** The reader does not move rows.
- **Each encounter keeps its own party.** A new one starts with the last party.
