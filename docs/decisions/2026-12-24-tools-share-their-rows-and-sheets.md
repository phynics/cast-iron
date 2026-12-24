---
title: "Tools share one set of rows and one dialog for sheets"
date: 2026-12-24
status: current
superseded_by: []
issues: [1016]
prs: []
area: ui
---

# Tools share one set of rows and one dialog for sheets, 2026-12-24

`crates/web/src/views/tool.rs` holds what the tools share: rows (`Row`, `Step`, `Entry`, `segments`,
`choice`), the box around them, the notice with Undo, and the dialog with its stack of sheets. The styles
are the `tool-*` classes. Attack routine uses them first.

- **Functions that return an erased view, not components.** In a `view!` every arrangement of rows is a
  type, and Leptos compiles its build code again for each. The first version of the page grew the WASM by
  110 KB that way. A list of erased rows has one type.
- **Closures are boxed, or are function pointers.** `read`, `write`, `derive`, `memo`, `on` and `live`
  stand for `Signal::derive`, `Memo::new`, `Callback::new` and a reactive block. Leptos compiles its
  reactive code for each closure type; these compile it once for each type of value.
- **A sheet is a closure on a stack, not a case of an enum.** The dialog knows no tool. It keeps a history
  entry for each level, gives the focus back to what opened a sheet, and says to a sheet whether the
  reader was done or went Back.
- **A name of a list of choices is drawn for each list** (`own_id`). Two rows, or a panel and a sheet, can
  show the same question at the same time, and browsers tie radio buttons by their name.
- **A sheet owns what runs when it closes.** A `Callback` belongs to the view whose press made it, such as
  a notice, and is gone with that view.
- **The rows are built once.** They hide with `when` and keep their state and the focus.
