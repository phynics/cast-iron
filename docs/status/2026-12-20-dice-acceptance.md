---
title: "Standalone Dice acceptance"
date: 2026-12-20
kind: record
---

# Standalone Dice acceptance

Local verification used application commit `9b4caf31` on integrated main
`cb70355c` with corpus `v0.1.77` and schema 9. The generated and packaged
library manifests match. The Dice build produced shell `7a3f42d32f8ee19d`.
[#883](https://github.com/phynics/cast-iron/issues/883)
[#889](https://github.com/phynics/cast-iron/issues/889)

| Release build at `/cast-iron/` | WASM bytes | Change from base |
|---|---:|---:|
| Main `6c5312ad` | 3,710,957 | |
| First Dice build on `6c5312ad` | 3,748,836 | +37,879 |
| Dice with delegated events and direct pool updates on `6c5312ad` | 3,735,119 | +24,162 |
| Main `cb70355c` with both worksheet merges | 3,722,351 | |
| Final Dice build on `cb70355c` | 3,746,298 | +23,947 |

The final build shares one listener across the dice controls, updates the
pool buttons in place, and builds the result from typed DOM and SVG elements.
The clean integrated main build leaves 7,649 bytes under the previous
3,730,000-byte cap. The separate budget commit raises the cap by 16,298 bytes
to the measured Dice build. `cargo xtask size-budget` passes at that limit.

`cargo xtask check` passed with 1,796 workspace tests passed and one ignored,
including native tests for pool ordering, fixed rolls, and rejection sampling.
The Dice spec passed both tests on each of `chromium` and `mobile-chromium`.
It verified an offline mixed pool and reroll, touch and keyboard quick rolls,
removal and clearing, the cap, 44 px targets, reduced motion, and a fresh pool
after reloading. The tested rolls and route navigation made zero requests.
[Dice spec](../../tests/e2e/tests/dice.spec.ts)

Visual inspection covered the offline mixed roll in both themes at 390 × 844
and 1280 × 900. The pool, seven die buttons, and Roll fit without horizontal
overflow. The face values, outlines, count badges, and focusable controls
were visible at both widths.

The first attached baseline build and local check received SIGTERM (143).
Detached runs completed on the final integrated base.
