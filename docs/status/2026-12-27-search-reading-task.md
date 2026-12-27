---
title: "Find Fireball, star it and return to Search"
date: 2026-12-27
kind: record
---

# Find Fireball, star it and return to Search

First pass for [#1277](https://github.com/phynics/cast-iron/issues/1277) and investigation of
[#1272](https://github.com/phynics/cast-iron/issues/1272). The local build came from
[ed66702a](https://github.com/phynics/cast-iron/commit/ed66702a8ed0f09001cfc7fe66201cdf60c44a21)
with app 1.6.0 (shell `328388e56cfda0b2`) and library v1.0.0 (`v9db08269c0e7b37f`).
These results cover the local build only.

## Automated observations

Playwright 1.65.2 drove headless browsers on Linux. Each pass installed the library in a fresh
profile, waited for service worker control, switched the browser context offline and reloaded.
The header button and keyboard
shortcut both lead to the [same Search page](../decisions/2026-12-26-search-is-one-place.md).
There is no separate Quick search dialog in this build.

### Find, save and return

The task completed in all six Chromium 159.0.8154.6 passes. Fireball was the twelfth spell.
The table gives the top of its row in CSS pixels, measured before opening it and after browser Back.

| Input | Viewport | Root text | Theme | Row before → after |
| --- | --- | --- | --- | --- |
| Keyboard | 1280 × 900 | 100% | Light and dark | 659 → 659 |
| Keyboard | 390 × 844 | 100% | Light | 439 → 439 |
| Keyboard | 390 × 844 | 200% | Light | 557 → 557 |
| Emulated touch | 390 × 844 | 200% | Light and dark | 456 → 456 |

- **Keyboard.** On the narrow page, Tab to Search, press Enter and type `fire`. Tab to Kind,
  open it, Tab to All, reverse with Shift+Tab and press Escape. The sheet closed and focus
  returned to Kind. Reopen it and use Tab and Enter to select Spells. At desktop width, use
  `/` from Home and Tab to Spells in the column. Tab to Fireball, press Enter, then Tab past
  the Spells link to Star Fireball and press Enter. Browser Back restored the filtered URL,
  focus on Fireball and the row position. Use `/` to return to the field, then Escape and Tab
  to Fireball under Starred on Home. The same title also appeared under Continue.
  Playwright invoked browser history for Back. No pointer was used for this pass.
- **Focus.** The Search, Kind, Spells, Fireball and star controls showed a 3 px outline when
  reached by keyboard. The fixed bars left the focused Fireball row clear. The Kinds heading
  took focus without an outline. At both narrow text sizes, Shift+Tab from the first option
  left no control visibly focused in the page (`document.activeElement` was `body`). Escape
  still worked. Browser chrome was outside this check.
- **Browser semantics.** Search exposed “2,612 results” in its status region, then “188 results
  in Spells”. The narrow Kind button showed “Spells 188”. Opening Fireball moved focus to
  `main` with Fireball as the level-one heading.
  The Star Fireball button kept focus and changed `aria-pressed` from false to true.
- **Touch and enlarged text.** Tap Search, type `fire`, tap Kind and Spells, scroll to Fireball,
  tap it and its star, go Back and tap Home. At 200% root font size in both themes the task
  labels fit without horizontal page scrolling. Spells, Fireball and the saved link were each
  88 px tall and the star measured 88 × 88 px. The wrapped filters left only part of the first
  result above the bottom bar until scrolling. Computed foreground and background colors gave
  the Fireball link 5.54:1 in light and 7.03:1 in dark, and Evocation 6.57:1 and 8.14:1.
  The contrast check covered these samples only. No physical keyboard, phone or on-screen
  keyboard was involved.

### Tapping scrolled results

In Chromium and Playwright WebKit 27.2 at 390 × 844 with touch enabled, open Search from the header
and choose `fire` → Spells. Tap Scorching Ray after scrolling over 1,100 px, tap a visible row
during a smooth scroll, then tap Energy Siege Shot after the list stops. Use browser Back between taps.
The ordinary entries settled at scroll offset zero with the loaded heading 132 px from the top.
Back restored the query, Spells, the tapped link's focus and its position. During motion the row
under a fixed point could change before dispatch. We measured the link that received the click.

A Chromium touch swipe from offset 710 moved the list. A tap during momentum stopped it without
opening an entry. After a second swipe settled, Contagious Flame opened at the top and Back
returned to offset 1,197. WebKit used touch taps during programmatic smooth scrolling. Native
WebKit momentum and physical phone behavior remain **untested**.

For a section link, search `dragon`, select Rules and open Dragon (True) with
`?a=sec-additional-dragon-rules`. Both engines placed Additional Dragon Rules about 136 px from
the top at offset 5,468. Back returned to the Rules row at offset 131. A deep position here was
intentional. Neither engine reproduced the persistent scroll problem reported in
[#1272](https://github.com/phynics/cast-iron/issues/1272). To repeat the original case, capture
the phone and browser versions, query and tapped address, including any `?a=` or `?s=` suffix.

Some early animation-frame samples caught an offscreen title before the router scrolled.
On a repeat, an `IntersectionObserver` on the loaded heading first reported it in view for
each ordinary result in both engines. The original WebKit screenshots triggered a Content
Security Policy warning about an inline stylesheet. Repeating without screenshots gave the
same settled positions without the warning.

## Speech and devices

**Untested** with a desktop screen reader. None was available on the test host. The browser
observations above describe the document and focus. They cannot establish which words were spoken,
whether announcements overlapped, or where a screen reader's reading cursor resumed.

| Hands-on pass | Status | What to listen for |
| --- | --- | --- |
| Desktop screen reader | Untested | After typing `fire`, pause for the count, choose Spells, listen for the selected kind and revised count, then open Fireball. |
| VoiceOver in Safari on a physical iPhone | Untested | Repeat the same task and check whether the heading, star change and previously opened result on Back are identifiable by ear. |
| VoiceOver in the installed Home Screen app on a physical iPhone | Untested | Install its library separately, repeat through Back and confirm Fireball under Starred on Home. |

Record actual speech and the OS, browser and assistive technology versions for each. Keep the
[physical iPhone checks](../../.agents/skills/verify/SKILL.md#remaining-physical-iphone-acceptance)
under [#12](https://github.com/phynics/cast-iron/issues/12) separate.

## Priorities

1. **Start with speech.** No step blocked completion in the browser runs.
   Check whether a screen reader announces the filtered count once, whether the heading
   is identified when `main` gets focus, and whether the star change and return to Fireball
   are audible. Compare with the focus and announcement
   findings in [#983](https://github.com/phynics/cast-iron/issues/983).
2. **Finding the way back.** Repeat Shift+Tab from All with the browser window visible.
   Record where focus goes. Escape returned to Kind in the automated run. For
   [#1248](https://github.com/phynics/cast-iron/issues/1248) and
   [Rogue’s index](https://github.com/phynics/cast-iron/issues/1274), check the same boundary,
   then use Back with the sheet open and verify the destination after the rows load.
3. **Space and touch.** At 200% text, try the [stat-block previews](https://github.com/phynics/cast-iron/issues/1273)
   next. Check whether the preview hides its link and whether a second tap and Back preserve
   the row. In the [spell tracker](https://github.com/phynics/cast-iron/issues/1276), listen
   for the changed count and check focus after spending and restoring a spell.
