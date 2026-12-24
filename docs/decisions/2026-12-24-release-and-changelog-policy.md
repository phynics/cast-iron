---
title: "Release and changelog policy after v1"
date: 2026-12-24
status: current
superseded_by: []
issues: [1030]
prs: [1034]
area: releases
---

# Release and changelog policy after v1, 2026-12-24

Refs [#1030](https://github.com/phynics/cast-iron/issues/1030). The rules are in [releasing.md](../releasing.md). The evidence is in the [audit](../research/release-process-audit-2026-12-24.md). This entry holds the reasons. The owner agreed on 2026-12-24 to all of the proposal except a limit on how often to release.

**Some of it waits for a second pull request,** because this one changes documents only: the CI step that checks the changelog line, the end of the daily run, a promotion script that accepts a full run on any branch, and the marks on four notes of 1.1.0. Until that one merges, the reviewer checks the line, the daily run can cancel another run on `main`, and an urgent fix can ship only with the rest of `main`. The new corpus tag for 1.1.0 is a change in `cast-iron-data`, with a pull request of its own for the pin.

Before v1 a release was a commit for a small table of readers. Now a reader sees a number and a list of changes, and may skip releases.

- **The number says whether a release can be taken back.** The second number rises for a feature, and also when a stored format rises, because an older app cannot read the newer data. The third number is for everything that can be reverted. The first stays the owner's decision, as [#1011](https://github.com/phynics/cast-iron/issues/1011) set.
- **The pull request that makes the change writes the line.** Its author knows what a reader will see. A pull request without a line says so, which gives a reviewer and the CI step something to check. Rejected: writing the notes at release time from the merge list, which loses the reader's view; and one file per note, which adds files but leaves the same branches in conflict over `sources/size-budget.toml`.
- **The changelog is the only text about changes.** The GitHub release copies it. The release entry holds evidence only. Three texts for v1.0.0 had already drifted apart.
- **A note says when it needs the library update.** A compiler change can alter the library under the same corpus tag. The app then offers a download without notes, as the [decision on release notes](2026-12-23-release-notes-travel-with-the-files-they-describe.md) accepts, so the app note must carry the reason.
- **No document copies what a file on `main` says.** `docs/status.md` gave a wrong content version for `main` nine hours after it was written. It now describes the live release only.
- **A corpus pin has no status entry.** Many pins never reach readers on their own. The pull request holds the checks, and the release entry links it. This replaces the pin entries of [one file per decision and per status entry](2026-11-17-one-file-per-decision-and-status-entry.md).
- **No limit on how often to release.** The proposal was one planned release a week, with corpus pins waiting for it. The owner declined it for this early stage. A corpus pin can ship on its own.
- **An urgent fix can start from `release`.** Otherwise it brings along everything on `main`, or waits for it. The released commit still becomes part of `main` through a merge commit, so `release` stays an ancestor of `main` and moves only forward. The full run of that commit cannot run under the name `main`, so the promotion script has to accept a run on any branch.
- **An urgent fix keeps to the [test rule](2026-12-24-no-full-tests-for-a-single-pull-request.md).** It merges like any other pull request. Its one full run is the run that every promotion needs.
- **No daily CI run.** The test rule asks for a full run only before a release or after a substantial change, and five of the seven daily runs from 17 to 23 December repeated a commit that was already green. This replaces the daily run of [the CI scope](2026-11-05-ci-scope-rust-checks-on-pull-requests-the-full-pipeline-daily.md).
- **1.1.0 ships with a new corpus tag, and its app notes name the library update.** The library built on `main` differs from the live one, but has the same tag. A new tag gives the download its own number, date and notes. The four app notes that need it will say so, because a reader can update the app alone.
- **GitHub protects `release` and the `v*` tags.** Two rulesets, set on 2026-12-24, forbid force pushes and deletion on `release`, and moving or deleting a `v*` tag. Nobody can bypass them, so a wrong tag needs a new version.
- **Corpus tags keep counting `v0.1.N`.** Settings shows them beside the app version. A second scheme would say nothing more to a reader.
