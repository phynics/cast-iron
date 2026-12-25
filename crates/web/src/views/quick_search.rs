//! Quick search: the full-screen layer that the header search icon opens.
//!
//! The layer is one native modal `<dialog>`, mounted once in the Reader frame. It holds the only
//! search field outside the results page, so the header never keeps a typed query. Opening it
//! pushes one history entry, so Back closes the layer and returns to the page that was open, with
//! its scroll position. Submitting replaces that entry with the destination, so Back from the
//! results leaves no extra step behind.

use crate::discovery::Discovery;
use crate::js;
use crate::library::{Library, use_library};
use crate::route::{self, Route, use_route};
use crate::store::{self, ContinuePoint};
use crate::views::continue_reading;
use crate::views::dialog_entries::DialogEntries;
use crate::views::icons;
use crate::views::quick_rows::{
    self, GroupKind, List, MAX_SUGGESTIONS, Row, Suggestion, ViewedRow, dedupe_hits,
    shortest_completion_first, step, valid_active,
};
use crate::views::recent::{self, Recent};
use crate::views::recent_searches::{self, RecentSearch, normalize};
use crate::views::scope::{Scope, ScopePill};
use crate::views::search::discovery_for;
use crate::views::util::{addon_name, kind_and_book, kind_name, typing_pause};
use cast_iron_schema::{EntryId, EntryKind};
use cast_iron_search::Query;
use leptos::prelude::*;
use leptos::task::spawn_local;
use std::rc::Rc;
use wasm_bindgen::JsCast;

/// The id of the header button, which receives focus when the layer closes.
pub const OPEN_BUTTON_ID: &str = "quick-search-open";
/// The longest pause after a key press before the suggestions are looked up.
pub const SUGGEST_DEBOUNCE_MS: u32 = 100;
/// How many ranked hits to read before the reprints are collapsed into suggestions.
const LOOKUP_LIMIT: usize = 64;
/// Searches offered when the reader has nothing recent to repeat.
pub const STARTERS: [&str; 4] = ["fireball", "grapple", "cure light", "dragon"];

/// The state of the layer. Provided once by [`QuickSearchLayer`]; every field is `Copy`.
#[derive(Clone, Copy)]
pub struct QuickSearch {
    open: RwSignal<bool>,
    text: RwSignal<String>,
    dialog: NodeRef<leptos::html::Dialog>,
    input: NodeRef<leptos::html::Input>,
    /// The control that had focus when the layer opened. Focus returns to it.
    opener: StoredValue<Option<web_sys::HtmlElement>, LocalStorage>,
    /// The history entry that the layer has while it is open.
    entries: DialogEntries,
    /// The page scroll position at open, restored when the layer is cancelled.
    scroll: StoredValue<(f64, f64)>,
    /// Counts openings, so a late timer from one opening cannot close the next.
    session: StoredValue<u64>,
    /// The highlighted row, which the field names through `aria-activedescendant`.
    active: RwSignal<Option<usize>>,
    /// False after Escape closed the suggestion list, until the reader types or presses Down.
    list_open: RwSignal<bool>,
    suggestions: RwSignal<Vec<Suggestion>>,
    /// A corrected spelling of the typed text, offered when the lookup finds little.
    correction: RwSignal<Option<String>>,
    /// True while a suggestion lookup is waiting on the search index (#794).
    loading: RwSignal<bool>,
    /// True when the last finished lookup for typed text found no entry. It keeps its answer while
    /// the next lookup runs, so the line does not flicker as the reader types on.
    no_matches: RwSignal<bool>,
    inactive_count: RwSignal<usize>,
    reveal: RwSignal<bool>,
    recents: RwSignal<Vec<RecentSearch>>,
    /// The most recently read book's Continue row, when that book is active.
    continue_row: RwSignal<Option<ViewedRow>>,
    /// Whether Recently viewed shows every row or only the first five.
    viewed_expanded: RwSignal<bool>,
    /// Numbers the suggestion lookups, so a slow answer for an old text is dropped.
    lookup: StoredValue<u64>,
    /// How long the last lookup kept the page busy.
    lookup_ms: StoredValue<f64>,
    /// The page that is open, which the scope is taken from at opening.
    route: ReadSignal<Route>,
    /// The Reader's library, captured at setup so an event handler keeps the context it needs.
    library: StoredValue<Library, LocalStorage>,
    /// The AppCtx, captured at setup so global keydown handlers keep the context (#795).
    app: StoredValue<crate::app::AppCtx, LocalStorage>,
    /// Bumps once lazy `aliases.json` finishes loading for a legacy recent id (#795).
    aliases_ready: RwSignal<u32>,
    /// What the search is limited to. Set at opening from a list page; the reader removes it
    /// with the pill. It limits the suggestions and the results page that Enter opens.
    scope: RwSignal<Option<Scope>>,
}

pub fn use_quick_search() -> QuickSearch {
    expect_context::<QuickSearch>()
}

/// The recently viewed rows the library still shows: aliases resolve to their canonical entry,
/// and a retired entry, an unknown id or an entry whose book is inactive is left out.
fn viewed_rows(library: &Library, recents: &[Recent]) -> Vec<ViewedRow> {
    quick_rows::visible_viewed(recents, |stored| {
        let id = continue_reading::live_target(library, stored)?;
        if !library.is_entry_active(&id) {
            return None;
        }
        let stub = library.stub(&id)?;
        let book = library
            .entry_row_book(&id)
            .and_then(|source| library.source(source))
            .map(|source| source.title.clone());
        let kind = kind_name(stub.kind);
        let detail = match book {
            Some(book) => format!("{kind} · {book}"),
            None => kind.to_string(),
        };
        Some(ViewedRow {
            id,
            title: stub.title.clone(),
            detail,
            book: None,
            place: None,
        })
    })
}

