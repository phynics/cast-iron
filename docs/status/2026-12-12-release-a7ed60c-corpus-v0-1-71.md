---
title: "Release `a7ed60c` (corpus v0.1.71)"
date: 2026-12-12
kind: release
---

# Release `a7ed60c` (corpus v0.1.71), 2026-12-12

`release` was promoted from `3c9126ec797ca1bdb921fe4ac8d3ed7d3c280498` to
`a7ed60cd9ca9dac31ba81b4a45005b5d5cd397d8` with
`scripts/promote-release.py a7ed60cd9ca9dac31ba81b4a45005b5d5cd397d8 --push`.
The helper made a fast-forward push after confirming the exact-SHA main CI run.

The range contains 2 merged pull requests in 7 files (167 insertions, 46 deletions).
It records the previous release and pins corpus v0.1.71 for #540, completing
Format 4 printed-prose conversion for all 44 base classes, renaming duplicate
`### Class Features` table headings, adding 4 missing class options, and applying
copy fixes.

- [#777](https://github.com/phynics/cast-iron/pull/777): record the previous release.
- [#780](https://github.com/phynics/cast-iron/pull/780): pin corpus v0.1.71 ([pin entry](2026-12-11-pin-corpus-v0-1-71.md)).

| Field | Value |
|---|---|
| Release commit | `a7ed60cd9ca9dac31ba81b4a45005b5d5cd397d8` |
| Previous release | `3c9126ec797ca1bdb921fe4ac8d3ed7d3c280498`, content `vc7b0040180469f0f` (corpus v0.1.70) ([entry](2026-11-28-release-3c9126c-corpus-v0-1-70.md)) |
| Content | `v9fe5d4c30428dd1d`, schema 8, index format 2, 31,770 entries |
| Library size | 44,589,371 bytes in 275 files from the live manifest (42.5 MiB) |
| Shell | `7f68b6f3f7cda281` (dated `2026-12-12` in live `sw.js`) |
| Corpus pin | `phynics/cast-iron-data` tag `v0.1.71`, commit `a2687fa413e2584289ccf117f079a6e5f278d6e8` |

**Local.** The pin PR compiled all 31,770 entries (byte-for-byte round trip in 247
schema-8 shards) and passed `cargo xtask check`, `cargo xtask build-site --public-url /cast-iron/`,
`cargo xtask size-budget`, `scripts/check-publication.py` (0 issues), and
`tests/feature-heads.spec.ts` in Chromium (3/3 tests). `cargo xtask published-ids`
added the 4 new entry ids to `sources/published-ids.txt` (42,143 ids total).

**CI.** Full CI run [48879408943](https://github.com/phynics/cast-iron/actions/runs/48879408943)
on `main` at `a7ed60cd9ca9dac31ba81b4a45005b5d5cd397d8` concluded `success` on all 14
jobs (including all 4 required Chromium shards and all 4 informational WebKit shards),
after one rerun of Chromium shard 3/4 for a transient `ECONNRESET` in
`compressed-library.spec.ts`.

**Deployment.** Pages run [48913659472](https://github.com/phynics/cast-iron/actions/runs/48913659472)
for `headBranch: release` at `a7ed60cd9ca9dac31ba81b4a45005b5d5cd397d8` concluded
`success` for both `build` and `deploy` jobs. The `github-pages` environment branch
policy remains restricted to `release`.

**Live.** On `https://phynics.github.io/cast-iron/`, 2026-12-12, after deployment.

- *Manifest.* `content/manifest.json` reads corpus tag `v0.1.71`, content
  `v9fe5d4c30428dd1d`, schema 8, 31,770 entries, and 44,589,371 bytes in 275 files.
- *Fresh profile, headless Chromium (Playwright).* The install screen named `v0.1.71`
  and `31,770` entries. The library installed cleanly; `ref/class/monk` rendered
  with all 23 Format 4 feature heads; the new option `ref/deed/targeting` rendered
  as `Targeting (Ex)`. After service-worker control and switching the context
  offline, reload preserved `Targeting (Ex)` and offline search for `shove aside`
  returned `Shove Aside` (`ref/ragepower/shove-aside`). Zero console errors, zero
  page errors, and zero third-party requests.

**Not verified.** An existing installed profile upgrade from `v0.1.70` and a
physical device were not checked in this run.

## Release notes

- **Base classes:** Core Rulebook Monk and Unchained Monk now render in Format 4
  printed prose, completing all 44 base classes.
- **Class options and anchors:** added `Targeting` (gunslinger deed), `Targeted Strike`
  (swashbuckler deed), `Shove Aside`, and `Greater Shove Aside` (rage powers);
  renamed duplicate `Class Features` table headings to `Class Table` (preserving
  `#sec-class-features`); applied Channel Energy, Psi-Tech, and Battle spirit copy fixes.
- **Updating:** select “Check now” in Settings for the library update, then choose
  “Download update” (about 42.5 MiB). The previous library stays usable until the
  new library is verified.
