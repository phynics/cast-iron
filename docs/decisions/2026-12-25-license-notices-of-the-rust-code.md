---
title: "License notices of the Rust code"
date: 2026-12-25
status: superseded
superseded_by: ["2026-12-31-license-notices-name-missing-copyright-lines"]
issues: [1096]
prs: []
area: licensing
---

# License notices of the Rust code, 2026-12-25

`crates/xtask/src/notices.rs` writes `crate-licenses.txt` and states which crates it covers.
These choices are not in the code:

- **Shown inside the Legal page, not as a link to the file.** The service worker answers a
  navigation in its folder with `index.html`, and an installed app has no Back button on a plain
  text page. The Legal page reads the file when the reader opens it.
- **A shell file, not a file fetched only on demand.** It must open offline. It was 179 KB, about
  15 KB compressed, on the day of this decision.
- **The standard library has a checked-in notice.** Its code is in the WASM, but `Cargo.lock` does
  not name it. Its allocator, `dlmalloc`, is named with it.
- **A crate without a license file gets the MIT text** with the copyright lines of its repository
  or its authors (`sources/license-answers.json`). Each such crate offers MIT. Where the authors
  name none, the line names "the authors" of the crate.
