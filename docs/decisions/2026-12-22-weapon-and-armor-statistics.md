---
title: "The compiler reads weapon and armor statistics from the item stat blocks"
date: 2026-12-22
status: current
superseded_by: []
issues: [671]
prs: [938]
area: content
---

# The compiler reads weapon and armor statistics from the item stat blocks, 2026-12-22

The key set is the one of the [design note](../research/content-model-batch-design.md), section 1.
As [the body owns printed values](2026-12-22-body-owns-printed-values.md), #671 adds no corpus key.
The rows, the accepted values and the report are in
[corpus-format.md](../corpus-format.md#weapon-and-armor-statistics).

## Shape and versions

- An `item` entry gets the optional keys `weapon` and `armor`; `fields` and `attributes` stay.
- **`SCHEMA_VERSION` stays 9**, `INDEX_FORMAT_VERSION` and the corpus format stay, for the reason
  of [the affliction and trap keys](2026-12-22-affliction-and-trap-statistics.md): an older reader
  ignores an unknown key. The schema of the released app (`6ee1e92c`), and this schema without the
  feature, read every entry of the new library.
- **One schema feature, renamed to `printed-fields`.** It was `affliction-trap-fields` and now
  holds the readers of all four groups. The client turns on all of them or none.

## What the design note left open

- **Damage** holds only Small and Medium; an entry that states one of the two keeps it. A dash for
  a size gives no item. Special, typed (`1d4 fire`) and other sizes are refused.
- **`types_join`** is the key for `any` or `all`, beside `types`. `fire`, `Force` and the other
  technological damage types are refused: they are correct text with no value in B, P or S.
- **Class** of `one-handed ranged` and `two-handed ranged` is `ranged`. The hands stay in the body
  until a filter needs them.
- **A cell with a note is refused** (`+1 (and see text)`, `80 ft. (see text)`), and so is a value
  for compact and expanded forms. A number without its note would mislead.
- **Several variants give nothing.** An entry that prints the group in two blocks (shield spikes,
  for a light and a heavy shield) or in prefixed rows (lamellar, kobold tail attachments) has no
  one value.
- **Ammunition with a `Weapon Class` row is read** as the table prints it: some carried arrows get
  a proficiency and a class and no damage.
- **Shield class** comes from the `Shield Bonus` row where no row names a class.
- **`special` and `groups` are closed lists** of what the tables print. A new word is refused and
  reported, so the list is extended with a look at it.
