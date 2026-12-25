---
title: "Diagnostics are saved after a pause in the searches"
date: 2026-12-25
status: current
superseded_by: []
issues: [1137]
prs: []
area: process
---

# Diagnostics are saved after a pause in the searches, 2026-12-25

This replaces the write rule of
[Local diagnostics](2026-11-17-local-diagnostics-for-the-iphone-measurement-session.md) for searches. The other
writes stay as they were.

- **A search on the results page is not stored at once.** A word of seven letters made seven write
  transactions. The launch record is now written when the reader has not searched for 10 seconds, when the page
  is hidden or closed, or when Diagnostics is opened.
- **Hiding the page is the write that counts.** A phone app is usually left by switching away, which hides the
  page first. A page that is closed or reloaded within the 10 seconds writes on `pagehide`, and the browser can
  end that write before it commits. Those searches are then missing from the earlier launches. This is accepted:
  the numbers are for measuring, and #984 (an earlier launch shows its searches) holds for every launch that was
  hidden or paused.
