---
title: "Link Animal Tricks credits within each rule"
date: 2026-12-16
status: current
superseded_by: []
issues: [783]
prs: []
area: ui
---

# Link Animal Tricks credits within each rule

Ultimate Wilderness prints a version of Aid. Adding that book to Animal
Tricks as a whole would change which entries appear when a reader selects
books. Keep the publication on the trick where the corpus credits it.

In v0.1.75 each trick and training purpose starts with a bold DC and a
plain text line of credits. Recognize this form only in Animal Tricks.
Match each title exactly against the full installed catalog so a reader can
still open a book they turned off. Leave unknown and ambiguous titles plain.
Libraries without book pages and earlier paragraphs keep their text.
This uses existing typed nodes and needs no library migration.
