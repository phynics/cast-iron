# Offline Foundry German conversion

The converter for [#1384](https://github.com/phynics/cast-iron/issues/1384) takes the three
[Foundry inventory snapshots](foundry-german-inventory.md), checks the corpus tree and German
module revision, and reruns the inventory with any supplied mapping overrides. Keep the archives,
mapping overrides, generated context, editable records and compiled pack in a local directory.
The [language pack format](../language-pack-format.md) describes the compiled artifact and its
fallback rules.

## Reproduce the pilot

Use Python 3.11 or newer with PyYAML available in the Python environment. PyYAML loads the
selected Foundry YAML documents as data. Run inside `devenv shell` on a Nix host, with the pinned
corpus extracted to `.cache/sources/cast-iron-data`. Set `snapshot_dir` to the directory containing
`data.tar.gz`, `base.tgz` and `module.zip`. Set `pilot_dir` to a new local working directory
outside Git.

```sh
mkdir -p "$pilot_dir"
heavy cargo xtask content
cargo xtask language-pack conversion-context generated/content > "$pilot_dir/context.jsonl"
for run in a b; do
  python3 scripts/convert-foundry-german-nested.py \
    --corpus "$snapshot_dir/data.tar.gz" \
    --base "$snapshot_dir/base.tgz" --base-revision v11.11 \
    --german "$snapshot_dir/module.zip" --german-revision 11.5.2 \
    --context "$pilot_dir/context.jsonl" \
    --targets scripts/fixtures/foundry-conversion/core-targets.txt \
    --output "$pilot_dir/editable-$run"
  cargo xtask language-pack compile generated/content \
    "$pilot_dir/editable-$run" "$pilot_dir/compiled-$run"
  cargo xtask language-pack check generated/content "$pilot_dir/compiled-$run"
done
diff -r "$pilot_dir/editable-a" "$pilot_dir/editable-b"
diff -r "$pilot_dir/compiled-a" "$pilot_dir/compiled-b"
python3 scripts/test-convert-foundry-german-nested.py
```

Always generate context from the English library supplied to `compile`. The native command
verifies the English shards and exports the same digest as `language-pack digest`, together with
the canonical heading keys. The converter checks the compiled corpus tag, ID, title, kind and
book associations against the inventory. The corpus file hash remains a separate field in the
conversion report. The compiler checks the digest again when calculating eligibility. The
converter requires a new output directory and writes drafts, including for operator-supplied
reviewed **mappings**. A reviewed mapping establishes identity. A separate review establishes
the equivalence of an overlay to the compiled English rule. Keep the reviewed record and its
digest when comparing it against a later English library.

The target file contains permanent English IDs. Without overrides, the converter accepts
reciprocal unique inventory candidates with a dedicated Foundry record as drafting leads. Family
matches alone, collisions and one-to-many records require editorial work. An optional
`--overrides` file uses the inventory format and its source hash checks. Foundry links require a
unique reviewed mapping and resolve against the compiled English library, independent of which
records have overlays. Fragments must already resolve to a canonical heading key. Embedded
document IDs, other link forms, rich link labels and noncanonical anchors require explicit
mapping or editorial work.

The parser accepts paragraphs, emphasis, breaks, lists, rectangular tables with one header row
and explicitly keyed sections. It keeps nonbreaking spaces, printed units and static dice text.
It rejects unsupported markup and expressions, including actions, links to external pages,
superscripts, table spans and executable rolls. Canonical leading stat blocks and other
structural spans remain in English. The converter compares structure, links, numeric tokens,
class/level pairs and prerequisite presence, numbers and linked feat IDs. These checks flag
likely differences. They cannot establish equivalence where wording is reordered, numbers are
spelled out, or a printing uses different units or class names. Review any such case against the
printed source.

The report names the snapshot hashes, per-entry source locator and digests, source fields that
were withheld, issues with field locations and reference status, and the inventory totals for
all spells and feats. It contains local source metadata and stays with the editable pack. Spell
display coverage is limited to simple range, duration and saving throw wording. Feat display
requires a complete single-paragraph labelled field with matching numeric tokens and a
description that passes the structural, numeric and link comparison against compiled English.
A continuation block leaves that field in English. The converter withholds any feat body
with prerequisites pending editorial verification, even when numeric tokens and linked feat IDs
match. Prerequisite display, typed effects and unsupported action or material fields stay English.
A discrepancy in body structure, links, numbers or class levels also withholds the body.

## Linked table and staleness

The table is an original fixture substituted for a reviewed Foundry rules table. The Python test
parses the fixture with both Foundry link forms, keeps a canonical section anchor on a destination
that has no overlay, and compares the result with the original expected overlay. The native
language-pack test compiles that overlay against an original English fixture, checks usable
coverage and recompiles the same record after changing the English entry. The retained old
digest then makes the fixture stale and its usable coverage falls to zero. The Foundry pack is
a local draft throughout. A separate end-to-end test builds original snapshots, invokes the
converter twice, compares every output byte and checks that the translation digest comes from
the compiled-entry context.

## Pilot results

The local run used Cast Iron Data v1.2.2, Foundry PF1 v11.11 and pf1e-de 11.5.2. Its
English content version was `v7015913f8a1a8100` with 32,254 entries. The inventory covered
3,030 English spells, 3,659 English feats, 3,029 Foundry German spell keys and 313 feat keys.

| Core targets | Attempted | Draft titles | Draft bodies | Draft display fields | Usable records |
|---|---:|---:|---:|---:|---:|
| Spells | 20 | 20 | 2 | 7 | 0 |
| Feats | 10 | 9 | 2 | 2 | 0 |

The two Summon Monster variants each received a distinct draft mapping. Superscript markup and
class/level discrepancies withheld their bodies. The Weapon Focus title collision withheld the
entire feat record. The report lists 35 unresolved reference occurrences across the selected
source records, 27 in spells and eight in feats. Embedded journal pages and compendium targets
without a reviewed mapping account for those references. Twelve spells had different Foundry
and canonical class/level associations. Other body holds included unrepresentable table
markup, missing canonical links and numeric discrepancies. The four surviving draft bodies
also need a check against their printed rules. Combat Reflexes contributes a draft title. Its
missing canonical link withholds the body and its three feat display fields.

The corrected conversions took 29 and 33 seconds on the pilot host. The review queue comprises 29
draft records, including 25 with a withheld body, plus the unmapped collision. The table and
stale case use the original fixtures above. No human review time or equivalence was measured.
The native compile and check reported 29 drafts and zero usable overlays. Both editable runs
and both compiled runs compared byte for byte. The Fireball digest from the conversion context
matched the standalone native digest command.

## Compile and verify the chunked pilot

For [#1385](https://github.com/phynics/cast-iron/issues/1385), use the fresh editable results
from the conversion above, or the two corrected editable directories from #1384. Use the same
verified English library that supplied the conversion context. Run these commands inside the
development shell. Place `pilot_dir` outside the repository or under its ignored `.cache/`.

```sh
for run in a b; do
  cargo xtask language-pack compile-pilot generated/content \
    "$pilot_dir/editable-$run" "$pilot_dir/pilot-$run"
  cargo xtask language-pack check-pilot generated/content "$pilot_dir/pilot-$run"
done
diff -r "$pilot_dir/pilot-a" "$pilot_dir/pilot-b"
cargo xtask language-pack lookup-pilot generated/content "$pilot_dir/pilot-a" Fireball
```

The Foundry name lookup returns `null` because all 29 records are drafts. The signed dice
modifier regression test checks that `2d4+1` matches `2W4 + 1` and differs from `2W4-1`.
The original German fixture proves that its English and German titles resolve to the same
permanent ID and that an anchored table link still reaches its English destination. The
Japanese fixture exercises non-Latin lookup. Run the original fixtures through
`heavy cargo xtask check`. The [compiled format](../language-pack-format.md#compiled-format-2-local-pilot)
documents the activation and fallback contract for Milestone B.

To verify the English payload, run `heavy cargo xtask build-site` and
`heavy cargo xtask single-file` both before and after compiling the pilot in the same checkout.
Capture and compare sorted file hashes from `generated/content/`, `dist/`, and the top-level
`target/single-file/prepared-cast-iron-*.html` after each build.

```sh
find dist generated/content target/single-file -type f \
  \( -path 'dist/*' -o -path 'generated/content/*' -o -name 'prepared-cast-iron-*.html' \) \
  -print0 | sort -z | xargs -0 sha256sum
```
