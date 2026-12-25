---
title: "The masthead uses the copper skillet as the o in Iron"
date: 2026-12-17
status: partly-superseded
superseded_by: ["2026-12-25-app-icons-are-drawn-from-one-svg"]
issues: [818, 858]
prs: []
area: ui
---

# The masthead uses the copper skillet as the o in Iron, 2026-12-17

The skillet takes the place of one letter so it can share the masthead with
the navigation and update controls on a narrow screen. Its rim is thicker
than the app icon’s rim to keep it legible at 1.4rem. The handle rises into
the space above the lowercase letters. The remaining letters keep the
[Rozha One outlines](2026-11-21-svg-wordmark.md).

The installer and reader share one SVG mask. The static copper gradient ends
in the gaps beside the skillet. Adjust both stops if the letter spacing or
viewBox changes. The ink underneath keeps the whole name visible without
`color-mix` support.

The installed artwork uses PNGs. The document and manifest append the first
eight hexadecimal digits of each file’s SHA-256 as `?v=` so changed artwork
gets a new URL. The service worker already looks up shell files by path,
so the same files work offline. Keep the manifest URL and app ID stable.
An existing iOS Home Screen icon may retain its original appearance even
after the shell updates.
