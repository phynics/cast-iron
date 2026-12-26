# Design

Cast Iron keeps one warm, paper-like identity: the palette, type and tokens in `web/styles.css` (`:root`). This file records the rules that later UI work must follow. Product context lives in `PRODUCT.md`.

The file has six layers, from the most general to the most specific: Foundations, Components, Shell, Views, States and Copy. A rule sits in the layer that owns it, so a view names the components it uses and does not restate them.

## Foundations

### Tokens

All tokens are custom properties in `web/styles.css`. The color tokens have a light and a dark value (the dark ones in `:root:not([data-theme="light"])` under `prefers-color-scheme: dark`, and in `:root[data-theme="dark"]`).

- **Colors:** `--bg`, `--surface`, `--surface-2`, `--ink`, `--ink-muted`, `--ink-dim`, `--line`, `--control-edge`, `--border` (the shorthand `1px solid var(--line)`), `--accent`, `--accent-ink`, `--focus`, `--error`, `--error-bg`, `--ok`, `--mark-bg`, `--mark-ink`, `--mark-title-bg` (under a match in a result title, which keeps the accent color), `--backdrop` (the `rgba(0, 0, 0, 0.45)` scrim behind a modal dialog: Quick search, the install guide, the panic notice), `--shadow-edge`.
- **Control edges.** `--line` is for dividers, rules and cards; it is 1.44:1 (light) and 1.94:1 (dark) against the page and is not an edge to find a control by. When a border is the control's visible edge, it uses `--control-edge` (WCAG 1.4.11, at least 3:1): `#857a6d` in the light theme (3.67:1 on `--bg`, 3.32:1 on `--surface-2`), `#857a6e` in the dark one (4.48:1 on `--bg`, 3.24:1 on `--surface-2`). It applies to the filter menu button and the Filters toggle, unselected scope pills, spell-level tabs, filter chips, the book-section Jump links, the index bar and the spell list box of a class page, and the previous/next steps. The states keep their own borders: `--accent` for selected or narrowed, and `--ink-muted` for `.btn` and text fields. Cards, the disclosure row, lists and dividers stay `--line`.
- **Type:** `--font-text`, `--font-display`, `--font-mono`, `--leading` (1.55), `--leading-tight` (1.2), `--step--2` to `--step-3` (see Type scale).
- **Space:** `--space-1` to `--space-6` (0.25, 0.5, 0.75, 1, 1.5 and 2.5 rem).
- **Shape:** `--radius` (6 px) for rectangles; `--radius-panel` (0.5rem) for the box around the rows of a tool; `--radius-sheet` (1rem) for a sheet; 999 px only for filters. `--touch` (2.75rem, the 44 px target).
- **Layout:** `--measure` (44rem), `--book-column` (52rem, the column of Books, Manage books and the share panel), `--wide` (66rem), `--header-h` (3.75rem), `--pinned-top` (what the masthead covers: `--header-h`, and 0 in every short view, `data-short`), `--nav-h` (3.5rem), `--tab-bar` (what the bottom bar covers on a tool page and on a page with an index; 0 from 48rem), `--letter-h` (3rem), and `--index-bar-h` (`calc(var(--touch) + 2 * var(--space-2))`; 0 from 64rem, where a page has no index bar), which `web/styles.css` declares in a second `:root` rule beside the page index, not in the first block.

A card or a section has no accent bar at its left. Such a bar marks the current or marked row of a list (the page index, a book page, Quick search), a block quote and the hint about inactive books. The stat block stands between two accent rules, which are part of
the identity (see Stat block).

Printed statistics (spells, creatures, items, afflictions, traps, skills) belong in a stat block. A creature's
statistics are split by the printed sections, each a heading with its own block. Prose never sits inside
a block. The [decision](docs/decisions/2026-12-22-printed-statistics-are-stat-blocks.md) lists the
entries that are not converted yet.

### Type scale

Body text is `--font-text` at `--step-0` (1rem) with `--leading`. `h1`, `h2` and `h3` use `--font-display`, weight 600 and `--leading-tight`. All sizes are rem, so they scale with Dynamic Type.

### Large text and Dynamic Type (#12 L6)

Text can grow in two ways: the reader raises the browser's text size, or iOS Dynamic Type raises the root size. Every size is rem, so both scale the whole layout, and the layout must hold at a root size of 200 % on a 320 px and a 390 px screen: no sideways page scroll, every control inside the screen and at least 44 px, and no word split to fit a sliver.

- **iOS Dynamic Type.** Safari scales the root size with the system text size only when the font is a system text style, and only the `font` shorthand accepts one. `web/styles.css` sets `font: -apple-system-body` on `html` under `@supports (font: -apple-system-body)`, then restores `font-family` (`--font-text`) and `line-height` (`--leading`), which the shorthand resets. Other browsers do not match the query and keep the 16 px root.
- **Default size.** At the default iOS text size (Large) `-apple-system-body` is 17 px, not 16 px, so the app is about 6 % larger on an iPhone than elsewhere, and grows or shrinks with Settings › Accessibility › Display & Text Size › Larger Text. No CSS keeps the default at 16 px and still follows the setting: the system text style is a keyword of the `font` shorthand, it cannot be used inside `calc()`, and a `rem` on the root element refers to the browser's initial size, not to the root's own. Do not scale the root by `16/17` or use `zoom`.
- **Media queries do not see large text.** A media query's `rem` is the browser's default size, so a raised root size (a page that sets `font-size: 200%`, or Dynamic Type) does not move a breakpoint. A rule that must react to large text asks the element's own container (`@container`, whose `rem` is the real root size) or lets the content wrap; the breakpoint table below stays for layout classes.
- **Value cells wrap between words.** A facts row (`.facts > div`) is a flex row that wraps: the term keeps a column (9 rem, or 6.5 rem below 30 rem; wider for a longer word) and the value takes at least 11 rem beside it. When both do not fit, the value drops under the term. A line of a stat block runs its label and value in, so it wraps as text; its strip changes its columns with the width of the block (see Stat block). Values and headings use `overflow-wrap: break-word`, never `anywhere` (it lets a flex item shrink to a letter): a word splits only when it alone is wider than the line.
- **Masthead.** On a phone the wordmark scales into the space left by the controls so Search stays at the right edge of a single row. The wide form does the same: below 44 rem of its own width the wordmark gives way, and below 38 rem the tab labels become visually hidden.
- **A name beside a count, a field beside a button.** The row wraps when the two do not fit: the count, the school of a spell, `Review`, `Cancel` or `Filters` takes the line below. The name keeps its words whole (`overflow-wrap: break-word`, never `anywhere` on a name that can shrink) and no name ends in an ellipsis on a row that wraps. At the usual size nearly every such row is still one line at 320 px.
- **Short views.** The bars that stay at the top are sized in rem, so a phone held sideways or large text gives them most of the view. Below 22 rem of height the masthead scrolls away with the page, and below 14 rem the bar under it too (the letter bar, the bar of the page index, the mode bar and result line of a tool). The bottom tab bar stays. `short_view.rs` measures the view in real rem with a hidden box and writes `data-short` on the root element, so the rule covers the root size, page zoom and a larger default font alike (`docs/decisions/2026-12-23-a-short-view-lets-the-pinned-bars-scroll-away.md`). Position a sticky element with `--pinned-top`, not with `--header-h`.

| Token | Size | Used for |
|---|---|---|
| `--step--2` | 0.75rem | `h2.notes-title`, spell level counts, a book's place line, a step direction |
| `--step--1` | 0.875rem | `.hint`, `.undo-line`, the Home category note, footnotes |
| `--step-0` | 1rem | Body text |
| `--step-1` | 1.25rem | `h3`; Books group headings |
| `--step-2` | 1.5625rem | `h2` |
| `--step-3` | 1.95rem | `h1`. Up to 30rem the width of the screen sets it between `--step-2` and `--step-3` (about 31 px at 390 px), so it stays larger than an `h2`; large text brings it back to `--step-2`. On Home below 48rem `h1` is `--step-2` and `h2` is `--step-1`. The title of an entry (`.entry-head h1`) is `--step-3`, and up to 30rem at most 13.5 % of the width of the screen, so that a word of about eight letters stays whole at 200 % text |

Entry body text (`.rich`) is the one size outside the scale: `1.0625rem` with a `1.6` line height.

### Columns

Every page is one column centred in `main`. The column is `--measure` (44rem) by default. A page that holds a wide layout (`.wide`, the search page, an entry) takes `--wide` (66rem). Rules text inside an entry stays at `--measure`. The Books directory, the book tiers, the presets, the share section and the undo line use `--book-column` (52rem).

### Breakpoints

The breakpoints are literal values in `web/styles.css`; no token holds them. The `47.99rem` queries are the other side of 48rem.

| Breakpoint | What changes |
|---|---|
| 30rem (max) | `main` side padding drops to `--space-3`; stat rows and the progression table tighten; the bleed of the index bar shrinks |
| 36rem | Home's category cards and Starred cells go from one to two columns; the book page's Previous and Next steps sit side by side |
| 40rem | The relation lists take two columns |
| 48rem | The bottom bar becomes the header's top nav; the filter menu's rows flow into columns |
| 56rem | The search results page shows its filter panel as a sidebar and hides the `Filters` button |
| 64rem | Home takes three columns; a wide entry becomes the grid with its `sources`, `expanded` and `aon` rows; the strip of a book page, of a kind's list and of a spell list becomes a column beside its list; the filters of a list stand in its row as menus instead of in a sheet; the alphabet is one line; Manage books shows its groups beside the books of one |
| 40rem (container) | Tools puts its two lists side by side; the spell list box of a class takes a wider grid |
| 44rem (container) | Attack routine, Fractional bonuses, Encounter and Spellcasting take two columns; an Expanded spell row puts its save, school and book in columns |
| 48rem × 40rem | A tool sheet stands in the middle; the sum of a roll, the form of a class and the rules of a spell stand in the page and not in a sheet |
| 340 px (container) | The `In this chapter` rectangles of a chapter page become plain rows |
| 30rem (max height) | A dialog in the Quick search form fills the screen |

The table lists the changes that the rules in this file depend on, not every query of the stylesheet. Other queries follow the reader's settings: `prefers-color-scheme`, `prefers-reduced-motion`, `forced-colors`, `pointer` and `print`.

### Glyphs

Text is never an icon. A chevron, arrow, cross, check or star is an inline SVG (`currentColor`, `aria-hidden="true"`), and the control keeps the accessible name. Every `<summary>` that opens a disclosure draws the same chevron and hides the platform's own marker. The one exception is the `+N more` link in a metadata line, which is text. All icons share the 24 px grid and a 1.8 px round stroke. Two separators stay text because they separate rather than act: the muted `·` in a metadata or count line, and the `›` between breadcrumbs.

## Components

### Chip roles

A small control can mean five different things. Each role has one form, so a reader can tell what a thing does from its shape. Do not invent a sixth form, and do not borrow one role's form for another.

| Role | Use it for | Form | Class | Never |
|---|---|---|---|---|
| Metadata | What the entry is: kind, book | One muted text line. Links are underlined text, separated by `·`. More than one extra book opens from a `+N more` disclosure. | `.entry-meta`, `.meta-link`, `.meta-more` | Pills, borders, a row of boxes |
| Filter | A choice that narrows a list: books and the small facet groups; browse facets; the scope of a search. Use it for a group whose options and "All" fit one row at 320 px. | The only pill: `border-radius: 999px`. A selected filter is filled with `--accent` and shows a check mark. The count stays. The scope pill shows a cross instead of the check, because pressing it turns the filter off. | `.chip` (checkbox in `search.rs`), `.scope-choice`, `.scope-pill` | A pill for anything else; a display choice such as row density |
| Filter menu | A group too large for one row (feat types, schools, creature types) | A 44 px button with the card radius, a 1 px `--control-edge` border, the text `{Group}: {value}` and a chevron-down icon. A narrowed menu has an `--accent` border and weight 600, with no fill. It opens an in-flow panel of 44 px link rows (label, tabular count, check on the current row, `aria-current`), "All {plural}" first, and a find field above 10 options. | `.filter-btn`, `.filter-panel`, `.choice-list`, `.choice-row` | A pill; a modal, a backdrop or a focus trap; ARIA `menu` |
| Navigation | A jump to another place: recently viewed, shortcuts, spell-list links, search suggestions (Quick search rows: plain link rows with a muted `Kind · Book` line) | A rectangle with the card radius (`--radius`, 6 px) or a plain link row. It may show `aria-current` wayfinding (the current spell level). | `.jump` in `.jump-list`, `.rel-chips li`, `.rel-list` | A pill; a check mark or other filter state |
| Navigation: related page | A link from a list to a related page (Feat chains, Spell lists, `Manage books ›` on Books), in the filter row | Accent text, weight 600, a chevron-right icon, a 44 px hit area, no border. | `.page-link` | A bordered rectangle beside a filter menu: two same-looking shapes with different jobs |
| Label | A short fact about the item next to it: "or", "repeats", "not in this library", `Inactive` on a book row, `Offline` in the masthead. A count next to a heading or a group name is Label text, never a bordered shape. | Small muted text with no border, no background and no pointer cursor. | `.tag`, `.rel-count` | A border, a link, anything that looks clickable |

Rules that apply to every role:

