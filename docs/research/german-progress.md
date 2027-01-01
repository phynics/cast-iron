# Measuring German coverage

Use the [Milestone E fallback tree](german-fallback-verification.md) and a
candidate built against the same native English context. Keep both trees and
the output private. Run the native provisional compiler and verifier first.
The report expects valid editable records and checks each record against the
current English digest. It rejects unknown targets, unsupported field paths
and draft records.

```sh
heavy devenv shell -- python3 scripts/german-progress-nested.py \
  --context "$WORK/context.jsonl" --baseline "$BASELINE/editable" \
  --candidate "$CANDIDATE/editable" --lineage "$CANDIDATE/lineage.json" \
  --out "$WORK/progress.json"
```

Use a fresh output path. Omit `--lineage` for an individual importer. For a
composed tree use whole-library output. Each selected field digest in the
lineage must match the candidate. Source counts describe the selection step.
The review state count describes entire records, so a mixed provisional record
can include individual editorial choices. Neither count establishes rights.

Title and body targets use all English IDs as the denominator. Body counts cover
only the initial span. A translated section body adds to `any_prose` even
when the introduction is English. `sections` counts distinct anchors with
any localized field. `title_only` excludes entries with any additional field.
The Core queue lists missing supported fields by ID. An entry with every
supported field can still contain protected English text.

## Structural limits on v1.2.10

Of 32,349 IDs, 23,455 have an eligible initial span and another 6,728 have
eligible prose only in sections. The other 2,166 have no eligible span.
Among 2,761 Core Rulebook IDs these groups contain 1,966, 519 and 276 IDs.
This measures the overlay format before testing a translation or source.
Some eligible tables and styled paragraphs require further conversion support.

The 95% title and 45% initial-body targets require 30,732 titles and 14,558
bodies. The individual targets for creatures, spells and classes exceed the
current initial-span limits of 197, 2,394 and 48 respectively. See
[#1501](https://github.com/phynics/cast-iron/issues/1501) for adjacent
protected blocks. In particular, 3,458 creatures have eligible prose only
inside sections. Reporting those as translated introductions would hide
missing opening text.
