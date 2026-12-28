---
title: "Correct a replay of the Search position when opening an entry"
date: 2026-12-28
status: current
superseded_by: []
issues: [1320]
prs: [1323]
area: ui
---

# Correct a replay of the Search position when opening an entry, 2026-12-28

In three iPhone 18 Pro Simulator trials on iOS 27.2 with XXXL text,
Safari reported the old Search offset after both requests to scroll to the
top had succeeded. The entry title was already visible. The first event
reported exactly the offset of the results list, even beyond the bottom of
the spell. The next event reported the bottom of the spell. The toolbar
changed height later. No reader input or focus change intervened.

In a later trial, only `scrollend` and the animation frame exposed the old
5,024 px offset. By the next `scroll`, 39 ms later, Safari had clamped it
to 2,450 px. Listen for both events and let them share a single correction.

Keep the [normal handoff to the reader](2026-12-24-one-owner-for-the-place-after-back.md).
On a fresh entry reached from Search without a named destination or saved
place, correct just the first unsolicited move if it repeats the Search
position within the existing browser scroll interval. A different move or
any reader input ends the check. Merely reaching the bottom is insufficient
evidence because a reader can do that with a scrollbar or assistive technology.

On a cold visit, Safari first painted only the loading message. One trace
put the route change at 1,641 ms after the tap, the arrival frame at 3,615 ms
and the title at 4,097 ms. The old offset appeared again without a scroll
event. That trace recovered on its own. Separate clean visits still landed
partway down the entry.

Count the interval from the arrival frame and check once when the actual
text paints. Only an unconsumed check gets the interval from that frame.
Neither a different scroll nor reader input can rearm it. A page that has
already corrected the replay cannot make a second correction.
