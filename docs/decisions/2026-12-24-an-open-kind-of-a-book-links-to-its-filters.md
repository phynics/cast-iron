---
title: "An open kind of a book links to its filters"
date: 2026-12-24
status: current
superseded_by: []
issues: [1014, 1054]
prs: []
area: ui
---

# An open kind of a book links to its filters, 2026-12-24

[The book page](2026-12-24-a-book-page-lists-its-entries.md) lost its links to the kind lists limited to the
book. A reader could then filter the feats of one book by type, or its items by price, only by way of a
chapter page. The owner asked for a link.

- **A link, not filters on the book page.** The full list has the menus, their panels and the pills. A second
  place for them would be a second list to keep.
- **`Filter` stands beside `Sort`,** so the page keeps its height on a phone.
- **Only a kind with a filter menu has it** (`categories::has_filters`, which reads the menus of the list).
  Rules have no list, and classes and races have groups under headings.
- **The text of the find field goes along** when the list has a name field. The order does not: the list has
  no page order.
