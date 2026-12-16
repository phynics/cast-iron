# Desktop link previews

[Issue #789](https://github.com/phynics/cast-iron/issues/789) · 2026-12-16 · Prototype only

**Recommend a first release for inline rule links in entry prose.** Keep the
original link as the only way to navigate. Leave previews off in browse lists
and hold class options until the app can identify a useful excerpt. The
[experiment](../../tests/e2e/preview-links.mjs) runs in a disposable browser
profile. It changes nothing in the installed app.

## What a reader learns

| Starting point | What the preview added | Judgment |
| --- | --- | --- |
| Frightened → Shaken | The penalty and the rolls it affects, with the Core Rulebook page. The reader can compare the conditions without losing the paragraph. | Useful even when the link already names the condition. |
| Rogue → Fast Stealth | One sentence explains what changes when moving at full speed. Placing the note on the right revealed five talent names, though it still clipped the closing parenthesis on Ledge Walker (Ex). | Leave room for the widest neighboring label. |
| Rogue → Bleeding Attack | The first paragraph repeats the restriction above the list. The effect starts in the next paragraph. | Picking the first paragraph for every talent gives the wrong information here. |
| Feats → Alertness | The first lines give the benefit, but the 23rem preview hides several rows in the middle column and cuts into the next. | Too much interference while scanning. |
| Items → Amulet of Proof against Detection and Location | The full title wraps to two lines. The excerpt stops partway through a condition. | Keep titles intact. Prefer a complete short sentence or omit the excerpt. |

These observations come from a prototype walkthrough. No reader study took place.

## Interaction checks

The note uses the existing surface, type and spacing tokens. It shows the title,
kind, book and page, then up to 200 characters from the first paragraph. It
contains no controls. The original link remains visible.

- The note opens after a 350 ms hover. Alternating ten times between Shaken and Panicked
  produced one preview for the final target. Leaving before the delay cancels
  the read. A late result cannot replace a newer one.
- The note stayed open during a 450 ms stop in the gap and a further 650 ms over
  the note, both below Shaken and beside the two talents. It has no reading
  timeout. Moving away starts a 180 ms grace period.
  Escape and scrolling dismissed it. Click followed the link. Control-click
  opened a second tab and left the original entry in place.
- Shift+Tab to Shaken opened the note without a dwell delay. The link kept
  focus. Escape removed its temporary description. Tab moved to Panicked and
  then on without an extra stop. The note has `role="tooltip"` and the link
  references it with `aria-describedby`. Announcement of a description added
  after focus still needs a screen reader check.
- At 860 × 510 the Panicked note opened above the link with 8 px of clearance
  from the right edge. The 46-character amulet title fit at 1280 × 900.
  At 390 × 844 with touch emulation, a tap opened Shaken directly and Back
  returned to Frightened in both themes.

## Offline cost

Local Linux Chromium 156.0.8078.4, app `a860df16`, corpus v0.1.76. The
interaction checks reloaded offline after installation. No requests or console
errors were recorded during those checks. The script reads the installed
catalog once, then reads, decompresses and parses a cached shard per preview.
The timer starts after the hover delay and ends at synchronous layout. It
excludes catalog setup and paint.

In the first timed set of ten desktop captures (five targets in both themes),
nine reads through layout took 15–65 ms. The first Shaken sample took 961 ms
on a busy host, 1.31 s including the delay. The four captures beside talent
links took 14–20 ms each after the timer fired. The sample is small and the
prototype bypasses the Rust reader's cache. It establishes that offline
previews are possible. Latency in the app still needs measurement.

## Scope before shipping

Use the [typed inline link](../../crates/web/src/views/rich.rs) and the
[existing library reader](../../crates/web/src/library.rs). Start with
whole-entry rule targets that have a useful opening sentence. Skip section
links, unresolved or unavailable targets, and any note that cannot fit without
covering its trigger. Keep touch taps, modifier clicks and the reading history
unchanged. Do not fetch, preload the search index or add a second content cache.

Check cold and repeated reads through `Library::entry`, slow pointer travel,
hybrid input, keyboard navigation at high zoom and actual screen reader output
before release. Compare reading with and without the note on a long paragraph.
For options, first check how often a shared introduction hides the effect.

## Implementation follow-up

In the offline production build, hovering over Concealment in Blinded took
369 ms on the first visit and 367 ms and 368 ms on two repeats. This measures
pointer entry through placement, including the 350 ms delay, in local
Chromium. The note left the link visible but covered part of the following
text and the References column until dismissed.

Chromium exposed the Shaken excerpt as the focused link's description. At
200% text size in a short viewport the note stayed hidden and Enter still
followed the link. A tap followed the link directly in both themes under
touch emulation. Spoken output and physical devices remain unverified.

## Reproduce

Use a site built from the prototype commit `3258c6c7` for the original
experiment. A newer build can open its own note alongside the prototype.
From the repository root with the Playwright dependencies installed,
run `node tests/e2e/preview-links.mjs` for light and dark captures
in `target/link-previews/` and timings on stdout. Add `--interactive` to try
the same links in a window. On Nix prefix each command with `devenv shell --`.
The script installs the library, goes offline and starts at Frightened. Use
in-app links in that tab. A page reload removes the experiment.

The [implementation decision](../decisions/2026-12-16-inline-rule-previews.md)
records the scope adopted from this experiment. Use the
[preview tests](../../tests/e2e/tests/link-previews.spec.ts) for the current app.
