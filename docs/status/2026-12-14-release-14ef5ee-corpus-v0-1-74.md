---
title: "Release `14ef5ee` (corpus v0.1.74)"
date: 2026-12-14
kind: release
---

# Release `14ef5ee` (corpus v0.1.74), 2026-12-14

`release` was promoted from `a7ed60cd9ca9dac31ba81b4a45005b5d5cd397d8` to
`14ef5eefae538aefda07ab36a93bd61bf49bc34a` with
`scripts/promote-release.py 14ef5eefae538aefda07ab36a93bd61bf49bc34a --push`. The
helper made a fast-forward push after confirming the exact-SHA main CI run.

The range contains 11 merged pull requests in 24 commits (46 files, 2,850
insertions, 974 deletions). It publishes the search work of #790, #792, #793 and
#794, the cold-launch and navigation fixes of #795, #778, #786, #782, #788, #784
and #785, the corpus `v0.1.73` and `v0.1.74` pins, and the previous release
record.

- [#781](https://github.com/phynics/cast-iron/pull/781): record the previous release and its published ids.
- [#799](https://github.com/phynics/cast-iron/pull/799): pin corpus `v0.1.73` ([pin entry](2026-12-13-pin-corpus-v0-1-73.md)).
- [#800](https://github.com/phynics/cast-iron/pull/800): scroll ids and mobile navigation (#778, #786).
- [#801](https://github.com/phynics/cast-iron/pull/801): class skills on the class page and Ctrl+F search (#788, #782).
- [#802](https://github.com/phynics/cast-iron/pull/802): spell-list grouping removed and references grouped by direction (#785, #784).
- [#803](https://github.com/phynics/cast-iron/pull/803): cold launch (#795).
- [#804](https://github.com/phynics/cast-iron/pull/804): search performance (#790).
- [#805](https://github.com/phynics/cast-iron/pull/805): search ranking and snippets (#792).
- [#807](https://github.com/phynics/cast-iron/pull/807): search recall (#793).
- [#808](https://github.com/phynics/cast-iron/pull/808): search UX (#794).
- [#809](https://github.com/phynics/cast-iron/pull/809): pin corpus `v0.1.74` ([pin entry](2026-12-14-pin-corpus-v0-1-74.md)).

| Field | Value |
|---|---|
| Release commit | `14ef5eefae538aefda07ab36a93bd61bf49bc34a` |
| Previous release | `a7ed60cd9ca9dac31ba81b4a45005b5d5cd397d8`, content `v9fe5d4c30428dd1d` (corpus v0.1.71) ([entry](2026-12-12-release-a7ed60c-corpus-v0-1-71.md)) |
| Content | `v8e8846cffe24605a`, schema 8, index format 2, 31,772 entries |
| Library size | 44,592,194 bytes in 275 files from the live manifest (42.5 MiB) |
| Shell | `b5c634d62a88da18` (dated `2026-12-14` in live `sw.js`) |
| Corpus pin | `phynics/cast-iron-data` tag `v0.1.74`, commit `205a3fa54f9e9b2decdc9ead8c95c7a53cfeb9c0` |

**Local.** The pin PR compiled all 31,772 entries (byte-for-byte round trip in 247
schema-8 shards) and passed `cargo xtask check`, `cargo xtask build-site --public-url
/cast-iron/`, `cargo xtask size-budget` (library 44,660,146 / 46,840,000 bytes,
largest file 68,825,835 / 72,210,000 bytes, WASM 2,753,153 / 2,770,000 bytes),
`scripts/check-publication.py` (0 issues in 31,772 entries), and
`tests/class-options.spec.ts` in Chromium and mobile Chromium (20 tests). The golden
ranking changed 9 of its 50 queries with 0 leader changes. The promotion preview
accepted the exact-SHA main CI run before `--push`.

**CI.** Full CI run [49318866319](https://github.com/phynics/cast-iron/actions/runs/49318866319)
on `main` at `14ef5eefae538aefda07ab36a93bd61bf49bc34a` concluded `success` with all
14 jobs. Thirteen passed on the first attempt. WebKit shard 4/4 (informational)
failed in `tests/compressed-library.spec.ts:37` with `TypeError: fetch failed`
(`read ECONNRESET`) in its setup; a rerun of that job passed, and the run's
conclusion is `success`. All 4 required Chromium shards passed on the first attempt.

**Deployment.** Pages run [49322677878](https://github.com/phynics/cast-iron/actions/runs/49322677878)
succeeded (`build` and `deploy`) for `release` at `14ef5ee`. Deployment
[8540011630](https://github.com/phynics/cast-iron/deployments/8540011630) names
`ref` `release`, environment `github-pages`, and its latest status is `success`. The
`github-pages` environment still allows only the `release` branch.

**Live.** The live manifest reads `v8e8846cffe24605a` (corpus `v0.1.74`), schema 8,
31,772 entries, 275 files and 44,592,194 bytes. `content/v8e8846cffe24605a/search.bin.gz`
answers `Content-Type: application/gzip`, no `Content-Encoding`, and the manifest's
bytes (20,193,133) and SHA-256 (`482873e6…`) exactly.

A fresh headless Chromium profile at 1280 px installed the library in 23 seconds
from page load to a ready search index with the service worker controlling the page.
The install page named `v0.1.74 (v8e8846cf…)` and 31,772 entries. `ref/spell/fireball`
opened. Searching `domino effect` showed the first-run book default at work (only
the Paizo Rulebooks preset active): the hint reported "2 more matches in inactive
books (Advanced Class Origins)", and its "Turn on" button returned the entry in one
click. The entry header read `Domino Effect (Ex)`, with `(Ex)` in its own ability-tag
element. An offline reload rendered the entry and an offline search found it. The run
recorded zero console errors, zero page errors, no failed requests, and only
`phynics.github.io` as a host. The 390 px render was screenshotted but not asserted.

Existing-profile upgrade and a physical device were not checked. Earlier checks are
in their own entries, such as the [simulator entry](2026-11-23-ios-simulator-acceptance-2b56cc1.md).

**Published ids.** `cargo xtask published-ids` added the two entries that `v0.1.72`
introduced and this release first publishes: `ref/arc-witch/vellemancer` and
`ref/rule/converting-npcs` (42,145 ids total).
