# Offline Foundry German inventory

This research step for [#1382](https://github.com/phynics/cast-iron/issues/1382) compares English corpus IDs with local Foundry data. [The localization tracker](https://github.com/phynics/cast-iron/issues/1223) records the baseline and the source rights questions. Keep inputs, overrides containing source data, and reports outside Git. The reports are for local review and the [pack prototype](https://github.com/phynics/cast-iron/issues/1381).

Run from the repository root with Python 3.11 or newer. Use the corpus GitHub tar archive at the commit in the pin, a PF1 GitLab tar archive of the `packs/` subtree with its release wrapper directory, and the German release ZIP. The tool checks the English tree hash and German module version. The base revision is supplied by the operator and recorded alongside the archive SHA-256. Foundry's top-level pack metadata reader handles the single-line scalar format of the pinned export.

```sh
python3 scripts/foundry-german-nested.py \
  --corpus /path/to/data.tar.gz \
  --base /path/to/base.tgz --base-revision v11.11 \
  --german /path/to/module.zip --german-revision 11.5.2 \
  --output generated/foundry-german
```

- `inventory.json` records revisions, archive and translation-file hashes, folder keys, entry counts, conversion scope and the corpus exclusion ledger.
- `english.json` includes every spell and feat ID and its books. `german.json` includes every translation entry key, with the books of candidate or reviewed IDs available for pilot entries. Entries outside the spell and feat files are inventoried as excluded.
- `summary.json` groups the English baseline and German mapping statuses by kind and book, and totals post-override statuses, missing translations and fields, and references by kind. Multi-book records appear in each associated book and once in `(all)`. German book groupings are provisional when based on candidates. Keys without a book appear in `(unknown)`. Omitted counts are zero. The summary also compares dedicated pack item titles with German entry keys.
- `foundry-records.json` indexes stable Foundry pack and record IDs. Both directions show exact record titles elsewhere in those packs, excluding folder names. Check the recorded type and pack before treating an exact title as the same rule. A lack of exact Foundry title can still leave family or variant leads.
- `base-without-translation.json` lists dedicated item records whose title is missing from the respective German file. The German report separately identifies keys without a dedicated base record, missing or blank `name` and `description`, and compendium references with unresolved, unsupported or ambiguous targets. Optional display field names are inventoried per entry. Semantic field coverage and link conversion belong to the pack prototype.
- `review-queue.json` carries unresolved candidates, exact cross-pack leads and German rows needing review. `dprd-study.json` lists English IDs remaining after the baseline word comparison that have no reviewed mapping or explicit exclusion. An exact title in another pack stays on the list as a review lead. A row flagged `review_foundry_first` has another Foundry lead or a title candidate worth checking before DPRD research.

## Record a review

The exact title baseline compares case-sensitive names separately for spells and feats. An English ID shares the exact match when other IDs of the same kind have its title. The historical reorder metric sorts lowercase ASCII alphanumeric tokens and retains repeats. Normalized and qualifier-stripped candidates reuse the title routines from the corpus cross-check. Family candidates can also match after removing a trailing number or Roman numeral. Check the record and printed source for collisions, variants, families, splits and different printings before approving even an exact title.

Keep a local JSON override file and pass it to `--overrides` on each run. Use this structure, filling each value from the reports and the review. Each mapping requires evidence for the specific English ID and Foundry record. Multiple rows can describe a split or a grouped record. A link resolves only when the referenced record has one reviewed English target.

```json
{
  "mappings": [
    {
      "english_id": "ref/example",
      "pack": "pf1.spells",
      "key": "Example",
      "record": "pf1.spells.example",
      "english_sha256": "<english report english_sha256>",
      "translation_sha256": "<german report translation_sha256>",
      "evidence": "<printing, page and reason the records agree>"
    }
  ],
  "exclusions": [
    {"english_id": "ref/example-excluded", "evidence": "<reason>"},
    {"pack": "pf1.spells", "key": "Excluded Example", "evidence": "<reason>"}
  ]
}
```

Approved rows appear under `reviewed` in both directions with the English digest, translation digest, base record and evidence. The review digest covers the full English entry file and the canonical JSON value of the German entry. A changed digest or a missing reviewed record fails the run so the reviewer can recheck it. Matching starts again from the unchanged snapshots on each invocation, with the override file as the source of review decisions. Candidates are retained for inspection. The tool emits no translated bodies or pack payloads.
