# German PRD inventory and local fallback

[Inventory #1471](https://github.com/phynics/cast-iron/issues/1471) and
[fallback #1472](https://github.com/phynics/cast-iron/issues/1472) extend the
[Foundry bulk pilot](german-bulk-verification.md). Both [publication holds](../decisions/2027-01-01-german-source-publication.md)
remain in force. Use private working directories for all inputs and outputs.
The app never looks up a PRD page. Do not put source text, bilingual mappings,
snapshots or generated packs in Git or in the site.

## Index evidence

The five German PRD indexes checked on 2027-01-01 list 7,430 rows in total.
Each provides German labels and numeric page IDs. There is no Cast Iron ID.
An index description can be a summary. It must never replace the English body.

| Saved JSON | German PRD index | Rows |
| --- | --- | ---: |
| `feat.json` | [Feats](https://prd.5footstep.de/TalentIndex) | 1,500 |
| `spell.json` | [Spells](https://prd.5footstep.de/ZauberIndex) | 1,901 |
| `creature.json` | [Monsters](https://prd.5footstep.de/MonsterIndex) | 1,918 |
| `item.json` | [Magic items](https://prd.5footstep.de/Magische-Gegenst%C3%A4nde-Index) | 1,674 |
| `trait.json` | [Traits](https://prd.5footstep.de/Wesenszug-Index) | 437 |

The index page's `prd_table` gives a `data-src` URL. The table loads JSON
with a URL-encoded `q` parameter. The study used
`{"draw":1,"start":0,"length":2000}` for each saved response.
The importer requires the complete unfiltered table, unique IDs within each
kind and a matching permalink for every name. The results include NPCs in
the monster index and only magic items in the item index. Counts are source
rows, not estimates of additional coverage.

## Reproduce a private review

Start with the [Foundry editable tree](german-bulk-conversion.md) and the
exact conversion context for the English library. Supply an evidence JSON
object with a `books` dictionary mapping checked German publication labels to
English publication IDs, and a `reviews` array. Both can start empty.
Run in the development shell with Python 3.12 or later and a built xtask.

```sh
heavy python3 scripts/test-german-prd-nested.py
out=$(heavy python3 scripts/german-prd-nested.py \
  --indexes "$indexes" --evidence "$evidence" --foundry "$foundry/editable" \
  --library generated/content --context "$context" --xtask target/debug/xtask)
heavy target/debug/xtask language-pack compile-provisional generated/content "$out/editable" "$out/compiled"
heavy target/debug/xtask language-pack check-provisional generated/content "$out/compiled"
```

The new directory contains a private `inventory.json` and a new editable tree.
Only use the compiled result after native verification. The inventory lists
each page with its row digest and each English ID with its entry digest,
missing title or body before fallback, and any same-kind, same-book leads
from case-insensitive German title equality. A lead alone never adds a field.
A missing lead usually means the ID lacks a German search key. It does not
establish absence from the PRD. Totals include every English ID once per
kind and once per associated book. Book counts can overlap.

For each identity examined, record `target`, `english_sha256`, `evidence`
(printing, distinguishing mechanics and any limitations), and `decision`.
Use `absent` only after checking the relevant source, or `ambiguous` for
unresolved variants. A `confirmed` identity also requires `page` and
`row_sha256` copied from that kind's inventory. One page cannot be assigned to
two IDs of the same kind. Check any change of snapshot or book mapping before
carrying reviews forward. The evidence file is a trusted local review input.
Confirmation identifies a rule and does not grant editorial approval.

Optionally supply a checked, complete plain-text transcription as a
`paragraphs` array and its `paragraphs_sha256`. Use the same digest function
as the inventory, SHA-256 of Python's UTF-8
`json.dumps(value, ensure_ascii=False, sort_keys=True)`. This binds the
transcription to the review. It cannot establish semantic equivalence.
Do not transcribe through links or omit tables or other structure.
The importer emits typed text only. It withholds a body that would
replace existing translated sections or lose English links, numbers or
required structure. English stat blocks remain canonical. A later Foundry
conversion takes priority when the importer is rerun on its fresh output.
The pack retains the original source locator and names each PRD field on
mixed records. All additions remain provisional.

## First comparison

The baseline was the 5,242-record Foundry pack for Cast Iron Data v1.2.10.
The local publication crosswalk covered the Core Rulebook, Advanced Player's
Guide, Ultimate Magic, Ultimate Combat, Advanced Race Guide, Ultimate Campaign,
Mythic Adventures, Advanced Class Guide, Occult Adventures, Ultimate Intrigue,
Ultimate Equipment, NPC Codex and Bestiaries 1–5. Rows without a checked book
association did not generate leads.

| Kind | English IDs with one candidate page | Of those, missing a body | Multiple candidate pages |
| --- | ---: | ---: | ---: |
| Spell | 1,570 | 1,327 | 0 |
| Feat | 163 | 150 | 2 |
| Item | 60 | 60 | 0 |
| Creature | 2 | 2 | 0 |
| Trait | 0 | 0 | 0 |

The 1,539 single-page leads without a translated body are a reading queue.
A page may be shared by more than one English ID. Neither the identity nor
the availability of compatible prose follows from the count. For example,
the trait index has 437 rows but the baseline supplies no German trait titles
for this comparison. Traits require an independent identity check.

The [earlier page study](german-prd-fallback.md) supplied three direct base
feat identities. The two Advanced Player's Guide titles and one Ultimate
Magic title were present under their expected books and absent from the
Foundry pack. Only their titles qualified for this trial. Their prose still
requires a link and mechanics review. The mythic conflict and partial spell
families remain outside the trial. No ID was declared absent from the PRD.

## Standalone spell pages

For the [source-only import](https://github.com/phynics/cast-iron/issues/1511),
start with the Foundry converter output. Supply the same private evidence and
chapter directory as above and add `--spell-pages <directory>`. Store complete
HTML snapshots of the German PRD permalink for each numeric page ID as
`<ID>.html` there. Keep the retrieval date and resolved URL with the private
snapshots. The importer runs offline. The output inventory records the
snapshot and index row hashes. A changed page produces a new pack revision
when it contributes text.

Manual decisions take priority. An automatic match needs a single English ID
and a single indexed spell in the same book with the same German title.
The importer compares the school and shared class levels with the English
spell and checks the printed heading, page ID, school and level. It reads
only the description following the statistics. Separately included variants
stay separate. The short index description never supplies a rules body.

Some pages print several paragraphs inside one numbered paragraph. For
[#1524](https://github.com/phynics/cast-iron/issues/1524), comparison with
the corresponding `pathfinder_web` spell detail confirmed the full text
and paragraph boundaries on pages 14437, 14438, 14495, 14878, 14961 and
13040. Page 14985 stays on hold. Only the saved PRD HTML supplies prose.

To opt in, add one item per reviewed spell to the private evidence file's
`spell_boundaries` array. Record the English `target` and `english_sha256`,
numeric `page`, index `row_sha256`, HTML `snapshot_sha256`, a review note in
`evidence` and the description's `start`. Use `resistance` for the first three
pages, where the description starts after the break following
`Zauberresistenz: Ja` inside the statistics paragraph. Use `paragraph` for
the other three, where it starts in paragraph 2. Both modes treat direct
`<br>` elements in the description as paragraph boundaries. The importer
records the review digest in the inventory and source revision. A changed
snapshot leaves the body in English. Duplicate reviews, stale English or
index hashes and ambiguous matches fail the run.

Existing Foundry prose takes priority. A candidate must retain the numbers,
supported structure and canonical link targets of the English body. PRD-only
links retain their visible text. Unresolved links, missing snapshots and
other failed comparisons leave the English body in place. Inspect
`body_fallback` for reasons. A `provisional` match still needs human review
for meaning, printing differences and completeness.

Compile the resulting editable tree directly with `language-pack compile-provisional`
and verify it with `language-pack check-provisional`. The separate field
composer applies its own narrower edition policy. These private research
packs stay outside the site and the public library.

## Verified references and variant pages

The [indexed source comparison](german-indexed-sources.md) produces private
title evidence. For other rules referenced in spells, the evidence file accepts
an optional `spell_links` array. Each item records a decoded site-relative
`href`, canonical English `target`, its `english_sha256`, a short review
note in `evidence` and an optional `anchor`. A mapping can restore only a
link required by English. Duplicate paths and stale references fail the run.
Spell links continue to use the page identity map.

A spell can precede or follow separately delimited variants. Only a single
continuous main passage outside those includes is eligible. Ambiguous or
interleaved passages, unverified statistics and changed numeric values still
fall back to English. Alternate school labels refer to the same canonical
school. The English statistics remain in place.
