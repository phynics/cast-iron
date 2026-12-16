---
title: "Spellcasting worksheet local acceptance"
date: 2026-12-16
kind: record
---

# Spellcasting worksheet local acceptance

Local Linux verification for [#811](https://github.com/phynics/cast-iron/issues/811)
used app commit `8d8115ab392d8510ebdce51a197e3a3356a7eb9d`, shell
`b9962dffb15e2c67`, and corpus v0.1.76, library `v2d7874104b8baf63`. The
generated and served manifests matched. The release build produced 3,169,398 bytes
of WASM against the proposed 3,190,000-byte budget. The library and largest
decoded file measured 40,450,252 and 29,494,150 bytes.

All nine runs of the [spellcasting spec](../../tests/e2e/tests/spellcasting.spec.ts)
passed across Chromium, mobile Chromium and WebKit. The run exercised all three casting
styles, duplicate slots, restrictions, spell review and cancellation, conversion
references, Back and Forward with row focus and scroll restoration, and the fallback
when the row is gone. It also exercised reusable cantrips, an optional spellbook,
transfer preview and recovery, aliases, failed writes with retry, a conflicting tab,
offline reload and a replacement library. The mobile run checked the 320 CSS-pixel
layout and 44-pixel spending control. Chromium captures covered light and dark.

An earlier run passed Chromium and mobile Chromium but reported WebKit CSP violations
from dynamically created native select controls. The worksheet now uses in-flow choice
lists. The rerun passed under the same CSP and console guard.

Row summaries use the installed spell-list gists. These can contain introductory or
truncated text. The spell sheet uses the full typed entry. Physical devices, screen
readers and live play remain unverified. CI and deployment results are separate from
this local run.
