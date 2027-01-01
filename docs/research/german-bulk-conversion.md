# Local provisional German conversion

[#1456](https://github.com/phynics/cast-iron/issues/1456) converts the local
[Foundry staging data](german-stage.md) and the mapping ledger from
[#1455](https://github.com/phynics/cast-iron/issues/1455) into a
[format 3 provisional preview](../language-pack-format.md#compiled-format-3-local-provisional-preview).

Use Python 3.12 or newer with PyYAML available. Run inside the development shell on Nix. Supply the
pinned Foundry ZIP and base export, the version 1 staging directory, the
mapping ledger, the pinned corpus archive, and the verified English library
and its conversion context. The tool reproduces the English context with the
native verifier and compares it byte for byte.

```sh
output=$(python3 scripts/german-convert-bulk-nested.py \
    --staging "$staging" --mapping "$mapping" --context "$context" \
    --base "$base_archive" --german "$german_archive" --corpus "$corpus_archive" \
    --library "$english")
heavy cargo xtask language-pack compile-provisional "$english" "$output/editable" "$output/compiled"
cargo xtask language-pack check-provisional "$english" "$output/compiled"
```

The converter rechecks staging against the pinned ZIP and matches provisional
source records and page units against the Foundry base, their source hashes,
and their reciprocal English mapping, digest and exact heading index. It writes a new private directory under
`/tmp`. Keep the editable records, compiled pack and reconciliation outside
Git. The output is for local provisional preview.

Unique source pages can supply an entry overlay or a section overlay under
the mapped English anchor. A nested English heading supports a title only.
A top-level section can also supply typed body blocks when they match the
replaceable English span. A title containing an English link stays English. Leading stat blocks stay English. The converter
withholds prose when it encounters unsupported HTML, unresolved links,
incompatible structures, omitted English links, or different numeric tokens.
It retains canonical English mechanics and uses English fallback for fields
with no overlay. Table text requires an eligible mapping and a representable
typed table. The measured ledger supplied no eligible roll-table results.

The converter regenerates the 2,998 mapped spell and feat drafts with the
[Foundry converter](foundry-german-conversion.md) on the pinned inputs. It
checks each generated draft's source locator, translation digest, Foundry
record and English digest. Pass `--drafts` to compare an existing draft
directory to the regeneration, including the editable metadata, typed
content and report. It emits only provisional review
states. Rights and editorial equivalence remain pending. No source mapping
or safe display conversion grants editorial approval.

`reconciliation.json` pins the input ledger by SHA-256 and counts every
mapping status. Each eligible source unit records its local locator, hashes,
English target and anchor, source field use, fallback, conversion diagnostics
and unresolved references.
`origins` identifies the source locator for each emitted entry field and
section, including when several pages contribute to one English entry.

The measured ledger has 39,751 source units, including candidate units
without staged translations. It contains 5,340 provisional mappings, 5,197
unmatched units, 28,682 exclusions, 266 conflicts and 266 units marked
missing translation. The converter emits 5,242 distinct provisional entries
from 5,339 source units, including 214 anchored journal units. One eligible
item supplied no safe title or body. The converted units cover spells,
feats, classes, class options, items, races, creatures, monster abilities and
rules.
