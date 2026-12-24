---
title: "A book page lists its entries"
date: 2026-12-24
status: current
superseded_by: []
issues: [1014]
prs: []
area: ui
---

# A book page lists its entries, 2026-12-24

The owner chose this design from drawings of real books. The old page had links to the kind lists
(`In this book`) and, under them, a tree of the rules (`Contents`). For most books that tree was one long
list named `Page order` or `Unpaged`, because only 16 books have known chapters, and the entries that
readers look for were on other pages.

- **Up to 30 entries, one list in page order.** The limit is a constant in the client
  (`book_list::ONE_LIST_MAX`). 277 of the 445 books with entries are this short. To choose between kinds
  that hold a few entries each is more work than to read them all.
- **More entries, a strip of parts.** The parts are the known chapters, then the kinds, the largest first.
  Rules are a part too: a book without chapters has no other way to its rules, and in a book with chapters
  the part has the rules that no chapter places.
- **`Chapters` stands out from the kinds.** It is the order of the book and no kind of entry, so a thin rule
  parts it from them, and it has the accent colour while another part is open. The open part stays the only
  filled one. The owner asked for this after seeing the page.
- **A list by page is no chapter.** `Page order` and `Unpaged` are names that the corpus tools gave to lists.
  `cast_iron_schema::books::is_page_list` names them for the client and the corpus checks. An entry of such a
  list has the crumb of its book alone, and previous and next cross no chapter there.
- **14 books open on `Chapters`.** The chapters of the other two of the 16, Monster Codex and NPC Codex, hold
  only kinds with a list page, so none is listed and the two open on their largest kind. Their page order
  still needs the page numbers.
- **`Chapters` lists the chapters only.** The sections under them are on the chapter pages. The old tree had
  them all on the book page, so the last chapters of a rulebook were many screens down.
- **Every kind has the find field,** however small it is, so the page has one form and the field does not
  come and go between kinds.
- **The page number comes from the entry files.** The catalog has no page and no challenge rating. A list
  draws its titles at once and reads the files of its entries after that, in the order of the list. The
  alternative, a page table in the library, needs a schema change and a new download for every reader.
  Page order needs no number in a book without known chapters, because its tree is in page order. In a book with
  chapters it waits for the files, and a status line says so.
- **A long list is drawn 80 rows in each frame,** so the first screen of 2,790 items is not late. Back draws
  it whole, because it must be as high as before to scroll to its place.
- **The state is the address,** by the same rule as
  [Find a book](2026-11-23-find-a-book-is-route-state.md). The first part has the plain address, so one page
  has one address.
- **Old addresses still work.** `?c=` marks a chapter. When it names a row inside a chapter, it opens the
  chapter page at that row. In a book without chapters it marks the entry in the list. The chapter pages
  `page-order` and `unpaged` open the book.

The links to the kind lists filtered by a book (`#/browse/kind/<kind>?source=<id>`) are gone from the book
page. The lists stay, and chapter pages still link to them.
