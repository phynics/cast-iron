# German feat gaps by Foundry pack and book

2027-01-01 · [Feat study #1436](https://github.com/phynics/cast-iron/issues/1436) · [v2 localization #1223](https://github.com/phynics/cast-iron/issues/1223)

The 3,659 English feat IDs yield 359 dedicated-pack candidates and 3,300 dedicated-pack gaps. All 63 exact cross-pack leads point to other record roles. Six targeted German PRD checks within the 3,300 gaps yielded four direct candidates, one candidate with an extra mechanical clause, and one mechanical conflict. These are research outcomes. Both German sources remain subject to their separate publication reviews.

## Baseline and variants

| Dedicated `pf1.feats` name comparison | English IDs | Interpretation |
| --- | ---: | --- |
| Unique exact | 210 | Title shared with one English ID |
| Ambiguous exact | 144 | 72 keys shared by two IDs each |
| Same sorted words only | 5 | Three armor proficiency word-order changes and two punctuation or capitalization normalizations |
| Neither exact nor same sorted words | 3,300 | 63 exact titles elsewhere and 3,237 without an exact cross-pack title |
| **All feats** | **3,659** | Counted once by permanent English ID |

The dedicated pack has 313 English records and 313 corresponding exact German keys. The reverse count is 210 singleton keys, 72 collision keys and 31 keys without an exact English feat ID. Every exact collision includes a `/teitr` alternative, including Power Attack, Cleave and Dodge. Four more IDs with that suffix and all 162 feat IDs ending in `/mythic` fall in the 3,300 gaps. These suffix counts describe ID shapes. Their shared title cannot establish variant coverage. Check the base, alternative, stamina and mythic rules against their own source and mechanics. The five reordered candidates include Extra Lay on Hands and In Harm’s Way. Core’s 176 associations break down into 105 unique exact, 67 ambiguous exact and four sorted-word candidates, with zero dedicated-pack gaps by this metric. The dedicated counts measure titles only. [Inventory method](foundry-german-inventory.md).

## Cross-pack inspection

Each of the 63 gap IDs has one distinct exact-title lead. I checked the Foundry record category, type and system subtype, then checked whether its own German pack had an exact key with a populated name and description.

| Foundry pack | Role in the English snapshot | Leads | German key with both fields |
| --- | --- | ---: | ---: |
| `pf1.class-abilities` | Class feature, `feat/classFeat` | 45 | 44 |
| `pf1.companion-features` | Companion ability, `feat/classFeat` | 1 | 1 |
| `pf1.template-abilities` | Template ability, `feat/misc` | 1 | 0 |
| `pf1.spells` | Spell | 15 | 15 |
| `pf1.mythic-paths` | Mythic path, `class/mythic` | 1 | 1 |
| **Total** | | **63** | **61** |

The two field-availability exceptions are Wings of Air, whose class-ability file lacks its exact key, and Bear Hug, whose template pack has no module translation file in the supplied ZIP. Both exceptions describe the specified file/key lookup. Alternate keys and external packs remain untested. The other 61 have strings attached to their own record roles. For example, Dampen Presence is a class feature that grants the feat by reference. Snap Shot is a surprise-round talent in Foundry and a ranged-threat feat in Ultimate Combat. Second Chance is an atonement ability in Foundry and a combat reroll feat in the Advanced Player’s Guide. Share Spells is a familiar feature in Foundry. A related ability can guide a source search while leaving the feat without a localized record. All 63 remain gaps, and each still requires feat-specific evidence.

## Book priorities

Counts below show the leading books by gaps without exact cross-pack leads. The script prints the full ranking across 193 books, including zero-gap books. Across all books there are 3,867 feat associations, 3,502 study associations, 66 cross-pack associations and 3,436 without cross-pack leads. Multi-book IDs appear in each book, so use 3,300, 63 and 3,237 for unique-ID totals.

| Book | All feat associations | Dedicated gaps | Exact title in another pack | No exact cross-pack title |
| --- | ---: | ---: | ---: | ---: |
| Ultimate Combat | 258 | 251 | 3 | 248 |
| Mythic Adventures | 180 | 180 | 0 | 180 |
| Advanced Race Guide | 184 | 181 | 4 | 177 |
| Advanced Player’s Guide | 166 | 139 | 5 | 134 |
| Ultimate Wilderness | 136 | 133 | 3 | 130 |
| Advanced Class Guide | 131 | 119 | 4 | 115 |
| Ultimate Intrigue | 113 | 112 | 0 | 112 |
| Ultimate Magic | 113 | 109 | 2 | 107 |
| Inner Sea Gods | 86 | 86 | 1 | 85 |
| Monster Codex | 79 | 79 | 0 | 79 |

Start with Ultimate Combat, Advanced Race Guide, Advanced Player’s Guide and Ultimate Magic. Their feat chapters give book-level search surfaces, and the APG, Combat and Magic spot checks establish workable comparisons. Run a separate Mythic Adventures pass by base-feat relation and printing because the mythic extension has its own mechanics and the sample has a numerical conflict. In parallel, verify chapter and printing availability for the other high-volume books before committing to full comparison. For books without a verified chapter, keep the gaps open and identify book-specific primary evidence before review. The counts prioritize research volume. They do not measure German coverage. [Ultimate Combat](https://prd.5footstep.de/Ausbauregeln-II-Kampf/Talente), [Advanced Race Guide](https://prd.5footstep.de/Ausbauregeln-III-V%C3%B6lker/Talente), [Advanced Player’s Guide](https://prd.5footstep.de/Expertenregeln/Talente), [Ultimate Magic](https://prd.5footstep.de/Ausbauregeln-Magie/Talente), [Mythic Adventures](https://prd.5footstep.de/Ausbauregeln-V-Legenden/Legend%C3%A4re-Talente).

## DPRD spot checks

The script fixes the six IDs so the same comparison can be repeated. This purposive sample revisits the four feat cases in the [earlier fallback study](german-prd-fallback.md) and adds two cross-pack controls from separate books. Compare the pinned English prerequisite, benefit, normal rule and links with the linked German sections. The sample is too small and deliberately selected to estimate coverage. Page numbers refer to the English source. The live German pages were checked on 2027-01-01. German printing numbers, immutable page revisions and typed link destinations were unverified.

| English feat | Observed evidence and disposition | German source |
| --- | --- | --- |
| Arcane Shield, APG p. 150 | Direct candidate. Arcane caster level 10, immediate action, level 1+ spell or slot, and one round of deflection AC equal to the level spent. The mythic extension is a separate review. | [Arkaner Schild](https://prd.5footstep.de/Expertenregeln/Talente#Arkaner-Schild) |
| Additional Traits, APG p. 150 | Direct APG candidate. Two eligible traits from distinct, previously unused categories. Other English book associations and the trait link remain unverified. | [Zusätzliche Wesenszüge](https://prd.5footstep.de/Expertenregeln/Talente#Zus%C3%A4tzliche-Wesensz%C3%BCge) |
| Accursed Hex, Ultimate Magic p. 143 | Direct candidate. The hex prerequisite, successful-save trigger, next-turn retry window and daily restriction agree in outline. Verify the precise German scope using the benefit and normal paragraphs together. | [Fluchhexerei](https://prd.5footstep.de/Ausbauregeln-Magie/Talente#Fluchhexerei) |
| Second Chance, APG p. 168 | Direct candidate. Int 13, Combat Expertise and BAB +6, with a reroll of the first miss on a full attack in exchange for remaining attacks. The Foundry record instead casts Atonement. The improved feat and stamina option remain separate. | [Zweite Chance](https://prd.5footstep.de/Expertenregeln/Talente#Zweite-Chance-Kampf) |
| Snap Shot, Ultimate Combat p. 119 | Candidate with a clause to reconcile. Prerequisites, 1.50 m/5 ft. threat area and ranged attacks of opportunity agree. The German entry also explicitly allows free-action reloading during the opportunity attack. The pinned English body and benefit omit that sentence. Verify printing or errata before accepting. The Foundry talent adjusts surprise-round initiative. | [Gelegenheitsschuss](https://prd.5footstep.de/Ausbauregeln-II-Kampf/Talente#Gelegenheitsschuss) |
| Power Attack, Mythic, Mythic Adventures p. 71 | Mechanical conflict. German first applies +3 to melee attack rolls, then refers to bonus damage. English applies +3 to melee damage. Both bodies contain the one-minute penalty waiver, which the English structured benefit omits. Resolve printing and English field completeness before any mapping. | [Legendärer Heftiger Angriff](https://prd.5footstep.de/Ausbauregeln-V-Legenden/Legend%C3%A4re-Talente#Legend%C3%A4rer-Heftiger-Angriff-Legende) |

## Reproduce locally

Use Python 3.11+ and the private inventory and archives provided for the research. Keep the generated ledger and full counts outside Git. The JSON ledger identifies records and sample IDs for local follow-up. It contains no German payloads. The archive hashes below identify the exact inputs used here.

```sh
inputs=/tmp/tmp.zAKcryicLB
scratch=$(mktemp -d)
python3 scripts/german-feat-gaps-nested.py \
  --inventory "$inputs/1384/inventory" --corpus "$inputs/data.tar.gz" \
  --base "$inputs/base.tgz" --german "$inputs/module.zip" \
  --output "$scratch/feat-study.json" > "$scratch/feat-counts.tsv"
```

| Snapshot | Archive SHA-256 |
| --- | --- |
| Cast Iron Data v1.2.2, `87ffd701b687fe3e5b1e4c65af32c6d818720fa4` | `f66a06997da78bdd5f214ccc110f264ae625cc2cd4964e124d606d07cb6332be` |
| Foundry PF1 v11.11 packs | `2d5a15e86feee9abede786b418cf2c36999753e688626cde57c36df3aa4eaded` |
| pf1e-de 11.5.2 | `9be0f3a3f3e2b8adaea180bcebcc47addf429f2fe457a397dbb49643a87222d3` |

The original inventory can be rebuilt with the [inventory command](foundry-german-inventory.md) using these three archives and no overrides. This audit checks exact keys in the supplied module, uses structural Foundry evidence for every cross-pack lead and compares the six sample rules individually. Similar titles, alternate localizations and cross-book reprints may yield further candidates. The study supplies no mapping overrides, translated rows or publication clearance. [Corpus snapshot](https://github.com/phynics/cast-iron-data/tree/87ffd701b687fe3e5b1e4c65af32c6d818720fa4), [Foundry base](https://gitlab.com/foundryvtt_pathfinder1e/foundryvtt-pathfinder1/-/tree/v11.11/packs), [German module](https://gitlab.com/arkanamirium/foundryvtt-pf1e-de/-/releases/11.5.2).
