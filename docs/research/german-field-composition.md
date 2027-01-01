# Compose local German fields

[#1484](https://github.com/phynics/cast-iron/issues/1484) composes a format 1 German
[editable tree](../language-pack-format.md#editable-input). The default scope
is Core Rulebook. Add `--all-books` to compose Foundry, editorial and machine
fields across the current English library. In all-books mode, PRD can also supply
feat titles from PF1 Expertenregeln or PF1 Ausbauregeln: Magie when the English
entry cites Advanced Player’s Guide or Ultimate Magic, respectively. The PRD
locator must attribute only the title. Other PRD fields remain limited to Core
Rulebook.
Use the native conversion context for the English library that will read the
pack. Keep inputs, output and lineage in private local storage and outside Git.
Both [German source publication holds](german-source-review.md) apply.

Run from the repository root in the development shell on Nix. Set the shell
variables to your local paths. The output directory must be new.

```sh
heavy cargo xtask language-pack conversion-context "$english" > "$scratch/context.jsonl"
python3 scripts/german-compose-nested.py \
    --context "$scratch/context.jsonl" --foundry "$foundry" --prd "$prd" \
    --machine "$machine" --decisions "$decisions" --output "$scratch/composed"
heavy cargo xtask language-pack compile-provisional \
    "$english" "$scratch/composed/editable" "$scratch/compiled"
heavy cargo xtask language-pack check-provisional "$english" "$scratch/compiled"
```

Supply only the input options you have. Repeat an option for multiple trees or
decision artifacts. Use `--foundry` for the validated Foundry bulk output
(11.5.2, mapped against Foundry v11.11). Use `--prd` for validated PRD fallback output. Its PRD locator names the added fields. The
composer uses that attribution and confirms any copies of Foundry fields against
the independent Foundry input before using their decisions. The English entry
digest must match for every field. Incompatible source editions stay out of both scopes.

A machine input uses `notice = "machine"`, `edition = "PF1 v1.2.10"` for the
v1.2.10 context, `source_locator = "machine/<English ID>"`, a lowercase 64-digit
hexadecimal `source_revision`, and `review = "provisional"`. For other context
versions, use that context's exact corpus tag in the edition. The pack carries
a German and English machine translation notice in the existing reader notice
list. Mixed notices retain the notices of every selected source. English keeps
the permanent entry ID, sections, links and typed mechanics. The composer checks
body spans for preserved numbers, required links and structure. Native compilation
checks the complete typed overlay and its link targets before local installation.

## Decisions and priority

Export decisions using the protocol in
[#1494](https://github.com/phynics/cast-iron/pull/1494). Supply the original
input tree against which each decision was made. A corrected workbench draft
goes in `--editorial` and can contribute its explicitly approved fields.
Original editorial submissions use the exact context edition as for machine
input. Source-derived corrections retain the corresponding source's provenance.
Corrections from a composed tree can use the recorded combination of matching
editions. The same PRD field and publication limits apply to those corrections.
When a composed machine-bearing record returns from the workbench, the entire
record remains eligible only for provisional preview. To approve a non-machine
field independently, review its original source tree.
A decision applies only when the target, path, English digest, German field
digest and provenance digest still match. Rejection bars that candidate.
Contradictory actions on a binding or differing values tied at the highest
priority leave the field in English.

The order is explicit editorial approval, verified Foundry, verified PRD,
provisional machine, then English. Use `--accepted` for an existing trusted
tree carrying reviewed records. The composer preserves those current fields
ahead of new selections and withholds unchecked additions to such a record.
Review is record-wide in the native pack, so a new overlay that contains
unchecked or machine text is provisional. A new non-machine overlay is reviewed
only when every selected field has explicit approval. The native reader displays
English for omitted fields and keeps provisional overlays behind the local
preview setting.

Open `lineage.json` beside `editable/` to inspect the per-field selection,
chosen origin and candidate dispositions. It also lists decision bindings that
could not be applied and input IDs outside the current English context or Core
Rulebook. Keep this sidecar with the editable tree. The native pack compiler
reads only `editable/`.

Run the original synthetic tests with
`heavy devenv shell -- python3 scripts/test-german-compose-nested.py` on Nix.
