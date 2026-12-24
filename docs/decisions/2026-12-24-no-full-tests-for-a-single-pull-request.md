---
title: "No full tests for a single pull request"
date: 2026-12-24
status: current
superseded_by: []
issues: []
prs: [1035]
area: process
---

# No full tests for a single pull request, 2026-12-24

The owner's rule: a pull request does not need the full tests. Only a substantial change gets them, and several changes can share one run. The rules in use are in `AGENTS.md`, "Test scope".

- **No full CI run on a branch before a merge.** This ends the exception that the rules of [2026-11-17](2026-11-17-test-scope-owner-rules-of-2026-11-17.md) and [2026-12-23](2026-12-23-full-tests-only-before-a-release-or-after-a-substantial-change.md) kept for CI configuration, the toolchain, install, storage and offline code, and format versions. Such a change merges after a review, the `Rust checks` and its one local spec, like any other.
- **Those changes are still substantial.** After the merge they get a full run on `main`, one for all of them when several merge close together.
- **A fix for a failed run needs no run of its own.** The next shared run, or the run before the release, covers it.
- **Unchanged:** a promotion needs a green full run on the exact commit, so a fault that only the browser tests find stays on `main` and does not reach readers.
- **`scripts/merge-pr.py` no longer sorts files.** It still followed the table of before 2026-11-17 and asked for a full run for almost every change. It now checks the head, the state and the `Rust checks` of the pull request.
