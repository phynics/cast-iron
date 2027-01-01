---
title: "License notices say when a crate has no copyright line"
date: 2026-12-31
status: current
superseded_by: []
issues: [1096, 1418]
prs: []
area: licensing
---

# License notices say when a crate has no copyright line, 2026-12-31

This replaces [License notices of the Rust code](2026-12-25-license-notices-of-the-rust-code.md).
`crates/xtask/src/notices.rs` writes `crate-licenses.txt` and states which crates it covers. These
choices are not in the code:

- **Shown inside the Legal page, not as a link to the file.** The service worker answers a
  navigation in its folder with `index.html`, and an installed app has no Back button on a plain
  text page. The Legal page reads the file when the reader opens it.
- **A shell file, not a file fetched only on demand.** It must open offline.
- **The standard library has a checked-in notice.** Its code is in the WASM, but `Cargo.lock` does
  not name it. Its allocator, `dlmalloc`, is named with it.
- **A crate without a license file gets an answer** in `sources/license-answers.json`: the MIT text
  with the copyright lines that its repository publishes.
- **New: no copyright line is made up.** `erased`, `drain_filter_polyfill` and `wasm_split_helpers`
  publish none. The older decision built a line from the package authors, or named "the authors".
  An author field is not a copyright notice. The file now says that the sources have no copyright
  line, names the authors that the package names, and gives the license.
- **New: `wasm_split_helpers` is used under Apache-2.0.** Upstream publishes that text and no MIT
  text. The other two have no license text at all, so they keep the general MIT terms.
