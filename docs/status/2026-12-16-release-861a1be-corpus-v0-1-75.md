---
title: "Release `861a1be` (corpus v0.1.75)"
date: 2026-12-16
kind: release
---

# Release `861a1be` (corpus v0.1.75), 2026-12-16

The [12 merged PRs](https://github.com/phynics/cast-iron/compare/14ef5eefae538aefda07ab36a93bd61bf49bc34a...861a1be42e24cb8ed4b2ff9068b3a44a66306d2c)
since [the previous release](2026-12-14-release-14ef5ee-corpus-v0-1-74.md)
include [Animal Companions](https://github.com/phynics/cast-iron/pull/816),
[Favored class navigation](https://github.com/phynics/cast-iron/pull/815),
[Combat Styles and Animal Tricks](2026-12-16-pin-corpus-v0-1-75.md),
[book links for individual credits](https://github.com/phynics/cast-iron/pull/820),
[the copper skillet icon](https://github.com/phynics/cast-iron/pull/819),
[optional inactive search results](https://github.com/phynics/cast-iron/pull/824)
and [scroll restoration](https://github.com/phynics/cast-iron/pull/823).

## Local verification

The retained build from the reviewed #829 tree has the same production inputs
as the release. Only an active-books test changed afterward. In Chromium a
fresh install opened Fireball and revealed Domino Effect without enabling
Advanced Class Origins. Offline reload and search passed. The build used
2,770,409 of 2,780,000 WASM bytes. The [pin record](2026-12-16-pin-corpus-v0-1-75.md)
covers deterministic compilation and the local library upgrade.

## CI

[Full CI on main](https://github.com/phynics/cast-iron/actions/runs/49792667762)
passed all 14 jobs. Both Chromium and WebKit passed all 31 class-section tests
and 20 active-book tests, with one multi-book case skipped in each engine.
Earlier runs exposed a [font-dependent overflow assertion](https://github.com/phynics/cast-iron/pull/822),
[a clipped focused link at 320 px](https://github.com/phynics/cast-iron/pull/829)
and [a first-page assumption about inactive results](https://github.com/phynics/cast-iron/pull/833).

## Deployment

After previewing the range, the promotion helper fast-forwarded `release`
from `14ef5eefae538aefda07ab36a93bd61bf49bc34a` to
`861a1be42e24cb8ed4b2ff9068b3a44a66306d2c`.
The later [v0.1.76 pin](2026-12-16-pin-corpus-v0-1-76.md) remains on main.

The [Pages run](https://github.com/phynics/cast-iron/actions/runs/49795823334)
built the selected commit, passed the publication screen and deployed it.
The GitHub Pages environment reported success for the same deployment.

## Live verification

The [live site](https://phynics.github.io/cast-iron/) served shell
`13ca4df897d6fb5b` and content `vac422dbdcdb3723e` (v0.1.75, schema 8,
index format 2). Its manifest matched the generated one byte for byte,
with 31,772 entries and 275 files totaling 44,592,929 bytes. The downloaded
search index matched the listed size and SHA-256. Running `cargo xtask published-ids`
against that library kept all 42,145 guarded IDs and added none.

- A fresh Chromium profile installed the library, opened Fireball and revealed
  Domino Effect while Advanced Class Origins stayed inactive. Offline reload
  and search worked. No console errors, page errors, failed requests or
  third-party requests were observed.
- A retained Chromium profile started with shell `b5c634d62a88da18` and
  v0.1.74. Reload applied the new shell while the old library remained
  readable. Downloading the library update separately activated v0.1.75.
  The Fireball star and enabled Advanced Class Origins survived both steps
  and an offline reload. Only the new shell and library caches remained.
  The first automation attempt stopped on two controls named Check now.
  On replay from backup the shell update was available without a manual
  check, and the script targeted the library control for the separate update.

No physical device was tested. [Inactive-result paging](https://github.com/phynics/cast-iron/issues/832)
and [the small vertical movement on Tab](https://github.com/phynics/cast-iron/issues/830)
remain open.
