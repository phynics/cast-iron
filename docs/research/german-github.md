# German GitHub fixture observations

For [#1524](https://github.com/phynics/cast-iron/issues/1524), the offline
importer reads all 11 JSON files in the
[pinned pathfinder_web directory](https://github.com/overfly42/pathfinder_web/tree/1165f7b9373d26a7f0849f7f37ae92661060b1d6/backend/app/fixtures/imported).
The [source survey](german-indexed-sources.md) describes related databases.
The [publication holds](../decisions/2027-01-01-german-source-publication.md)
apply to the input, output and any derived mappings. Keep them outside Git.

## Reproduce privately

Use the downloaded fixture basenames prefixed with `pathfinder_web-` and the
five saved [PRD indexes](german-prd-inventory.md) named `spell.json`,
`feat.json`, `item.json`, `creature.json` and `trait.json`. Supply an existing
private output directory and a fresh filename. The importer checks every
fixture against its pinned SHA-256, validates the indexes, and only links the
completed mode 0600 database into place. It makes no network requests.

```sh
heavy devenv shell -- python3 scripts/test-german-github-nested.py
heavy devenv shell -- python3 scripts/german-github-nested.py \
  --fixtures "$fixtures" --indexes "$indexes" --out "$private/github.sqlite"
```

## Reading the database

Join `fixture` to `observation` by `file` for the commit URL and file digest.
The pair `(file, pointer)` selects one occurrence by JSON Pointer, including
each named mystery and each curse. `payload` preserves the structured source
record, with a SHA-256 of its canonical JSON in `row_sha256`. The mystery
name lives in the pointer and `title`. The optional `german_text` column
selects one main passage for inspection. Nested powers, references, statistics
and additional passages remain in the payload.

Use `stable_key` to group observations across reorderings. Spell details and
summaries share a PRD page key. Feats have a separate page namespace. Other
kinds use the upstream UUID when present and otherwise the exact title within
the kind. A renamed title can therefore change a key. The `accounting` view
groups by kind and key so a detail never conflicts with its summary. A repeat
is an extra copy of an identical payload. A conflict means multiple distinct
payloads. All occurrences remain available.

Join `evidence` by `(file, pointer)` for PRD kind, page, index row digest and
the title comparison. `identity` checks an explicit page ID, `bonus_feat`
checks a nested reference at a zero-based ordinal, and `title_only` retains
every exact item candidate, including ambiguous ones. No English target or
pack field is assigned.

## Local comparison on 2027-01-02

The 6,204 observations include 1,901 spell details, 1,909 spell summaries,
1,506 feats, 292 gear rows, 198 weapons, 93 weapon properties, 38 rings,
208 wondrous items, 33 domains, 10 bloodlines, 10 mysteries and six curses.
Six gear rows repeat exactly. Eight spell summary keys and six feat keys
each have two variants differing only in the printed page field. The importer
leaves both page claims in place.

All 1,901 distinct spell IDs and 1,500 distinct feat IDs match the saved
index titles. Exact comparison with the PRD index description differs for
134 spell summary rows and 12 feat rows. This comparison preserves whitespace
and punctuation. It does not compare the longer spell bodies or establish
textual completeness. Of 80 bloodline feat references, 79 match by ID and
title. Item names yield one candidate for 312 observations and two for 12.
Even a unique title gives no proof of the printing or item identity.
