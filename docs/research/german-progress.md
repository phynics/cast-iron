# Measuring German coverage

Use the [Milestone E fallback tree](german-fallback-verification.md) and a
candidate built against the same native English context. Keep both trees and
the output private. Run the native provisional compiler and verifier first.
The report expects valid editable records and checks each record against the
current English digest. It rejects unknown targets, unsupported field paths
and draft records.

```sh
heavy devenv shell -- python3 scripts/german-progress-nested.py \
  --context "$WORK/context.jsonl" --baseline "$BASELINE/editable" \
  --candidate "$CANDIDATE/editable" --lineage "$CANDIDATE/lineage.json" \
  --out "$WORK/progress.json"
```

Use a fresh output path. Omit `--lineage` for an individual importer. For a
composed tree use whole-library output. Each selected field digest in the
lineage must match the candidate. Source counts describe the selection step.
The review state count describes entire records, so a mixed provisional record
can include individual editorial choices. Neither count establishes rights.

Milestone G measures source-only coverage against 9,000 titles and 4,000
complete descriptions, including 1,600 spells. Each book group includes
every ID that cites it. Count multi-book entries once in the overall total.
The earlier Milestone F measurements below are historical. Body counts cover
only the complete initial span. The `paragraphs` count measures individual
paragraphs in mixed spans. The `mixed_entries` count measures IDs with such
slots. A translated paragraph or section body adds to `any_prose` even
when the introduction is English. `sections` counts distinct anchors with
any localized field. `title_only` excludes entries with any additional field.
The Core queue lists missing supported fields by ID. An entry with every
supported field can still contain protected English text.

## Whole-span baseline on v1.2.10 before paragraph overlays

Of 32,349 IDs, 23,455 have an eligible initial span and another 6,728 have
eligible prose only in sections. The other 2,166 have no eligible span.
Among 2,761 Core Rulebook IDs these groups contain 1,966, 519 and 276 IDs.
This measures the overlay format before testing a translation or source.
Some eligible tables and styled paragraphs require further conversion support.

