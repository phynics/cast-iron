---
title: "The creature list has more filters and an order by CR"
date: 2026-12-22
status: partly-superseded
superseded_by: ["2026-12-26-a-list-has-a-strip-and-one-row-of-controls"]
issues: [910]
prs: []
area: ui
---

# The creature list has more filters and an order by CR, 2026-12-22

Replaces these points of [2026-11-07 Creatures: type and challenge rating filter menus](2026-11-07-creatures-type-and-challenge-rating-filter-menus.md):
the options are no longer links to one value, a choice no longer moves the focus to the button, a
menu's counts follow the other menus, and `CR` has a range instead of a find field. The numeric order
of ratings and the title case labels stay. The list works as
[the feat list](2026-12-22-the-feat-list-filters-by-several-types-and-a-name.md) does.

## Data

- **Two new facets, no version bump.** The compiler adds `creature_group` and `creature_subtype` to
  the search index, which already had `alignment` and `size`. The library grows by 7,346 bytes. A
  library without a facet shows no menu for it, and a link that names it narrows nothing instead of
  emptying the list.
- **The compiler says what is an NPC.** `creature_group` is `npc` for an entry of the corpus's `npc`
  store and for one that the corpus tags `npc`, else `monster`. The client never reads an id for it.
- **An alignment in prose is found under each alignment it names.** `chaotic good or chaotic evil` has
  both values, `Any alignment` has all nine, and a remark in brackets (`but see below`) is dropped.
  The entry keeps the printed words. Text that names none of the nine stays as printed. Rejected: a
  tenth value such as `Varies`, because a reader who looks for a chaotic evil creature would miss one.
- **A choice of subtypes is each of them**, by the same rule: `cold or fire` is found under both.
- **Size is the size of the first stat block**, as in search.

## Filters

- **A CR range is a shortcut for ticks.** The route holds the ratings (`facet=cr:5&facet=cr:6`), so old
  links and the search page need no second form, and a reader can still tick single ratings. Rejected:
  `cr=5-8` in the route, which would be a second way to say the same list.
- **Rows without data are counted, not silently dropped.** The library has no type, size or alignment
  for most NPCs (#926), so `Type: Humanoid` lists few of them. A line above the rows gives the number
  and the missing field. A creature with a type and no subtype is not counted, because it has none in
  print.
- **Two menus in view on a phone.** Six menus would push the first row below half of a 390 px screen.
  `Type` and `CR` stay, and `More filters` counts the ones in use behind it.

## Order by CR

- **One row per creature.** A creature with several stat blocks (the elementals) stands under the
  lowest rating that the CR filter keeps, or its lowest without one. Its place is the same in both
  directions. Rejected: a row under each rating, because the count line would no longer count the rows.
- **Groups are ratings.** The headings read `CR 5`, the sticky bar holds the ratings, and creatures
  without one are last in both directions under `No CR`. Rows keep the name order inside a group.
- **A short list keeps its headings.** At most 200 rows have no bar, as by name, but each rating has its
  heading, since the rows alone do not show it.
- **The order is no filter.** `Show all` keeps it, and a new order starts at the first group.
