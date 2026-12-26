---
title: "The WASM file has no preload, and the worker keeps the original answer"
date: 2026-12-26
status: current
superseded_by: []
issues: [1135]
prs: []
area: install-offline
---

# The WASM file has no preload, and the worker keeps the original answer, 2026-12-26

Chrome can keep the compiled code of a WASM file beside the stored answer and use it at the next start.
Cast Iron did not get it, for two reasons:

- **The page preloaded the file.** Chrome hands the code over once, to whoever listens when the answer
  arrives. That was the preload, not the app. `cargo xtask build-site` takes this one preload out of
  `index.html`. The scripts keep theirs.
- **The service worker stored a new `Response` around the checked bytes.** Chrome stores no compiled code
  beside such an answer. The worker now stores a clone of the answer that it checked. An answer that was
  redirected is still built again, because a page cannot be opened with a redirected answer.

With the preload, some starts still get the code and others do not, so both changes are needed. Measured with Chromium 159 on a desktop at a quarter of
the processor speed, eight cold starts of an installed app, medians. Both builds store the original answer:

| | With the preload | Without |
|---|---:|---:|
| Home is drawn | 1,356 ms | 1,121 ms |
| Search is ready | 3,714 ms | 3,287 ms |

The first start after an installation has no compiled code yet.

The cost is on the first visit, because the download starts after the script has arrived. The install screen
came after 10.7 s instead of 10.6 s at 1.6 Mbit/s with 150 ms of latency, and after 13.0 s instead of 12.4 s at
1.44 Mbit/s with 562 ms. That happens once, before a download of 39 MB. Safari, Firefox and a real phone were
not measured.
