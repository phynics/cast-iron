---
title: "Class pages list the favored class options by race"
date: 2026-12-24
status: current
superseded_by: []
issues: [942]
prs: []
area: ui
---

# Class pages list the favored class options by race, 2026-12-24

The Favored section of a class page lists each race that prints an option for the class: the race's
name as a link to that heading of its entry, and the printed text. It replaces the part of
[the 2026-12-16 entry](2026-12-16-class-favored-bonus-stop.md) that sent readers to the Races list
because no class-to-race index existed. The stop, its slug and its place stay as that entry says.

The printed text stays on the race entry. The compiler writes only
`favored-class-options.json`: for each class, the race entries and heading keys. It is an optional
file, as `feat-prerequisites.json` is, so the schema version stays and a library built before it
shows the page as before. The page reads the race entries after it has rendered, so the class page
does not wait for them. An address that opens at or below the list (the Favored and Spells stops,
an anchor or a restored place) reads them first: a jump made while the list is short stops at the
wrong place.

A heading under `Favored Class Options` names a class only by the class entry's exact title, case
aside. Any other heading gives no row and is listed in the compiler's `refused-rows.tsv` (one
today: the kitsune's `All`). An option for `Rogue` belongs to the rogue, and nothing extends it to
the unchained rogue: a class with no option of its own keeps the directions to the Races list.
Only race entries count. Options printed in a rules entry for a race that has no race entry, such as
the Monster Codex boggard, are not listed.

A row follows the race, as the Races list does: a race whose books are all turned off is left out,
and one line says how many. The book of an option is the `Sources` line that its own text prints.
An option without that line shows no book, because the race's books do not say which of them
prints it.
