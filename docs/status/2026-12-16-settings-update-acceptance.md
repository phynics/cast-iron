---
title: "Settings update and recovery checks"
date: 2026-12-16
kind: record
---

# Settings update and recovery checks, 2026-12-16

Local Linux evidence for [#840](https://github.com/phynics/cast-iron/issues/840)
and [#836](https://github.com/phynics/cast-iron/issues/836). No live changes or macOS Safari test.

## Library and app

Two builds of v0.1.76 produced identical SHA-256 lists for all 551 files.
Both read back 31,772 entries from 247 shards. The publication screen reported zero
issues. The release date added 27 bytes to the manifest and left the library version
`v631fb27ad45a5bc2` and schema 8 unchanged. The library measured 44,664,161 bytes
including its manifest, the largest decoded file 68,852,889 bytes and WASM 2,775,400
bytes. All three fit the existing limits.

In Chromium 156.0.8078.4 and Playwright WebKit 27.2, a normal tab installed a retained
schema 8 library, v0.1.75 (`vac422dbdcdb3723e`), under shell `76209763b62c3bc8`.
After starring Fireball, disabling Advanced Player’s Guide and turning off automatic
checks, I switched the local server to the new build. Reload applied the app update.
The old check record supplied a version and size. The old installed manifest had no
release date. Check now refreshed the offer, and a separate click started the download.

I opened Fireball, switched tabs and returned to Settings. Chromium showed 55 of
275 files, WebKit 180 of 275. Both headless engines still reported the document
visible during the tab switch. This does not test browser suspension. I reopened
Fireball and let the download finish there. After offline reload, both showed v0.1.76
released 16 Dec and preserved the star, book choice and automatic-check setting.
This upgrade used shell `aeeb2733f020ebb6` before a CSS adjustment to line wrapping.

In a separate temporary Chromium profile I installed the PWA, launched it with
standalone display mode, verified Settings reported an installed app, applied a shell
replacement and saw the remembered offer with its tag and date. Closing the app
during download and relaunching it showed 31 of 275 files paused. Resume completed
and the new library opened offline. This used Chromium's PWA protocol in headless
Linux. It gives no evidence about Add to Dock or Home Screen storage.

## Worker checks and interrupted downloads

The five existing cases in `shell-update.spec.ts` passed on Chromium and WebKit,
including an installing worker, a missed waiting worker, a pending check with retry,
a failed request, a failed installation and explicit reload. A library check failure
also left a successful app result visible.

The new case interrupted a real download with a second app update. WebKit passed.
Chromium twice still showed `firstnew…` instead of `othernew…` after 15 seconds,
including an isolated rerun. It passed without tracing and with worker event logging.
A separate mouse probe observed the installed worker receive `SKIP_WAITING`, then a
controller change, reload and a pause at 147 of 275 files. Those observations do
not explain the two timeouts. The final case checks the waiting worker and uses
Enter on the focused second Reload app button. It passed with normal project settings
on both engines, including the count of missing files fetched by Resume, activation
and an offline restart. No automatic reload or Safari-specific workaround was added.

## Settings captures

The [390 px comparison](../research/capture-evidence/840-settings-390.webp) and
[1280 px comparison](../research/capture-evidence/840-settings-1280.webp) show the
before and after pair in light, then the same pair in dark. From top to bottom the
rows show app only, library only, both, app check failed and offline. Each frame
keeps the full viewport width and the upper part of Settings.

I compared shell `f21d5cf5bebcf645` with `52cb8e33644fba5c` at 390 and 1280 px
in light and dark Chromium. Each set covered app only, library only, both, an HTTP
500 on the worker script with a successful library check, and offline. The server
served v0.1.75 initially, switched the library to v0.1.76 and changed the worker
version independently. All 40 frames fit horizontally. Tall captures show the
whole update section. The app action came first and only it was filled when both
were available.

Single local samples on reload, taken when the library version appeared, before
and after. Text counts are characters of rendered main text. Element counts are
descendants of main. The timing includes scheduling on a shared host.

| Engine | Width | Text | Elements | Milliseconds |
|---|---:|---:|---:|---:|
| Chromium | 390 | 831 → 1,052 | 109 → 112 | 960 → 748 |
| Chromium | 1280 | 831 → 1,061 | 109 → 112 | 1,005 → 629 |
| WebKit | 390 | 832 → 1,062 | 109 → 112 | 3,851 → 1,940 |
| WebKit | 1280 | 832 → 1,057 | 109 → 112 | 3,341 → 670 |

## Review follow-up

The comparisons above predate the review fixes. The integrated build with the
navigation changes used shell `6df3c7b5176daf83` and 2,777,178 bytes of WASM.

In a local Chromium probe the second Reload click reached the button and the
page posted `SKIP_WAITING`. The worker was still waiting 15 seconds later.
A separate isolated Enter run also timed out. These observations do not
establish why Chromium delayed activation or what happened on the reported Mac.

The worker now keeps the activation request alive with `waitUntil`. Settings
shows a pending state and offers a retry after ten seconds. A retry shares
the controller-change listener with the original request. The test deliberately
drops one activation message to exercise recovery. That simulation cannot
establish that the original intermittent delay is gone.

Resume now belongs to the reader even during the manifest recheck. The Rules
library heading holds focus when a changed offer replaces Resume. Offline,
successful results refer to the last check. The original offline comparison
shows the earlier wording.
