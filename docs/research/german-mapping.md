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

## Reconcile spell, item, feat and class option gaps

[#1469](https://github.com/phynics/cast-iron/issues/1469) and
[#1470](https://github.com/phynics/cast-iron/issues/1470) use the same corpus, Foundry and staging
pins as #1455. Add `--reconcile` to the command above and choose a fresh output path on a
private local filesystem. This option needs PyYAML. In a Nix development shell, the following
command starts Python with the dependency available. Pass the same options to the mapping
script inside that shell.

```sh
nix shell --impure --expr \
  '(builtins.getFlake "nixpkgs").legacyPackages.${builtins.currentSystem}.python3.withPackages (p: [ p.pyyaml ])'
```

The regular `english` and `sources` rows retain their #1455 classifications. The additional
`reconciliation` section records a disposition for each English spell, item, feat and class
option, including the existing matches. Each lead records its typed source location, citations,
digests and disposition. The ledger retains the links out of grouped spell entries so each child
can be followed to its own English row. A parent requires evidence for its own scope.

An addition needs a unique PF1 record and English target, a compatible title and a precise
shared English PF1 book and page citation. Discrete page lists count. Unresolved page ranges
and unrecognized product codes stay available for review. The ledger compares any stated
Foundry printing with the corpus printing and holds conflicting values, edition mismatches and
competing print claims. A single PF1 citation with an unconfirmed printing can support a local
provisional title. German printing remains unknown and requires independent evidence before
claiming equivalence or accepting prose. The title comparison tolerates case,
whitespace and curly apostrophes. For spells it also recognizes the book index convention
`Greater Name` and `Name, Greater`. It preserves every qualifier and rank. For class options
the English heading must be a structured feature of the Foundry record's associated class,
with a matching Ex, Su or Sp tag when the heading specifies one. A standalone class option
needs a recognized option group belonging to the same class and a compatible typed ability
tag. Stamina and mythic feats
require their own variant evidence. Exact matches already used by the baseline retain their
source records. All other competing and cross-kind leads remain visible in the local ledger.

Pass the reconciled ledger to the [bulk converter](german-bulk-conversion.md) using its usual
arguments. It recreates the baseline and the citation findings from the verified English context,
archives and staging before adding any provisional title. The translated name must differ
from the canonical English title. It can supply a provisional title when its description is
empty. Descriptions, mechanics and links for the added units fall back to English. A translated heading with an English link also
falls back. English citation provenance alone leaves the German printing and both publication
reviews open. Keep generated ledgers, source payloads and packs local.

Of the 242 spell gaps, 159 have a source-backed identity, 72 retain unresolved leads, eight
are grouped spell entries, two have no lead, and one retains a conflict. The six IDs without
a baseline lead include four grouped entries with child links and two with no source lead.
The ledger records Ultimate Magic's verified second English printing from the corpus metadata.
It records the German printing as unknown.

| English kind | #1455 provisional mappings | Added source-backed identities | Changed provisional titles | Remaining English units |
| --- | ---: | ---: | ---: | ---: |
| Spell | 2,788 | 159 | 158 | 83 |
| Item | 631 | 100 | 86 | 7,380 |
| Feat | 210 | 72 | 72 | 3,380 |
| Class option | 1,357 | 47 | 43 | 2,441 |

The remaining units include unresolved leads, grouped entries, conflicts and units with no
source lead. Counts use one row per English entry or class option anchor. The generated
baseline rows and pins match #1455 exactly.

Of the 378 added identities, 359 changed a provisional title and 19 matched the canonical
English title. The 5,577 entry overlays include every field from the prior 5,242 entry
overlays, including the 141 descriptions recovered by
[#1475](https://github.com/phynics/cast-iron/pull/1475).
