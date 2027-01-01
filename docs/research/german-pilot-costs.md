# German pilot costs on v2

[Milestone C](https://github.com/phynics/cast-iron/issues/1439) measured drafting on 20 spells and
10 feats with the [Foundry converter](foundry-german-conversion.md). Browser measurements used
the [original reader sample](german-reader-sample.md) and a synthetic pack of 3,030 spell titles.
All three used English content version `v7015913f8a1a8100` with 32,254 entries. Only original
fixtures entered the browser.

## Review work

A reviewer has 30 identity decisions, including one unresolved title collision. The other 29
records contain 42 proposed fields to check against English (29 titles, four bodies and nine
display fields). Of these records, 19 contain just a title, six add display fields, one adds
only a body to its title and three contain all three kinds of field. All remain drafts.

The converter logged 243 diagnostic occurrences across 27 records. Repeated unsupported fields
contribute to that count. One fix can resolve several occurrences. Two of the four proposed bodies
belong to records with additional diagnostics, so a retained body alone cannot establish that
the rest of the rule matches. For 25 records the body is absent and would require separate work
to replace English. These counts measure the review queue. No human editor was timed and no
review rate or publication date can be inferred.

## Conversion

Run the two passes in [Reproduce the pilot](foundry-german-conversion.md#reproduce-the-pilot)
through editable output, using Python 3.14.8 with PyYAML 6.0.4. Time each child with a monotonic
clock and record Linux wait4 maximum resident memory. Use one prebuilt debug xtask to generate
English context, then reuse it for both conversions. Wall time includes file I/O and contention
on a shared host. The first attempt lacked PyYAML and failed after 63.3 seconds. It is excluded
from the successful runs.

| Step | Wall seconds | Peak RSS (KiB) |
| --- | ---: | ---: |
| English context | 85.857 | 562,360 |
| Draft conversion A | 67.987 | 997,556 |
| Draft conversion B | 56.915 | 997,768 |

A recursive comparison of both editable directories found identical bytes in all files, including
the conversion report. These times exclude compilation of the pack and editorial review.

For a separate reproduction on a Nix host with `<nixpkgs>` configured, run the converter from
the repository root in a shell that provides Python and PyYAML together. The three snapshots
and generated context stay outside the checkout. Use a fresh output directory.

```sh
nix shell --impure --expr 'let pkgs = import <nixpkgs> {}; in pkgs.python3.withPackages (p: [ p.pyyaml ])' \
  --command python3 scripts/convert-foundry-german-nested.py \
  --corpus "$snapshot_dir/data.tar.gz" \
  --base "$snapshot_dir/base.tgz" --base-revision v11.11 \
  --german "$snapshot_dir/module.zip" --german-revision 11.5.2 \
  --context "$pilot_dir/context.jsonl" \
  --targets scripts/fixtures/foundry-conversion/core-targets.txt \
  --output "$pilot_dir/editable-nix"
```

The separate Nix run used Python 3.14.10 and PyYAML 6.0.4. It reproduced every editable file byte for byte in 36.996 seconds with 997,544 KiB peak RSS. Host load varied between runs, so these timings do not isolate interpreter performance.

## Local pack sizes

The small reader fixture has eight records, seven eligible for display. Its five files total
3,640 bytes. To measure title lookup at spell scale, select all `kind = spell` entries from the
English context and sort by permanent ID. For each zero-based index, assign the original title
`Prüfzauber NNNN` with four decimal digits, except for `ref/spell/light`, which uses the reader
fixture title `Lichtschein`. Use each entry's English digest. Mark only these synthetic records
reviewed. This pack models title indexing and carries no translated rule bodies.

Running the prebuilt debug `xtask language-pack compile-pilot` on those 3,030 records took
16.483 seconds and peaked at 566,940 KiB RSS. Its 194 files total 846,292 bytes including
the manifest. The lookup table uses 292,225 bytes, the title list 295,850, the manifest
42,727 and the notice 48. The remaining 215,442 bytes cover 190 gzip chunks. The largest
decoded chunk is 5,944 bytes. File sums exclude browser storage overhead.

## Default delivery

The site size check reported 39,341,708 library bytes including the manifest, below 41,340,000.
The largest file was 29,397,050 bytes. Site WASM was 5,867,139 bytes under the report-only v2
policy. The Prepared HTML was 60,597,322 bytes.

For the site, enumerate every file under `dist/content` and compare its relative path and
SHA-256 against the English manifest plus the manifest itself. The manifest SHA-256 was
`1b4156074335e5a4459ed4b75f57011ee240a314c643f23e7c2ea0bac33a0cc6`.
All 286 files matched and there were no additional library files. For Prepared HTML,
decode each embedded base64 data block and check both count and the complete ID-to-hash map.
All 290 matched the same 287 library inputs plus WASM, changelog and crate licenses from
`target/single-file/dist`. An initial comparison used site WASM and failed on that block alone.
Prepared builds with the separate `single-file` feature. Its own binary matched. Neither
delivery contained an extra language pack. Recompiling the small original sample reproduced
the five benchmark inputs byte for byte.

## Offline browser measurements

A temporary Playwright Chromium spec used a fresh context for each pack on the same local host.
Time English installation from the first navigation until Home has warmed search and the
service worker controls the page. Then disconnect the browser and refuse connections on the
test server. Time the additional pack from file selection through preview and the installation
click until Settings selects it. Reload offline before repeating the English query and trying
the German title. Each installation is one observation.

For each query, start from idle Home, navigate to the spell search route, wait for the
matching query and completed results, and require a visible link to `ref/spell/light`.
Discard the first of 11 attempts per query and report the median of the next ten. These times
include routing, rendering and Playwright overhead. The queries return different result sets.
Comparing English before and after installation controls for the query. German timings alone
cannot establish a speedup.

Sample renderer memory about every 50 ms by summing Linux VmRSS for Chromium renderer PIDs
reported by the DevTools browser session. Report the highest observed sum for each phase.
Sampling can miss short peaks and shared pages can count twice. This excludes browser and GPU
processes. The test host was shared, so treat differences as observations. They do not establish a regression
threshold.

The first run completed both lookup sequences but failed its final empty-log assertion.
Each context requested `sw.js` once despite Playwright offline emulation. There were no
content requests. The repeat refused connections at the server and allowed
only a refused service worker update check in the log.

### Initial run in Chromium 159.0.8154.6

Both contexts completed these measurements before the final network assertion failed.

| Phase | Small pack (ms) | Peak (KiB) | 3,030 titles (ms) | Peak (KiB) |
| --- | ---: | ---: | ---: | ---: |
| English install | 6,873 | 385,268 | 6,333 | 334,856 |
| Light before pack | 274.5 | 383,944 | 305.5 | 387,296 |
| Pack install | 358 | 398,248 | 1,619 | 441,568 |
| Light after pack | 296.0 | 402,328 | 294.0 | 422,604 |
| Lichtschein after pack | 199.5 | 384,024 | 195.0 | 373,820 |

### Repeat with the server refusing connections

Both cases passed on Chromium 159.0.8154.6. Each server log contained exactly one refused
request for `sw.js` and no library or language pack requests. After an offline reload, both
titles found the same permanent English ID.

| Phase | Small pack (ms) | Peak (KiB) | 3,030 titles (ms) | Peak (KiB) |
| --- | ---: | ---: | ---: | ---: |
| English install | 5,415 | 333,372 | 5,440 | 334,644 |
| Light before pack | 265.5 | 363,292 | 446.0 | 387,108 |
| Pack install | 336 | 378,360 | 2,651 | 432,600 |
| Light after pack | 270.5 | 381,852 | 290.5 | 397,548 |
| Lichtschein after pack | 158.0 | 372,828 | 246.0 | 372,408 |

The larger pack added 2.65 seconds of installation time after English was ready. Renderer
memory peaked at about 422 MiB during that step. In the same context the median English
lookup fell from 446 to 290.5 ms, while in the small fixture context it rose by 5 ms.
Between-run variation and warm caches make a speed claim unwarranted. The scale fixture
exercises the title index only. It gives no bound on storage or memory for 3,030 translated
bodies, and this run does not measure mobile browsers or WebKit.
