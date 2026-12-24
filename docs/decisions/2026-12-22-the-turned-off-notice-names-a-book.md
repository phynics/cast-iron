---
title: "The turned-off notice of an entry names its first book"
date: 2026-12-22
status: partly-superseded
superseded_by: ["2026-12-24-the-turned-off-notice-is-one-sentence"]
issues: [917]
prs: []
area: ui
---

# The turned-off notice of an entry names its first book, 2026-12-22

Refines [2026-11-22 The off line links to Manage books](2026-11-22-the-off-line-links-to-manage-books.md)
for the entry page. That entry stays current: the off line of a book page and of a chapter page
keeps its plain link, because the page's own heading names the book.

The notice on an entry page said only "This entry's book" and linked to the whole of Manage books,
where the reader had to find one book among more than 400. The `?q=` address of Manage books
([2026-11-23 Find a book is route state](2026-11-23-find-a-book-is-route-state.md)) came after the
first decision.

- **One book.** The notice names it: `This entry's book, {Book}, is turned off.` `Manage books`
  links to `#/books/manage?q={Book}`.
- **Several books.** An entry shows while any of its books is on, so the notice appears only when
  all of them are off. It names the first one and says how many others there are: `This entry's
  books, {Book} and 2 others, are turned off.` Before the link it says which books bring the entry
  back: `Turning on any one of the books lists it again.` The link finds the first book.
- **The first book is the entry's primary book**, the one that the line under the title shows first
  (a revision in force shows its own book there).
  The control beside it on that line opens the other books, so the notice does not list them. One
  entry has 20.
- **The link searches, it does not turn anything on.** The search takes a title, not an id, so a
  title that other titles contain (`Bestiary`) shows those books as well. Books are still switched
  only on Manage books.
