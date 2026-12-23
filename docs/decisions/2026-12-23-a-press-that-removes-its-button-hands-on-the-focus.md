---
title: "A press that removes its button hands on the focus"
date: 2026-12-23
status: partly-superseded
superseded_by: ["2026-12-23-worksheet-buttons-wait-without-losing-the-focus"]
issues: [983]
prs: []
area: ui
---

# A press that removes its button hands on the focus, 2026-12-23

A button that hides or gets `disabled` while it has the focus drops it to the page body. The next Tab
then starts at the top of the page. One rule covers every case, and `crates/web/src/focus_guard.rs` holds
its helpers:

1. A button that is only busy stays in the tab order. It is `aria-disabled` and ignores presses, as the
   star does. This holds for a check that starts by itself too, because the reader can be on the button.
2. When the target of the focus is on the page already, the press moves the focus before it makes the change.
3. When the change draws the target, the focus moves in the next frame, and only if the reader has not moved
   it since.

The target is what the press changed: the star or the preset that Undo put back. Where there is nothing to
show, it is the nearest heading above.

Buttons that the press of another control disables keep `disabled`. The Spellcasting worksheet also keeps it:
a save there moves the focus to the changed row by its own rule.
