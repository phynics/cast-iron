---
title: "Class pages: favored-class bonuses stop"
date: 2026-12-16
status: partly-superseded
superseded_by: ["2026-12-24-class-pages-list-favored-class-options", "2026-12-25-class-page-is-the-printed-page-with-an-index"]
issues: [798]
prs: [815]
area: ui
---

# Class pages: favored-class bonuses stop, 2026-12-16

Class pages with a top-level `Favored Class Bonuses` heading get a section-switcher stop at that
heading. The stop gives a deep link to the class's own bonuses section without treating its material
as the class's selectable option groups: the corpus does not type a class-to-race index for those
bonuses, so the app must not infer pairings or synthesize a list. The imported placeholder promises
a class list and sometimes names the wrong class. Replace that exact paragraph with a link to the
Races list and directions to look under Favored Class Options on a race page. The existing Advanced
Race Guide link explains the general rules. Readers can open it even if the book is inactive, as
with any direct entry link. The Races list respects active books.

The stop appears only when the heading exists. Its route slug is `favored-class-bonuses`, and the
stop follows Archetypes and precedes Spells in page order. A single scrolling row keeps the bar
the height assumed by the section scroll margin. History and direct links reveal the selected stop
without moving focus away from the section heading.