/// The Continue row for the most recently read book, when that book is active. The entry title
/// is the muted line; the book stays in the link so opening the row keeps the reading context.
fn continue_viewed_row(library: &Library, points: &[ContinuePoint]) -> Option<ViewedRow> {
    let active: Vec<ContinuePoint> = points
        .iter()
        .filter(|point| library.book_active(&point.source))
        .cloned()
        .collect();
    let point = store::latest_continue_point(&active)?;
    let source = library.source(&point.source)?;
    let id = continue_reading::live_target(library, &point.entry_id)?;
    if !library.is_entry_active(&id) {
        return None;
    }
    let stub = library.stub(&id)?;
    Some(ViewedRow {
        id,
        title: format!("Continue {}", source.title),
        detail: stub.title.clone(),
        book: Some(point.source.clone()),
        place: point.place.clone(),
    })
}

/// Forgets one recently viewed entry, including any stored row that resolves to it through an
/// alias, and writes the shortened list.
fn remove_viewed(recents: RwSignal<Vec<Recent>>, library: &Library, id: EntryId) {
    let library = library.clone();
    spawn_local(async move {
        recent::remove(recents, move |stored| library.resolves_to(stored, &id)).await;
    });
}

/// Keeps Tab and Shift+Tab inside the layer. A modal dialog already blocks the page behind it,
/// but a browser lets focus leave through its own toolbar; the reader should wrap instead.
pub(super) fn wrap_tab_focus(dialog: &web_sys::HtmlDialogElement, event: &web_sys::KeyboardEvent) {
    let Ok(list) = dialog.query_selector_all("input:not([disabled]), button:not([disabled]), select:not([disabled]), textarea:not([disabled]), a[href], summary")
    else {
        return;
    };
    let controls: Vec<web_sys::HtmlElement> = (0..list.length())
        .filter_map(|index| list.item(index))
        .filter_map(|node| node.dyn_into::<web_sys::HtmlElement>().ok())
        .filter(|control| control.offset_width() > 0 || control.offset_height() > 0)
        .collect();
    let (Some(first), Some(last)) = (controls.first(), controls.last()) else {
        return;
    };
    let active = web_sys::window()
        .and_then(|window| window.document())
        .and_then(|document| document.active_element());
    let at = |control: &web_sys::HtmlElement| {
        active
            .as_ref()
            .is_some_and(|active| control.is_same_node(Some(active)))
    };
    let (edge, target) = if event.shift_key() {
        (first, last)
    } else {
        (last, first)
    };
    if at(edge) {
        event.prevent_default();
        let _ = target.focus();
    }
}

/// Focuses `element` without scrolling the page: the reader's scroll position is restored on its
/// own, and a sticky header control would otherwise pull the page toward its natural position.
fn focus_element(element: &web_sys::HtmlElement) {
    if element.is_connected() {
        let options = web_sys::FocusOptions::new();
        options.set_prevent_scroll(true);
        let _ = element.focus_with_options(&options);
    }
}

impl QuickSearch {
    /// Creates the state and provides it to the components below. Call once, in the Reader.
    pub fn provide() -> Self {
        let quick = Self::new();
        provide_context(quick);
        quick
    }

    fn new() -> Self {
        Self {
            open: RwSignal::new(false),
            text: RwSignal::new(String::new()),
            dialog: NodeRef::new(),
            input: NodeRef::new(),
            opener: StoredValue::new_local(None),
            entries: DialogEntries::over_any_page(route::QUICK_SEARCH_FIELD),
            scroll: StoredValue::new((0.0, 0.0)),
            session: StoredValue::new(0),
            active: RwSignal::new(None),
            list_open: RwSignal::new(true),
            suggestions: RwSignal::new(Vec::new()),
            correction: RwSignal::new(None),
            loading: RwSignal::new(false),
            no_matches: RwSignal::new(false),
            inactive_count: RwSignal::new(0),
            reveal: RwSignal::new(false),
            recents: RwSignal::new(Vec::new()),
            continue_row: RwSignal::new(None),
            viewed_expanded: RwSignal::new(false),
            lookup: StoredValue::new(0),
            lookup_ms: StoredValue::new(0.0),
            route: use_route(),
            library: StoredValue::new_local(use_library()),
            app: StoredValue::new_local(crate::app::use_app()),
            aliases_ready: RwSignal::new(0),
            scope: RwSignal::new(None),
        }
    }

    pub fn is_open(self) -> bool {
        self.open.get_untracked()
    }

    /// Focuses and selects the Quick search input when the layer is already open (#782).
    pub fn focus_input(self) {
        if let Some(input) = self.input.get_untracked() {
            let _ = input.focus();
            input.select();
        }
    }

