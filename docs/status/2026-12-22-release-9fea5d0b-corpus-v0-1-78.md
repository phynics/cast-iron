---
title: "Release `9fea5d0b` (corpus v0.1.78)"
date: 2026-12-22
kind: release
---

# Release `9fea5d0b`, 2026-12-22

The [publication range](https://github.com/phynics/cast-iron/compare/7b5a5431837212d41f44335b2ab8aff7f4c3bc2d...9fea5d0b3c4dcc44c42d7bfea753b37e80fba115)
starts at the [previous release](2026-12-20-release-7b5a5431-tools.md). It moves
the corpus from v0.1.77 to [v0.1.78](2026-12-21-pin-corpus-v0-1-78.md), content
version `v6d02df06fb9c3a90` to `v411cd808c673e0e0`. It also changes the search
ranking golden, research and status documents, and one browser spec with its
fixture. It changes nothing under `crates/web`, `web/` or `crates/schema`.
Schema 9 and search index format 3 are unchanged.

## Local verification

The pinned library compiled, and all 31,773 entries round-tripped byte for byte
through the schema 9 reader. The published-ID guard gained one ID,
`ref/druiddomain/vermin-ismc`.

## CI and deployment

[Full CI on main](https://github.com/phynics/cast-iron/actions/runs/51011837902)
passed at `9fea5d0b3c4dcc44c42d7bfea753b37e80fba115`, and so did a later
[scheduled run](https://github.com/phynics/cast-iron/actions/runs/51031080441)
of the same commit. The
[Pages workflow](https://github.com/phynics/cast-iron/actions/runs/51065314342)
built and deployed that commit from `release`. The deployed shell hash is
`5554d999a574f935`, the same as in the previous release. Only the shell date in
`sw.js` changed, to 2026-12-22.

## Live verification

The live `content/manifest.json` is byte-identical to the one from the local
compile. The live `search.bin.gz` is served as `application/gzip` with no
`Content-Encoding`, and its length and SHA-256 match the manifest.

The checks below used Chromium at 390 × 844. A profile installed the previous
release before the push, starred Fireball and turned off Bonus Bestiary. After
deployment, **Check now** offered an app update and the v0.1.78 library update.
The library update activated `v411cd808c673e0e0` and removed the old content
cache. The star and the book selection survived (27 of 445 books active).
Offline, Fireball opened with its star, and the new Vermin (ISMC) domain opened.
The run did not use **Reload app**: the waiting service worker took over when the
browser restarted. After that, Settings showed `Released 22 Dec 2026` and no
app update.

A fresh profile installed the live library, reloaded offline, searched for
`arcane bloodline` and opened the Arcane bloodrager bloodline, which v0.1.78
converted. Its power headings and levels showed. Both profiles recorded no
console errors, failed requests or third-party requests.

WebKit, physical iOS devices and macOS Safari were not checked.

## Known defect

This release did not introduce it. A deployment that keeps the shell hash still
changes `sw.js`, because the shell date changes. The new worker then installs
into the cache that the active worker uses, under the same name. If one shell
file fails to download, the install handler in `web/sw.js` deletes that cache,
and the installed app no longer opens offline.

A local build reproduced this in Chromium: with one icon returning HTTP 500
during the update, no shell cache remained and an offline reload failed with
`ERR_FAILED`. The handler does not touch content caches. The same reproduction
without the failure applied the update through **Reload app** and kept the star
offline.
