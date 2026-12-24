---
title: "The reference limit of a search works in both directions"
date: 2026-12-24
status: current
superseded_by: []
issues: [1012]
prs: [1022]
area: ui
---

# The reference limit of a search works in both directions, 2026-12-24

The owner chose the new reference panels in #1012: a kind with more than about 12 names is one row that opens
a search limited to those entries. The issue describes the limit for `Mentioned in` only.

1. **`Refers to` has long kinds too.** In corpus v0.1.86, 1,229 entries link to more than 12 entries of one
   kind; the page of the domains names 462 deities. So a search address has one of two pairs: `mentions=<id>`
   or `mentioned-in=<id>`.
2. **Inactive books.** The number on the entry must be the number of results, so both panels now count the
   entries of active books only. Before, they listed every entry. The results page still offers the matches in
   inactive books.
3. **The link to a section.** `at {heading}` stood beside single rows. Only 16 entries have such references, and
   most of these come from kinds that are now one row. One line, `Sections of this page`, holds each heading
   once. It no longer says which entry links to which heading.
4. **Recent searches** leave out a search with this limit. A scope always has one kind and cannot hold the
   limit, and a later library may lack the entry.
