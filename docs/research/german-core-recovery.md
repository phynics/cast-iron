# German Core Rulebook recovery

[Structured prose #1528](https://github.com/phynics/cast-iron/issues/1528) ·
[Core audit #1530](https://github.com/phynics/cast-iron/issues/1530) ·
[Chapter inventory](german-chapters.md)

This private pass used the 64 saved Core chapter and standalone snapshots
observed on 2027-01-01, the v1.2.10 English context and the H editable tree
from #1524. It made no requests and used no machine translation. Rights
review and identification of the German printing remain open. The output
is provisional and stays outside the repository.

## Change from H

The importer filled 458 fields on 224 Core IDs. Of these IDs, 178 had no
German record and 46 already had at least one translated field. All earlier
field values survived the full comparison, which reported only additions.
Core IDs with any prose rose from 403 to 483. The private tree grew from
6,883 to 7,061 records across all books. The local native provisional compile
and check passed with zero stale or draft records.

| Newly populated field | Count |
| --- | ---: |
| Entry title | 178 |
| Section title | 138 |
| Initial body | 35 |
| Section body | 27 |
| Individual paragraph in a mixed span | 80 |

Across the three prose rows, 80 distinct entries gained text. The new blocks
comprise 230 paragraphs and three tables. The tables cover point-buy budgets,
two-weapon penalties and coin exchange. An initial body ends at the first
English heading. A translated section can still have untranslated siblings.
These figures measure additions to H within the chapter study's 605 Core IDs
(classes, races, skills and rules). They cannot establish the compatible
fraction of all 2,761 Core IDs or progress on spell descriptions.

## How to review a mapping

Use the [chapter evidence format](german-chapters.md) with a bounded heading,
an explicit action and an identity note. Recovery supports `title`, `body`
and `title,body`. Every body needs a mechanics comparison and a disposition
for each link in the selected passage. The private inventory binds the field
to the English digest, source URL, observed date, snapshot digest, selection
and review. Keep it alongside the editable tree. The native provisional
compiler consumes the result directly. The older composer understands only
coarse PRD title and body locators.

- Omit `english_section` for the initial span, or give the exact English
  anchor for a section at any heading level. Each span stops before the next
  heading. Map child sections independently. English headings retain their
  identity and hierarchy.
- For a narrower range, list contiguous PRD paragraph IDs in `paragraphs`.
  This handles labels inside a paragraph, including the separate initiative
  consequences of delaying and readying. For an English span interrupted by
  protected blocks, pair one such ID with `english_paragraph`, the decimal
  string index of an eligible ordinary paragraph in the English body. Quotes,
  formulas and other structured neighbors stay in English.
- Use `table_only: true` for one complete table when the PRD places prose
  after it under the same heading. The typed converter checks rectangular
  cells, numeric tokens by cell, links and English structure. The wrapper may
  include an empty paragraph start immediately before its closing tag.
- The recovery pass preserves populated fields, including Foundry titles.
  It appends source attribution to amended records. The original inventory
  mode still copies every existing record unchanged.

Numeric agreement alone can hide a rule change. The repair passage excludes
destroyed items where English allows repair. The city lighting text differs
on continuity of illumination. The falling object table has a misleading
size label despite matching dice. Those bodies remain in English. The
private evidence contains the selected mappings only. Missing mappings can
also reflect unreviewed material, a different passage boundary, unsupported
markup or unresolved links.

## Replay privately

Set `study` to the private recovery directory containing the saved home page,
manifest, pages and reviewed evidence. Set `context` to the matching English
JSONL export and `existing` to H's editable tree. Run from the repository root
with a built xtask and the matching compiled English library.

```sh
out=$(python3 scripts/german-chapters-nested.py --recover \
  --home "$study/home.html" --pages "$study/pages" \
  --manifest "$study/snapshots.json" --evidence "$study/evidence.json" \
  --context "$context" --existing "$existing")
target/debug/xtask language-pack compile-provisional generated/content "$out/editable" "$out/compiled"
target/debug/xtask language-pack check-provisional generated/content "$out/compiled"
python3 scripts/german-progress-nested.py --context "$context" \
  --baseline "$existing" --candidate "$out/editable" --out "$out/progress.json"
```

The evidence digest in `inventory.json` for this comparison is
`6db99728b5c2863ad12863071df7777d4876efa5c33005da657b5e036ec7790d`.
For a combined run, supply the preceding private stage's editable tree as
`existing` and measure the combined output against H separately.
