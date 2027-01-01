# Offline German machine translation

This local experiment for [#1483](https://github.com/phynics/cast-iron/issues/1483)
produces a separate provisional candidate tree. It has no authority to replace
existing translations. Keep the model, context, cache, report and both trees
outside the checkout. The website does not download or run the model.

## Reproduce a small batch

Use an existing compiled English library and its native xtask. For the pilot,
the [Argos package index](https://github.com/argosopentech/argospm-index)
listed translate-en_de 1.3. The local archive had SHA-256
`6cd847f0c06c9c66013e6b0932e07fd54a6d90894659c02bf6c5247b72fb25b1`.
Use the extracted directory containing `sentencepiece.model` and `model/` as
`MODEL`. The pilot used CTranslate2 4.8.5 and SentencePiece 0.2.1 on CPU.
The script reads local files only. Point `WORK` at a private scratch directory.

```sh
heavy devenv shell -- target/debug/xtask language-pack conversion-context generated/content > "$WORK/context.jsonl"
heavy nix shell --impure --expr 'let p=import <nixpkgs> {}; in p.python3.withPackages (s: [s.ctranslate2 s.sentencepiece s.pyyaml])' --command python3 scripts/german-machine-nested.py \
  --context "$WORK/context.jsonl" --model "$MODEL" --cache "$WORK/cache.db" \
  --core --limit 64 --out "$WORK/run"
heavy devenv shell -- target/debug/xtask language-pack compile-provisional generated/content "$WORK/run/editable" "$WORK/compiled"
heavy devenv shell -- target/debug/xtask language-pack check-provisional generated/content "$WORK/compiled"
heavy devenv shell -- python3 scripts/test-german-machine-nested.py
```

The script verifies the supplied context byte for byte against native output.
Core entries come first, shortest serialized bodies first within each group,
then permanent ID. A small batch favors short entries and cannot predict
whole-library coverage. Remove the limit for all Core entries. Remove both
selection flags for the entire library. Use `--scope titles` or `--scope bodies`
to restrict inference. Each run needs a fresh output path.

## Expand beyond Core

After a Core pass, use `--exclude-core --scope bodies --kind spell` in place of
`--core --limit 64` in the machine command. Repeat with `feat`, `creature` and
`item`, giving each run a separate output directory. An entry that cites Core
and another publication stays in the Core pass. Selection happens before the
limit. To make checkpoints, increase the limit between runs with the same
cache and use only the latest tree per kind when composing the pack.

The default is one inference worker. Use `--workers 4` to send independent
batches to four model workers on the same CPU. Each worker uses one thread.
The caller writes results to SQLite in batch order. Keep the machine output
separate from the inputs to the [field compositor](german-field-composition.md)
until its English context and source priorities can be checked. Count the
selected fields after composition, since multiple sources can cover one ID.

## What can be reused

SQLite commits each batch of up to 64 segments. Resume with the same cache.
The segment key covers exact English text, locale, glossary, pipeline revision,
model files, runtime and tokenizer. Changed text gets a fresh key. An unchanged
segment can be reused even if other parts of the entry changed. Each output
record binds to the current English digest. Use `--cached-only` to inspect a
partial run without further inference. A stored failed prediction remains
withheld until the inputs change or a fresh cache is used.

## Limits

The model receives plain segments. The script reconstructs typed formatting,
link destinations and anchors, lists and simple tables from English. It
withholds a whole prose span if any required part fails validation. It skips
protected blocks and leaves heading titles and display fields to other sources.
The glossary provides exact segment translations and required terms within
sentences. Change it with `--glossary` and review the effect on the report.

Read `report.json` for model hashes, counts and rejected IDs. The sections count
is the number of entries with section overlays. Passing structural and numeric
checks cannot establish fluent German, correct rules terminology or equivalent
meaning. Inline boundaries can interrupt sentence context. Review the result
against English before approving any field. No redistribution decision follows
from this experiment.
