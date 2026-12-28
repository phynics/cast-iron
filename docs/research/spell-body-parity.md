# Reading spells from the body

[Issue #134](https://github.com/phynics/cast-iron/issues/134) starts with the
[proof required before removing duplicate fields](../decisions/2026-12-22-body-owns-printed-values.md).
The format 4 compiler still uses `[fields]`. The separate audit reads the same pinned
corpus and builds its candidate in `target/spell-parity/`. It never edits a source file.

```sh
cargo xtask fetch-sources
cargo xtask content
cargo xtask spell-parity
```

The audit selects every entry of kind `spell`, including the three under `ref/carried/`.
It compares every printed field, including absent values and array order. The summary
stays in the header for the spell lists. A difference prints the id, field and both
values. A refusal prints the id, row, printed text and reason. Either stops the
candidate build after the last spell. On agreement it compiles the candidate through
the usual checks and compares the manifests after verifying every stored and decoded
file in both libraries.

## Format 4 comparison, 28 December 2026

Corpus `v1.0.0` at `6e7cb3c784b15fdbf5291da63ae057a363bb0991` has 3,030 spells.
Counts below are spells with a value, counting a list once. The comparison also
checks every spell without that value.

| Field | Present | Different | Refused rows |
|---|---:|---:|---:|
| `casting_time` | 3,030 | 0 | 0 |
| `components` | 3,030 | 0 | 0 |
| `descriptors` | 1,250 | 0 | 0 |
| `duration` | 3,030 | 0 | 0 |
| `effects` | 3,028 | 0 | 0 |
| `levels` | 3,030 | 0 | 0 |
| `range` | 3,029 | 0 | 0 |
| `saving_throw` | 3,030 | 0 | 0 |
| `school` | 3,030 | 0 | 0 |
| `spell_resistance` | 3,030 | 0 | 0 |
| `subschools` | 1,075 | 0 | 0 |

All 3,030 spells matched across the 11 printed fields. There were no unrecognized
rows or blocks. The reader left all 2,712 summary lines with their existing attribution.

With the compiler based on `3ace1b3c`, both builds produced `v60979632a4856b8b`
(schema 11). The manifests matched and all 287 files passed both hash checks.
A separate `diff -qr` of the two content directories found identical bytes in
all 575 files, including the manifest and all 16 spell shards in both forms.
The six files in the two report directories also matched.

## Cases the drift check alone cannot prove

- Two spells give a subschool and 23 give descriptors within the school row.
  Drench prints its subschool and descriptor in `conjuration (Creation) [water]`.
  Fire Shield prints `[fire or cold]`. The library stores the two descriptors in
  alphabetical order. A note such as `[see text]` supplies no descriptor.
- Gate exposed the only mismatch on the first run. Sorting every list reversed
  its printed `creation, calling`. The reader keeps ordinary lists in printed order
  and sorts only bracketed descriptor alternatives.
- 1,092 spells group classes under several levels. The library keeps class order
  across those groups, with Bloodrager before Bard in all 69 spells that name both. A malformed line or
  repeated class invalidates the entire level list.
- Eight spells have two effect rows. `Target or Targets` and `Area or Target` are effect
  labels. The reader refuses unknown labels. A link contributes its displayed words and the text keeps its punctuation.
- Torrent of Elemental Rage has no range row. Fey Gate and Spherescry have no effect
  rows. The reader leaves those fields absent.

## What remains

There are no spell field discrepancies to send to the data repository for this pin.
The next spell step is to exercise the format 5 reader and writer on a copy without
the duplicate keys, keeping the summary. Require the same library bytes again before
changing the corpus. Repeat this audit if the pin changes first.

This comparison establishes equivalence to the pinned transcription. It cannot tell
whether both copies inherited the same mistake from an import.
