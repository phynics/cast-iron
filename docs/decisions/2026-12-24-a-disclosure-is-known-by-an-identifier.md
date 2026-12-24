---
title: "A disclosure is known by an identifier"
date: 2026-12-24
status: current
superseded_by: []
issues: [1066]
prs: []
area: ui
---

# A disclosure is known by an identifier, 2026-12-24

Refs [#1066](https://github.com/phynics/cast-iron/issues/1066). Back opens the disclosures that the reader
had open. It covered the entry page only, and knew a disclosure by the text of its summary. This replaces
the known limit about the source fold in
[2026-12-24 One owner](2026-12-24-one-owner-for-the-place-after-back.md).

- **The memory covers each `<details>` with `data-keep`, on any page.** Today these are the disclosures of
  an entry page, the feat chains with their branches, and the folds of printings in a list by kind. A new
  disclosure that can hold a link gets the attribute, and needs nothing else.
- **The value does not change with the words or the counts in the summary.** `Show all 104` is `more`, a
  chain is the id of its feat, and a fold is the kind, the parent and the title that make its printings
  one rule. A group of links by book has the title of the book.
- **The key is the path of the identifiers around it.** A value only has to differ from those beside it.
  One feat can stand in two chains.
- **A new entry of a page that stays built takes over the disclosures that the entry before knew**, and
  not each one on screen. A list by kind can have hundreds, and the saved record has a bound.
- **A `toggle` of the app is known by its element.** A chain that Back opens again therefore does not
  rewrite `?open=` in the address, as one that the reader opens does.
- **The saved record has format 2**, because its keys mean something else. A record in format 1 is ignored
  once, after the update.

## Another tab changes the books

The page is built again for another set of books. It is held at the offset and at the first link in view,
as after Back, and its disclosures open again. A change that the reader makes on the page itself does not
hold it. When the book of that link is the one that was turned off, the offset alone counts.

The folds of printings on the Search page are not covered.
