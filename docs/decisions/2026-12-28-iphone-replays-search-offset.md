---
title: "Correct a replay of the Search position when opening an entry"
date: 2026-12-28
status: current
superseded_by: []
issues: [1320]
prs: []
area: ui
---

# Correct a replay of the Search position when opening an entry, 2026-12-28

In three iPhone 18 Pro Simulator trials on iOS 27.2 with XXXL text,
Safari reported the old Search offset after both requests to scroll to the
top had succeeded. The entry title was already visible. The first event
reported exactly the offset of the results list, even beyond the bottom of
the spell. The next event reported the bottom of the spell. The toolbar
changed height later. No reader input or focus change intervened.

Keep the [normal handoff to the reader](2026-12-24-one-owner-for-the-place-after-back.md).
On a fresh entry reached from Search without a named destination or saved
place, correct just the first unsolicited move if it repeats the Search
position within the existing browser scroll interval. A different move or
any reader input ends the check. Merely reaching the bottom is insufficient
evidence because a reader can do that with a scrollbar or assistive technology.
