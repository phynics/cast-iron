---
title: "The affliction and trap filters read search facets"
date: 2026-12-23
status: current
superseded_by: []
issues: [931]
prs: [1023]
area: ui
---

# The affliction and trap filters read search facets, 2026-12-23

The lists filter by the statistics that
[the compiler reads from the printed rows](2026-12-22-affliction-and-trap-statistics.md). Both work
as [the creature list](2026-12-22-the-creature-list-has-more-filters-and-an-order-by-cr.md) does:
menus of several values, a name field, and for traps the CR range and the order by CR.

## Data

- **The values are search facets, not the typed keys.** The compiler writes `trap_type`, `cr` and
  `affliction_save`. `crates/web` still does not turn on the schema feature `printed-fields`, so the
  WASM holds no reader for the keys, and `SCHEMA_VERSION` and `INDEX_FORMAT_VERSION` stay. Rejected:
  turning the feature on, which would make the list read every entry to filter it.
- **A trap of two types is under both.** `mechanical and technological` is `mechanical` and
  `technological`.
- **A save is never guessed.** The facet is the saving throw that the printed save names. A save
  printed as a bare `DC 22`, and an affliction with no save row, have no value; the list counts them
  in its line on rows that the library knows too little about.
- **An older library.** It has no menu for a facet it lacks, and a link that names one narrows
  nothing. Traps need one rule more: such a library indexes `cr` for creatures alone, so the trap
  list and the search filters treat `cr` as absent when there is no `trap_type`.

## The type tag stays

The affliction `Type` facet comes from the type tag, which the compiler checks against the printed
row, and the client still does not read the typed field. So the tag is not retired: the condition in
the earlier decision, a client that reads the field, is not met.
