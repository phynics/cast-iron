---
title: "The chunked language pilot is a separate local artifact"
date: 2026-12-30
status: proposed
superseded_by: []
issues: [1223, 1385]
prs: []
area: content
---

# The chunked language pilot is a separate local artifact

The editable format and the monolithic compiled format 1 remain usable. The new layout uses
compiled format 2 so a reader can select the proper verifier. Its scope is always local. Ship
neither pending translations nor a mechanism that discovers the pilot in the English library.

Retain drafts in bounded, deterministic gzip chunks for audit and meaningful prototype size
measurements. Derive separate title and lookup files solely from reviewed overlays with matching
English digests. This gives the reader an independently verifiable bilingual title path while
keeping English IDs and index canonical. Use whole normalized title keys for the pilot. Search
ranking and fuzzy matching belong to reader integration.

See the [format and reader handoff](../language-pack-format.md#compiled-format-2-local-pilot)
and the [Foundry reproduction procedure](../research/foundry-german-conversion.md).
