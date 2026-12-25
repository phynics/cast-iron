---
title: "One build runs in any folder"
date: 2026-12-25
status: current
superseded_by: []
issues: [1047]
prs: []
area: install-offline
---

# One build runs in any folder, 2026-12-25

A build held `<base href="/cast-iron/">` and absolute addresses, so a mirror or an archive needed that
path. `cargo xtask build-site` now has no `--public-url`: it always builds with relative addresses.

- **`<base href="./">`, written by Trunk.** The document, the script, the WASM, the style, the icons, the
  web app manifest, the service worker and the library files all resolve against the folder of
  `index.html`. No script computes the base, so the Content-Security-Policy does not change.
- **The host sends the folder without its `/` on to the folder.** A relative address of a page at
  `/tools/pf` would point into `/tools/`. GitHub Pages, `python3 -m http.server` and other common
  servers redirect. Rejected: an inline script that adds the slash. It needs a second script hash, and on
  a host that removes the slash it would loop.
- **The service worker redirects an address below its folder.** It answered every navigation with
  `index.html`, which now works only in the folder itself. `/#/...` routes are not affected.
- **The web app manifest is unchanged.** Its `id`, `./`, resolves against the origin of the start URL, not
  against the manifest, so it is the root of the host wherever the files are. A change would turn an
  installed app into a second one.
- **`trunk serve` keeps its own base, `/`.** Only `build-site` passes `./`.

## Limitation: one copy on each origin

A browser stores by origin, not by folder. Two copies on one origin share the IndexedDB database
`cast-iron` (active library, stars, active books, worksheets), the `localStorage` values and the cache
names `cast-iron-shell-*` and `cast-iron-content-*`. Then:

- the update of one copy's app deletes every other shell cache, so the other copy no longer opens offline;
- a library update in one copy deletes the other content cache, and the other copy, which reads the same
  database, asks to download again;
- a newer `DB_VERSION` in one copy stops an older copy from opening the database;
- the browser treats both as one installable app, because the manifest `id` is the same.

This was already so for two builds made for two paths. No storage scheme was added here: any one changes
the names on the public site or needs a migration, which is the owner's choice. The documents say to
give each copy its own host name or port.
