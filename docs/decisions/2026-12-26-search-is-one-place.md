---
title: "Search is one place with one list"
date: 2026-12-26
status: partly-superseded
superseded_by: ["2026-12-26-named-fields-on-a-phone"]
issues: [1081]
prs: []
area: search
---

# Search is one place with one list, 2026-12-26

Closes [#1081](https://github.com/phynics/cast-iron/issues/1081). The owner chose this drawing from three.
Quick search and the results page showed the same matches in two forms, with two orders and two ways to
narrow them. DESIGN.md, "Search", has the form. These points are not in the code:

- **The field stands in the frame of the app, not in the page.** iOS shows its keyboard only when a field
  gets the focus during the tap itself. A page that the router builds comes later than that. So the field is
  in the document from the start, hidden on every other page, and the tap shows it, focuses it and then
  changes the address.
- **Search is a page and not a layer.** It has its own step in the history. Typing replaces that step, and a
  choice of a kind or a filter adds one. `Cancel` and Escape go back to the page before the search, however
  many choices came in between.
- **The order is the engine's, but for the names that the typed text begins.** The list now answers while
  the reader types, so it keeps the rule of Quick search: when scores are nearly equal, the shorter name is
  first. A name also stands before its own variants, `Power Attack` before `Power Attack, Mythic`. This is
  done on the first matches of the page (`search_run::names_first`), not in the engine.
- **The number of a kind counts rows.** The filters of the results page counted documents, so `Rules` said
  604 above a list of 537: printings of one rule share a row. The strip and the count above the list now
  come from the same rows. The numbers inside a filter menu still count entries, because the engine counts
  them for each value without building the rows.
- **A search from a list keeps the kind and the filters of the list**, as Quick search did. The strip shows
  the kind, and `All` widens the search with the same words. There is no pill for the kind.
- **A search is remembered when the reader uses it**: Enter, or a row that they open. Quick search left out
  the second, because its own list was only a preview.
- **The Tools row of the empty Quick search is gone.** Tools is a tab, and Home lists each tool with saved
  work.
- **Ctrl+F and Command+F open Search on every page**, as they did. `/` does the same outside a text field.
- **Down moves the focus to the rows.** Quick search kept the focus in the field and marked a row with
  `aria-activedescendant`. The rows are plain links now, so Tab, a screen reader and a long press work on
  them as on every other list.

## What it replaces

Quick search as a layer, its suggestions, its highlight and its scope pill, and on the results page the
`Filters` panel, the sidebar, the row of quick kinds and the `Book sections` fold. The address of a search
did not change, and saved and shared searches open as before.
