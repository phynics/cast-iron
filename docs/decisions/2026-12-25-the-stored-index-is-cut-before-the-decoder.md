---
title: "The stored index is cut into pieces before the decoder"
date: 2026-12-25
status: current
superseded_by: []
issues: [1091]
prs: [1119]
area: search
---

# The stored index is cut into pieces before the decoder, 2026-12-25

Refs [#1091](https://github.com/phynics/cast-iron/issues/1091). This adds to [The search index is read as a stream](2026-12-25-the-search-index-is-read-as-a-stream.md), whose numbers are for Chromium only.

- **Why.** WebKit gives a stored file as one piece, and its `DecompressionStream` decodes each piece in one go. So Safari still made the whole index of 30 MB in one block, and the pauses of the stream had no effect there.
- **What.** `cacheGunzipReader` in `crates/web/js/bridge.js` cuts the stored file into pieces of 64 KB first. The largest decoded piece in WebKit is then 0.4 MB.

Measured on the decoding alone, at the full speed of the computer: the longest block goes from about 230 ms to 55 ms in the WebKit of Playwright, and the whole decoding takes as long as before. In Chromium it does not get slower. No iPhone was used ([#1116](https://github.com/phynics/cast-iron/issues/1116)).
