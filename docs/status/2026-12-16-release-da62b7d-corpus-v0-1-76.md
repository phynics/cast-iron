---
title: "Release `da62b7d` (corpus v0.1.76)"
date: 2026-12-16
kind: release
---

# Release `da62b7d` (corpus v0.1.76), 2026-12-16

The [release range](https://github.com/phynics/cast-iron/compare/861a1be42e24cb8ed4b2ff9068b3a44a66306d2c...da62b7d19ea170f4bf16e1594e79a3287d57dcdb)
includes the [v0.1.76 pin](2026-12-16-pin-corpus-v0-1-76.md), which revises 268 entries
and keeps all 31,772 entry IDs and titles. [Command+F](https://github.com/phynics/cast-iron/pull/838)
opens Quick Search alongside Ctrl+F. [Settings](https://github.com/phynics/cast-iron/pull/839)
reports app checks separately and offers a retry after 30 seconds. The reader now accepts
[per-class granting headings](https://github.com/phynics/cast-iron/pull/841).
The pinned corpus does not yet supply the new mappings.

## Local verification

The pin checks covered deterministic compilation and an offline Chromium upgrade from
v0.1.75. Before promotion, a retained Chromium profile opened the previous live library
offline with Fireball starred and Advanced Class Origins enabled.

## CI

[Full CI on main](https://github.com/phynics/cast-iron/actions/runs/49811916813) passed
all 14 jobs, including content determinism and all four shards each of Chromium and WebKit.

## Deployment

The promotion helper fast-forwarded `release` from
[`861a1be42e24cb8ed4b2ff9068b3a44a66306d2c`](2026-12-16-release-861a1be-corpus-v0-1-75.md)
to `da62b7d19ea170f4bf16e1594e79a3287d57dcdb`.
[Pages](https://github.com/phynics/cast-iron/actions/runs/49816311684) built the
selected commit on `release`, passed the publication screen and deployed it. The
GitHub Pages environment reported success for that commit.

## Live verification

The [site](https://phynics.github.io/cast-iron/) served shell `482eb03a417b2d3b`
and library `v631fb27ad45a5bc2` (v0.1.76, schema 8, index format 2). The live
manifest matched the local compilation byte for byte, with 275 files totaling
44,596,183 bytes. The downloaded search index matched its published size and
SHA-256. The published ID guard retained 42,145 IDs and added none.

A fresh Chromium profile installed the library, opened Fireball and revealed Domino
Effect while Advanced Class Origins stayed inactive. Offline reload and search worked.
Settings reported “No app update found.” Meta+F focused Quick Search. The run recorded
no console errors, page errors, failed requests or third-party hosts.

A separate Chromium profile started on shell `13ca4df897d6fb5b` with v0.1.75.
After Check now and Reload, the new shell still read the old library. Download update
then activated v0.1.76. Fireball remained starred and Advanced Class Origins remained
enabled after the shell change and after an offline reload with the new library.
Only the new library cache remained.

These live checks used desktop Chromium on Linux. They do not establish how the
[reported Safari session](https://github.com/phynics/cast-iron/issues/836) behaves
on macOS. No physical device was tested.
