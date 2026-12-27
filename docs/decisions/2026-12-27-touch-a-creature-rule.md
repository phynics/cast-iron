---
title: "A first touch reads a rule in a creature’s statistics"
date: 2026-12-27
status: current
superseded_by: []
issues: [1273]
prs: []
area: ui
---

# A first touch reads a rule in a creature’s statistics, 2026-12-27

The owner chose A on page 9 of the 1.7.0 design review. A reader checking an
[attack](2026-12-27-creature-attack-links.md) keeps the creature and the line in view.
An anchored note can cover other lines, but the place of the word under the finger
stays fixed. The visible Open link lets the reader discover the second action.

Start loading the [line texts](2026-12-25-a-stat-line-explains-its-terms.md) when the
creature opens. Only a complete, ready text earns a first tap. When the file is
absent or slow, let the link open at once. A late answer cannot change that action.

Keep a native link. Wait for a click after a touch on that word so a drag or a long
press still belongs to the browser. Move focus to the explicit Open link without
scrolling. A second press on the word works for as long as the note stays open.
A keyboard or assistive activation without a touch follows the link immediately.
The existing [paragraph preview](2026-12-16-inline-rule-previews.md) keeps its
single-tap behaviour. The dotted label still opens the whole line.
