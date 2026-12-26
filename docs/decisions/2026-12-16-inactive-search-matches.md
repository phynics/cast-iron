---
title: "Reveal inactive matches for one search"
date: 2026-12-16
status: partly-superseded
superseded_by: ["2026-12-26-search-is-one-place"]
issues: [806]
prs: []
area: search
---

# Reveal inactive matches for one search

A reader can inspect a match without changing what appears on Home, in lists or in future
searches. Show and Hide belong to the current search surface. They leave the address, recent
search and saved books unchanged. Changing the text resets Show. Full Search keeps the choice
while narrowing the same text so a reader can filter the revealed entries by publication or kind.

Active entries keep their rank and printing groups. Inactive entries follow in their own groups,
so revealing another printing cannot turn an existing link into a disclosure. Any active member
book keeps a shared entry in the active set exactly once. Book sections stay active-only.
Quick search allows up to eight more suggestions so a full active list still has room for a
match. Its button sits outside the listbox and returns focus to the field for arrow keys and Enter.

Muted titles keep snippets and highlights at their usual contrast. The book name and the word
`Inactive` in the accessible name convey the distinction without relying on colour.
