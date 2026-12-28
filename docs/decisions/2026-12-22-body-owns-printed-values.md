---
title: "The body owns printed values; deities and templates become kinds"
date: 2026-12-22
status: partly-superseded
superseded_by: ["2026-12-28-keep-format-4-consistency-checks"]
issues: [134, 670, 671, 672, 673]
prs: [923]
area: corpus
---

# The body owns printed values; deities and templates become kinds, 2026-12-22

The owner accepted every recommendation of
[the content-model batch note](../research/content-model-batch-design.md) on 2026-12-22. The note holds
the counts and the alternatives.

## Decision

**The body owns every printed value, and the compiler reads the typed value from it.**

- New typed values get no corpus key. The order is afflictions and traps (#670), weapons and armor
  (#671) and item price (#672), then NPC statistics (phynics/cast-iron-data#289).
- The copies that `[fields]` holds today for spells, feats, items and creatures go later, one kind at
  a time, in corpus format 5. `[fields]` then keeps only facts that the body does not state.
- The reader never guesses. It refuses a value that it cannot parse and reports it.

**Deities and templates become kinds,** together, in one schema increase. The other five families
(universal monster rules, creature families, subtypes, types, spell definitions) stay rules. The
increase comes after the next small release, which must stay on schema 9.

**Not planned:** structured creature `hp` and lighter table syntax, both from #134.

**Out of #671:** siege engines and vehicles.

## What it changes in the decision of 2026-11-24

[Corpus model proposals approved](2026-11-24-corpus-model-proposals-approved.md) is partly superseded:

| Proposal | Change |
|---|---|
| 1 | None |
| 2 (NPC statistics) | The goal stays. The compiler reads the values; no script fills `[fields]` |
| 3, 4, 5 (#670, #671, #672) | The work stays. The new corpus keys do not |
| 6 (#673) | It has a shape: two kinds, five families left as rules |
| 7 (#134) | It has an ownership rule: the body. Structured `hp` is not planned |

## Why

- The printed rows are already in the bodies. A new key would add a second copy of each value while
  #134 asks to remove second copies.
- Two equal copies do not prove a value right. An import error can sit in both and pass the drift
  check, as Major Image did (phynics/cast-iron-data#282).
- Readers browse deities and templates as lists, and no list exists. They reach the other families by
  link, and rules have link previews.

## Consequences

- With one copy, a typing error no longer shows as a disagreement. The strict reader and the closed
  value lists must catch it.
- Before a kind loses its `[fields]` copies, compile it with derived values and compare every entry
  with the library of that day.
- #922 adds corpus keys for #670 and needs rework to read the printed rows.
