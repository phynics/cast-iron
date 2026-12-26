---
title: "Retire corpus formats 1 to 3"
date: 2026-12-26
status: current
superseded_by: []
issues: [1143]
prs: []
area: corpus
---

# Retire corpus formats 1 to 3, 2026-12-26

The owner approved retiring the old authoring formats once the data repository had moved to
format 4. Its checks already use the current layout. Keeping three converters meant maintaining
two book layouts and a separate interpretation of archetype trades for obsolete files.

The last commit with all three converters is `6c42fc3b01cf3bce8df3028001f56b71c63babdf`.
The last published release with them is [v1.4.0](https://github.com/phynics/cast-iron/tree/v1.4.0).
Use that checkout to run `cargo xtask corpus-migrate <dir>` on format 1, 2 or 3 before using this
reader. The general migration command stays for future changes.

This decision concerns source files only. The library schema, installed libraries and the version
of `aliases.toml` are unchanged. The separate deity and template conversion also had nothing left
to change in the pinned corpus.
