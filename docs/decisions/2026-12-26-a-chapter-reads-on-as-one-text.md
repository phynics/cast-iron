---
title: "A chapter reads on as one text"
date: 2026-12-26
status: current
superseded_by: []
issues: [1184]
prs: []
area: ui
---

# A chapter reads on as one text, 2026-12-26

Refs [#1184](https://github.com/phynics/cast-iron/issues/1184), decision C6 of the owner. The page
printed the names of the sections as links; it now prints the sections. The addresses of
[the first chapter pages](2026-11-09-chapter-pages-and-their-address.md) stay.

- **All of the chapter is drawn, not only what is near the reader.** Find in page, printing and a screen
  reader's list of headings need the whole text. The headings are there at once. The texts follow in
  parts of about 30 ms, the ones near the reader first, so a long chapter never blocks a phone.
- **The place in a chapter is a section and a distance, not an offset.** While texts arrive, the heading
  that the reader reads under is held where it is, and Back finds the same line although the page has
  another height at that moment.
- **Reading a chapter visits no entry.** A chapter can hold more than a hundred entries, so nothing goes to
  `Recently viewed`. `Continue reading` of the book opens the chapter at the section where the reader
  stopped, once they are past the first one. The point keeps the entry of that section too, so an older
  version of the app still finds its place.
