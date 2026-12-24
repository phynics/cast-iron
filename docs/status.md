# Status

Updated 2026-12-23. This page holds the current state and nothing else. The history is a log with one file per entry: [`docs/status/`](status/README.md) (pins, releases, acceptance records). Decisions are in [`docs/decisions/`](decisions/README.md). Open work is in [GitHub Issues](https://github.com/phynics/cast-iron/issues).

Edit this page only where a change makes a line untrue, and add a log file for the event (`docs/status/YYYY-MM-DD-<slug>.md`). Keep local verification, CI and deployment apart.

## Pinned state of `main`

| | |
|---|---|
| Corpus | `phynics/cast-iron-data` tag `v0.1.86`, commit `192078bf98b529370ef1a53b78c16be7fed02721` (`sources/corpus.toml`), corpus format 4. See the [pin record](status/2026-12-23-pin-corpus-v0-1-86-schema-11.md). |
| Content version | `v3b4719f8410d25cd` on main and [release](status/2026-12-23-release-d5dd6f8e-v1-corpus-v0-1-86.md) |
| Library | 31,807 entries, 445 publications, 445 books; 0 unreachable entries, 0 broken links |
| `SCHEMA_VERSION` | [11 on main and release](decisions/2026-12-23-topic-pages-have-no-book.md) |
| `INDEX_FORMAT_VERSION` | [3 on main and release](decisions/2026-12-16-search-index-v3-postings.md) |

## Main and release

- **`release` is at `d5dd6f8e`, tagged [`v1.0.0`](https://github.com/phynics/cast-iron/releases/tag/v1.0.0)**, published 2026-12-23 with corpus `v0.1.86`, schema 11 and index format 3 ([release entry](status/2026-12-23-release-d5dd6f8e-v1-corpus-v0-1-86.md)). The previous release was [`ba28eb6c`](status/2026-12-23-release-ba28eb6c-corpus-v0-1-85.md).
- **The haunt window and the promotion gate are done.** The haunt kind (schema 7) is published, and the schema upgrade check of [releasing.md](releasing.md) (old library to new shell to new library, an interrupted download, stars including a haunt star made under `rule`) passed before the promotion in Chromium and WebKit.
- **The schema 10 to 11 upgrade check is done.** The upgrade check of [releasing.md](releasing.md) passed in Chromium and WebKit before the merge ([record](status/2026-12-23-pin-corpus-v0-1-86-schema-11.md)). The update of the live site from schema 10 to 11 passed too ([release entry](status/2026-12-23-release-d5dd6f8e-v1-corpus-v0-1-86.md)).
- **No open gate** beyond [releasing.md](releasing.md): [#543](https://github.com/phynics/cast-iron/issues/543) (a saved Continue Reading point can name a book that no longer holds the entry) and [#546](https://github.com/phynics/cast-iron/issues/546) (book section anchors followed tree positions) are fixed and released by [#547](https://github.com/phynics/cast-iron/pull/547) and [#549](https://github.com/phynics/cast-iron/pull/549). [#12](https://github.com/phynics/cast-iron/issues/12) (physical-device and accessibility acceptance) was closed by the owner on 2026-11-25 without a real-device check. Import rows are errors from the v0.1.80 pin, with no exception list ([#779](https://github.com/phynics/cast-iron/issues/779)).

## Latest runs

- **Full CI on `main`** succeeded at `d5dd6f8e` on 2026-12-23 ([run 51417405669](https://github.com/phynics/cast-iron/actions/runs/51417405669)).
- **Pages** deployed `d5dd6f8e` from `release` on 2026-12-23 ([run 51421719023](https://github.com/phynics/cast-iron/actions/runs/51421719023)). All runs: [pages.yml](https://github.com/phynics/cast-iron/actions/workflows/pages.yml).
- **Measurements:** the integrated-browser run of 2026-11-24 on `2b56cc1` (install, cold start, search, Wizard page) is recorded in [its entry](status/2026-11-24-integrated-browser-measurements.md). These are not iPhone numbers.
- **Live verification** on 2026-12-23 covered the update from the previous release and a fresh install in Chromium and WebKit at 390 × 844, and all live files ([record](status/2026-12-23-release-d5dd6f8e-v1-corpus-v0-1-86.md)). Physical iOS devices and macOS Safari were not checked.
