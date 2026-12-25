---
title: "Race facts and spell summary lines are corpus keys, with no schema bump"
date: 2026-12-25
status: current
superseded_by: []
issues: [1128]
prs: []
area: content
---

# Race facts and spell summary lines are corpus keys, with no schema bump, 2026-12-25

The corpus gets `kind = "race"` in `[fields]`, `alternate_for`, `requires` and `gives` on
alternate racial traits, and `summary` on spells (phynics/cast-iron-data#663, #669). The keys and
checks are in [corpus-format.md](../corpus-format.md#race-facts). Follows
[the weapon kind](2026-12-24-weapon-kind-is-a-corpus-key.md).

- **`SCHEMA_VERSION` stays 11.** An installed app refuses an entry whose `fields` has a `kind`
  that it does not know, so no new kind reaches the library: the compiler takes the race facts
  and the summary out of the entries. What the library gains is optional and additive:
  `race-facts.json`, as `favored-class-options.json` is, and the key `functions_like` of
  `lists.json`, which an older app ignores. The summary line takes the place of the first
  sentence in a field that the installed app already reads.
- **The corpus format stays 4.** Every key is optional. A corpus that uses one needs a
  `cast-iron-corpus` that knows it, because the reader refuses an unknown key.
- **The client pays nothing until a page uses the data.** The corpus-only fields and the variant
  `TypedFields::Race` are behind the `printed-fields` feature, which the client leaves off. The
  types of `race-facts.json` are not behind it; unused, they compile to nothing.
- **A written line has no mark on its row.** A mark on about 1,200 rows would say nothing about
  the spell. The corpus marks the line, and the compiler counts the printed and written ones.
- **The printed sentences are compared by a narrow rule.** It reads the sentence shapes of the
  race pages and reads nothing of another shape, so that a new wording gives a listed value and
  not a false error.
