---
title: "A short view lets the pinned bars scroll away"
date: 2026-12-23
status: current
superseded_by: []
issues: [979]
prs: []
area: ui
---

# A short view lets the pinned bars scroll away, 2026-12-23

The masthead, the bar under it and the bottom tab bar are sized in rem and stayed in view at every size.
At 200% text they took about half of a 320 by 640 px view and all of a 640 by 320 px one.

- Below 22 rem of view height the masthead scrolls away with the page. Below 14 rem the bar under it does
  too: the letter bar, the section switcher, the mode bar of the Spellcasting worksheet and the result line
  of the Attack routine. The bottom tab bar stays, because it is the way to every other page.
- A phone held sideways at the usual text size (390 px, 24 rem) keeps both bars. The smallest phone held
  sideways (320 px, 20 rem) keeps only the bar under the masthead.
- The height is measured in real rem by a hidden box as high as the small viewport and five rem wide
  (`crates/web/src/short_view.rs`), which sets `data-short` on the root element. A media query cannot do it:
  its rem is the default size of the browser, so it follows page zoom and a larger default font but not text
  enlarged through the root size, which is how iOS Dynamic Type works here. A container query would need the
  page inside a size container, and the fixed bars would then be fixed to it.
- The older rule for the two worksheets (`max-height: 36rem`) stays. It drops the masthead earlier, because
  those pages have a bar of their own that must stay.

The dialogs use a media query (`max-height: 30rem`). They have one scroll at every text size, so
only the shape of the window decides their form.
