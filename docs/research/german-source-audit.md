# German source and Core field audit

[Source inventory](https://github.com/phynics/cast-iron/issues/1529) and
[Core coverage](https://github.com/phynics/cast-iron/issues/1530) answer
different questions. A downloaded chapter can contain many rules, repeat
another page or have no English equivalent. Even a confirmed identity may
have incompatible prose.

## Replay

Use a private [research database](german-library.md), the native English
context, a verified German editable tree and the private PRD evidence file.
The evidence file's `books` object maps exact German catalogue names to
English publication IDs. Include only established correspondences.
Keep the inputs and report outside Git.

```sh
heavy devenv shell -- python3 scripts/german-source-audit-nested.py \
  --database "$private/library.sqlite" --context "$context" \
  --tree "$candidate/editable" --evidence "$private/books.json" \
  --out "$private/audit.json"
```

The report groups identical documents by title and ordered markup events.
It preserves every path. A different anchor, link or paragraph boundary
keeps two documents distinct. Redirects, missing pages and index shells
never count as content. The frontier lists destinations with no receipt,
including non-rule destinations.

For each publication and kind, `one_to_one_body_ceiling` is the smaller
of two counts, the catalogue rows and the empty English initial body slots.
It bounds **additional** descriptions under a one-row-per-entry assumption
for that catalogue and book. It deliberately includes rows already used
elsewhere, rows with only summaries and unverified leads. Do not add the
book totals together. Multiple books can cite the same English entry.
Unindexed chapters and unmapped books fall outside this estimate.

Each Core ID has a list of fields present and missing. An eligible field
means the English format supports an overlay. A missing field remains
unknown until its source, edition, boundaries and mechanics are checked.
The 95% goal concerns compatible source material. Excluding all unresolved
fields from the denominator would overstate progress.

## Spell statistics

After the [spell identification checks](german-prd-inventory.md), compare
complete printed statistics with the English fields. Accept only explicitly
paired values, preserving the German source wording. This includes the
standard printed metric ranges and the dismissal qualifier on durations.
A missing label, unrecognized qualifier, ambiguous repetition or unsupported
markup leaves that statistic in English. A failed description comparison
does not invalidate an independently matched statistic. Existing Foundry
values take priority. The English mechanics remain authoritative.
