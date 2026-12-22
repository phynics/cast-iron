---
title: "An item price with one amount gets a number in copper pieces"
date: 2026-12-22
status: current
superseded_by: []
issues: [672]
prs: [948]
area: content
---

# An item price with one amount gets a number in copper pieces, 2026-12-22

The owner decided that the compiler derives the number from the printed price and that the corpus
stores no copy (#672). The rows and the accepted forms are in
[corpus-format.md](../corpus-format.md#item-price).

- **The unit is the copper piece, a whole number** (`price_cp`). Every printed single amount is a
  whole number of copper pieces, except one, and a decimal gold value (`0.05 gp`) has no exact
  binary form. The exception is the `0.5 cp` of the halfling little starstones, which the entry
  calls an extrapolation from a price for ten. It gets no number and is reported; a smaller unit
  for that one value would make every other number harder to read.
- **The key is on the entry, beside `weapon` and `armor`**, behind the `printed-fields` feature, so
  `SCHEMA_VERSION` stays 9 and the client holds no reader for it. It is not in `fields`: those are
  what the corpus states, and the corpus reader must keep refusing a `price_cp` key.
- **One amount or nothing.** A price for each size or grade has no one number. An addition such as
  `+50 gp` is not the price of the item. A rate and an amount with a note would mislead without
  their words.
- **The field and the price row must agree.** The client shows the field and the reader of the
  entry sees the row, so a number for one of two amounts would be a guess.
- **The report holds only malformed amounts.** Thousands of prices are correct text with no single
  amount, and listing them would hide the rows that the data repository can correct.
