---
title: "Library release v1.2.10"
date: 2027-01-01
kind: release
---

# Library release v1.2.10, 2027-01-01

[Rules library v1.2.10](https://github.com/phynics/cast-iron/releases/tag/library-v1.2.10) publishes
`25ac4e20433de2fa3c9f3234bd2da544b0d34510`. It is the first
[library release](../releasing.md#publish-a-new-library-only): the app stays 1.8.8, and readers get a library
update only. The library is `v79a287bc5d3577e5` from data v1.2.10
([changes since v1.2.9](https://github.com/phynics/cast-iron-data/compare/v1.2.9...v1.2.10)), corpus format 4,
library schema 11 and search index format 3. It has the same 32,349 entries.

## Before the promotion

[PR #1448](https://github.com/phynics/cast-iron/pull/1448) added the procedure, and
[PR #1450](https://github.com/phynics/cast-iron/pull/1450) the library and its local checks:

- All 15 files outside `content/` were those of the 1.8.8 archive, byte for byte.
- In Chromium and WebKit, an installed 1.8.8 offered the library and no app update. After the update, **Verify
  library** passed, and changed entries, search and a star worked offline.
- `entries-round-trip` and `stat-blocks` of the 1.8.8 source passed on the new library.

## Continuous integration

The [full main run](https://github.com/phynics/cast-iron/actions/runs/53096591280) passed every required job.
One informational WebKit shard failed: in `journeys.spec.ts`, "Books navigation opens a rule and keeps previous
and next reading usable", an entry opened from a book did not show within 15 seconds. The cause is not known. The
same test passed three times of three on a local run with the published app files and the new library. Of the
other tests of that shard, 244 passed and 3 were skipped.

## Pages and live checks

[Pages](https://github.com/phynics/cast-iron/actions/runs/53099257203) took the app from the 1.8.8 release and
skipped the app build. All 306 live files matched the Pages artifact, and the 15 app files matched the 1.8.8
archive. Pages served the search index as `application/gzip`, 15,558,975 bytes, without `Content-Encoding`.

Chromium and WebKit on Linux checked the [live site](https://phynics.github.io/cast-iron/) at 390 × 844:

- **Profiles that had 1.8.8 with v1.2.9:** Settings offered the library and no app update. After the download it
  showed 1.8.8, v1.2.10 and the new notes. **Verify library**, changed entries, search, an entry link and Back
  worked offline, and the star was kept.
- **New profiles:** installation, **Verify library** and the same offline checks worked.

There were no third-party requests. Two WebKit results needed a second look:

- The first update run read Settings before the app version had appeared. The run on a fresh copy of the same
  profile passed.
- The first two runs in a new profile ended with a page error after every offline check had passed. The second
  run showed it in full: `Cache API operation failed: Context is stopped`. The output of the first was cut off.
  WebKit is known to report this while a page is left
  ([decision](../decisions/2026-11-17-webkit-context-stopped-at-teardown.md)), but these runs did not record the
  time of the error. It did not appear in two more runs in new profiles, nor in 12 local reloads with the old
  library and 12 with the new one.

## Downloads

The site archive came from the Pages artifact, and Prepared from full CI, whose app source is that of 1.8.8. Both
downloads matched their checksum files. Chromium, Firefox and WebKit opened the downloaded file from disk
offline, found Fireball, and showed a changed entry and v1.2.10, without a network request or a page error.

| File | SHA-256 |
|---|---|
| `cast-iron-site-v1.8.8-library-v1.2.10.tar` | `d34dd2ea6247a619439f8ce84f567e297bfbeed04ea0145159702db92884051a` |
| `prepared-cast-iron-1.8.8-library-v1.2.10.zip` | `083cf41fc5630418b74304b9470af398a79eb9ed7f34171ee82fd28c42f78223` |

The guard of published entry IDs needed no new ones, and none stopped resolving.

## Remaining checks

Safari on macOS, physical phones and human listening with a screen reader were not checked for this release
([#1349](https://github.com/phynics/cast-iron/issues/1349)). The files of 1.8.8 that were the candidate for the
permanent archive ([#1350](https://github.com/phynics/cast-iron/issues/1350)) hold the older library.
The [feature freeze](../decisions/2026-12-29-feature-freeze.md) continues.
