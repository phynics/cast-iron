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

The owner chose this layout from five drawings (#1015). It is the first tool in the direction chosen for
all tools (#1016): the result first, then plain inputs.

- **A list of the last rolls is now allowed.** [The Dice decision](2026-12-20-dice-roller.md) left roll
  history out. The list keeps ten rolls in memory, only while the page is open, and only where a screen has
  room beside the dice. An upright phone has none. Expressions, modifiers and saved history stay out.
- **The result gives way, not `Roll`.** The pool and the result used to stand below `Roll`, because both
  grow. Now they stand above it, so the tool fills the view and the result takes what the inputs leave. The
  promise of #982 stays: at 390 × 844, 844 × 340 and larger views no tap and no roll moves `Roll`.
- **On a smaller view the promise has a limit.** Room for 20 dice of seven kinds would push `Roll` under the
  tab bar of a 320 px phone, or of a browser with its bars, before the first tap. So `Roll` starts in view
  there, and only an unusual pool makes the tool grow. With 200% text on a phone the tool does not fit in any
  order: a roll scrolls its total into view (#979), and `Roll` can leave it.
- **A single die has no tile.** Its total is its face, so a tile would say the number twice.
- **`Clear` is a word, and it goes with an empty pool.** The `+` between the dice of the pool is gone too:
  the dice are separate buttons. The words of the result and of the announcements keep it.
- **One row of dice on a phone held sideways.** The drawing has two rows. They leave no room for a second
  row in the pool, so the fourth kind of die would push `Roll` off a screen of 844 × 390, and between the
  bars of a browser (844 × 340) they do not fit at all. One row keeps 44 px targets. The title stands beside
  the link to Tools for the same reason. Below 48 rem of width the page also has the tab bar: at 667 × 320
  `Roll` is in view, but a fourth kind of die makes the tool grow.
- **Shared parts are three classes** (`.tool-page`, `.tool-split`, `.tool-result`), because Dice uses no
  more. The next tool adds what it needs.
