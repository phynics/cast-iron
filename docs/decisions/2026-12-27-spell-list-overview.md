---
title: "Choose a level from the spell lists overview"
date: 2026-12-27
status: current
superseded_by: []
issues: [1269]
prs: []
area: ui
---

# Choose a level from the spell lists overview, 2026-12-27

The owner chose A for both views. The overview follows Feat chains. One open
class keeps its neighbors close, and the arrow preserves one-press access to
the whole list. Reuse the class page cells so both routes give the same counts
and links. Native disclosures let Back reopen the chosen class.

Keep the [continuous list](2026-12-26-spell-levels-are-one-list-drawn-near-the-reader.md)
and its sticky heading. A filtered heading gives the original level total for
comparison. The level cells are fixed when their page loads, and each chunk
of spell rows draws once. Filtering creates new chunks, so neither needs to
patch individual links in place.
