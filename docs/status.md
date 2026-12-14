# Status

Updated 2026-12-14. This page holds the current state and nothing else. The history is a log with one file per entry: [`docs/status/`](status/README.md) (pins, releases, acceptance records). Decisions are in [`docs/decisions/`](decisions/README.md). Open work is in [GitHub Issues](https://github.com/phynics/cast-iron/issues).

Edit this page only where a change makes a line untrue, and add a log file for the event (`docs/status/YYYY-MM-DD-<slug>.md`). Keep local verification, CI and deployment apart.

## Pinned state of `main`

| | |
|---|---|
| Corpus | `phynics/cast-iron-data` tag `v0.1.74`, commit `205a3fa54f9e9b2decdc9ead8c95c7a53cfeb9c0` (`sources/corpus.toml`), corpus format 4. Pin entry: [2026-12-14](status/2026-12-14-pin-corpus-v0-1-74.md) |
| Content version | `v8e8846cffe24605a` (`cargo xtask content` with the v0.1.74 pin, 2026-12-14). `release` still serves `v9fe5d4c30428dd1d` (corpus `v0.1.71`, [entry](status/2026-12-12-release-a7ed60c-corpus-v0-1-71.md)). |
| Library | 31,772 entries, 445 publications, 445 books; 0 unreachable entries, 0 broken links |
| `SCHEMA_VERSION` | 8 on `main` (`crates/schema/src/lib.rs`): the library is shipped and stored as gzip files ([decision](decisions/2026-11-27-precompressed-library.md)); `release` is schema 8 since 2026-11-27 (the haunt kind of schema 7 is in it too, [decision](decisions/2026-11-23-haunts-are-a-kind-schema-7.md)) |
| `INDEX_FORMAT_VERSION` | 2 (`crates/search/src/lib.rs`) |

## Main and release

- **`release` is at `a7ed60c`**, published 2026-12-12: corpus `v0.1.71`, schema 8, index format 2 ([release entry](status/2026-12-12-release-a7ed60c-corpus-v0-1-71.md)). The previous release was `3c9126e` ([entry](status/2026-11-28-release-3c9126c-corpus-v0-1-70.md)).
- **`main` pins corpus v0.1.74** (139 class-option entries: 138 single-power class options from eight books in Format 4 printed prose for [#540](https://github.com/phynics/cast-iron/issues/540), plus the Slayer Poison Use citation fix); **`release` still serves v0.1.71**. Promotion follows [releasing.md](releasing.md); `main` never publishes by itself.
- **The haunt window and the promotion gate are done.** The haunt kind (schema 7) is published, and the schema upgrade check of [releasing.md](releasing.md) (old library to new shell to new library, an interrupted download, stars including a haunt star made under `rule`) passed before the promotion in Chromium and WebKit.
- **No open gate** beyond [releasing.md](releasing.md): [#543](https://github.com/phynics/cast-iron/issues/543) (a saved Continue Reading point can name a book that no longer holds the entry) and [#546](https://github.com/phynics/cast-iron/issues/546) (book section anchors followed tree positions) are fixed and released by [#547](https://github.com/phynics/cast-iron/pull/547) and [#549](https://github.com/phynics/cast-iron/pull/549). [#12](https://github.com/phynics/cast-iron/issues/12) (physical-device and accessibility acceptance) was closed by the owner on 2026-11-25 without a real-device check. The class-option power check is an error from the v0.1.35 pin: 0 power errors, 19 powers excepted in `power-exceptions.toml` ([#557](https://github.com/phynics/cast-iron/issues/557)).

## Latest runs

- **Full CI on `main`:** run [48879408943](https://github.com/phynics/cast-iron/actions/runs/48879408943) on `a7ed60c`, 2026-12-12, succeeded; all 14 jobs passed (after one rerun of Chromium shard 3/4). All runs: [ci.yml on `main`](https://github.com/phynics/cast-iron/actions/workflows/ci.yml?query=branch%3Amain).
- **Pages:** the last deployment is [48913659472](https://github.com/phynics/cast-iron/actions/runs/48913659472) for `release` at `a7ed60c`, 2026-12-12, succeeded. All runs: [pages.yml](https://github.com/phynics/cast-iron/actions/workflows/pages.yml).
- **Measurements:** the integrated-browser run of 2026-11-24 on `2b56cc1` (install, cold start, search, Wizard page) is recorded in [its entry](status/2026-11-24-integrated-browser-measurements.md). These are not iPhone numbers.
- **Live verification:** on 2026-12-12 the live manifest reads `v9fe5d4c30428dd1d` (corpus `v0.1.71`), schema 8, 31,770 entries. A fresh headless Chromium profile installed the library, opened Core Monk (23 feature heads) and `ref/deed/targeting`, reloaded offline, and searched offline for `shove aside` with zero console/page errors and zero third-party requests; existing-profile upgrade and physical device were not checked ([release record](status/2026-12-12-release-a7ed60c-corpus-v0-1-71.md)). Earlier checks are in their own entries, such as the [simulator entry](status/2026-11-23-ios-simulator-acceptance-2b56cc1.md) and the [deferred upgrade acceptance](status/2026-11-18-deferred-upgrade-acceptance-6365dba-to-1324e1d.md).
