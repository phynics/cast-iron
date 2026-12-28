---
title: "Keyboard focus at the ends of the Kind sheet"
date: 2026-12-28
kind: record
---

# Keyboard focus at the ends of the Kind sheet

The [Fireball reading task](2026-12-27-search-reading-task.md) found the document body
active after Shift+Tab from All. For [#1284](https://github.com/phynics/cast-iron/issues/1284)
I repeated the task on the local [1.7.0 build at fe04398a](https://github.com/phynics/cast-iron/commit/fe04398ad590b43b9e04f5c796c24928873e6b50)
with library `v9db08269c0e7b37f`. Both text sizes gave the same results.

## Reproduce with the browser toolbar visible

1. Use headed Chromium 159.0.8154.6 on Linux with a 390 × 844 CSS pixel viewport.
   Install the library, wait for service worker control and reload offline.
   Repeat at 100% and 200% root font size, keeping the viewport the same.
2. Press `/`, type `fire` and wait for the count. Tab past Clear search and Cancel to Kind.
   Press Enter. The Kinds heading takes focus. Tab to All, then press Shift+Tab.
3. Try Escape immediately. Then Tab back into the sheet and press Escape.
   Reopen Kind and Tab through the links to Close. Press Tab once more.
   Try Escape, then Shift+Tab and Escape.

| Key on the original build | Visible focus | Escape there | Key to return to the sheet |
| --- | --- | --- | --- |
| Shift+Tab from All | Chromium's bookmark star | Sheet stays open | Tab to All |
| Tab from Close | Chromium's tab search button | Sheet stays open | Shift+Tab to Close |

At both boundaries `document.hasFocus()` was false and `document.activeElement` was
`body`. No control behind the dialog took focus. After returning to the sheet, Escape
closed it and restored focus to Kind.

## After the change

On the rebuilt local app the Kinds heading had a 3 px outline on opening. At both text
sizes Shift+Tab from All focused Close and Tab from Close returned to All, even after
tabbing through the whole list. Both controls had visible 3 px outlines. The document
kept focus. Escape immediately after either move closed the sheet and focused Kind.

## How the window was checked

The local Playwright 1.65.2 run used the installed profile in
[`kind-lists.spec.ts`](../../tests/e2e/tests/kind-lists.spec.ts) with a temporary probe.
It disabled Chromium focus emulation (`Emulation.setFocusEmulationEnabled` set to false),
sent keys to the window with `xdotool` on Xvfb and captured the whole display.
Page-only screenshots omit the toolbar, and keys sent directly to the page can reach it
while the toolbar has focus. This checks keyboard focus only. Screen-reader speech
and physical devices were outside this check.
