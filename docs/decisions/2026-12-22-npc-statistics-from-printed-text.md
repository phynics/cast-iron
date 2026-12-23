---
title: "The compiler reads the statistics of creatures without a typed hp"
date: 2026-12-22
status: current
superseded_by: []
issues: [910, 926]
prs: [951]
area: content
---

# The compiler reads the statistics of creatures without a typed hp, 2026-12-22

As [the body owns printed values](2026-12-22-body-owns-printed-values.md), #926 fills no corpus
key. The forms are in [corpus-format.md](../corpus-format.md#creature-statistics). The keys are the
present creature fields, so `SCHEMA_VERSION` stays 9, `INDEX_FORMAT_VERSION` stays and an older app
reads the library.

- **The scope is a creature without a typed `hp`,** and in it only an empty field. A monster with a
  typed `hp` and no `ranged` row keeps none, so typed entries cannot change. The issue counts its
  creatures the same way.
- **Filter values come from the typed creatures.** A type or subtype that none of them uses is
  refused, so a badly read line cannot add a value to a menu. The list is taken from the corpus at
  each compile and not written in the code.
- **A line with an unknown type gives nothing,** also not its size or alignment: it was not read. A
  line with a known type and an unknown subtype keeps the rest and drops all its subtypes, because a
  partial list would mislead.
- **Armor class keeps the three numbers,** the form of the typed creatures. A remark outside the
  breakdown (`+4 dodge vs. giants`, `never flat-footed`) has no place there, so the row is refused.
  Rejected: the printed text as a second form, because a later sort would have two to read.
- **A dragon's `Race` row is a type line without a size.** The age tables of the base dragons print
  their type only there.