    /// Opens the layer and focuses its field. Call it from the event handler that the reader's
    /// tap or key press runs, not from an effect: a phone shows the keyboard only for a focus
    /// that happens inside the gesture.
    pub fn open(self) {
        if self.open.get_untracked() {
            return;
        }
        let Some(dialog) = self.dialog.get_untracked() else {
            return;
        };
        let Some(window) = web_sys::window() else {
            return;
        };
        let opener = window
            .document()
            .and_then(|document| document.active_element())
            .and_then(|element| element.dyn_into::<web_sys::HtmlElement>().ok())
            .filter(|element| element.tag_name() != "BODY");
        self.opener.set_value(opener);
        self.scroll.set_value((
            window.scroll_x().unwrap_or(0.0),
            window.scroll_y().unwrap_or(0.0),
        ));
        self.entries.open_new();
        self.session.update_value(|session| *session += 1);
        self.text.set(String::new());
        self.active.set(None);
        self.list_open.set(true);
        // A list page hands its kind to the search; every other page searches everything. A
        // book-filtered list also names its book in the pill, so read the title from the library.
        let scope = Scope::of_page(&self.route.get_untracked()).map(|scope| {
            let title = scope.source.as_deref().and_then(|source| {
                crate::library::use_library()
                    .source(source)
                    .map(|s| s.title.clone())
            });
            scope.with_source_title(title)
        });
        let by_newer_facet = scope.as_ref().is_some_and(|scope| {
            scope
                .facets
                .iter()
                .any(|(field, _)| super::search::newer_facet(field, &[scope.kind]).is_some())
        });
        self.scope.set(scope);
        if by_newer_facet {
            // The pill names a group by its label, which comes from `option-groups.json`. A
            // library compiled before the index held the group or the trait's race cannot search
            // by them, so the scope falls back to the kind.
            let library = self.library.get_value();
            spawn_local(async move {
                let _ = library.option_groups().await;
                let Ok(index) = library.search_index().await else {
                    return;
                };
                self.scope.try_update(|scope| {
                    if let Some(scope) = scope.as_mut() {
                        super::search::drop_unindexed(&mut scope.facets, &[scope.kind], &index);
                    }
                });
            });
        }
        self.continue_row.set(None);
        self.viewed_expanded.set(false);
        self.loading.set(false);
        self.inactive_count.set(0);
        self.reveal.set(false);
        self.open.set(true);
        // Load what the first suggestions need while the reader reaches for the keys (#794).
        {
            let library = self.library.get_value();
            spawn_local(async move {
                let _ = library.relations().await;
                let _ = library.option_groups().await;
                let _ = library.revisions().await;
                // Last, because a lookup waits for it: the files above are then there for it.
                let _ = library.search_index().await;
            });
        }
        spawn_local(async move {
            let list = recent_searches::load().await;
            self.recents.try_set(list);
        });
        {
            let library = self.library.get_value();
            let app = self.app.get_value();
            if !library.aliases_loaded()
                && app
                    .recents
                    .with_untracked(|r| r.iter().any(|x| library.stub(&x.id).is_none()))
            {
                let alias_library = library.clone();
                spawn_local(async move {
                    let _ = alias_library.ensure_aliases().await;
                    self.aliases_ready.try_update(|n| *n += 1);
                });
            }
            // The row can name the entry under the layer, so its place is written first.
            crate::reading_place::save();
            spawn_local(async move {
                let points = continue_reading::load(&library).await;
                if !library.aliases_loaded()
                    && points.iter().any(|p| library.stub(&p.entry_id).is_none())
                {
                    let _ = library.ensure_aliases().await;
                }
                self.continue_row
                    .try_set(continue_viewed_row(&library, &points));
            });
        }
        let _ = dialog.show_modal();
        if let Some(input) = self.input.get_untracked() {
            let _ = input.focus();
        }
    }

    /// Cancel, Escape and Back. Goes through the history entry when there is one, so the
    /// browser's own Back and this button end in the same place.
    fn dismiss(self) {
        if !self.open.get_untracked() {
            return;
        }
        if self.entries.holds_current() {
            route::go_back();
            // `popstate` closes the layer. If the browser never reports it, close anyway.
            let session = self.session.get_value();
            leptos::task::spawn_local(async move {
                js::sleep(400).await;
                if self.open.try_get_untracked() == Some(true)
                    && self.session.try_get_value() == Some(session)
                {
                    self.finish_close(true);
                }
            });
        } else {
            self.finish_close(true);
        }
    }

    /// Closes the layer. `restore` puts focus and scroll back where they were; leaving for
    /// another page does not, because that page takes focus itself.
    fn finish_close(self, restore: bool) {
        self.entries.forget();
        if let Some(dialog) = self.dialog.get_untracked()
            && dialog.open()
        {
            dialog.close();
        }
        self.open.set(false);
        self.text.set(String::new());
        self.scope.set(None);
        let opener = self.opener.try_update_value(Option::take).flatten();
        if !restore {
            return;
        }
        let target = opener.filter(|element| element.is_connected()).or_else(|| {
            web_sys::window()
                .and_then(|window| window.document())
                .and_then(|document| document.get_element_by_id(OPEN_BUTTON_ID))
                .and_then(|element| element.dyn_into::<web_sys::HtmlElement>().ok())
        });
        if let Some(target) = target {
            focus_element(&target);
        }
        let (x, y) = self.scroll.get_value();
        if let Some(window) = web_sys::window() {
            window.scroll_to_with_x_and_y(x, y);
        }
    }

    /// Leaves for `to`: the layer's history entry becomes that page, so Back goes to the page
    /// that was open before the layer.
    fn go(self, to: Route) {
        let replace = self.entries.holds_current();
        self.finish_close(false);
        if replace {
            // The layer's entry becomes another page, so it starts without the old page's state.
            route::replace_as_new_page(&to);
        } else {
            route::navigate(&to);
        }
    }

    /// Runs a search for `text` in the scope the layer has: remembers it with that scope, then
    /// opens the results page.
    fn search(self, text: &str) {
        self.run(RecentSearch::new(text, self.scope.get_untracked()));
    }

    /// Runs a search in the scope it carries. A recent search brings its own scope, whatever
    /// the page the layer opened from.
    fn run(self, search: RecentSearch) {
        if search.text.is_empty() {
            return;
        }
        let route = search.route();
        spawn_local(async move {
            recent_searches::record(&search.text, search.scope).await;
        });
        self.go(route);
    }

    fn submit(self) {
        let text = self.text.get_untracked();
        self.search(&text);
    }

