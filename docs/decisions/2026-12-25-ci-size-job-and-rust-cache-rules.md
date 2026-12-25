---
title: "CI: the size budget is its own job, and the Rust cache saves only successful jobs"
date: 2026-12-25
status: partly-superseded
superseded_by: ["2026-12-25-pull-request-caches-are-deleted-once-a-day"]
issues: [1138]
prs: []
area: process
---

# CI: the size budget is its own job, and the Rust cache saves only successful jobs, 2026-12-25

Refs [#1138](https://github.com/phynics/cast-iron/issues/1138). This replaces `cache-on-failure: true` in "CI browser shards and early cache saves", and the sentence about the shared `site` cache in "CI caching and parallel browser jobs". The rest of both entries stands.

- **The size budget is a job after the site job.** As a step of the site job it stopped every browser job: in runs 50464781495, 50575100844 and 51608630966 a WASM file a few hundred or thousand bytes over the limit gave no browser result at all. The job still fails the run. `scripts/promote-release.py` requires it for a commit whose `ci.yml` defines it. An older commit, such as an urgent fix on an older release, checked the sizes in its site job.
- **`Swatinem/rust-cache` has `cache-on-failure: false`.** A cancelled run saved a half-built cache of 295 MB instead of 415 MB (run 51606854171), and the next run of that pull request compiled the missing crates again. A failed job now saves nothing, also when the failure came after a complete build. Trunk, its tools and the pinned corpus still save early with `actions/cache/save`. `Rust checks` has a limit of 15 minutes, because a job that the limit cuts saves no cache for the next one.
- **The caches of a pull request are deleted when it closes.** Only that pull request can read them, and they took 5.4 GB of the 10 GB that all caches share. `.github/workflows/pr-cache-cleanup.yml` runs on `pull_request_target`, so it can also delete for a fork. It has `actions: write` and nothing else, and it checks out and runs nothing of the pull request. A run that is still going when the pull request closes can save an entry after the deletion; GitHub evicts it later.
- **The setup action sets `CARGO_TERM_COLOR`.** The Rust cache key includes the variables that start with `CARGO`. `ci.yml` set this one and `pages.yml` did not, so a release build never read the cache of the CI site job, although both use the key `site`. The shared action sets it before the cache step, so the workflows cannot differ. A variable of this kind belongs there, not in one workflow.
- **`Swatinem/rust-cache` is pinned to a commit.** It is the only third-party action, and it writes files that the released app is built from. A tag can move. Nothing updates the pin by itself (Dependabot stays off), so a new version is a deliberate change.
