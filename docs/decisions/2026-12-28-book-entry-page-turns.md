---
title: "Page turns follow the book’s default list"
date: 2026-12-28
status: current
superseded_by: []
issues: [1343]
prs: []
area: ui
---

# Page turns follow the book’s default list

An entry link can carry the book but has no filter or sort setting. Two people opening
the same link should find the same next page, even if one started in a filtered list.
Back returns to the reader’s filters and sort order.

- In a short book shown as one list, follow its page order under each heading and
  continue into the next heading.
- In a longer book, stay within the same kind of entry and follow its default A to Z
  order, including titles grouped with a base title. The book’s own rows remain
  available even if the reader turned it off for general searches.
- Rules in longer books keep the [Contents order](2026-11-10-one-flattened-reading-order-per-book.md).
  A chapter page still turns to another chapter. A link without a book still has no
  page turns.
