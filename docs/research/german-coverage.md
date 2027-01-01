# German coverage beyond spells and feats

[Milestone C inventory #1437](https://github.com/phynics/cast-iron/issues/1437) · 2027-01-01

Of 3,194 one-to-one title candidates, **3,071 have a German key**. A key can still
lack a name or description. No record was reviewed or activated by this analysis.
[Source decisions](../decisions/2027-01-01-german-source-publication.md) apply separately to each source.

## Reproduce the comparison

Use the same local inputs as the [spell and feat inventory](foundry-german-inventory.md).
Compile the pinned English library with `cargo xtask content` first. The script checks
the corpus tag, both digests for every English entry shard, unique IDs, total entry
count and German module version. Compare the input hashes before comparing runs.
Keep the JSON report out of Git. It includes source keys and book associations.

```sh
python3 scripts/german-coverage-nested.py \
  --library generated/content --base /path/to/base.tgz --german /path/to/module.zip \
  --output generated/german-coverage/report.json
python3 scripts/test-german-coverage-nested.py
```

| Input | SHA-256 |
| --- | --- |
| English manifest, corpus v1.2.2 | `1b4156074335e5a4459ed4b75f57011ee240a314c643f23e7c2ea0bac33a0cc6` |
| PF1 v11.11 packs archive | `2d5a15e86feee9abede786b418cf2c36999753e688626cde57c36df3aa4eaded` |
| pf1e-de 11.5.2 ZIP | `9be0f3a3f3e2b8adaea180bcebcc47addf429f2fe457a397dbb49643a87222d3` |

The separate script skips the dedicated spell and feat packs and their 6,689 English
entries. It leaves their overrides and reports untouched. The other 25,565 entries
contribute 37,803 comparison units after adding headings and tables. Only the parent
entry has a permanent ID. A body path locates a nested unit in this snapshot only.

| English comparison unit | One-to-one | Conflict | No match | Untitled |
| --- | ---: | ---: | ---: | ---: |
| Items | 1,238 | 84 | 6,773 | 0 |
| Classes | 45 | 0 | 4 | 0 |
| Class options and class headings | 1,565 | 432 | 1,842 | 0 |
| Races | 74 | 0 | 2 | 0 |
| Creatures | 11 | 4 | 3,695 | 0 |
| Creature ability headings | 2 | 10 | 308 | 0 |
| Templates | 122 | 0 | 48 | 0 |
| Rules and rule headings | 136 | 556 | 13,191 | 0 |
| Tables | 1 | 0 | 167 | 2,248 |

Another 5,245 entries have no supported kind mapping. The report retains them by
kind and book. Start review with classes and races. For items, 398 English units
with leads have at least one missing description. An unidentified description is
a different field. All 15 creature leads lack a usable description. All 122 template
candidates and one class option candidate lack a German key.

## Read the report

- Each side's `candidates` contains zero-based indexes into the opposite array.
  English rows carry the parent ID, path, book IDs and any heading anchor. Source
  rows group records by pack and English key, including all eligible record IDs
  and excluded IDs. Journal pages keep their parent key and use parent-qualified page IDs. Nested action and table
  result counts describe structure only. They do not identify individual rules.
- The script checks pack, category and record type before comparing normalized
  English titles. For example, Ultimate Equipment records are roll tables, and
  class abilities use the Foundry feat type. Ability suffixes (Ex, Su, Sp) drop
  out for comparison. Creature and template headings qualify under Special
  Abilities or with an ability suffix. This misses abilities embedded in prose.
  Inspect the parent and printing before trusting a heading match.
- A collision on either side or multiple eligible Foundry records under a key
  produces a conflict. No title match establishes equivalent mechanics. Untitled
  tables need parent-level inspection. No fallback to an unrelated pack occurs.
- Of 8,119 source units (including 549 journal page groups), 3,194 are candidates,
  371 conflict and 4,172 have no match. The other 382 break down into 263 outside
  the supported packs, 114 folders or incompatible types, four keys without a
  base record in the supported packs and one German page with no base page. The union retains base-only records too.
- `totals` groups English units by comparison kind and source units by pack.
  Each unit counts once in `(all)` and once per associated book. Source book
  assignments are provisional. Missing-field counts overlap statuses and count
  a unit once if any linked candidate lacks the field. The English `missing`
  lists correspond to the candidate indexes in order. Presence checks do not
  establish completeness, language, link integrity or permission to publish.

## Journal page reconciliation

The pinned PF1 journals contain 550 page IDs under ten parents. Two pairs of
pages share a title within their parent. That leaves 548 distinct parent and
title combinations. The German snapshot also has 548 page keys, but only 547
combinations agree. Keep both duplicate groups in conflict even where a German
key exists. One base page lacks a German key and one German key has no matching
base page under that parent. The former remains a lead with missing fields.
The latter is excluded from matching, even if its title matches an English rule.
The reader supports the pinned export's indented page list with single-line
IDs and names. Review that layout when updating the base snapshot.
