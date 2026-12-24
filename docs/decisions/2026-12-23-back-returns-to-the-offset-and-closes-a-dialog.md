---
title: "Back returns to the offset, and closes a full-screen dialog"
date: 2026-12-23
status: partly-superseded
superseded_by: ["2026-12-24-one-owner-for-the-place-after-back", "2026-12-24-a-reload-keeps-the-place"]
issues: [956, 971]
prs: []
area: ui
---

# Back returns to the offset, and closes a full-screen dialog, 2026-12-23

Refs [#956](https://github.com/phynics/cast-iron/issues/956) and [#971](https://github.com/phynics/cast-iron/issues/971). This entry replaces two sentences: "Back to a stop opens at its section" in `2026-12-22-class-table-stop-and-scroll-mark`, and "Back from `?s=spells` goes to `?s=archetypes` and the Archetypes heading" in `2026-11-17-class-pages-section-switcher`. The rest of both entries stays.

## The place

- **The offset wins on Back and Forward.** A history entry that this session has left at an offset opens at that offset, also when its address names a section (`?s=`) or an anchor (`?a=`). A new visit, a reload and a shared link go to the place in the address. An address that the app rewrites on the entry on screen, such as the current id of a retired one, is no return.
- **A section keeps its focus and its mark.** Back to `?s=` puts focus on the section's heading without a scroll. When the offset is where a jump to the section ends, or less than the 24 px nudge from it, the stop is held as after a tap. Elsewhere the offset decides the mark.
- **What the page showed counts.** The scroll memory of an entry also holds the disclosures of an entry page that the reader opened or closed, whether Home showed the whole Starred list, and how many pages of results Search showed. They come back before the offset does. Like the offsets they live in memory: a reload starts clean. A disclosure is known by its summary text and its position among equal ones, so no component has to register.
- **Home draws its directory after the stars on Back.** Whatever stands above the directory arrives with them, and a block that is inserted after the scroll moves the page.

## The dialogs of Attack routine and Spellcasting

- **An open dialog has a history entry**, as Quick search has. The three share `views/dialog_entries.rs`. Back closes the dialog and the reader stays in the tool. The rules of a spell lie over the search that found it, so there Back returns to the search first. A dialog that closes by a button, Escape or a save goes back over its entries, so one more Back leaves the tool.
- **Back keeps input, Escape and the button drop it.** Escape, Cancel and Close do what they did: the input goes. Back is easy to press by mistake, so a form that the reader changed goes out of sight with its input. The page says that it is not saved and offers `Continue editing`. Forward shows it too, and so does every button that opens the dialog, because the dialog holds one form: the reader saves it or closes it before the next. An unchanged form closes. The input is gone when the reader leaves the tool.
- **No question on Back.** To ask, the app would have to put the history entry back at once, without a tap in between. A browser may skip such an entry, and the second Back would then leave the tool with the input, which is the fault that #971 reports.
- **The close request of a phone is Back.** It reaches the dialog as a `cancel` event. Escape is taken from the keyboard event before that.
- **The cost.** Opening a dialog drops the pages that Forward could reach, as opening Quick search does.
