---
title: "Spellcasting worksheet review checks"
date: 2026-12-16
kind: record
---

# Spellcasting worksheet review checks

Local Linux verification for [PR #857](https://github.com/phynics/cast-iron/pull/857)
used shell `9a403c17f2dfc947` and library `v2d7874104b8baf63`. The generated
and served manifests matched. The release WASM measured 3,174,692 bytes of the
3,190,000-byte budget. The library and largest decoded file measured 40,450,252
and 29,494,150 bytes.

All 15 runs of the [spellcasting spec](../../tests/e2e/tests/spellcasting.spec.ts)
passed across Chromium, mobile Chromium and WebKit. The two-tab test covered a
validation error, an Undo rejected by a concurrent change, Retry, and reload.
Another test held the first import transaction open, checked that setup and
import stayed disabled, and verified that setup from a stale tab left the
imported data intact.

The reader test used a 100-character slot label, a 100-character conversion
source and 500-character conditions at 320 × 330 CSS pixels and 200% root text
size. It scrolled to Duration and the canonical link, checked that Close stayed
in view, and preserved a newer focus choice on return. The first probe found
that the title could push Close out of view. The passing build lets the title
shrink and wrap in its header. The test opened the sheet by keyboard at that
viewport after the sticky app header intercepted Playwright’s pointer click.

This record covers local verification. Independent review and full branch CI
remain separate.
