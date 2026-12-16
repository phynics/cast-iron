---
title: "Class pages: favored-class bonuses stop"
date: 2026-12-16
status: current
superseded_by: []
issues: [798]
prs: [815]
area: ui
---

# Class pages: favored-class bonuses stop, 2026-12-16

Class pages with a top-level `Favored Class Bonuses` heading get a section-switcher stop at that
heading. The stop gives a deep link to the class's own bonuses section without treating its material
as the class's selectable option groups: the corpus does not type a class-to-race index for those
bonuses, so the app must not infer pairings or synthesize a list. The existing Advanced Race Guide
link remains the rules destination, and its label names the rules section rather than implying it
contains a class-filtered list.

The stop appears only when the heading exists. Its route slug is `favored-class-bonuses`, and the
stop follows Archetypes and precedes Spells in page order. On narrow screens, a switcher with this
stop, or with five or more links, keeps one row and scrolls horizontally if they do not fit, so its
section scroll margin continues to match its height.
