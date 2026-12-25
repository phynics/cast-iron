---
title: "The search index is read as a stream"
date: 2026-12-25
status: current
superseded_by: []
issues: [1091]
prs: []
area: search
---

# The search index is read as a stream, 2026-12-25

Refs [#1091](https://github.com/phynics/cast-iron/issues/1091). This replaces how the file is read in [The search index loads in steps](2026-12-24-the-search-index-loads-in-steps.md). The steps, the format and the checks stay.

- **The decoded file is never whole in memory.** One call used to decode all of `search.bin` (about 30 MB) before the first step. The browser now decodes it as a stream, and each step takes the bytes of its section. The ranges of the steps follow each other to the end of the file, so nothing has to be read twice (`IndexLoader::wants`).
- **The page gets a turn every 24 ms** while the browser decodes, so a tap waits for less.
- **The checksum still counts.** The browser compares the gzip checksum only at the end of the file. The load reads to the end before it gives the index out, so a damaged or cut file is still an error.
- **Old browsers do not change.** Without `DecompressionStream` the file is decoded whole, as before.

Measured alone against `main`, on a simulated slow phone (Chrome at a quarter of the processor speed, six cold starts each): the longest block at the start goes from 711 ms to 376 ms, and the time that the page is blocked from 2.07 s to 1.67 s. The highest memory of the page process at the start goes from 293 MB to 258 MB (one run). Search is ready only 0.1 s sooner, 3.48 s instead of 3.58 s. No real phone was used.
