# Status

Updated 2026-12-24. This page says what readers have now. The history is a log with one file per entry in [`docs/status/`](status/README.md). Decisions are in [`docs/decisions/`](decisions/README.md). Open work is in [GitHub Issues](https://github.com/phynics/cast-iron/issues).

Only the pull request that records a release edits this page ([releasing.md](releasing.md)).

## Live release

| | |
|---|---|
| Version | [`v1.1.0`](https://github.com/phynics/cast-iron/releases/tag/v1.1.0), published 2026-12-24 |
| Commit | `6fb9a6beb5d598c1d5b7d06b1686971aed4597eb`, the tip of `release` |
| Corpus | `phynics/cast-iron-data` tag `v0.1.87`, corpus format 4 |
| Content version | `va4b024017b5b8b3d` |
| Library | 31,807 entries, 445 publications, 445 books |
| Formats | `SCHEMA_VERSION` 11, `INDEX_FORMAT_VERSION` 3 |
| Checks | [Release entry](status/2026-12-24-release-1-1-0.md): CI, Pages, update and live checks |

Not checked: a physical iPhone and Safari on macOS.

## `main`

This page does not copy what `main` holds. Read it from the source:

- app version and unreleased changes: the first block of [`sources/changelog.toml`](../sources/changelog.toml)
- corpus pin: [`sources/corpus.toml`](../sources/corpus.toml)
- formats: `SCHEMA_VERSION` in `crates/schema/src/lib.rs`, `INDEX_FORMAT_VERSION` in `crates/search/src/lib.rs`
- full CI runs: [ci.yml on `main`](https://github.com/phynics/cast-iron/actions/workflows/ci.yml?query=branch%3Amain)
- deployments: [pages.yml](https://github.com/phynics/cast-iron/actions/workflows/pages.yml)
