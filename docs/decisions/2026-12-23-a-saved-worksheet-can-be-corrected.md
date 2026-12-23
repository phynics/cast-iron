---
title: "A saved spellcasting worksheet can be corrected"
date: 2026-12-23
status: current
superseded_by: []
issues: [966, 969, 970]
prs: []
area: ui
---

# A saved spellcasting worksheet can be corrected, 2026-12-23

Refs [#966](https://github.com/phynics/cast-iron/issues/966), [#969](https://github.com/phynics/cast-iron/issues/969) and [#970](https://github.com/phynics/cast-iron/issues/970). These rules add to [the worksheet decision of 2026-12-16](2026-12-16-spellcasting-worksheet.md). The saved format does not change.

- **Edit class changes the casting style.** A worksheet that started with the wrong style keeps its spells.
  - Prepared to a shared pool: the pool has the size of the old slots, and the number of spent slots stays. A spell in several slots becomes one row. Open slots and their labels go away.
  - A shared pool to Prepared: each spell takes a slot, and open slots fill the rest. The change is refused when more slots are spent than there are spells to mark as spent.
  - The app never changes the style of a saved worksheet by itself, because a player can choose a style that the class text does not state. The change offers Undo.
- **Level and slots follows the class table in both directions.** A lower class level removes the open slots of the levels that the class no longer has. A slot with a spell and a spent slot stay, as before.
- **A cantrip has a class.** On a worksheet with several classes, Add cantrip asks for the class first, and the row's Edit can move the cantrip.
- **One previous worksheet, in both directions.** Reset and import keep one copy, so the copy is not always from an import. Restore previous worksheet exchanges it with the current worksheet. The button names the classes of the copy, and nothing is lost when a reader restores by mistake. A reset of an unreadable record keeps no copy.
- **Record a spell keeps recorded spells in the results.** They carry the mark `In spellbook`, and Record is disabled for them. A search that finds nothing would look like a missing spell.
