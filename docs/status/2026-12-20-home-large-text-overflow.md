---
title: "Home at 320 px and 200% text"
date: 2026-12-20
kind: record
---

# Home at 320 px and 200% text

The unmodified stylesheet at `62272010` reproduced a document width of 336 px
in Nix Chromium 156 and WebKit 27.2 at 320 × 700 and 200% text. That main
commit includes the Core Rulebook Contents readiness fix.
[#904](https://github.com/phynics/cast-iron/issues/904)
[#901](https://github.com/phynics/cast-iron/issues/901)

The Home headings “More categories” and “Shortcuts” kept their min-content
width as anonymous flex items. Their text reached x=336 and x=323
respectively, even though both heading boxes ended at x=296. Letting both
headings wrap reduced the document width to 320 px. Removing the category
cards and counts still gave 336 px. A fresh build of pinned corpus `v0.1.77`
produced a byte-identical manifest to the baseline. DejaVu Sans reproduced
the overflow and Liberation Sans fit in both engines. The past GitHub
Actions browsers' font selection is unverified.

Removing the skip link left the document at 336 px. Its 131 px height
at 200% text exceeded the 128 px offset, exposing a 3 px stripe. The
updated link moves fully above the viewport until focus and keeps room for
the focus ring on each side.

Offline Chromium and WebKit reloads showed the Home content and kept the
document within 320 × 700 and 390 × 844 at 100% and 200% text in both themes.
The four tabs kept their accessible names, Home's current marker and targets
at least 44 px in both dimensions. Tab (Alt+Tab in WebKit) revealed the skip link
with its focus ring. Enter focused main without changing the address.
Visual inspection also covered 1280 × 900 in both themes.
The offline run against the fresh site recorded zero console errors and
zero server requests in both engines with screenshot capture disabled.

The local project-path site build passed. Its packaged manifest matched the
freshly compiled manifest. The 3,722,351-byte WASM file matched the
baseline byte for byte.

The local `accessibility-reading.spec.ts --grep Keyboard` run passed all
14 cases, seven each in `chromium` and `webkit`. Both projects passed the
200% text case and the Core Rulebook focus walk.

The local `cargo xtask check` passed. Earlier site build and check attempts
exited with SIGTERM during compilation.