- Interactive parts keep a 44 px target (`--touch`). A text line that stays compact reaches 44 px through a larger hit area (`.meta-link::after`), not through padding. The one exception is a name in a running line of links (`.ref-line`, and `.race-specs` in the card of a race): it is an inline link, as in a sentence, and its lines are 34 px apart on a touch screen (see Reference panels).
- Keyboard focus uses the global `:focus-visible` ring (3 px `--focus`). Do not remove it. Below 48 rem the fixed bottom tab bar must not cover a focused control: `html` sets `scroll-padding-bottom` to `--nav-h` plus the safe-area inset plus `--space-3`, so the browser scrolls a focus target clear of the bar. A sideways scroller that sits beside a control (the scope row beside `Filters`) scrolls a focused item fully into view (`on:focusin`, `scrollIntoView` with `inline: nearest`).
- A press never drops the focus to the page body (#983). A button that is only busy keeps its place and the focus: it is `aria-disabled` and ignores presses. A press that takes its own button away first moves the focus to what it changed, or to the nearest heading (`focus_guard.rs` holds the helpers). When a failure takes the button away, the focus goes to the error text (#991). `disabled` is for a control that cannot be used and does not have the focus. On a letter page the rows keep a `scroll-margin-top` as high as the letter bar, so Shift+Tab never puts a row behind it.
- A new hover style stands inside `@media (hover: hover)`, and the same control has a pressed state for a finger (`:active`).
- Selected state never relies on color alone: filters add a check mark. Navigation may mark the current page with `aria-current`; it never shows filter state.
- Use `aria-pressed` for a toggle that keeps its place (the star), and `aria-current` for a link to the current page.
- A selected value appears once, in its control. Filter state is route state. Icons are inline SVG with `aria-hidden="true"`, never text glyphs.

### Buttons

Each button form has one job. Do not add a form, and do not use one where another fits.

| Class | Use it for |
|---|---|
| `.btn` | A bordered 44 px action: `Copy code`, `Review`, `Cancel`, `Refresh` |
| `.btn-primary` | The one filled action of a question or panel: `Use this set`, `Download`, `Copy results`, `Reload` |
| `.btn-quiet` | A low-emphasis action inside a page: `Dismiss`, `See all (N)` |
| `.text-btn` | An accent-text action in a row or line: `Undo`, `Done`, a series' `Turn all on` |
| `.page-link` | A link from a filter row to a related page (see Chip roles and Filter menu) |
| `.count-action` | Accent underlined text inside a count line or an empty state: `Show all` |
| `.star-btn` | The icon-only star (see Toggles) |
| `.preset-row` | A full-width 44 px preset row on Manage books |

All of them keep the 44 px target (`--touch`). Use one `.btn-primary` per question or panel.

### Disclosures

A disclosure is a native `<details>` with a `<summary>` that draws the shared chevron (see Glyphs). This is the default: it needs no script, and it keeps Find in page and the keyboard working.

The one exception is a `button[aria-expanded][aria-controls]` inside a heading. Use it only when the group must stay a heading and builds its rows lazily, as the Books tiers and series do (see Books, Groups).

A summary keeps the 44 px target.

### Callouts and status lines

**Callouts.** `.notice` (an accent-tinted box with the word `Notice`) says what a page does or what changed while the page still shows content. `.error` (an error-tinted box with the word `Error`) says that something failed. Neither is a pill or a card.

**Status lines.** A muted line that follows a control or a loading step, with no box:

- `.status`: a live `role="status"` line for loading and progress (`Loading entry…`). The installer's per-tick progress line is a `.status` that is not live (see Installer screen).
- `.hint`: a smaller muted sentence beside a control (`The filters could not be loaded. Search still works.`).
- `.undo-line`: the status line after a change on Manage books, or after a star is removed on Home, with an accent `Undo`.
- `.share-note`: the muted live line after `Copy code` and `Copy link`.
- `.inactive-books-hint`: the one-sentence hint on the search results page, with a `Show` or `Hide` action when an inactive book holds more matches, or a `Remove it` action when a book in the address is missing from the library.

### Toggles

**Star.** The star is an icon-only 44 by 44 button (`.star-btn`), in the title row on an entry and at the end of each starred cell on Home. Its accessible name is fixed, `Star {title}`, through `aria-label`; it never changes to `Unstar`. `aria-pressed` alone carries the state: `true` when the entry is starred (on Home every star is `true`), `false` when it is not (owner, #12). A starred entry shows a filled icon in `--accent`. Do not add visible text next to it. While it saves, the star stays enabled and reads `aria-disabled="true"` (never `disabled`, which drops keyboard focus); a second press does nothing. On Home, removing a star moves focus to the star that takes its place.

**Toggle row.** Use it for a stored on/off choice that is saved right away: the rows on Manage books. The whole row is a `<label>` of at least 44 px that holds a native checkbox (no `role=switch`). It has no chevron and does not navigate. A row has one accessory: a chevron (it opens something) or a checkbox (it toggles something), never both. A group of Manage books is the one exception (see Manage books). The checkbox never disables itself while it saves, because that drops keyboard focus; writes queue instead. Class: `.toggle-row`.

### Filter menu

A group with more options than fit one row at 320 px is one filter menu (`views/filter_menu.rs`), not a wall of pills.

- **Button.** `{Group}: {value}`, such as `Type: All types`, 44 px high, `--radius`, a 1 px `--control-edge` border, a chevron-down SVG at the right edge. The whole text is the accessible name. Narrowed: an `--accent` border and weight 600, no fill. When the text does not fit, the group leaves as a whole and the value stays (`All alignments`, `Neutral Good`); a count keeps its group instead (`Alignment: 2` for `Alignment: 2 chosen`). Only a value too long by itself ellipsises. The button keeps its height and its place for this. Where large text leaves the row under 10 rem, the whole text wraps instead. While the choices load it reads `Type: Loading…` and is disabled. If they cannot load, the button is hidden and a hint says search still works.
- **Panel.** Non-modal and in the page flow under the filter row: `position: static`, at most `50dvh` with its own scroll, no backdrop, no focus trap, no `<dialog>`, no sheet. While rows are below its edge the panel has a shadow there, because a row can end exactly at the edge. A fixed panel with a find field would sit under the iOS keyboard, so the panel scrolls with the page. From 48 rem the rows flow into columns. The find field stays at the top of the panel while its rows scroll, except where large text leaves the panel under 14 rem.
- **Contents.** A find field (`Find a type`, shown above 10 options) with a status line (`46 types`, or `No types match "xyz".` and Clear). Then a list of 44 px link rows: `All types` first, then A to Z, each with a tabular count at the right and a check on the current one. Options are links to the filtered route with `aria-current="true"`, not radios and not an ARIA `menu`, because the route is the state.
- **Behaviour.** Opening focuses the find field (the current row when there is no field) and scrolls it into view, so a panel that opens at the end of the view shows that it did. A menu that opens closes the other menus of its row, so no panel opens under another one. Escape closes the panel and returns focus to the button. Choosing a type navigates (a history entry) to the same list with `?facet=field:value`, resets the letter, and focuses the button on the new page. Choosing the current type only closes the panel. Back and Forward walk the filter states.
- **The list reacts in place.** The count line reads `1,324 of 3,583 feats · Show all`; the value is not repeated outside the button. A value absent from the active books keeps its URL, the button shows its default text, and the list says `No Combat feats in your active books.` with `Show all feats` and `Manage books` (a link to `#/books/manage`). Quick search takes the facet as its scope (`Search Combat feats`).

**Multi-select.** A group whose values combine (the schools of a spell list) uses the same button and panel with checkbox rows. The button reads `School: All schools`, `School: Evocation` for one, `School: 2 chosen` for more (challenge ratings without a gap read as a range, `CR: 5 to 8`), and is narrowed (an `--accent` border) from the first. A row is a `<label>` of 44 px with a native checkbox, the label and a tabular count; `All schools` stays first as a link with the same box drawn before it, ticked while nothing is chosen (the box is decoration; `aria-current` carries the state). Activating it while it is current only closes the panel, as the current row of a single-choice menu does; with schools chosen it clears them. A row's accessible name carries its group and its noun (`School Evocation, 22 spells`; on a value that is a bare number, `CR 10, 4 creatures`; in the archetype Keep menu, `Keep Arcane Bond, 3 archetypes`: the rule has no exception), so a screen reader says which menu a value belongs to. A page whose counts follow its results gives the panel live counts; the rows keep their elements, so the focus stays on a ticked row, and a row whose count is 0 is dimmed. A ticked value keeps the case of its facet value in the route. The route is still the state: `#/spells/Wizard/3?school=evocation&school=conjuration`, the choices in the order made, a spell of any of them stays. A tick is one history entry, so Back and Forward walk the choices, and the page is not rebuilt for it: the panel stays open and the focus stays on the row. Above ten options a find field narrows the rows by label, as in a single-choice menu, and opening focuses it; with ten or fewer, opening focuses the first ticked row, or `All schools`. A level link keeps the chosen schools. The count line reads `45 of 199 spells · Show all`, and `Show all` clears the schools and the name filter. Use it only for a group where a reader can sensibly want several values at once; a single-choice group stays a link list.

**Several values on a kind's list.** The filters of the feat, creature, trait, item, affliction, trap, haunt and template lists take several values (`views/live_list.rs`; `categories::filters_in_place` names the kinds): `#/browse/kind/feat?facet=feat_type:Combat&facet=feat_type:Teamwork` lists the feats of either type, and a feat of both counts once. Values of one field add up; two fields and the name narrow each other. The panel of a menu says so in one hint above the rows, `Choose more than one to list entries of any of them.`, which also describes the list to a screen reader. The strip chooses one value with one press; `Choose several` under the column of the strip, or the `Filter` sheet on a phone, takes more. Each count is the number of rows the value has under the name and the other fields, so it does not fall when another value is chosen. A value that the active books do not have stays with the count 0 while it is chosen, so the reader can take it back. A link with one type, from before several could be chosen, opens the same list as before.

**A range.** `CR` is a grid of the whole scale, 1/8 to 30, each cell with its count (`cr_grid` in `views/list_controls.rs`). One press chooses a rating, and a second press the other end, so 10 and then 5 is 5 to 10. A press after that starts again. The route holds plain `facet=cr:` pairs. A phone shows the grid in a sheet, and a wide screen in the panel of its menu. A cell is a button of 44 px with `aria-pressed`, and its name has the count (`CR 10, 129 creatures`).

**Row.** Menus of 10 rem or more share the width of the row, with `--space-2` between them and between rows; below 48 rem each row of menus reaches the right edge. From 48 rem a menu is 12 to 22 rem wide and the column gap is `--space-4`. The rule is the same for every list.

**The filters of a list on a phone.** Below 64rem a list has one row of controls: the name field, `CR` where the kind has ratings, and `Filter`. `Filter` opens a sheet with the other fields, the order and `Books`. A field of up to 12 values is chips, and a longer one opens a sheet of its own over the first. The choices in a sheet are a draft: the list follows at `Show 42 creatures`, which is one history entry, and Escape or the backdrop drops them. `Filter 2` counts the fields in use, and its name is `Filter, 2 in use`. From 64rem every field is a menu in the row and there is no sheet.

**Missing data.** A filter also leaves out the rows for which the library has no value. An item without a slot is no such row: it has none in print. The list says so in one muted live line above the rows: `487 NPCs and 24 monsters are not listed: the library has no type for them.` It counts only rows that every other choice and the name would keep.

**Order.** The creature, trap and haunt lists have `Sort`, a labelled native select in the filter row from 64rem and chips under `Order` in the sheet below that: `Name`, `Lowest CR`, `Highest CR`. It is route state (`sort=cr`, `sort=cr-desc`), one history entry per change, and no filter: `Show all` keeps it. The item list has the same select with `Name`, `Lowest price` and `Highest price` (`sort=price`, `sort=price-desc`). By price the group headings are the price ranges (`Over 1, up to 10 gp`) and, last in both directions, `No single price`; the alphabet's place holds the ranges; inside a range the rows go by exact price and then by title, and each row shows its price. Printings of one item share a row only when their price is the same. By CR the group headings are `CR 5` and, last in both directions, `No CR`; the alphabet's place holds the ratings. At most 200 rows have no letters and every group is open, with its heading. A creature with several stat blocks stands once, under the lowest of its ratings that the `CR` menu keeps.

`.page-link` is accent text with weight 600 and a chevron-right SVG, a 44 px hit area and no border. It sits beside the title of a list, or at the right end of a filter row, and leads to a related page (`Feat chains`). `.count-action` is the same accent text, underlined, for an action inside a count line or an empty state (`Show all`).

### Facts list

`dl.facts` is a list of `dt` and `dd` pairs. Each pair is a `div` with a hairline under it, the term in `--ink-muted` in a column of 7 to 10 rem and the value beside it (the value drops under the term when it would get less than 11 rem, as in a stat row; see Large text and Dynamic Type). It holds facts that a reader scans: the installer's `Download size` and `Entries`, the Settings rows, and an entry's `Provenance` disclosure. It is not a table.

### Sheets

A sheet is a modal `<dialog>`. Filter menus and other disclosures stay in the page flow.

- **`.install-sheet`:** the iOS install guide, `Add Cast Iron to your Home Screen`. Three steps with an icon each (Share, Add to Home Screen, Add), then a `Done` `.btn`. It is at most 22rem wide, a `--surface` box with the card radius and a dimmed backdrop. Esc and `Done` close it and return focus to the control that opened it.
- **`.panic-notice`:** the notice that a panic shows (`Cast Iron hit an error and may have stopped following your taps. Your library and bookmarks are safe. Reload to carry on.`). It is an `alertdialog` on `--error-bg` with an `--error` border, built from plain DOM outside the reactive tree, with a `.btn-primary` `Reload` that takes focus. Esc does not close it; only a reload does.

- **`.tool-sheets`:** the sheets of a tool, one dialog with its levels (see Rows and sheets of a tool).

## Shell

### Masthead

The sticky header holds the brand, the primary nav (from 48rem; below it the nav is the bottom bar), the header action (Install or Update), the Offline mark and the search icon. Its height stays `--header-h` (3.75rem) and every control keeps a 44 px target. In a short view it scrolls away with the page (see Large text and Dynamic Type).

- **Brand.** The [masthead wordmark](docs/decisions/2026-12-17-copper-skillet-wordmark.md) uses the app icon’s copper skillet as the “o” in “Iron”. The other letters in `web/icons/wordmark.svg` keep the outlined Rozha One design (SIL OFL 1.1, `LICENSES/OFL-1.1-Rozha-One.txt`) and a 4-unit round stroke so the serifs survive at phone size. The mark is 1.4rem high inside a 44 px target and aligns with the page title. Prepared Cast Iron, the single HTML file, has a fried egg in the pan and the word “Prepared” above the mark (`web/prepared/`); its height stays the same.
- **One file, both themes.** The SVG masks the theme’s `--ink` on `.brand-mark`. A static gradient mixes `--accent` with the ink across the skillet. In forced colors the whole mark uses `CanvasText`.
- **Name.** The mark is `aria-hidden`; the brand link carries a `.sr-only` "Cast Iron", once. The installer's masthead uses the same two spans.
- **Search stays at the far right.** Install, Update and Offline appear to its left so Search stays put as the connection and update state change. The idle header search icon is a bare 20 px glyph in `--ink-muted` with no fill and no border; hover and focus bring `--ink` and the `--surface-2` fill. It never competes with the mark.
- **Offline mark.** Label text with an offline glyph, never a pill: a 20 px glyph (`views/icons.rs`, `aria-hidden`) and `Offline` in `--step--1` `--ink-muted`, with no border, fill or radius, not focusable. Its sentence `Everything here still works.` is visually hidden text after the word, so the accessible text reads `Offline. Everything here still works.`. Below 64rem only the glyph shows: the word `Offline` is visually hidden too, and the accessible text does not change.
- **Header action.** Install uses a muted download arrow and hides its label below 64rem. A copper up arrow in a circle and a label (`Update ready`, `Updating` or `Update paused`) identify updates. After an update that the reader started, a check mark and `Updated` take the same place until the reader leaves Settings or something else waits. On narrow screens the words can stack beside the icon. If enlarged text leaves the button less than 6.5rem wide, the icon and accessible name remain. Both actions use a 20 px glyph and a 44 px minimum target. The accessible name identifies the waiting update and its destination, such as `Library update ready. Open Settings`. The reader chooses when to apply it in Settings.
- **Limits.** No remote font, no animation, no image of the wordmark in the WASM. The artwork must stay clear of Paizo and Pathfinder marks (`AGENTS.md`, rules 10 and 11).

### Primary navigation

Four tabs in one order, **Home, Books, Tools, Settings**, each an icon above or beside its label. Below 48rem they are the bottom bar: one equal column per tab, each at least 44 px wide and `--nav-h` tall (at 390 px, about 97 px wide). From 48rem they are the header's top nav, icon beside label, after the brand. The tab that holds the current route carries `aria-current="page"`, and a page inside a section keeps its tab: spell lists belong to Home, a book and its chapters to Books, Legal to Settings. An entry or a kind list that names a book the library holds (`?book=` and `?source=`) belongs to Books; one that names a book the library lacks belongs to Home. **Large text.** The bar measures itself (`container: primary-nav / inline-size`). When its width is under 20rem (390 px above about 120 % text, 320 px at any enlargement) the labels are visually hidden (the `sr-only` clip, not `display: none`): the icon, the accessible name, the 44 px target and `aria-current` stay. A media query cannot decide this, because its `rem` ignores the root size. The label is the second `span` of each tab, `.nav-label`. Tools is the die icon (`views/icons.rs`, the set's 24 px grid and 1.8 px round stroke); its landing page opens interactive tools (Attack routine, Dice, Spellcasting, Fractional bonuses, Encounter) and holds quick rule links. The header keeps the `--wide` column edge from 48rem, so the header is one row at every width from 48rem: four tabs beside the brand, the header action, the Offline mark and the search icon. Between 48rem and 64rem the column gap narrows to `--space-2`. Install and Offline show only their icons below 64rem. Updates keep their visible status.

Which tab a route highlights (#571, `docs/decisions/2026-11-23-entry-breadcrumbs-and-tabs.md`):

| Route | Tab |
|---|---|
| Home | Home |
| Kind lists, Spell hub, Spell lists, Feat chains | Home |
| A kind list filtered by a book (`?source=`) | Books when the library holds the book, otherwise Home |
| Books, Manage books (and a share link), Book page, Chapter page, the removed-book Books | Books |
| An old publication address (`#/browse/source/<id>`) | Books when the library has book pages, otherwise Home |
| An entry opened from a book (`?book=`) | Books when the library holds the book, otherwise Home |
| Every other entry page, including an unavailable or retired id | Home |
| Tools (`#/quick`) | Tools |
| Quick reference (`#/quick/reference`), Attack routine (`#/quick/attack-routine`), Dice (`#/quick/dice`), Spellcasting (`#/quick/spellcasting`), Fractional bonuses (`#/quick/fractional-bonuses`), Encounter (`#/quick/encounter`) and its creature list (`#/quick/encounter/creatures`) | Tools |
| Settings, About, Diagnostics, Legal | Settings |
| Search, Not found | none |

### Breadcrumbs

A breadcrumb lists the pages between a tab destination and the current page. The five interactive tool pages and Quick reference include a `Tools` crumb as a direct link back to the landing page. Other trails omit the tab destination. An empty trail omits the `<nav>`.

| Page | Breadcrumb |
|---|---|
| A kind's list page | none |
| A kind's list page filtered by a book the library holds (`?source=`) | `{Book}` |
| Feat chains | `Feats` |
| Spell hub | `Spells` |
| Spell list | `Spells › Spell lists` |
| Manage books | none |
| Book page | none |
| Chapter page | `{Book}` |
| The old `#/browse/source/<id>` page, in a library without book pages | none |
| Home, Search, Books, Tools, Settings, Not found | none |
| About, Legal | none; the way back `Settings` stands above the H1 (see Settings) |
| Diagnostics | none; the way back `About Cast Iron` |
| Quick reference, Attack routine, Dice, Spellcasting, Fractional bonuses, Encounter | `Tools` |
| The creature list that adds to the encounter | `Tools › Encounter` |
| Entry opened with `?book=` that is in the book (an add-on too) | `{Book} › {Chapter}`, both links; the chapter is the chapter page. The book alone when the entry is the chapter's own row, sits outside every listed chapter, or belongs to the book without a place in a chapter |
| Add-on entry (variant, mythic, Stamina, revision, third-party change) opened any other way | none |
| Rule entry opened any other way | its parent entries, root first; none when it has no parent |
| Any other entry | `{Kind}` then its parent entries, root first (`Spells` on Fireball, `Class options` on a class option) |

A printed section, and a creature's printed taxonomy, is never a crumb. The `{Book}` crumb opens the book page, and `{Chapter}` the chapter page. A book that the library does not hold gives no book crumb: the entry takes the row for an entry opened any other way. When the address names a held book, `{Book}` shows at once and `› {Chapter}` joins it when the book order has loaded; if the entry is not in the book, the kind trail replaces it. A long book title wraps the line at 390 px and is never truncated. The decision is `docs/decisions/2026-11-23-entry-breadcrumbs-and-tabs.md`.

### Page head

A page head is, from the top: the breadcrumb when one exists (see Breadcrumbs), the `h1`, a muted count line on a list page, notices, and the filter row. List pages holds the full order and the sticky parts.

An H1 takes `tabindex="-1"` when its page can move focus to it.

| Page | H1 focus |
|---|---|
| Home, Manage books, kind lists, spell hub, spell lists, Feat chains, Attack routine, Fractional bonuses, Spellcasting, Settings, About | The page can focus its H1. |
| Tools, Quick reference, Dice, Books, Book page, Chapter page, entries, Legal, Diagnostics, Not found | The H1 is plain. The frame handles focus. |
| Search | The H1 is plain. Search focuses its field. |

### Focus on route change

After each route change the frame scrolls and then moves focus to `<main id="main" tabindex="-1">`, so a screen reader announces the new page. A reader's own later focus wins: the page scrolls and leaves focus alone.

A new visit scrolls to the anchor or section in the address, or to the top. Back and Forward scroll to the offset where the reader left the page, also when the address names a place. The disclosures of an entry page, the branches of the feat chains, the folds of printings in a list by kind, the whole Starred list on Home and the added pages of search results are open again as they were left. Back closes a full-screen layer or dialog, one level at a time, and stays on the page (decision `docs/decisions/2026-12-23-back-returns-to-the-offset-and-closes-a-dialog.md`).

The row that the reader left by is back at its place in the view, also when a line above it is new or comes late. Two filter states of one list each keep their own offset. A wheel, a moving finger, a press or a scrolling key ends this at once, and the page does not pull back after it. A scroll without such input, from a scrollbar or a screen reader, is undone at most once, in the first second and only while rows still load (decision `docs/decisions/2026-12-24-one-owner-for-the-place-after-back.md`).

A reload keeps the place on the page, and Back after it still has its places. An app that is opened anew starts without them (decision `docs/decisions/2026-12-24-a-reload-keeps-the-place.md`). A choice of books in another tab builds the page again and keeps the place too.

A disclosure that Back opens again has a `data-keep` identifier, which does not change with its words or counts (decision `docs/decisions/2026-12-24-a-disclosure-is-known-by-an-identifier.md`).

After Back and Forward the focus is on the link or button that the reader left by, without a scroll, and without a ring when a mouse or a finger pressed it. When it is gone, `<main>` has the focus.

The frame leaves focus alone in these cases:

- The first load of the app.
- The end of an install: the installer's status line holds focus until the Reader is mounted, then the frame focuses `<main>` once.
- Search: the page focuses its own field, and an edit from one search route to another moves nothing.
- A change inside the page that is on screen: a part, the order or the text on the book page that is shown, choosing a school on the spell list that is shown, typing in the `Find a book` field of Books or Manage books, opening a group of Manage books beside the groups, and a jump between the sections of an entry page or of a chapter page.

Two pages move focus themselves after the frame has settled: Manage books (to its H1, or, when a share link opened it, to the question the link is for) and Settings with `?section=updates` (to its first box).

The skip link focuses `<main>` without changing the hash.

### Footer

`footer.app-footer` closes every screen that shows the frame, in `--step--1` muted text over a hairline. The first line says `Cast Iron is an unofficial fan project. It is not published, endorsed, or approved by Paizo Inc.` and links `Legal and attribution`. The second holds `Source on GitHub` and `Report a problem`, separated by a muted `·`. `Report a problem` is a plain anchor that opens the content issue form on an entry and the app issue form on any other page, so GitHub is contacted only when it is followed. The installer's footer has the first sentence only.

## Views

### Home

Home is `Your rules reference` as an `h1` (it takes `tabindex="-1"`), then, from the top:

1. A `.notice` when no book is active (`Open Manage books`), and the one-time third-party notice with a `Dismiss` `.btn-quiet`.
2. `Starred` (an `h2`), only once the reader has a star.
3. The category directory: `Categories` (the primary kinds as `.cats` cards: name, count and blurb), `More categories` (the other kinds as quiet cards) and `Shortcuts` (`.jump` links to `Spell lists by class and level` and `Feat chains`, only when the library has spell lists). `Occult rituals` and `Monster rules` close `More categories` (see Lists of rules). Counts are totals for the active books, and the line above the cards says so.

Home no longer shows Recently viewed. It holds Starred and the category directory, and the teaching line remains until the first star. After a star is removed the `.undo-line` below the list stays at the bottom of the view, above the tab bar, until the reader reaches its place in the page. Starred shows six entries, then `See all (N)`. Its rows are cells of the same grid as the category cards (`.cats`): one column below 36rem, two from 36rem, three from 64rem, with the same column gap, so each cell has the edges of the card column below it. Each cell keeps its own hairline row: title, muted kind, star. The rows read left to right and then down (the DOM order).

### List pages

A list page is a kind's A to Z list (`#/browse/kind/<kind>`). Feat chains, the spell hub and the spell lists follow the same head. The spell hub (`#/spells`) is the head and the class picker: the count line reads `31 spell lists`, and it has no filters. Home, entries, Search, Settings, Legal, the Books directory and the book reader are not list pages.

From the top, at 390 px (`views/list_controls.rs`, #1182):

1. The masthead (sticky).
2. A breadcrumb, only when a real parent page exists (see Breadcrumbs).
3. The `h1` (the kind's plural label) with a `.page-link` beside it, and from 64rem the number of rows. The count line (`3,583 feats`) is a live region that names the kind, not "entries". It is only for a screen reader while `All` in the strip shows the same number; a list that is narrowed shows it above the rows (`191 of 3,583 feats · Show all`).
4. Notices.
5. The strip (sticky, `--strip-h`): `All`, then the values of one field with their counts. It is the strip of a book page, and the values are links, because the route is the state. Feats and creatures have their types, traits and items their categories, spell lists their levels. Up to 12 values, and the types of feats and creatures, stand with the largest first; a longer strip runs from A to Z. It is the only sticky element below the masthead. In a short view both scroll away (see Large text and Dynamic Type).
6. One row of controls: the name field (`views/name_filter.rs`), `CR` where the kind has ratings, and `Filter` (see Filter menu). The name is route state (`?name=`), and typing replaces the history entry. The rows, the letters, the count line and every count follow the name and the filters together. A name that leaves no row reads `No Combat feats match "xyz".`, with `Show all feats`, which clears both.
7. The heading of the group with its number, then the rows. Above 200 entries one group is open at a time. On a phone the heading of the open group opens a sheet with the letters. The heading of a closed group is one link to it, with a chevron at the right end.

From 64rem the strip is a column of 13 rem at the left, and the title, the controls and the rows stand beside it. The filters are menus in the row, and the letters are one line above the rows (sticky).

Classes and races have the strip too, and their rows stand under the headings of its groups (see Grouped lists). A kind whose first field is `CR` has no strip.

- **Filters.** Creatures have `CR`, `Show` (monsters or NPCs), `Size`, `Alignment` and `Subtype`. Afflictions have `Save`. A trap of two types is under both. The one haunt that prints no CR is in no rating. Items have `Price` (ten ranges; a limit belongs to the range that ends on it) and `Slot` (the 14 common slots from A to Z, then `Other slots`); an item with two slots is under both, and a quality of a weapon, armor or shield is under none. Templates have `CR` with `All changes` (`-2` to `+3`, then `Varies`); a template is under each change that it prints. A library compiled before a facet hides its filter. Every list that spans books has `Book` (`facet=book:`); the list of one book (`?source=`) has a pill instead.
- **Row.** A title and what the row is. A feat shows its type, except `General`; a creature its type and its CR; a trait its category. A phone leaves the book out, and leaves out the type while the strip shows one type; a creature then shows its size. From 64rem these are columns, and the book is the last of them. Other kinds have a muted line: the parent, when the kind has one, and the book when a title is printed in several, or the revision's book when the row shows a revision (see Repeated titles).
- **Prerequisites.** A feat shows them on a muted line of its own: one line at every width and text size, cut with an ellipsis, in the words the entry prints, or in the revision's words when a revision is in force. A visually hidden `Prerequisites:` comes before the text; the line is not part of the link's name, so a screen reader reads it once. A fold shows the line in its summary when every printing has the same prerequisites, else under each printing's link.
- **Target.** The whole row opens the entry: the title link's hit area covers the row, at least 44 px high at every width, while its focus ring and its accessible name stay those of the title. The archetype and option rows of a class page do the same.

### Spell lists

A class list (`#/spells/<class>[/<level>]`, `views/spells.rs`, #1041) is a list page with all its levels below each other, each under its heading. The title opens the list of another class. `Class page` stands beside it.

- **Strip.** It holds the levels, each with its count, and no `All`: it jumps to a level and marks the one in view. A jump is a new address, and Back returns to the place before it. The address of a level opens the list at its heading.
- **Filters.** `School`, `Save`, `Casting time`, `Book` and the name work over all levels. A level that they leave empty keeps its place in the strip, dimmed, and has no heading in the list. The count line reads `45 of 1,219 spells · Show all`, and `Show all` clears all of them.
- **Drawing.** The rows at the place in the address are drawn first and then those nearest to the reader, some in each frame (`views/list_parts.rs`). A box holds the place of the rows that are still to come, and the page does not move when they arrive.
- **Row.** An Expanded row is at most three lines: the name line, then the summary on up to two. Where the list is 44 rem or wider, the save, the school and the book stand in columns on the name line and the summary has the full width below. On a narrower list the school and the book follow the name, and the save closes the last line of the summary; it is never cut. Below 26 rem the school is short (`Transm.`, as in the spell list of Spellcasting; a screen reader gets the whole name), and a book that does not fit is left out whole. A Compact row is two lines on a phone (name and school, summary) and one (name, summary, school) where the list is 34 rem or wider, so a press always changes the rows. An unusual casting time leads the summary in weight 600; no line explains that it is 1 standard action otherwise. The title of a row looks as on a kind's list: accent text of normal weight, underlined on hover. The saving throw is named and short: `Will save`, `Reflex save, half`, and `No save` for none.
- **Rows, Compact or Expanded.** A phone has the choice in the `Filter` sheet. From 64rem it is a quiet text button beside the title, named for what a press does.

No lede, no subhead and no explanatory prose sit above the rows. The blurb that describes a category lives on its Home card. Provenance prose goes below the list.

### Repeated titles

A list folds entries into one `{title} · N publication entries` disclosure only when they are printings of one rule: the same kind, title and parent (race, class, option group, creature). Entries with different parents are separate rows whose muted line names the parent first: `{Parent} · {Book}`. A variant link names its book, adding a number when two would read the same; two links in one fold never read the same.

- **The parent.** A racial trait names its race (`Dwarf · Advanced Race Guide`), an archetype its class (`Rogue · Advanced Player's Guide`), a class option its group (`Rage power · Core Rulebook`), an affliction the creature, template or rule it belongs to (`Giant Ant · Bestiary`). An alternate racial trait starts the line with `Alternate` (`Alternate · Dwarf · Advanced Race Guide`), so standard and alternate traits of one race read apart. An entry with no parent (the 41 archetypes whose class is not stated, most creatures, spells and feats) keeps the book alone, and folds by title as before.
- **Narrowed by the parent.** When the list is narrowed by its parent (the `Race`, `Class` or `Group` menu), the parent is the menu's value and the line leaves it out: `Alternate · Advanced Race Guide`, `Core Rulebook`. When the list does not span books (`?source=`) the book is left out: `Dwarf`.
- **A fold names its parent too.** The disclosure carries the same muted `.row-source` text inside its summary, parent only (`Dwarf`, or `Alternate · Dwarf`), so two folds of one title read apart.
- **Variant links.** A link reads `{Book}`; the kind is the list's. If two links would still read the same, a final `(n)` keeps them apart. The parent never tells them apart, because the fold key holds it: every link of a fold shares it. No link names a page: no fold of the corpus has two printings in one book. A panel that is not a list of one kind (the requirements panel of a prestige class) keeps `{Book}, {Kind}`.
- **States.** The list builds its rows once the parent lookup (`relations.json`, `option-groups.json`) has resolved, and shows `Loading…` until then, so no row is built twice and an open fold, the focus and the scroll position never reset. An affliction reads the catalog and needs no wait. A library without the lookup, or one that fails to load, keeps the book alone. A parent whose book is off still names itself in plain text, with no `Inactive` Label in a list row.
- **Order.** Inside a letter group, rows sort by title, then by parent title, then by id, except that a modifier title sits after its base (#678). A title that begins with `Lesser`, `Minor`, `Improved`, `Advanced`, `Greater`, `Major`, `Mass`, `Communal`, `Superior`, `Grand`, `Masterful`, `Supreme`, `Elite`, `True` or `Legendary`, and whose rest is another row's title in the same list, follows that row in that order (`Weapon Focus`, `Weapon Focus, Mythic`, `Greater Weapon Focus`) and counts under that row's letter, in the section, its heading count and the letter bar alike. It keeps its printed title. With no base row, two or more such titles gather after the weakest (`Improved Bull Rush`, `Greater Bull Rush`, under I); a lone one (`Improved Initiative`) stays where its own title sorts. A mythic version (`X, Mythic`) follows `X`. This holds for every kind page and each book's kind groups, over the list as filtered; not for Related, backlinks, chains or search. `Extra`, `Master` and `Expert` are not modifiers. The rules and the ladder are in `docs/decisions/2026-11-24-modifier-titles-sort-after-their-base.md`.
- **Order inside a fold.** The links run in the order search gives equal results: product line, then the newest printing first (a book with no date last), then book title, then id. The summary takes the spelling of the first link's title. The fold keeps its place in the list. The requirements panel of a prestige class folds the same way.
- **Accessibility.** The row link's accessible name is the title. The muted line follows as text, so a screen reader reads `Attributes, Dwarf · Advanced Race Guide`. No `aria-label` override.
- **Phone and wide.** The muted line wraps under the title when it is long, as class-option rows do.

### Lists of rules

`Occult rituals` (`#/lists/occult-rituals`) and `Monster rules` (`#/lists/monster-rules`) are categories without a kind (#1168; `views/rule_lists.rs`). Home leads to them, and their addresses do not depend on that.

- **Head.** It is the head of a kind's list: `h1`, count line, menus, name field. Rituals have `Level` and `School`. Monster rules have `Type`: `Extraordinary (Ex)`, `Supernatural (Su)` and `Spell-Like (Sp)`. The menus are multi-selects.
- **Order.** Rituals stand under a heading for each level (`Level 4`, `16 rituals`). Monster rules run from A to Z.
- **Row.** The title, then the school or the tags (`Ex, Su`) in muted text, then what the rule does in `--ink`. That line never wraps; it ends in an ellipsis.
- **Older library.** It has no card, and the address says that the library does not have the list.

### Grouped lists

A short kind whose few groups are better seen than chosen is one list under headings. Classes are listed under Core, Base, Hybrid, Occult, Unchained, Alternate and NPC, in the order of the books (`views/categories.rs`). A heading is an `h2.letter-head` with the count of its classes; the strip filters to one group, and there are no letters. A group no active book holds shows no heading, and a class without a group is listed last under `Other`, so none is lost. Races are listed under Core races, Featured races, Uncommon races and Other races, the order of the Advanced Race Guide's race chapters. Use a filter menu instead when the groups run to dozens.

### Chain marker

A feat row carries a quiet marker when its feat leads to more than 5 other feats down its chain (the transitive "leads to" relation, each feat counted once). The marker is a small muted inline SVG (a root joined to two feats, `aria-hidden`, with a hover title) after the title, inside the row's link. A visually hidden suffix gives the row its accessible name: `Power Attack, leads to 92 feats`. The threshold is `CHAIN_MARK_MIN` in `views/browse.rs`; with it, 70 of 3,583 feats (2.0 %) are marked. The numbers come from the relations graph, read once when the page opens (`Relations::long_chains`); the rows do not wait for them. Add-ons are not chain followers and never count toward the marker or its number.

### Mythic versions in a spell list

A mythic version (`Protection from Evil, Mythic`) is a row of its own under its spell on a class list (#1168, owner). It is set in by `--space-4`, and no hairline parts it from its spell. The row shows the name, the book and the line, and it opens the page of the mythic version. A Compact row is the name alone. A filter keeps it with its spell, and no count includes it. The Spells page and the spells of a book have no such rows, because they list entries of the kind Spell.

### Feat chains

The page is a list page: `Feats` crumb, the `h1`, the count line (`171 feats start a chain`, `Loading feat chains…` while the relations load), the rows, and below them one muted note on where the links come from. No lede sits above the rows. Chain-head names use the row type (`--font-text`, weight 600).

A chain on the Feat chains page folds when its head has more than 20 feats below it, each counted once (the number of the head summary and of the chain marker). A shorter chain stays fully open. In a folding chain every feat that has dependents is a native nested `<details>`, closed by default, like the head rows: the summary is the 44 px row with the shared chevron, the title, and `N feats build on it`, with N the distinct feats below that feat; the body is the `Open the feat` link and the feat's own rows, in title order. A feat with no dependents is a plain link. A feat that two routes reach keeps a row on each, and its branch folds at each. A row under a feat that names another feat of the same chain says so on a muted line: under Dodge, Greater Spring Attack reads `Also needs Improved Spring Attack`. Only the last such feat of each route is named, and an either-or feat is not. Each step in has an indent and a rule at its left, the first step too; the indent is shorter on a phone and shorter again with large text. The rows of a branch are built when it first opens. There is no `role="tree"` and no roving tabindex: Tab, Enter and Space on the native summaries are the whole keyboard story. The chain on a feat's own page (`Prerequisite chain`) does not fold.

Opening a chain head writes `?open=<feat id>` into the address, replacing the current history entry, so Back from one of its feats returns to the open chain; closing it clears the address again. `#/feats/chains?open=<feat id>` opens that head and scrolls to it. Nested folds are not in the address.

### Search results page

**Results page controls.** Below the field is one scope row, `.search-controls`: the quick kinds (`All entries`, `Rules text`, `Spells`, `Feats`) are Filter pills in a row that scrolls sideways and never wraps, and the compact `Filters` button stays at its end. Where large text leaves the pills under 9 rem, the button takes the line below. The button is the Filter-menu shape (44 px, card radius, 1 px `--control-edge`; an `--accent` border while filters are on) and reads `Filters · N` when N filters are active. Below 56 rem it opens the filter panel in the page flow under the row (at most `50dvh` with its own scroll, no backdrop, no trap, no dialog); opening moves focus into the panel, and Escape or the button closes it and returns focus to the button. From 56 rem the panel is the sidebar and the button is hidden. The breakpoint stays at 56 rem, not the 48 rem of the filter menu's column flow, because a 16 rem sidebar next to the results needs that width; do not move it to 48 rem. There is no Search button, because results are live. The status area follows the row: a small count line and, when an inactive book holds more matches, the one-sentence hint with a `Show` or `Hide` action. The hint names the book with the most hidden matches and counts the others: `729 matches in inactive books (Inner Sea Gods and 20 others).` **Chosen publications.** While no scope pill names them, each chosen publication has a Filter pill in a `Searching in` row under the field (`Remove filter: {Book}`), and the count line ends in `in {Book}` or `in 3 publications`. They stay on after a new query and after `All entries`. The chip of a publication that is turned off reads `{Book} · Inactive`; it is listed because an active book prints its entries too. **No match.** The box offers up to four other kinds: first each kind that has an entry of exactly the typed name, then those with the most matches. It asks for the spelling only when nothing is hidden in inactive books, and it says `clear a filter` only while one is set. **Row.** A result is its title, the `Kind · Book` line (`Rule` alone for a topic page, which is in no book; the same in Quick search and in the link preview), one muted line of facts (`Evocation · Level 3`, Label role) and the excerpt. A match in the title keeps the accent color on `--mark-title-bg`. **Escape** in the field keeps the query; `Clear search` drops it. **Keyboard path.** The filters come before the results in the page, so Enter in the field (a deliberate submit, never typing) moves focus to the count line, and the next Tab reaches the first result; typing never moves focus out of the field. **Names.** A result link's accessible name is its title and the `Kind · Book` line; the excerpt is the link's description (`aria-describedby`, with the visible excerpt `aria-hidden` so the name does not repeat it). A filter chip's name is its `aria-label` (`Ultimate Equipment, 345 entries`); its visible text and count are `aria-hidden`, so a screen reader says the name once.

**Inactive matches (#806).** Show appends inactive entries after active entries for this query. Hide restores the active list. The count and filters follow the visible set. The hint counts rows, with printings folded, as the count line does. Quick search offers the same choice under its suggestions, so an active match always comes first, and returns focus to the field. It names a count only below its lookup limit (`Show 3 matches from inactive books`); at the limit the total is unknown and it reads `Show matches from inactive books`. In both places, an inactive result has a muted title and the word `Inactive` after the book name. Changing the query or leaving the search clears the choice. Opening a result leaves Manage books unchanged.

**A new filter.** A change of a filter while the reader is further down brings the start of the results back into view. A publication that is ticked moves to the head of its group and keeps the focus.

**Facet groups in the filter panel (#579).** Inside the filter panel and the sidebar, a facet group with more than four values is a multi-select filter menu (`CR: All CRs`, `Size: All sizes`, `School: All schools`; the rule is `PILL_LIMIT` in `views/search.rs`), in flow inside the panel; a group of four or fewer (Race group) stays Filter pills. The group is its button and panel with no legend above them, one button per group, full width. A list page shows one kind, so its button says `Type: All types`; the search panel can show several kinds at once, so a button whose short name another kind shares names its kind (`Creature type: All types`, `Affliction type: All types`, `Feat type`, `Item category`, `Trait category`, `Spell class`, `Archetype class`), and its rows read `Creature type Dragon, 3 creatures`. No two buttons in the panel read the same. Values of one field combine with OR, as the engine does. The panel has no scroll or `max-height` of its own here: the filter panel (below 56 rem) or the sidebar (from 56 rem) is the scroll area, so an open menu pushes the groups below it down, and its find field (above ten values) sticks to the top of that area. The rows stay one column in the 16 rem sidebar. A row reads `CR 10, 4 creatures` for a screen reader and `10` and a count on screen; the counts follow the results without rebuilding the rows, so a tick keeps focus, and a value whose count is 0 stays listed and dimmed. The route is the state (`facet=cr:10&facet=cr:11`), and a tick replaces the page's state in place. Escape closes the open menu and returns focus to its button; the next Escape closes the filter panel as before.

**Kind group.** The `Kind` group is one multi-select filter menu of the same shape (`Kind: All kinds`, `Kind: Spells`, `Kind: 2 chosen`), the first group of the panel, above Publication; the rule above does not apply to it, because it has one row for every kind. Its rows keep the order of the kinds (Rules, Spells, Feats, and so on), read `Kind Spells, 12 entries` for a screen reader, and carry the active books' totals until the first result arrives, then the live counts; a ticked kind whose count is 0 is dimmed. Above ten rows it has the `Find a kind` field. A tick goes through the same state change as a pill did, so the facets of a kind that is no longer chosen go with it. `All kinds` clears the kinds and those facets and keeps the typed text. The quick kinds row above the field stays pills.

**Book sections on the results page.** Entries come first. The matching book sections fold into one Navigation row above the entries, `Book sections · 37 matches`, a native `<details>` in page flow: 44 px, `--radius`, a 1 px `--line` border, label left and a chevron at the end that turns when it opens (never a pill, never a filter state). Its accessible name carries the count. The `<details>` owns the 1 px border and the radius, so the open list sits in one container and the entries start below it. Opening lists at most eight sections (a note says `Top 8 of 37 book sections. Refine the search to see the rest.` when there are more) and keeps focus on the row; the row folds again with Enter or Space. The open state is `sections=1` in the search URL: a toggle replaces the history entry, Back from a section returns with the row open, and a new query or filter folds it. When a query matches only book sections, they are listed open under a `Book sections · 14 matches` heading, because nothing sits below them. The same fold applies at every width.

**Class features in results (#540).** The name of a class feature that an archetype, a class option or a base class prints under its own heading (`Shattering Strike`) is a search alias of that entry. The result is the entry's row, not a second row for the feature, with no new label. Its link carries the feature's name in the anchor (`#/entry/<id>?a=Shattering%20Strike`); the entry page resolves the name to the feature's anchor from the entry it loads and opens at that head, and the results page reads no entry for it. A hit on the entry's title, or on text, opens the entry at the top as before; so does a name that the entry no longer lists. A feature-name match ranks below every entry whose title holds all the query words: `Evasion` lists the entry titled Evasion, then Improved Evasion, then the archetypes that have the feature. Headings that only structure a page (Size, Speed, Prerequisites, and the others of the closed list in `crates/corpus`) are never features. A rule's section heading is an alias too, and a Quick search row that names one (`Rule — Flaming Burst`) opens the page there. When such rows fold into one, the disclosure names the heading: `Rule — Cure · 2 publication entries`.

### Quick search

The header search icon opens Quick search. While the reader types, it lists suggestions; with an empty field it lists a Tools row, Recent searches (or the starter searches when none) and then Recently viewed. The empty-state groups are the content of the layer, not a popup, so they stay expanded and Escape closes the layer at once. Over suggestions the first Escape folds the list and puts focus in the field. The placeholder is `Search the rules`, which fits a phone beside `Cancel`. A lookup that finds nothing says so in one muted line: `No matches.`, `No matches in Traits.` or, when a book that is off holds some, `No matches in your active books.`

- **Rows.** Suggestions and recently viewed entries are plain navigation rows: the title, then a muted `Kind · Book` line, 44 px tall, with no border or pill. An affliction and a racial trait name their parent after the kind, here and on the results page: `Affliction · Pit Fiend · Pathfinder Unchained`. The Continue row reads `Continue {Book}` and puts the saved entry's title on the muted line.
- **Tools row.** While the field is empty and no scope is set, the first option is `Tools`, with the muted line `Attack routine · Dice · Spellcasting · Fractional bonuses · Encounter · Quick reference`. It is a plain row of the same form, and it opens `#/quick` (the Tools tab) like any row opens its page, replacing the layer's history entry. It sits in a group of its own with a screen-reader heading and no visible one. It is a destination, not a search: it is never saved as a recent search and never counts as a search sample in diagnostics. Typing any text hides it; so does a scope, because a scoped layer was opened from a list to search that list. Removing the scope or clearing the text brings it back.
- **Recently viewed.** It shows the stored visits whose ids still resolve through the alias map and whose book is active; a retired entry or an inactive book is hidden. The Continue row is its first row when the reader has a saved place in an active book. It opens the entry where the reader left the text, not at the top; the row does not say so. Five rows show; `Show more (N)` expands the rest with `aria-expanded`, and `Show fewer` folds it back. Each group has its own `Clear`: Recent searches clears only searches; Recently viewed clears the visits and the continue points. Each recently viewed row also has a remove button, and Delete on the highlighted row does the same. The remove buttons sit beside the listbox, not inside it (a listbox owns only options): the rows and the buttons share one grid, so a button stays level with its row, and the Continue row has none.
- **Order and keyboard.** The Tools row comes first when it shows, then Recent searches, then Recently viewed. Down and Up move through the groups in order, and Enter opens the focused row. The rows are options in a listbox per group; the field keeps focus and names every group's listbox through `aria-controls` only while the lists are shown (it is absent while the layer is closed or the suggestions are folded), while `aria-activedescendant` names the focused option. Each listbox takes its name from its heading through `aria-labelledby` alone.

### Scoped search

On a list page the header search icon opens Quick search already limited to that list. The field reads `Search feats` (or `Search Combat feats` once a facet narrows the list), and a pill under the field names the scope: `Feats` with a cross. The pill is the Filter role and wraps to as many lines as the scope needs rather than being cut (a scope of four schools takes three lines at 390 px), its whole area (at least 44 px) removes the scope, and its accessible name is `Remove scope: Feats`. Removing it searches everything and keeps the typed text. Suggestions and the results page that Enter opens use the scope.

The results page shows the same pill above its category row, with the same name and the same one-tap removal, and its count line names the scope: `12 results in Combat feats · Show all feats` (the control widens to the whole kind and keeps the text), or `18 results in Feats`. The spell hub scopes to `Search spells`. Feat chains scopes to `Search feats`. A class list scopes to its class and the chosen schools (`Search Evocation or Conjuration Wizard spells`; several values of one field read joined by "or", a class last). The level is not part of the scope (see `docs/decisions/2026-11-15-spell-hub-class-lists-and-the-school-multi-select.md`). A class-option group is a scope like any facet: `Search Rage powers`, with the pill `Rage powers` (a group label names the kind, so it takes no noun), and the results line `12 results in Rage powers · Show all class options`. A racial-trait race reads `Search Dwarf racial traits`. An affliction type reads `Search Disease afflictions`. The search filter panel offers `Group` for class options and `Race` for racial traits and `Affliction type` for afflictions. A scope is derived from the page that is open at that moment: on any other page the icon opens an unscoped Quick search.

A recent search stores the scope it ran in (the kind and any facet), not only its text. The row shows the text and a muted scope label (`grapple` and `Feats`); tapping it opens the results in that scope. The same words in another scope are another recent search. A search over everything stores no scope, and the starter searches take the scope of the page.

**The references of an entry** (#1012). The address takes one more pair, which carries an entry id: `mentions=<id>` limits the search to the entries whose text links to that entry, and `mentioned-in=<id>` to the entries that its own text links to (`#/search?kind=item&mentions=ref/feat/craft-wondrous-item`). The limit reads the stored references, never the words of a title. An address has at most one such pair (the first counts), and without it the page works as before. A legacy id resolves through the alias map.

The limit is a pill beside the pill of the kind: `Mentions Craft Wondrous Item`, `Mentioned in Domains`, with the accessible name `Remove limit: …`. While it is on, the row has no `Searching in`, because the pill says what the page lists. The field reads `Search these items`. Text, kinds, publications, facets, their counts, the spelling correction and the hint about inactive books all stay inside the limit, and no book section is in it. The limit counts as one filter: `Filters · 2`, and `Clear filters` drops it. `All entries` in the row of kinds keeps it; `All entries` in the empty state drops it. A search with this limit is not kept as a recent search.

The number on the entry is the number of results. Both fold one title of one kind into one row (`search::fold_key`). A revised feat is one row, also when only its revision holds the reference, and the filter counts include it once.

An address that gives nothing to list never shows every entry. The empty state says why in one sentence (`The entry in this link isn't in your library. …`, `No entry in your library mentions {title}.`) and offers `Search without this limit`.

Focusing a field never navigates. The scope control is never a second field in the header.

### Tools

`#/quick` (`views/quick.rs`) has one row for each tool: **Attack routine**, **Dice**, **Spellcasting**, **Fractional bonuses**, **Encounter**. The saved work of a tool stands on the right of its row, `Longsword +2`, `Cleric 3 / Wizard 4`, `BAB +6` or `CR 8`; from three casting classes on it is `3 classes`. A long value goes below the name. A tool without saved work, and one that keeps nothing, has its name alone. Under the heading `Quick reference` stands one row for each group. From 40 rem of its own width the page has the two lists side by side.

### Quick reference

`#/quick/reference` (`views/quick_reference.rs`) shows the rules that a table looks up in play, by name ([decision](docs/decisions/2026-12-24-quick-reference-shows-the-text-of-a-rule.md)).

- **Four groups** in one bar that stays in view: **Conditions** (A to Z), **Actions**, **Combat modifiers**, **Every session**. On a small phone and with large text the bar has more lines and scrolls away.
- **Names** stand in columns that read across: two on a phone, more where there is room, one with large text. A name whose rule the library does not hold is not there, and a group without names has no row on Tools.
- **The text** opens below its name across all columns, one at a time. The next names stay where they were, and the tapped name does not move. A second tap closes the text. When the name has scrolled away its words stand in a line under the groups.
- **What it says.** The text comes from the installed library, with links, tables and notes as on the page of the rule. A name that is a part of a rule shows that part. A long text shows its start and `More`. `Open the page` goes to the rule.
- **Quiet states.** `Loading…` shows only when a read takes longer than 0.4 s. A book that is off has the notice of its entry page over the text.
- The address keeps the group, the open name and `More`. All of it is one step of the history.
- There is no chip row on Home; Starred is the personal list.

### Rows and sheets of a tool

The tools share one set of parts in `views/tool.rs`, with the `tool-*` classes ([decision](docs/decisions/2026-12-24-tools-share-their-rows-and-sheets.md)). Tools, Quick reference, Attack routine, Fractional bonuses, Spellcasting and Encounter use them.

- **Rows** stand in one box with hairlines between them, at least 45 px high. The name is at the start, one muted line can stand below it, and the control or the value is at the end. A chevron says that a row opens a sheet or a page. A row that acts at once has its name in `--accent` and no chevron.
- **Controls.** A switch, a number between minus and plus that can also be typed, two to four choices in one bar (two short ones stand beside their name, and with large text a choice goes below the others), a system list for longer choices, a text field, and radio rows in a sheet. Minus and plus have no Tab stop, because the arrow keys of the number do the same.
- **What cannot be used** is one muted line with its reason, not a disabled control.
- **Sheets** come from the bottom edge on a phone and stand in the middle from 48 × 40 rem. The title and the last line keep their place while the rest scrolls, and a sheet that changes a result shows it beside its title. A sheet can open another over it. Back closes one sheet, Escape and `Done` too, and a press beside a sheet closes all of them. The focus goes back to the control that opened the sheet, or to the nearest row when that is gone, and the page does not scroll for it.
- **Forms** have `Cancel` and `Save`, and a press beside them does nothing. Back can be a mistake, so it puts a form with input away, and the notice offers `Continue` and `Discard`. `Cancel` and Escape drop the input; in Attack routine a notice then offers `Undo`. When the reader asks for another form of the same kind first, the one that was put away opens and says so in one line.
- **The notice** stands at the bottom of the view with what just happened and `Undo`. A notice that comes while a sheet is open stands over the last line of the sheet.
- **Touch.** Every control is 44 px high for a finger. The box of a number looks smaller than the area that takes the tap.
- **No descriptions.** A row name says what it is.

### Attack routine

`#/quick/attack-routine` opens from Tools: first the rolls, then `This turn`, then `Setup` ([decision](docs/decisions/2026-12-24-the-attack-routine-shows-its-rolls-first.md)).

- **Rolls.** One row for each roll with its number, its weapon, its damage and its bonus in `--font-display`, then the single or opportunity attack below a stronger line. A changed roll has the tag `changed`. A roll without a weapon has a dash, and conditions stand in lines of their own below the rolls.
- **The sum of a roll.** `To hit` and `Damage` side by side, each a total over its parts. The parts of both start at one height, also when one total or the lines below it are longer. All parts stand on lines of one height, 44 px for a finger. The name of a part links to its rule. Below them are the weapon of this roll, its use and its changes. On a phone it is a sheet with `Previous roll` and `Next roll`; in a view of 48 × 40 rem and more it stands under the rolls and the chosen roll has an accent edge.
- **Two columns** from 44 rem of the tool's own width: the rolls at the left, which stay in view, and the inputs at the right.
- **The pinned line.** In one column `.attack-bar` repeats the bonuses and the first damage under the masthead when the rolls have scrolled away. It is only for the eye and the finger. One polite live region announces a changed result after it has stood still for 0.9 s.
- **This turn** has the options that the character has, with their effect on these rolls. `Clear turn` clears them, the named attacks and every change to a single roll (its weapon, its use and what was added to it). One `Undo` brings all of it back.
- **Setup** has the weapon in each hand, the grip, the natural attacks, the character, and the rare actions in one sheet.
- **First visit.** A line that says what to add, `Add weapon`, and the values of the character. The values leave the page when the reader has entered them.
- **Weapon form** ([decision](docs/decisions/2026-12-25-the-weapon-form-starts-from-the-library.md)). Its title line shows the bonus and the damage of the weapon (`+11 · 1d8+5`), with its extra damage. A new weapon starts with one bar of two choices, `From the library` and `My own`. The library is a find field over rows with the damage and the critical, and the sheet keeps its height while the list gets shorter. A pick fills in the same rows that an own weapon has. `Critical`, `Kind`, `Extra damage` and `More` open sheets over the form. A kind that nobody stated reads `Choose` in `--accent`. A text without a result reads `Not in your books`, because the list has only the books that are on. The page of a weapon opens the same form filled in; one Back returns to that page ([decision](docs/decisions/2026-12-25-a-weapon-page-opens-the-weapon-form.md)). With two or more characters the first row of the form names the one in use.
- **Coming back.** The chosen roll and its open sum stay while the reader follows a link to a rule. A return to the app reads the saved characters again and keeps the page as it is.
- The weapons, the values, the feats, the weapon in each hand and the grip are saved on the device ([decision](docs/decisions/2026-12-24-the-attack-routine-saves-characters.md)). The turn clears on a reload. A two-handed weapon in a one-handed grip has a note below `Grip`.

**Number fields.** In every tool a tap or a Tab into an `input[type=number]` selects its value, so typing replaces it. A second tap in the same field places the caret. `views/number_fields.rs` does this for the whole app from the window; a new field needs no code.

### Dice

`#/quick/dice` opens from Tools. It is the first tool in the shared direction for tools (#1016): the result first, the inputs after it. Three classes hold what the other tools can use: `.tool-page` (the container), `.tool-head` (the link to Tools and the title, in one line from 36 rem of the tool's own width) and `.tool-result` (the result between two accent rules, as a stat block). The reasons are in the [decision](docs/decisions/2026-12-24-dice-result-on-top-with-the-last-rolls.md).

- **Upright phone.** From the top: the result, the pool, the dice in two rows, `Roll`. The tool fills the view, so `Roll` stands above the tab bar, and all of it fits 390 × 844 without scrolling. There is no list of rolls.
- **Phone held sideways** (from 36 rem of its own width, in a view of at most 30 rem in height). The link to Tools, the title, the pool and `Clear` share the first line. Below it stand the result at the left and the dice in two rows over `Roll` at the right, each half of the width. There is no list of rolls.
- **Tablet and desktop.** The same first line, then `Last rolls`, the result, and the dice over `Roll`, from left to right. Between 36 and 45 rem the list stands below the other two.
- **Nothing moves `Roll`.** On an upright phone the result takes the height that the inputs leave, so a second row of the pool grows upwards into its room. At 390 × 844 and in larger upright views this holds for 20 dice of all seven kinds. On a smaller upright view (a browser with its bars, 320 px) `Roll` starts in view and holds for a usual pool; many dice or many kinds, and large text, can make the tool grow. With columns the pool is one line of the title and moves nothing: it shows all seven kinds from 844 px, and scrolls sideways under `Clear` where it is longer. `Roll` is in view and in one place at 844 × 390, 844 × 340 and 667 × 320.
- **Targets.** 44 px and more. The one exception is a view without the height for three of them: at 667 × 320 the limit line takes its room from the two rows of dice while the pool is full.
- **Result.** Before the first roll it says `Tap a die to add it, then tap Roll.` After it, it names the dice that were rolled (`Rolled 8d6`), because the pool can change, then the total in `--font-display`, then a face tile for each die: the number on an outline from the shared icon set, smaller from 11 dice. The total of a single die is its face, so it has no tile. Total and tiles fade in over 150 ms, and appear at once with reduced motion.
- **Pool.** One button for each kind, largest first, with an accent minus: a press removes one die. `Clear` stands at its end. An empty pool says `No dice yet`. A full pool shows `20 dice maximum` above the dice. The dice in the pool have an accent edge and a count badge in the picker, which runs from d4 to d100.
- **Rolling.** A tap adds a die. A 500 ms hold, Shift+Enter or Shift+Space rolls one die and keeps the pool, also with 20 dice in it. `Roll` rolls the pool again, and is disabled while the pool is empty. A hold selects no text on this page.
- **Last rolls.** Plain rows, the newest first: the dice, then the total. It keeps ten, and it clears when the reader leaves the page. Its heading stands there before the first roll, so that nothing moves.
- **Announcements.** The result is one polite live region with the dice, the faces and the total. A second, hidden one says the pool after each change (`2d20 + d8`, `Pool empty`). The list is in no live region, so a roll is said once.
- **Out of view.** A roll scrolls its total into view when large text or a small screen has it off the screen, by the least that shows it.

Pool, result and list belong to the page and clear when the reader leaves it.

### Fractional bonuses

`#/quick/fractional-bonuses` opens from Tools: the four totals, then `Classes` with one row for each class ([decision](docs/decisions/2026-12-24-fractional-bonuses-saves-its-classes.md)).

- **The totals** are BAB, Fortitude, Reflex and Will in `--font-display` between the two accent rules. They stay in view while the page scrolls, so a press on plus shows what one more level gives. With text at 200% on a small phone they stand in two lines and scroll away. A dash stands there while no class counts.
- **A class** has its underlined name and its level between minus and plus. `Add a class` opens a sheet with a find field, the classes of the books that are on, and `Another class` for one that the library does not have. The sheet keeps its height while the list gets shorter.
- **How a class advances** is behind its name: name, base attack and the three saves, filled from the class table. A choice that differs has `The class table says Poor` below its label, and `Back to the class table` puts all of them back. On a phone it is a sheet; in a view of 48 × 40 rem and more it opens below the row.
- **A class that is not counted** says so in its row, in the accent, and its name opens the form: `Not counted: choose how it advances`. `Reading the class table…` shows only when the read takes longer than 0.4 s.
- **Sum of each class** shows the fractions, the +2 of a good save once, and the exact sums. From 44 rem of the tool's own width the page has two columns, and this table stands at the left in place of the four numbers.
- `Remove class` and `Reset` act at once and offer `Undo` until the next change. The classes are saved on the device.

### Encounter

`#/quick/encounter` opens from Tools: the result, then the party, then `Creatures` ([rules](docs/decisions/2026-12-24-encounter-rules.md), [page](docs/decisions/2026-12-25-the-encounter-page-asks-for-a-missing-cr.md)).

- **The result** is the difficulty and the CR in `--font-display`, then the XP, the share of each character and the distance to the goal, between the two accent rules. This line stays in view while the page scrolls, and its numbers keep one line down to 320 px. A press, which the chevron beside the CR announces, opens `Sum`, which shows how it comes about and links to the rules.
- **The five budgets** stand below it with their XP. The difficulty of the encounter is filled. A press makes a budget the goal, which has a ring, and a second press takes it back. Without a goal the line says the distance to the next difficulty. With 200% text on a small phone the budgets are lines and nothing is pinned.
- **The party** is two numbers on a first visit, `Characters` and `Level`. With the first creature it becomes one row, and it stays one until the reader leaves the page. `Mixed levels` and that row open the sheet with the number of characters for each level. A level that goes to 0 keeps its row until the sheet closes.
- **A creature** has its underlined name, its CR and XP, and its number between minus and plus. The highest CR stands first. Minus on the last one removes the row and offers `Undo`. The name opens the sheet with the CR, the number, the stat set and the page of the creature. A CR of the reader's own has `Printed: 3` below its label.
- **Without a CR** a row says `Not counted: choose a CR` in the accent, and the result says how many are not counted, in the place of the share.
- **`Add a creature`** opens the creature list with its name field, menus and order, as `Add creatures` ([decision](docs/decisions/2026-12-25-the-creature-list-adds-to-the-encounter.md)). With a goal it opens at the CRs that the goal still has room for, the highest first. Plus adds one, and minus and the number have their room from the start, so nothing moves. The name leads to the page of the creature. In name order each row says its CR and XP; in CR order the heading does, and with a goal it says how many fit (`CR 4 1,200 XP · fits 4×`) or how much one more is over it (`1,600 over`). A creature that prints several stat sets opens them in place. Printings of one creature do not fold, and one with a twin names its book.
- **The last line of that list** stays in view with the result and `Done`. `Done` goes back to the encounter at the place that the reader left, however many choices they made in the list.
- **A creature that is gone or off** stays and counts. A line below its CR says `Not in the library` or `Bestiary 2 is turned off`.
- **`Saved encounters`** is a row below the creatures, with their number. Its sheet has the name of the encounter on screen, a radio row for each one with its CR, XP and difficulty, then `New encounter`, `Duplicate …` and `Remove …`. An encounter without a name is called by its strongest creatures (`Spectre, 2 × Shadow, 3 more`), and a name takes the place of the heading `Creatures`. `New` stands beside the title too. All three offer `Undo`. The rows are not there on a first visit.
- **`Copy as text`** copies the name, the result, the party and one line for each creature. When the browser cannot copy, the text stands below to copy by hand.
- **`Add by CR`** is a form for a trap, a hazard or a creature of the reader's own: name, CR, number. Back puts it away, and `Cancel` and Escape offer `Undo`.
- **A sheet that changes the result** has it in its last line, beside `Done`.
- From 44 rem of the tool's own width the result and the party stand at the left and stay in view, and the creatures at the right. The encounters are saved on the device.

### Spellcasting

`#/quick/spellcasting` opens from Tools: the slots left, then the levels, then `Setup` ([decision](docs/decisions/2026-12-25-spellcasting-shows-the-slots-left.md)).

- **The slots left** are one number for each spell level in `--font-display` between the two accent rules, `4 of 5`. With several classes each has a line of its own under one row of level names. An open slot does not count as left. A press goes to the level. More than four levels stand in two lines on a phone. While the page scrolls, a short copy of the numbers stays on top, with cells of 44 px; with four classes or 200% text on a small phone it does not.
- **A level** has one row for each prepared slot, known spell and spell that takes the place of another. Several classes share a level, each under its name. The name opens the rules, and the muted line has the kind of the slot, the range and the saving throw: `Domain · Close · Will save`.
- **The button of a row** is `Cast`, `Restore` or `Prepare`, at the same place and in the same element, so that a press moves nothing and keeps the focus. `Restore all` keeps its room while nothing is spent. A spell of a class with shared slots names the higher slot that it would take, `2nd slot`, or `No slot left`; that button is `aria-disabled` and keeps the focus. `Use one`, `Restore one` and `Change` stand beside the name of the level. `Use one` spends a shared slot without a spell, for a reader who did not enter the spells of the class; Where the words have no room, they are `−` and `+`. A press that can do nothing is `aria-disabled` and keeps the focus.
- **A cure, a summons or a preferred spell** asks what it takes. On a phone the choice is a sheet; in a view of 48 × 40 rem and more it opens below the row.
- **Preparing** goes slot by slot: a press on a spell fills the slot and shows the next open one, and the last one closes the sheet. The list starts at the spellbook or the class list for the level of the slot; a domain or spirit slot starts at the spells that any class has at that level. `Leave open` skips a slot. The chevron of a spell shows its rules over the list.
- **The rules** of a spell are a sheet on a phone. In a wide view they stand beside the levels and stay there after a cast. `Open the spell page` leads to the entry, which offers `Back to Spellcasting`; the way back finds the rules open.
- **Setup** has each class, `Spontaneous casting` for each class that prepares or has such a spell from before, the spellbook, `Add a class` and `Copy, import, reset`. The form of a class takes its slots from the class table. `Slots for each level` counts them by hand.
- What an action removes or gives up comes back with `Undo` until the next change. `Restore all` has it too. A press on `Cast` or `Restore` has none, because the same button takes it back. The worksheet is saved on the device. An import and a removal keep the worksheet that they replace. The device keeps one, so they ask first when an older one would go.

### Entry page

`#/entry/<id>` is the entry page. From the top at 390 px, the shipped order is:

1. The breadcrumb (see Breadcrumbs).
2. The head: the `h1` with the star beside it, the metadata line (kind, as a link to its list, or as plain text for a rule, which no list holds; the parent where there is one, book, an add-on's `Variant of …` fragment), and the muted `.entry-facts` line where the entry has typed facts to classify it (see Class page, Parent and classification). A weapon with a damage and a critical has `Use in Attack routine` as the last line, a `.page-link`, also when its book is off. An archetype has `Combines with 33 of 62 archetypes` there.
3. Notices: a book that is turned off, a revision in force, and a collision of revisions.
4. The original-text disclosure of a revised entry.
5. On a class page, the summary card, the spell list box and the page index. On an archetype page, the card of its trades. On any entry but a creature, the page index from four headings on. On a creature that prints several stat sets, the `Stat sets` list (see Stat sets).
6. The body, ending in the footnotes group.
7. The `Sources:` line, the `Expanded in:` line, the `Other printings:` line and the Archives of Nethys line.
8. The relation panels (see Attached entries for the add-ons, and the related panels for the rest).
9. The reading footer, when the entry was opened from a book (see Books, Reading footer).
10. `Refers to` and `Mentioned in` (see Reference panels).
11. The entry footer: each distinct copyright notice, the licence sentence with `Legal and attribution`, and a closed `Provenance` disclosure.

The sections below are the parts of the page that have rules of their own.

#### Inline rule previews

A whole-entry rule link in an entry's prose can show a brief note. The note uses
the reading surface and entry typography. It shows the target title, kind,
printed book and page where known, and a complete opening sentence. Links in
lists, tables, option rows and links to a heading keep their ordinary presentation.

Mouse hover opens the note after a short pause. The pointer can move over the
note and stay there to read. Keyboard focus opens it and keeps the link focused.
Escape, leaving the link and note, scrolling, and navigation dismiss it. The
link remains the action for both keyboard and pointer, including touch and
modifier clicks. Place the note close to the link, above it when there's no
room below. If neither side fits or the link wraps across lines, keep the
ordinary link. A note on a wrapped link can leave a gap that a reader moving
the pointer slowly cannot cross.

#### Stat sets

A creature that prints several stat sets (two or more `##` sections with a `Challenge rating` row, see `docs/corpus-format.md`) shows `Stat sets` above `On this page`: an `h2.sub-head` over a `.jump-list`. Each link is a `.jump` (Navigation role, a rectangle with the card radius, 44 px) with the set's heading text and a muted `.jump-count` that reads `CR 1/2 · Small`. The rating is text, never a colour alone. A link scrolls to the set's `##` heading and moves nothing else. The list is a `nav` named by its heading. An entry with one set shows no list. The list is not a filter: it never hides a set, and it follows the entry's visible text, so a revision that replaces the body brings its own sets. The CR filter of the lists finds the creature under every set's rating.

#### Attached entries

An add-on (variant, mythic version, Stamina rules, a third-party change or revision) is its own entry from its own book. It appears only while that book is active. An inactive base never hides it. Search, lists, facets, backlinks, stars and Recent already work per entry, so an add-on needs no second filter model. There is no rule-set switch and no gated body block.

**The add-on's own page.** The metadata line ends with one link fragment: `Variant of {base}`, `Mythic version of {base}`, `Stamina rules for {base}`, `Changes {book} makes to {base}`, or `Revision of {base}`. The last appears only on the revision entry's own page. There is no `Base …` stat row; a value appears once. The kind in the line is the word of the search row (`Mythic`, `Stamina`, `Changes`) when the add-on is stored as a rule, never `Rule`; a mythic feat keeps the `Feat` link. Search rows read `Mythic · {book}`, `Stamina · {book}`, or `Changes · {book}`; a class option reads `{Group singular} · {book}`. Outside a book the page has no breadcrumb; opened from a book (`?book=`) it has the book's (see Breadcrumbs).

**The entry's own text ends with one muted `Sources:` line** when the entry has typed citations:
`Sources: Ultimate Combat p. 221; Advanced Player's Guide p. 12`. Each publication uses its
display title and links to its book page, `#/browse/book/<id>`, when the library has book pages.
`p. {page}` appears only when the citation has a page. The line sits after the body and above the
related panels. An entry without rows keeps whatever `Sources:` paragraph its body already prints,
so an unconverted entry and a converted one read the same.

**The `Expanded in:` credit line (#460)** sits directly under the `Sources:` line, in the same muted Metadata role (`.expanded-line`), and only when the entry has `expanded_in` rows: `Expanded in: Monster Summoner's Handbook p. 18`. It credits a book that expands the entry without printing it, so it is never a membership: the metadata line and the book counts do not change.
- Each credit is one `.expanded-credit`, joined by `; `. The book title links to its book page (plain text when the library has no book pages). `p. {page}` is plain text, and a credit without a page prints the title alone.
- A `via` entry turns the page number into a link to that entry, only while the entry is visible under the reader's active books. A hidden or unknown `via` entry leaves plain text; no credit ever links to a hidden entry.
- A credit from a book the reader turned off is dimmed (`data-inactive="true"`) with the `--ink-dim` colour token for its text and both links, never with opacity (an accent link under opacity measured 4.2:1 in the light theme). `--ink-dim` measures 4.76:1 in the light theme and 5.64:1 in the dark one against the page ground. The credit ends with the `Inactive` Label (`.tag`), so the state never rests on dimming alone. The title still links to the book page, as a book row on Books does.
- A revision in force does not replace the credits like it replaces citations: the base's credits stay, then the revision's own, each once.
- At 64 rem and wider the line owns the grid row `expanded` between `sources` and `aon`. With an `Archives of Nethys` line after it the line keeps the larger bottom margin that the 44 px AoN target needs.

**The `Other printings:` line (#650)** sits directly under the `Expanded in:` line (under `Sources:` when there is no credit), in the same muted Metadata role (`.printings-line`), and only when another entry is a printing of the same rule: `Other printings: Ultimate Equipment; Core Rulebook`.
- A printing is an entry with the same kind, normalized title and parent, the set that the browse folds join. Each link is the printing's book and opens that entry. The links run newest first, in the order of the folds and of search; there is no `Latest` label and no year. Two links that read alike take a last `(n)`.
- Never listed: creatures (one name, different stat blocks), a pair that a revision joins (its notice links it), and a pair whose primary book is the same.
- A printing whose books are all turned off stays, dimmed with `--ink-dim` and ending in the `Inactive` Label (`.tag`), as an inactive credit does.
- At 64 rem and wider the line owns the grid row `printings` between `expanded` and `aon`. With an `Archives of Nethys` line after it the line keeps the larger bottom margin that the 44 px AoN target needs.

**`entry-link` rows (#461)** are the cards a page uses to list other entries. After the linked title each row shows the listed entry's book once, in muted Metadata text (`.entry-link-book`, `· {book}`): its first book while that book is active, else the highest-priority active one, the rule of every list row. The book stays outside the link, so the link's name is the entry title. A row never repeats its own page's book (a topic page has none, so each of its rows shows one), and an entry the catalog does not know shows no book. A row whose books are all turned off is dimmed with `--ink-dim` and ends in the `Inactive` Label (`.tag`). The whole row stays one touch target. On a page that was opened from a book (`?book=`), a row to an entry of that book keeps the book in its address (#973).

**The base page,** after the body, in this order:

- each mythic version: an `h2` `Mythic`, the add-on's title as an `h3` link, its text expanded, then its own muted `Sources` line;
- third-party changes: an `h2` with the book title, in the same form, its own `Sources` line after the text;
- Stamina: one collapsed `details.rel-disclosure` `Stamina · {book}` with a 44 px summary, whose opened body ends with its `Sources` line;
- on a spell, `Variants`: a `.rel-list` of rows, each the title with a muted line `Bard 6, Cleric 5, Druid 6 · Core Rulebook`.

An add-on section names its own citations. A converted add-on prints its typed line after its
text; an unconverted body keeps its printed paragraph, so the section never prints a second line
for the same citation. A mythic version with no printed citation falls back to its book name.

No box, no tint and no accent rule; only the stat block has those.

**Class page.** `Class options` is a `.jump-list` of `.jump` rectangles `{Group} {count}`, each opening `#/browse/kind/class_option?facet=group:{slug}`. The list page has the H1 `Class options`, a count line, and a group filter menu that reads the group facet from the search index (`option-groups.json` gives its labels); a class `.scope-pill` appears only when a group serves several classes. Archetype rows show a muted `Replaces {items}` from `replaces`. Option rows show only `{book}`, because the group is the selected filter.

**Parent and classification.** An entry that belongs to a parent (a class option, an archetype, a racial trait) names it in the metadata line, as a link. A class option of a higher tier adds its level as plain text: `Witch major hex · Witch · From level 10 · {book}`. Typed facts that classify the entry (feat types, a trait's detail, an archetype's replaced and altered features, a one-power option's tag) form the `.entry-facts` line under it. No end panel repeats them.
- A feat reads `Feat · {book}` with its types in the facts line (`Combat`, `Combat · Teamwork`).
- A trait reads `{Category} trait · {book}`; the kind link opens the Traits list filtered to that category. The trait's detail (`Half-Elf`) is its facts line. A trait with no category keeps `Trait`.
- A racial trait reads `Alternate racial trait` or `Standard racial trait` (a link to the Racial traits list), then its race as a link, then the book. A race whose book is off keeps its link and ends with the `Inactive` Label.
- An archetype reads `Archetype · {Class}`, one link per class, then the book. It has no facts line: its card says what it replaces and alters (see Archetype page).

**A revision in force.** A `.notice` reads `Revised by {book}. Changed: {fields}.`, or `Removed by {book}.` / `Merged by {book}.` followed by the printed sentence. Each changed field row carries the Label `changed` (plain muted `.tag`, never accent or bold), then a collapsed `details.rel-disclosure` `Original text · {book}` with a 44 px summary; its body ends with the base's own `Sources` line. The page's `Sources` line follows the revision's text: a revision with typed rows replaces the base citation, and a revision with none keeps the base's rows. A removed or merged page shows the revision's citation under the printed sentence. A list row adds the revision's book as its muted line. Removed feats leave the list, and one prose line under it states the count. When two or more revisions are in force the page shows the original plus `Revised by` and a `.rel-list`; there is no substitution and no last-writer-wins. A removed or merged feat is not in force: its page has no `Requirements`, and the line `The rules below apply only to the original feat.` (`.hint`) stands above its add-on sections when it has any (#985).

**Lists and chains.** A mythic feat is its own row sorting right after its base (`Dodge`, `Dodge, Mythic`); there is no `+ Mythic` row tag. The `Leads to` panel and the chain marker ignore add-ons. Under a revision, the chain shows the revision's prerequisites with a revised notice. The chain-marker figures are measured again when the corpus gains add-ons.

**Never:** pills (the `.scope-pill` stays the only one here), cards, coloured borders, row tags, inline diff colours, or an activation control on an entry.

**Owner decisions.** A collapsed Stamina row is enough, with no switch. Druid animal companions are class options. Mythic spells become add-on entries in slice 3 of #250.

#### Footnotes

A footnote is never rules text, so it must not look like it (#507). On an entry page the notes leave the flow of the text and sit in one quiet group at the end of the body, `aside.notes` (a complementary landmark named by its `Notes` heading). The corpus keeps a note as a level-six heading with a `footnote-` anchor plus the one paragraph after it; `views/footnotes.rs` classifies that pair from the typed nodes, so the serialized body does not change. Only that paragraph belongs to the note: a monster's note sits inside its stat block, and the lines after it stay in the body.

- **Group.** A hairline `--line` rule above it, then an `h2.notes-title` in small uppercase muted type (`--step--2`, weight 600). The group is always open: a disclosure would hide text that readers look for after they follow a marker. It is the last child of `.rich`, never in the page index (which lists sections only), and it has no card, fill or accent border, so it never competes with a stat block or a quote.
- **Type.** Notes use `--step--1` in `--ink-muted` with a `1.5` line height, below the `1.0625rem` rules text. Sizes are rem, so they scale with Dynamic Type. The label (`1`, `B`) is `--ink-dim`, weight 600, tabular, in a fixed column; a screen reader hears `Note 1`. The note's DOM id is the id its heading would have had (`h-footnote-1`), so an old link to `#footnote-1` still lands on it.
- **Markers.** A marker (`^1^`, the `^B^` after a monster's bonus feat) in a paragraph becomes `sup.fn-ref`, a quiet annotation and not part of the word before it (#517): `max(0.7em, 0.6875rem)`, so smaller than the text with a floor for small stat lines; `--ink-muted`, the colour of the notes; weight 400 and no underline, so it never reads as a bold or accented part of a feat name. It is a link to its note. Hover and keyboard focus bring back `--accent` and an underline, and the focus ring stays. The accessible name says what the mark is: `Note 1`, and `Bonus feat, note B` for a `B` whose note reads `Bonus feat.` (the note decides, because other books use `B` for other things). The same treatment applies to every marker, number or letter, linked in the corpus or not, because a footnote mark is one kind of thing. The hit area is an invisible `::after`, so it takes no space: about 29 px tall and as wide as the comma after it. It grows up, down and to the right, never left onto the feat name, and on a touch screen (`pointer: coarse`) it is about 36 px tall. A linked marker follows its explicit anchor. A bare marker links to the first note with its label that follows it, or to the last one before it. A number straight after a digit (`10^2^`) is an exponent, not a marker. A marker in a table cell or a stat row is the same link (#534): the same size, colour, name and back link, and the note lists its back links in the order the page renders in. A marker that cites no note of the entry, such as an exponent, stays a plain superscript. A way back to a marker inside a closed disclosure (the spell columns of a class progression) opens the disclosure first.
- **Way back.** Each note ends with one icon-only link per marker that cites it (`Back to note 1 in the text`). The icon is small and the hit area reaches 44 px through `::after`, so a note stays compact. A note whose marker is missing from the text (a common case) shows its label and text and no way back.
- **Never.** Do not render a note as a heading, in rules-text size or colour, or inside a stat block. Do not put `h6` footnote headings in the contents. Do not size the group with `px`.

#### Class progression table

A class's progression table (a header row that starts `Level` and has `Base Attack Bonus`) reads
as two parts on every width. The core table (`.progression-table`) holds every column except the
spell columns: Level is pinned (`position: sticky`, opaque in both themes, a 1 px edge and a short
shadow on its right), and it never wraps. An iterative attack bonus (`+11/+6/+1`) breaks after
each slash. At 390 px Level, Base Attack Bonus, the saves and Special fit with no sideways scroll;
Special wraps. A class with extra printed columns (Monk) scrolls sideways; the right edge shows a
strong shadow that the scroll position removes at the end, built with CSS only. The spell columns of a
class page are in the Spell Table. A rule that reprints a class keeps them in a native
`details.progression-spells` below the core table, closed by default. Do not hide a stat column in a
disclosure on any other table.

Both parts repeat the column names above every fifth level (`tr.head-again`, muted `--surface-2`),
because a table of 20 levels is taller than a phone and its header row cannot stick
(`docs/decisions/2026-12-23-tables-keep-their-names-in-view.md`). The repeats are for the eye: the row
is `aria-hidden` and its words are generated, so Find in page, a copy and a screen reader meet each name
once. They are not printed.

#### Spell Table

Every class with spell columns has the part `Spell Table` right after its class table (#1159, decision
`docs/decisions/2026-12-25-the-spell-table-is-its-own-control.md`; `views/spell_table.rs`). It holds the
spells per day and the spells known or prepared. The index names it `Spell table`, and its address is
`?s=spell-table`. It has no fold and no help text.

- **The strip is the head of the table.** It shows the chosen level (`Level 7`, in the accent), the spell
  levels, and a 44 px line of numbers for each table: `Per day`, and `Known` or `Prepared`. It sticks under
  the index bar while the table scrolls. A view under 36rem high, and large text, leave no room for it, and
  then it scrolls away with the page. The table then repeats the column names above every fifth level.
- **A name in the strip shows its table** and is filled with the accent while it does. A class with one table
  has the name as plain text.
- **A row sets the level.** A row is 2rem high, less than the 44 px of other controls: a wrong tap costs one
  more tap. The level name in the accent is the button. The chosen row has an accent tint and a 3 px accent
  bar. One level takes Tab, and the arrow keys, Home and End move the choice. A screen reader hears the
  numbers of the new level.
- **Nothing moves on a tap.** Both tables have the same columns and rows. A column that one of them lacks is
  empty there.
- **The page starts at the 1st level on each visit.** The level is not stored, and it does not come from the
  Spellcasting tool.
- **From 64rem two tables stand side by side** under `Spells per day` and `Spells known`, without the strip.
  The marked row runs across both.
- **A prestige class** has its printed columns there (`+1 level of existing class`) and no control.
- **The line to Table 1–3** (`Bonus spells for a high Charisma: Table 1–3`, #1160) stands below the table.
- Find in page searches the table that is not shown, and shows it for a match. Print has both tables.

#### Rules tables

Any other table takes the width of its box and wraps its text. A value of up to 12 characters stays on one
line, prose keeps at least 11 rem, and the table scrolls sideways inside its own box only when it still
does not fit. Its first column names the rows, so it is pinned (opaque, at most 45% of the box, a 1 px edge)
unless one of its cells spans rows.

#### Relationship sections

Relationship panels are sections, not cards: an `h2` at `--step-1`, hairline or chip rows, a muted hint under the heading when the relation needs one. They follow the add-on sections in the same stack and the same unboxed form. A feat's `Requirements` lists the feats it names; the printed prerequisite line stays in the body and appears once. A feat whose body prints no `Prerequisites` line keeps `As printed:` in the panel, so no text is lost, and a feat that names no active feat and prints its line in the body has no panel. A prestige class has `Feats and skills in the requirements`, chips that link what its `Requirements` section names; the section itself stays in the body and is not printed again, and a class that names nothing has no panel.

A count beside a panel heading is Label text inside the heading (`Leads to 61`), so the heading's accessible name keeps it. A relationship list (`Leads to`, `Alternate racial traits`) shows 8 rows, then a `Show all {N}` disclosure; `Alternate racial traits` caps each of its groups.

**Race pages** (#985, #1104). The end panel, `Alternate racial traits {N}`, is the list that the cart is filled from: one list, each row the trait's name over a muted line with what it replaces and its book. See Race page. A race without a cart keeps the older panel: one group per book, and a link in each row.

#### Reference panels

`Refers to` holds what the text of an entry links to, and `Mentioned in` holds the entries whose text links to it (#1012). Each is a `details.ref-fold` with a 2 px accent rule above it, the name in `--font-display` and the count as Label text. From 64 rem both stand open in the side panel, which has no box: a hairline at its left parts it from the text. Below that, and at every width on a class, prestige-class or race page and on any page with an index, they are closed rows at the end of the page. A panel with nothing to show is absent, and so is `Mentioned in` with a library that has no reverse index.

- **A line for each kind** (`.ref-line`). The kind in weight 700, then the names as links, A to Z, in one running line: `Feats Craft Poppet, Demon Grafter`. The books are left out. The kinds keep the order of the Kind filter. For a screen reader the names are a list that the kind names.
- **Tap targets.** The names are inline links in a running line, so they are the exception to the 44 px target: the lines are 34 px apart (2.125 rem), and each name is a box as high as its line, so the boxes of two lines never overlap. A comma and a gap of 0.5 em divide two names. The panel headings and the rows of long kinds keep 44 px. With a fine pointer the lines are 1.95 em apart. A small gap parts one kind from the next. In the side panel the names are `--step--1`. A name stays in one piece and breaks only when it is wider than the column.
- **A long kind** (more than 12 names, `linked::LISTED`) is one row after the lines, the longest first: the kind in weight 600, its count and a chevron, 44 px high (`.ref-more`). It is a link to the results page with that limit (see The references of an entry, under Scoped search). It does not unfold in place. Its accessible name keeps the visible words first and adds the direction: `Items 2,625, search the entries that mention this one`, or `… that this one refers to`.
- **A title that several entries of the kind have** counts once, as on the results page, and shows how many it stands for: `Overview (2)`. It opens the results page with the title as the text, a text search inside the limit, so other references that hold the same words can follow.
- **Sections of this page** is the last line, when another entry links to a heading of this one. It lists each such heading once, as a link to it.
- **What counts.** Only entries of active books, with a revision and its base as one. The entry itself, and the parts and archetypes that its relation panels list, are left out.

#### Stat block

Printed statistics read as in the books: run-in lines between two accent rules, and a strip with the values used in play that closes the block (#1013, #911, [decision](docs/decisions/2026-12-24-statistics-as-printed-with-a-strip.md)). `crates/schema/src/stat_layout.rs` decides the lines and the strip; `rich.rs` draws them in that order.

- **Lines** (`dl.stat-lines`, `.stat-row`). A bold label, then the value, with a hanging indent of 1 rem. Values that the books print on one line share one, with `;` between them (`Aura faint abjuration; CL 5th`). A label that no rule knows is a line of its own: after the known lines, and on a creature in the section of the known row before it (in Defense, before the line that starts with DR). Words that read without a label (`Neutral Large magical beast`) keep the label for a screen reader (`.sr-only`).
- **Strip** (`dl.stat-strip`, `.stat-cell`). A muted label over the value in `--font-display`, with hairline `--line` edges and no fill. Words in brackets at the end of a value and `see text` stand under it in small muted type (`.stat-under`). A value of more than 60 characters, and the target, area or effect of a spell, takes a whole row in text type. A value that is only a dash is no cell but a line (`Range -`), and a block with only such values has no strip. The vitals and the six scores of a creature keep their places, so a missing score is a dash there.
- **Colour.** Accent belongs to the two rules, links, and the section headings of a creature: Defense, Offense and Statistics, and every other heading that the corpus stored at level 3 on such a page (Description, Habitat, Advancement). On a page whose block has `.stat-section` names, the headings after the block name abilities and keep the look of any heading. Labels in the strip are `--ink-muted`; labels of lines are `--ink`.
- **Which values.** Spells: casting time, range, duration, saving throw with spell resistance under it, then the target, area or effect. Afflictions: save, onset, frequency, cure. Drugs: Fortitude DC, damage, addiction. Traps: Perception, Disable Device, trigger, reset. Haunts: hp, trigger, reset, then notice. Weapons: damage, critical, range. Creatures: see below. Any other block has lines only. The effect of an affliction or a trap stands under the lower rule.
- **Width.** The block is a container. The strip has two columns, up to four from 34 rem of its own width, and one below 17 rem (very large text). Below 20 rem its values are one step smaller.
- **Words.** The values are the printed words, never shortened. Only the case of a first letter follows its place in the line, a creature's bare distance (`Space 10`) gets its printed `ft.` back, and a label that the corpus writes in two ways has one form (`Armor class` and `AC` are `AC`).
- **No empty section.** When every row under a heading stands in the strip (the Defense of an NPC without armor or resistances), the heading is not drawn and not listed in the page index or under `On this page`. Its address stays.
- **Proof.** `cargo xtask stat-blocks` fails when a word, link or raised mark of a row is lost, drawn twice or drawn under the label of another row, and when a heading stays without its text; `cargo xtask content` runs it. It does not see order, punctuation or the drawing itself (`stat_layout::faults` has the full list).

**Creatures and NPCs.** The top block holds CR and XP, what the creature is, senses with Perception, and aura. Its strip has armor class with touch and flat-footed, hit points with Hit Dice, initiative and the three saves: one row from 34 rem, two rows of three below. A note on the saves takes a whole row under them. Defense, Offense, Statistics and Ecology follow as lines under accent headings, outside the two accent rules. A hairline stands above each heading, but not above the first one after the lower accent rule, which divides already; a creature whose statistics the corpus keeps in one block gets the same section names as text (`.stat-section`), which are no headings and have no anchor. The ability scores are a strip of six, and a missing score is a dash. A spell list has one line for each level or use. Each stat set has its own strip; a creature without an armor class has none.

**Notes on a line.** On a creature, a label is a button (`.term`) when its line has a term with a short text ([decision](docs/decisions/2026-12-25-a-stat-line-explains-its-terms.md)). A press opens one note with every such term of the line.

- **What gets a note.** Universal monster rules, spells, feats, the creature's own abilities, and the values AC, space and reach, CMB and critical range. A name that no entry or more than one entry has gets no text. A line without a text keeps a plain label. Only creatures have notes.
- **Mark.** A dotted underline in `--control-edge`, in `--accent` under a pointer and while the note is open. A solid underline stays the sign of a link, and the words of the line get no new links. Paper shows no mark.
- **Note** (`.term-note`). The surface, border and shadow of the link preview, at most 30 rem wide and 480 px high, with its own scroll. A row has the name as a link to the entry, the book with its page, and one sentence. An ability of the creature says `Below` and leads down the page. A term without a sentence is its name alone.
- **Behaviour.** A second press, a press elsewhere or Escape closes it. The focus stays on the label, and Tab goes into the note. It opens under the line, or above it when there is more room, and moves with the page. Nothing on the page moves.
- **Press area.** It reaches past the word; in the strip it is the whole cell, under any link in it.

#### Class summary card

A class page opens with `section.class-card.stat-block`, directly under the metadata line: a stat block
that starts with its strip. The strip (`.strip-class`) has Hit Die, Attack (`+1`, `+¾` or `+½`), Good saves
(`Fort, Will`) and Skill ranks (`2 + Int`), in one row, and in two rows when the card is under 17rem wide.
A screen reader hears the attack bonus as `+3/4 per level`. The lines follow: Class skills, Alignment,
Starting wealth, Spellcasting. Class skills are one run of text: each ability in the muted ink, then its
skills. A value appears only when it is reliable. The card replaces the printed bold-label paragraphs it
shows; it does not repeat them.

On a class or prestige-class page the reference panels are closed rows at the page end, on every
width (see Reference panels).

#### Spell list box

A class with a spell list has `nav.spell-box` under the card (#1082): one box with a hairline between its
cells. The first cell reads `Spell list` over the number of spells and opens the list. Each spell level has a
cell, a numeral over a count, that opens that level. More than four levels take two rows on a phone, and
the first cell fills the space that is left; from 40rem of its own width the box is one row. A class that casts
from the list of another class has the box of that list, with its name (`Sorcerer spell list`). `?s=spells`
opens the page at the box. A class without spells has no box.

#### Page index

A long page whose text has parts and features has an index (`views/page_index.rs`; a class page since #1083,
decision `docs/decisions/2026-12-25-class-page-is-the-printed-page-with-an-index.md`). It is one
`nav[aria-label="Sections"]` with a link for the top of the page, each part and, one step in, each feature.
A feature has its ability tag in muted italics and its level at the right; a part that lists items has their
number there (`95 + 43` for two groups of options). The last row can lead out of the page, in the accent and
with a chevron: `Spell list 650`.

- **Below 64rem: a bar and a panel.** The bar is one 44 px button on an opaque `--bg` that runs to the page
  gutters, with a short fade under its edge. It sticks at `--pinned-top` and names the place on screen on
  one line, `Class features › Channel Energy (Su)`. Where both do not fit, the part is cut first; where it
  would keep only a few letters, the feature stands alone. A screen reader hears both. A tap opens the list
  from the bar to the bottom navigation, with the current row in view and in focus. Rows are 44 px with a
  hairline, and all have the inset of the current one, so no text moves with the mark. A choice,
  Escape and a tap beside the list close it; after the last two the focus returns to the button.
- **From 64rem: a column** of 17rem, or 28 % of the page when that is less, at the left of the text on its whole
  length. It sticks and scrolls by itself. There is no bar. The breadcrumb and the head of the entry stand
  above both columns, and the star stands at the right edge of the text.
- **The current row** is accent text on a tint of the accent with a 3 px accent bar at its left, and has
  `aria-current="true"`. It is the place in view: it follows scrolling, and scrolling changes no address,
  history entry or focus and announces nothing. A chosen row is marked at once and stays marked until the
  reader scrolls away from it. The list does not scroll by itself while a pointer is on it.
- **A row is a link.** It moves the page to its place and the focus to the heading there. A part with a fixed
  name has the address `?s=requirements`, `?s=table`, `?s=spell-table`, `?s=features`, `?s=options`, `?s=archetypes` or
  `?s=favored-class-bonuses`; any other heading has `?a=<anchor>`. Each jump is a history entry. The page is
  not built again, and the filters of its lists stay.
- **The page stays one document,** so Find in page and a screen reader's heading list reach every part.
- **Which pages.** Every kind of entry has the index from four headings on (#1185). The headings of the
  shallowest level are parts, and every deeper one stands one step in; a listed feature has its level. A list
  of more than 80 headings leaves out its deepest heading level, and the next one, until it fits (Effect
  Words: 44 rows, not 225); it never leaves out so much that fewer than four headings stay, and a heading
  that is left out keeps its address. A creature has no index and keeps `On this page`. A class or race page
  with fewer than three rows has none.
- **`Refers to` and `Mentioned in`** are closed rows at the end of a page with an index, at every width.

A prestige class prints each feature as a paragraph that starts with a bold name. That paragraph is the place
of the feature's row, and the text keeps its look (#1122, decision
`docs/decisions/2026-12-25-prestige-class-features-are-bold-names.md`).

On a class page `Class table` starts at the heading above the class progression table, `Spell table` right
after that table, and `Class features` at
the `Class Features` heading after it, or at the first paragraph after the table when the page has one
heading for both (#918). The section of the favored class options links the Advanced Race
Guide for the general rules and lists the races that print an option for the class (#942; decision
`docs/decisions/2026-12-24-class-pages-list-favored-class-options.md`): one row per race in name
order, the race's name as the row's heading and as a link to that option on the race page, then the
printed text. One line counts the rows, and one more counts the races left out because their books
are off. A class that no race names keeps its directions to the Races list.

#### Archetype page

An archetype page (#1185, decision
`docs/decisions/2026-12-26-archetype-pages-show-their-trades-and-long-entries-an-index.md`) has two things
between its title and its text.

- **`Combines with 33 of 62 archetypes ›`** (`.combines`, a page link as the last line of the head). It opens the
  archetype list of the class, or of the familiar or animal companion, with this archetype chosen. The numbers
  are the count line of that list, in the active books. `none of 55` stands for zero. Archetypes that the data
  cannot place follow in the muted ink: `3 not checked`. For an archetype that cannot be placed itself the line
  is `Combinations not checked`. There is no line while the archetype's own book is off, and none for the
  archetypes of a prestige class, whose page has no such list.
- **Card** (`section.trade-card.stat-block`, the two accent rules of the race card). A row for each feature that
  states a trade: its level, its name, and in the muted ink `replaces Evasion`, `alters Detect good`, or `altered`
  when the feature changes the one it shares its name with. The name jumps to the text, and its target is the
  whole row. Trades that name no feature stand first, in one text over both columns. The rows go by level, and in
  the order of the text inside a level. A trade that two features state is in the row of each. Below 15rem of
  room (large text) the words go under the name. An archetype without recorded trades has no card.

#### Race page

A race page is the printed page with a card and the page index (#1084, decision
`docs/decisions/2026-12-25-race-page-is-the-printed-page-with-an-index.md`).

- **Card** (`section.race-card.stat-block`, the frame of the class card). The strip has the six ability
  scores, with a dash in the quiet ink where the race changes nothing; a choice stands in one cell
  (`Ability scores +2 to one ability score`). Lines follow: `Size Medium; Speed 30 ft.`, `Type humanoid
  (elf); Vision low-light vision`, `Languages Common, Elven; bonus Celestial, …`, and `Traits`, a link to
  each standard trait that the lines above do not say in full. A value that the page prints in no known
  sentence is left out (`race_summary.rs`). The text keeps every trait.
- **Text.** Each standard trait is a feature head (see below) over its text, also in a core race, where
  the name links the trait's own entry. The heading of the ability scores is `Ability Scores`, and the printed line stays.
- **Index.** The parts in the order of the text, with their traits, subtypes and other subheadings one
  step in. `Favored class options` has its number of classes and no row for each class. The last row,
  `Alternate traits {N}`, leads to the end panel.
- **Way to the alternates.** A standard trait with alternates ends its head with `24 alternates ›` (`.alt-link`,
  44 px high, in the accent). It goes to the list, narrowed to this trait.
- **List** (`.alt-list`). A `Replaces` filter menu, then rows. A row is a `details`: a tap on it opens the
  text in place. Its button stands beside the name: `Add` (accent line), `Added` with a check (filled), or
  `Swap` (neutral line), and then the row names what goes in ink: `In place of Arcane Focus`. A trait whose
  condition the race cannot meet has `Needs …` and no button. Below 17rem the button goes under the name.
- **With picks.** A line in the accent stands over the card: `With 2 alternate traits` and `Show as printed`.
  A replaced trait keeps its name, struck out, and the new trait stands under it with its book and a remove
  button. A name that comes from a pick is in the accent, semibold, in the card and in the index.

#### Cart

What the reader picked on a page, in one box that stays in view (`views/cart.rs`, decision
`docs/decisions/2026-12-26-alternate-racial-traits-in-a-cart.md`). It is named for its page: `Your elf`.
Without a pick there is none.

- **Below 64rem** a bar over the tab bar (`--surface`, 2 px accent rule, 48 px high): the title in
  `--font-display`, the number in a filled badge, the names in one cut line, a chevron. It opens upward to
  at most two thirds of the view. In a view under 14 lines it stands in the page and not over it.
- **From 64rem** a box with an accent line above the page's index, always open. Cart and index share the
  height of the column, and each scrolls alone.
- **Rows:** the pick in the accent over what it replaces, and a 44 px remove button. A pick that does not
  count now is muted and gives the reason. On a phone `Still standard` follows, one row for each part with
  nothing picked, with the number of choices. The actions are last.
- **A change that takes something away** shows one line with `Undo` at the top of the cart, until the next
  change. Whatever was tapped keeps its place in the view.

#### Archetype list

A class page lists its archetypes in the Archetypes section, right under the `Archetypes` heading and
before the section's introduction (#170, part D; decision
`docs/decisions/2026-11-22-archetype-list-and-compatibility.md`). It replaces the printed blurbs
(name, `Class:`, `Modifies or Replaces:`, `Description:` for each archetype) and the `Archetypes by
Feature` matrix, and the `Archetypes` panel that used to close the page. The introduction stays.

The page of the familiar and the page of the animal companion have the same list (#1064), with the same
address (`?s=archetypes`). They are rules and not classes: they have no card and no index, and the texts of
the list say `feature` where a class page says `class feature`.

- **Row.** `li.arch-row` of the browse list: the archetype's name as a link to its own page, the book
  as a muted `.row-source` at the right, and under them one muted line, `Replaces Arcane bond,
  Cantrips`, with `Alters …` after a `·` when the archetype alters features. The line carries the
  printed names. A row opens the archetype and shows no text inline. The list is one column at every
  width; the rows keep the browse list's target (44 px on a touch screen).
- **Note.** With an archetype chosen under `Combine with`, a row that also changes the class skills or
  the skill ranks stays in the list and carries a note as its last line (`.arch-note`, small, in the
  text colour): `Both change class skills. By the official FAQ they do not stack; a GM may allow it.`
  (`skill ranks`, or `class skills and skill ranks`). Two archetypes that change the alignment fit
  without a note, because a character can meet both. Every other shared trade is a conflict, saving
  throws and base attack bonus too (decision `docs/decisions/2026-12-23-class-statistics-in-trades.md`).
- **Count line.** `31 archetypes`, or `12 of 31 archetypes · Show all` once a choice narrows it, or
  `12 of 31 archetypes, 3 with a note · Show all` when shown rows carry a note. The total
  leaves the chosen archetype out. It is a live region, and `Show all` is a `.count-action` button that
  clears both choices and moves focus to the first menu button, because the pressed button goes away
  with the choice.
- **Two filter menus**, the shared ones of "Filter menu" (`views/filter_menu.rs`), unchanged in form:
  `Keep: Any feature` (the multi-select menu: checkbox rows, each with how many archetypes touch the
  feature, a find field above ten rows; the list leaves the archetypes that change any chosen
  feature) and `Combine with: Any archetype` (the single-choice menu: a link row per archetype with
  how many others it fits, the ones with a note included, a find field above ten archetypes; the list
  leaves the archetypes that do not conflict with it, and not the chosen one). Both together narrow
  further. Choosing an archetype closes its panel and returns focus to the button.
- **State is route state**, as on every list page: `?keep=<anchor>` (once per feature, in the order
  chosen) and `?with=<archetype id>` beside `a`, `book` and `s`. A choice is a history entry, Back
  undoes it, a shared link opens filtered, and the page is not rebuilt for it (the frame leaves scroll
  and focus alone). A row of the page index keeps the choices.
- **Trades only.** Compatibility is worked out from the trades recorded for each archetype and from
  nothing else, not from the printed matrix or the text; while a choice is active a hint under the
  count line says so. The gaps in the data are tracked in phynics/cast-iron-data#173.
- **Not checked.** A row whose trades the data cannot place (a trade that names no class feature, or
  no trades row) is never counted as compatible. While a choice is active it is listed apart under a
  `Not checked` heading with a hint that says what is missing, never among the compatible rows. When the
  chosen archetype cannot be checked, nothing is compatible: every other row stands under `Not checked`.

#### Options section

A base class that has at least one option group (rogue talents, domains, hexes; `option-groups.json`, a
group belongs to the classes in its `classes`) has an Options row in the page index and a section of
its own, between Features and Archetypes: the page draws it before the `Archetypes` heading (at the end of
the body when a class has none). It lists the selectable abilities of the class, so the Features text keeps
the rule and the list holds the 234 rogue talents (#739; decision
`docs/decisions/2026-11-27-class-options-section.md`). A prestige class has none.

- **Head.** An `h2` named `Options` with `data-class-section="options"`, in the look of the other
  stops' headings. No lede: the chips and the list are the section.
- **Chips.** One per group of the class, in `nav[aria-label="Option groups"]`: the group's label and its
  count in the reader's active books, in the Navigation form (`.jump`, a rectangle of the card radius,
  never a pill). The chip that is shown is filled with `--accent` and marked `aria-current="true"`, the
  form of the page index. The row is one line that scrolls sideways at 390 px (`.opt-chips`); the page
  itself never does. The row scrolls to the chip that is shown when a link opens a group further along. A group with no option in the active books has no chip. A group of a higher tier
  (`level` in `option-groups.json`: advanced rogue talents, major and grand hexes) comes after the
  groups without a level, from the lowest level, so the first chip is never a tier while the class has
  another group (#993; decision `docs/decisions/2026-12-23-option-groups-with-a-level.md`).
- **List.** The form of the archetype list, one column at every width: a find field (`Filter this list
  by name`), a filter row, a count line and `li.arch-row.opt-row` rows. A tier has the line
  `From level 10` above the find field (`p.hint.opt-level`); its rows do not repeat it.
  - *Filters.* `Book: All books` (the single-choice menu of "Filter menu", a find field above ten books;
    the count of each book is under the other filters). `Level: All levels` appears only for a group
    whose options print two or more distinct levels (the Kineticist's wild talents print `Level:`); a
    group with one level, or none, has no menu, because a single uniform level is nothing to filter, and
    no level is ever worked out.
  - *Count line.* `234 rogue talents`, or `12 of 234 rogue talents · Show all` once a filter narrows it
    (a live region). `Show all` clears the name, book and level and keeps the group.
  - *Row.* The option's name as the link (display serif, bold), its ability tag beside the link in italics and
    the muted colour when the printed text gives one (`(Ex)`, `(Su)`, `(Sp)`, `(Ex or Su)`), and at the
    right the `Level N` it prints, or else a short prerequisite (24 characters or fewer, such as
    `9th-level magus`); a longer prerequisite goes on the muted line. Under them one muted line names
    the book (`Core Rulebook`), with `· Prerequisite: …` after it when the prerequisite did not fit at
    the right. The library has no typed level, prerequisite or tag for a class option: the row reads them
    from the printed body (a bold name, a `Level:` row, a `Prereq:` row), and shows nothing for what the
    text does not print. The tag counts only when the first line of the body is the option's own name.
  - *Empty and loading.* `Loading rogue talents…` while the one or two shards that hold the group are
    read; `No rogue talents match "xyz".` (or `match those choices.`) with `Show all`; a hint when the
    shards cannot be read.
- **State is route state**: `?s=options&group=<slug>&find=<text>&source=<book id>&level=<n>`. `group`
  names the chip (none or an unknown slug is the class's first group); a chip resets the three filters.
  A chip or a menu choice is a history entry, Back undoes it, typing replaces the entry, and the page is
  not rebuilt (the frame leaves scroll and focus alone for a choice, also the first one from an address
  that names no stop). The link row below scrolls to the section itself, and a row of the page index is a
  section jump that keeps the choices. The archetype list's `?keep=` and `?with=` keep their meaning and
  ride along.
- **Late rows hold the page.** The rows of a group are read from their shards after the page has
  rendered, so for a moment the section is one `Loading …` line. When they arrive and the section
  lies wholly above the top of the view (below the sticky bar), the page is scrolled by the distance
  that the element after the section moved, so whatever a jump or the reader has put in view stays
  where it is: a stop, a heading anchor below the section, a quick jump to Archetypes before the rows
  arrive. A reader who has scrolled on keeps their place and is not sent back to the jump's target; a
  reader at or above the section is not moved. The page does not wait for the shard: the title, the
  text and the jump never depend on it.
- **Link row.** The class feature that grants a choice from a group ends with `p.opt-link`: a
  `.page-link` (accent text, chevron) such as `Rogue talents · 234 ›` that opens the section with that
  group chosen. A feature is matched to a group by name: the printed heading (or the bold name that
  opens a paragraph) with its ability tag, a trailing colon and any possessive `'s` removed, compared
  without regard to case with the group's label or singular, each also without the leading words that
  only name the class (`Witch hex` is `Hex`). A heading's row goes after all the text under it; a bold
  name's row goes right after its paragraph. It reads the printed names, so it is the same on an
  imported body and on a converted one. A group that no feature names has a chip and no row. A group
  whose corpus entry sets `feature` (the explicit `{#anchor}` of a class heading, #754) goes under that
  heading instead, and is not matched by name; when the page has no such heading it gets no row.

#### Heading levels in an entry body (#12, L3)

The corpus stores the levels of the printed text, so a body can start at `###` under the page's `h1`. `crates/web/src/outline.rs` maps them when `views/rich.rs` renders a body: the shallowest heading of the body is an `h2`, the other headings keep their distance from it, and no heading sits more than one level below the heading before it (a gap in the corpus closes up, and the deepest element is `h6`). The footnote headings are no part of it, because the notes render as their own `Notes` group. A class-option power name takes its level from the heading before it, so it follows the shift and never sets it. The mapping runs once per body, in the renderer; the corpus keeps its levels, and so do the contents list and the heading anchors.

The look of a heading follows the level the corpus stored, not the element. Every body heading carries `data-printed-level` (2 to 6; a stored 0 or 1 has always rendered as `h2`), and `.rich [data-printed-level="N"]` in `web/styles.css` sets the size, the margin and the rule. Do not set the look, size or spacing of a heading in an entry body by its tag (scroll margin and measure stay tag-based). The page contract is one `h1`, then `h2`s, and the e2e test `Keyboard and screen reader users read entry headings that never skip a level` walks the outline of a class, a creature, a spell and a class option.

#### Class-option powers

Approved by the owner on 2026-11-20 (#537; decision
`docs/decisions/2026-11-20-class-option-power-layout.md`, which also holds the fixtures and the delivery plan). `crates/web/src/powers.rs` plans the layout and `views/rich.rs` renders it.
Archetypes, class options in format 4 and base classes take the feature head below (#540).

On a `class_option` entry, a power reads as printed prose. It sits in a plain `div.power`, with no box, no tint and no rule:

1. The head is one baseline-aligned row. On the left is the name, as a heading: `h2` before the first
   top-level body heading, after it one level below the preceding top-level body heading as the
   outline renders it (see Heading levels in an entry body), capped at `h6` (`.power-name`: display face, 1.125rem, weight 700). On the right is
   `Level N`, only from `Gained`, in `--step--1` weight 600 `--ink-muted` with tabular figures and no
   wrap. A prerequisite such as `11th-level oracle` stays a `Prereq:` row and never sets the level.
   The level text has a visually hidden prefix ("Gained at"). A dotted `--line` leader takes the
   space between them and disappears when the name wraps.
2. An optional meta line in the Metadata role: the action in words and the uses, joined by `·`
   (`Standard action · 3 + Intelligence modifier times/day`).
3. The base effect in body type, without its `Passive` or `Ability` label. `Flavor` reads as the
   first sentence.
4. One paragraph per upgrade, with the lead `At 11th level,` in weight 600.
5. The other rows (`Special:`, `Prereq:`, `Replaces:`) keep their bold label, each with the
   paragraphs that continue it. `Choice` and `Info` keep their label too and stand before the
   effect. A power with a passive row and an action row shows the passive text first and the
   action as its own line; the meta line takes the action from the action row's label. `Benefit`
   is the one effect label that stays visible, because nothing else carries it.

Powers are not added to the page index. The layout applies only to a power that passes the canonical
validation, the same check that the corpus runs on class options. A power that fails it renders as
today's labeled rows.

**Ability type in the header** (owner ruling 63, #540; decision `2026-11-27-class-option-ability-type`). A
single-power class option in the new form has no head, so its printed ability tag is the entry's typed
`ability_type` (the text inside the parentheses, `Su`). The `h1` then reads the title, one space and the
tag with its parentheses, `Agony (Su)`: the tag is an element after the title text (`.ability-tag`, with
`data-testid="entry-ability-type"`), in body type at 1.0625rem, italic, weight 400, `--ink-muted`, the
look of the tag of a feature head. The accessible name of the `h1` includes it. The title in the star's
name, the browser title, the breadcrumb, lists and search results do not carry it. The rows of the
Options section show the tag from the field when the entry has it and from the printed body otherwise.

**One-power page** (a talent, hex or rage power whose page is the power). The body has exactly one
candidate power, it passes the validation, its name is the first block, and the name without its
ability tag is the entry title. The
power head folds into the title. The `h1` stays the entry title, never with the tag or the level (an entry with a typed `ability_type`, below, is the exception for the tag).
One muted `.entry-facts` line sits directly under the metadata line: the tag in words with the
printed tag, `Level N` from `Gained`, then the action and the uses
(`Supernatural (Su) · Swift action · Once per rage`). The metadata line keeps kind and book. Only
the name and the facts move. The body starts with the optional `Flavor` paragraph (without its
label), then the effect, with no power heading and no power meta line. Auspicious Mark keeps its
`Flavor` paragraph.

#### Feature heads

An archetype, a class option or a base class in corpus format 4 (#540; decision
`docs/decisions/2026-11-24-feature-heads-and-search-aliases.md`, data fields in
`docs/decisions/2026-11-24-corpus-format-4-feature-facts.md`) prints each class feature as the book does:
a heading with its name, then the printed paragraphs, including the printed sentence "This ability
replaces bravery." The page keeps no rows, no label and no invented upgrade line. The corpus lists the
headings that are features (`features = [{ anchor, level }]`), and only those render as a head.

1. **The head** is the head of a class-option power: the printed name as a heading (`.power-name`, the
   same type), a dotted `--line` leader and `Level N` on the right (`.power-level`, with the hidden
   prefix "Gained at"). It sits in `div.power-head.feature-head` as a direct child of the body, with the
   spacing of a power. The name is bold in the display serif (`.feature-name`). An ability tag, `(Ex)`,
   `(Su)`, `(Sp)` or a combination (`headings::split_heading_tag`), is its own element after the name
   (`.ability-tag`): body type at the body size, italic, `--ink-muted`, not bold. The split is for
   display only; the printed heading text, id and anchor are unchanged. A hairline rule (`--line`, 1px;
   `CanvasText` in forced colors) separates one listed feature from the next: it is the top border of a
   feature head that has an earlier feature head, with padding below it, so the first feature, an
   unlisted heading and a subheading inside a feature get none. Layout A, print order as heads, is the
   owner's choice over grouping by level (decision `2026-11-27-features-in-print-order-as-heads`). The heading keeps its own element level, its id and its place in the outline, so
   `#/entry/<id>?a=<anchor>` scrolls to it and the head is a link target. A feature with no `level` (print gives none for some
   features) has the name alone: no leader, no right side.
2. **The prose** under the head is the body as printed, in body type, with no label and no meta line.
   A heading that the corpus does not list as a feature renders as every heading does.
3. **The page index** lists the features with the other headings, in page order, by their printed
   name (`Shattering Strike (Ex)`), each with its level.
4. **The card of an archetype** has a row for each feature that states a trade (see "Archetype page").
5. **A class option in format 4** takes the same head. Its page has no class-option power layout, no
   power meta line and no one-power folding: those belong to the import rows, which a format 4 entry no
   longer has. A single-power class option has no `features`, so it keeps the one-power page.
6. **Search.** A listed feature is a search alias of its entry (see "Class features in results" under Search results page): a query that names
   a feature finds the entry, and the result opens it at that feature.

### Books

Books is where a reader reads; Manage books is where a reader changes which books count.

#### Books head

The H1, one live count line (`aria-live=polite`) that names the matching preset or `Custom` (`28 of 439 books active · Paizo Rulebooks`; `No books active` when none), and, in the filter-row slot (as wide as the book rows), the `Find a book` field and a `.page-link` `Manage books ›`. There is no lede, no hint, no sort control, no group Activate or Deactivate button and no `Only Rulebooks`. The one control besides `Manage books ›` is the `Find a book` field.

#### One order

Six tiers, in this order (`Rulebooks`, `Player Companions`, `Campaign Setting`, `Adventures`, `Other`, `Third party`), and inside a tier the oldest book first, undated books last, ties by title. An old `?sort=` address opens `#/books` and the address bar says so.

#### Find a book

**Find a book** (#587) narrows the groups of Books and of Manage books by name. It is the Filter-menu find field in the form of a page field (a 44 px `input[type=search]`, no new component), with a label `Find a book` and `autocomplete="off"`.

- **Place.** Books: in the filter row under the count line, left of `Manage books ›`, with its label above it. The field is full width at 390 px, and from 48rem at most 22rem wide, beside the link. Manage books: over the lists, and from 64rem over the books at the right; its placeholder shows the label. On a phone's page of a group the field reads `Find in 28 books` and looks in that group only. A share link's question stays above the field and keeps the focus a link gives it.
- **Matching.** A substring of the full title, of the short display title (`#1 Burnt Offerings`, a module without `Pathfinder Module:`) or of the series (`Rise of the Runelords`), without regard to case, accents or punctuation. A text of two words or more also matches the books of the group whose name starts with it (`adventure path`, `player companions`, `third party`); one word never does, because `campaign` is more often a word of a title. It never re-sorts: matches keep book order inside each group, and the find never replaces that order with an alphabetical one.
- **Groups on Books.** A tier or series that holds a match is open and lists only its matches; a group with none is not in the page, so it is not in the accessibility tree either. Each visible heading's count reads `3 matches`. What the reader opens or folds during a search is not remembered, and the open groups the reader had come back when the field clears. The count line above the field still counts all books.
- **Status line.** A `p.status` with `role="status"` under the field: `12 books match "bestiary"` (`1 book matches`), or `No books match "xyz123".`, each followed by a `.count-action` `Clear` that empties the field and keeps the focus in it. The line takes no height while the field is empty.
- **Route.** The text is route state: `#/books?q=bestiary`, `#/books/manage?q=bestiary`. Typing replaces the history entry, written on the next animation frame from the route as it is then (a stale field cannot write into another page); no key makes an entry. Back from a book page restores the text and the filtered groups. An old `?sort=` address keeps its handling. A blank text is no search, and the address drops it.
- **Keys.** Escape clears the field. Enter does nothing; the results are live.
- **Manage books.** The books that match stand under the names of their groups, with no button for a whole group or series. On a phone they take the place of the presets and the groups. Checkboxes work inside a filtered view, and the count beside the title follows them. Typing while a link's question is open leaves the question where it is (it belongs to the history entry) and takes the code out of the address, as an answer does.

#### Groups

**Groups** (Books) are an `h2` in `--font-display`, `--step-1`, weight 700, `--space-5` above, that holds one disclosure `button[aria-expanded][aria-controls]`: a 16 px chevron SVG at the left and a muted, weight 400, tabular count at the right (`31 books` when every book in the group is active, otherwise `28 of 31 active`, including `0 of 151 active`). No fill and no box. Rulebooks starts open and the other groups closed; the open set is kept in memory for the session, so Back to Books finds the same groups open before the scroll position returns. Groups differ from rows by type (serif 700 against sans 600), the space above, the chevron and the right-aligned count; rows have 1 px `--line` rules.

#### Rules by topic

**Rules by topic** (#989) is the last group of Books, after the tiers: the rules pages that only list topics of several books, so no book holds them and no Contents leads to them (`Specific Rulesets`, `Optional Magic Rules`). It has the head of the other groups, with the count of the pages it lists (`13 pages`, never `active`), it starts closed, and the session remembers it. A row is the title and the chevron, A to Z, with no meta line and no book; it opens the entry. A page is in the list while a book of any listed topic is active. The group is not in the page when there is no such page or while Find a book is in use, because that field looks for books, and Manage books does not have it, because the group has nothing to turn on.

#### Adventures

**Adventures** nests the same disclosure one level deeper (#159): **Adventure Paths** (each path is `Rise of the Runelords`, its volumes ordered by issue number and titled `#1 Burnt Offerings`), **Modules** (one list ordered by publication date, without the `Pathfinder Module:` prefix), and **Pathfinder Society** (each `Season 3` holds its scenarios by number). Publications with no series are a plain **Other** list at the end and are never dropped. Every series block starts open inside the tier, so opening Adventures shows the same rows it did before the grouping; a reader folds a path or a season to shorten the list. A series heading is an `h3` (or `h4` for a path or season) in `--font-display`, `--step-0`, weight 700, with the same chevron and right-aligned tabular count, in the tier's form (`6 books`, or `4 of 6 active`). No box, fill or border; nesting is shown by the space above. Manage books lists the same series without the nesting and without folds.

#### Book row

**A book row on Books is a link only** (`a.book-directory-row`): the title (sans, weight 600), a muted meta line, and a trailing chevron (inline SVG, `aria-hidden`), at least 56 px. The meta line is a month and year from a fixed English table and then the grouped count (`Aug 2009 · 2,994 entries`; the count alone when the date is unknown). A book that is not active ends the line with the `Label` role text `Inactive`. The row carries no checkbox. Do not hide content behind an inline disclosure in a row: the book page holds the content.

#### Book page

**Book page** (`#/browse/book/<id>`, decision `docs/decisions/2026-12-24-a-book-page-lists-its-entries.md`), in this order: the H1 (no breadcrumb), the same meta line as the row (a book of one kind names it: `14 creatures`), a `Continue reading: {entry title}` link when this book has a saved place (it opens the entry where the reader left the text), a plain muted line while the book is turned off, the entries, and the colophon. The off line reads `This book is turned off. Its entries don't appear in search or lists.` and ends with a `.count-action` link `Manage books` to `#/books/manage`, a plain link that opens Manage books as the link on Books does (focus on its `h1`, no scroll to the book's row, no route parameter); an active book shows no line and no control. Books are switched on or off only on Manage books. A book page highlights the Books tab; the old `#/browse/source/<id>` address is replaced by it.

**Up to 30 entries: one list.** Every entry in page order, each kind under a small `h2` (`.book-kind-head`: small serif capitals in the accent colour), the kinds in the order of their first page. A book of one kind has no heading. No strip, no find field, no order.

**More entries: a strip and the open part.** The strip is `nav[aria-label="Parts of this book"]` with one `.jump` link per part, `{Kind} {count}`: `Chapters` first when the book has chapters to list, then the kinds with the most entries first, Rules too. The open part is filled with the accent and carries `aria-current="true"`, the form of the page index. On a phone the strip is one row that scrolls sideways, scrolls to the open part, and stays at the top of the screen while the list scrolls. From 64rem it is a sticky column at the left. A book with one part has no strip. `Chapters` is the order of the book and no kind of entry: a thin rule parts it from the kinds, and while another part is open its text and border have the accent colour, without a fill.

- **A kind** has the find field (`Find in 256 deities`) and the `Sort` select with `A to Z` and `Page order`, then a status line that is empty until there is a search (`12 of 256 deities`, `No deities match "xyz".`), then its rows. The find field filters the titles of the open kind only. A kind whose full list has filter menus also has the link `Filter` beside `Sort`, in the form of `Spell lists` in a filter row (`.page-link`). It opens the full list limited to the book, `#/browse/kind/<kind>?source=<id>`, with the text of the find field when that list has a name field. Its accessible name is `Filter the 1,022 items of Core Rulebook`.
- **Chapters** lists the chapters in printed order, each row a link to its chapter page with a chevron, then the muted line `Section order not yet fully checked against the printed book` while the order is a draft. A chapter that the corpus marks (`collapse = true` in the curated book file) opens its entry. A chapter whose entries all have a list page is not listed. The corpus lists `New entries (page order)`, `Page order` and `Unpaged` are no chapters and appear nowhere.
- **The address holds the state**: `?kind=deity&name=sun&sort=page`. The first part has the plain address of the book. A part and an order are steps of the history; typed text replaces the address. The order goes along to the next kind, the text does not. A change of part while the list is scrolled returns to its first rows, and the focus stays on the control.

**A row** is the title and, muted, only what the entry has of its parent, its challenge rating and its page (`CR 1/3 · p. 156`). The texts arrive after the titles, because they are read from the entry files. A row opens the entry with `?book=<id>`.

**The colophon** is a `<footer>` at the bottom: each distinct copyright notice once, then, when the harvest stored the book's Archives of Nethys page, the line `View on Archives of Nethys · Copy link`, then `Legal and attribution`.

#### Chapter page

Every row of the chapter list opens its chapter page, `#/browse/book/<id>/<chapter-id>` (decision `docs/decisions/2026-12-26-a-chapter-reads-on-as-one-text.md`); the id is the chapter anchor or a slug of its printed title, never its row number. Its breadcrumb is the book alone (see Breadcrumbs). In this order: the `h1`, the off line (as on the book page, with its `Manage books` link), the index, the kinds of the chapter, the text, and the way on.

- **The text.** The chapter reads on as one text at `--measure`: the text of the chapter's own entry, then each section under its heading, in book order. A first-level section is an `h2` and each deeper level one more, to `h6`. A heading is a link to the entry's own page, in the ink colour, with the page (`p. 178`) muted at the end of its line. A sentence or list of a parent that only repeats what follows is left out.
- **The index** is the one of a class page (see that page): the bar with the name of the section in view on a phone, and a column at the left from 64rem. It has the first two levels. A chapter of a few short sections has none.
- **The kinds.** Entries of a kind with a list page are not in the text. An `In this chapter` heading and a `.jump-list` of `{Kind} {count}` links stand before it: counted from the chapter's subtree, in Home category order, each opening the book-filtered list (`#/browse/kind/<kind>?source=<id>`). Below a 340 px container width the rectangles become plain 44 px rows with a hairline (a container query). A rules-only chapter has no such heading; a turned-off book still shows it.
- **The way on.** `Previous chapter` and `Next chapter` with their titles, in the form of the reading footer, under the eyebrow `In the book`, plus `· draft order` while the book has open order questions.
- **Late texts.** All headings are there at once. The texts near the reader come first, then all others, and a section whose text is on its way keeps a screen's height free. A text that comes above the reader does not move what they read.
- **The place.** Back from an entry, and a reload, return to the same line of the text. The chapter is the `Continue reading` place of its book once the reader is past its first section, and it writes nothing to `Recently viewed`.

#### Reading footer

An entry opened from a book or a chapter carries `?book=<id>` and ends with the reading footer: `Previous` and `Next in {Book}`, the chapter name added when the step crosses a chapter. Previous and next follow the order of the chapters, so the kinds that chapters leave out are skipped and the catch-all chapter is never a step. The footer appears only when the route carries `?book=`; an entry opened without it (from search, a bookmark or a link in the text) has none, even when a book places it. The `entry-link` rows of a page read in a book keep that book. A position bar sits above the two steps: the eyebrow `In the book`, plus `· draft order` while the book has open order questions (the condition of the review line under the chapters). The trail from the book to the chapter is the page's breadcrumb, not part of the footer.

#### Share a book set

**Share a book set** (#408) sits on Manage books (#504), after the groups (its error and question sit above the `Find a book` field, so a link's question is the first thing on the page), and not on Books: a code changes the active set as a preset does, so it belongs where the set is changed, and Books keeps the count line, the filter row (the `Find a book` field and the `Manage books ›` link), the field's status line and then the first group. Its question is scrolled into view when a link or code opens it, because it can sit below the first screen. Each side has its own status line and Undo, and a line describes the books only while nothing has changed them since: any later change that succeeds, from the presets, a checkbox, a group button or this section, ends every Undo line on the page. A change that fails to save changes no line. An Undo that was clicked while another change was still saving does nothing once that change has landed, so it never puts back books that the newer change chose. It is a `.tool-rows` box with two rows in the accent colour, each a native `<details>` with a 44 px summary. `Share these books` holds the code in a monospace block that selects whole on a tap (`user-select: all`) and two 44 px `.btn` buttons (`Copy code`, `Copy link`) with a muted live line (`Copied the code.`). `Enter a code` holds a 44 px field and a `Review` button in one row (the button takes the line below where the field would get under 11 rem), and an `.error` line that `role=alert` announces.

  - **The question** (`section.share-confirm`, above the `Find a book` field) is an `h2.sub-head` that takes focus (`Use this set of books?`, or `Same books` when nothing would change), a bold summary (`Turns on 12 books, turns off 3.`), a muted result line in the form of the count line (`Afterwards: 28 of 439 books active · Paizo Rulebooks`, `Custom` when no preset matches), a muted line for books skipped because this library lacks them, and two `.btn` buttons: `Use this set` (`.btn-primary`) and `Cancel`. Opening a link or reviewing a code only asks; the books change when `Use this set` is pressed. The answer writes once, shows the status line that names what it made (`Applied Paizo Everything.`, or `Now using 27 books.` when no preset matches) with an accent `Undo`, in this section's own `.undo-line` under the two rows, and takes the code out of the address (`#/books/manage?set=<code>` becomes `#/books/manage`). Focus moves to that status line and brings it into view, and it does so again after `Undo`, because each of them takes its own button away. A link made when the section sat on Books (`#/books?set=<code>`) still works: it opens the same question, and the router rewrites its address. The question belongs to the history entry that holds the link: Back or Forward to another entry takes it away, and Forward to the link's entry asks again while its address still carries the code. A save closes only the question it answered: a newer code that the reader reviewed meanwhile keeps its question and its text, and a save that fails does not show its notice next to it. A save that finishes after the reader has left the page changes no screen, and one that finishes while Quick search is open rewrites no address until the reader is back on the link's entry.

  - Buttons here use the existing `.btn` forms and no new one: one filled `.btn-primary` per question (`Use this set`), and bordered `.btn` for every other action (`Copy code`, `Copy link`, `Review`, `Cancel`), all 44 px. The code block is a muted `--surface-2` block with no border and 0.08em tracking, so it is not mistaken for the field below it, and the status line after an apply names the preset (`Applied Paizo Rulebooks.`) or gives the count (`Now using 27 books.`) at the size of the other muted lines. An error from a bad link is an `.error` with `role=alert` above the question, outside the two rows, which are closed when a link opens the page. An error from a typed code is the same element inside the form. Undo stays until another selection change succeeds; reviewing a code, a rejected typo, Cancel and a failed write leave it alone. A library whose books carry no slot shows none of this.

#### Manage books

**Manage books** is the route `#/books/manage`, not local state: every change is saved at once, so a reload or Back stays on the page and Settings can link to it (its `Books` row). The old `#/books/active` address parses to the same page and the address bar writes the new one. The Books tab stays highlighted.

- **The head** stays at the top while the page scrolls: the H1 `Manage books`, the count (`28 of 445 active`, a polite live region), and `Done` (accent text, weight 600, 44 px) at the right. Entering moves focus to the H1, except when a share link opens the page: its question takes the focus, because it is what the link is for. `Done` goes Back to the Books entry when the reader came from there, over the group that is open as well; otherwise it replaces the entry with Books. It returns focus to the `Manage books ›` link.
- **The first screen** of a phone has the find field, the presets, the groups, the line with `Undo`, and the two share rows. No sentence explains them.
- **A group** is a `.tool-row` (`.manage-group`): the name with its count (`12 of 94`) under it, a `.tool-switch` for all its books, and a chevron. The row opens the books of the group, `#/books/manage/<group>`; the switch changes them. The name is bold while all books are on. While only some are on, the switch is a native `indeterminate` checkbox (screen readers say mixed): a bar in the middle in the accent colour, no fill. It then turns the whole group on.
- **The books of a group** are toggle rows, the oldest first, with the month and year at the right and no count of entries. On a phone they are a page of their own, whose H1 is the name of the group, with a back button before it and `All on` or `All off` beside the find field. From 64rem the groups stay at the left (23rem) and the books stand at the right in two columns; one group is always open, Rulebooks first, and opening another moves neither the page nor the focus.
- **Adventures** lists its series without folds, each with its count and an `All on` or `All off` text button: the adventure paths, `Modules`, `Society Season 3` and so on, and `Other`.

#### Presets

**Presets** (`h2` `Presets`): a `.tool-rows` box of 44 px buttons with the name on the left, a muted tabular count and a check mark with `aria-pressed="true"` on the one that matches the active set. A preset that repeats another preset's set, or has no books, is not shown. `Everything incl. 3rd party` shows, because the corpus marks third-party books (#189). A preset's change is worked out inside the write, after any earlier write, so two quick taps end on exactly the second preset.

**One line under the groups** says what the last preset, switch or series button did (`Applied Paizo Everything.`, `Player Companions: 94 books on.`, a live region) with an accent `Undo`. On a phone's page of a group it stands under the find field. It takes no height until a change shows in it. Undo restores the previous set, returns the focus to the control that made the change, and lasts until the next change that succeeds or until the reader leaves the page.

### Settings

`#/settings` holds what a reader sets or does; `#/settings/about` holds the versions and what this device keeps ([decision](docs/decisions/2026-12-26-settings-and-about.md)). Both are made of the rows of the tools (`.tool-rows`, see Tools): a box of rows under an `h2` that names its section through `aria-labelledby`. The value of a row is muted, a row that acts at once is accent text, a row that opens a page has the chevron, and one that leaves the app has the icon of a new tab. A row has a note only for something that the reader cannot see. From 64rem the sections stand in two columns on the `--wide` column. `.way-back` (accent, a chevron, 44 px) is the way to the page above on About, Diagnostics and Legal.

1. **The first box** (`#set-updates`, `tabindex="-1"`). One row, `Cast Iron` with its state, that opens About: `Up to date`, `Offline`, `Not checked yet`, `Check failed`, `Checking…` or the day of the last check. An update that waits takes its place: the update rows below, then `About Cast Iron`. The header action opens Settings with `?section=updates` and moves the focus here.
2. **Reading.** `Theme` and `Spell rows` as bars of choices, and `Books` with `28 of 445`, which opens Manage books. The other open tabs take over a change at once.
3. **Your data** ([decision](docs/decisions/2026-12-25-one-backup-file-for-a-readers-data.md)). `Save a backup` and `Restore a backup`. A chosen file opens the sheet `Restore this backup?`: the day it was saved, a line for each kind of data that changes (`Attack routine`, `3 weapons, replaces 2 weapons`), then `Cancel` and `Restore`. A press beside the sheet leaves it open. A file with nothing new has `Nothing to restore` and `Close`. The answer is an `.undo-line` with `Undo`, which stays until the page closes. A file that is refused is one `.error` line that ends with `Nothing was changed.` The focus goes to the title of the sheet, then to the line with the answer; `Cancel` gives it back to `Restore a backup`. The section is not there while the browser refuses storage.
4. **Help.** `Report a problem` (the footer's link) and `Legal and attribution`.

**The update rows.** The app comes first: `1.5.0 is ready. You have 1.4.0.` with a filled `Reload app`. A waiting build with the installed version number shows its date and hash. `Rules library` says `v1.0.0 is ready. 38.8 MB` with `Download`, which is bordered while an app update waits too. The download shows its amounts and a bar in the same row, and the row keeps the focus when its button goes. After a reload, `Update paused · 98 of 277 files` has `Resume`, which rechecks the version before it uses verified files. An offer that is known from an earlier session only by its name has `Check now`. Offline the button is `aria-disabled` and a note says why. A different offer waits for a new tap. The same rows stand in About below `Check now`, because that is where a check finds them.

**What changed** (#1008). `What changes in 1.5.0` is a row below each update that opens a sheet with the notes, plain text in lists. After skipped releases it reads `What changes in 3 app releases` (or `library releases`), or `What changes in the last 10 library releases` when the reader skipped more than the update lists, newest first, each under an `h3` with its version and date. A release that has no notes says `Only the rules library changed.` An update without notes has no row, with one exception (#1044): a library update whose rules have the installed tag says `The rules are the same. They were prepared again for new features.`

**Nothing jumps** (#666). Settings stays `visibility: hidden` until the app knows whether an update waits, at most one second, so the first box has its rows when it shows. In About a late answer takes the space of the row that waited for it.

### About

`#/settings/about` is `About Cast Iron`, with these sections:

1. **Updates.** `Check now` checks the app and the library, and its value is the state: `Up to date today` (or `yesterday`), `Checked 1 Dec 2026`, `Not checked yet`, `Offline. Checked today`, or `Check failed` with the reason in the note. Then the update rows, when something waits, and the switch `Check for new rules daily`.
2. **App.** `Version` (`1.5.0 · 26 Dec 2026`) and the closed `details.release-notes` `What’s new in 1.5.0`, which holds `Earlier app releases` in a second disclosure. While the worker has not answered, the row holds the space of the disclosure.
3. **Rules library.** `Version`, `Entries` (`32,247 in 445 books`), `What’s new in v1.0.0` and `Verify library`. The check reads every file and shows how far it is. Damaged files take the place of the row: `3 files are damaged`, `Some pages may not open.` and `Repair, 1.2 MB`, which downloads only those files (#972). When the server has a newer library, the button is `Go to the library update`. Offline, the note is `Connect to repair the library.` The paths and checksums are in `Details for a bug report`.
4. **On this device.** `Install as an app` (or `Installed as an app`, or one line that the menu of the browser may offer it), `Prepared Cast Iron` with the size of the file, `Storage used`, `Request persistent storage` (or `Persistent storage`, `Granted`; a refusal is a note below the name) and `Diagnostics`.

**Prepared Cast Iron** has the same two pages with fewer rows. The first row of Settings is `Prepared Cast Iron` with its version, and `Save a backup` has the note that the browser can forget the data when the file is moved or renamed. `About Prepared Cast Iron` has App, Rules library, Newer versions (`Look for a newer file`, `This file never updates.`, and `Install the app that updates`) and Help with Diagnostics.

### Diagnostics

`#/settings/diagnostics` belongs to About. Under the `h1` come the buttons `Copy results` (the `.btn-primary`), `Refresh` and `Clear`, then `Nothing here is sent anywhere.` and a live status line. `Clear` has `Undo` in that line until the next `Refresh`. Then one section for each part of the report, its text in a focusable `<pre>`; what the report has in brackets after a name stands small beside the `h2`. While the report is collected it reads `Collecting…`.

### Legal

`#/legal` belongs to Settings. It opens with the way back, the `h1` `Legal and attribution` and the index of a long page (`page-index`): a sticky bar that opens it on a phone, a column beside the text from 64rem. It has a row for each `h2` of the page in page order (`Community Use notice`, `Sources using the Community Use Policy` and `Section 15 notice pending` when they show, `Product Identity declaration`, `Open Game License`, `Section 15: copyright notices`, `Dataset`, `App libraries`, `Coverage`). A row scrolls to its heading and moves focus to it, and the address stays `#/legal` (the headings take `tabindex="-1"`); headings keep their ids. The sections follow in that order, one `--measure` column. An address breaks after a slash and never in a word. The page ends with the link to GitHub Issues for questions and corrections. No notice is folded away: the Community Use notice and the Product Identity declaration are always open.

Each licence text is a native `details.legal-license` that starts closed, with the shared chevron, a 44 px summary and the licence name as the label; the text stays in the page. The Section 15 lines and the dataset lines are open lists. A dataset line gives the dataset name and its repository; the commit hashes sit in the maintainer details.

Coverage keeps its summary tables open: `Publications`, `Entries by category`, `Excluded from this library`. Everything made for the people who maintain the corpus sits in one closed `details.coverage-more` with the summary `Details for maintainers`, built when it first opens like the other coverage details: the dataset commits, every excluded upstream path, `Rejected records`, `Links between entries`, `Upstream content removed on purpose` and `Relationships, spell lists, and book order`. The public `Exclusions by reason` table counts paths and records under a few plain reasons (`Links to pages that are not in this library`, `Outside the scope of this library`), and an unknown reason counts under `Other reasons`; it never shows recorded text. The maintainer details hold `Reasons as recorded` and `All excluded paths`, where every excluded path stands with its recorded reason (AGENTS.md rule 6, #995).

While `legal.json` or `coverage.json` loads, the place of its content shows `Loading…` (`role="status"`). A file that cannot be read shows the page's `.error` with `Open Settings` and the closed `Details for a bug report` disclosure (see Recovery and unavailable pages); the other file's content still shows.

### Installer screen

The installer screen shows when no library is installed yet. It has the masthead (the brand only), then `main.install-main`: the `h1` `Install the rules library`, a lede that says the library downloads once and works offline afterwards (the only place that says so), an optional `.notice`, and one `.install-panel`. The panel shows `Library version` (the corpus tag with a short id, `v0.1.37 (v28481793…)`, never the bare content hash), the download size and the entry count as `dl.facts`, a `Download` `.btn-primary`, the closed disclosure `On iPhone?` that names the Home Screen install and its separate library (in Safari on iPhone it is an open paragraph above the button, and the installed app shows none), and then a progress bar named `Download progress` with a `.status` line (`tabindex="-1"`, not live) that shows the detailed progress on every tick, and a visually hidden `role="status"` line after it that announces only the phase (`Checking what is already stored`, `Downloading`, `Verifying every file`, `Activating`, the ready sentence) and the download's progress in tens (`Downloading: 40%`). Pressing `Download` (or `Retry`) moves focus to the `.status` line, because the button goes away; when the library is ready the frame focuses `<main>`. The bytes count while a file arrives, so one large file still moves the bar. A failure is an `.error` with `role="alert"` and `tabindex="-1"`, which takes focus and has no box of its own inside the panel, and a `.btn-primary` `Retry` (`Check again` when the manifest must be fetched again). Its sentence is plain, and the path, checksum or HTTP status is in `Details for a bug report`; after a failed download the panel adds that verified files are kept, so a retry continues where it stopped. After an interrupted first download a line above the button counts the files that are already on the device, and the button reads `Resume`. A second tab that opens while another one downloads the first library has the `h1` `Download in progress` and shows `Another tab is downloading the library.` as its `.notice`, with no lede and no panel, and goes on by itself when that download ends. The footer carries the unofficial line without the legal link. While the panel reads the file list it shows `Checking the library…`. On a plain HTTP address, or in a browser without the storage that an install needs, the screen promises no download: the `h1` is `Cast Iron can't be installed here`, and under it is only an `.error` with `role="alert"` that says which of the two it is and what to do. It has no lede, no panel, no facts, no download button, and makes no request for the file list.

### Not yet designed

Some parts of the app do not have the new design yet. `#1181` lists them, with a ticket for each.

The installer screen is described above under Installer screen, and the iOS guide and the panic notice under Sheets.

## States

### Loading

Loading text is a `.status` line with `role="status"` (see Callouts and status lines) at the place where the content will appear: `Loading entry…`, `Loading contents…`, `Loading chapter…`, `Loading feat chains…`. A filter menu that is waiting reads `{Group}: Loading…` and is disabled. Starred on Home shows nothing while it loads and nothing when it is empty. The app frame itself shows `Loading Cast Iron…` until the library is ready.

### Empty

A filtered list that has no rows says so in one sentence and offers the way out: `No Combat feats in your active books.` with `Show all feats` and `Manage books` (see Filter menu). The search results page and the spell lists draw their empty state as `.empty`: a 1 px dashed `--ink-muted` box on `--surface` with the card radius. Home with no active book shows a `.notice`, `No books are active. Turn some on in Manage books.`, with Manage books as the link; Manage books itself says `No books are active. Turn some on below.`. When a narrowed list has no rows, its count line reads `0 of 1,885 feats` and drops `Show all`; the block below it offers that link once.

### Recovery and unavailable pages (#445)

A page that cannot show what was asked for follows `Entry unavailable`: an H1 that names the state (`Book unavailable`, never the raw id), then one `.error` with `role="alert"` that says what happened and, where it matters, what was kept (only where the page has no content to show), then, below the box and not inside it, one or two links out (`Browse all books`, `go to Home`). A state that still shows content uses a `.notice` instead and says what the page does: the kind list reads `That book isn't in your library, so this list shows all spells.`, and a search with a missing book shows the muted `.inactive-books-hint` line with a `Remove it` action. The book-choice recovery screen puts the alert, one sentence of next steps, and `Try again` (filled) and `Reset book choices` (bordered) together, and keeps the engine's own text under a closed `Details for a bug report` disclosure with the shared chevron. The storage failure screen (a store the browser will not open: a private window or strict privacy settings) has the installer's masthead and column, the `h1` `Cast Iron can't open its storage`, one `.error` with `role="alert"` (`This browser won't let Cast Iron save its library on this device. A private window or strict privacy settings can cause this.`), one sentence of next steps (`Open Cast Iron in a normal window, or allow site data for this site, then try again.`), `Try again` (filled, 44 px, reloads the page) and the engine's text under the closed `Details for a bug report` disclosure. A quota error during a download is not this screen; the installer shows it. The removed-book line above Books is a `.notice`, because the page still shows Books. No message shows an id, a path, a file name, a slot, a schema or a manifest; the engine's text sits under the closed `Details for a bug report` disclosure.

| State | `h1` | Message | Links |
|---|---|---|---|
| Entry unavailable (the link names no entry) | `Entry unavailable`, or the catalog title when the stub exists | `.error`: `This entry isn't in your library. The link may come from another version of Cast Iron.` | `Search for it` (to a search for the last id segment), `go to Home` |
| Entry unavailable (its file is missing or damaged) | same | `.error`: `Part of the library can't be read on this device. Open Settings and verify the library.`, with the details disclosure | `Open Settings`, `go to Home` |
| Not in this library (a retired entry) | `Not in this library` | `.notice`: `This saved entry is not part of the current library ({reason}).` | `Go to Home`, a plain link |
| Page not found | `Page not found` | `.error`: `There is nothing at this address. The link may be old or mistyped.` The address is not printed | `Search the rules`, `go to Home` |
| Chapter unavailable | `Chapter unavailable`, and the document title says the same | `.error`: `This chapter isn't in this book. The link may be old or mistyped.` | `Open the book`, `Browse all books` |
| A book's contents or chapter cannot load | the page keeps its `h1` (a chapter shows `Chapter unavailable`) | `.error`: `This book's contents can't be read on this device. Open Settings and verify the library.`, with the details disclosure | `Open Settings` |

The entry page of a turned-off book shows a `.notice` of one sentence and a link: `This entry's book, {Book}, is turned off. Manage books`. The link opens Manage books with that title in Find a book. When several books print the entry, all of them are off, and the notice names the first: `This entry's books, {Book} and 2 others, are turned off.` A topic page is in no book, so its notice says `Every topic on this page is in a book that is turned off.` and its link opens Manage books without a search. (`docs/decisions/2026-12-22-the-turned-off-notice-names-a-book.md`, `docs/decisions/2026-12-24-the-turned-off-notice-is-one-sentence.md`)

### Offline

While the device has no connection the header shows the Offline mark (see Shell › Masthead) immediately to the left of Search: the glyph and `Offline`, with the visually hidden `Everything here still works.`. Below 64rem the glyph shows alone.

## Copy

### Vocabulary

A book is active or inactive (count lines such as `28 of 443 books active`, the `Inactive` Label, checkbox names `Active {title}`). A reader turns a book on or off, and one book's state reads `This book is turned off.` Never write disabled, enabled or reactivate; stored keys such as `disabled_books` are not copy.

### Ellipsis

Loading and progress text uses the single character `…` (`Loading entry…`, `Type: Loading…`, `Loading Cast Iron…`, `Collecting…`) and is `role="status"`.

### Numbers

Counts group their thousands with a comma through `fmt::count` (`3,583 feats`, `1,324 of 3,583 feats`); there is no locale setting. A count in a line, a row or a list is set with tabular figures (`font-variant-numeric: tabular-nums`) so columns of counts line up.
