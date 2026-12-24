# Status log

One release or acceptance record is one file here, named `YYYY-MM-DD-<slug>.md`. [Current
state](../status.md) holds what is true now; this directory holds how it got that way.

This page has no list of entries, on purpose: a PR that adds a record edits no shared list. Browse the
directory, or render the index:

```sh
cargo xtask status-index    # writes target/docs-index/status.md (not committed)
```

## Add an entry

Add a file with front matter, then a `# ` heading. Do not edit an older entry.

```markdown
---
title: "Release 1.1.0"
date: 2027-01-05
kind: release
---

# Release 1.1.0, 2027-01-05
```

`kind` is `release` or `record`. Older entries can have `pin`: since 2026-12-24 a corpus pin records its
checks in its pull request, and the release entry links it. [The release guide](../releasing.md) says what a
release entry holds. It does not repeat the changes for readers. `date` equals the date in the file name. Keep local verification,
CI and deployment results apart. `cargo xtask check` validates the front matter and the links.
