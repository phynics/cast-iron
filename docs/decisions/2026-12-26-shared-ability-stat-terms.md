---
title: "Shared abilities use one rule entry for stat notes"
date: 2026-12-26
status: current
superseded_by: []
issues: [1155]
prs: []
area: content
---

# Shared abilities use one rule entry for stat notes, 2026-12-26

The [stat notes](2026-12-25-a-stat-line-explains-its-terms.md) can now explain class features
([data issue 692](https://github.com/phynics/cast-iron-data/issues/692)). A stat block often
names a feature without saying which class granted it. A monk and a barbarian both have Fast
Movement, for example, but different bonuses and armor restrictions.

Use one shared ability page as the target. It can point to both classes, and its short line can
state what the versions share. The existing `stat_term` row carries that line. This also keeps
several features of one class distinct in a note, where the reader looks up each text by entry id.
