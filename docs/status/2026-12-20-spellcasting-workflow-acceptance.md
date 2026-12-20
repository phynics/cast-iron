---
title: "Spellcasting workflow acceptance"
date: 2026-12-20
kind: record
---

# Spellcasting workflow acceptance

Local checks for [#873](https://github.com/phynics/cast-iron/issues/873) and
item 5 of [#889](https://github.com/phynics/cast-iron/issues/889) use corpus
`v0.1.77` and schema 9. The compiled and packaged library manifests match.
The library measured 40,454,934 bytes and its largest decoded file measured
29,497,059 bytes.

Before integrating [#894](https://github.com/phynics/cast-iron/pull/894) and
[#895](https://github.com/phynics/cast-iron/pull/895), the clean base
`6683267c` built to 3,724,076 bytes of WASM. The first workflow build used
3,764,025 bytes. Sharing the keyed list renderer and the filter input saved
21,817 bytes, bringing it to 3,742,208 bytes. The Spellcasting spec passed all
30 cases at that point on the `chromium` and `mobile-chromium` projects.

The verified #894 build at `edd0f7e9` measured 3,710,957 bytes. Its Git tree
matches the integrated base `6c5312ad`. The rebased workflow measured
3,723,341 bytes, 12,384 above that base and 6,659 below the existing cap.
The integrated shell is `d09698c235708694` with library `v6d02df06fb9c3a90`.
The project-path site build and `cargo xtask size-budget` passed locally.
`cargo xtask check` passed on retry after the first integrated run received
SIGTERM (143) during its final debug WASM build.

The [spellcasting spec](../../tests/e2e/tests/spellcasting.spec.ts) exercises
a prepared Wizard and a spontaneous Summoner offline. Haste sorts at 2nd level
across the worksheet's lists and at 3rd level when filtered to Wizard. A shared
expenditure leaves the Wizard preparation ready. The spec also exercises the
512-spell cap, clipboard copy, class-menu keyboard navigation and forced colors,
and focus after closing a dialog, undoing a preparation, and returning from a
spell on browser Back.

The integrated spec passed all 30 runs, 15 each in `chromium` and
`mobile-chromium`. Visual inspection covered both themes at 390 × 844 and
1280 × 900. The layout test also checked focus clearance and text wrapping
at 320 × 700 with 200% root text size in both themes.

The preliminary browser run timed out locating Haste metadata through a
doubly scoped locator, and the focused retry timed out locating the Summoner
pool action until the fixture selected Spontaneous casting explicitly. The
corrected focused test and the integrated runs passed.
