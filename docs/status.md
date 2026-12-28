# Status

Updated 2026-12-28. This page says what readers have now. The history is a log with one file per entry in [`docs/status/`](status/README.md). Decisions are in [`docs/decisions/`](decisions/README.md). Open work is in [GitHub Issues](https://github.com/phynics/cast-iron/issues).

Only the pull request that records a release edits this page ([releasing.md](releasing.md)).

## Live release

| | |
|---|---|
| Version | [`v1.7.0`](https://github.com/phynics/cast-iron/releases/tag/v1.7.0), published 2026-12-28 |
| Commit | `57f3e3dc25becba80eadcad8eb2cb62ca97f253b`, the tip of `release` |
| Corpus | `phynics/cast-iron-data` tag `v1.0.0`, corpus format 4 |
| Content version | `v9db08269c0e7b37f` |
| Library | 32,247 entries, 445 publications, 445 books |
| Formats | `SCHEMA_VERSION` 11, `INDEX_FORMAT_VERSION` 3 |
| Checks | [Release entry](status/2026-12-28-release-1-7-0.md) covers CI, Pages, upgrade and live checks |

In Settings, open About Cast Iron, choose **Check now**, then **Reload app**.
The 1.6.1 library stays installed. In iPhone Safari with XXXL text, opening a
result far down the search list can
[land near the footer](https://github.com/phynics/cast-iron/issues/1320).

## `main`

This page does not copy what `main` holds. Read it from the source:

- app version and unreleased changes: the first block of [`sources/changelog.toml`](../sources/changelog.toml)
- corpus pin: [`sources/corpus.toml`](../sources/corpus.toml)
- formats: `SCHEMA_VERSION` in `crates/schema/src/lib.rs`, `INDEX_FORMAT_VERSION` in `crates/search/src/lib.rs`
- full CI runs: [ci.yml on `main`](https://github.com/phynics/cast-iron/actions/workflows/ci.yml?query=branch%3Amain)
- deployments: [pages.yml](https://github.com/phynics/cast-iron/actions/workflows/pages.yml)
