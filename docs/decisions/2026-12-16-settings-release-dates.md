---
title: "App and library release dates in Settings"
date: 2026-12-16
status: partly-superseded
superseded_by: ["2026-12-26-settings-and-about"]
issues: [836, 840]
prs: []
area: install-offline
---

# App and library release dates in Settings, 2026-12-16

A reader can have yesterday's app and today's books. Give the app and the rules library
separate results, with the app first. The daily check still asks only for the library.
Keep its last attempt date next to that library, including when the attempt failed.

For the app, keep the [commit date convention](2026-11-07-settings-names-the-corpus-tag-and-the-app-release-date.md).
Ask each worker for its own stamp. The waiting worker can have a different version even
when the dates match.

For the library, use the UTC day the corpus maintainer made the annotated tag. Pages may
publish the same library many times. Neither a Pages build nor a reader's installation
establishes the release date of those rules. At pin time, check the tag object against the
pinned commit and append its tag name and UTC tagger date to
[the date table](../../sources/corpus-dates.tsv). The
[v0.1.76 tag](https://api.github.com/repos/phynics/cast-iron-data/git/tags/d955d2d8700a40374ab4ae56f685eb0d21baced3)
points to `1b1d8cf6fb2a862740b5a2465b9f134ec45c28cd` and records 16 Dec 2026.
Omit a tag when the evidence is missing.

The compiler includes the date as optional display metadata in the manifest. The file
hashes, version and schema stay the same. A reader with an older manifest sees
“Release date unavailable” and need not download the same library again.

Save the offer label with the last check so a shell reload can show it offline. Only a
fresh file list enables a new download. Resume rechecks the version and authorizes
only the interrupted version. Reading another page leaves an active download in the
reader. A new document can recover cached files, subject to browser storage retention.
