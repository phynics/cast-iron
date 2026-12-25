---
title: "Search finds other forms of a word, abbreviations in a longer search, and a page before its rule"
date: 2026-12-25
status: current
superseded_by: []
issues: [793, 1148, 1149, 1150]
prs: []
area: search
---

# Search finds other forms of a word, abbreviations in a longer search, and a page before its rule, 2026-12-25

Refs [#1148](https://github.com/phynics/cast-iron/issues/1148), [#1149](https://github.com/phynics/cast-iron/issues/1149) and [#1150](https://github.com/phynics/cast-iron/issues/1150), which hold the searches that failed. All of it happens at the time of the search. The format of the index does not change.

- **Each word also finds its plural and its possessive, at any place in the search.** The index drops the apostrophe, so Mage's Disjunction holds `mages`, and only the last word of a search may be the start of a longer one. A plural finds its real singular: `runes` finds `rune` and no longer `run`.
- **Another form counts less than the word, and only once.** A document that already holds the word gets nothing more for a second form in its text. The exception is a form in the title when the word is only in the text: without it, the text of Cat's Grace, which says "cat", hid the name of the spell. How a term matches is a type (`TermMatch`) and no longer read from its weight.
- **A known abbreviation is written out wherever it stands**, and the result is a second search that ranks below the words as typed. Nothing is written out when a part of the search is in quotes.
- **A rule goes below a class, a prestige class, a race or a skill of the same name.** The rule loses points, and the page gains none. The other way was tried: it moves the race Goblin above the creature, and that is a question of its own. This way only rules move.
