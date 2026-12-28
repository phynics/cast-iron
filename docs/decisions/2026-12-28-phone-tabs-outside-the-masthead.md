---
title: "Keep the phone tabs outside the masthead"
date: 2026-12-28
status: current
superseded_by: []
issues: [1292]
prs: []
area: ui
---

# Keep the phone tabs outside the masthead, 2026-12-28

On a phone the fixed Primary navigation follows the masthead as its sibling. Search can hide the
masthead without hiding an ancestor of the tabs. From 48rem the same links belong after the brand
inside the masthead, ahead of Install or Update and Search in the keyboard order. Only crossing the
breakpoint moves the links.

In [the comparison on iPhone 18 Pro Simulator, iOS 27.2 Safari](https://github.com/phynics/cast-iron/issues/1292),
opening a spell deep in Search left both bars blank on one of twelve direct visits with the
`7f781f83` build. Both bars still had the right bounds and received taps. Changing which header
elements were hidden or how the hidden header was positioned had also reproduced the failure.

Moving the tabs outside the masthead in a temporary copy of that build gave twelve direct visits
with both bars painted. Both layouts also painted the expected bars on two Forward and fourteen
Back visits. This small sample motivates the layout change. Checking the implementation still
requires looking at Safari screenshots, since geometry and hit testing missed the failure.
