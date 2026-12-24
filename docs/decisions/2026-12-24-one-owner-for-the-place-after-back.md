---
title: "One owner for the place after Back, and the reader ends a restore"
date: 2026-12-24
status: partly-superseded
superseded_by: ["2026-12-24-a-disclosure-is-known-by-an-identifier"]
issues: [1033]
prs: []
area: ui
---

# One owner for the place after Back, and the reader ends a restore, 2026-12-24

Refs [#1033](https://github.com/phynics/cast-iron/issues/1033). The returns of
[2026-12-23 Back returns to the offset](2026-12-23-back-returns-to-the-offset-and-closes-a-dialog.md)
and [2026-12-23 Continue reading opens at the place](2026-12-23-continue-reading-opens-at-the-place-in-an-entry.md)
stay. This entry replaces how they are made: the text about `route::finish_restore`, "only if the
reader has not scrolled since", and "a section keeps its focus" for a page that was left by a link.

## The owner

- **`restore.rs` alone knows where a page returns to.** It is a state machine without a browser in it,
  and it is tested with sequences of events. `route.rs` tells it what happens and carries out what it
  answers. No view scrolls after Back by itself.
- **A page is staged, held or read.** It is staged from the change of address to the arrival frame,
  held from there until the restore ends, and then it is the reader's. An offset is recorded only while
  the page is the reader's.
- **A hold says where.** It is the offset and the row of a return, the place in the text of `Continue
  reading`. Any other new visit has no hold: after its arrival frame the page is the reader's.

- **An address that is rewritten on the entry on screen is no return.** The page keeps its offset and
  is not held, so a view can scroll to the answer of the press that rewrote it (`Use this set`).
- **A press saves the offset.** The scroll event comes a frame after the scroll, and a link that is
  pressed before it would leave an old offset behind.

## When a restore ends

- **The reader ends it, by input.** A wheel, a finger that moves, a press, or a key that scrolls ends
  it at once and for good, however short the way. Distance says nothing: a browser that scrolls by
  itself moves as far as a reader does.
- **A page that is whole ends it.** A view takes a `late_part()` when it is built and knows that rows
  come later. The part ends when it is dropped: after the rows are drawn, or with a page that is
  left. `local_resource` holds one, so most views do nothing. A view cannot forget to report its
  rows, because the drop reports them.
- **A scroll that nobody asked for is the reader's when in doubt.** A dragged scrollbar and a screen
  reader give no input event. The browser's own scroll after Back comes once, in the first second, so
  the first such scroll in that second is undone. A second one, or a later one, ends the restore.
- **A part that never comes costs nothing.** While the page is held, the browser's scroll anchoring is
  off and the offset is not recorded. Nothing else waits for it.
- **The anchoring stays off until the page has moved.** WebKit keeps the text that it followed before
  the hold. When it may anchor again, it scrolls by everything that has come above that text. Measured:
  an opened list of 1952 px moved the page by 1952 px. After a scroll it chooses anew.

The parts are a plain count. A read that belongs to a page that was left can keep the hold of the next
page a little longer, which the reader does not notice.

## What is kept

- **The row, and not only the offset.** An entry holds the link or button that the reader left by and
  where it was in the view. The page goes to the offset, and then by what that row is away from its
  place. `Continue reading`, which the first entry of a book puts above the list, therefore moves no
  row. A control in a box that was scrolled itself keeps only the offset.
- **A control is known by its address or id**, and by which one of the equal ones it is. When the page
  has more or fewer of them than it had, it is the one nearest to its place.
- **It is plain data.** It lives in memory, as before. It can be written out, so that a reload can keep
  it later.

## Known limits

- A click without a scroll ends the hold. Rows that then come above the text can move the page by their
  height, because the anchoring is still off.
- A source fold of a kind list stays closed after Back. Only the disclosures of an entry page are kept,
  so the link inside the fold has no place and `<main>` has the focus.

## Two states of one page

Back and Forward between two choices of a list, such as two filters, return to the offset of each. The
page stays, so nothing is rebuilt for it. A choice itself still moves nothing (#945).

## The focus

- **Back gives the focus to the link that the reader left by**, so that the next Tab goes on from there.
  It never scrolls. When the row comes late, `<main>` has the focus until then, and the row takes it
  only if the reader has not moved it.
- **No ring after a mouse or a finger.** A reader who pressed Enter on the link sees the ring again.
- **When the link is gone, `<main>` has the focus**, as after a new visit. Back between two sections of
  one page still focuses the heading of the section.
