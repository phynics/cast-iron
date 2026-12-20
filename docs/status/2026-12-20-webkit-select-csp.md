---
title: "WebKit select CSP diagnostics on Attack routine"
date: 2026-12-20
kind: record
---

# WebKit select CSP diagnostics on Attack routine, 2026-12-20

WebKit reported a stylesheet refusal on the initial Attack routine render and
in the weapon editor. The console guard also received `style-src-attr inline`
events. The warning reproduced in earlier releases and on the Tools batch.
[#899](https://github.com/phynics/cast-iron/issues/899) ·
[Previous release](https://github.com/phynics/cast-iron/actions/runs/50466611956) ·
[WebKit shard 1](https://github.com/phynics/cast-iron/actions/runs/50590488671/job/156104612301) ·
[WebKit shard 3](https://github.com/phynics/cast-iron/actions/runs/50590488671/job/156104612286)

## Local isolation

A page with `default-src 'none'; style-src 'self'` reported one console error
and one `style-src-attr inline` event for each of these cases in Playwright
1.64.1 WebKit (revision 2370).

- A parser-created native select.
- `document.createElement("select")` with no options and no DOM insertion.
- A dynamically created, labelled native select populated and given a value.

The control page with a disclosure, a dialog, text and number inputs, a
checkbox, and an output produced zero errors. Chromium from Playwright 1.64.1
and both engines from 1.65.2 produced zero errors and zero CSP events across
all four cases.

An A/B walkthrough used the release build from `2c6a6a3d` and the same
offline flow in both WebKit revisions. Each violation in revision 2370 was
accompanied by one browser console error.

| Offline step | WebKit 2370 CSP events | WebKit 2388 CSP events |
| --- | ---: | ---: |
| Open Attack routine | 13 | 0 |
| Open Add weapon | 0 | 0 |
| Save with Primary weapon selected | 0 | 0 |
| Reopen the assigned weapon | 0 | 0 |
| Add an extra-damage row | 1 | 0 |
| Add a scoped modifier | 2 | 0 |

The initial render creates six selects inside the closed weapon dialog.
Opening the dialog exposes those controls. Adding an extra-damage row creates
a timing select, and adding a scoped modifier creates a scope select and a
timing select. Both revisions completed the walkthrough without offline
requests.

The trigger is the native select itself, so it applies to the shared enum
fields, weapon pickers, modifier scope and editor assignment. WebKit assigned
an inline style to an internal select slot before attaching it to the
user-agent shadow tree. The upstream patch moved that declaration to the
browser stylesheet. [WebKit fix](https://github.com/WebKit/WebKit/commit/5949381dafb816aa388f09961a9523bb9f566268)

Cast Iron uses Playwright 1.65.2 (WebKit revision 2388) in Nix and CI so the
console guard can exercise the native controls under the shipped CSP. The
browser bundle has its own Nix input to keep browser updates independent of
the WASM build tools. Safari lists the upstream fix in 27.3.
[Safari 27.3 release notes](https://webkit.org/blog/18661/webkit-features-for-safari-27-3/)

Chromium captures show the worksheet, weapon type and save assignment at
390 × 844 and 1280 × 900 in both themes. The phone run opened the editor with
a tap. The desktop run changed the routine by keyboard. All four runs
completed offline without CSP events, console errors or page overflow. The
editor covers the masthead at phone width and dims it at desktop width.
[Capture manifest](../research/capture-evidence/899-webkit-select-csp.json)

`attack-routine.spec.ts` passed all 24 cases across `webkit`, `chromium`
and `mobile-chromium` on the first run.

The release builds produced identical distributions with the old and updated
browser pin. Both passed `cargo xtask size-budget` at 3,722,351 WASM bytes
against the 3,730,000-byte limit. The WASM delta is zero.

## CI

The shared Tools cases in `quick-reference.spec.ts` need confirmation in CI.
The linked runs above show the failure on the previous browser pin.
