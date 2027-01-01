# Status

Updated 2027-01-01. This page says what readers have now. The history is a log with one file per entry in [`docs/status/`](status/README.md). Decisions are in [`docs/decisions/`](decisions/README.md). Open work is in [GitHub Issues](https://github.com/phynics/cast-iron/issues).

Only the pull request that records a release edits this page ([releasing.md](releasing.md)).

## Live release

| | |
|---|---|
| Version | [`v1.8.8`](https://github.com/phynics/cast-iron/releases/tag/v1.8.8), published 2027-01-01 |
| Commit | `74e5464f61e51bfc6b599b58821c16f75772358b`, the tip of `release` |
| Corpus | `phynics/cast-iron-data` tag `v1.2.9`, corpus format 4 |
| Content version | `v7911f0dbc4507f5b` |
| Library | 32,349 entries, 445 publications, 445 books |
| Formats | `SCHEMA_VERSION` 11, `INDEX_FORMAT_VERSION` 3 |
| Checks | [Release entry](status/2027-01-01-release-1-8-8.md) covers CI, Pages, upgrade and live checks |

In Settings, open **About Cast Iron**, choose **Check now**, then **Reload app**.
If the library is older than v1.2.9, choose **Check now** again and **Download library update**. Check
that the app shows 1.8.8 and the library shows v1.2.9.

The [feature freeze](decisions/2026-12-29-feature-freeze.md) is in effect.
Only fixes and small improvements land while we prepare for the Golden Release.

## `main`

This page does not copy what `main` holds. Read it from the source:

- app version and unreleased changes: the first block of [`sources/changelog.toml`](../sources/changelog.toml)
- corpus pin: [`sources/corpus.toml`](../sources/corpus.toml)
- formats: `SCHEMA_VERSION` in `crates/schema/src/lib.rs`, `INDEX_FORMAT_VERSION` in `crates/search/src/lib.rs`
- full CI runs: [ci.yml on `main`](https://github.com/phynics/cast-iron/actions/workflows/ci.yml?query=branch%3Amain)
- deployments: [pages.yml](https://github.com/phynics/cast-iron/actions/workflows/pages.yml)
