---
title: "Release `d5dd6f8e`, v1.0.0 (corpus v0.1.86, schema 11)"
date: 2026-12-23
kind: release
---

# Release `d5dd6f8e`, v1.0.0, 2026-12-23

This release is Cast Iron 1.0. The tag
[`v1.0.0`](https://github.com/phynics/cast-iron/releases/tag/v1.0.0) names the published
commit. The [publication range](https://github.com/phynics/cast-iron/compare/ba28eb6cb3382d38f418b5fc9c739d954623367b...d5dd6f8ef8a079eb8a8dd6ff374c740d90a4ed9c)
starts at the [previous release](2026-12-23-release-ba28eb6c-corpus-v0-1-85.md).
It moves the corpus from v0.1.85 to [v0.1.86](2026-12-23-pin-corpus-v0-1-86-schema-11.md),
content version `v0d9fcdfdcbb7c184` to `v3b4719f8410d25cd`, and `SCHEMA_VERSION` from
10 to 11. Search index format 3 is unchanged.

## Changes for readers

- Class options that open at a higher level, such as grand hexes, are in groups of their
  own, each with the level that opens it.
- 311 archetypes show the class features that they replace or change, and their changes
  to class skills, skill ranks, alignment, saving throws and base attack bonus.
- 13 topic pages that collect rules from several books no longer name one book as their
  source. The Books page lists them in a group at its end, Rules by topic.

## Local verification

The checks of the pinned library and the schema 10 to 11 upgrade check are in the
[pin record](2026-12-23-pin-corpus-v0-1-86-schema-11.md). The comparison with the
outside datasets was not repeated: it ran for v0.1.85, and v0.1.86 changes only
archetypes, option groups, book contents and topic pages, which it does not compare.

## CI and deployment

[Full CI on main](https://github.com/phynics/cast-iron/actions/runs/51417405669)
passed on the first attempt at `d5dd6f8ef8a079eb8a8dd6ff374c740d90a4ed9c`, including the
four Chromium shards and the four informational WebKit shards. The
[Pages workflow](https://github.com/phynics/cast-iron/actions/runs/51421719023)
built and deployed that commit from `release`; the deployment for the
`github-pages` environment reports `ref: release` and that SHA. The deployed
shell hash is `27075d35b99e218c`, after `a97c0c7aa2ad511c`.

## Live verification

All 13 live shell files are byte-identical to the Pages artifact of the run above. All
276 live content files match the manifest bytes and SHA-256. The live `search.bin.gz`
response has `Content-Type: application/gzip` and no `Content-Encoding`.

Chromium and WebKit ran at 390 × 844, each with two profiles:

- A profile that held the previous release got the app update first and kept its old
  library. The library update then activated `v3b4719f8410d25cd` and removed the old
  cache. Two stars, the Continue reading point and a spellcasting worksheet were kept.
- A fresh profile installed the live library. Search, a creature with its printed
  skills and a class page opened. In Chromium an offline reload worked in both profiles.

The Rules by topic list, a topic page, the witch's grand hexes and the class skills note
of the archetype check were opened on the live site in Chromium.

No profile recorded a page error, a failed request or a third-party request, apart from
the stylesheet message that the test tool causes in WebKit when it takes a screenshot.
A physical iPhone and macOS Safari were not tested.
