# German spell recovery (#1526)

The private H inventory has 276 standalone spell bodies blocked on English
cross-references and 232 blocked on numbers, structure or prose units. Each
count records the first failed check. A spell that lacks both a link and a
paragraph appears only in the first group.

| H fallback | Recovered bodies | Still withheld |
|---|---:|---:|
| Cross-references | 125 | 151 |
| Numbers, structure or prose units | 47 | 185 |

Local replay raised the PRD spell body count from 262 to 434. Comparing all
spell bodies to H showed exactly the 172 reviewed targets changed.
The [statistics pass](german-source-audit.md) measures display changes separately.
The Foundry field audit and all 28 targeted tests passed. The 172 additions
use the saved German PRD descriptions. All remain
provisional with rights review pending. No new titles, machine translations,
index summaries or English filler enter these bodies. A German reference to
*blink* where English requires *blur* remains unresolved. So do missing
sentences, unsupported structures and conflicting quantities.

## What the review establishes

The importer still requires a unique owner, matching school and grades, a
complete bounded passage, and an empty body without partial Foundry prose.
Each private `spell_boundaries` record pins the page, index row, snapshot and
English spell. Its digest enters the source revision. Three optional fields
describe the additional checks.

- `references` records 163 spans across 125 spells. Each span names a
  zero-based text node in reading order, a character offset within it, the
  exact label, the English target and its digest, and the anchor when needed.
  Count text nodes after automatic resolution, descending into emphasis and
  skipping existing links. Number offsets after any percent spacing change.
  This handles variant names on a shared PRD page as well as unlinked text.
  Only a still-required destination can consume a span. Spans cannot overlap.
- `sentences` lists 47 unique sentence starts across 44 spells where the
  German source joins English paragraphs. Compare the English paragraph
  transition to the German sentence before recording it. The importer checks
  preceding punctuation and keeps inline markup intact. Two other bodies
  needed only the existing reviewed line-break handling.
- `join_percent` on 14 pages removes a space between a digit and a percent
  sign within a text node. This lets the existing number parser recognize a
  percentage. It never inserts a sign or changes a value.

These groups overlap. The final target and anchor counts must match exactly.
The unchanged English span check still compares numbers, dice, units,
structure and paragraph coverage. Review data cannot supply replacement prose.

## Local replay

Use the H inputs, with the extended private spell evidence in place of the
original evidence. Keep the indexes, pages, context, Foundry pack and English
library at the same revisions. From the repository root on the study host run

```sh
heavy devenv shell -- python3 scripts/test-german-spell-recovery-nested.py
heavy devenv shell -- python3 scripts/test-german-prd-nested.py
heavy devenv shell -- python3 scripts/german-prd-nested.py \
  --library generated/content --context "$context" --foundry "$foundry" \
  --indexes "$indexes" --xtask "$xtask" --pages "$pages" --spell-pages "$spells" \
  --evidence "$HOME/.local/share/cast-iron/private/de-1526/spell-evidence.json"
```

Compare the printed output directory's
`inventory.json` to the H inventory by English spell ID. Count only newly
added bodies and group them by the old fallback. The inventory also reports
other kinds, which are outside this study. The private files and local replay
are separate from CI and publication.
