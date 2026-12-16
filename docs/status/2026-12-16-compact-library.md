---
title: "Schema 9 and search index 3 on corpus v0.1.76"
date: 2026-12-16
kind: record
---

# Schema 9 and search index 3 on corpus v0.1.76, 2026-12-16

Local comparison of the [released schema 8 site](2026-12-16-release-cb61e55-corpus-v0-1-76.md)
(`v631fb27ad45a5bc2`) and schema 9 (`v2d7874104b8baf63`). Both use the same corpus.
These measurements cover the library separately from the application.

| File | Released decoded bytes | New decoded bytes | Released gzip bytes | New gzip bytes |
| --- | ---: | ---: | ---: | ---: |
| Catalog | 5,135,266 | 1,955,634 | 591,851 | 555,449 |
| Spell lists | 756,663 | 497,244 | 150,356 | 139,784 |
| Search | 68,852,889 | 29,494,150 | 20,197,074 | 16,030,140 |

The download including the manifest falls from 44,664,161 to 40,450,252 bytes.
The library and largest decoded file budgets allow 5% growth rounded up to 10,000 bytes.

Two clean compiles produced identical files. The SHA-256 of the sorted `sha256sum` listing
under `generated/` was `a2645c8325eac38f7a8dfb002a333131e75aba6361ef8ef07179586fb0bd97f3`.
Both versions round-tripped all 31,772 entries across 247 shards byte for byte. The published
ID list retained all 42,145 IDs with no additions. Expanding the catalog and the 242 spell
facts reproduced the released catalog and lists, including all 3,030 spell details.

The site build produced shell `623f0188203610c1`. Its WASM is 2,817,257 bytes,
39,870 bytes larger than the released binary. The new shell carries the schema 8 JSON
and index 2 readers along with the schema 9 decoders. The publication screen found
zero issues and 1,705 named-material entries. This is a structural screen only.

## Local upgrade

Chromium and Linux WebKit each used a fresh browser context on one origin at
`/cast-iron/`. After installing the previous Pages artifact and starring Fireball,
the old shell refused the new schema without fetching any new library files. Reload
app activated the new shell. With the browser offline and the old library still
active, the star, the Wizard level 3 spell row and the first Fireball search result
matched the originals. After manual download and activation of schema 9, an offline
reload preserved all three, including the snippet. No page errors or HTTP errors
were observed. The initial probe expected a different version warning and was
corrected to check the actual released wording. No physical device was involved.
