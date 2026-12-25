---
title: "Worksheet buttons wait without losing the focus"
date: 2026-12-23
status: superseded
superseded_by: ["2026-12-25-spellcasting-shows-the-slots-left"]
issues: [991]
prs: []
area: ui
---

# Worksheet buttons wait without losing the focus, 2026-12-23

The Spellcasting worksheet kept `disabled` on every button while a save ran, because a finished save moves
the focus by its own rule. A failed save has no such rule, so the focus fell to the page body. The worksheet
now follows the rule of the other views:

1. A button that waits for a read or a save is `aria-disabled` (`Session::waits`). `disabled` stays for a
   reason that outlasts the save, such as an empty pool. A button can have both.
2. One click handler on the worksheet, in the capture phase, drops a press on a waiting button. The buttons
   have no check of their own. Enter in a form field presses the submit button, so the handler stops it too.
3. **Retry** stays on the page while it runs, so a second failure finds the focus on it.
4. When the result takes away the button that had the focus, the focus goes to the error text, or to the page
   heading after a success. A save that names its own target keeps that rule.

A new button that writes needs `aria-disabled=session.waits()` and nothing else.
