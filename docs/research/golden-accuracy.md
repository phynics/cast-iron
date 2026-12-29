# Check the Golden Release catalog

Use this procedure for [#1346](https://github.com/phynics/cast-iron/issues/1346).
Keep the [candidate record](https://github.com/phynics/cast-iron/issues/1350) with the results.
The catalog can change while notices and editorial sources are under review.

## Check the files before sampling

Verify the downloads against their published checksums. Unpack both archives. Run the
following commands from the matching app checkout, supplying the two paths from the archives.
Use the pinned Rust toolchain with the Cargo dependencies available locally. The script
calls `cargo xtask decode-catalog` to validate the binary catalog with the client reader.

```sh
python3 -I scripts/golden-accuracy.py "$site/content" > site.json
python3 -I scripts/golden-accuracy.py "$prepared_html" > prepared.json
cmp site.json prepared.json
```

The script checks the manifest hashes of the files it reads. It counts unique IDs in the
entry shards, matches each ID, shard, kind and source list to the catalog, checks the
manifest count, and reconciles counts by kind and publication with the coverage report.
Each entry counts once per distinct book. If repeated citations inflate a publication
count, the audit stops before drawing a sample. The full publication screen and entry round trip
remain separate checks. A matching count alone cannot establish accuracy.

On 29 December 2026 both published 1.8.0 downloads gave the same results for library
`v25620eceeba7039a`. No random sample was drawn.

| Measure | 1.8.0 rehearsal |
|---|---:|
| Entries | 32,254 |
| Catalog sources | 445 |
| Publication rows including import history | 460 |
| Publication memberships, including entries in several books | 37,894 |
| Exclusion log rows | 10,435 |
| Exclusions shown to readers | 10,417 |
| Distinct source paths among those exclusions | 4,957 |
| Sum of the record counts on those exclusions | 19,470 |
| Rejection rows | 1,276 |
| Resolved rows | 30 |

A path can have several reasons, including repeated reasons for different portions of
one entry. Layout, links and individual notes count too. None of these totals measures
the number of missing rules. Keep the readable list of actual gaps with the candidate.
The reader summary leaves out rows beginning with `PSRD carry-over` or `legacy alias`
because the library retains that material. Preserve the full log for review.

## Register the sample before opening entries

1. Freeze the candidate manifest and both audit outputs. Record the app and data commits,
   library version, catalog digest and script revision. Record one random seed in the
   ticket before inspecting any selected ID. A 16-byte random value written as lowercase
   hexadecimal works. Use that exact string on every repeat of the same draw.
2. Run `python3 -I scripts/golden-accuracy.py "$site/content" --seed "$seed" > sample.json`
   and save the output. Each unique entry ID gets one rank, regardless of printings.
   Rank by SHA-256 of UTF-8 seed, one zero byte and UTF-8 ID, with ID breaking ties.
   Take the first 300. Never swap an inconvenient or unverified row.
3. For each ID, log the source, printing, evidence reference, reviewer, result, materiality
   and any correction. Use correct, incorrect or unverified. A material error changes a
   ruling, eligibility, effect, restriction, price, numerical value or calculation at the
   table. Check the full entry against independent evidence, including linked rules
   needed to interpret it. Cite locations without copying private text.
4. For comparable printings use agreement between two of the book, Archives of Nethys
   and d20PFSRD. Without agreement prefer the book with errata, then Archives of Nethys,
   d20PFSRD and the uncorrected book. Keep distinct AoN names separate.
5. Report all three counts out of 300, material errors and sources of uncertainty.
   Unverified entries cannot count as passes. Avoid per-category claims from a small
   overall sample. Fix material errors, expand checks of the affected group, retain
   the previous results and draw again on the corrected catalog with a new recorded seed.

## Check high-risk cases separately

Always check the disputed prices, single-source creatures, attack calculations and
[Soothing Word, Storm Step and Fickle Winds](https://github.com/phynics/cast-iron-data/issues/640).
Keep the targeted results separate. If a case also appears in the random sample,
leave it in place and count it once in the sample. Resolve play-changing errors before
sign-off. Record remaining limitations with the exact files to which they apply.
