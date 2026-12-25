# Status

Updated 2026-12-25. This page says what readers have now. The history is a log with one file per entry in [`docs/status/`](status/README.md). Decisions are in [`docs/decisions/`](decisions/README.md). Open work is in [GitHub Issues](https://github.com/phynics/cast-iron/issues).

Only the pull request that records a release edits this page ([releasing.md](releasing.md)).

## Live release

| | |
|---|---|
| Version | [`v1.4.0`](https://github.com/phynics/cast-iron/releases/tag/v1.4.0), published 2026-12-25 |
| Commit | `3c2b917f2b7ae7b50432b3af4ebbcea120e60276`, the tip of `release` |
| Corpus | `phynics/cast-iron-data` tag `v0.1.90`, corpus format 4 |
| Content version | `va9505210424737a4` |
| Library | 32,239 entries, 445 publications, 445 books |
| Formats | `SCHEMA_VERSION` 11, `INDEX_FORMAT_VERSION` 3 |
| Checks | [Release entry](status/2026-12-25-release-1-4-0.md): CI, Pages, update and live checks |

Not checked: a physical iPhone and Safari on macOS.

## `main`

This page does not copy what `main` holds. Read it from the source:

- app version and unreleased changes: the first block of [`sources/changelog.toml`](../sources/changelog.toml)
- corpus pin: [`sources/corpus.toml`](../sources/corpus.toml)
- formats: `SCHEMA_VERSION` in `crates/schema/src/lib.rs`, `INDEX_FORMAT_VERSION` in `crates/search/src/lib.rs`
- full CI runs: [ci.yml on `main`](https://github.com/phynics/cast-iron/actions/workflows/ci.yml?query=branch%3Amain)
- deployments: [pages.yml](https://github.com/phynics/cast-iron/actions/workflows/pages.yml)
