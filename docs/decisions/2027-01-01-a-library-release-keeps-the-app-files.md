---
title: "A library release publishes the released app files with a new library"
date: 2027-01-01
status: current
superseded_by: []
issues: [1446]
prs: []
area: releases
---

# A library release publishes the released app files with a new library, 2027-01-01

Every release had a new app version, so a correction of the rules also offered each reader an app update.
A library release now publishes a new library under the live app version
([procedure](../releasing.md#publish-a-new-library-only)).

- **The app files are copied, not built.** Pages takes every file outside `content/` from
  `cast-iron-site-vX.Y.Z.tar` of the app release. A browser installs a new service worker when the bytes of
  `sw.js` differ, and `sw.js` holds a hash of the app files and the date of their commit. Rejected: building
  the tag again. The result then depends on the toolchain and on downloads being the same as before.
- **The changelog block has no version.** The app notes leave it out, so `changelog.json` does not change.
  The library notes include it under its corpus tag, as the app already reads them.
- **The formats must not move.** `SCHEMA_VERSION`, `INDEX_FORMAT_VERSION` and `DB_VERSION` equal those of the
  app release, because its app reads the new library.
- **Its own tag, `library-vX.Y.Z`.** A `v` tag names an app version.
- **The corpus tag must rise.** It is the only name of the release. To replace a wrong library, tag the
  corrected one higher. Only a release whose build or deployment failed can go out again under the same tag,
  with `--replace-failed-release`.

## Limitations

- The compiler of the promoted commit makes the library. A change that an older reader cannot read must raise
  a format. The procedure updates the released app to the new library and runs the tag's
  `entries-round-trip` and `stat-blocks`; no gate does.
- CI builds and tests the app of the promoted commit, not that of the tag. Its single HTML file can differ
  from the released app for the same reason, and the procedure says when to build it at the tag instead.
- After a library release, the source on `release` can be newer than the live app. The tag `vX.Y.Z` is the
  source of the live app.
- The tag ruleset covers `v*` only.
