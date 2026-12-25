---
title: "Spellcasting shows the slots left and a row for each spell"
date: 2026-12-25
status: current
superseded_by: []
issues: [1016]
prs: []
area: ui
---

# Spellcasting shows the slots left and a row for each spell, 2026-12-25

The owner chose the design in issue #1016. These rules replace the
[first worksheet](2026-12-16-spellcasting-worksheet.md) and its rules for
[buttons that wait](2026-12-23-worksheet-buttons-wait-without-losing-the-focus.md). The rules for a
[saved worksheet that is corrected](2026-12-23-a-saved-worksheet-can-be-corrected.md) stay, but for the
names of its buttons.

- **One page, no modes.** The slots left stand on top, and every level is below them. `Prepare` and
  `In play` are gone: an open slot says `Prepare`, a prepared one `Cast`, and a spent one `Restore`, at the
  same place in the same row. A press changes no list and moves nothing.
- **A caster with shared slots casts from the spell.** When the level of the spell has no slot left, `Cast`
  names the next higher level that has one. A press then takes that slot. For a slot of another level the
  rules of the spell have a choice.
- **A spell that takes the place of another is a row of its level.** The rows are the cure, inflict or
  summon spell of a class ability, the spells of Preferred Spell, and any other spell that the reader adds
  with its rule. `Cast` asks which spell is given up. The app does not decide whether a rule allows it.
- **A change is on screen at once** and is saved after it, by the shared `Keeper`. No button waits. A change
  that could not be saved stays on screen with `Retry`. When another tab has changed the worksheet, the
  page takes that one at once and says that the last change is lost. A later read that fails closes the tool
  until `Retry`.
- **`Use one` spends a shared slot without a spell.** The counters of the first worksheet asked for no
  spells, so a sorcerer can have none in the record.
- **Undo in place of a question,** with one exception. The device keeps one previous worksheet. An import or a
  removal that would delete an older one asks first.

## The record, version 3

The key stays `spellcasting_worksheet`. Three things are new:

1. A class has `spontaneous` (cure, inflict, summon or nothing) and `cantrips`. Cantrips were one switch
   for all classes, so a wizard's cantrips came with a paladin.
2. A conversion has `class_id` and `open`: the class that casts it, and whether it takes an open slot too.
   Preferred Spell takes one. A cure does not, because an open slot holds no spell to give up.
3. An open slot can be spent. Before, only a slot with a spell could.

A worksheet of version 1 or 2 is brought to this form when it is read. The record on the device changes
with the next change to the worksheet, and a read alone writes nothing. A starting list (`Cleric cure`,
`Cleric inflict`, `Druid summon`) that the reader did not change becomes the ability of its class. Every
other conversion stays. With two classes that prepare spells, an old conversion does not say which one it
is for, so it stands in both. The test reads a record that the code of version 1.1.0 wrote.

A domain slot is locked against being given up when it gets its kind, as before. The record holds the lock
apart from the kind, and a domain slot without the lock is one that the reader opened: no released version
writes it by itself. The sheet of the level says `Can be given up` beside such a slot.

The older app refuses version 3 with its message for a newer version and writes nothing over it. A tab of
the older app that still has the old worksheet on screen cannot save: its write needs the text that it
read.
