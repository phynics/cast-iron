---
title: "One library upgrade for compact browsing, spell lists and search"
date: 2026-12-16
status: current
superseded_by: []
issues: [183, 264, 791, 796]
prs: []
area: content
---

# One library upgrade for browsing, spell lists and search, 2026-12-16

Schema 9 changes all three files together so a reader downloads the new library once.
An older shell refuses this schema before download. The new shell selects the reader
from the installed manifest and continues to read schema 8 until the replacement passes
verification. An index with the wrong version for its schema fails decoding.

## Catalog and lists

The first line of `catalog.bin` is JSON so the publication screen can read the sources
without decoding every entry. Postcard rows refer to shared kinds, shards and books.
The client expands one row at a time. It still checks ordering and membership invariants
at startup. A file hash proves identity but cannot establish those invariants.

The lazy spell lists share a dictionary for schools, casting times and saves. Every gist
remains intact. The reader expands these references only when it needs the lists.

## Offline tradeoffs

The [search index](2026-12-16-search-index-v3-postings.md) stores lossless excerpts.
Coverage, legacy aliases and search remain available immediately after installation.
Fetching rarely used files on first visit would make those routes fail offline.
Keeping one copy of each compressed file also preserves the existing verification and
recovery paths. The largest decoded file still matters for peak memory during startup.
