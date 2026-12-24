---
title: "Release notes travel with the files they describe"
date: 2026-12-23
status: current
superseded_by: []
issues: [1008, 1011]
prs: []
area: install-offline
---

# Release notes travel with the files they describe, 2026-12-23

Settings names the version of the app and shows what changed in the installed version and in a waiting update. Refs [#1008](https://github.com/phynics/cast-iron/issues/1008) and [#1011](https://github.com/phynics/cast-iron/issues/1011). This replaces the app label with the hash in parentheses of [the corpus tag decision](2026-11-07-settings-names-the-corpus-tag-and-the-app-release-date.md).

- **One number, one source.** The app version is the workspace `version` in `Cargo.toml`. `cargo xtask build-site` stamps it into `sw.js` beside the shell hash and the commit date, and each worker reports its own, so the installed and the waiting version cannot be mixed up. The reply field `version` stays the shell hash, because v1.0.0 and older apps read it; the number is the new field `release`.
- **One file of notes.** `sources/changelog.toml` holds one block per release. `cargo xtask check` reads it with the reader that the build uses (`crates/corpus/src/changelog.rs`), and fails when its first version is not the workspace version, when its first corpus tag is not the pinned one, when the versions do not fall, or when an older block has no date. Library notes are present exactly when the corpus tag changed, because readers find them by that tag. A compiler change that alters the library under the same tag is described in the app notes.
- **No extra request.** App notes are `changelog.json` in the app shell. The shell hash covers it, and a worker stores it with the other shell files before it waits, so the page reads the waiting notes from that worker's cache. Library notes are the optional field `releases` of `content/manifest.json`, the one file that the daily check may fetch. A new file under `content/` would have needed a second request or a larger exception to the offline rule.
- **Not a format change.** An older app ignores the field, an older manifest reads as no notes, and the content version covers only the library files. `SCHEMA_VERSION` stays. The manifest keeps the ten newest library releases, because the daily check downloads it. A reader who skipped more of them sees `What changes in the last 10 library releases`: the app says `the last` when the list stops before the installed version. The app notes have no limit.
- **Notes survive a reload.** The record of the last check keeps the notes of the update that it found. The list is cut to the releases after the installed one when it is shown, not when it is stored.
- **A library installed before this release has no notes.** Its stored manifest has none, and the app does not fetch or invent them. Settings then shows no disclosure for the library until the next library update.
- **Two builds can share a number.** A number is used up when its `v<version>` tag exists, and the tag comes after the live checks, so a build that fails them can be replaced under the same number. Settings then shows the date and the hash of the waiting build, because the number cannot tell the two apart.
- **The hash stays findable.** It moves from the version line to the muted line `Build …`. Diagnostics and the problem report link carry the version and the hash together.