The former 95% title and 45% initial-body targets required 30,732 titles and 14,558
bodies. The individual targets for creatures, spells and classes exceed the
current initial-span limits of 197, 2,394 and 48 respectively. See
[#1501](https://github.com/phynics/cast-iron/issues/1501) for adjacent
protected blocks. In particular, 3,458 creatures have eligible prose only
inside sections. Reporting those as translated introductions would hide
missing opening text.

## Paragraph addresses on v1.2.10

Counting ordinary top-level paragraphs in otherwise protected spans of the
same English context gives the following additional opportunities. The last
column counts IDs with a slot before the first heading. An ID can occur in
both the Core subset and a kind row.

| Group | IDs with slots | Paragraphs | IDs with opening slots |
| --- | ---: | ---: | ---: |
| All | 5,345 | 10,849 | 4,960 |
| Core | 214 | 792 | 175 |
| Creature | 3,360 | 3,922 | 3,333 |
| Spell | 243 | 445 | 239 |
| Class | 2 | 11 | 1 |

These are addresses in the source. Conversion can still reject a paragraph,
and the reader preserves English where a special layout rearranges its blocks.

## Historical all-books title run on v1.2.10

[#1511](https://github.com/phynics/cast-iron/issues/1511) retired machine generation
and selection. The measurements below describe the earlier private pack.

This checkpoint uses the [Milestone E baseline](german-fallback-verification.md)
and the reader at `d9503e14`. It predates the three PRD feat title corrections
in [#1508](https://github.com/phynics/cast-iron/pull/1508) and the full Core
description run. It measures a private provisional pack. No entry had
editorial approval.

The machine pass examined all 32,349 English titles. It proposed 25,798,
left 6,489 unchanged, rejected 51 for terminology and had 11 missing or
invalid outputs. The compositor at that revision ran
with `--all-books`, the expanded Foundry and PRD trees, the title pass and
the 64-entry machine pilot. The native provisional compiler and verifier
agreed with the field report. The compositor selected 7,662 Foundry fields,
8 PRD fields and 21,299 machine fields. One entry can combine several sources.

| Measure | Milestone E | Title run | Goal | Shortfall |
| --- | ---: | ---: | ---: | ---: |
| Titles | 5,463 | 26,712 | 30,732 | 4,020 |
| Complete opening spans | 731 | 1,061 | 14,558 | 13,497 |

Of 26,729 entries with any overlay, 24,881 had only a title. The pack also
contained 238 sections and 958 display fields, with no translated section
bodies or isolated paragraphs. Of 2,761 Core IDs, 2,585 had titles and 307
had opening spans. Only 174 had every supported field. The opening spans
covered 757 spells, 184 class options, 39 racial traits, 38 items, 28 feats
and 15 rules. All other kinds still relied on English for opening prose.

### Offline Chromium check

A temporary Playwright spec ran once on Chromium 159.0.8154.6. After installing
English it took the browser offline and made the local server refuse requests.
Selecting the pack files through activation took 30.0 seconds. The 8,951,920
stored bytes included a 2,932,819-byte provisional lookup and 2,882,767-byte
provisional title file. Peak summed renderer RSS sampled every 50 ms during
import was 721,216 KiB, including the running reader and shared pages counted
by each renderer. This is a single host observation.

Provisional text started disabled. Enabling it survived reload. Both spell
queries reached the same English ID. Median time from search navigation to a
visible result over 11 trials including the first was 371 ms for `Light` and
231 ms for `Licht`. Switching to the original and back worked. Flipping one
byte in the provisional lookup caused an error and left the prior installation
usable after reload. Disabling previews restored English. The only server
log entry was a refused service worker check.

The site size check passed. The compiled English and site manifests matched
byte for byte. The English library occupied 39,621,499 bytes and the WASM
6,095,382 bytes. This run did not test the standalone HTML or mobile import.

## Milestone G source-only replay on v1.2.10

The baseline was the private #1511 pack with 6,046 titles and 1,257
complete initial descriptions. The replay used the
[GitHub identity comparison](german-indexed-sources.md),
[nonspell evidence](german-prd-extras.md), [spell snapshots](german-prd-inventory.md)
and [Core chapters](german-chapters.md). Replaying the identity and nonspell
evidence produced identical files. Comparing the final editable records to
the baseline found 817 added fields, zero changes and zero losses.

| Kind | Additional titles | Additional complete descriptions |
| --- | ---: | ---: |
| Feat | 567 | 19 |
| Rule | 62 | 13 |
| Item | 34 | 0 |
| Trait | 29 | 0 |
| Skill | 26 | 0 |
| Creature | 2 | 0 |
| Spell | 0 | 65 |
| Total | 720 | 97 |

The native verifier counted 6,883 of 32,349 IDs with provisional German
content, including 6,766 titles, 1,354 descriptions, 238 sections and
958 display fields. No fields counted as reviewed. The 2,589,467-byte
installation retains compressed chunks. The shortfalls are 2,234 titles and
2,646 descriptions, including 587 spell descriptions. Of the spell snapshots
held back, 276 had unresolved links, 236 failed the combined comparison
of numbers, structure, prose units and links, and 101 lacked replaceable
prose or contained protected blocks. Existing English fallback remains.

The private report groups gains by every cited publication. The largest
title gains were Ultimate Combat (149), Advanced Race Guide (138), Core
Rulebook (101) and Advanced Player’s Guide (98). Core gained 40 descriptions.
The chapter inventory distinguishes observed pages from unvisited links.
An entry citing several books does not prove a translation exists for each
printing.

A temporary Chromium test installed the English library, disconnected the
browser and refused server requests. The local pack installed offline.
English and German search found the same ID, the original toggle worked,
and a corrupt replacement left the working pack available after reload.
Disabling previews restored English. The only recorded request was a
refused service worker update. The separate historical machine pack test
in #1522 passed in Chromium and WebKit. Neither source is cleared for
publication.
