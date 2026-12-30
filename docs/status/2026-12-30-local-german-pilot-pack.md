---
title: "Local German pilot pack verification"
date: 2026-12-30
kind: record
---

# Local German pilot pack verification

The [v2 pilot](https://github.com/phynics/cast-iron/issues/1385) used the corrected
#1384 drafts from Foundry PF1 v11.11 and pf1e-de 11.5.2 against Cast Iron Data
v1.2.2. The English library was `v7015913f8a1a8100`, schema 11, with 32,254
entries. Its manifest SHA-256 was
`67097f5fb83c8fc61ae2699543230d758c77caa319ad8c84d1b90014db4f32e6`.

| Core target | Attempted | Draft titles | Draft bodies | Draft display fields | Usable records |
|---|---:|---:|---:|---:|---:|
| Spells | 20 | 20 | 2 | 7 | 0 |
| Feats | 10 | 9 | 2 | 2 | 0 |

One feat mapping was withheld for a title collision. The conversion report has
35 unresolved reference occurrences across 18 records. Thirteen spells account
for 27 occurrences and five feats for eight. The signed-dice fix produced the
same editable bytes when rerun against the corrected #1384 pilot. The 29 real
records remain local drafts with rights pending. The linked table is an original
reviewed fixture that targets a canonical heading in an English-only entry.

Two builds from the corrected editable directories produced identical files.
The native reader verified both manifests and every stored and decoded file.
Neither title sidecar has a hit for the real drafts. The installed footprint
is 4,670 bytes including the manifest and the uncompressed sidecars.

| Typed chunk | Records | Stored bytes | Decoded bytes |
|---|---:|---:|---:|
| `entries-000000.json.gz` | 16 | 2,211 | 8,724 |
| `entries-000001.json.gz` | 13 | 1,205 | 5,720 |
| Total | 29 | 3,416 | 14,444 |

The two pilot manifests have SHA-256
`d79a33989665629239c4f34bd66d299708d037f6ebb379aa9103f96356eabc03`.
The largest decoded chunk is 8,724 bytes. Installed size assumes the gzip
files are retained and excludes filesystem or browser storage overhead.

The nine Python converter tests passed with PyYAML present. `cargo xtask check`
passed with the pinned corpus present. Its original German and Japanese
fixtures proved usable lookup and the linked table, and exercised rejection of
corrupt data, an incomplete inventory, an incompatible base and a malformed
lookup. The stale fixture stayed ineligible. The initial native attempts
caught a mismatched assertion type and a fixture comparison that treated an
omitted optional anchor differently from a serialized null. Both assertions
were corrected and the full check passed on rerun.

The [reproduction procedure](../research/foundry-german-conversion.md#compile-and-verify-the-chunked-pilot)
covers the separate comparison of the default site and Prepared builds. The
[issue](https://github.com/phynics/cast-iron/issues/1385) records acceptance
evidence. Local verification, branch CI and publication are separate.
