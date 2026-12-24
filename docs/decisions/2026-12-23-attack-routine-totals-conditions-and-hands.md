---
title: "What the attack routine leaves out of a total, and what it only points out"
date: 2026-12-23
status: partly-superseded
superseded_by: ["2026-12-24-the-attack-routine-shows-its-rolls-first"]
issues: [967, 968, 977]
prs: []
area: ui
---

# What the attack routine leaves out of a total, and what it only points out, 2026-12-23

Adds to [2026-12-16 Attack routine](2026-12-16-attack-routine.md) and
[2026-12-23 Saved weapons and the result in view](2026-12-23-the-attack-routine-saves-its-weapons-and-keeps-its-result-in-view.md).
Both stay.

- **A `Conditional` modifier is in no total.** `When it applies` belongs to the whole modifier, so its
  attack and flat damage follow the same rule as its extra dice. They stand beside the number by name
  (`+12, +4 Smite (conditional)`) in the roll, the result line, the breakdown and the copied text.
  `Per hit` and `Once per roll` still count in the totals.
- **The grip never changes by itself.** The player resolves the hands (2026-12-16), and some characters
  hold a two-handed weapon in one hand. A two-handed profile in a One-handed grip keeps the one-handed
  STR and Power Attack, and a note below `Grip` and on the roll says so. Two weapons takes any profile,
  without a message.
- **An improvised throw has the critical ×2 on a natural 20 only,** whatever the profile says (Weapon
  Types). A profile without critical text still shows none.
- **Power Attack and Deadly Aim stay available for the separate attack.** A routine of throws only can
  use Power Attack on its attack of opportunity, so the option is disabled only when that attack cannot
  use it either. The reader's tick is kept while the option is disabled, as for Combat Expertise.
- **A roll without a weapon keeps its place in the result line as a dash.** A shorter list would read
  as a complete routine.
- **Damage and critical stay free text.** Unusual text gets a hint and is saved.
- **Number fields select their value from one place.** Listeners on the window serve every number field of
  the app. The tap that gives the focus selects again at its `click`, because WebKit drops the selection
  that a script makes on focus. A tap in a field that already has the focus is left alone. A typed `+` is
  dropped, because a number field reads `+2` as no number.
