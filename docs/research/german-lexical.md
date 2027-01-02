# Finding German PRD entries by distinctive terms

[Issue #1532](https://github.com/phynics/cast-iron/issues/1532) tests whether an
English entry and a German index row describe the same thing. The output is a
private review queue. No translation is generated and no identity, English
entry, language pack or publication decision changes.

## Replay

Use the [offline PRD library](german-library.md), its corresponding English
conversion context and the private book map from the
[source audit](german-source-audit.md). Use a new output directory outside
the checkout. Keep the queue and source data private.

```sh
heavy devenv shell -- python3 scripts/german-lexical-nested.py \
  --database "$private/closed/library.sqlite" --books "$private/books.json" \
  --context "$private/context.jsonl" --out "$private/lexical"
```

The matcher reads the database in read-only mode. It checks catalogue row
digests and compares recorded identity hashes with the supplied context.
Use a trusted native export. The program does not recompile English entries.
The report records the context file hash and digests of the book map and
compatible confirmed pairs. Queue rows identify both source revisions and
show the winning score, each direction's closest competitor and the
contributing English and German terms. An @ prefix marks a known title
mention and a # prefix marks a normalized measurement or dice expression.

## Method

Compare only entries of the same kind with a common mapped publication.
Use English titles and typed body text, German index titles, descriptions,
prerequisites and selected category fields. The German text can be very
short. Chapter prose and translated overlays are outside this experiment.

Group confirmed pairs sharing a normalized title in either language, then
assign whole groups to the holdout by digest modulo five. All documents
remain candidates and contribute monolingual frequency counts. Only training
pairs teach bilingual associations and title references. The baseline uses
neither. Both runs use the same title boost, light suffix removal, German
compound splits where both halves occur independently, and the converter's
dice and distance normalization.

A term must occur in at least two paired examples to teach an association.
Keep up to three English terms per German term by co-occurrence divided by
the geometric mean of their document counts. Ignore associations below
0.35 and terms in more than a fifth of the training pairs on either side.
Weight terms by inverse document frequency and compare normalized vectors.
Title terms get weight three, body terms one and mechanics two. A known
title mentioned in prose can contribute even when the text has no link.

Count a unique first choice separately from a review suggestion. The latter
requires a cosine score of at least 0.32, a lead of at least 0.08 in both
directions and two non-overlapping clues. A reference and its component words
cannot provide two clues from the same mention. The score is a ranking aid,
not a probability. The final pass learns from all compatible confirmed pairs
and reserves both endpoints of every existing database identity, including
leads and ambiguous records.

## Review

Check the printing, subtype, variants and prerequisites before recording a
decision through the [PRD inventory](german-prd-inventory.md). Verify
mechanics, links and passage boundaries independently before considering any
prose. Suggestions never feed back into training on their own. Rebuild the
library with verified identities before the next run. The
[publication holds](../decisions/2027-01-01-german-source-publication.md)
still apply.

## English v1.2.10 and the closed PRD library

Of 7,430 catalogue rows, 331 lacked a mapped book. Of 1,286 confirmed
pairs, 1,038 trained the dictionary and 248 were held out. The bilingual
method ranked 118 correct entries first (47.6%). Shared terms and mechanics
alone ranked 35 first (14.1%). No baseline pair passed both review gates.

| Kind | Held out | First with shared terms | First with bilingual terms |
| --- | ---: | ---: | ---: |
| Feat | 194 | 25 | 100 |
| Item | 28 | 6 | 10 |
| Creature | 22 | 4 | 6 |
| Trait | 3 | 0 | 1 |
| Spell | 1 | 0 | 1 |

The stricter rule selected 25 of 248 pairs (10.1% recall). All 25 were
correct, including 23 feats, one creature and one item. This small, uneven
sample cannot establish precision for the unmatched population. The same
holdout was reused after deduplicating overlapping evidence.

Refitting on all 1,286 pairs produced 325 review suggestions after excluding
two occupied targets. These cover 232 creatures, 68 feats, 19 items, six
traits and no spells. Both endpoints were unique and absent from the
database identity map. Comparing titles case-insensitively with English and
checking the 7,061-entry provisional tree separately gave these results.

- 160 suggestions repeat the English title.
- Two suggest different titles for entries with existing overlays.
- 163 point to a distinct title on an uncovered entry, including 73 creatures,
  68 feats, 17 items and five traits.

Prioritize feats for manual review. Only one creature passed the holdout
gates, despite creatures dominating the queue. No suggestions were imported.
