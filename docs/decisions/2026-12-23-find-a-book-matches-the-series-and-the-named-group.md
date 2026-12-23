---
title: "Find a book matches the series and the named group"
date: 2026-12-23
status: current
superseded_by: []
issues: [973]
prs: []
area: ui
---

# Find a book matches the series and the named group, 2026-12-23

Refs [#973](https://github.com/phynics/cast-iron/issues/973). This replaces the bullet "Matching" of [Find a book is route state](2026-11-23-find-a-book-is-route-state.md). The placeholder promised `Title or series`, but only titles matched.

- **The series counts as text of the book.** `rise of the runelords` finds the volumes whose titles do not name the path.
- **A group name counts only from two words on.** `adventure path` and `player companions` find the whole group. `campaign`, `adventures` or `other` alone would add hundreds of books to the few whose titles hold the word.
- The comparison stays `cast_iron_search::normalize`, and the order of the matches does not change.
