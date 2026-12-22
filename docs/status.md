# Status

Updated 2026-12-22. This page holds the current state and nothing else. The history is a log with one file per entry: [`docs/status/`](status/README.md) (pins, releases, acceptance records). Decisions are in [`docs/decisions/`](decisions/README.md). Open work is in [GitHub Issues](https://github.com/phynics/cast-iron/issues).

Edit this page only where a change makes a line untrue, and add a log file for the event (`docs/status/YYYY-MM-DD-<slug>.md`). Keep local verification, CI and deployment apart.

## Pinned state of `main`

| | |
|---|---|
| Corpus | `phynics/cast-iron-data` tag `v0.1.78`, commit `4a8c30ad890e545a13bbbe526ad2932439ef91bd` (`sources/corpus.toml`), corpus format 4. See the [pin record](status/2026-12-21-pin-corpus-v0-1-78.md). |
| Content version | `v411cd808c673e0e0` on main and on [release](status/2026-12-22-release-9fea5d0b-corpus-v0-1-78.md) |
| Library | 31,773 entries, 445 publications, 445 books; 0 unreachable entries, 0 broken links |
| `SCHEMA_VERSION` | 9 on main ([compact catalog and spell lists](decisions/2026-12-16-compact-library.md)) and on release |
| `INDEX_FORMAT_VERSION` | [3 on main and release](decisions/2026-12-16-search-index-v3-postings.md) |

## Main and release

- **`release` is at `9fea5d0b`**, published 2026-12-22 with corpus `v0.1.78`, schema 9 and index format 3 ([release entry](status/2026-12-22-release-9fea5d0b-corpus-v0-1-78.md)). The previous release was [`7b5a5431`](status/2026-12-20-release-7b5a5431-tools.md).
- **Known defect in `web/sw.js` (#915):** fixed on `main`, still present in the published release `9fea5d0b` until the next release. There, a failed app update that keeps the shell hash deletes the active shell cache ([release entry](status/2026-12-22-release-9fea5d0b-corpus-v0-1-78.md#known-defect)).
- **The haunt window and the promotion gate are done.** The haunt kind (schema 7) is published, and the schema upgrade check of [releasing.md](releasing.md) (old library to new shell to new library, an interrupted download, stars including a haunt star made under `rule`) passed before the promotion in Chromium and WebKit.
- **No open gate** beyond [releasing.md](releasing.md): [#543](https://github.com/phynics/cast-iron/issues/543) (a saved Continue Reading point can name a book that no longer holds the entry) and [#546](https://github.com/phynics/cast-iron/issues/546) (book section anchors followed tree positions) are fixed and released by [#547](https://github.com/phynics/cast-iron/pull/547) and [#549](https://github.com/phynics/cast-iron/pull/549). [#12](https://github.com/phynics/cast-iron/issues/12) (physical-device and accessibility acceptance) was closed by the owner on 2026-11-25 without a real-device check. The class-option power check is an error from the v0.1.35 pin: 0 power errors, 1 power excepted in `power-exceptions.toml` ([#557](https://github.com/phynics/cast-iron/issues/557)).

## Latest runs

- **Full CI on `main`** succeeded at `9fea5d0b` on 2026-12-22 ([run 51031080441](https://github.com/phynics/cast-iron/actions/runs/51031080441)).
- **Pages** deployed `9fea5d0b` from `release` on 2026-12-22 ([run 51065314342](https://github.com/phynics/cast-iron/actions/runs/51065314342)). All runs: [pages.yml](https://github.com/phynics/cast-iron/actions/workflows/pages.yml).
- **Measurements:** the integrated-browser run of 2026-11-24 on `2b56cc1` (install, cold start, search, Wizard page) is recorded in [its entry](status/2026-11-24-integrated-browser-measurements.md). These are not iPhone numbers.
- **Live verification** on 2026-12-22 covered an existing installation updating its library to `v411cd808c673e0e0` with a saved star and book selection, plus a fresh Chromium install, offline reload and search at 390 × 844 ([record](status/2026-12-22-release-9fea5d0b-corpus-v0-1-78.md)). WebKit, physical iOS devices and macOS Safari were not checked.
