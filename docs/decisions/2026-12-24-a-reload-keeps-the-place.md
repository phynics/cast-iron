---
title: "A reload keeps the place on the page"
date: 2026-12-24
status: current
superseded_by: []
issues: [1066]
prs: []
area: ui
---

# A reload keeps the place on the page, 2026-12-24

Refs [#1066](https://github.com/phynics/cast-iron/issues/1066), first item. The owner decided that a
reload keeps the place on the page, and that Back after a reload still has its places. This replaces two
sentences of
[2026-12-23 Back returns to the offset](2026-12-23-back-returns-to-the-offset-and-closes-a-dialog.md):
that a reload goes to the place in the address, and that it starts clean. It carries out what
[2026-12-24 One owner](2026-12-24-one-owner-for-the-place-after-back.md) left open.

## The record

- **It is in `sessionStorage`**, under one key. It lives as long as the history of the tab, and it is of
  use only with that history. It holds what `restore.rs` knows of each entry: the offset, the link that
  the reader left by, and the open disclosures. Nothing is sent, and nothing outlives the tab.
- **An entry is known by the mark in its `history.state`**, a random number that a reload keeps. The
  entry on screen must also have the address that it had. A new entry has a new mark, so an old place
  cannot reach it.
- **It is written** after an arrival, when a restore ends, and at `visibilitychange` and `pagehide`.
  Scrolling never writes it.
- **It has bounds.** It holds at most 100 entries and 100 KB, and the oldest go first. A damaged record or
  one with another format number is ignored. When the storage is blocked or full, a reload opens the page
  as it did before.

## The place

- **The row decides, not the pixels.** With the entry on screen the record names the first link in view.
  After a library or an app update the page goes to the offset, and then by what that link is away from
  its place. Without the link, the offset alone counts.
- **A page at its top stays at its top**, also when something new stands above its first row.
- **A reload is a return for the scroll only.** The reader ends it by input as after Back. The focus stays
  alone, as on each first load, but the heading of a section in the address still gets it.

## An app on the Home Screen

- When the system ends only the page and loads it again, the history and `sessionStorage` normally both
  stay, and the reader is back at their place.
- When the app was ended and is opened anew, it starts at its start address with a new history entry. That
  entry has no mark, so the reader never lands in the middle of an old page. `Continue reading` serves
  this case, from storage that lasts.
- We found no statement by WebKit about which of the two happens when iOS ends an app in the background.
  It was not measured on a device. The mark makes both safe: a place comes back only with its own entry.

`localStorage` would survive the second case, but the marks would not, and it would keep a history of
addresses for longer than the tab.
