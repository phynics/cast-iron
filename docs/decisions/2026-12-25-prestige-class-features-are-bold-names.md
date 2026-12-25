---
title: "The features of a prestige class are the bold names of its text"
date: 2026-12-25
status: current
superseded_by: []
issues: [1122]
prs: []
area: ui
---

# The features of a prestige class are the bold names of its text, 2026-12-25

A base class prints each feature under a heading. A prestige class prints it as a paragraph that starts with
a bold name, `**Hail of Arrows (Su):** ...`. Its index therefore listed the parts only.

- **The client reads the names.** The corpus, the library format and the published ids stay. A heading for
  each feature would change 115 entries and the look of their pages.
- **The place is the paragraph.** It gets the anchor that a heading of that name would have (`hail-of-arrows`).
  The anchor comes from the name alone, so text that is added before it changes no address. Only a name that
  the page already uses as an anchor gets a number.
- **The class table separates a feature from its options.** Some features list options that are printed in the
  same way. Two or more names in a row that the Special column lacks, after one that it holds, are options and
  get no row. One such name alone is a feature that the table spells in another way. A paragraph with several
  bold names is a list of choices and gets no row.
- **The level is the first level of the table that names the feature.** A name that the table lacks has none.
- **A native test reads every prestige class** and holds the names without a row. A class that is new in the
  corpus and lists options fails that test until someone has read its text.
