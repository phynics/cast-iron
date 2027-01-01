# German fallback verification on v2

[Milestone E verification #1474](https://github.com/phynics/cast-iron/issues/1474)
compares the [original bulk run](german-bulk-verification.md) with the
integrated reader and importers at `7eb26f94`. All counts use the same
32,349 English IDs in Cast Iron Data v1.2.10. An entry counts once if
it has any provisional field, including a single section title.

| Stage | Entries | Entry titles | Bodies | Sections | Display fields | Title only |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Original Foundry import | 5,242 | 5,125 | 590 | 214 | 939 | 3,757 |
| Updated Foundry import | 5,577 | 5,460 | 731 | 238 | 955 | 3,986 |
| With checked PRD fallback | 5,580 | 5,463 | 731 | 238 | 955 | 3,989 |

The two Foundry passes recovered 139 spell and two feat descriptions and
added 359 titles. Of the 43 class option titles, 19 belong to standalone
entries and 24 to sections within existing entries. This accounts for
the difference between 359 titles and 335 additional entries. All
previously populated fields were preserved, including links and typed
body blocks. A first comparison rejected larger section dictionaries on
three entries. Comparing each original section by its key confirmed that
the new sections were additions.

| Kind | English | With any German | No German | German entry title | German body |
| --- | ---: | ---: | ---: | ---: | ---: |
| Spell | 3,030 | 2,946 | 84 | 2,946 | 504 |
| Class option | 2,874 | 1,340 | 1,534 | 1,340 | 172 |
| Item | 8,111 | 716 | 7,395 | 716 | 32 |
| Feat | 3,662 | 285 | 3,377 | 285 | 15 |
| Rule | 5,380 | 160 | 5,220 | 46 | 8 |
| Race | 76 | 74 | 2 | 74 | 0 |
| Class | 49 | 46 | 3 | 45 | 0 |
| Creature | 3,736 | 13 | 3,723 | 11 | 0 |
| Remaining kinds | 5,431 | 0 | 5,431 | 0 | 0 |

The remaining kinds are traits, archetypes, racial traits, afflictions,
deities, templates, prestige classes, traps, haunts and skills. The
[spell reconciliation](german-mapping.md) held 83 identities and
withheld one more title identical to English. Of the 2,946 spells with
German titles, 2,442 still lack German bodies.

## Source boundaries

The [PRD inventory](german-prd-inventory.md) was rerun with the updated
Foundry input. It now lists 1,594 single-page leads for missing bodies
(1,310 spells, 219 feats, 63 items and two creatures). These still need
individual review. The only PRD additions were three previously missing
feat titles. No PRD body was imported.

The [earlier study](german-prd-fallback.md) cautions against combining
wording from different printings. The private provisional importer can
fill a missing field on an existing entry when identity and source evidence
have been checked. It never splices two passages into one body. Foundry
fields take priority, and the original English record remains available.
The mixed-source path was exercised with original fixtures. Neither
source is cleared for publication under the [current decision](../decisions/2027-01-01-german-source-publication.md).

## Local pack

Two runs of the PRD importer on the same updated Foundry tree and saved
index evidence produced byte-identical inventories, editable files and
compiled format 3 packs. Native verification reported no stale, draft
or reviewed entries. The pack occupies 1,848,677 bytes with gzip retained.
Its manifest SHA-256 is
`749f85366a438a7521052b148df46265ea3ba0aba33b232cef5b023b89082a83`.
