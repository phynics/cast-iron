---
title: "Try sharing rendering code across child views to shrink the WASM"
date: 2026-12-27
status: proposed
superseded_by: []
issues: [1261]
prs: []
area: process
---

# Try sharing rendering code across child views to shrink the WASM, 2026-12-27

Try `--cfg erase_components` only for `wasm32-unknown-unknown`. This isolates the
renderer experiment for [#1261](https://github.com/phynics/cast-iron/issues/1261).
[#1263](https://github.com/phynics/cast-iron/pull/1263) keeps the existing renderer
and changes other parts of the app and build. The two experiments are independent.

Leptos normally represents an element’s children as a tuple whose type records
each child’s concrete type. Rust can generate separate rendering code for each
combination. With this flag, the underlying renderer, Tachys, puts those children
in a vector of `AnyView` values. More elements can share compiled code. The cost
is extra allocations, indirect calls and invisible DOM comments that mark where
views can be updated. Keep those markers so updates can find their place.

## What the isolated trial measured

On `8d662801` with Trunk 0.22.1, Leptos 0.8.23 and the usual `wasm-opt -Oz`,
the flag alone cut the raw WASM from 5,476,216 to 4,671,198 bytes, a saving of
805,018 bytes (14.7%). That still misses the goal of fewer than 4,000,000 bytes.
Separate Binaryen postprocessing brought the experimental build to 4,368,408
bytes. This proposal adds no passes and keeps the toolchain, panic handling and
app features unchanged.

After a warm-up, five pairs of offline Chromium runs alternated the two builds
at 390 × 844 with the same default book selection. Each run used 12 search
inputs. Times are local medians in milliseconds.

| Interval | Existing renderer | With the flag |
|---|---:|---:|
| Navigation to first Home categories | 135.3 | 132.2 |
| Navigation to search index ready | 445.9 | 457.2 |
| Search input to results in the DOM | 71.95 | 74.15 |
| Wizard list route change to first rows | 76.7 | 82.1 |
| Wizard list route change to all 1,219 non-mythic rows | 1,918.5 | 1,989.3 |

The full Wizard list had the same text and 17,837 elements in both builds.
DOM comments rose from 2,268 to 30,739. Search titles and counts matched.
The first Home categories appeared slightly earlier, but the index, search
results and spell list took longer. These runs do not establish a general
speed improvement or measure memory use on a phone.

## Reversal

If the extra work on long lists outweighs the download saving, or view updates
break, remove the target’s `erase_components` flag from `.cargo/config.toml`
and rebuild the site. No library or saved data migration is needed.
