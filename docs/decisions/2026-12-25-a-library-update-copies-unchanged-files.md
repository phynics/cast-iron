---
title: "A library update copies unchanged files from the installed library"
date: 2026-12-25
status: current
superseded_by: []
issues: [1134]
prs: []
area: install-offline
---

# A library update copies unchanged files from the installed library, 2026-12-25

- **Before.** An update downloaded every file of the new library. Each version has its own cache, and the installer looked only in the cache of the new version. An update between releases 1.1.0 and 1.2.0 downloaded 278 files of 41 MB, although only 50 of them, 21 MB, had changed.
- **Now.** The installer matches the files of the new manifest with those of the active library by SHA-256 and size. It copies each match into the new cache, after it has checked the bytes, and downloads the rest. An installed file that is gone, unreadable or damaged is downloaded, and so is everything when the stored manifest cannot be read. A failed write stops the install, as for a downloaded file.
- **The old library is only read.** Both libraries exist until activation, so the space check still counts every file that the new cache does not hold, copied or downloaded. The last check of every file before activation is unchanged.
- **The sizes are the download's.** Settings offers the bytes of the files with no match, and the progress counts the files to download. A damaged installed file adds to both when the install finds it. The line of a paused update counts the files that are on the device, of the whole library.
- **Only the active library is a source.** A partly downloaded version that is no longer offered is deleted, as before.
