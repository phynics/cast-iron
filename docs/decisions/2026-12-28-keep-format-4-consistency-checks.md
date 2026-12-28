---
title: "Keep the format 4 consistency checks"
date: 2026-12-28
status: current
superseded_by: []
issues: [134]
prs: []
area: corpus
---

# Keep the format 4 consistency checks, 2026-12-28

The owner closed [#134](https://github.com/phynics/cast-iron/issues/134) as not planned.
Keep the existing printed values in both the entry body and `[fields]` for spells,
feats, items and creatures. Keep the checks that report disagreements. New typed
values still come from the body without adding a duplicate key.

This replaces only the planned removal of those copies in format 5 in the
[December 22 decision](2026-12-22-body-owns-printed-values.md).

The [spell audit](../research/spell-body-parity.md) reproduced the library from
the printed rows for all 3,030 spells in corpus v1.0.0. A migration would
leave readers with the same library and remove a way to catch editing mistakes.
Maintainers accept the cost of editing the existing copies together. Reconsider
the migration if those edits become a recurring burden or another change already
requires a new corpus format.
