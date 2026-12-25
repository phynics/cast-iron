---
title: "The attack routine takes the record of another tab at once"
date: 2026-12-25
status: current
superseded_by: []
issues: [1131]
prs: []
area: ui
---

# The attack routine takes the record of another tab at once, 2026-12-25

The attack routine saves its characters through `Keeper` in `views/saved_record.rs`, as Spellcasting and
Fractional bonuses do, and has no save logic of its own.

- **Another tab wins at once.** When a write finds the record of another tab, the page takes that record and
  says that the last change is not saved. Before, it kept the refused change on screen until `Retry`, and
  each further change was on screen and nowhere else.
- **A read that fails closes the tool until `Retry`.** Before, the page stayed open and dropped each change.
- **The options of the turn stay** through both, as they are not part of the record.
