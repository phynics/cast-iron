---
title: "A standalone Dice tool"
date: 2026-12-20
status: partly-superseded
superseded_by: ["2026-12-24-dice-result-on-top-with-the-last-rolls"]
issues: [883, 889]
prs: []
area: ui
---

# A standalone Dice tool

The Dice page is a narrow exception to the dice-rolling non-goal in
[spec §2](../spec.md). It gives a table a substitute for physical dice when
someone forgets theirs. Tools opens the page, and the pool and last result live
in memory on that page. A roll uses the page's pool and the browser's random
source. The controls cover individual dice and pools of up to 20 dice.
Expressions, modifiers, roll history, and game mechanics stay outside this
exception.
