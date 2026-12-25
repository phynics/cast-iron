---
title: "Fractional bonuses saves its classes and hides how they advance"
date: 2026-12-24
status: current
superseded_by: []
issues: [1016]
prs: []
area: ui
---

# Fractional bonuses saves its classes and hides how they advance, 2026-12-24

The owner chose the design in issue #1016 from five drawn options: the four totals on top with one row for
each class, how a class advances behind its name, and saved entries.

- **The rejected options.** A table that adds up in place needs a second step for a level. A row for each
  character level needs an order of the levels that the tool does not ask for. The four choices in every
  class, as before, fill three screens with three classes, and most readers never change them.
- **The record** has the key `fractional_bonuses` and a version. It follows the rules of the
  [saved characters](2026-12-24-the-attack-routine-saves-characters.md): a write goes through only while no
  other tab has changed the record, and a record that cannot be read stays until the reader deletes it.
  `Keeper` in `views/saved_record.rs` holds these rules for any tool. It knows only texts, so the binary has
  one copy. The attack routine and the Spellcasting worksheet still have their own.
- **Another tab wins at once.** When a write finds the record of another tab, the page takes that record and
  says that the last change is not saved. It does not wait for `Retry`, as the attack routine does: until then
  each further change would be on screen and nowhere else. A later read that fails keeps the classes and the
  next write, which compares the stored text anyway.
- **What the class table said is saved with the class.** The totals so need no read of the library, and a
  class of a book that the reader has turned off still counts. A later correction in the library does not
  change a saved class. To take it, the reader removes the class and adds it again.
- **A class is changed by removing it and adding another.** `Change class` kept a label and a level that
  belonged to the class before.
- **Levels are 1 to 99.** The number field corrects what is out of range, as in the other tools, so there is
  no message for a wrong number.
- **`Undo` ends with the next change,** as in the attack routine. A class table that arrives meanwhile is no
  change of the reader's: the step back takes it too.
