---
title: "Choose a differing book version after the rule text"
date: 2026-12-28
status: current
superseded_by: []
issues: [1329]
prs: []
area: ui
---

# Choose a differing book version after the rule text, 2026-12-28

A reader looking up a rule can start reading immediately. The Book menu comes after the
text, near the citations. It switches the complete entry and replaces the current visit.
Stars and shared links keep the permanent id of the selected printing. Back still returns
to the list. An explicit entry address never redirects to a newer printing.

For each group of matching printings, Search and the alphabetical list show the newest
matching active book by primary publication date, with undated books last and ties in id
order. Search keeps the position earned by the highest ranked match. A source filter
takes precedence. A record with several credits remains one entry.

The compiler compares candidates with the same kind, normalized name and parent.
Creatures, chapters and indexes are excluded. The same primary book or a direct revision
edge also disqualifies a pair. Standalone rules such as Scent are eligible. Every pair in
a group must share at least half the shorter prose in ordered, non-overlapping passages of
at least three words. If neither entry has prose the test uses printed values. This can
leave a substantial rewrite such as Horse separate. That is preferable to substituting
a magic weapon for a cursed net that happens to have the same name.

Differences in printed values matter even when the prose matches. A reader sees one
choice per distinct text, with links for identical and inactive copies. With fewer than
two choices the links suffice. A library without the optional `printings.json` index
retains its original title folds and links. The index uses catalog positions only within
one verified library. Addresses and saved data never use those positions.
