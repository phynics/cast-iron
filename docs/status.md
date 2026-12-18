# Status

Updated 2026-12-18. This page holds the current state and nothing else. The history is a log with one file per entry: [`docs/status/`](status/README.md) (pins, releases, acceptance records). Decisions are in [`docs/decisions/`](decisions/README.md). Open work is in [GitHub Issues](https://github.com/phynics/cast-iron/issues).

Edit this page only where a change makes a line untrue, and add a log file for the event (`docs/status/YYYY-MM-DD-<slug>.md`). Keep local verification, CI and deployment apart.

## Pinned state of `main`

| | |
|---|---|
| Corpus | `phynics/cast-iron-data` tag `v0.1.77`, commit `baa47a28d336c97793f48cdcf27b832a74bb701b` (`sources/corpus.toml`), corpus format 4. Pin entry: [2026-12-17](status/2026-12-17-pin-corpus-v0-1-77.md) |
| Content version | `v6d02df06fb9c3a90` on main and [release](status/2026-12-18-release-c91568b-corpus-v0-1-77.md) |
| Library | 31,772 entries, 445 publications, 445 books; 0 unreachable entries, 0 broken links |
| `SCHEMA_VERSION` | 9 on main ([compact catalog and spell lists](decisions/2026-12-16-compact-library.md)) and on release |
| `INDEX_FORMAT_VERSION` | [3 on main and release](decisions/2026-12-16-search-index-v3-postings.md) |

## Main and release

- **`release` is at `c91568b`**, published 2026-12-18 with corpus `v0.1.77`, schema 9 and index format 3 ([release entry](status/2026-12-18-release-c91568b-corpus-v0-1-77.md)). The previous release was [`440f650`](status/2026-12-17-release-440f650-corpus-v0-1-77.md).
- **`main` equals `release`** and pins v0.1.77. Promotion follows [releasing.md](releasing.md).
- **The haunt window and the promotion gate are done.** The haunt kind (schema 7) is published, and the schema upgrade check of [releasing.md](releasing.md) (old library to new shell to new library, an interrupted download, stars including a haunt star made under `rule`) passed before the promotion in Chromium and WebKit.
- **No open gate** beyond [releasing.md](releasing.md): [#543](https://github.com/phynics/cast-iron/issues/543) (a saved Continue Reading point can name a book that no longer holds the entry) and [#546](https://github.com/phynics/cast-iron/issues/546) (book section anchors followed tree positions) are fixed and released by [#547](https://github.com/phynics/cast-iron/pull/547) and [#549](https://github.com/phynics/cast-iron/pull/549). [#12](https://github.com/phynics/cast-iron/issues/12) (physical-device and accessibility acceptance) was closed by the owner on 2026-11-25 without a real-device check. The class-option power check is an error from the v0.1.35 pin: 0 power errors, 19 powers excepted in `power-exceptions.toml` ([#557](https://github.com/phynics/cast-iron/issues/557)).

## Latest runs

- **Full CI on `main`** succeeded at `c91568b` on 2026-12-18 ([run 50355430840](https://github.com/phynics/cast-iron/actions/runs/50355430840)).
- **Pages** deployed `c91568b` from `release` on 2026-12-18 ([run 50360296559](https://github.com/phynics/cast-iron/actions/runs/50360296559)). All runs: [pages.yml](https://github.com/phynics/cast-iron/actions/workflows/pages.yml).
- **Measurements:** the integrated-browser run of 2026-11-24 on `2b56cc1` (install, cold start, search, Wizard page) is recorded in [its entry](status/2026-11-24-integrated-browser-measurements.md). These are not iPhone numbers.
- **Live verification** on 2026-12-18 covered fresh Chromium installation, the Tools page, offline search and stars on `c91568b`. The 2026-12-17 check covered the upgrade from `cb61e55`, saved stars and book choices, offline reading and search, and the versioned icon URLs ([release entry](status/2026-12-17-release-440f650-corpus-v0-1-77.md)). Physical-device icon refresh remains unverified.
