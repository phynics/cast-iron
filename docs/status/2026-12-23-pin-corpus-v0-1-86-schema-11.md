---
title: "Corpus pinned to v0.1.86, schema 11"
date: 2026-12-23
kind: pin
---

# Corpus pinned to v0.1.86, schema 11, 2026-12-23

The annotated data tag resolves to `192078bf98b529370ef1a53b78c16be7fed02721`.
The archive tree has SHA-256
`168ff2e7b61cc674a8cad4aa18c9dff5d447635e8d9bf0d7bff9f4a87fbabbdf`.
The [data corpus CI run](https://github.com/phynics/cast-iron-data/actions/runs/51377010503)
passed for that commit. `SCHEMA_VERSION` goes from 10 to 11, because 13 entries have no
book ([decision](../decisions/2026-12-23-topic-pages-have-no-book.md)).

- 186 options from a higher class level move into nine groups of their own, each with
  the level that opens it (phynics/cast-iron-data#618).
- 13 rules pages that only list topics of several books have no book and carry the tag
  `topic-index` (phynics/cast-iron-data#619).
- 311 archetypes store the trades that print describes without a trade sentence, and
  their changes of class skills, skill ranks, alignment, saving throws and base attack
  bonus (phynics/cast-iron-data#620). Trades without a feature fall from 412 to 214.

No id changed.

## Local verification

The guarded compile produced content version `v3b4719f8410d25cd` with 31,807
entries in 445 publications and 445 books. It resolved 151,251 links with zero
broken links. All 31,807 entries round-tripped byte for byte through the
schema 11 reader. In the ranking golden, one result moved, and one
book section has a new position number, because the entry before it left the book tree.
`corpus-check` reports no archetype section without a trade.

`cargo xtask check` passed. The site build passed the size budget (40,763,385 of
42,480,000 stored library bytes; 29,387,614 of 30,970,000 largest decoded bytes;
4,168,817 of 4,172,000 WASM bytes).

## Upgrade check

A local origin served a build of the
[published release](2026-12-23-release-ba28eb6c-corpus-v0-1-85.md) (schema 10) and then
this build (schema 11), to one Chromium and one WebKit profile at 390 × 844.

- The old app offered only the app update, and the old library stayed active.
- The new app read the old library, in Chromium also offline.
- An interrupted library update left the old library active. The update then
  resumed and activated `v3b4719f8410d25cd`.
- Stars on Sarenrae, Fireball, Accursed and the topic page Specific Rulesets, and the
  Continue reading point, were kept. Verify library matched all 276 files, and the old
  cache was removed.
- No third-party request was recorded. WebKit logged the stylesheet message that the
  test tool causes; there was no other console error.
