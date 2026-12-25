---
title: "A race page is the printed page with a card and an index"
date: 2026-12-25
status: current
superseded_by: []
issues: [1084]
prs: []
area: ui
---

# A race page is the printed page with a card and an index, 2026-12-25

A race page of 15,000 px on a phone had no summary, showed its standard traits as run-in lines, and
reached its parts through a folded list of up to 60 links. The owner chose the alternative that keeps the
printed page and gives it the index of the class page
(`2026-12-25-class-page-is-the-printed-page-with-an-index.md`).

- **The card reads printed sentences.** The corpus types no racial fact yet. The books repeat the same
  sentences from race to race (`… have a base speed of 30 feet`), and `race_summary.rs` knows those and no
  others. A value in any other wording is left out. The card takes no text away: every trait stays in the
  page. When the corpus types these facts, only that file changes.
- **`Traits` in the card links what the card does not say.** A trait that says more than its value stays in
  that line too, such as a speed that armor does not change.
- **Ability scores that differ inside a race are left out.** The lashunta print one line for all and other
  modifiers for each sex, and the skinwalkers a choice inside the line.
- **Each standard trait has a heading.** Its bold label becomes the heading, so only the colon goes. A label
  that is the list of ability scores stays as text under the heading `Ability Scores`. For the seven core
  races the name in the printed list of links becomes the heading and still links the trait's entry.
- **The anchors of these headings start with `trait-`.** Size and class share a name: `?a=medium` is, and
  stays, the favored class option of the Medium. No heading of the corpus changes its key.
- **The traits of a core race are read before the page is drawn,** no longer after the first paint, because
  the card needs them and the text would push the page down. Only the `Replaces …` lines come late.
- **The favored class options are one row with their number.** The index has no row for each class. A class
  page links to the option of a race, and those addresses work as before.
- **A subheading is a row too:** the subtypes, the features of a racial archetype, the companions.
- **The headings before `Favored Class Options` move up one level.** Most races store `Elf Racial Traits`
  one level below `Favored Class Options`. Both are parts of the page.
- **The look of a creature stands before the traits.** Six races have the first sentence of a bestiary entry
  (`This hulking juggernaut …`) after their last trait, where it would read as part of the languages.

What the page of before had, and this one has not:

- `On this page`, with its row for each class of the favored class options. The index replaces it.
- The standard traits as run-in lines (`Keen Senses: …`). Each one is now a heading over its text.
- The side panel for `Refers to` and `Mentioned in` from 64rem. Both are closed rows at the end, as on a
  class page.
