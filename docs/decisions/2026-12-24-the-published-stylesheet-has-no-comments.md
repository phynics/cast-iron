---
title: "The published stylesheet has no comments and indents"
date: 2026-12-24
status: current
superseded_by: []
issues: [1026]
prs: []
area: releases
---

# The published stylesheet has no comments and indents, 2026-12-24

Refs [#1026](https://github.com/phynics/cast-iron/issues/1026).

- **What.** `cargo xtask build-site` removes the comments, the blank lines and the white space at either end of each line from the stylesheet in `dist/`, then names the file after its new bytes (`crates/xtask/src/stylesheet.rs`). `web/styles.css` stays as people write it, and `trunk serve` serves it unchanged.
- **Why not a minifier.** Trunk's own (`minify`) rewrites `(min-width: 48rem)` as `(width>=48rem)`, which Safari before 16.4 does not read: the layout would break on versions that [the precompressed library](2026-11-27-precompressed-library.md) supports, and no test covers them. Another minifier would be a new tool in the development shell, CI and Pages. The strip gives about 95% of the compressed saving and rewrites no rule.
- **Limits.** The step fails the build on text it could misread: a comment, string or `url()` without an end, an unquoted `url()` that holds a quote or `/*`, and an escaped space outside a string.