    fn open_row(self, row: &Row) {
        match row {
            Row::Entry(suggestion) => self.go(Route::Entry {
                id: suggestion.id.clone(),
                anchor: suggestion.anchor.clone(),
                book: None,
                section: None,
                arch: Default::default(),
            }),
            Row::Continue(viewed) => {
                let to = Route::Entry {
                    id: viewed.id.clone(),
                    anchor: None,
                    book: viewed.book.clone(),
                    section: None,
                    arch: Default::default(),
                };
                route::continue_at(to.clone(), viewed.place.clone());
                self.go(to);
            }
            Row::Viewed(viewed) => self.go(Route::Entry {
                id: viewed.id.clone(),
                anchor: None,
                book: None,
                section: None,
                arch: Default::default(),
            }),
            Row::Correction(text) | Row::SeeAll(text) | Row::Starter(text) => self.search(text),
            Row::Reference => self.go(Route::Quick),
            Row::Search(search) => self.run(search.clone()),
        }
    }

    /// True while the suggestion list is shown for typed text, which Escape closes before it
    /// closes the layer.
    fn suggestions_shown(self) -> bool {
        self.list_open.get_untracked() && self.text.with_untracked(|text| !text.trim().is_empty())
    }

    fn focus_field(self) {
        if let Some(input) = self.input.get_untracked() {
            let _ = input.focus();
        }
    }
}

/// The header button that opens Quick search. On the results page, which already has the one
/// search field, it focuses that field instead.
#[component]
pub fn QuickSearchButton() -> impl IntoView {
    let quick = use_quick_search();
    let current = use_route();
    view! {
        <button
            id=OPEN_BUTTON_ID
            class="header-search-btn"
            type="button"
            aria-label="Search"
            // On the results page the button only focuses that page's field.
            aria-haspopup=move || {
                (!matches!(current.get(), Route::Search { .. })).then_some("dialog")
            }
            on:click=move |_| {
                if matches!(current.get_untracked(), Route::Search { .. }) {
                    focus_results_field();
                } else {
                    quick.open();
                }
            }
        >
            {icons::search()}
        </button>
    }
}

/// Focuses and selects the field of the results page.
pub fn focus_results_field() -> bool {
    let Some(input) = web_sys::window()
        .and_then(|window| window.document())
        .and_then(|document| document.get_element_by_id("search-input"))
        .and_then(|element| element.dyn_into::<web_sys::HtmlInputElement>().ok())
    else {
        return false;
    };
    let _ = input.focus();
    input.select();
    true
}

fn option_id(index: usize) -> String {
    format!("quick-search-option-{index}")
}

/// The label of the action that adds the inactive matches. A lookup stops at [`LOOKUP_LIMIT`], so
/// a count that reached it is not the total, and the label gives no number.
fn show_inactive_label(count: usize) -> String {
    if count >= LOOKUP_LIMIT {
        return "Show matches from inactive books".to_string();
    }
    format!(
        "Show {} from inactive books",
        crate::fmt::pluralize(count, "match", "matches")
    )
}

/// Keeps the highlighted row in view as Up and Down move it.
fn reveal_option(index: usize) {
    if let Some(element) = web_sys::window()
        .and_then(|window| window.document())
        .and_then(|document| document.get_element_by_id(&option_id(index)))
    {
        let options = web_sys::ScrollIntoViewOptions::new();
        options.set_block(web_sys::ScrollLogicalPosition::Nearest);
        element.scroll_into_view_with_scroll_into_view_options(&options);
    }
}

