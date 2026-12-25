---
title: "Rule lists and mythic lines are corpus keys, with no schema bump"
date: 2026-12-25
status: current
superseded_by: []
issues: [1168]
prs: []
area: content
---

# Rule lists and mythic lines are corpus keys, with no schema bump, 2026-12-25

The corpus gets `kind = "list_row"` in `[fields]`, with `list` and an optional `summary`
(phynics/cast-iron-data#678). The keys and checks are in
[corpus-format.md](../corpus-format.md#rule-lists-and-mythic-lines). Follows
[the race facts](2026-12-25-race-facts-and-summary-lines-need-no-schema-bump.md).

- **One shape for all lists.** A new list needs one more value of the closed set.
- **A mythic version is a row too** (`list = "mythic_spell"`), not a `summary` on `kind = "none"`:
  one reader, one writer and one check serve all three, and a version without a line is still listed.
- **`SCHEMA_VERSION` does not rise.** The compiler leaves `none` in the library entry. What the
  library gains is optional: `rule-lists.json` and the key `mythic` of `lists.json`, which an
  installed app ignores. The installer takes every file of the manifest and does not know their
  names. With no row in the corpus, neither is written, so the library does not change.
- **The mythic key is in `lists.json`**, by the position of the spell in its table, because the
  spell lists show the mark.
- **Family pages** (`family_page` of a creature, phynics/cast-iron-data#683) work the same way:
  the library entry does not hold the key, and the ids go to `family_pages` of `rule-lists.json`.
- **The rules without Ex, Su or Sp are a short named list** in the check. No printed text says that
  a rule has none.
