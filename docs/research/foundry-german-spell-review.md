# Local German spell mapping review

For [#1434](https://github.com/phynics/cast-iron/issues/1434), the worksheet builds on the
[Foundry inventory](foundry-german-inventory.md) and hands explicit mapping decisions to the
[converter](foundry-german-conversion.md). Use Python 3.11 or newer from the repository root.
Keep the snapshots, batches, decisions and validated overrides outside Git.

```sh
python3 scripts/foundry-spell-review-nested.py \
  --corpus "$snapshot_dir/data.tar.gz" \
  --base "$snapshot_dir/base.tgz" --base-revision v11.11 \
  --german "$snapshot_dir/module.zip" --german-revision 11.5.2 \
  --output "$review_dir/initial"
```

The output directory must be new. The numbered JSON batches contain one row per English spell
ID, ordered by ID, with 100 rows per batch by default. Use `--batch-size` to change the size.
`summary.json` gives the batch ranges and counts. Each row shows the English corpus file and
digest, book memberships, known English printings and recorded citations. A null printing
means the corpus supplies no printing number. The Foundry revision identifies the system
snapshot. Verify the German printing independently when writing the mapping evidence.

Candidate status and decision status are separate. A unique exact candidate has a case-sensitive
key, one English ID and one dedicated spell item. A reordered candidate has the same sorted
ASCII word tokens, with repetitions retained, and is unique in both directions. Multiple
strongest keys, competing English IDs, or multiple dedicated item records are ambiguous.
Rows without an exact or reordered lead backed by a dedicated record are unresolved.
Normalized titles, qualifiers, families and cross-pack records remain visible as review
leads. The historical inventory classification is recorded separately.

Corpus variant IDs and reverse candidate IDs remain visible across batch boundaries. When a
single Foundry record covers multiple English spells, inspect the variants together and record
one explicit mapping per English ID and Foundry record pair. Each reviewed row lists the
other reviewed targets of the record alongside its own ID. The inventory still requires a
unique reviewed target to resolve a link automatically.

## Validate decisions

Copy `decisions-template.json` to a new local file. Keep its format version and snapshot
evidence. Fill the `mappings` and `exclusions` arrays using the
[inventory override contract](foundry-german-inventory.md#record-a-review). Copy the English
and translation digests from the worksheet and record the printing, page and reason for each
mapping. An English exclusion sets that spell's decision status to excluded. A German
exclusion marks the source key without deciding the fate of any English spell.

Re-run the command with `--decisions "$review_dir/decisions.json"` and
`--output "$review_dir/validated"`. The validator checks the snapshot evidence even for an
exclusion-only file. It rejects unknown spell IDs and source records, ID or record conflicts,
missing evidence and stale mapping digests before writing any review output. On success,
`validated-overrides.json` is ready for the inventory or converter's `--overrides` option.
Use it with the same snapshots. Review decisions again before carrying them over to changed
inputs.

Every row starts pending, including exact candidates. Explicit review establishes mapping
identity. Overlay equivalence, activation and permission to distribute remain separate steps.
The worksheet writes review metadata only.

## Verification

The original fixtures exercise repeatable batches, printed citations, unresolved and ambiguous
candidates, grouped mappings, exclusions, conflicting decisions and stale inputs.
Run `python3 scripts/test-foundry-spell-review-nested.py`.

The local inventory for Cast Iron Data v1.2.2, Foundry PF1 v11.11 and pf1e-de 11.5.2
classified the 3,030 English spell IDs as follows.

| Candidate status | English spell IDs |
|---|---:|
| Unique exact | 2,788 |
| Reordered | 229 |
| Ambiguous | 2 |
| Unresolved | 11 |

All 3,030 started pending. There were zero reviewed mappings and zero exclusions in this
snapshot run. The counts measure candidate coverage, independently of editorial review time.

Two archive-based runs took 43.91 and 37.36 seconds inside the development shell and
produced 31 byte-identical batches plus identical summaries and decision templates.
Every English ID, inventory baseline and English entry digest matched the supplied #1384
inventory. The three archive hashes also matched.
