---
title: "The attack routine shows its rolls first, and changes them in sheets"
date: 2026-12-24
status: partly-superseded
superseded_by: ["2026-12-25-the-weapon-form-starts-from-the-library"]
issues: [1016]
prs: []
area: ui
---

# The attack routine shows its rolls first, and changes them in sheets, 2026-12-24

Replaces the page of [2026-12-23 Saved weapons and the result in view](2026-12-23-the-attack-routine-saves-its-weapons-and-keeps-its-result-in-view.md):
its result line and its radio buttons for the use of a weapon. The rules of play in
[2026-12-16 Attack routine](2026-12-16-attack-routine.md) stay, and no result changes.

- **The rolls stand first, then `This turn`, then `Setup`.** At the table the reader looks at the rolls
  and changes the turn. The values and the weapons change between sessions.
- **A roll opens its sum.** On a phone it is a sheet. In a view of 48 × 40 rem and more it stands under
  the rolls, because there is room and a sheet would cover them. The name of a part leads to its rule, so
  there is no list of rules.
- **The turn has only what the character has.** The feats and the ways to attack are a checklist of the
  character. A turn option that the character loses goes off with it, so that nothing hidden counts.
- **An option that cannot be used is one line with its reason** (`Extra attack`, `Does not add to
  haste`), in place of a disabled control. The reader's choice stays, marked `(on)`.
- **An option says what it does to these rolls** (`−2 to hit, +4 damage`), not what the feat says.
- **The AC of Haste is not in its row.** Dodge AC stands once, beside `This turn`.
- **No description on the page.** A row name says what it is. The first visit has one line, because an
  empty page has no rolls to show.
- **The values stand on the page until the reader has entered them.** They leave when a sheet closes,
  never while the reader types.
- **The pinned line repeats the rolls for the eye only.** It starts behind the rolls, is out of the
  accessibility tree and has no Tab stop. The live region says the result.
- **`Clear turn` also takes back the changes to single rolls:** the weapon, its use and what was added to
  that roll alone, in every routine. The owner decided it on 2026-12-24, because a roll that stays changed
  after a cleared turn is a surprise. One `Undo` brings all of it back. `Undo all roll changes` takes back
  the same and leaves the turn.
- **Back puts every form with input away**, and a notice offers it again. `Cancel` and Escape drop it. A
  weapon, a change and a named attack follow the same rule.
- **`Grip` is hidden for bows only.** Two hand crossbows need `Two weapons`.
- **The page stays while the saved characters are read again.** Only the first read has nothing to show.
- **Remove acts at once and can be undone.** Only `Reset everything` asks, because there is no way back.
