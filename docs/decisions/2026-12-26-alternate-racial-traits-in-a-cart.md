---
title: "Alternate racial traits are picked in a cart, and the race page shows the race with them"
date: 2026-12-26
status: current
superseded_by: []
issues: [1104]
prs: []
area: ui
---

# Alternate racial traits are picked in a cart, 2026-12-26

A reader can pick alternate racial traits on a race page and see the race with them. The owner accepted the
drawing: a list with a button for each trait, and a cart. Without a pick the page is the printed page.

**What a pick does** (`crates/web/src/race_build.rs`)

- **The facts decide, never the text.** What a trait replaces, gives and needs comes from `race-facts.json`.
  A race whose relations nobody checked, or whose facts name a trait that the page does not print, has no
  cart. Neither has a library without this file.
- **A trait can be traded once.** Two alternates that replace or change the same standard trait do not fit
  together, unless the corpus says that each replaces only another part of it. Two that give different values
  for the same thing, such as two sizes, do not fit either.
- **First out, then in.** A pick takes away what the traits that it replaces gave, and then gives its own.
  So Daysighted, which gives 60 feet for a trait of 120, ends at 60. Of two senses that both stay, the longer
  range counts.
- **A printed condition counts.** Blended View needs low-light vision, so it goes in place of a pick that
  took this sense away. A trait does not meet its own condition.
- **A trait whose replacement only its text states can be added.** The cart says so, and nothing is struck
  out for it.

**What is saved**

- `tool:racial_traits` holds the entry ids of the picks for each race (`crates/web/src/picks.rs`). The record
  knows no race, so another page can use it. The backup file carries it as one more tool, and its format
  number stays: an app from before keeps the record and shows nothing of it.
- **No pick is dropped in silence.** One whose book is off, whose id is gone, or that no longer fits stays in
  the cart with the reason, and does not count. It counts again when the reason is gone.
- `Show as printed` is not saved. It is a look at the page and not a choice.
- **A link carries the picks** (one `?pick=` with the id for each). It is taken at once when the reader has no
  picks for this race. Otherwise the page asks, and changes nothing until the answer. The picks leave the
  address then, so a reload does not ask again.

**The page**

- **The list is one list and has no groups by book.** `24 alternates ›` at a standard trait narrows it to
  that trait, and a row names its book. The groups split the answers to one question over ten books.
- **The row that was tapped stays in its place,** though the text above it changes its height.
- **The cart knows no race** (`crates/web/src/views/cart.rs`): a title, rows, what is left, actions.
- The library needs no change. A 1.4.0 app reads the same library, and this app reads an older one without
  a cart.
