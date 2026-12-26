---
title: "A search starts with the key press, and reads no file before its rows"
date: 2026-12-24
status: partly-superseded
superseded_by: ["2026-12-26-search-is-one-place"]
issues: [1091]
prs: []
area: search
---

# A search starts with the key press, and reads no file before its rows, 2026-12-24

Refs [#1091](https://github.com/phynics/cast-iron/issues/1091), which holds the measurements. The owner asked for instant search on older phones. Neither the ranking nor the format of the index changes. This replaces the fixed pause in [Quick search suggestions and recent searches](2026-11-06-quick-search-suggestions-and-recent-searches.md). The engine changes of #1094 (one pass for all sets, the index as a stream, a matcher over the stored words) are left out until each is measured by itself.

- **The pause follows the search.** A lookup used to wait 100 ms after each key in Quick search and 80 ms on the results page, which was longer than the search itself. After a search that kept the page busy for at most 120 ms, the next one waits 0 ms in Quick search and 40 ms on the results page. A fast typist presses the next key later than that, so such a search holds up no key. After a slower one the old pause stays, so a slow phone does not run a search for each letter of a fast word. The time includes the drawing of the rows, but not the frame that the browser then paints. With a limit of 50 ms, a phone at a quarter of the speed of the test computer fell back to the old pause for searches that took 60 to 100 ms. `typing_pause` in `views/util.rs` is the rule. The 40 ms stay because each run on the results page writes the address, a held key repeats every 33 ms, and Safari refuses more than 100 address changes in 30 seconds.
- **Letters before rows.** On a slow phone a search of the results page can take longer than the gap between two keys. After a typed text the page therefore handles the keys that came during the search before it draws the rows. When the field then holds another text, the search for that text replaces this one, which ends without rows. A text of one letter waits 250 ms, because its search takes several times as long as any other and the next letter usually comes sooner.
- **Rows first, rules after.** The results page used to read every listed rule from its file before it showed any row, to find the heading that the link opens and an excerpt for a match past the text in the index. The files are large, and this was most of the work of a key press. The rows now come from the index alone. After 250 ms without a new search, the page reads the rules, one file at a time, and completes their links and excerpts in place. It does not keep those files: eight of them in memory were most of what the results page added to it. A row that waits for its excerpt has its full height from the start, so nothing moves under a finger. A list without a typed word has no match to show, so it reads no rules. A rule that the reader opens from the list is read again, because the list did not keep it. The link has an id, because Back gives the focus to the row that was opened, and the address of its link is another one by then. Until then the link of a rule names the heading that the index knows, as in Quick search.
- **The masks of the active books are built with the index.** The first key press used to build them. Quick search also loads the files that name its rows when it opens.

Two pages outside search got the same treatment, because they held the page or the memory for things that nobody saw:

- **A spell list draws 40 rows in each frame**, as the lists of a book draw 80. The whole list of the wizard was one task. The levels share the parts, so a list that a filter made short is drawn at once. Back to a list still draws it at once, because it has to be as high as it was.
- **An entry loads the order of the books only when it was opened from a book.** That file is 3 MB of text and takes 5.8 MB in memory, and only the footer of `?book=` shows it. The list of a book reads the files of its entries for one look, does not keep them, and stops when the reader leaves.
