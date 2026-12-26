---
title: "Retry interrupted library cleanup on the same device"
date: 2026-12-26
status: current
superseded_by: []
issues: [1142]
prs: []
area: install-offline
---

# Retry interrupted library cleanup on the same device, 2026-12-26

Closing the app just after a library update can leave the old copy on the device.
On launch, the app can remove it once it holds the install lock and has read which
libraries are active or paused. When the lock is unavailable, keeping the extra
copy is safer than deleting a download in another tab.

The `cache_cleanup` record marks a completed check for this app version and library
activation. It stays out of backups. Restoring a mark from another device could
skip cleanup here even though the two devices have different files.
