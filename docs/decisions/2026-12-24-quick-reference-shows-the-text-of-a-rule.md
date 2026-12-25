---
title: "Quick reference shows the text of a rule below its name"
date: 2026-12-24
status: current
superseded_by: []
issues: [1016]
prs: []
area: ui
---

# Quick reference shows the text of a rule below its name, 2026-12-24

The owner chose this from three or more drawn options for each page. It replaces the links-only list of the
[decision of 2026-11-17](2026-11-17-quick-reference-page-and-the-table-tab.md). The tab, its place and its
icon stay as that decision has them.

- **Tools is a list of tools; the names have a page of their own.** `#/quick` has a row for each tool and
  a row for each of the four groups, so all of it is in one view and a new tool is one more row. The names
  moved to `#/quick/reference/<group>`. The descriptions of the tools and the lines about what is saved are
  gone: the saved work of a tool stands on the right of its row and says the same with content.
- **A name opens its text below it, and another name closes it.** At the table the reader reads one rule
  after the other, and each used to cost a page and Back. A panel from below was rejected, because it covers
  the names and has to be closed before the next one. All texts below each other were rejected: the 35
  conditions are about 20 screens of a phone.
- **No short effect lines.** They would be new rules text that no book has, and they leave parts out.
- **The app still holds no word of a rule.** `quick_reference.rs` holds names, entry ids and places inside
  an entry. The page reads the text from the installed library when a name opens.
- **A name shows its own part.** `Grappled`, `Pinned` and `Broken` show their paragraphs of a shared entry;
  a name with a table shows the section of the table and the notes that it cites. `Concentration` and
  `Attack roll modifiers` now show their tables; `Open the page` still opens the start of those entries.
  Links to further rules stay on the page of the rule.
- **A text of more than 250 words, about one screen of a phone, shows its first paragraphs** and `More`.
- **The address holds the group, the open name and `?all=1` for `More`**, and the page rewrites its own
  history entry. Back so leaves the page in one step, and Back to it, a reload and a shared link open the
  same text. The parts are words and not numbers, so a name can be added between two others. An address with
  a name that the app does not know opens its group, because the link can come from another version.
- **The section keys are still derived** from the heading text
  ([#439](https://github.com/phynics/cast-iron/issues/439)). When the library has no such section, the page
  says that the text is on the page of the rule. The browser spec opens every name and fails before that.
