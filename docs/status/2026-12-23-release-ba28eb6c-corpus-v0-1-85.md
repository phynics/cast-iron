---
title: "Release `ba28eb6c` (corpus v0.1.85, schema 10)"
date: 2026-12-23
kind: release
---

# Release `ba28eb6c`, 2026-12-23

The [publication range](https://github.com/phynics/cast-iron/compare/bdc645c125be59dc6a63da822e33d459a1e925b6...ba28eb6cb3382d38f418b5fc9c739d954623367b)
starts at the [previous release](2026-12-23-release-bdc645c1-corpus-v0-1-84.md).
It moves the corpus from v0.1.84 to [v0.1.85](2026-12-23-pin-corpus-v0-1-85.md),
content version `v7aae88457c86a99d` to `v0d9fcdfdcbb7c184`. `SCHEMA_VERSION` 10 and
search index format 3 are unchanged.

## Changes for readers

- The spell slot calculator counts only the slots that a class has at its level
  (#998). The spellcasting buttons keep the keyboard focus while a save runs, and
  the focus after a second fast press goes to the right place.
- Creatures show their CR in search results, race pages show the text of the racial
  traits, prestige classes print their requirements once, and a very long page lists
  only its main sections.
- The same parts look the same on every page, and long names wrap in lists.
- The Legal page says in plain words why content is left out.
- 23 archetypes name the class feature and levels of their trades, 39 store the
  proficiencies that they change, and seven creatures have corrected skill lines.

The range also holds the app side of the format change before v1. It changes nothing
until a library uses it.

## Local verification

The checks of the pinned library are in the
[pin record](2026-12-23-pin-corpus-v0-1-85.md). `cargo xtask check` and the site
build passed at this commit, inside the size budget (4,168,275 of 4,172,000 WASM
bytes). `cargo xtask published-ids` found no new ids. The comparison with the
outside datasets ran once. No spell, feat, item or affliction changed since the
previous release.

## CI and deployment

The first full CI run on `main`
([run 51368653708](https://github.com/phynics/cast-iron/actions/runs/51368653708),
`be132466`) failed. One test forbade the name of a real main section of Effect Words.
In WebKit, a fast second press in the spellcasting worksheet left the focus on the
wrong element. [#1001](https://github.com/phynics/cast-iron/pull/1001) fixed both.

[Full CI on main](https://github.com/phynics/cast-iron/actions/runs/51405513963)
passed at `ba28eb6cb3382d38f418b5fc9c739d954623367b`, including the four Chromium
shards and the four informational WebKit shards. The
[Pages workflow](https://github.com/phynics/cast-iron/actions/runs/51409886471)
built and deployed that commit from `release`; the deployment for the
`github-pages` environment reports `ref: release` and that SHA. The deployed
shell hash is `a97c0c7aa2ad511c`, after `8ad68ce53566f062`.

## Live verification

All 13 live shell files are byte-identical to the Pages artifact of the run above. All
276 live content files match the manifest bytes and SHA-256. The live `search.bin.gz`
response has `Content-Type: application/gzip` and no `Content-Encoding`.

Chromium and WebKit ran at 390 × 844, each with two profiles:

- A profile that held the previous release got the app update first and kept its old
  library. The library update then activated `v0d9fcdfdcbb7c184` and removed the old
  cache. Two stars, the Continue reading point and a spellcasting worksheet were kept.
- A fresh profile installed the live library. Search, a creature with its printed
  skills and a class page opened. In Chromium an offline reload worked in both profiles.

No profile recorded a page error, a failed request or a third-party request, apart from
the stylesheet message that the test tool causes in WebKit when it takes a screenshot.
One check of the fresh WebKit profile, the printed skills of Goblin, failed while four
browsers ran at once and passed when it ran alone. A physical iPhone and macOS Safari
were not tested.
