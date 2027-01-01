//! What the tools share: rows with one control each, the sheets that rows open, and the reactive
//! pieces of both. The styles are the `tool-*` classes in `web/styles.css`.
//!
//! Every function here returns an erased view and takes boxed closures or function pointers, so the
//! binary holds one copy of each kind of row, however many a tool has
//! (docs/decisions/2026-12-24-tools-share-their-rows-and-sheets.md).

mod announcer;
mod rows;
mod sheets;
mod state;

pub(crate) use announcer::*;
pub(crate) use rows::*;
pub(crate) use sheets::*;
pub(crate) use state::*;

pub(crate) use crate::ui_language::{label as move_ui, words as ui};

pub(crate) fn title(english: &'static str, german: &'static str) {
    let text = move_ui(english, german);
    crate::views::util::effect(move || crate::views::util::set_title(text()));
}

/// A stable link back to the tools index.
pub(crate) fn breadcrumb() -> leptos::prelude::AnyView {
    use leptos::prelude::*;
    view! {
        <nav class="crumbs" aria-label=move_ui("Breadcrumb", "Brotkrumennavigation")>
            <ol><li><a href=crate::route::Route::Quick.href()>{move_ui("Tools", "Werkzeuge")}</a></li></ol>
        </nav>
    }
    .into_any()
}
