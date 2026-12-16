---
title: "Start desktop link previews with inline rule references"
date: 2026-12-16
status: current
superseded_by: []
issues: [789]
prs: [854]
area: ui
---

# Start desktop link previews with inline rule references

The [prototype](../research/link-previews.md) showed that a condition's penalty
helps a reader understand another rule without leaving the paragraph. Browse
previews obscured neighboring rows. The first paragraph of a class option could
repeat the restriction shared by the list while its effect began in the next
paragraph.

The first release is limited to whole rule entries linked within top-level
entry paragraphs. Give the rule's title, kind, printed source and an opening
sentence that fits the 200-character limit. If an opening sentence cannot be
shown in full, keep the link by itself. A preview is supplementary reading.
The link remains the sole navigation control.

Read the entry through the installed library after hover or keyboard focus.
Use the same shard cache as entry navigation. Keep the hover region traversable
and make the note dismissible without moving focus.
