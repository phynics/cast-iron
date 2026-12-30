---
title: "Optional language packs overlay an exact English library"
date: 2026-12-30
status: proposed
superseded_by: []
issues: [1223, 1381]
prs: []
area: content
---

# Optional language packs overlay an exact English library

Match sources outside the pack format. An editable record carries the resolved permanent English
ID and enough provenance to repeat the review. Source-specific names and keys belong in locators or
converter inputs. The runtime contract is the same for independent translations and imported
snapshots.

Use a separate manifest keyed to the exact English manifest bytes and a whole-entry digest for
editorial review. The former protects activation against the wrong installed release, even if the
content version matches. The latter lets converters carry forward reviewed records and identify
which need another review. A single sorted payload is sufficient for the local pilot. Changing the
delivery layout will require a new pack format version.

Use bounded display overlays for entry titles, prose, simple linked tables and presentational
spell and feat fields. Map sections onto existing English heading keys, preserving link targets
and bookmark identity. Fall back at the missing field or section boundary when a reviewed record
is incomplete. Draft or stale translations fall back for the whole entry.

See the [language pack format](../language-pack-format.md) for the contracts converters and readers
must follow. This decision supports local work with original committed fixtures. Source decisions
and rights clearance govern any later publication.
