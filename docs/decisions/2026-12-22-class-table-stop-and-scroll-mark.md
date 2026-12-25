---
title: "Class pages: a Class Table stop, and a mark that follows scrolling"
date: 2026-12-22
status: partly-superseded
superseded_by: ["2026-12-23-back-returns-to-the-offset-and-closes-a-dialog", "2026-12-25-class-page-is-the-printed-page-with-an-index"]
issues: [170, 918]
prs: []
area: ui
---

# Class pages: a Class Table stop, and a mark that follows scrolling, 2026-12-22

Refs [#918](https://github.com/phynics/cast-iron/issues/918). The owner decided on 2026-12-22 that the mark of the section switcher follows scrolling. This entry replaces two parts of `2026-11-17-class-pages-section-switcher`: "The current stop is the last one chosen, not a scroll-spy", and where the Features stop starts. The rest of that entry stays.

## The stop

- **`Table`, between Requirements and Features.** The visible label is `Table`, the accessible name is `Class Table`, and the address is `?s=table`. The stop starts at the top-level heading that the class progression table follows. The table is recognised by the rule that splits a progression into core and spell columns (`views/progression.rs`). No entry, anchor or stored file changes.
- **All 164 class pages of corpus v0.1.78 have a table, and all get the stop**: 44 base and hybrid classes, 5 NPC classes and 115 prestige classes. A page without a table gets no `Table` stop. The four NPC classes that had only Overview and Features now have three stops, so they get the bar.
- **Features starts after the table.** The corpus prints the table in two ways:

  | Heading above the table | Table stop | Features stop |
  |---|---|---|
  | Its own (`Class Table`, or `Class Features and Spells Per Day` with a separate `Class Features` further down) | that heading | the `Class Features` heading after the table |
  | The page's only `Class Features` | that heading | the first paragraph after the table |

  Before, Features started at the first heading that began with `Class Features`. On most pages that heading was the one above the table, so Features opened the table there and jumped past it on Rogue. Two stops at one place would leave the mark on Table for the whole Features section. An old `?s=features` link now opens at the features themselves. When a shared heading has no paragraph after the table, the heading stays the Features stop, which reaches the table too, and there is no `Table` stop.

## The mark

- **The section at the reading line.** The line is one fifth of the free view below the bar. Over the last screen of the page it slides to the bottom of the view, so each of the last sections is marked in turn even when it is too short to reach the top.
- **The address does not follow.** Scrolling changes `aria-current="true"` and the sideways position of the row. It writes no address, adds no history entry, moves no focus and changes no live region. The address names the last stop chosen. A tap on a stop returns to it even when the address already names it. A reload opens at the section in the address, and the mark agrees with that place. Back to a stop opens at its section; Back to the plain address returns to the offset where the reader left it, and the offset decides the mark.
- **A chosen stop is held.** A tap, a `?s=` address and Back mark the stop at once. The jump does not change the mark, and neither do rows that arrive above the section: the place of the section is read together with the jump, because on a slow load the rows arrive before the first scroll event. The first scroll of more than 24 px, about one line of text, away from where the jump ended releases the hold; less is a nudge, and it must not move the mark to the next short section. Jumps are instant, so reduced motion needs no other rule. A filter that writes its section to the address and does not scroll holds nothing.
- **No layout work on scroll.** The positions are read when the page changes height (a `ResizeObserver` on the body, after layout), when the window is resized, after a jump, and once before a hold ends, because WebKit can report the scroll that follows late rows before the new height. A scroll event reads `scrollY` and compares numbers. An `IntersectionObserver` was rejected: it reports crossings and not positions, so the sliding line and the hold would still need the measurements.
- **The row keeps the marked stop in view**, except while a stop has visible keyboard focus: then the row stays with that stop.
- **The row does not move under a pointer.** While a pointer is on the bar, and for 300 ms after it leaves, a mark that scrolling moved does not scroll the row. A press does not scroll it either; before, a press on a partly visible stop moved the row and the release landed on the next stop, so nothing opened. A stop that the reader chose is brought into view after its click. The rule covers the whole time on the bar and not only the press, because the reader aims before the press. The 300 ms cover the click that a touch screen sends after the finger is up.
- **`aria-current="true"` stays**, the form of the other in-page links of the app. A change of the attribute is not announced; a screen reader reads it when the reader is on the bar.

## Text size in WebKit

The scroll padding of the root element is written in `em`. WebKit resolves `rem` there at 16 px whatever the root's font size is, so at 200% text a jump ended with the heading behind the bar. On the root both units mean the same.

## Measured

Druid is the longest class page (34,334 px at 390 px). It was scrolled from top to bottom at 100 px per frame in Chromium with the processor slowed four times, three runs each. The median frame was 16.7 ms before and after. The slowest frame was 33 to 83 ms before and 33 ms after. Script took 637 to 729 µs per frame before and 580 to 904 µs after. No scroll forced a layout in either build.
