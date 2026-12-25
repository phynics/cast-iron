# Archives of Nethys path coverage

Every canonical entry of the pinned corpus that has no verified Archives of Nethys path, with per-kind totals. This report is generated from the corpus alone and fetches no page.

## Pinned corpus

| | |
|---|---|
| Corpus | [`phynics/cast-iron-data`](https://github.com/phynics/cast-iron-data/tree/6e7cb3c784b15fdbf5291da63ae057a363bb0991) |
| Tag | `v1.0.0` |
| Commit | `6e7cb3c784b15fdbf5291da63ae057a363bb0991` |
| Tree hash | `294f0fcd8cf19955d3ebd4cf52cc7398aa834578bf695d1cd1664b8e56663e0e` |
| Entries | 32,247 |
| Publications | 445 |

## Totals by kind

`Matched` counts entries whose corpus file stores an `aon` path; `Missing` counts entries without one. `corpus-check` accepts only a relative `*Display.aspx` path on `aonprd.com`, so a stored path is the verified path the app renders.

| Kind | Matched | Missing | Total |
|---|---:|---:|---:|
| affliction | 0 | 467 | 467 |
| archetype | 1,246 | 54 | 1,300 |
| class | 49 | 0 | 49 |
| class_option | 30 | 2,838 | 2,868 |
| creature | 2,193 | 1,517 | 3,710 |
| deity | 0 | 463 | 463 |
| feat | 3,442 | 217 | 3,659 |
| haunt | 0 | 59 | 59 |
| item | 439 | 7,656 | 8,095 |
| prestige_class | 115 | 0 | 115 |
| race | 74 | 2 | 76 |
| racial_trait | 0 | 717 | 717 |
| rule | 0 | 5,345 | 5,345 |
| skill | 0 | 38 | 38 |
| spell | 2,999 | 31 | 3,030 |
| template | 0 | 170 | 170 |
| trait | 1,896 | 130 | 2,026 |
| trap | 0 | 60 | 60 |
| **Total** | **12,483** | **19,764** | **32,247** |

## Publications

| | Count |
|---|---:|
| With a source page | 426 |
| Without a source page | 19 |
| Total | 445 |

### Publications without a source page

| Id | Title |
|---|---|
| `artifacts-and-legends` | Artifacts and Legends |
| `curse-of-the-crimson-throne` | Curse of the Crimson Throne |
| `gods-and-magic` | Gods and Magic |
| `guide-to-pathfinder-society-organized-play-4-3` | Guide to Pathfinder Society Organized Play, Version 4.3 |
| `hodgepodge-from-the-grand-lodge` | Hodgepodge from the Grand Lodge! |
| `magic-of-thassilon` | More Magic of Thassilon |
| `paizo-blog-golarion-day-subdomains` | Golarion Day: Other Gods and New Subdomains |
| `paizo-blog-the-gauntlet-will-be-ours` | The Gauntlet Will Be Ours! |
| `paizo-blog-ultimate-cantrips` | Ultimate Cantrips |
| `pathfinder-125-tower-of-the-drowned-dead` | Pathfinder #125 Tower of the Drowned Dead |
| `pathfinder-139-the-dead-road` | Pathfinder #139: The Dead Road |
| `pathfinder-society-roleplaying-guild-guide-8-0` | Pathfinder Society Roleplaying Guild Guide, Version 8.0 |
| `pathfinder-society-s03-10-the-immortal-connundrum` | Pathfinder Society S03-10 The Immortal Connundrum |
| `plunder-and-peril` | Plunder and Peril |
| `quests-and-campaigns` | Quests and Campaigns |
| `rivers-into-darkness` | Rivers into Darkness |
| `skull-and-shackles-players-guide` | Skull and Shackles Player's Guide |
| `the-elephant-in-the-room-feat-taxes-in-pathfinder` | The Elephant in the Room: Feat Taxes in Pathfinder |
| `tome-of-horrors-complete-pf` | Tome of Horrors Complete (PF) |

## The per-entry list

[`aon-path-coverage.tsv`](aon-path-coverage.tsv) holds one row per missing entry, sorted by kind then id: `id`, `kind`, and `title`, with a header row. 19,764 data rows.

SHA-256 of the list: `34e3c3577cc3557ac237b2589847ff837044bf781fc2693e6621af1f7d406464`

## What a missing row means

A missing row is a canonical entry whose corpus file has no `aon` field. That is the whole fact the corpus records. The corpus stores only paths that a curation-time harvest verified against an AoN bulk listing; it stores no negative disposition. A missing row therefore does not say whether the harvest found no page (unmatched), found several pages (ambiguous), or never covered the kind. The report does not attach those causes to rows.

The harvest's own report is [cast-iron-data #67](https://github.com/phynics/cast-iron-data/pull/67). It separates matched, ambiguous and unmatched per kind, and it is the evidence for the cause at kind level. It ran on an earlier corpus revision, so its totals are not repeated here: every entry that the harvest left without a link and that is still in the corpus is in this list, and the per-kind counts above are the current corpus's. In that harvest, rules, afflictions, traps, skills and racial traits had no AoN bulk display-page listing, and item listings were category indexes, so those kinds stayed without a link rather than being guessed.

Paths are not guessed. No row here is a candidate, a near match or a base page; the app renders a link only when the corpus stores an `aon` path.

## Rerun

```sh
cargo xtask fetch-sources          # download and tree-hash-check the pinned corpus
cargo xtask aon-coverage           # rewrite this report and the list
cargo xtask aon-coverage --check   # fail when the committed files differ
```

The command reads `.cache/sources/cast-iron-data` only, sorts by kind then id, and writes no timestamp, so two runs on one corpus pin produce byte-identical files. Before writing, it checks that every entry appears once, that each kind's matched plus missing equals its total, that the list's ids are exactly the ids of the entries without a path, and that the list's row count and per-kind counts agree with the tables. Regenerate this report in the pull request that changes the corpus pin.
