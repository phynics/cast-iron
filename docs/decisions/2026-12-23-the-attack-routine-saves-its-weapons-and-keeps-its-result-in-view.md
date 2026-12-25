---
title: "The attack routine saves its weapons and keeps its result in view"
date: 2026-12-23
status: partly-superseded
superseded_by: ["2026-12-24-the-attack-routine-saves-characters", "2026-12-24-the-attack-routine-shows-its-rolls-first", "2026-12-25-the-attack-routine-takes-the-record-of-another-tab"]
issues: [920]
prs: []
area: ui
---

# The attack routine saves its weapons and keeps its result in view, 2026-12-23

Replaces one point of [2026-12-16 Attack routine](2026-12-16-attack-routine.md): a reload no longer
empties the worksheet of its weapons. The rules of play in that entry stay.

## Saved weapons

- **Only the weapon profiles.** They are the long part to type and they last between sessions. Base
  values, assignments and turn options still clear on a reload, and the page says so. After a reload
  the first weapon is the primary weapon, by the rule for the first weapon that a reader adds.
- **The way of the Spellcasting worksheet.** One record beside the library in the user data, so a
  content update does not touch it. Both tools read, write and recover through
  `views/saved_record.rs`.
- **Two tabs.** A write goes through only while the stored text is the one that this tab last saw.
  Else nothing is written, the page says that another tab changed the weapons, and the weapons are
  locked until `Retry` loads the other tab's. The refused change is lost, and the message says so.
- **A record that cannot be read is not overwritten.** The page shows the stored text and offers to
  delete it, after a question.
- **A version, and no unknown fields.** A field that is missing reads as its default, so a later app
  reads an older record. An older app refuses a record with a field it does not know, because it would
  drop that field with its next write.
- **`Reset worksheet` is the clear action.** It asks first and now says that it deletes the saved
  weapons. There is no undo, as before.

## Result in view

- **At the top, not above the bottom bar.** The line sticks under the masthead. The bottom of a phone
  holds the navigation and the keyboard. In a low window the masthead scrolls away, as on
  Spellcasting, and the line takes its place.
- **It belongs to the setup column.** It leaves where the rolls begin, so the page never shows a
  result twice. From 64 rem the rolls stand beside the options, and stay in view beside a longer
  setup column; the line is not drawn.
- **All attack bonuses, one damage.** A penalty or an extra roll changes the bonuses, so all are
  shown. The damage is that of the first roll, and names it (`(roll 1)`) when another roll differs.
- **One announcement.** A change is announced when the result has stood still for 0.9 s, so a typed
  number is announced once.

## Melee or Thrown

Radio buttons in a named group, as the rates of Fractional bonuses, in place of a button that went to
the next use. `Thrown · Improvised −4` says the penalty before the choice. A roll with one possible
use shows it as text.
