# Status

Updated 2026-12-25. This page says what readers have now. The history is a log with one file per entry in [`docs/status/`](status/README.md). Decisions are in [`docs/decisions/`](decisions/README.md). Open work is in [GitHub Issues](https://github.com/phynics/cast-iron/issues).

Only the pull request that records a release edits this page ([releasing.md](releasing.md)).

## Live release

| | |
|---|---|
| Version | [`v1.3.0`](https://github.com/phynics/cast-iron/releases/tag/v1.3.0), published 2026-12-25 |
| Commit | `fa821442a84c2ed8493b1fca456346b1c42bf899`, the tip of `release` |
| Corpus | `phynics/cast-iron-data` tag `v0.1.90`, corpus format 4 |
| Content version | `v755c6886a2d8b79e` |
| Library | 32,239 entries, 445 publications, 445 books |
| Formats | `SCHEMA_VERSION` 11, `INDEX_FORMAT_VERSION` 3 |
| Checks | [Release entry](status/2026-12-25-release-1-3-0.md): CI, Pages, update and live checks |

Not checked: a physical iPhone and Safari on macOS.

## `main`

This page does not copy what `main` holds. Read it from the source:

- app version and unreleased changes: the first block of [`sources/changelog.toml`](../sources/changelog.toml)
- corpus pin: [`sources/corpus.toml`](../sources/corpus.toml)
- formats: `SCHEMA_VERSION` in `crates/schema/src/lib.rs`, `INDEX_FORMAT_VERSION` in `crates/search/src/lib.rs`
- full CI runs: [ci.yml on `main`](https://github.com/phynics/cast-iron/actions/workflows/ci.yml?query=branch%3Amain)
- deployments: [pages.yml](https://github.com/phynics/cast-iron/actions/workflows/pages.yml)
