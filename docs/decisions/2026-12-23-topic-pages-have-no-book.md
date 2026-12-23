---
title: "Topic pages have no book"
date: 2026-12-23
status: current
superseded_by: []
issues: [989]
prs: []
area: corpus
---

# Topic pages have no book, 2026-12-23

Refines [Book membership is derived from `source_ids`](2026-11-17-book-membership-is-derived-from-source-ids.md),
which stays current. The scope is in
[Scope of the format change before v1](2026-12-23-scope-of-the-format-change-before-v1.md), and the
format in [Topic pages](../corpus-format.md#topic-pages).

A page such as `Specific Rulesets` lists rules of ten books, and no book prints the page. It named one
of the ten, so it disappeared when the reader turned that book off, although nine others were on.

- **No corpus with a page without a book may be pinned before schema 11.** The code that reads such a
  page ships first. The pull request that pins the corpus raises `SCHEMA_VERSION`. The released app
  would otherwise take the listed books for the books of the page.
- **A tag marks the page, not the missing key alone.** A lost `source_ids` line on another page must stay
  an error.
- **The listed books are derived, and they are not membership.** The page would be a wrong member of ten
  books: it would raise their entry counts, answer their book filters and show one of their names. So
  the stub has a second list, `listed_books`, that only the question "does the reader see it" reads.
- **`catalog.bin` carries the listed books as the books of the row**, and the header line names these
  rows in `topic_pages`. The rows are positional, so they cannot take a new field without a new format,
  and the reader stops at a row with no book. The header key is absent without a topic page, so the
  bytes of today's library do not change.
- **A book filter does not find a topic page.** The filter asks for the entries of a book.
- **The search hint names the first listed book.** When a hidden topic page matches, the hint for
  inactive books needs a book that brings the page back, and any listed book does.
- **The page has no copyright line.** Each entry that it lists shows its own. The page keeps its license
  line and the link to the legal page, and the publication screen still asks for a license basis.
- **The import history gives up its row.** `history.toml` is frozen, but a `[[book_order.unplaced]]` row
  says in which book an entry has no place. For a page in no book that is false, and the coverage
  report would repeat it. `corpus-check` asks for the deletion instead of ignoring the row, so that the
  file holds no dead rows.
