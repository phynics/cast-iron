---
title: "CI: the caches of closed pull requests are deleted once a day"
date: 2026-12-25
status: current
superseded_by: []
issues: [1138]
prs: []
area: process
---

# CI: the caches of closed pull requests are deleted once a day, 2026-12-25

Refs [#1138](https://github.com/phynics/cast-iron/issues/1138). This replaces the point "The caches of a pull request are deleted when it closes" in "CI: the size budget is its own job, and the Rust cache saves only successful jobs". The rest of that entry stands.

The first run of `.github/workflows/pr-cache-cleanup.yml` did not start: GitHub blocks `pull_request_target` on public repositories unless a policy allows it. That block protects a repository from a token that can write in the hands of a fork, so it stays. The workflow now runs from `main` each day, and by hand. It reads the state of each pull request that has a cache and deletes the caches of the closed ones. So it also finds the caches of forks, those from before the workflow, and those that a run saved after its pull request closed. It checks out no code.
