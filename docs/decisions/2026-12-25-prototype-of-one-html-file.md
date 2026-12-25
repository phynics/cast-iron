---
title: "Prototype of the whole app in one HTML file"
date: 2026-12-25
status: proposed
superseded_by: []
issues: [1052]
prs: []
area: install-offline
---

# Prototype of the whole app in one HTML file, 2026-12-25

Refs [#1052](https://github.com/phynics/cast-iron/issues/1052). This is a proposal. The owner decides.

**Answer.** It works: one HTML file of 60.9 MB opens from disk with the network off and shows the home page after about 1 second in Chromium and Firefox and 4 seconds in WebKit. The normal build grows by 55 bytes.

**Recommendation.** Build the single file for the golden release (#1053), with the library as gzip in base64, if the check in Safari on a Mac passes. If Safari does not open it, fall back to a desktop program that serves the same site on `localhost`. That fallback was not built or measured.

## What was built

- `cargo xtask single-file` builds the app with the Cargo feature `single-file` and packs it with the library of `generated/content`. It does not touch `dist/`.
- The page holds the script and the styles inline. The WASM and each stored library file are base64 text in a `<script type="application/octet-stream">` block, which a browser keeps and never runs.
- The app reads a block through an object that answers `match` and `keys` like the Cache of an installed library. The rest of the read path, with its gzip decoder and its checks, is the one that the site uses.
- There is no service worker, installer, update check or request. A file that was cut off says that it is not complete.
- Without the feature, `embedded.js` is not in the site, the script of the site is the same byte for byte, and the WASM holds no text of this form. A branch that waits needs `#[cfg]`: behind a constant `false` the compiler kept about 1 KB of it.

| | Before | After |
|---|---|---|
| WASM of the normal build | 4,653,515 bytes | 4,653,570 bytes (55 more) |
| WASM of the single file | | 4,612,285 bytes |

## Measured

One run for each browser and form, from disk, network off, new profile, 1280 by 800, headless, on a shared Linux machine with a load of 3 to 7. Playwright's Chromium 159, Firefox 159 and WebKit 27.2. **WebKit here is not Safari.** Memory is the proportional memory of all browser processes, less that of an empty tab. "First result" counts from opening the file, with a search for `fireball` sent as soon as the home page shows.

| Library as gzip in base64, 60.9 MB | Chromium | Firefox | WebKit |
|---|---|---|---|
| Opens, searches, shows entries, books and links | yes | yes | yes |
| "Loading" shows | 0.07 s | 0.1 s | 3.4 s |
| Home page | 1.1 s | 0.8 s | 4.0 s |
| First result | 1.7 s | 2.0 s | 4.8 s |
| Memory after a search (highest) | 185 MB (244) | 247 MB (269) | 306 MB (351) |
| Star and dark theme after a restart | kept | kept | kept |
| Star after the file is renamed | kept | **gone** | kept |

| Library not compressed, 236.4 MB | Chromium | Firefox | WebKit |
|---|---|---|---|
| Home page | 2.3 s | 1.2 s | 36 s (23 s in a second run) |
| First result | 3.0 s | 1.8 s | 37 s |
| Memory after a search (highest) | 513 MB (583) | 421 MB (489) | 720 MB (768) |

Two earlier Chromium runs of the gzip form used 263 MB after a search. With all three browsers running at once on the same machine, the home page took 1.8 s, 2.9 s and 9.9 s, so a slow computer will wait longer than the table says.

- **Compression stays.** Without it the file is four times as large and WebKit is unusable. If a future browser has no `DecompressionStream`, the decoder in the WASM takes over: 1.1 s to the home page and 2.0 s to the first result in Chromium.
- **One compressed stream for the whole library was not built.** `zstd` makes 31.1 MB of it instead of 40.7 MB, but all 172 MB must then be decoded before the first page.
- **WebKit paints nothing until it has read the whole file.** The size of the blocks makes no clear difference.

All tools open (Attack routine, Dice, Spellcasting, Fractional bonuses, Encounter, Quick reference). Their calculations were not tested in this form. "Verify library" checks all 276 files. A backup file saves in each browser, and restoring it in Firefox after a rename brought the star back.

## What a page from disk may do

The same in the three browsers unless noted.

| Works | Fails |
|---|---|
| IndexedDB, `localStorage`, `sessionStorage` | Cache API: `put` refuses a `file:` address |
| `pushState`, `replaceState`, Back | Service worker |
| WebAssembly, `DecompressionStream`, `crypto.subtle`, Web Locks | `fetch` of the page itself (Firefox allows it; the app does not use it) |
| Inline module scripts | |

A module cannot be imported either, because each file is an origin of its own, so the packer writes the glue and the bridge into one script.

## Content-Security-Policy

```
default-src 'none'; script-src 'wasm-unsafe-eval' <hash of the script>;
style-src <hash of the first-paint style> <hash of the stylesheet>;
img-src data:; base-uri 'none'; form-action 'none'
```

This is stricter than the site: no `'self'` and no `connect-src`. No browser reported a violation. The library reaches the page only through the typed nodes of the app, as on the site. The packer refuses a script or style that holds text which could end its element.

## Limits

- **Stars and settings belong to one browser on one computer.** Firefox ties them to the name and folder of the file. The app cannot see that a rename lost them. A backup file moves them.
- **Chromium gives all local files one storage.** Another HTML file on the same computer could read or change the stars, and two versions of this file share one database.
- **If the browser refuses its storage,** the app opens, reads and searches, and a notice says that nothing is kept. It cannot say so when the browser accepts data and deletes it on closing.
- **Before it ships:** Settings still shows the sections for installing the app and for persistent storage, "Share" on Manage books makes a link with the path of the file, and no check of `cargo xtask check` compiles the feature.
- **Not checked:** Safari, phones, Windows, a computer with little memory, and screen readers.
