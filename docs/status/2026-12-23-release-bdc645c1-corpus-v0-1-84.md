---
title: "Release `bdc645c1` (corpus v0.1.84, schema 10)"
date: 2026-12-23
kind: release
---

# Release `bdc645c1`, 2026-12-23

The [publication range](https://github.com/phynics/cast-iron/compare/40935d6dccd5fc8f5a76530e76d5c9fa3b24e467...bdc645c125be59dc6a63da822e33d459a1e925b6)
starts at the [previous release](2026-12-23-release-40935d6d-corpus-v0-1-81.md).
It moves the corpus from v0.1.81 to [v0.1.84](2026-12-23-pin-corpus-v0-1-84.md),
content version `v88e6c8851cc47630` to `v7aae88457c86a99d`, and raises
`SCHEMA_VERSION` from 9 to 10 ([deities and templates are kinds](../decisions/2026-12-23-deities-and-templates-are-kinds-schema-10.md)).
Search index format 3 is unchanged. The old app asks for the app update and
keeps its schema 9 library; the new shell reads the schema 9 library until the
library update activates schema 10.

## Changes for readers

- A new library (31,807 entries). Deities and creature templates are kinds of
  their own, with list pages, filters and previews.
- The attack routine saves its weapons, shows conditions and hands, and keeps
  its result in view. Spellcasting worksheets can be corrected and recover
  their state.
- Continue reading opens at the place in a long entry. Back returns to the
  previous offset and closes a dialog. Tables keep their names in view, and
  short views and large text keep rows and controls usable.
- The creature list has more filters, a CR range and an order by CR. The feat
  list filters in place, Find a book matches a series and named group, and
  search finds other forms of a name and leaves one filter menu open.
- A damaged library is repaired by file, and one tab downloads at a time.

## Local verification

The pinned corpus `v0.1.84` fetched and compiled to `v7aae88457c86a99d`: 31,807
entries in 445 publications and 445 books, 151,251 links resolved with zero
broken links. All 31,807 entries in 247 shards of schema 10 round-tripped byte
for byte through the reader. `cargo xtask build-site --public-url /cast-iron/`
passed the size budget (`40,764,170` of `42,480,000` stored library bytes;
`29,391,057` of `30,970,000` largest decoded bytes; `4,114,379` of `4,118,000`
WASM bytes). `scripts/check-publication.py` reported no issues for
`v7aae88457c86a99d`. `cargo xtask published-ids` found no new ids (42,190
already listed). `cargo xtask check` passed.

## Upgrade check before the push

The schema 9 to 10 upgrade check of [releasing.md](../releasing.md) passed in
Chromium and WebKit before the merge ([pin record](2026-12-23-pin-corpus-v0-1-84.md)).
The published artifacts were checked again in Chromium at 390 × 844: a local
origin served the Pages artifact of `40935d6d` and then the Pages artifact of
`bdc645c1` to one profile.

- The old shell (`10aa6ddd…`) installed the schema 9 library `v0.1.81`. With the
  old shell still active, **Check now** offered the app update and said the new
  library needed a different app version; the old library stayed active.
- **Reload app** installed shell `8ad68ce5…`, which opened the schema 9 library
  and kept the star on Fireball.
- The library update then activated schema 10 `v0.1.84`. The old content cache
  was removed. The Fireball star, the disabled Bonus Bestiary book and the
  continue point on the Rogue page survived; Continue reading reopened Rogue at
  the same offset (`scrollY` 1486). Diagnostics showed `content format 10`, and
  an offline reload opened Fireball again.
- No console errors, page errors, failed requests or third-party requests were
  recorded.

## CI and deployment

[Full CI on main](https://github.com/phynics/cast-iron/actions/runs/51312344853)
passed at `bdc645c125be59dc6a63da822e33d459a1e925b6`, including the four
Chromium shards and the four informational WebKit shards. The
[Pages workflow](https://github.com/phynics/cast-iron/actions/runs/51326096626)
built and deployed that commit from `release`; the deployment for the
`github-pages` environment reports `ref: release` and that SHA. The deployed
shell hash is `8ad68ce53566f062`, after `10aa6dddeb95914f`.

## Live verification

The live `sw.js`, the 11 shell files it lists and `content/manifest.json` are
byte-identical to the Pages artifact of the run above. All 276 live content
files match the manifest bytes and SHA-256. The live `search.bin.gz` response
has `Content-Type: application/gzip`, no `Content-Encoding`, and its length and
hash match the manifest row.

A fresh Chromium profile at 390 × 844 installed the live schema 10 library
`v0.1.84` (`v7aae88457c86a99d`). Search for `owlbear` found Owlbear, the
Sarenrae deity page and the Accursed template page opened, and Diagnostics
showed `content format 10`. After the service worker controlled the page, an
offline reload opened Fireball with its star and found Owlbear in search. The
only content cache was `cast-iron-content-v7aae88457c86a99d`. Neither the local
upgrade profile nor the live profile recorded console errors, failed requests
or third-party requests.

WebKit was not repeated on the published artifacts or the live site. A physical
iPhone and macOS Safari were not tested.
