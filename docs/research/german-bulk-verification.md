# Offline verification of the local German import

The [bulk pilot](https://github.com/phynics/cast-iron/issues/1459) uses the 32,349 English entries
in Cast Iron Data v1.2.10, Foundry PF1 v11.11 and pf1e-de 11.5.2. The generated files stay outside
Git. The [German source decisions](../decisions/2027-01-01-german-source-publication.md)
remain in force. No translation in this run has received editorial approval.

## Reconciliation

[Staging](german-stage.md) preserved all 10,436 top-level keys in 26 files. Joining the
[mapping ledger](german-mapping.md) to the stage by file and key produced one row per key,
with no translation digest mismatches. Among those keys 5,118 had a provisional match,
4,941 were unmatched, 192 conflicted and 185 were excluded. The separate 28,831 nested
rows include 222 additional provisional matches. These are fields and pages inside source
records, so adding the nested total to the number of German entries would overstate coverage.

The 5,340 provisional matches point to 5,243 English IDs. Multiple pages can contribute to
the same rule. The [converter](german-bulk-conversion.md) retained 5,339 units, including
214 anchored journal units. One item had neither a usable name nor a representable description.
Its English version remains available. The result contains 5,242 provisional records.
The 3,596 unresolved reference observations count occurrences, including repeats.

Two local conversions produced byte-identical editable trees and reconciliation reports
after the record-type checks. The reconciliation SHA-256 was
`e2c8f321e819ccbaac247aa2053dd150c3824b8fb563d8bdb15d30e574b4c337`.
The regenerated 2,998 spell and feat drafts matched the previous conversion. The separate
draft-only format 2 control verified with empty title and lookup indexes.

## Verification of the local pack

Two native format 3 compilations passed verification. A recursive comparison found all 334 files
byte-identical across the two compiled packs. The pack manifest
SHA-256 was `46baf0b52c09c3a8911f00647304c4d8da9bf84b927280cb85723bc96e432c71`.
An independent read-back matched the English manifest digest, enumerated the files and
checked every stored and decoded size and SHA-256. All 5,242 unique targets were provisional.
The reviewed title list and lookup map were empty. The provisional index had 9,660 distinct
lookup keys, including English and German names for the same Light ID.

The 334 files total 1,690,369 bytes with gzip retained, excluding browser storage overhead.
The largest decoded chunk was 14,904 bytes. The verifier counted 5,125 titles, 590 bodies,
214 sections and 939 display fields. These fields overlap within records. Title coverage
does not establish a complete translation of the rule.

## Research priorities

The English ledger lists 31,668 unresolved comparison units, including nested headings.
Review the 2,382 with Foundry leads first. Start with the 236 spell units and 212 feat
units, where the dedicated converter already checks mechanics, then inspect the 697 item
and 645 class option leads by printing. A cross-pack name alone cannot resolve a variant.

The remaining 29,286 units are candidates for German PRD research. Start with the six spell
units, then sample the 3,240 feat units by book using the [feat study](german-feat-gaps.md).
For the largest groups (13,329 rule units, 6,783 items and 3,721 creatures), verify source
coverage and printing on small samples before designing an importer. These counts measure
English gaps and say nothing about how many the German PRD can fill. Check source permissions
separately before distributing any translations.

## Compatibility

The reader verification used an original two-entry fixture with both legacy formats.
Recompiling with the integrated tool produced the same bytes as the pre-format-3 compiler
for formats 1 and 2. The current verifiers also accepted both old packs. A separate format 3
fixture returned the provisional names only in its provisional lookup index.

## Default downloads

The integrated v2 reader at e7832c9d and the converter merge at e5cdc4ee have the same
app and library sources. The site and Prepared HTML builds used app 1.9.0 and the
English manifest with SHA-256
`56bf653f08157db658e45b4e18f6850e229ff32fcf3206c5cfb76bf94fa8f104`.
The built manifest matched the compiler output byte for byte. Enumerating all paths
and hashes under `dist/content` yielded exactly that manifest and its 290 files.
The 39,621,499-byte library and largest file (29,597,327 bytes) passed the budget.
Site WASM measured 5,884,174 bytes under the v2 report-only policy.

Prepared HTML measured 60,976,222 bytes. All 294 embedded blocks matched the expected
IDs and SHA-256 hashes after base64 decoding. These were the same 291 English library
inputs plus the single-file build's own WASM, changelog and crate licenses. Neither
library carried a local German pack.

## Local checks

The original Python fixtures passed for staging (5), mapping (11) and conversion (9).
The converter tests include the wrong-pack rejection and mutations of both reciprocal
record kinds. The mapping tests independently alter the digest and heading metadata.

## Full-pack offline benchmark

A temporary Playwright spec (`bench.spec.ts`, Chromium 159.0.8154.6 on Linux) installed
English in a fresh context, waited for Home and service worker control, then disabled
network access and configured the test server to refuse connections. The reader installed
all 334 pack files locally. Preview started off and the Light entry stayed in English.
After enabling preview and reloading offline, both language queries found the same
`ref/spell/light` link. Its entry showed the German title and a provisional label.

The test flipped one byte in the provisional lookup file and attempted to replace the pack.
The reader rejected the selection. After reload, preview was still enabled and the previous
German title remained visible. Turning preview off restored the English heading. The server
logged one refused service worker update request and no library or translation requests.
This exercises rejection before activation. It does not simulate power loss during a write.

| Phase | Elapsed ms | Peak sampled renderer RSS (KiB) |
| --- | ---: | ---: |
| English installation | 6,174 | 350,344 |
| English lookup before import | 282.5 | 384,596 |
| Additional local pack installation | 4,002 | 494,472 |
| English lookup with preview enabled | 271 | 437,020 |
| German lookup with preview enabled | 171.5 | 457,732 |

Each installation ran once. Pack timing starts at file selection and ends after confirmation
when Settings selects the pack. Each lookup started at idle Home and ended when the spell
results and expected link were visible. The table reports the median of ten attempts after
discarding one warm-up for each query. The two queries produce different result sets.
These measurements include routing, rendering and automation overhead on a shared host.
They do not establish a speed improvement.

The benchmark sampled renderer processes through Chromium DevTools about every 50 ms and
summed their Linux VmRSS values. Lookup peaks include the return to Home and the warm-up.
Shared pages can count twice and short peaks can be missed. Browser and GPU processes are
excluded. The full-pack measurements cover desktop Chromium only.
