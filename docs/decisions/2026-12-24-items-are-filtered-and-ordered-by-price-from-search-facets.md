---
title: "Items are filtered and ordered by price from search facets"
date: 2026-12-24
status: current
superseded_by: []
issues: [943]
prs: [1024]
area: ui
---

# Items are filtered and ordered by price from search facets, 2026-12-24

The item list filters by price range and can be ordered by price. It reads the number that
[the compiler reads from the printed price](2026-12-22-item-price-in-copper.md), through the search
index, as [the affliction and trap filters](2026-12-23-affliction-and-trap-filters-read-search-facets.md)
do. `SCHEMA_VERSION` and `INDEX_FORMAT_VERSION` stay.

- **Ten fixed ranges** (`crates/schema/src/price.rs`, shared by the compiler and the client). A limit
  belongs to the range that ends on it: an item of 10 gp is `Over 1, up to 10 gp`, so no amount is in
  two ranges and the labels say which. Rejected: a free minimum and maximum, which needs a control
  that no other list has.
- **A second facet holds the exact price,** `price_cp`, only to order the rows. It is in no menu, no
  search filter, no count and no row tag (`ORDER_FACET` in `crates/search`). It costs less than
  loading 8,000 entries or a new index format.
- **No single price is its own group,** last in both directions. A range filter leaves those items
  out, and the list says how many.
- **Printings fold by price.** In price order, printings of one item share a row only when they have
  the same price, so that no row shows a price that one of its printings does not have.
- **An older library** has neither facet: no price menu, no price order, and a link that names one
  narrows nothing.
