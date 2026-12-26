---
title: "The headings and text of read rules are kept, up to 12 MiB"
date: 2026-12-26
status: current
superseded_by: []
issues: [1133]
prs: []
area: search
---

# The headings and text of read rules are kept, up to 12 MiB, 2026-12-26

Refs [#1133](https://github.com/phynics/cast-iron/issues/1133). It adds to [A search starts with the key press](2026-12-24-search-starts-with-the-key.md): the files of the rules are still not kept, but what a row needs of them is.

- **Every rule of a file that was read stays**, not only the listed one. The next letter lists other rules of the same file, and the lists of `grapple`, typed letter by letter, reach 41 of the 49 rule files of corpus v1.0.0.
- **The limit is 12 MiB of text and headings.** The text of all rules of that corpus is 11.3 MB, so no file is read twice today. `grapple` alone needs 9.4 MB. With a limit of 8 MiB, `stealth` typed letter by letter read 67 files in place of 46.
- **The cost is memory that stays.** The WASM memory never shrinks, so a session with several broad searches can hold about 11 MB more than before. A lower limit saves memory and reads files again; a file that was dropped is read as before.

The numbers come from a native run of the search over the compiled library, on the assumption that the page read the rules of every letter. A fast typist stops that reading, so a real session reads and keeps less.

In headless Chromium at phone size, with a key every 320 ms, typing `grapple` after a fresh launch read 9 rule files, each once, and Back from a rule read none. After seven searches the WASM memory was 85.5 MB, from 54.5 MB at the start.
