---
title: "Keep both German sources out of public language packs pending provenance review"
date: 2027-01-01
status: current
superseded_by: []
issues: [1223, 1438]
prs: []
area: licensing
---

# Keep both German sources out of public language packs pending provenance review

**Foundry German 11.5.2** stays local. The release includes a license text, but the
evidence does not identify which contributors or publishers supplied each set of
translations and which grants and notices cover those fields. Keep the existing 29
drafts inactive. This hold includes bilingual lookup tables derived from the module.

**German PRD** stays a research reference. Its mechanics designation is promising.
We still need edition-specific notices and clarification of how the withdrawal
language applies to retained offline copies. A gap in Foundry coverage does not
change this decision. A German PRD match cannot clear wording taken from Foundry.

Matching an English ID and approving a translation for public use are separate
decisions. Keep source files, generated mappings and draft packs outside Git.
Use original fixtures for public development and CI. Keep English available
where a record is missing, ineligible or stale.

Revisit each source separately with the [evidence checklist and draft requests](../research/german-source-review.md).
Record a superseding decision for the exact snapshot and fields cleared, including
any exclusions. Partial clearance leaves everything outside that scope on hold.
