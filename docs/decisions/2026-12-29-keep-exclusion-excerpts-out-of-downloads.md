---
title: "Keep exclusion excerpts out of downloads"
date: 2026-12-29
status: current
superseded_by: []
issues: [1352]
prs: []
area: licensing
---

# Keep exclusion excerpts out of downloads, 2026-12-29

The exclusion ledger sometimes quotes the very passage it excludes. A hidden
table still ships that text in both downloads. This changes the
[earlier decision](2026-12-23-the-legal-page-gives-plain-exclusion-reasons.md)
only for the recorded text in the app. The public groups and counts stay.

The compiler keeps the original reasons in the local reports. The pinned
ledger remains the evidence for an individual path. In the published report
each reason comes from a [reviewed list](../../sources/coverage-reasons.tsv)
or a fixed fallback. Paths, counts, resolved entries and the input digest
stay intact. Both downloads pass the same check on the published report.
