---
title: "The filter lists come after the index"
date: 2026-12-25
status: current
superseded_by: []
issues: [1091]
prs: []
area: search
---

# The filter lists come after the index, 2026-12-25

Refs [#1091](https://github.com/phynics/cast-iron/issues/1091).

- The lists behind the filter chips and their counts used to be built before the search index was ready. The first suggestions do not use them, so they held up the first search for nothing.
- `SearchIndex::configure` now only drops the old lists. `warm_filter_lists` builds them in a task of their own right after the index is ready.
- A results page or a filter that comes before that task builds the lists itself, once. Such a page waits for them as every page did before.

Measured on a simulated slow phone (Chrome at a quarter of the processor speed, five cold starts each, on top of the index stream of #1119): search is ready after 3.30 s instead of 3.51 s. The longest block at the start does not change. No real phone was used.
