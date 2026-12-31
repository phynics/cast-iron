---
title: "Source kit notices and official tool archives"
date: 2026-12-31
status: current
superseded_by: []
issues: [1348]
prs: []
area: licensing
---

# Source kit notices and official tool archives, 2026-12-31

- A source kit carries tools as the official upstream release archives, not as Nix store paths.
  A rehearsal used 111 store paths, whose notices were not reviewed. The base
  system (glibc, linker, Python, Perl, Git) stays a prerequisite that the kit does not carry.
- A crate without a license file gets the upstream text at a named commit
  (`sources/crate-notices.toml`). In the source kit, package authors in `Cargo.toml` are never
  turned into a copyright line, and a canonical license text is not put in place of a missing
  upstream one. A crate with no text stays `incomplete` and the kit lists it as unresolved.
  The app's `crate-licenses.txt` still follows
  [the decision of 2026-12-25](2026-12-25-license-notices-of-the-rust-code.md).
- Where a crate offers a choice of licenses and upstream holds the text of one only
  (`wasm_split_helpers`, `wasm_split_macros`: Apache-2.0), the kit uses that license.
- Where the commit that a crate records is gone (four Leptos crates), the row names a commit
  with the same version and source files, and keeps the recorded one in `recorded_commit`.
- The Binaryen version is the default of the pinned Trunk release. A Trunk bump checks it.

These rows record evidence. They are not a legal review of redistribution.
