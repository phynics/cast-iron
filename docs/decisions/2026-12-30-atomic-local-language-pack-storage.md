---
title: "Store one optional verified language pack with its selection"
date: 2026-12-30
status: proposed
superseded_by: []
issues: [1223, 1399]
prs: []
area: content
---

# Store one optional verified language pack with its selection

The format 2 local pilot uses an explicit multi-file picker for the contents of one pack folder.
This keeps local import independent of browser-specific directory pickers and leaves room for
a separate distribution and trust decision.

Keep one optional pack per installed site. Store the original bytes, including the gzip chunks,
and its selection in one IndexedDB record. Verify all files before attempting to replace that
record. One transaction makes the preference and files durable together. The verifier checks
the stored snapshot again when the Reader starts and binds it to that Reader's English manifest.
The English installer retains the exact fetched manifest bytes when activating a library.
An explicit refresh can adopt different manifest bytes for the same verified library files.
Stage the new manifest alongside the original, read it back, and switch its pointer in
IndexedDB only after validation. Preserve the original for readers whose refresh did not
commit and for recovery when the staged manifest is missing. Daily checks cannot switch
this pointer.

Keeping the pack and preference together avoids a staged pack cache and cleanup pass for the pilot, at the cost of loading the whole
optional pack for verification. English remains available throughout.

See the [installed site and reader API](../language-pack-format.md#installed-site-and-reader-api).
