---
title: "Reuse the spell list line when choosing a spell"
date: 2026-12-27
status: partly-superseded
superseded_by: ["2026-12-28-spellbook-and-prepared-effects"]
issues: [1175]
prs: []
area: ui
---

# Reuse the spell list line when choosing a spell, 2026-12-27

The owner chose page 7 for [#1175](https://github.com/phynics/cast-iron/issues/1175).
A preview has room for the whole line. A reader comparing choices in Search or
Spellcasting gets the main sentence. Where the printed line leads with “Wizard
only.” or “Oracle only.”, keep that restriction with the effect that follows.
[Quick search and Search share one list](2026-12-26-search-is-one-place.md). When a query needs a word or a phrase
from the body, keep the excerpt that shows the match. The effect is a description
of the control, so it does not lengthen the name.

Use the spell list already cached by the installed library. It holds the line
once per spell, or the printed opening sentence when the spell has no summary.
The optional stat texts cover only spells named on creature stat lines. Expanding
them would duplicate text and leave older installations with gaps. Reject a cut
line. A preview can still read a whole sentence past the spell statistics.
A picker without a line keeps its facts and Search keeps its usual excerpt.

Keep prepared rows at their old height. Leave the full entry, bookmarks and the
feat list alone. Next feats need approved feat summaries. A printed opening
sentence from a stat note is no substitute.

On [All versions](2026-12-27-numbered-spell-lists.md) each of the 26 reviewed
members has its own approved summary in corpus v1. Use its own id even when
several effects read alike. Earlier libraries and untagged ones keep the
levels alone because their list field can contain ordinary opening prose.
Check the summaries again before extending this to a new corpus major version.
