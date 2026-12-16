---
title: "Search index v3 interned metadata and compact postings"
date: 2026-12-16
status: current
superseded_by: []
issues: [791]
prs: []
area: search
---

# Search index v3 compact metadata and postings, 2026-12-16

Index format 3 packs the three field-presence bits into the low bits of each document delta.
Only nonzero title, alias, and body term frequencies follow the packed delta. This avoids
writing zero frequencies for the common body-only posting while retaining the same ranking data.
Repeated `kind`, `source`, and facet strings use one sorted string table with `u16` references in
the v3 wire format. The reader interns these values into shared `Arc<str>` allocations for runtime
documents; v2 is decoded through its original, non-interned wire shape.
The reader for the current format rejects other versions. During the schema 9 transition, callers
may explicitly select `SearchIndex::from_legacy_v2_bytes` for an installed version 2 index; the
current decoder does not silently accept it.

V2-decoded indices retain their version when re-encoded, so their legacy postings are never labeled
as v3. This decision covers metadata interning and compact postings. Compact preview storage is
implemented separately under issue #791.

The stored text uses a separate dictionary ordered by descending frequency, with spelling
as the tie breaker. Each document has a range of variable-length word IDs. Empty tokens
preserve repeated spaces and all other whitespace stays inside the token. This preserves
the previous text cap, phrase matching and snippet context. Queries expand the documents
they inspect, so broad phrase queries can spend more CPU than a direct string lookup.

Keep decoding in the existing WASM instance for now. A separate worker would require
another runtime and a message boundary for queries, book filters and snippets. It could
improve responsiveness during decode, but the extra memory and synchronization costs
need a separate comparison. This change measures the single-instance path only.
