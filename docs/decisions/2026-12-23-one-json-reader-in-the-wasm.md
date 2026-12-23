---
title: "One JSON reader in the WASM, and clippy holds the sort rule"
date: 2026-12-23
status: current
superseded_by: []
issues: [1003]
prs: []
area: process
---

# One JSON reader in the WASM, and clippy holds the sort rule, 2026-12-23

Refines [the sort helper decision](2026-11-22-one-stable-sort-helper.md) and [the WASM cuts without a speed cost](2026-11-22-wasm-cuts-without-a-speed-cost.md). Refs [#1003](https://github.com/phynics/cast-iron/issues/1003).

- **One reader.** `serde_json` is generic over its input. The library files are read with `from_slice`; the saved worksheets, weapons and reading place used `from_str`, which linked a second copy of the reader (65,672 bytes before the shared parts are counted). They now pass `text.as_bytes()` to `from_slice`. The accepted text is the same: a `&str` is valid UTF-8 already.
- **The sort rule had come back.** Four sorts and three `collect()` calls into a map or set were added after the decisions of 2026-11-22 and linked the generic sort again. They use `cast_iron_sort`.
- **The guard.** `crates/web/clippy.toml` disallows the `slice::sort*` methods and `serde_json::from_str`; `crates/schema` and `crates/search` link to the same file. `cargo xtask check` runs clippy with `-D warnings`, so the next one fails there. Tests, examples and the native crates are free to use both, because the WASM does not link them. Clippy cannot see a `collect()` into a `BTreeMap` or `BTreeSet`; that part of the rule stays with the reviewer.
