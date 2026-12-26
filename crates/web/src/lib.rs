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

pub mod also_available;
mod animal_companion;
pub mod app;
pub mod archetypes;
mod attack_routine;
mod backup;
mod bold_features;
pub mod book_code;
pub mod book_list;
pub mod book_presets;
pub mod book_share;
pub mod book_source;
pub mod chapter_text;
pub mod class_options;
pub mod class_sections;
pub mod class_summary;
pub mod content_cache;
pub mod density;
pub mod diagnostics;
mod dice;
pub mod discovery;
mod encounter;
pub mod facets;
pub mod favored_options;
pub mod fmt;
pub mod focus_guard;
mod fractional_bonuses;
pub mod graph;
pub mod gunzip;
pub mod install;
pub mod js;
pub mod library;
pub mod linked;
pub mod list_filter;
mod load_once;
pub mod lru;
pub mod membership;
pub mod option_list;
pub mod outline;
pub mod page_index;
pub mod panic_notice;
pub mod picks;
pub mod powers;
pub mod printings;
pub mod pwa;
mod quick_reference;
pub mod race_build;
pub mod race_sections;
pub mod race_summary;
pub mod rating;
pub mod reading;
pub mod reading_place;
pub mod report;
pub mod restore;
pub mod revisions;
pub mod route;
pub mod row_parents;
mod rule_texts;
pub mod scroll_mark;
mod search_run;
mod short_view;
pub mod single_file;
mod spell_row;
mod spell_table;
mod spellcasting;
pub mod store;
pub mod theme;
pub mod updates;
pub mod views;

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
