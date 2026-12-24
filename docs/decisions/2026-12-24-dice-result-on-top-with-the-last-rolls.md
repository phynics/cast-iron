---
title: "Dice: the result on top, and the last rolls on wide screens"
date: 2026-12-24
status: current
superseded_by: []
issues: [979, 982, 983, 1015, 1016]
prs: [1037]
area: ui
---

# Dice: the result on top, and the last rolls on wide screens, 2026-12-24

The owner chose the upright layout from five drawings (#1015), and then the sideways and wide layout from
three more. It is the first tool in the direction chosen for all tools (#1016): the result first, then plain
inputs.

- **A list of the last rolls is now allowed.** [The Dice decision](2026-12-20-dice-roller.md) left roll
  history out. The list keeps ten rolls in memory, only while the page is open, and only on a tablet or a
  desktop. A phone has none in either position: sideways, the owner chose a larger result and larger dice
  over the list. Expressions, modifiers and saved history stay out.
- **The result gives way, not `Roll`.** The pool and the result used to stand below `Roll`, because both
  grow. Now they stand above it, so the tool fills an upright phone and the result takes what the inputs
  leave. The promise of #982 stays: at 390 × 844 no tap and no roll moves `Roll`.
- **With columns the pool stands in the line of the title.** A pool above the dice needs a second row for
  seven kinds, and a phone held sideways has no height for it. In the line of the title the seven kinds fit
  844 px. A narrower view scrolls that line sideways and keeps `Clear` in sight, so `Roll` stays in place.
- **On a smaller upright view the promise has a limit.** Room for 20 dice of seven kinds would push `Roll`
  under the tab bar of a 320 px phone, or of a browser with its bars, before the first tap. So `Roll` starts
  in view there, and only an unusual pool makes the tool grow. With 200% text on a phone the tool does not
  fit in any order: a roll scrolls its total into view (#979), and `Roll` can leave it.
- **One order for the keyboard.** Tab goes through the pool, `Clear`, the dice and `Roll` in every view. Only
  the result and the list change their place, and they take no focus.
- **A single die has no tile.** Its total is its face, so a tile would say the number twice.
- **`Clear` is a word, and it goes with an empty pool.** The `+` between the dice of the pool is gone too:
  the dice are separate buttons. The words of the result and of the announcements keep it.
- **667 × 320 is the smallest sideways view that fits.** Three rows of 44 px just fit between the title and
  the tab bar. When 20 dice are picked, the line that says so makes the two rows of dice lower: they take no
  tap then, only a hold.
- **Shared parts are three classes** (`.tool-page`, `.tool-head`, `.tool-result`), because Dice uses no
  more. The next tool adds what it needs.
