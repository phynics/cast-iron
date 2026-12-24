---
title: "The attack routine saves characters"
date: 2026-12-24
status: current
superseded_by: []
issues: [1016]
prs: []
area: ui
---

# The attack routine saves characters, 2026-12-24

Replaces the points "Only the weapon profiles" and "There is no undo" of
[2026-12-23](2026-12-23-the-attack-routine-saves-its-weapons-and-keeps-its-result-in-view.md). The
owner chose the design in issue #1016.

## What is saved

- **A character** has its values, its feats and ways to attack, its weapons, the weapon in each hand and
  the grip. The options of the turn, named attacks and changes to rolls last until a reload.
- **One hand for all routines.** The weapon in hand and the grip belong to the character, so a change of
  routine keeps them. Changes to single rolls still belong to one routine. Spell Combat needs a free
  hand, so it has a grip of its own that is not saved.
- **The storage key stays, the version is 2.** The weapons of version 1.0 become those of the first
  character, and the first of them is in hand, as it was after each reload. The old text is replaced
  with the first change that the reader makes. Version 1.0 does not read the new record. It says so and
  does not overwrite it.
- **Another tab.** A tab that comes back into view reads the record again, because values now change far
  more often than weapons did.

## Rules

- **Haste and an extra attack.** Haste gives +1 on every attack roll, +1 dodge AC and one attack in a
  full attack. Effects that give an attack in the same way do not add up, so there is at most one.
- **Natural attacks** are a property of a weapon profile: primary or secondary, how many attacks, and
  how many are left while a hand holds a weapon. With a weapon all of them are secondary. The tool does
  not guess which limb holds the weapon.
- **A monk** has the base attack of the class outside a flurry: three quarters of the level for the
  original monk, the full level for the unchained one. Before, only the single attack beside a flurry
  had it.

## Undo

One step, for an action that clears or removes. It keeps the characters before and after the action, and
goes as soon as anything differs from the state after it, so it never takes back a later change.
