---
title: "The weapon kind is a reviewed corpus key, and the library states it on the weapon"
date: 2026-12-24
status: current
superseded_by: []
issues: [1042]
prs: []
area: content
---

# The weapon kind is a reviewed corpus key, and the library states it on the weapon, 2026-12-24

[The compiler reads weapon statistics from the stat blocks](2026-12-22-weapon-and-armor-statistics.md)
and adds no corpus key for them. `weapon_kind` is the exception: print does not state it, so there
is nothing to read (phynics/cast-iron-data#624). The values and the checks are in
[corpus-format.md](../corpus-format.md#weapon-kind).

- **The key is in `[fields]`**, with the other keys of an item. The compiler moves it to
  `weapon.kind`, so the library states it once.
- **`SCHEMA_VERSION` stays 11.** A library without `weapon.kind` reads as before, and the released
  client skips the whole `weapon` key, because it does not turn on `printed-fields`.
- **The corpus format stays 4.** The key is optional. A corpus that uses it needs a
  `cast-iron-corpus` that knows it, because the reader refuses an unknown key.
- **The row readers are in the corpus crate**, not in the compiler. `corpus-check` must know which
  entries state a weapon and of which class, and one reader answers both.
