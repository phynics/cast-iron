# Offline German translation review

The workbench reads a format 1 German [editable tree](../language-pack-format.md#editable-input) and the
native `language-pack conversion-context` JSONL for the exact English library under review. It runs
locally with Python 3.11 or later. Keep the English context, editable trees, reports, HTML and
downloaded batches in local scratch storage. Both German source publication holds still apply.

## Choose a batch

Run from the repository root. Use the dev shell on Nix. Set `scratch` to a private local directory
and `editable` to an existing German translation tree.

```sh
heavy cargo xtask language-pack conversion-context generated/content > "$scratch/context.jsonl"
review() {
    python3 scripts/german-review-nested.py --context "$scratch/context.jsonl" --tree "$editable" "$@"
}
review report --output "$scratch/coverage.json"
review export --target ref/example --html --output "$scratch/review.html"
```

The report defaults to Core Rulebook. Use `--book all`, another publication ID, or `--kind` to
change the scope. Repeat `--target` to open a small set of entries. Coverage counts each eligible
field once for every book membership, so a field can appear in several books. The queue lists
missing fields, fields on stale records and German fields with no eligible English destination.
`ready` means the field is present and its record digest matches English. It still needs review.

Open the exported HTML from disk. It contains the paired English and German values, the German
source metadata and per-field diagnostics. Body values show typed JSON, including links and
structure. Numeric and dice tokens, list and table structure, link destinations, and recognized
saving throw wording generate comparison flags. Provide `--glossary /local/terms.json` with a JSON
object mapping English terms to expected German wording for additional terminology checks.
Use the flags to guide comparison with the English and the cited edition before making a decision.

## Review or correct

Choose **Approve** or **Reject**, add a note for each decision and download the decision batch.
Save the downloaded file in scratch storage, then validate it against the current inputs.

```sh
review decide --batch "$scratch/review-batch.json" --output "$scratch/decisions.json"
```

For a correction, edit the German value and download the correction batch. A missing field can be
filled when the entry already has a current editable record with source provenance. Creating a
record from a new source requires adding its provenance through the editable pack workflow first.

```sh
review correct --batch "$scratch/corrections.json" --output "$scratch/corrected"
heavy cargo xtask language-pack compile-provisional generated/content "$scratch/corrected" "$scratch/compiled"
```

The corrected tree has a new pack revision, preserves the record's source metadata and marks the
modified records as drafts. The native compiler validates the complete typed overlay and resolves
links. Set `editable` to the corrected tree and export the revised fields again before approving
them. Each command requires a fresh output path and reads the input tree without modifying it.

Without a browser, use `export` without `--html` to create the JSON batch. Leave the exported
values and binding members intact. Add `decision` (`approve` or `reject`) and a nonempty `note`
to reviewed rows, or add a typed `replacement` value to corrected rows. Omit action members on
pending rows. Run the corresponding import command. Each import validates the whole batch before
writing its output.

## Decision artifact for field selection

`decide` emits a JSON object with `format_version: 1`, `locale: "de"`, and a `decisions` array.
Each row carries these members.

| Member | Meaning |
| --- | --- |
| `target` | Permanent English entry ID |
| `field` | Array of path components, for example `["title"]`, `["display", "benefit"]` or `["sections", "tones", "body"]` |
| `english_sha256` | Native review digest for the canonical English entry |
| `field_sha256` | Digest of the exact German field value as typed JSON |
| `provenance_sha256` | Digest of an object with `source_locator`, `source_revision`, `edition`, `rights_basis`, `notice` and the corresponding `notice_text` from the pack |
| `decision` | Explicit `approve` or `reject` for this version of the field |
| `note` | Reviewer's nonempty evidence or reason |

The two JSON value hashes are lowercase hexadecimal SHA-256 over the UTF-8 output of
`json.dumps(value, ensure_ascii=False, sort_keys=True, separators=(",", ":"), allow_nan=False)`.
A consumer must match every binding member against the current candidate before using either
decision. Reject duplicate actions within a batch and treat conflicting artifacts for the same
binding as unresolved. A changed field, English entry or source provenance requires a new
decision. An edit to another field can leave a decision for this field current. Record-level
`review` and pack revision do not participate in the binding. These artifacts are local editorial
decisions and carry no publication authorization.

Run the synthetic checks with `heavy devenv shell -- python3 scripts/test-german-review-nested.py`
on Nix.
