# German Foundry mapping against v1.2.10

[Mapping issue #1455](https://github.com/phynics/cast-iron/issues/1455) ·
[Staging issue #1454](https://github.com/phynics/cast-iron/issues/1454)

The local ledger reconciles all 26 staged files and their 10,436 entry keys with
the pinned PF1 v11.11 base packs and the English v1.2.10 library. It includes
base-only keys and nested source units. The ledger is a review input with source
locators, digests, and evidence. Keep it and the archives outside Git.

## Reproduce

Use the original archives from the [Foundry inventory](foundry-german-inventory.md),
the v1.2.10 corpus archive verified against `sources/corpus.toml`, and a compiled
library from that pin. Run the [stager](https://github.com/phynics/cast-iron/issues/1454)
first and set `stage_directory` to its printed path. Use a fresh local output
filename for each run. On Nix, run the commands inside `devenv shell`.

```sh
scratch=$(mktemp -d)
heavy cargo xtask language-pack conversion-context "$library" > "$scratch/context.jsonl"

python3 scripts/german-mapping-nested.py \
  --corpus "$corpus_archive" --library "$library" --context "$scratch/context.jsonl" \
  --base "$foundry_archive" --german "$german_archive" --stage "$stage_directory" \
  --output "$scratch/ledger.json"

heavy python3 scripts/test-german-mapping-nested.py
```

The mapper verifies the archive and staged file hashes, joins records by
`(source_path, key)`, checks every staged value against the archive, and verifies
the English context line for line against freshly regenerated native conversion
output. The native command verifies the manifest and entry shards, then computes
the canonical section keys and compiled entry digests. Keep the context JSONL
as emitted by the native command. Use `--xtask /path/to/xtask` to reuse a trusted
Cast Iron executable compatible with the supplied library. The default invokes
`heavy cargo xtask`.

## Read the ledger

- `sources` uses `(source_path, key, path)`. The empty path denotes a record.
  Nonempty paths are JSON Pointers relative to that record. Nested actions,
  context notes, results, and pages retain their own digests and staging findings.
  Only base-backed journal pages can have independently mapped nested targets.
  Journals serve as containers. Actions and table results require parent-level
  review, and an unanchored English table is only a research lead.
- `english` uses `(english_id, path)`. Use the permanent `ref/` ID and canonical
  `anchor` to address a target. The `body/N` path is a locator within this
  compiled snapshot. `english_sha256` uses the app's compiled entry digest.
  Spell and feat rows also retain the original `corpus_source_sha256` from the
  dedicated inventory.
- `candidates` is reciprocal. A `provisional` edge needs a case-sensitive
  English title match, typed PF1 pack eligibility, a single base record,
  an addressable English target, and uniqueness in both directions. Multiple
  exact matches or eligible base IDs produce a `conflict`. Spell and feat
  normalization, reordering, qualifier removal and families and broader
  normalized comparisons appear in `leads`. Every provisional edge still
  needs a printing and mechanics review.
- `reviewed` comes from the optional local `--overrides` file in the
  [existing spell and feat format](foundry-german-inventory.md). A stale English
  source digest or German record digest fails the run. The statically eligible
  PF1 edition follows from the pinned PF1 library and packs. Any specific
  printing or errata decision must come from review evidence.
- `missing_translation` indicates a base-backed slot without a German key.
  An `excluded` row keeps its reason, such as an unsupported pack or a missing
  base record. A present key can still have blank or missing fields. Inspect
  `issues` and `missing` for those cases.
- `by_kind_book` counts rows by side, kind, and English book association. Book
  associations can overlap. Source books come from linked English rows where
  available. `dprd_research` prioritizes unresolved English targets with Foundry
  evidence for review first and lists the others for German PRD research.
  These priorities express no claim of German PRD coverage or publication rights.
