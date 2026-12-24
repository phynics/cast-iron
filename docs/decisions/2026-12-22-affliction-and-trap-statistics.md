---
title: "The compiler reads affliction and trap statistics from the printed rows"
date: 2026-12-22
status: partly-superseded
superseded_by: ["2026-12-23-affliction-and-trap-filters-read-search-facets"]
issues: [670, 671]
prs: [922]
area: content
---

# The compiler reads affliction and trap statistics from the printed rows, 2026-12-22

The 462 afflictions and 60 traps of corpus v0.1.78 print their rows only in the body. The body
[owns printed values](2026-12-22-body-owns-printed-values.md), so #670 adds no corpus key: the
compiler reads the typed values. The rows, the accepted values and the report are in
[corpus-format.md](../corpus-format.md#affliction-and-trap-statistics).

## Shape and versions

- The library entry gets the optional keys `affliction` and `trap`. `fields` stays
  `{"kind":"none"}`.
- **`SCHEMA_VERSION` stays 9.** An older reader ignores an unknown key. It refuses a new
  `TypedFields` variant such as `{"kind":"trap"}`, so that shape would have been breaking. The
  schema of the released app (`9fea5d0b`), and this schema without the feature below, read all
  31,773 entries of the new library.
- `INDEX_FORMAT_VERSION` and the corpus format stay.
- **The client does not read the keys.** The schema feature `affliction-trap-fields` holds the
  reader. The compiler and `xtask` (for `entries-round-trip`) turn it on; `crates/web` does not, so
  its two entry fields are zero-sized and the WASM holds no reader. The list filters, a follow-up,
  turn it on and pay the size then.

## The reader

- **It never guesses.** Each value has a closed list or a closed grammar. Anything else gives no
  value and a line in `refused-rows.tsv`; the data maintainers decide whether the text is wrong.
  Legitimate printed text, such as a save formula or a cure that needs a spell, stays refused: the
  body still shows it.
- **One version per entry.** A heading or a bold title ends the rows, so a madness's original rules
  and the addiction disease that a drug causes do not fill the values of the entry.
- **The row reader knows no kind** (`crates/content-compiler/src/printed_rows.rs`), so #671 can use
  it for weapon and armor stat blocks.

## Values

- `delivery` is added to the issue's list: the stat blocks print `Contracted`, and the paragraph
  form prints the same fact in the parenthesis of `Type`.
- A drug prints no affliction type. Its `Addiction` row makes it `addiction`, as its tag says.
- The long `Effect` rows stay body only: no filter reads them. `Terrain`, `Duration` and `Cost` are
  too rare.

## The type tag stays

`affliction_type` must agree with the type tag, and a row that disagrees is refused. The tag is
retired only after a client reads the field.
