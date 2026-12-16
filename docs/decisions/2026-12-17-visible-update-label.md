---
title: "Keep the update state visible in the masthead"
date: 2026-12-17
status: current
superseded_by: []
issues: [205, 858]
prs: []
area: ui
---

# Keep the update state visible in the masthead, 2026-12-17

The old circular arrow resembled a reload control. Its notification dot
covered part of the arrowhead at phone size. Readers had to infer both
the action and the state from that one icon.

A circled up arrow distinguishes an update from the download arrow for
Install. The label stays visible when room is tight so readers can
distinguish a waiting update, a download in progress and a paused download.
The smallest layout falls back to the circled arrow and accessible name
when enlarged type leaves less than 6.5rem for the control. This keeps
the fixed masthead from covering the start of the page. The button still [opens Settings](2026-11-06-the-header-update-action-opens-settings.md)
and leaves activation to the reader.
