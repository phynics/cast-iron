---
title: "Saved searches stay on the device"
date: 2026-12-28
status: current
superseded_by: []
issues: [1325, 1327]
prs: []
area: search
---

# Saved searches stay on the device, 2026-12-28

A saved search may have a private campaign name. Keep `saved_searches` in this browser profile
and leave it out of backup files. Clearing recent searches leaves these named searches in place.

Only an explicit share or copy action creates a link for another reader. It carries the list
address and its criteria. The name stays on the sender’s device. Opening a link or reopening a
saved search runs the query against the current library with the reader’s own book choices.
