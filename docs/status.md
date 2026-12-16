# Status

Updated 2026-12-16. This page holds the current state and nothing else. The history is a log with one file per entry: [`docs/status/`](status/README.md) (pins, releases, acceptance records). Decisions are in [`docs/decisions/`](decisions/README.md). Open work is in [GitHub Issues](https://github.com/phynics/cast-iron/issues).

Edit this page only where a change makes a line untrue, and add a log file for the event (`docs/status/YYYY-MM-DD-<slug>.md`). Keep local verification, CI and deployment apart.

## Pinned state of `main`

| | |
|---|---|
| Corpus | `phynics/cast-iron-data` tag `v0.1.75`, commit `e4afbac8e763b2334b53cb38483e564446c637aa` (`sources/corpus.toml`), corpus format 4. Pin entry: [2026-12-16](status/2026-12-16-pin-corpus-v0-1-75.md) |
| Content version | `vac422dbdcdb3723e` (`cargo xtask content` with the v0.1.75 pin, 2026-12-16). `release` serves `v8e8846cffe24605a` ([entry](status/2026-12-14-release-14ef5ee-corpus-v0-1-74.md)). |
| Library | 31,772 entries, 445 publications, 445 books; 0 unreachable entries, 0 broken links |
| `SCHEMA_VERSION` | 8 on `main` (`crates/schema/src/lib.rs`): the library is shipped and stored as gzip files ([decision](decisions/2026-11-27-precompressed-library.md)); `release` is schema 8 since 2026-11-27 (the haunt kind of schema 7 is in it too, [decision](decisions/2026-11-23-haunts-are-a-kind-schema-7.md)) |
| `INDEX_FORMAT_VERSION` | 2 (`crates/search/src/lib.rs`) |

## Main and release

- **`release` is at `14ef5ee`**, published 2026-12-14: corpus `v0.1.74`, schema 8, index format 2 ([release entry](status/2026-12-14-release-14ef5ee-corpus-v0-1-74.md)). The previous release was `a7ed60c` ([entry](status/2026-12-12-release-a7ed60c-corpus-v0-1-71.md)).
- **`main` pins v0.1.75** with [Combat Styles](https://github.com/phynics/cast-iron/issues/797), [Animal Tricks](https://github.com/phynics/cast-iron/issues/783) and 45 class options from four books. Promotion follows [releasing.md](releasing.md).
- **The haunt window and the promotion gate are done.** The haunt kind (schema 7) is published, and the schema upgrade check of [releasing.md](releasing.md) (old library to new shell to new library, an interrupted download, stars including a haunt star made under `rule`) passed before the promotion in Chromium and WebKit.
- **No open gate** beyond [releasing.md](releasing.md): [#543](https://github.com/phynics/cast-iron/issues/543) (a saved Continue Reading point can name a book that no longer holds the entry) and [#546](https://github.com/phynics/cast-iron/issues/546) (book section anchors followed tree positions) are fixed and released by [#547](https://github.com/phynics/cast-iron/pull/547) and [#549](https://github.com/phynics/cast-iron/pull/549). [#12](https://github.com/phynics/cast-iron/issues/12) (physical-device and accessibility acceptance) was closed by the owner on 2026-11-25 without a real-device check. The class-option power check is an error from the v0.1.35 pin: 0 power errors, 19 powers excepted in `power-exceptions.toml` ([#557](https://github.com/phynics/cast-iron/issues/557)).

## Latest runs

- **Full CI on `main`:** run [49318866319](https://github.com/phynics/cast-iron/actions/runs/49318866319) on `14ef5ee`, 2026-12-14, succeeded; all 14 jobs passed (after one rerun of informational WebKit shard 4/4). All runs: [ci.yml on `main`](https://github.com/phynics/cast-iron/actions/workflows/ci.yml?query=branch%3Amain).
- **Pages:** the last deployment is [49322677878](https://github.com/phynics/cast-iron/actions/runs/49322677878) for `release` at `14ef5ee`, 2026-12-14, succeeded. All runs: [pages.yml](https://github.com/phynics/cast-iron/actions/workflows/pages.yml).
- **Measurements:** the integrated-browser run of 2026-11-24 on `2b56cc1` (install, cold start, search, Wizard page) is recorded in [its entry](status/2026-11-24-integrated-browser-measurements.md). These are not iPhone numbers.
- **Live verification:** on 2026-12-14 the live manifest reads `v8e8846cffe24605a` (corpus `v0.1.74`), schema 8, 31,772 entries. A fresh headless Chromium profile installed the library, opened `ref/spell/fireball`, turned on an inactive book from the search hint, opened `ref/invtalent/domino-effect` (`(Ex)` in the header), reloaded offline, and searched offline, with zero console/page errors and zero third-party requests; existing-profile upgrade and physical device were not checked ([release record](status/2026-12-14-release-14ef5ee-corpus-v0-1-74.md)). Earlier checks are in their own entries, such as the [simulator entry](status/2026-11-23-ios-simulator-acceptance-2b56cc1.md) and the [deferred upgrade acceptance](status/2026-11-18-deferred-upgrade-acceptance-6365dba-to-1324e1d.md).