/// Reads the suggestions for the typed text from the search engine, over the active books.
fn watch_suggestions(quick: QuickSearch) {
    let library = use_library();
    let cache = StoredValue::new_local(None::<(u64, Rc<Discovery>)>);
    crate::views::util::effect(move || {
        let query = quick.text.with(|text| normalize(text));
        let scope = quick.scope.get();
        let include = quick.reveal.get();
        let revision = library.selection_revision().get();
        let id = quick.lookup.get_value() + 1;
        quick.lookup.set_value(id);
        if !quick.open.get() || query.is_empty() {
            quick.suggestions.set(Vec::new());
            quick.correction.set(None);
            quick.loading.set(false);
            quick.inactive_count.set(0);
            quick.no_matches.set(false);
            return;
        }
        let discovery = discovery_for(&library, cache, revision);
        let library = library.clone();
        let pause = typing_pause(quick.lookup_ms.get_value(), 0, SUGGEST_DEBOUNCE_MS);
        spawn_local(async move {
            // A newer keystroke makes this lookup stale. Keys that arrived while the last lookup
            // ran are handled before this one starts, so only the newest of them is looked up.
            js::sleep(pause).await;
            if quick.lookup.try_get_value() != Some(id) {
                return;
            }
            quick.loading.try_set(true);
            let began = crate::diagnostics::now();
            let typed = query.clone();
            let query = Query {
                text: query,
                filters: scope.map(|scope| scope.filters()).unwrap_or_default(),
                limit: LOOKUP_LIMIT,
            };
            let filters = query.filters.clone();
            let index = library.search_index().await;
            // Every key pressed while the index loads waits here. Only the newest goes on.
            if quick.lookup.try_get_value() != Some(id) {
                return;
            }
            // A mythic suggestion names its label instead of the kind while its base's book may
            // be inactive, so the labels read the whole graph. A class option names its group,
            // which comes from the small derived index.
            let relations = library.relations().await.ok().flatten();
            let option_groups = library.option_groups().await.ok().flatten();
            let revisions = library.revisions().await.ok().flatten();
            // A key that came while those files loaded has its own lookup.
            if quick.lookup.try_get_value() != Some(id) {
                return;
            }
            let engine_began = crate::diagnostics::now();
            let hits = discovery.search_summaries(&query).await;
            let (Ok(index), Ok(hits)) = (index, hits) else {
                quick.loading.try_set(false);
                return;
            };
            let engine_ms = crate::diagnostics::now() - engine_began;
            // One suggestion per feat, under the original id, when a revision is in force.
            let hits = match revisions.as_ref() {
                Some(revisions) => crate::revisions::effective_hits(hits, revisions.view(), |id| {
                    discovery.is_eligible(id)
                }),
                None => hits,
            };
            let fixed = discovery
                .suggest_correction(&typed, &filters, false, hits.len())
                .await
                .ok()
                .flatten()
                .map(|correction| correction.text);
            let mut hits = dedupe_hits(shortest_completion_first(hits, &typed), MAX_SUGGESTIONS);
            // Apply the inactive predicate before the limit, even when active hits fill the list.
            let mut inactive_count = 0usize;
            if library.has_inactive_books() {
                let mut extra = discovery.inactive_summaries(&index, &query);
                let capped = extra.len() >= LOOKUP_LIMIT;
                if let Some(state) = &revisions {
                    extra.retain(|hit| !state.hides(&hit.id));
                }
                // One count per title and kind, as the rows and the results page show them.
                let extra = dedupe_hits(shortest_completion_first(extra, &typed), usize::MAX);
                // A capped lookup stays capped when a revision hides some of its hits.
                inactive_count = match extra.len() {
                    1.. if capped => LOOKUP_LIMIT,
                    n => n,
                };
                if include {
                    hits.extend(extra.into_iter().take(MAX_SUGGESTIONS));
                }
            }
            let highlighter = index.highlighter(&query);
            let list: Vec<Suggestion> = hits
                .into_iter()
                .filter_map(|summary| {
                    let mut hit = summary.into_hit();
                    index.materialize_name(&highlighter, &mut hit);
                    let id = EntryId::parse(hit.id.clone()).ok()?;
                    let kind = EntryKind::from_slug(&hit.kind).map_or("", kind_name);
                    let addon = relations
                        .as_ref()
                        .and_then(|relations| relations.addon_label(&id))
                        .map(addon_name);
                    let group = option_groups
                        .as_ref()
                        .and_then(|index| crate::class_options::group_of(index, &id))
                        .map(|group| group.singular.as_str());
                    let row_kind = match (addon, group) {
                        (Some(label), _) => label,
                        (None, Some(group)) => group,
                        (None, None) => kind,
                    };
                    let kind_label = match (&hit.alias, super::search::row_parent(&library, &id)) {
                        (Some(alias), _) => format!("{row_kind} — {alias}"),
                        (None, Some(parent)) => format!("{row_kind} · {parent}"),
                        (None, None) => row_kind.to_owned(),
                    };
                    // The row that names a section opens there, as the results page does.
                    let anchor = hit.alias.clone().filter(|_| {
                        hit.kind == EntryKind::Rule.slug()
                            || super::search::feature_alias_kind(&hit.kind)
                    });
                    // The row names the book that revised it, else one member book (the same rule
                    // as the search result rows).
                    let source_id = match library.stub(&id) {
                        Some(stub) => crate::membership::listed_book(
                            crate::membership::revision_source(stub, &hit.source),
                            stub,
                            &[],
                            || library.row_book(stub),
                        ),
                        None => Some(hit.source.as_str()),
                    };
                    let book = source_id.map(|id| {
                        library
                            .source(id)
                            .map_or(id, |source| source.title.as_str())
                    });
                    let inactive = !discovery.is_eligible(&hit.id);
                    let mut detail = kind_and_book(&kind_label, book);
                    if inactive {
                        detail.push_str(" · Inactive");
                    }
                    let detail_matches = index.snippet_for(&highlighter, &detail).matches;
                    Some(Suggestion {
                        inactive,
                        id,
                        title: hit.title,
                        title_matches: hit.title_matches,
                        detail,
                        detail_matches,
                        anchor,
                    })
                })
                .collect();
            // Only the newest lookup may show: the reader has typed on since the others began.
            if quick.lookup.try_get_value() == Some(id) {
                let shown = list.len();
                quick.loading.try_set(false);
                quick.inactive_count.try_set(inactive_count);
                quick.correction.try_set(fixed);
                quick.no_matches.try_set(list.is_empty());
                quick.suggestions.try_set(list);
                // Recorded two frames later, if no newer lookup replaced this one (#423).
                crate::diagnostics::record_search_painted(
                    crate::diagnostics::SearchKind::Quick,
                    crate::diagnostics::SearchSample {
                        query_chars: u32::try_from(typed.chars().count()).unwrap_or(u32::MAX),
                        hits: u32::try_from(shown).unwrap_or(u32::MAX),
                        engine_ms,
                        ..Default::default()
                    },
                    began,
                    move || quick.lookup.try_get_value() == Some(id),
                );
                // The rows are drawn before this timer runs, so the time includes them.
                js::sleep(0).await;
                quick
                    .lookup_ms
                    .try_set_value(crate::diagnostics::now() - engine_began);
            }
        });
    });
}

