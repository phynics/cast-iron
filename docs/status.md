# Status

Updated 2026-12-23. This page holds the current state and nothing else. The history is a log with one file per entry: [`docs/status/`](status/README.md) (pins, releases, acceptance records). Decisions are in [`docs/decisions/`](decisions/README.md). Open work is in [GitHub Issues](https://github.com/phynics/cast-iron/issues).

Edit this page only where a change makes a line untrue, and add a log file for the event (`docs/status/YYYY-MM-DD-<slug>.md`). Keep local verification, CI and deployment apart.

## Pinned state of `main`

| | |
|---|---|
| Corpus | `phynics/cast-iron-data` tag `v0.1.83`, commit `527607bf3b3fcaa70c9cc3a77d9077a75dca3fc5` (`sources/corpus.toml`), corpus format 4. See the [pin record](status/2026-12-23-pin-corpus-v0-1-83.md). |
| Content version | `v765a01d6a4f57971` on main; `v88e6c8851cc47630` on [release](status/2026-12-23-release-40935d6d-corpus-v0-1-81.md) |
| Library | 31,810 entries, 445 publications, 445 books; 0 unreachable entries, 0 broken links |
| `SCHEMA_VERSION` | 10 on main ([deities and templates are kinds](decisions/2026-12-23-deities-and-templates-are-kinds-schema-10.md)); 9 on [release](decisions/2026-12-16-compact-library.md) |
| `INDEX_FORMAT_VERSION` | [3 on main and release](decisions/2026-12-16-search-index-v3-postings.md) |

## Main and release

- **`release` is at `40935d6d`**, published 2026-12-23 with corpus `v0.1.81`, schema 9 and index format 3 ([release entry](status/2026-12-23-release-40935d6d-corpus-v0-1-81.md)). The previous release was [`6ee1e92c`](status/2026-12-22-release-6ee1e92c-shell-update-and-spellcasting.md).
- **The haunt window and the promotion gate are done.** The haunt kind (schema 7) is published, and the schema upgrade check of [releasing.md](releasing.md) (old library to new shell to new library, an interrupted download, stars including a haunt star made under `rule`) passed before the promotion in Chromium and WebKit.
- **The next release raises the schema from 9 to 10.** The upgrade check of [releasing.md](releasing.md) passed in Chromium and WebKit before the merge ([record](status/2026-12-23-pin-corpus-v0-1-83.md)).
- **No open gate** beyond [releasing.md](releasing.md): [#543](https://github.com/phynics/cast-iron/issues/543) (a saved Continue Reading point can name a book that no longer holds the entry) and [#546](https://github.com/phynics/cast-iron/issues/546) (book section anchors followed tree positions) are fixed and released by [#547](https://github.com/phynics/cast-iron/pull/547) and [#549](https://github.com/phynics/cast-iron/pull/549). [#12](https://github.com/phynics/cast-iron/issues/12) (physical-device and accessibility acceptance) was closed by the owner on 2026-11-25 without a real-device check. Import rows are errors from the v0.1.80 pin, with no exception list ([#779](https://github.com/phynics/cast-iron/issues/779)).

## Latest runs

- **Full CI on `main`** succeeded at `26199667` on 2026-12-23 ([run 51231954750](https://github.com/phynics/cast-iron/actions/runs/51231954750)). The released commit `40935d6d` passed in [run 51219683405](https://github.com/phynics/cast-iron/actions/runs/51219683405).
- **Pages** deployed `40935d6d` from `release` on 2026-12-23 ([run 51223040881](https://github.com/phynics/cast-iron/actions/runs/51223040881)). All runs: [pages.yml](https://github.com/phynics/cast-iron/actions/workflows/pages.yml).
- **Measurements:** the integrated-browser run of 2026-11-24 on `2b56cc1` (install, cold start, search, Wizard page) is recorded in [its entry](status/2026-11-24-integrated-browser-measurements.md). These are not iPhone numbers.
- **Live verification** on 2026-12-23 covered an existing installation updating to shell `10aa6dddeb95914f` and library `v88e6c8851cc47630` with its saved records, and a fresh Chromium install, offline reload, search, creature filter and Back at 390 × 844 ([record](status/2026-12-23-release-40935d6d-corpus-v0-1-81.md)). WebKit, physical iOS devices and macOS Safari were not checked.
