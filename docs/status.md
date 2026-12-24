# Status

Updated 2026-12-24. This page says what readers have now. The history is a log with one file per entry in [`docs/status/`](status/README.md). Decisions are in [`docs/decisions/`](decisions/README.md). Open work is in [GitHub Issues](https://github.com/phynics/cast-iron/issues).

Only the pull request that records a release edits this page ([releasing.md](releasing.md)).

## Live release

| | |
|---|---|
| Version | [`v1.0.0`](https://github.com/phynics/cast-iron/releases/tag/v1.0.0), published 2026-12-23 |
| Commit | `d5dd6f8ef8a079eb8a8dd6ff374c740d90a4ed9c`, the tip of `release` |
| Corpus | `phynics/cast-iron-data` tag `v0.1.86`, corpus format 4 |
| Content version | `v3b4719f8410d25cd` |
| Library | 31,807 entries, 445 publications, 445 books |
| Formats | `SCHEMA_VERSION` 11, `INDEX_FORMAT_VERSION` 3 |
| Checks | [Release entry](status/2026-12-23-release-d5dd6f8e-v1-corpus-v0-1-86.md): CI, Pages, upgrade and live checks |

Not checked: a physical iPhone and Safari on macOS.

## `main`

This page does not copy what `main` holds. Read it from the source:

- app version and unreleased changes: the first block of [`sources/changelog.toml`](../sources/changelog.toml)
- corpus pin: [`sources/corpus.toml`](../sources/corpus.toml)
- formats: `SCHEMA_VERSION` in `crates/schema/src/lib.rs`, `INDEX_FORMAT_VERSION` in `crates/search/src/lib.rs`
- full CI runs: [ci.yml on `main`](https://github.com/phynics/cast-iron/actions/workflows/ci.yml?query=branch%3Amain)
- deployments: [pages.yml](https://github.com/phynics/cast-iron/actions/workflows/pages.yml)
