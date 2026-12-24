---
title: "Full tests only before a release or after a substantial change"
date: 2026-12-23
status: partly-superseded
superseded_by: ["2026-12-24-no-full-tests-for-a-single-pull-request"]
issues: []
prs: [999]
area: process
---

# Full tests only before a release or after a substantial change, 2026-12-23

The owner's rule replaces one point of the [rules of 2026-11-17](2026-11-17-test-scope-owner-rules-of-2026-11-17.md): a full CI run no longer follows each batch of merges.

- **One full run on `main` before a release.** Promotion needs it on the exact commit. All changes since the last release share it.
- **One full run after a substantial change:** a large rework, or a change that already asks for a run on its branch (CI configuration, the toolchain, install, storage and offline code, a format version).
- **No full run for an ordinary pull request or batch**, on its branch or after its merge. It merges after a review and the required `Rust checks`, with at most one local spec.

A regression that only the browser suite finds can now stay on `main` until the next release run. It cannot reach readers, because promotion needs a green run.
