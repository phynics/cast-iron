//! Cast Iron web client: platform layer.
//!
//! - [`route`]: hash routes. Pure parsing, plus `use_route`, `navigate`, scroll helpers.
//! - [`library`]: read access to the active library (catalog, entries, search, legal, and the
//!   schema-3 relation, spell-list, and book files). [`graph`]: pure lookups over those files.
//!   [`reading`]: one book's flattened Contents order, built once per active library.
//! - [`store`]: IndexedDB for bookmarks, collections, and preferences.
//! - [`install`]: the first-run and update installer.
//! - [`updates`]: the opt-out daily check for a newer library, and the state the header reads.
//! - [`app`]: the shell. [`views`]: one module per screen.
//!
//! The crate compiles for the host too, so the pure logic has native tests. Browser calls
//! panic if run natively; tests only touch the pure parts.

// Tests do not ship in the WASM, so `clippy.toml` does not bind them.
#![cfg_attr(test, allow(clippy::disallowed_methods))]
#![cfg_attr(not(test), deny(clippy::unwrap_used))]

mod also_available;
mod animal_companion;
mod app;
mod archetypes;
mod attack_routine;
mod backup;
mod bold_features;
mod book_code;
mod book_list;
mod book_presets;
mod book_share;
mod book_source;
mod chapter_text;
mod class_build;
mod class_options;
mod class_sections;
mod class_summary;
mod content_cache;
mod density;
mod diagnostics;
mod dice;
mod discovery;
mod encounter;
mod facets;
mod favored_options;
mod fmt;
mod focus_guard;
mod forms;
mod fractional_bonuses;
mod graph;
mod gunzip;
mod habitat;
mod install;
mod js;
mod library;
mod linked;
mod list_filter;
mod load_once;
mod lru;
mod membership;
mod option_list;
mod outline;
mod page_index;
mod panic_notice;
mod picks;
mod powers;
mod printings;
mod pwa;
mod quick_reference;
mod race_build;
mod race_sections;
mod race_summary;
mod rating;
mod reading;
mod reading_place;
mod report;
mod restore;
mod revisions;
mod route;
mod row_parents;
mod rule_texts;
#[cfg(not(feature = "single-file"))]
pub mod rules_language;
mod scroll_mark;
mod search_run;
mod short_view;
mod single_file;
mod spell_row;
mod spell_table;
mod spellcasting;
mod stat_search;
mod store;
mod summon;
mod theme;
mod updates;
pub mod ui_language;
mod views;
mod visitor;

/// Entry point for the browser build.
pub fn start() {
    panic_notice::install();
    theme::apply_mirrored();
    if let Some(shell) = web_sys::window()
        .and_then(|w| w.document())
        .and_then(|d| d.get_element_by_id("boot-shell"))
    {
        shell.remove();
    }
    leptos::mount::mount_to_body(app::App);
}
