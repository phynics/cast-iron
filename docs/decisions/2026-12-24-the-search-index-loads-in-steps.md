---
title: "The search index loads in steps, from outside the WASM memory"
date: 2026-12-24
status: partly-superseded
superseded_by: ["2026-12-25-the-search-index-is-read-as-a-stream"]
issues: [1026]
prs: []
area: search
---

# The search index loads in steps, from outside the WASM memory, 2026-12-24

Refs [#1026](https://github.com/phynics/cast-iron/issues/1026). The format of [the index](2026-12-16-search-index-v3-postings.md) does not change.

- **Memory.** The decoded `search.bin` (29 MB) used to be copied into WASM memory as a whole, and its two large byte strings, the postings and the text codes, were copied out of it again. WASM memory never shrinks. The file now stays a `Uint8Array` in the browser, each step copies in one section, and the two byte strings keep the buffer of their section. A browser without `DecompressionStream` still decodes the file inside WASM memory first, so there only the pauses help.
- **Pauses.** The decode was one task on the main thread, right after Home has painted. `IndexLoader` (`crates/search/src/store.rs`) does the metadata, the postings, the text and then the check of the text in parts of 2 MB, and the client lets the browser run between two steps. No check is left out: the index goes to a caller only when all of them have passed.
- **One decoder.** `SearchIndex::from_bytes` runs the same steps, so the tests on corrupt and cut-off files cover the client, for the format of installed schema 8 libraries too.
- **One load.** With pauses, a second screen can ask while the first load runs. `Library::search_index` hands both the same load, which has its own task, so closing Quick search does not start it again. After a failure the next caller tries again.
