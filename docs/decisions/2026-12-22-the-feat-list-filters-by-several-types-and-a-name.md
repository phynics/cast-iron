---
title: "The feat list filters by several types and a name, and shows prerequisites"
date: 2026-12-22
status: current
superseded_by: []
issues: [919]
prs: []
area: ui
---

# The feat list filters by several types and a name, and shows prerequisites, 2026-12-22

Replaces three points of [2026-11-07 Feats filter menu](2026-11-07-feats-filter-menu-in-place-filtering-chain-marker-and-recents.md)
for the feat list: the type options are no longer links to one type, a choice no longer closes the
panel and moves the focus to the button, and a type that no active book holds is named by the button.
The chain marker, the recents and the rest of that entry stay.

- **Several types mean any of them.** `Type` is the multi-select menu that search and the spell lists
  use. A feat has several types (`Combat`, `Style`), and a reader who ticks two is widening the list,
  as in search. The panel says so in one line, because the count alone does not explain it. The route
  repeats the `facet=` pair, so a link with one type still works.
- **The counts leave out their own menu.** A type's count is taken under the name and the other menus,
  not under the ticked types. Otherwise a tick would set every other count to the overlap.
- **The page is not rebuilt for a choice or a name.** The router keys the page by kind and book
  (`live_list::page_key`), and the page reads the rest from the route. The panel, the focus and the
  scroll position therefore stay. A tick is a history entry and typing replaces one, as on the spell
  lists.
- **Only the feat list, for now.** `categories::filters_in_place` names the kinds. The creature list
  joins it with #910; the other kinds keep their single-choice menus. `list_filter.rs` and
  `live_list.rs` hold nothing about feats except the prerequisite lines and the chain marks.
- **The prerequisites are a file of their own.** The list knew only the catalog, which has no
  prerequisites, and the entry shards are far too large to read for a list. The compiler writes
  `feat-prerequisites.json`: the id and the plain line of each feat that has one. It is additive, so
  `SCHEMA_VERSION` stays 9: an installed app does not read the file, and this app shows a library
  without it with no lines. The list waits for the file before it draws, so that no row grows later.
  Rejected: the catalog (every page would read the text, and its format would change) and the text of
  the search index (the field is not marked there).
- **One line, cut.** A line is as long as 531 characters. One line keeps the height of a row
  independent of the text; the entry has the whole. The words are the printed ones, with links and
  emphasis removed. The field is free text (`Knowledge [any]`), so the compiler removes only complete
  links and leaves the rest as it is.
- **A revision's own prerequisites.** While a revision is in force its row shows the revision's line,
  or no line when the revision has none, because that is the feat the entry page shows.
