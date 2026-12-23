---
title: "Class statistics in trades"
date: 2026-12-23
status: current
superseded_by: []
issues: [940]
prs: []
area: corpus
---

# Class statistics in trades, 2026-12-23

Refs [#940](https://github.com/phynics/cast-iron/issues/940). The owner decided how the archetype filter treats alignment, class skills and skill ranks: see [Scope of the format change before v1](2026-12-23-scope-of-the-format-change-before-v1.md). This entry holds the other points. The syntax and the rules are in [the corpus format](../corpus-format.md#class-statistics).

- **Five reserved anchors, no new key.** Class skills, skill ranks, alignment, saving throws and base attack bonus have no heading on a class page. A trade names them in `feature` with a reserved anchor, so a released app reads the trades without a change. An app from before this change treats two archetypes with one of these trades as a conflict, which is the strict reading and hides a pair, never offers a wrong one.
- **Saving throws and base attack bonus conflict (owner).** They count like a class feature. Only the two skill statistics carry a note, as the scope decision says.
- **The `Combine with` menu counts the pairs with a note.** The number beside an archetype is the length of the list that the choice gives. The count line then says how many of the shown rows carry a note.
- **Nothing reads a statistic from a heading.** A Class Skills section can be about the skills of a mystery, a bloodline or an element, and a Skills section can be about two statistics. The migration resolves the printed name of a trade only, and leaves `Skills` alone.
- **A statistic section without a trade is a warning.** About 100 archetypes have one, and some of these sections change nothing. An error would stop the pinned corpus. A row in `trade-sentence-exceptions.toml` settles a section that changes nothing, because that file already holds the places that look like a trade and are none; a second file would split one list.
- **A place that names a trade may carry it** (the wider form of ruling 23). The place must name the trade, so an unrelated trade still fails. The opening text counts for `alters` only: it introduces the archetype and often names an ability that it does not take away. A body without a heading has no opening text, or every single-power option would pass by a mention.
- **A trade on a statistic may rest on a statistic section that prints a sentence about another one.** Herald Caller gives its skill ranks and then prints "This alters the cleric's class skills." Without this exception the skill ranks could not be stored.
- **A skill statistic states the printed word "skills".** At least six archetypes print only "This alters the rogue's skills." or the same for another class. Without this rule their trades could not take `class-skills` or `skill-ranks` under other names, and one section could not state both.
