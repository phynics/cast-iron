---
title: "Continue reading opens at the place in an entry"
date: 2026-12-23
status: partly-superseded
superseded_by: ["2026-12-24-one-owner-for-the-place-after-back"]
issues: [921]
prs: []
area: ui
---

# Continue reading opens at the place in an entry, 2026-12-23

Refines [2026-11-09 Continue reading per book](2026-11-09-continue-reading-per-book.md), which stays
current: which visit makes a point, which point shows and what Clear removes are unchanged. That
decision kept the entry only, so a class page opened at its top each time.

## What is stored

- **A place is text, not pixels.** It names the nearest heading above the top of the free view (below
  the masthead and the section bar), the block after that heading which the top cuts, counted from the
  heading, and how much of that block is above the top. At another text size or width it is the same
  part of the same block. A place above the first heading counts from the start of the text.
- **It also names up to seven headings before that one**, for a library update that removes a heading.
  The entry then opens at the start of the nearest heading that is left, and at the top when none is. A
  section that has lost blocks opens at its own end at the latest, never in the next section.
- **An optional `place` field in the record of the book.** `DB_VERSION` stays 1. A record without it
  opens at the top. A release from before the field reads the record, and drops the places when it next
  records a visit.
- **A place belongs to one entry.** The next entry of the book replaces the point and its place. A
  moved id keeps its place.

## When it is written

- **Never on scrolling.** The offset is kept in memory. The place is worked out and written when the
  reader leaves the entry, when the app is hidden, and when Quick search opens, because its Continue
  row can name the entry under it.
- **A page that closes leaves the place in `localStorage`** (`cast-iron.reading-place`), and the next
  start moves it into the record. A database write that starts when a page closes does not finish:
  measured, one of eight finished in Chromium and WebKit together. A single write issued inside
  `pagehide` finished in Chromium and never in WebKit. `localStorage` finished in both.
- **What can be lost.** When the system ends the app and neither `visibilitychange` nor `pagehide` came
  (a crash, no battery), the point has the place from the last time the app was hidden or the entry was
  left. A first visit then has none.
- **A visit that never leaves the top of the page keeps the stored place.** Opening the entry from
  Contents to look something up, or a reload, is not reading.

## Where an entry opens

- **Only the Continue link and the Continue row go to the place.** Contents, search, a shared link and
  Recently viewed open at the top or at their anchor. Back and Forward return to the offset of the
  session. The address does not name the place, so a copied link does not show where somebody reads. The
  cost: Continue opened in a new tab starts at the top.
- **At the top when the entry was scrolled by less than half of the free view.** One rule covers an
  entry that was left near its top and an entry that fits on about one screen, which cannot scroll
  further. It is applied again when the entry opens, for the size it has then. A reader who left a class
  page in its summary card also starts at the top.
- **An entry read to its end opens at its end.** The last lines and, below them, the link to the next
  entry of the book are what a reader who finished needs. The top would show a finished entry as
  unread, and the next entry is not what the control names.
- **The control does not say where it opens.** The place has a heading id and no title, and both
  controls already hold a book and an entry title.

## How it opens

The place goes through the restore that Back already uses (`route::finish_restore`). It scrolls in the
arrival frame, again when the entry has loaded, and again when the rows of an Options section arrive,
each time only if the reader has not scrolled since. The section bar marks the section in view, as
after any scroll.
