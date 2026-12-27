---
title: "Spell rows lead with the summary"
date: 2026-12-24
status: partly-superseded
superseded_by: ["2026-12-27-expanded-spell-facts"]
issues: [1031]
prs: []
area: ui
---

# Spell rows lead with the summary, 2026-12-24

Refs [#1031](https://github.com/phynics/cast-iron/issues/1031). The owner chose each layout from pictures of the wizard list of level 3. On that list 9 of 10 summaries were cut, because the casting time, the save and the book took the room.

Replaces the fact line and the limit of 70 characters in [2026-11-06](2026-11-06-spell-lists-you-can-choose-from-issue-144.md), the order of the facts in [2026-11-07](2026-11-07-spell-row-density-compact-and-wide.md), and the facts of the one-line row in [2026-12-23](2026-12-23-compact-spell-rows-are-one-line-on-a-wide-list.md). The two densities, their toggle and the widths at which a Compact row is one line stay.

| Layout | Name line | Below it |
|---|---|---|
| Phone, Compact | Name, school | Unusual casting time, summary, on one line |
| Phone, Expanded | Name, short school, book | Unusual casting time, summary, on two lines; the save closes the second |
| Wide, Compact | Name, unusual casting time, summary, school | – |
| Wide, Expanded | Name, save, school, book, in columns | Unusual casting time, summary, on one or two lines |

- **Three lines at most.** An Expanded row never gets a fourth line at the usual text size. The summary takes the room that the facts leave. With large text (a list narrower than 18 rem) the save has a line of its own and the summary has up to three.
- **What gives way on a phone, in this order.** The school is short below 26 rem of list width. A book that does not fit beside it is left out whole. A very long name ends in an ellipsis. The save is never cut, and the app ends a summary in an ellipsis only where the text has filled its lines.
- **The casting time shows only when it is not 1 standard action.** A line above the rows says so. Most spells have the usual one, so naming it told a reader nothing.
- **Saves have a short form** (`crates/web/src/spell_row.rs`): `Will save` when a success negates the spell, otherwise with the outcome, such as `Reflex save, half`, or `Will save, see text` when no single outcome is true. A row with two saves names no outcome, because it can belong to only one of them: `Reflex and Will saves, see text`. A spell that allows no save in some uses says so: `Reflex save, half, or none`. `(harmless)` stays when it is true of every save; `(object)` stays when the save has it and `(harmless)` does not stand there. The word `save` stays (#976). The entry page shows the printed wording.
- **A Compact row has no save and no book.** The line above the rows says to a screen reader that Expanded rows show the save.
- **The markup has one reading order for every layout:** name, save, school, book, summary. A phone draws the save and the short school a second time with `aria-hidden`, so a screen reader gets each once and the school in full. The save floats, so that the summary can use the rest of its line; an element for it would have to stand inside the summary.
- **The gist limit is 250 characters, not 70.** A wide row has room for about 230, so nearly every gist that the library cuts still fills its row. 43 of 3,030 sentences are cut (2,422 at 70). `lists.json.gz` grows by 48 KB to 188 KB, and the whole library download is about 39 MB. 200 characters would cut 199 sentences; no limit would cost only about 1 KB more, but lets one sentence of 370 characters set the size of a row in another view.
- **No new schema version.** The field is the same. The spell lists of an older app clip a longer gist as they clipped the short one, with a little less room for the book; its spellcasting worksheet shows whole sentences over more lines until the app updates. An older library in the new app shows its short gists with their "…".
- **The spellcasting worksheet does not change.** Its rows show a gist only when the sentence is whole and at most 70 characters with its period, as before, and its spell picker and spellbook clamp a gist to two lines, or one on a wide screen, which keeps their row heights.

Rejected: the facts stacked at the right of a wide row (always three lines, and more summaries cut); the save on the name line of a phone (the owner wants the school there).
