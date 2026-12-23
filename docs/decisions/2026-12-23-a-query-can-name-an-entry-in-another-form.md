---
title: "A query can name an entry in another form"
date: 2026-12-23
status: current
superseded_by: []
issues: [974, 975]
prs: []
area: search
---

# A query can name an entry in another form, 2026-12-23

Refs [#974](https://github.com/phynics/cast-iron/issues/974) and [#975](https://github.com/phynics/cast-iron/issues/975). Every word of a query must match, so a reader who types more than the name, or another form of it, lost the entry. All of this runs at query time: `INDEX_FORMAT_VERSION` and the serialized index do not change.

## Lookups

- **A second, short set of words.** `crates/search/src/lookups.rs` reads four forms from the query: a last part in brackets (`weapon focus (longsword)`), a leading bonus (`+1 flaming burst`, also with a weapon after it), a condition with the word "condition" (`prone condition`), and an irregular plural (`wolves`). A query with none of them pays only for the parse. A quoted query adds no lookup, because quotes ask for the exact words.
- **Titles only.** A lookup adds an entry whose title is that name, never an entry that only prints the words. The added entries count in the results, in the chip numbers and in the highlights, so the numbers agree.
- **Below the typed words.** A lookup scores 0.85 of what the same words would score when typed, so an entry with exactly the typed title stays first.
- **Closed tables.** The conditions and the irregular plurals are short lists in code. A suffix rule for plurals was rejected: regular plurals already work through the prefix match, and a rule for `-ves` would turn other words into names.
- **A condition before what ends it.** A rule whose title is a condition gets a small extra score for a query of exactly that name, so Stunned stands above the paladin mercy with the same title. A general preference for rules over class options was rejected, because it moves `fire`, `charm`, `darkness`, `death` and other names in the ranking golden.

## "Did you mean" for one name typed as two words

`long sword` finds more than 100 entries that hold both words, so the limit of 3 results in `2026-11-16-search-did-you-mean-for-misspelled-names` hid the correction. Above that limit the search now makes one cheaper check: it joins two neighbouring words and offers the result when an active entry carries it as a name and no title holds the words as typed. `short sword` therefore gets no suggestion. The typo search still runs only at 3 results or fewer. This replaces two sentences of that entry: "Callers that already have a result count skip the call above 3" and, for two words that make one name, "are not joined or split". Its remark that plural forms are left to the prefix match no longer covers the irregular plurals above. The rest stays, and so does the rule "suggest, do not substitute".

## What the page says

- **Hidden matches are counted as rows.** The line for inactive books counts folded rows, the unit of the count line, so the two numbers add up after Show. The count line no longer has a second total in publication entries. The line names the book with the most hidden matches and says how many others hold some.
- **A chosen publication is always named.** It stays on after a new query and after "All entries", so its pill stands above the results when the scope pill does not name it already.
- **Escape keeps the query** in the field of the results page. A browser clears a search field on Escape, and the address followed. "Clear search" is the control for that.
- **`cure` keeps its order.** The rule that has a section "Cure" stays first, because an exact section name beats the start of a title everywhere else. The folded row now shows that heading, so the reader sees why it is there.
