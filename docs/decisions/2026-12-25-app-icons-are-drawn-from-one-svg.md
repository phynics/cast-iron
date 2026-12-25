---
title: "The app icons are drawn from one SVG"
date: 2026-12-25
status: current
superseded_by: []
issues: [818, 1152]
prs: []
area: ui
---

# The app icons are drawn from one SVG, 2026-12-25

Refs [#1152](https://github.com/phynics/cast-iron/issues/1152). `web/icons/icon.svg` is the source of the app icon. It replaces the PNG artwork of [The masthead uses the copper skillet as the o in Iron](2026-12-17-copper-skillet-wordmark.md); the wordmark and the `?v=` hashes stay as that entry says.

- **The drawing is a close copy, not the artwork itself.** The owner compared the two and made the SVG the source. The fine texture of the artwork is gone.
- **Four PNGs stay.** The Home Screen of iOS takes a PNG, and Chromium asks for PNGs of 192 and 512 pixels in the manifest. `node tests/e2e/render-icons.mjs` draws them from the SVG and writes their hashes. Never edit a PNG by hand. Another version of Chromium can draw slightly different pixels, so run the script only when the drawing changes.
- **Browser tabs use the SVG,** and the PNG of 192 pixels where a browser does not know SVG icons.
- **The PNGs keep every color.** The owner looked at a palette of 256 colors. It would make the four files 80 KB, with visible stripes in the glow, or 126 KB with dithering, which shows a grain when enlarged. A simpler drawing for a palette came to 56 KB. The owner chose the rich drawing in full color: 208 KB, where the artwork took 393 KB.
- **Three shapes come from the one drawing.** The icons for browsers keep its round corners, now transparent instead of black. The icon for iOS has square corners, because iOS rounds them. The one for Android also has a smaller skillet, so that no mask cuts it. Its old background was stretched at the edges, and a round mask showed that.
