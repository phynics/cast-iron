---
title: "Search the stat sets of a creature separately"
date: 2026-12-26
status: current
superseded_by: []
issues: [1228]
prs: []
area: search
---

# Search the stat sets of a creature separately, 2026-12-26

Creatures and Add creatures open in Name. A GM can switch the same query to Stat block.
The words can occur on different lines, but must all start words in one set. Otherwise a search
could combine the rider's feats with the mount's attacks and describe a creature that does not
exist. A match belongs to the entry for counting and to the set for the link. Type, CR and the
other list filters still apply to the entry.

Use the labels and values the entry page draws. For example, the row stored as `Spec Att`
on Elephant reads `Special Attacks`. The ordinary search index includes narrative and cannot
supply that boundary or tell the reader which set to open. Build the lookup from the installed
creature shards on demand so existing installations can use it without downloading a library
update. Keep it with that library across changes of list and active books.
