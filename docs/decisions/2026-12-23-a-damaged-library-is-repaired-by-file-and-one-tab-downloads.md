---
title: "A damaged library is repaired file by file, and one tab downloads at a time"
date: 2026-12-23
status: current
superseded_by: []
issues: [972]
prs: []
area: install-offline
---

# A damaged library is repaired file by file, and one tab downloads at a time, 2026-12-23

Refs [#972](https://github.com/phynics/cast-iron/issues/972). This replaces the bullet "A second tab is not guarded" of [Settings opens with one Version & updates section](2026-11-27-settings-opens-with-version-and-updates.md). The screens are described in `DESIGN.md` under Settings and Installer screen.

## Repair

- **A damaged library stays active.** `Verify library` reads every file and lists the damaged ones. The rest of the library still answers, so the reader keeps it, and the line says that some pages may not open. The app never calls such a library verified.
- **The reader asks first.** The check downloads nothing. The line gives the number of files and their size, and only `Repair library` starts a request.
- **The repair asks for the list of files first.** The site keeps the files of the newest library only. When the list names another version, the damaged files can be gone, so the repair stops and points to the update. An update replaces every file, which is the only repair left.
- **Each file verifies before it replaces the stored one**, and is read back and hashed again after that. The record of the active library does not change. A repair that stops halfway leaves the good files, and the next try skips them.

## One download at a time

- **A Web Lock (`cast-iron-install`) is held for the whole of an install or a repair.** The browser releases it when the tab closes or crashes, which a stored marker cannot do.
- **The other tab waits.** Before the first library it shows that another tab is downloading and goes on when the lock is free. A page that opens with a library during an update stays usable, and opens the new library when the other tab has activated it, because the files of the old one are deleted then. A page that was already open keeps the behaviour it had. Only the tab that holds the lock may delete a partial download.
- **A browser without Web Locks works as before.** Nothing is locked: two tabs can download the same files twice, and each file still verifies before it is stored. The notice then says that another tab may still be downloading.

## Failure texts

A failure has a plain sentence for the reader and a technical text for a bug report. The two never mix: the path, the checksum and the HTTP status are in the details.
