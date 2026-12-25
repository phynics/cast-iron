---
title: "The weapon form starts from the library"
date: 2026-12-25
status: current
superseded_by: []
issues: [1016]
prs: []
area: ui
---

# The weapon form starts from the library, 2026-12-25

Adds the weapon form to [the attack routine that shows its rolls first](2026-12-24-the-attack-routine-shows-its-rolls-first.md),
and replaces one point there: "`Cancel` and Escape drop it." The owner chose the design in issue #1016.

## Where a weapon comes from

- **`From the library` and `My own` stand side by side** in a new form. A search that finds nothing offers
  its text as the name of an own weapon or of a natural attack.
- **A pick fills in the form and saves nothing.** The name, the damage for the size of the character, the
  critical and the kind come from the library, and the reader can change each of them. The saved weapon
  has no link to its entry, so a later library never changes it.
- **The form asks for a kind that nobody stated.** An own weapon, and an entry without a printed kind, show
  `Choose`, and `Save` waits for the answer. A wrong guess would give a wrong share of Strength without a
  sign. An edited weapon keeps the kind that it was saved with.
- **A new weapon has the critical ×2.** Most weapons without a printed critical have this one.
- **Small and Medium only.** The library prints these two sizes. A character that is not Medium has a choice
  of the two in the form, and the form converts nothing.
- **The second end of a double weapon is a weapon of its own,** light and without an enhancement, because
  each end is enhanced on its own. The form saves it with the first one until the reader turns it off. The
  form never changes the grip.
- **The record is that of 1.2.0.** The form writes no new field, so 1.2.0 reads what 1.3.0 saves.

## Reading the weapons

- **Only when the list opens, from the item files that can hold a weapon.** The prefix of an entry id names
  these files, so the client reads 3 MB of 24 MB and needs no new file in the library.
  `cargo xtask content` fails when a weapon with damage and critical stands under another prefix.
- **A small reader of its own.** It takes the damage, the critical, the kind and the class of an entry. The
  `printed-fields` feature of the schema stays off in the client, because it adds every printed statistic.
- **Entries that fill in the same are one row.** Several books print one weapon again.

## Undo in place of a question

`Cancel` and Escape close a form at once, and a notice says `Longsword discarded.` with `Undo`, which opens
the form with its input again. A pick that replaces typed input has the same notice. The notice goes with the
next change of the character or the next form. Back still puts a form away and offers `Continue`.
