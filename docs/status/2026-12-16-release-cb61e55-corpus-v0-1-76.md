---
title: "Release `cb61e55` (corpus v0.1.76)"
date: 2026-12-16
kind: release
---

# Release `cb61e55` (corpus v0.1.76), 2026-12-16

The [release range](https://github.com/phynics/cast-iron/compare/da62b7d19ea170f4bf16e1594e79a3287d57dcdb...cb61e555e0741defd71e20a96a39163b41c6179f)
fixes [startup after Reload app](https://github.com/phynics/cast-iron/issues/851).
The build now names the startup module from its final bytes, including the rewritten
bridge import. Older builds could serve different imports under the same module URL.
The range also includes the [Settings redesign](2026-12-16-settings-update-acceptance.md),
navigation fixes for feat chains and class sections, and corpus validation changes.

## Local verification

Pairing the previous module with the newer shell reproduced a missing bridge in
Chromium and Linux WebKit. This reproduced the symptom without identifying which
cache supplied the stale module on macOS. Both engines upgraded from shell
`482eb03a417b2d3b` to the local build and opened a starred Fireball offline.
Both engines also passed that check with the downloaded Pages artifact
(`1cd85d756b147a1b`) served locally.
The published ID guard retained 42,145 IDs and added none.

## CI and deployment

[Full CI on main](https://github.com/phynics/cast-iron/actions/runs/49882850976) passed all 14 jobs,
including all four Chromium and all four WebKit shards.
The promotion helper fast-forwarded `release` from
[`da62b7d`](2026-12-16-release-da62b7d-corpus-v0-1-76.md) to `cb61e555e0741defd71e20a96a39163b41c6179f`.
[Pages](https://github.com/phynics/cast-iron/actions/runs/49886772972) passed the publication screen
and deployed that commit.

## Live verification

The live site served shell `1cd85d756b147a1b`. All 11 shell files loaded.
The startup module URL matched the digest of its final bytes, both HTML references
agreed, and the module imported the bridge that the page preloaded. The manifest
matched the local v0.1.76 build byte for byte. The search index matched its published
length and SHA-256.

A retained Chromium profile opened the previous release offline, went online and
used Check now and Reload to upgrade. Fireball remained starred and Advanced Class
Origins stayed enabled. Both that profile and a fresh Chromium installation opened
Fireball and found Domino Effect after an offline reload.

The reported macOS Safari session remains unverified.
