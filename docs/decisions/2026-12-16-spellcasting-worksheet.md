---
title: "Spellcasting worksheet records player decisions"
date: 2026-12-16
status: superseded
superseded_by: ["2026-12-25-spellcasting-shows-the-slots-left"]
issues: [811]
prs: []
area: ui
---

# Spellcasting worksheet records player decisions

Table keeps Quick reference as its default page and links to Spellcasting. Players choose their own spell levels, counts, repertoire and conversion conditions. A conversion is a rules reference. Players use the same Expend control whether they cast the preparation or convert the slot.

The worksheet stores permanent spell IDs and individual row keys in a versioned user record outside the library cache. It resolves aliases when reading and permits unavailable spells in transfers so they can survive a library change and be repaired later. Import commits the replacement and one recovery copy in the same transaction. A tab checks that its snapshot is still current before committing a change.

Each dialog step replaces the previous step’s view. The picker retains its query, list, scroll position and highlighted spell when a reader returns from review. Worksheet rows stay keyed during spending and edits so their actions and focus targets keep their identity.
