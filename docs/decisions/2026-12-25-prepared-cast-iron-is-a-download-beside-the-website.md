---
title: "Prepared Cast Iron is a download beside the website"
date: 2026-12-25
status: current
superseded_by: []
issues: [1052, 1198]
prs: [1196]
area: releases
---

# Prepared Cast Iron is a download beside the website, 2026-12-25

Refs [#1198](https://github.com/phynics/cast-iron/issues/1198). The owner decided this after the
[prototype](2026-12-25-prototype-of-one-html-file.md), which holds the measurements and what a page from
disk can and cannot do.

- **What it is.** The app with its whole library in one HTML file. Each release from 1.5.0 has it as
  `prepared-cast-iron-<version>.zip` with a SHA-256 file. It is not the golden release: that question
  ([#1053](https://github.com/phynics/cast-iron/issues/1053)) stays open.
- **Its own name, wordmark and icon.** The name is "Prepared Cast Iron". The wordmark has a fried egg in
  the pan and the word above it, and the icon has the same egg. In the light theme the inside of the pan
  is dark iron, because the white of the egg would not show on the light masthead. The yolk is golden in
  both themes. `web/prepared/` holds all of it, outside `web/icons/`, so that the website does not carry it.
  The rules follow `styles.css` in the file, and a change of `.brand` or `.brand-mark` there reaches both.
- **It never updates and says so.** A browser cannot install a page from disk or give it a service worker.
  Settings leads to the releases page for a newer file and to the website for the app that installs and
  updates. The sections of Settings that need a server are not in the file.
- **A link from the file goes to the website.** The path of a file means nothing to another reader, and it
  can show the name of a person or a folder. So "Copy link" on Manage books starts with the public address.
- **It is published from the CI run that tested it.** The full run that a promotion needs builds the file
  from that commit, compares it with the site and opens it in the browsers. The release takes the file of
  that run. `release-archive.py prepared` then compares it with the Pages artifact, byte for byte: the
  manifest, each library file, the notes and the crate licenses. A second build on another computer would
  need a second test.
- **The size in Settings is counted, not written.** The website adds 3 MB for the app to the size of the
  installed library. Base64 in a zip takes nearly the room of the bytes that it encodes, so the number
  follows the library without a constant that each release has to change.
- **One zip, the same bytes each time.** Name, time and mode in the zip are fixed. It is compressed, unlike the
  archive of the site, because the file is base64: the zip is a third smaller. Another version of zlib can
  give other bytes, so compare a download with its SHA-256 file and not with a new build.

**Limits.** Safari on a Mac was tried by hand with the prototype. Phones, Windows and screen readers were
not tried. Stars stay in one browser, and Firefox ties them to the name and folder of the file; a
backup moves them to another file or to the installed app.
