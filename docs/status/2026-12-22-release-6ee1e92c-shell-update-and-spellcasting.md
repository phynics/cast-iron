---
title: "Release `6ee1e92c` (app update and Spellcasting fixes)"
date: 2026-12-22
kind: release
---

# Release `6ee1e92c`, 2026-12-22

The [publication range](https://github.com/phynics/cast-iron/compare/9fea5d0b3c4dcc44c42d7bfea753b37e80fba115...6ee1e92cd5bc28e6735cc24544714c9d23598a43)
starts at the [previous release](2026-12-22-release-9fea5d0b-corpus-v0-1-78.md).
It updates the app shell only. The corpus stays v0.1.78, the content version
stays `v411cd808c673e0e0`, and schema 9 and search index format 3 are unchanged.

## Changes

- A failed app update no longer deletes the working offline copy
  ([#915](https://github.com/phynics/cast-iron/issues/915),
  [#925](https://github.com/phynics/cast-iron/pull/925)). This closes the known
  defect in the previous release record.
- A tap in Spellcasting no longer moves the page
  ([#916](https://github.com/phynics/cast-iron/issues/916),
  [#928](https://github.com/phynics/cast-iron/pull/928)).

The range also changes the corpus checker, the cross-check script, the size
budget and documents. The compiled library did not change.

## Local verification

The pinned library compiled, and its manifest is byte-identical to the live one.

## CI and deployment

[Full CI on main](https://github.com/phynics/cast-iron/actions/runs/51099176930)
passed at `6ee1e92cd5bc28e6735cc24544714c9d23598a43`, including the Chromium
shards and the informational WebKit shards. The
[Pages workflow](https://github.com/phynics/cast-iron/actions/runs/51109870598)
built and deployed that commit from `release`. The deployed shell hash is
`e21a08ca6eca1452`, after `5554d999a574f935`.

## Live verification

The live `sw.js`, the 11 shell files it lists and `content/manifest.json` are
byte-identical to the Pages artifact of the run above.

The checks below used Chromium at 390 × 844. Before the push, a profile
installed the previous release, starred Fireball, turned off Bonus Bestiary and
made a Cleric worksheet with three spell levels and 12 slots. After deployment,
**Check now** offered the app update and reported the library up to date.
**Reload app** activated `e21a08ca6eca1452`. The star, the book selection (27 of
445 books active) and the saved worksheet record were unchanged, also after an
offline reload.

The same four taps on one row ran on both releases. Values are `scrollY`
before and after each tap.

| Tap | `9fea5d0b` | `6ee1e92c` |
|---|---|---|
| Expend | 305 → 571 (up to 730 between) | 328 → 328 |
| Restore | 571 → 547 | 328 → 328 |
| Leave slot open (from its dialog) | 409 → 650 (up to 1152 between) | 432 → 432 |
| Row Undo | 370 → 675 (up to 1178 between) | 418 → 418 |

On `6ee1e92c`, `scrollY` did not change in any recorded animation frame.

A fresh profile installed the live library, reloaded offline, searched for
`arcane bloodline` and opened the Arcane bloodrager bloodline. It recorded no
console errors or third-party requests. One WebAssembly request ended with
`net::ERR_ABORTED` where the script reloaded right after a navigation. A second
fresh profile that waited between the two recorded no failed request. The
upgraded profile recorded no console errors, failed requests or third-party
requests.

The failed app update of #915 was not provoked on the live site. CI covers it in
`tests/e2e/tests/shell-update.spec.ts`: "App update waits after a failed download
that keeps the shell hash, and the app still opens offline" and "App update waits
for every file of a first install, and a failure leaves no shell cache".

WebKit was not checked on the live site, and physical iOS devices and macOS
Safari were not checked.
