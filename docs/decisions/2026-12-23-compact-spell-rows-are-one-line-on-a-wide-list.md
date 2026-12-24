---
title: "Compact spell rows are one line on a wide list"
date: 2026-12-23
status: partly-superseded
superseded_by: ["2026-12-24-spell-rows-lead-with-the-summary"]
issues: [182, 976]
prs: []
area: ui
---

# Compact spell rows are one line on a wide list, 2026-12-23

Refs [#976](https://github.com/phynics/cast-iron/issues/976). Replaces one sentence of `2026-11-07-spell-row-density-compact-and-wide`: "Compact is two lines at every width".

- **Why.** On a wide list an Expanded row is also two lines, so `Compact rows` changed nothing on a tablet or a desktop, while the button and Settings still offered it.
- **One line.** Where the list is 34 rem or wider, a Compact row holds the name, the facts and the school on one line. The facts end in an ellipsis. A narrower list keeps the two lines.
- **Rejected: hide the toggle on a wide screen.** `2026-11-22-spell-row-density-is-a-text-toggle` keeps the same control in the same place at every width, and Settings has the choice at every width too.
