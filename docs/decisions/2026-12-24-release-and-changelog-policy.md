---
title: "Release and changelog policy after v1"
date: 2026-12-24
status: proposed
superseded_by: []
issues: [1030]
prs: [1034]
area: releases
---

# Release and changelog policy after v1, 2026-12-24

Refs [#1030](https://github.com/phynics/cast-iron/issues/1030). The rules are in [releasing.md](../releasing.md). The evidence is in the [audit](../research/release-process-audit-2026-12-24.md). This entry holds the reasons, and it is a proposal until the owner agrees.

Before v1 a release was a commit for a small table of readers. Now a reader sees a number and a list of changes, and may skip releases.

- **The number says whether a release can be taken back.** The second number rises for a feature, and also when a stored format rises, because an older app cannot read the newer data. The third number is for everything that can be reverted. The first stays the owner's decision, as [#1011](https://github.com/phynics/cast-iron/issues/1011) set.
- **The pull request that makes the change writes the line.** Its author knows what a reader will see. A pull request without a line says so, which gives a reviewer, and later a CI step, something to check. Rejected: writing the notes at release time from the merge list, which loses the reader's view; and one file per note, which adds files but leaves the same branches in conflict over `sources/size-budget.toml`.
- **The changelog is the only text about changes.** The GitHub release copies it. The release entry holds evidence only. Three texts for v1.0.0 had already drifted apart.
- **A note says when it needs the library update.** A compiler change can alter the library under the same corpus tag. The app then offers a download without notes, as the [decision on release notes](2026-12-23-release-notes-travel-with-the-files-they-describe.md) accepts, so the app note must carry the reason.
- **No document copies what a file on `main` says.** `docs/status.md` gave a wrong content version for `main` nine hours after it was written. It now describes the live release only.
- **A corpus pin has no status entry.** Many pins never reach readers on their own. The pull request holds the checks, and the release entry links it. This replaces the pin entries of [one file per decision and per status entry](2026-11-17-one-file-per-decision-and-status-entry.md).
- **At most one planned release a week.** Each changed library is a full download of about 39 MB. Urgent fixes do not wait.
- **An urgent fix can start from `release`.** Otherwise it brings along everything on `main`, or waits for it. The released commit still becomes part of `main` through a merge commit, so `release` stays an ancestor of `main` and moves only forward. The promotion script first has to accept the full run of that commit, which cannot run under the name `main`.
- **Full CI runs belong to releases, not to pull requests.** The owner's rule of 2026-12-24: no pull request needs a full run on its branch before it merges. One run on `main` covers one or more substantial changes, and a promotion needs a green run on its exact commit. An urgent fix keeps to this: it merges like any other, and its one run is the promotion run.