/// The layer itself. Mount it once, inside the Reader frame.
#[component]
pub fn QuickSearchLayer() -> impl IntoView {
    let quick = use_quick_search();
    let route = use_route();

    // Back, or the browser's close request, ends the layer through the history entry.
    quick.entries.watch(
        move |_| {
            if quick.open.get_untracked() {
                quick.finish_close(true);
            }
        },
        // Forward to the entry of a closed layer shows the page alone.
        || true,
    );

    // A route change that the layer did not make, such as a typed address, closes it.
    Effect::new(move |previous: Option<Route>| {
        let now = route.get();
        if previous.is_some_and(|before| before != now) && quick.open.get_untracked() {
            quick.finish_close(false);
        }
        now
    });

    watch_suggestions(quick);

    let app = crate::app::use_app();
    let library = use_library();
    let memo_library = library.clone();
    let list = Memo::new(move |_| {
        // The active-book choice decides which visits are visible, so read its revision too.
        let _ = memo_library.selection_revision().get();
        let _ = quick.aliases_ready.get();
        let text = quick.text.get();
        let suggestions = quick.suggestions.get();
        let correction = quick.correction.get();
        let recents = quick.recents.get();
        let continue_row = quick.continue_row.get();
        let expanded = quick.viewed_expanded.get();
        // A scope means the reader came from a list to search it; the Tools page is for
        // nowhere in particular, so it shows only in an unscoped layer.
        let reference = quick.scope.with(Option::is_none);
        let viewed = app
            .recents
            .with(|recents| viewed_rows(&memo_library, recents));
        quick_rows::list(
            &text,
            &suggestions,
            correction.as_deref(),
            &recents,
            &STARTERS,
            continue_row,
            &viewed,
            expanded,
            reference,
        )
    });
    // The rows changed under the highlight, so it may name a row that is gone or a different
    // one. Drop it: Enter then searches the text instead of opening a row the reader did not see.
    crate::views::util::effect(move || {
        list.track();
        quick.active.set(None);
    });
    // The list is a popup only while the reader types. Recent searches, starter searches and
    // recently viewed entries are the content of the empty layer, so they stay expanded.
    let expanded = move || {
        let list = list.get();
        !list.is_empty() && (!list.is_typing() || quick.list_open.get())
    };
    let move_highlight = move |down: bool| {
        quick.list_open.set(true);
        let len = list.with_untracked(List::len);
        let next = step(quick.active.get_untracked(), len, down);
        quick.active.set(next);
        if let Some(index) = next {
            reveal_option(index);
        }
    };
    let remove_recent = move |search: RecentSearch| {
        spawn_local(async move {
            if let Some(list) = recent_searches::remove(&search).await {
                quick.recents.try_set(list);
            }
        });
        quick.focus_field();
    };
    let clear_recents = move |_| {
        spawn_local(async move {
            recent_searches::clear().await;
            quick.recents.try_set(Vec::new());
        });
        quick.focus_field();
    };
    let clear_viewed = move |_| {
        // Empty the screen now; the writes below are the durable copies.
        app.recents.set(Vec::new());
        quick.continue_row.set(None);
        quick.viewed_expanded.set(false);
        spawn_local(async move {
            recent::clear(app.recents).await;
            let _ = store::clear_continue_points().await;
        });
        quick.focus_field();
    };

    view! {
        <dialog
            node_ref=quick.dialog
            class="quick-search"
            aria-label="Quick search"
            aria-modal="true"
            // Escape, and a phone's Back button, ask the dialog to cancel. The layer closes
            // itself so that its history entry goes too.
            on:cancel=move |ev: web_sys::Event| {
                ev.prevent_default();
                quick.dismiss();
            }
            on:keydown=move |ev| {
                match ev.key().as_str() {
                    // The first Escape closes the suggestion list, the second closes the layer.
                    "Escape" => {
                        ev.prevent_default();
                        if quick.suggestions_shown() {
                            quick.list_open.set(false);
                            quick.active.set(None);
                            // The list can hold the focused control, "Show matches…" (#974).
                            quick.focus_field();
                        } else {
                            quick.dismiss();
                        }
                    }
                    "Tab" => {
                        if let Some(dialog) = quick.dialog.get_untracked() {
                            wrap_tab_focus(&dialog, &ev);
                        }
                    }
                    _ => {}
                }
            }
            on:close=move |_| quick.dismiss()
        >
            <form class="quick-search-bar" role="search" on:submit=move |ev| {
                ev.prevent_default();
                quick.submit();
            }>
                <div class="search-field">
                    {icons::search_field()}
                    <input
                        id="quick-search-input"
                        node_ref=quick.input
                        type="search"
                        role="combobox"
                        aria-label=move || {
                            quick.scope.with(|scope| {
                                scope.as_ref().map_or_else(
                                    || "Search the rules".to_string(),
                                    Scope::placeholder,
                                )
                            })
                        }
                        aria-autocomplete="list"
                        // Name the lists only while they are rendered and shown.
                        aria-controls=move || {
                            (quick.open.get() && expanded()).then(|| {
                                list.with(|list| {
                                    list.groups
                                        .iter()
                                        .map(|group| format!("quick-search-list-{}", group.kind.slug()))
                                        .collect::<Vec<_>>()
                                        .join(" ")
                                })
                            })
                        }
                        aria-expanded=move || expanded().to_string()
                        aria-activedescendant=move || {
                            let len = list.with(List::len);
                            valid_active(quick.active.get(), len)
                                .filter(|_| expanded())
                                .map(option_id)
                        }
                        placeholder=move || {
                            quick.scope.with(|scope| {
                                scope.as_ref().map_or_else(
                                    // The field is narrow beside Cancel on a phone.
                                    || "Search the rules".to_string(),
                                    Scope::placeholder,
                                )
                            })
                        }
                        autocomplete="off"
                        autocapitalize="off"
                        spellcheck="false"
                        enterkeyhint="search"
                        prop:value=move || quick.text.get()
                        on:input=move |ev| {
                            quick.reveal.set(false);
                            quick.inactive_count.set(0);
                            quick.text.set(event_target_value(&ev));
                            quick.active.set(None);
                            quick.list_open.set(true);
                        }
                        on:keydown=move |ev| {
                            match ev.key().as_str() {
                                "ArrowDown" | "ArrowUp" => {
                                    ev.prevent_default();
                                    move_highlight(ev.key() == "ArrowDown");
                                }
                                // A highlighted row opens itself; without one, Enter submits the text.
                                "Enter" if !ev.is_composing() => {
                                    let row = quick.active.get_untracked().filter(|_| expanded()).and_then(|index| {
                                        list.with_untracked(|list| list.row(index).cloned())
                                    });
                                    if let Some(row) = row {
                                        ev.prevent_default();
                                        quick.open_row(&row);
                                    }
                                }
                                // Delete forgets the highlighted recent search or visit.
                                "Delete" if quick.text.with_untracked(|text| text.is_empty()) => {
                                    let row = quick.active.get_untracked().and_then(|index| {
                                        list.with_untracked(|list| list.row(index).cloned())
                                    });
                                    match row {
                                        Some(Row::Search(search)) => {
                                            ev.prevent_default();
                                            quick.active.set(None);
                                            remove_recent(search);
                                        }
                                        Some(Row::Viewed(viewed)) => {
                                            ev.prevent_default();
                                            quick.active.set(None);
                                            remove_viewed(app.recents, &library, viewed.id);
                                            quick.focus_field();
                                        }
                                        _ => {}
                                    }
                                }
                                _ => {}
                            }
                        }
                    />
                    <Show when=move || quick.text.with(|text| !text.is_empty())>
                        <button class="search-clear" type="button" aria-label="Clear search"
                            on:click=move |_| {
                                quick.text.set(String::new());
                                quick.focus_field();
                            }>
                            {icons::close()}
                        </button>
                    </Show>
                </div>
                <button class="btn quick-search-cancel" type="button" on:click=move |_| quick.dismiss()>
                    "Cancel"
                </button>
            </form>
            // The scope sits under the field, where a reader looks next, and one tap removes it.
            {move || quick.scope.get().map(|scope| view! {
                <div class="quick-search-scope" role="group" aria-label="Search scope">
                    <span class="quick-search-scope-label">"Searching in"</span>
                    <ScopePill scope on_remove=Callback::new(move |()| {
                        quick.reveal.set(false);
                        quick.scope.set(None);
                        quick.focus_field();
                    }) />
                </div>
            })}
            <p class="sr-only" role="status">
                {move || {
                    // Say nothing while the list is closed: it shows no suggestions.
                    let typed = quick.text.with(|text| !text.trim().is_empty());
                    (typed && expanded()).then(|| {
                        let count = match quick.suggestions.with(Vec::len) {
                            0 => "No suggestions".to_string(),
                            1 => "1 suggestion".to_string(),
                            n => format!("{} suggestions", crate::fmt::count(n)),
                        };
                        match quick.correction.get() {
                            Some(fixed) => format!("{count}. Did you mean {fixed}?"),
                            None => count,
                        }
                    })
                }}
            </p>
            <Show when=move || quick.open.get()>
                <div class="quick-search-body">
                    {move || {
                        let list = list.get();
                        let viewed_total = list.viewed_total;
                        let hidden_viewed = list.hidden_viewed;
                        let mut index = 0;
                        let groups = list.groups.into_iter().map(|group| {
                            let label = group.kind.label();
                            let heading_id = format!("quick-search-heading-{}", group.kind.slug());
                            let list_id = format!("quick-search-list-{}", group.kind.slug());
                            let heading = if matches!(group.kind, GroupKind::Suggestions | GroupKind::Reference) {
                                // The suggestion popup and the Tools row have no visible
                                // heading, but each listbox still needs a name.
                                view! { <h2 class="sr-only" id=heading_id.clone()>{label}</h2> }
                                    .into_any()
                            } else {
                                let clear = match group.kind {
                                    GroupKind::Recent => Some(view! {
                                        <button class="quick-search-clear-all" type="button"
                                            on:click=clear_recents>"Clear"</button>
                                    }.into_any()),
                                    GroupKind::Viewed => Some(view! {
                                        <button class="quick-search-clear-all" type="button"
                                            on:click=clear_viewed>"Clear"</button>
                                    }.into_any()),
                                    _ => None,
                                };
                                view! {
                                    <div class="quick-search-heading-row">
                                        <h2 class="quick-search-heading" id=heading_id.clone()>{label}</h2>
                                        {clear}
                                    </div>
                                }.into_any()
                            };
                            let pairs = group.rows.into_iter().map(|row| {
                                let i = index;
                                index += 1;
                                let remove = match &row {
                                    Row::Search(search) => {
                                        let search = search.clone();
                                        let name = format!("Remove “{}” from recent searches", search.name());
                                        Some(view! {
                                            <button class="quick-search-remove" type="button" aria-label=name
                                                on:click=move |_| remove_recent(search.clone())>
                                                {icons::close()}
                                            </button>
                                        }.into_any())
                                    }
                                    Row::Viewed(viewed) => {
                                        let id = viewed.id.clone();
                                        let name = format!("Remove “{}” from recently viewed", viewed.title);
                                        Some(view! {
                                            <button class="quick-search-remove" type="button" aria-label=name
                                                on:click=move |_| {
                                                    let library = quick.library.get_value();
                                                    remove_viewed(app.recents, &library, id.clone());
                                                    quick.focus_field();
                                                }>
                                                {icons::close()}
                                            </button>
                                        }.into_any())
                                    }
                                    _ => None,
                                };
                                let body = match &row {
                                    Row::Entry(suggestion) => view! {
                                        <span class="quick-search-name">
                                            {super::search::marked(&suggestion.title, &suggestion.title_matches)}
                                        </span>
                                        <span class="quick-search-meta">
                                            {super::search::marked(&suggestion.detail, &suggestion.detail_matches)}
                                        </span>
                                    }.into_any(),
                                    Row::Continue(viewed) | Row::Viewed(viewed) => view! {
                                        <span class="quick-search-name">{viewed.title.clone()}</span>
                                        <span class="quick-search-meta">{viewed.detail.clone()}</span>
                                    }.into_any(),
                                    Row::Correction(text) => view! {
                                        <span class="quick-search-name">
                                            "Did you mean "
                                            <span class="correction-text">{text.clone()}</span>
                                            "?"
                                        </span>
                                    }.into_any(),
                                    Row::SeeAll(text) => view! {
                                        <span class="quick-search-name">
                                            {quick_rows::see_all_label(text)}
                                        </span>
                                    }.into_any(),
                                    Row::Search(search) => view! {
                                        <span class="quick-search-name">{search.text.clone()}</span>
                                        {search.scope_label().map(|label| view! {
                                            <span class="quick-search-meta">{label}</span>
                                        })}
                                    }.into_any(),
                                    Row::Starter(text) => view! {
                                        <span class="quick-search-name">{text.clone()}</span>
                                    }.into_any(),
                                    Row::Reference => view! {
                                        <span class="quick-search-name">"Tools"</span>
                                        <span class="quick-search-meta">{quick_rows::REFERENCE_DETAIL}</span>
                                    }.into_any(),
                                };
                                let all = matches!(row, Row::SeeAll(_));
                                let correction = matches!(row, Row::Correction(_));
                                let reference = matches!(row, Row::Reference);
                                let item = view! {
                                    <li class="quick-search-item" role="presentation">
                                        <div
                                            id=option_id(i)
                                            class="quick-search-row"
                                            class:inactive-hit=matches!(&row, Row::Entry(s) if s.inactive)
                                            class:quick-search-all=all
                                            class:quick-search-correction=correction
                                            class:quick-search-reference=reference
                                            role="option"
                                            aria-selected=move || (quick.active.get() == Some(i)).to_string()
                                            // Keep focus in the field, so the keyboard stays open.
                                            on:mousedown=move |ev| ev.prevent_default()
                                            on:click=move |_| quick.open_row(&row)
                                        >
                                            {body}
                                        </div>
                                    </li>
                                };
                                (item, remove)
                            }).collect::<Vec<_>>();
                            // A listbox owns options only, so the remove buttons sit in a column
                            // beside it. Both share the rows of the group's grid (CSS subgrid).
                            let row_count = pairs.len();
                            let has_remove = pairs.iter().any(|(_, remove)| remove.is_some());
                            let mut items = Vec::with_capacity(row_count);
                            let mut removes = Vec::with_capacity(row_count);
                            for (item, remove) in pairs {
                                items.push(item);
                                removes.push(match remove {
                                    Some(button) => view! {
                                        <div class="quick-search-remove-cell">{button}</div>
                                    }.into_any(),
                                    None => view! {
                                        <span class="quick-search-remove-cell" aria-hidden="true"></span>
                                    }.into_any(),
                                });
                            }
                            let removes = has_remove.then(|| view! {
                                <div class="quick-search-removes" hidden=move || !expanded()>
                                    {removes}
                                </div>
                            });
                            view! {
                                {heading}
                                // The row count goes through the CSSOM: the page's CSP blocks a
                                // `style` attribute.
                                <div class="quick-search-group-body" class:has-removes=has_remove
                                    style:--quick-rows=row_count.to_string()>
                                    <ul id=list_id class="quick-search-list" role="listbox"
                                        aria-labelledby=heading_id hidden=move || !expanded()>
                                        {items}
                                    </ul>
                                    {removes}
                                </div>
                            }.into_any()
                        }).collect_view();
                        let more = (viewed_total > quick_rows::MAX_RECENT_VIEWED).then(|| view! {
                            <button
                                class="btn btn-quiet quick-search-more"
                                type="button"
                                aria-controls="quick-search-list-viewed"
                                aria-expanded=move || quick.viewed_expanded.get().to_string()
                                on:click=move |_| {
                                    quick.viewed_expanded.update(|open| *open = !*open);
                                    quick.focus_field();
                                }
                            >
                                {move || if quick.viewed_expanded.get() {
                                    "Show fewer".to_string()
                                } else {
                                    format!("Show more ({})", hidden_viewed)
                                }}
                            </button>
                        });
                        let loading = quick.loading.get()
                            && quick.suggestions.with(Vec::is_empty)
                            && !quick.text.with(|t| t.trim().is_empty());
                        let status = loading.then(|| view! {
                            <p class="quick-search-status muted">"Loading search index…"</p>
                        });
                        let count = quick.inactive_count.get();
                        let none = (quick.no_matches.get() && !loading && expanded()).then(|| {
                            let scope = quick.scope.get().map(|scope| scope.label());
                            let line = quick_rows::no_match_line(scope.as_deref(), count > 0);
                            view! { <p class="quick-search-status muted">{line}</p> }
                        });
                        // After the suggestions, so an active match always comes first (#917).
                        let inactive = (count > 0 && !loading && expanded()).then(|| {
                            view! {
                                <p class="quick-search-status">
                                    <button type="button" class="count-action"
                                        aria-expanded=move || quick.reveal.get().to_string()
                                        on:click=move |_| {
                                            quick.reveal.update(|show| *show = !*show);
                                            quick.focus_field();
                                        }>
                                        {move || if quick.reveal.get() {
                                            "Hide matches from inactive books".to_string()
                                        } else {
                                            show_inactive_label(count)
                                        }}
                                    </button>
                                </p>
                            }
                        });
                        view! {
                            {status}
                            {none}
                            <div class="quick-search-groups">{groups}</div>
                            {inactive}
                            <Show when=move || {
                                quick.viewed_expanded.get()
                                    && quick.text.with(|text| text.trim().is_empty())
                            }>
                                <p class="sr-only" role="status">
                                    {format!(
                                        "Showing all {} recently viewed entries",
                                        crate::fmt::count(viewed_total)
                                    )}
                                </p>
                            </Show>
                            {more}
                        }
                    }}
                </div>
            </Show>
        </dialog>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_count_at_the_lookup_limit_is_not_shown_as_a_total() {
        assert_eq!(show_inactive_label(1), "Show 1 match from inactive books");
        assert_eq!(
            show_inactive_label(LOOKUP_LIMIT - 1),
            "Show 63 matches from inactive books"
        );
        for count in [LOOKUP_LIMIT, LOOKUP_LIMIT + 1] {
            assert_eq!(
                show_inactive_label(count),
                "Show matches from inactive books"
            );
        }
    }
}
