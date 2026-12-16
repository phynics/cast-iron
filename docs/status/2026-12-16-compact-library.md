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

The site build produced shell `e600d6d77240a675`. Its WASM is 2,816,709 bytes,
39,322 bytes larger than the released binary. The new shell carries the schema 8 JSON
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

## Phone-class comparison

Chromium 156 on Linux, AMD Ryzen 3 PRO 3200G, 390 × 844 with touch and 4× CPU throttling.
Install and manual Verify ran once per build, released site first. Each used a fresh profile
on localhost. After installation the browser went offline and the server stopped. Five
reloads per profile started on Home. The launch rows below are medians. Diagnostics
measures the catalog read including validation and decoding. The index-ready time runs
from navigation until Home reports a ready index. Entry and search timings start after
that preload and end two animation frames after the target appears.

| Measurement | Released schema 8 | Schema 9 at `2d655246` |
| --- | ---: | ---: |
| Download click through Home | 10,154 ms | 9,048 ms |
| Manual Verify | 3,985 ms | 3,452 ms |
| Catalog read | 225 ms | 126 ms |
| Index read | 1,500 ms | 1,100 ms |
| Index decode | 423 ms | 384 ms |
| Home index ready | 3,432 ms | 2,939 ms |
| First Fireball entry | 330 ms | 477 ms |
| First `grapple` search | 1,261 ms | 1,295 ms |
| WASM linear memory at first results | 183,238,656 bytes | 83,951,616 bytes |

All ten trials reported offline and showed the same three visible snippet texts and titles.
WASM linear memory records the high-water allocation through this journey. It excludes
browser memory. First entry and search medians rose, with overlapping ranges (228–523
versus 318–552 ms for entry and 930–1,363 versus 909–1,577 ms for search). The host
had other work running. These are local observations, with no claim of a query speedup.

An earlier three-run comparison after adding excerpt validation measured 580 versus
640 ms for decode. The combined build avoids constructing the filter lists twice and
handles the most frequent one- and two-byte codes directly. Its five decode samples
were 384, 356, 358, 524 and 493 ms against 405, 432, 422, 431 and 423 ms on release.
The last two were slower. A physical phone could produce different results.
