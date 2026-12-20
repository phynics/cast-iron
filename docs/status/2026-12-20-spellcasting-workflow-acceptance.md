---
title: "Spellcasting workflow acceptance"
date: 2026-12-20
kind: record
---

# Spellcasting workflow acceptance

Local checks for [#873](https://github.com/phynics/cast-iron/issues/873) and
item 5 of [#889](https://github.com/phynics/cast-iron/issues/889) use the
multiclass worksheet on `6683267c` with corpus `v0.1.77` and schema 9.
The clean base built to 3,724,076 bytes of WASM against the 3,730,000-byte cap.
The initial workflow build used 3,764,025 bytes. Sharing the keyed renderer for
worksheet controls and sharing the filter input reduced the build by 21,817
bytes. The final WASM is 3,742,208 bytes, 18,132 above the clean base. The PR
proposes raising the cap by 12,208 bytes to the exact measurement for the
keyboard choice panel, class-aware Spellbook and picker metadata, and focus and
copy handling. The library uses the same compiled manifest.

`cargo xtask check`, `cargo xtask build-site --public-url /cast-iron/`, and
`cargo xtask size-budget` passed locally. The built shell was
`45f9d141f09714be` with library `v6d02df06fb9c3a90`. The library measured
40,454,934 bytes and its largest decoded file measured 29,497,059 bytes.

The [spellcasting spec](../../tests/e2e/tests/spellcasting.spec.ts) exercises
a prepared Wizard and a spontaneous Summoner offline. Haste sorts at 2nd level
across the worksheet's lists and at 3rd level when filtered to Wizard. A shared
expenditure leaves the Wizard preparation ready. The spec also exercises the
512-spell cap, clipboard copy, class-menu keyboard navigation and forced colors,
and focus after closing a dialog, undoing a preparation, and returning from a
spell on browser Back.
