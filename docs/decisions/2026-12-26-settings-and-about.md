---
title: "Settings and About are two pages, and Up to date needs a check"
date: 2026-12-26
status: current
superseded_by: []
issues: [1165]
prs: []
area: ui
---

# Settings and About are two pages, and Up to date needs a check, 2026-12-26

Refs [#1165](https://github.com/phynics/cast-iron/issues/1165). Owner decision: Settings holds what a
reader sets or does, and About holds the versions and what the device keeps. The pages are described in
`DESIGN.md` under Settings and About.

- **"Up to date" is the answer of a check, not the absence of an offer.** The words show only when the last
  check of the library found nothing newer, was today or yesterday, the app check did not fail in this
  session, no app update waits, and the device is online. Every other case has its own words. The daily
  check can be off and a device can be offline for weeks; the old empty state looked the same as a current
  library.
- **The daily check is named for the rules only** (`Check for new rules daily`). The browser itself looks
  for a new app when the app opens, and the switch cannot turn that off.
- **Settings waits before it shows.** An update has more rows than the version it replaces. The app knows
  from its own storage and its own worker whether one waits, usually within a few frames, so the page stays
  hidden until then and at most one second. The alternative, an empty place for rows that nearly never come,
  was a gap on every visit.
- **The update rows stand on both pages.** Settings is where the header action leads. `Check now` is in
  About, and a check that finds something must show it without sending the reader to another page.
- **An offer from an earlier session has `Check now` in Settings.** The record of a check holds the name
  and the size of a library and no list of files, and nothing reads that list without a press.
- **The places of Legal have no address.** The index is the one of the long entry pages. `#/legal` is a
  published address without places, so a row moves the page and leaves the address.
