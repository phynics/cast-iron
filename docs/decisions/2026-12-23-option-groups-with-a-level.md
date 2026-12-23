---
title: "An option group can start at a class level"
date: 2026-12-23
status: current
superseded_by: []
issues: [993]
prs: []
area: corpus
---

# An option group can start at a class level, 2026-12-23

Several classes print a second list of options from a higher level, such as the advanced talents of
the rogue. `2026-12-23-scope-of-the-format-change-before-v1` says that each such list becomes a group
of its own. The key and its checks are in `docs/corpus-format.md` ("Options from a higher level"). This
file holds what that page and the code do not say.

- **The level is on the group, not on the option.** The book gives the level once, for the whole list,
  and the feature of the class already states it. A flag or a level on each option would repeat that
  fact on every entry, and the list, the chip, the search filter and the row label would each need a
  new rule. A group gives all four without one.
- **The level repeats the class page, and the check compares the two.** The client needs the level on
  the page of an option, where the class page is not loaded.
- **The two new checks read only groups with a level.** A heading such as the Inquisitor's `Domain`
  lists options of several groups, so the rule "the list under the heading is the group" is false in
  general. It holds for a tier, because the book prints the tier as that list.
- **The list ends at the next heading of any level.** The Unchained Rogue prints the names of basic
  rogue talents under a deeper heading inside `Advanced Talents`.
- **The order of the groups comes from the client.** `option-groups.json` stays in slug order, where
  `advanced-rogue-talent` stands before `rogue-talent`. Without the order in the client, the Options
  section of a rogue would open at the advanced talents, and so would each saved address that names no
  group.
- **A saved address with `group=rogue-talent` stays valid** and shows the shorter list, because the
  group keeps its slug. The options that moved have their own chip beside it.
- **A tier lists only the classes that print it.** The investigator takes a fixed list of alchemist
  discoveries, and no grand discovery is in it, so the grand discoveries belong to the alchemist
  alone. The ninja and the slayer can take some advanced rogue talents, but through an option of their
  own, which stays in their list.
- **`SCHEMA_VERSION` does not change for this key.** An older reader ignores it and shows the group
  without its level. It also keeps the slug order, so it opens the Options section of a rogue at the
  advanced talents. Release the order in the client no later than the first library that has a
  level.
