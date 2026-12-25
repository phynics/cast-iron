---
title: "A class page is the printed page with an index"
date: 2026-12-25
status: current
superseded_by: []
issues: [1082, 1083]
prs: []
area: ui
---

# A class page is the printed page with an index, 2026-12-25

The section switcher reached eight stops and no single feature. On a phone its row did not fit, and the
link to the spell list stood in the card and at the end of a page of 30,000 px. The owner chose one of six
drawn alternatives: the text stays as printed, in the printed order, and one index reaches every part and
every feature.

- **The index replaces the switcher.** A row for the class, each top-level heading, each heading under
  `Class Features` with its level, and the sections that the page draws (Options, Archetypes, Favored
  class options) with their number of items. The last row links to the spell list. The rows are in the order
  of the text and come from the body that is drawn (`class_sections::index_rows`).
- **On a phone it is a bar and a panel.** The bar has one line that names the part and the feature on screen.
  A tap opens the index at that row. Escape, a tap beside it or the focus leaving it closes it. When the
  panel opens, the bar goes to the top of the view, so the index has the same room from every place; the
  page under it does not move.
- **From 64rem it is a column that is always there,** and there is no bar. Both forms are one list in the
  document, so a screen reader meets it once. The column has no height of its own in the page grid
  (`contain: size`). A sticky item in the grid would give the rows beside it a share of its height.
- **A row of a feature is a jump, not a new page.** Its address is `?a=<anchor>`, as it always was. A move to a
  heading of the page on screen scrolls the page and puts the focus on the heading, as `?s=` does; it no
  longer builds the page again. This holds for every link to such a heading, also one in the text. It keeps
  the filters of the archetypes and options, and open disclosures.
- **The mark is per row.** The rules of `2026-12-22-class-table-stop-and-scroll-mark` stay (the reading line,
  the hold of a chosen place, nothing moves under a pointer) and now hold for headings with an anchor too.
- **`On this page` goes from prestige classes.** The index names every heading that it listed.
- **The card opens with a strip** of Hit Die, attack, good saves and skill ranks, in the short forms of the
  class tables (`+¾`, `Fort, Will`, `2 + Int`). A screen reader hears `+3/4 per level`. Class skills are one run
  of text.
- **The spell list box stands under the card** and `?s=spells` opens the page there. The section at the end of
  the page and the link in the Spellcasting line are gone. The box is one landmark with a link for the list
  and one for each level.
- **A prestige class gets the box too** when it has its own list, or when its text says that its spells are
  drawn from the list of a class. The box then names that class (`Sorcerer spell list`). The page loads the
  spell lists only when its text says so, because they are the largest index file of a class page.
- **The index is not tied to classes.** `views::page_index` takes rows, so another long page can use it.
