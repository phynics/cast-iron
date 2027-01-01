---
title: "Provisional translations require an explicit local preview"
date: 2027-01-01
status: proposed
superseded_by: []
issues: [1457, 1458]
prs: []
area: content
---

# Provisional translations require an explicit local preview

Bulk conversion can produce readable typed overlays before editorial review catches up.
Allow the converter to mark a uniquely resolved overlay provisional after checking its target,
edition and supported fields. Keep ambiguous mappings in the converter's reconciliation report
until someone can resolve them. A current English digest binds the overlay to the entry the
converter inspected. Editorial equivalence and redistribution clearance remain separate decisions.

Give preview-capable packs a new local-only format and scope so existing readers fail closed.
Verify the provisional title data independently from reviewed title data so the default reader
can retain reviewed search behavior and explicit preview can add provisional hits. Retain the
original formats for reviewed packs and preserve English IDs and mechanics in both modes.

See the [format and verifier contract](../language-pack-format.md#compiled-format-3-local-provisional-preview).
