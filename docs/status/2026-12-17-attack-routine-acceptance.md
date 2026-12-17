---
title: "Attack routine and Tools local acceptance"
date: 2026-12-17
kind: record
---

# Attack routine and Tools local acceptance, 2026-12-17

The release build at `/cast-iron/` produced shell `9e1b1b31b6469a77` from
`6630c779`, based on main `17b07e86` with Spellcasting and the new masthead.
The generated and served content manifests match for corpus v0.1.76. The
[worksheet decision](../decisions/2026-12-16-attack-routine.md) records the rule
sources and the original flurry and opportunity attack calculations.

## Local checks

- `cargo xtask check` passed formatting, Clippy on native and WASM, the workspace
  tests, the pinned-corpus coverage report, and the WASM debug build. The 13
  worksheet regressions include Shield Master waiving the applicable two-weapon
  penalty on a thrown shield independently of Rapid Shot's penalty.
- The mapped `tests/attack-routine.spec.ts` passed all three cases in each of
  `chromium` and `mobile-chromium` with the app installed and offline. It covers Tools and
  the Spellcasting round trip, Quick search, mixed weapon uses, returning from
  a rule page, the transactional editor, and the eligibility and preference
  behavior of Rapid Shot and Manyshot.
- The spec checks the shared desktop frame at 1152, 1280, and 1440 CSS pixels,
  hand-picker alignment at 390 pixels, and the editor controls at 320 × 430
  with 150% root text. It measures clearance below the focused STR dmg cap input
  and captures the editor in both themes.

An earlier Chromium run timed out at `getByLabel('Grip', { exact: true })`.
The combobox role gave the test a precise locator. An earlier mobile run
reported `apiRequestContext._wrapApiCall: Target page, context or browser has
been closed` before the editor scenario ran. Its isolated retry passed.

The first release comparison shared a Cargo output directory between main and
the worksheet. Playwright timed out waiting for the Tools link because that
build served main's WASM. The successful release build used an isolated output
directory and verified that its WASM differed from main before starting Playwright.

## Release size

The integrated release measures **3,439,047 optimized WASM bytes**, up 238,666
from the 3,200,381-byte build of main at `17b07e86`. The calculator, reactive
worksheet, and transactional editor add Rust and generated DOM bindings.
They add no dependencies. The previous 3,210,000-byte limit is 229,047 bytes
below the measured build. The proposed 3,450,000-byte limit leaves 10,953 bytes
of headroom and passes `cargo xtask size-budget`.

The installed library measures 40,450,252 bytes. Its largest decoded file
measures 29,494,150 bytes.

## Offline reload samples

Local Linux browser measurements from the installed app. Counts are for
`main`. Time is the median of three offline reloads from navigation start
to the visible page heading.

| Browser | Width (CSS px) | Page | Text characters | Element nodes | Median (ms) |
| --- | ---: | --- | ---: | ---: | ---: |
| Chromium | 1280 | Tools | 705 | 131 | 173 |
| Chromium | 1280 | Attack routine | 877 | 359 | 162 |
| Chromium | 390 | Tools | 705 | 131 | 167 |
| Chromium | 390 | Attack routine | 877 | 359 | 145 |
| WebKit | 1280 | Tools | 705 | 131 | 297 |
| WebKit | 1280 | Attack routine | 731 | 359 | 289 |
| WebKit | 390 | Tools | 705 | 131 | 282 |
| WebKit | 390 | Attack routine | 731 | 359 | 258 |
