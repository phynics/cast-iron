---
title: "Search index v3 compact postings"
date: 2026-12-16
status: current
superseded_by: []
issues: [791]
prs: []
area: search
---

# Search index v3 compact postings, 2026-12-16

Index format 3 packs the three field-presence bits into the low bits of each document delta.
Only nonzero title, alias, and body term frequencies follow the packed delta. This avoids
writing zero frequencies for the common body-only posting while retaining the same ranking data.
The reader for the current format rejects other versions. During the schema 9 transition, callers
may explicitly select `SearchIndex::from_legacy_v2_bytes` for an installed version 2 index; the
current decoder does not silently accept it.

This is one part of issue #791. V3's eventual interned metadata and compact preview representation
remain part of that issue's implementation and must preserve search behavior before adoption.
