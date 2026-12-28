---
title: "The label of a stat line opens a note with its terms"
date: 2026-12-25
status: partly-superseded
superseded_by: ["2026-12-26-shared-ability-stat-terms", "2026-12-27-creature-attack-links", "2026-12-27-touch-a-creature-rule"]
issues: [1155]
prs: []
area: ui
---

# The label of a stat line opens a note with its terms, 2026-12-25

The owner chose this from six drawn alternatives and tried it as a prototype. It adds to
[the inline rule previews](2026-12-16-inline-rule-previews.md), which stay as they are for links in
prose: a preview needs a pointer that hovers, and a stat line on a phone has none.

- **One mark for a line.** The bold label is a button with a dotted underline. The words of the line
  get no new links, so the printed line stays calm.
- **Names are matched when the library is built.** The app would need every feat and spell in memory
  to do it. A name that several entries share, or that none has, gets no text.
- **The matches are in the entry, as `stat_terms`, and the texts in `stat-terms.json`.** The page
  knows its marks without another file, so nothing changes after it is drawn. The texts are read when
  the first note opens. The ids are full and not positions in the file, so that a new spell does not
  change every file of creatures in an update.
- **They are no `links`.** The reverse links and `Refers to` do not know them.
- **`SCHEMA_VERSION` stays.** An older app ignores the key and the file; an older library has
  neither, and no label is marked.
- **The creature's own ability wins over the rule of the same name**, because its text says what this
  creature does. Its text is read from the page and not stored twice.
- **A native popover.** The browser gives the second press, the press elsewhere, Escape, the state
  for a screen reader and the tab order. A browser without popovers shows plain labels.
- **The books of the reader decide.** A term whose books are all off is left out, the page is that of
  a book that is on, and a revision that is on replaces the text of its feat.

A class feature of an NPC (`sneak attack`) and a word without a label (`Huge`) have no written line,
so they get no text.
