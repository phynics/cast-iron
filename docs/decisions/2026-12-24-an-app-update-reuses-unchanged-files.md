---
title: "An app update reuses unchanged files and checks every hash"
date: 2026-12-24
status: current
superseded_by: []
issues: [1026]
prs: []
area: install-offline
---

# An app update reuses unchanged files and checks every hash, 2026-12-24

Refs [#1026](https://github.com/phynics/cast-iron/issues/1026).

- **Before.** The service worker downloaded every file of the app shell again for each update, past the HTTP cache, and checked only the HTTP status. The icons, over 390 KB, had not changed in eight releases. A deployment that changed only the library downloaded the whole shell again, because the date in `sw.js` changes. On a first visit the browser downloaded the WASM twice, once for the page and once for the worker.
- **Now.** `cargo xtask build-site` writes the SHA-256 of each shell file into `sw.js`. An installing worker takes a file from a shell cache that is already there, else from the browser's HTTP cache or the server, else from the server past the HTTP cache. It accepts bytes only when the hash matches.
- **A wrong file stops the update.** While a deployment spreads, a server can still answer with the old `index.html` beside the new `sw.js`. The worker used to store that mix; now the install fails, the current app stays, and the next check tries again. A damaged file in the old cache is downloaded.
- **One exception, the page.** Some security software adds a script to every page on its way to the reader. The content security policy blocks the script and the app works, so a strict check would shut these readers out of every install for no gain. `index.html` with other bytes is accepted when it names each script, WASM and style file of this version. The page of another version names others, because their names hold their hashes.
- **Every other file must arrive as built.** A host or proxy that rewrites scripts, styles or icons stops the install. GitHub Pages does not.
- **The old rules stay.** Every file is complete before the first write, a failed install removes only a cache that it made, and an update waits for the reader.
