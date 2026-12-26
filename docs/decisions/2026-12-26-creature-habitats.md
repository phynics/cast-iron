---
title: "Creature lists match the terrain and climate of one printed habitat"
date: 2026-12-26
status: current
superseded_by: []
issues: [1229]
prs: []
area: search
---

# Creature lists match the terrain and climate of one printed habitat, 2026-12-26

A GM chooses each creature and its quantity. Neither list rolls an encounter. Both lists find
words of the name in any order. Resetting the filters keeps the query and the choice of Name or
[Stat block](2026-12-26-creature-stat-block-search.md).

The compiler reads only Environment rows of creature stat blocks. It keeps the text beside its
alternatives in a list-only facet. The existing index shares identical strings, travels with the
installed books and lets the list work without opening every creature. An installation from before
this addition can still browse and add. It explains why Terrain is unavailable. A link that asks
for an unavailable habitat shows no matches until the reader clears it or updates the library.

- Each alternative must satisfy both choices. In “any underground or warm deserts”, Warm belongs
  to Desert. Underground qualifies for Warm only when the GM includes broad habitats.
- A specific terrain with no climate can match that terrain alone. With a climate selected,
  a missing climate needs the broad switch. “Any land” excludes water, sky and underground.
  Another plane applies only to other planes. A print naming the Material Plane and another
  plane retains both its terrestrial match and Another plane.
- In “any temperate or underground”, the climate and terrain are independent. In “cold or
  temperate forests” both climates modify Forest. A second list after a coordinated pair
  (“forest or plains, or urban”) leaves the last terrain’s climate unclear. Keep that terrain
  without a climate and flag the uncertainty for review.
- A place name alone, conflicting prints, an unclassified habitat and a missing row need a
  separate switch. The printed words stay visible when present. The compiler lists those gaps
  and partly classified alternatives in the Environment rows of its existing refused-rows report.
- A party limit stays fixed while the GM adds creatures, so a quantity control stays under the
  finger. The list names its origin and offers the current limit in the CR control. When the
  list opens without enough XP for the lowest rating, the GM can choose to lift the limit.
  A missing CR contributes no XP. Two rated stat sets can share a CR, so the picker needs their
  count in addition to the distinct ratings.
