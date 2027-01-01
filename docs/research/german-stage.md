# Local Foundry German staging

[#1454](https://github.com/phynics/cast-iron/issues/1454) inventories the pinned
`pf1e-de` 11.5.2 release ZIP for local research. Run from the repository root
with Python 3.12 or newer. On a Nix host use the development shell.

```sh
devenv shell -- python3 scripts/german-stage-nested.py /path/to/module.zip
```

The script verifies the archive SHA-256
`9be0f3a3f3e2b8adaea180bcebcc47addf429f2fe457a397dbb49643a87222d3`
and module revision before staging. It reads the ZIP directly, rejects unsafe
members and duplicate ZIP paths or JSON keys, and does not execute module scripts.
Each successful run prints a new private directory under `/tmp`. Keep the
directory, archive and any downstream mappings or packs outside Git.

Schema version 1 writes three UTF-8 files.

- `manifest.json` records the revision, archive hash, and each translation
  member's `source_path`, `pack`, raw file `sha256`, `entry_count`,
  `metadata` and `metadata_issues`. Metadata preserves every root field
  alongside `entries`.
- `records.jsonl` has one row per `entries` key. Identify it by
  `source_path` and exact `key`. Each row also carries `pack`,
  `translation_sha256`, the full parsed `value`, and `issues`. The record
  digest uses Python's default JSON separators with sorted keys, UTF-8 and
  `ensure_ascii=False`, as in the prior Foundry inventory. Array order is
  preserved. Issue paths are JSON Pointers relative to the record value or
  file metadata. A root issue has an empty path.
- `coverage.json` contains per-file entry totals, issue totals and counts
  for every node type and structural path, including containers. Paths use
  `*` for array items, dictionary keys such as page IDs, and undeclared
  fields. Metadata and record nodes have separate path prefixes.

A structure is supported for staging when the inventory has a known shape for
it. Unsupported nodes remain in the value, and the inventory walks their
descendants. The script flags blank strings and empty containers as observed
source conditions. It checks for names and descriptions on ordinary records,
names and pages on rule journals, names on actions, and names and text on
journal pages. Folder records are strings. Other fields are optional. A known
shape gives no assurance about translation quality, completeness against an
English entry, markup safety, or permission to publish. Mapping directives
and embedded markup stay local source data.

## Pinned archive results

The 26 translation files contribute 10,436 keys, including eight pack-folder
keys and ten rule journals. The nested inventory includes 548 journal pages,
6,087 actions, 277 context notes and 688 table results. It found 537 missing
descriptions (65 armor and shield records and 472 weapon and ammunition
records), 307 blank strings and two empty metadata objects from the folder
files. Every node in this snapshot matched a known structure. Two runs in
separate directories produced byte-identical copies of all three output files.
