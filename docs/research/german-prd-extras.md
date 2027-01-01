# Private German PRD nonspell expansion

[#1519](https://github.com/phynics/cast-iron/issues/1519) uses saved German PRD
indexes and chapter snapshots to fill gaps in the provisional German pack.
This pass runs offline. Keep snapshots, comparisons, approvals, evidence,
and pack output outside the checkout.

## Reproduce

1. Use the inventory and editable directory from the same
   [PRD import](../../scripts/german-prd-nested.py). Supply the English context
   used for that import, the original evidence, the full local indexes, the
   checked leads JSON, and the saved chapter files. Each chapter manifest entry
   maps a saved basename to its English corpus `book` ID, its German PRD
   chapter `locator`, and a `printing` description. Record whether the print
   number is unavailable. Optionally supply the earlier review's href map and
   a confirmed title-only evidence file that extends the original evidence.
2. Run the screen. This creates a private comparison file with a digest per
   eligible candidate, and prints only aggregate counts.

   ```bash
   python3 scripts/german-prd-extras-nested.py \
     --inventory "$prior/inventory.json" --editable "$prior/editable" \
     --base "$original_evidence" --context "$english_context" \
     --leads "$checked_leads" --indexes "$indexes" \
     --pages "$snapshots" --chapters "$chapter_manifest" \
     --links "$reviewed_href_map" --identities "$confirmed_title_evidence" \
     --out "$private_work/screen.json"
   ```

3. Compare each proposed field against the cited source and English entry.
   For a title, check identity, book, category, and any variant. For a body,
   compare the whole passage, including prerequisites, effects, exceptions,
   and the relationship between the figures and rules. Check each retained
   link and each source-only link label. Create a private JSON object keyed by
   entry ID. Each value contains the candidate's `sha256`, the reviewed
   `fields` array, and a concrete `evidence` note. Approve both fields only
   when both match. A candidate offering both can receive title-only approval.
4. Run the same command with `--approve "$private_work/approvals.json"` and
   `--out "$private_work/evidence.json"`. The pass reruns the screen before
   writing the merged evidence. Use that evidence and the same `--pages`
   directory in the [PRD importer](../../scripts/german-prd-nested.py). Pass
   the original Foundry pack as `--foundry` and retain the original
   `--spell-pages` input if the baseline import used it.

The inventory must match the original evidence digest and English context.
An optional identity extension must preserve the original review list and
bind each new title review to a unique indexed page in the English source
book. The screen also checks the English and index digests supplied by the
lead file. An exact unique chapter include must match the indexed heading.
The importer requires matching typed blocks, numbers, and English link
destinations, with a separate comparison of feat field labels and their
numbers. Existing localized bodies or sections and protected English blocks
keep their current rendering.

Run the original fixtures with
`heavy devenv shell -- python3 scripts/test-german-prd-extras-nested.py`.

## Local run

The checked batch adds 19 feat bodies and 68 titles across four kinds, measured
against the extended evidence that already supplied 564 additional feat
identities.

| Kind | Titles | Bodies |
| --- | ---: | ---: |
| Feat | 3 | 19 |
| Item | 34 | 0 |
| Trait | 29 | 0 |
| Creature | 2 | 0 |

The saved chapter includes supported feat body comparisons. The other gains
came from the indexes and retained English body text and statistics.
