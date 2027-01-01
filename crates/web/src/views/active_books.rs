//! Manage books (`#/books/manage`): the presets, the six groups of books with a switch each, and
//! sharing on one screen; the books of a group stand on `#/books/manage/<group>` (#1184). The old
//! address `#/books/active` parses to the same route.
//!
//! On a phone a group is a page over the groups, and its back button and the browser's Back return
//! to them. From 64rem the groups are a column at the left and the books of the open group stand
//! beside them, so opening one moves neither the page nor the focus.
//!
//! The page is a route, not local state: every change writes the stored choice at once through
//! `Library::update_active_books`, so nothing can be left half edited, a reload stays on the
//! page, and Settings can link to it. Books is the place to read; this is the place to change.
//! Undo reverses the last preset or group switch until the next change. The share section
//! (`share_set`) is split in two: its error and question sit on top, and its two rows after the
//! groups. Each side keeps its own Undo line. An Undo belongs to the selection revision that its
//! change produced (see [`Recent`]), so any later change that succeeds ends every Undo on the page,
//! and an Undo that was clicked while another change was saving does nothing.
//!
//! The switch of a group with only some books on is mixed (`indeterminate`), and turns them all on.
//! `Find a book` (#587) looks in every group, and on a phone's group page in that group.

use crate::book_presets::{self, Change, Preset};
use crate::focus_guard::{FocusTicket, Verdict, focus_by_id};
use crate::library::{Library, Planned, use_library};
use crate::route::{self, Route, replace, use_route};
use crate::ui_language::{UiLanguage, use_ui_language};
use crate::views::book_find::{self, Find, Page as FindPage};
use crate::views::book_series::{adventure_sections, display_title};
use crate::views::book_tier::Tier;
use crate::views::browse::{BookListEntry, book_groups, book_rows};
use crate::views::discovery_language::{label as ui_label, translate as ui_text};
use crate::views::icons;
use crate::views::share_set::share_parts;
use crate::views::spellcasting::plain_click;
use crate::views::util::{Shared, at_least_64rem, set_title};
use leptos::prelude::*;
use leptos::task::spawn_local;
use std::cell::Cell;
use std::collections::BTreeSet;
use wasm_bindgen::JsCast;

// ---- how the page is entered and left -------------------------------------------------------

thread_local! {
    /// Set by Done, so Books puts focus back on the `Manage books ›` link it was left from.
    static FOCUS_LINK_NEXT: Cell<bool> = const { Cell::new(false) };
}

/// The history-state field that says how many entries above Books this one is, so that Done can go
/// Back to that Books entry (which restores its scroll position) instead of stacking a new one: 1
/// for the entry that the Books link pushed, and one more for each group opened from there.
/// It belongs to the entry, not to the page that is mounted: the entry that a share link pushes
/// on the same page has no mark, and Back from it would land on Manage books, not on Books.
/// The link sets it when it pushes the entry (see [`open_from_books`]), never beforehand.
const OPENED_FROM_BOOKS: &str = "openedFromBooks";

/// The id of the `Manage books ›` link on Books.
pub const MANAGE_LINK_ID: &str = "manage-books-link";

/// The click on the `Manage books ›` link. A plain click pushes the Manage books entry here and
/// marks that very entry, so Done knows it can go Back. A click that asks for something else
/// (another tab or window by Ctrl, Cmd or Shift, a download by Alt) is left to the browser: it
/// pushes nothing in this tab, so it marks nothing, and nothing is left over for the next page
/// that Manage books opens from somewhere else.
pub fn open_from_books(event: web_sys::MouseEvent) {
    if event.default_prevented()
        || event.button() != 0
        || event.ctrl_key()
        || event.meta_key()
        || event.shift_key()
        || event.alt_key()
    {
        return;
    }
    event.prevent_default();
    route::push_at_level(&Route::books_manage(), OPENED_FROM_BOOKS, 1);
}

/// A click that moves between the groups and the books of one: a new entry, one more above Books.
fn open_part(event: &web_sys::MouseEvent, to: &Route) {
    if !event.default_prevented() && plain_click(event) {
        event.prevent_default();
        let above = route::layer_level(OPENED_FROM_BOOKS);
        route::push_at_level(to, OPENED_FROM_BOOKS, above + u32::from(above > 0));
    }
}

/// Reads and clears the request that Done left. Books calls it once, when it is built.
pub fn take_link_focus() -> bool {
    FOCUS_LINK_NEXT.with(|flag| flag.replace(false))
}

/// Focuses an element after the frame has settled: the shell moves focus to `main` and restores
/// the scroll offset in its own animation frame, and this must come after. A control that the
/// reader has focused by then keeps the focus.
pub fn focus_after_frame(id: &'static str) {
    let ticket = FocusTicket::take();
    focus_in_second_frame(id, true, move || !ticket.reader_moved_focus());
}

/// Like [`focus_after_frame`], but scrolls the element into view when it is off screen: the
/// question that a share link or a typed code opens can sit below the first screen. It answers the
/// reader's own act, so it takes the focus from any control.
pub fn focus_and_reveal_after_frame(id: &'static str) {
    focus_in_second_frame(id, false, || true);
}

fn focus_in_second_frame(
    id: &'static str,
    prevent_scroll: bool,
    may_move: impl Fn() -> bool + 'static,
) {
    request_animation_frame(move || {
        request_animation_frame(move || {
            if !may_move() {
                return;
            }
            if let Some(element) = web_sys::window()
                .and_then(|window| window.document())
                .and_then(|document| document.get_element_by_id(id))
                .and_then(|element| element.dyn_into::<web_sys::HtmlElement>().ok())
            {
                let options = web_sys::FocusOptions::new();
                options.set_prevent_scroll(prevent_scroll);
                let _ = element.focus_with_options(&options);
            }
        });
    });
}

/// Leaves the page: Back when the Books link pushed this very entry, otherwise Books in its place.
fn done() {
    FOCUS_LINK_NEXT.with(|flag| flag.set(true));
    match route::layer_level(OPENED_FROM_BOOKS) {
        0 => replace(&Route::books()),
        above => route::go_back_by(above),
    }
}

// ---- writing a choice -----------------------------------------------------------------------

/// Saves a checkbox that the reader changed, now. The write waits for an earlier one, so the
/// checkbox is never disabled (it would lose keyboard focus). On failure the box goes back to the
/// stored state and the error line says why.
pub fn save_book_active(
    library: &Library,
    id: String,
    input: web_sys::HtmlInputElement,
    error: RwSignal<Option<String>>,
) {
    let active = input.checked();
    error.set(None);
    let library = library.clone();
    spawn_local(async move {
        if let Err(failure) = library.set_book_active(&id, active).await {
            input.set_checked(library.book_active(&id));
            error.set(Some(format!(
                "Could not save the book selection: {failure}"
            )));
        }
    });
}

/// What the last change on this page did, for the line under the controls that made it, and the
/// Undo that reverses it. It belongs to the selection revision that the change produced: it is
/// shown only while the selection is still at that revision, so any later change that succeeds
/// ends it, whichever control made that change. A write that fails changes nothing, and the
/// line stays. An Undo is also run against that revision (see
/// [`Library::apply_active_plan_at`]), so one that was clicked while another change was saving
/// does nothing once that change has landed.
#[derive(Clone)]
pub struct Recent {
    revision: u64,
    pub text: String,
    undo: Option<Change>,
}

impl Recent {
    /// A change that was written, with Undo to put the books back.
    pub fn applied(planned: &Planned, text: String) -> Recent {
        Recent {
            revision: planned.revision,
            text,
            undo: Some(planned.change.inverse()),
        }
    }

    /// An Undo that was written: the books are back, and there is nothing left to undo.
    pub fn restored(planned: &Planned) -> Recent {
        Recent {
            revision: planned.revision,
            text: "Restored your earlier choice.".to_string(),
            undo: None,
        }
    }

    /// The change that Undo writes, if the line has an Undo.
    pub fn undo_change(&self) -> Option<Change> {
        self.undo.clone()
    }

    /// The selection revision that Undo is bound to.
    pub fn revision(&self) -> u64 {
        self.revision
    }

    pub fn has_undo(&self) -> bool {
        self.undo.is_some()
    }
}

/// The change to describe now: the last one made from `recent`, while no later change has
/// succeeded. Read it inside a view and the line follows the selection.
pub fn live_recent(
    library: &Library,
    recent: RwSignal<Option<Recent>>,
) -> impl Fn() -> Option<Recent> + Clone + 'static + use<> {
    let revision = library.selection_revision();
    move || {
        let now = revision.get();
        recent.get().filter(|recent| recent.revision == now)
    }
}

#[derive(Clone)]
struct Panel {
    library: Library,
    error: RwSignal<Option<String>>,
    recent: RwSignal<Option<Recent>>,
    /// The control that made the last change, for the focus after its Undo.
    changed_by: RwSignal<Option<String>>,
}

impl Panel {
    fn apply(&self, preset: Preset) {
        self.error.set(None);
        let panel = self.clone();
        spawn_local(async move {
            // The change is worked out inside the write path, after any earlier write has
            // landed. Two quick taps would otherwise plan the second preset from the set that
            // the first one is still replacing, and leave a stray book on or off.
            let library = panel.library.clone();
            let planned = library
                .apply_active_plan(|is_active| {
                    let books = book_presets::books_of(library.sources());
                    book_presets::plan(preset, &books, is_active)
                })
                .await;
            match planned {
                // The set already matched: nothing was written, so there is nothing to undo.
                Ok(planned) if planned.change.is_empty() => {}
                Ok(planned) => {
                    panel.changed_by.set(None);
                    panel.recent.set(Some(Recent::applied(
                        &planned,
                        format!("Applied {}.", preset.label()),
                    )));
                }
                Err(failure) => panel.error.set(Some(format!(
                    "Could not save the book selection: {failure}"
                ))),
            }
        });
    }

    /// Turns every book of a group or a series on or off. The change is planned inside the write
    /// path, so a quick second tap lands on the set the first write left. `control` is the id of
    /// the switch or the button, and `failed` runs when nothing was saved.
    fn set_books(
        &self,
        name: &str,
        ids: Vec<String>,
        active: bool,
        control: String,
        failed: impl FnOnce() + 'static,
    ) {
        self.error.set(None);
        let panel = self.clone();
        let text = switched_line(name, ids.len(), active);
        spawn_local(async move {
            let planned = panel
                .library
                .apply_active_plan(|is_active| {
                    let mut change = Change::default();
                    for id in &ids {
                        let already = is_active(id);
                        if active && !already {
                            change.activate.push(id.clone());
                        } else if !active && already {
                            change.deactivate.push(id.clone());
                        }
                    }
                    change
                })
                .await;
            match planned {
                Ok(planned) if planned.change.is_empty() => {}
                Ok(planned) => {
                    panel.changed_by.set(Some(control));
                    panel.recent.set(Some(Recent::applied(&planned, text)));
                }
                Err(failure) => {
                    failed();
                    panel.error.set(Some(format!(
                        "Could not save the book selection: {failure}"
                    )));
                }
            }
        });
    }

    fn undo(&self) {
        let live = live_recent(&self.library, self.recent);
        let Some(recent) = untrack(live) else {
            return;
        };
        let Some(change) = recent.undo_change() else {
            return;
        };
        self.error.set(None);
        let panel = self.clone();
        // Undo goes away with its own success; the preset that it put back takes the focus.
        let ticket = FocusTicket::take();
        spawn_local(async move {
            // Run against the revision that this Undo describes, once every earlier write has
            // landed: a change that was saving when Undo was clicked has since replaced the set.
            let written = panel
                .library
                .apply_active_plan_at(recent.revision(), move |_| change)
                .await;
            match written {
                Ok(Some(planned)) => {
                    panel.recent.set(Some(Recent::restored(&planned)));
                    let books = book_presets::books_of(panel.library.sources());
                    let now = book_presets::matching(&books, |id| panel.library.book_active(id));
                    // The reader can have left the page.
                    let Some(by) = panel.changed_by.try_get_untracked() else {
                        return;
                    };
                    // The controls are already mounted. Waiting a frame leaves focus on the
                    // body when Undo disappears, so a late page-arrival frame can claim it.
                    if ticket.verdict() == Verdict::Proceed {
                        let target = by.or_else(|| now.map(preset_id));
                        if !target.as_deref().is_some_and(focus_by_id)
                            && !focus_by_id(PRESETS_HEADING)
                        {
                            focus_by_id(PAGE_HEADING);
                        }
                    }
                }
                // Another change landed first, so this Undo no longer describes the set.
                Ok(None) => {}
                // Nothing changed: the line, and its Undo, stay.
                Err(failure) => panel.error.set(Some(format!(
                    "Could not save the book selection: {failure}"
                ))),
            }
        });
    }
}

// ---- views ----------------------------------------------------------------------------------

/// What the Undo line says after a group or a series was switched.
fn switched_line(name: &str, books: usize, on: bool) -> String {
    let noun = if books == 1 { "book" } else { "books" };
    let state = if on { "on" } else { "off" };
    format!("{name}: {} {noun} {state}.", crate::fmt::count(books))
}

/// `28 of 445`.
fn some_of(active: usize, total: usize) -> String {
    format!(
        "{} of {}",
        crate::fmt::count(active),
        crate::fmt::count(total)
    )
}

/// How many of the books are on, now. Read it inside a view and it follows the selection.
fn active_of(library: &Library, ids: Vec<String>) -> Memo<usize> {
    let library = library.clone();
    let revision = library.selection_revision();
    Memo::new(move |_| {
        revision.get();
        ids.iter().filter(|id| library.book_active(id)).count()
    })
}

/// One book as a toggle row: the whole row is a `<label>` that holds a native checkbox. The
/// row has no chevron and does not navigate.
fn toggle_row(book: &BookListEntry, panel: &Panel) -> AnyView {
    let date = book
        .publication_date
        .as_deref()
        .and_then(crate::fmt::month_year);
    let date_id = format!("book-meta-{}", book.id);
    let label = format!("Active {}", book.title);
    let revision = panel.library.selection_revision();
    let (panel, id) = (panel.clone(), book.id.clone());
    let (state_library, state_id) = (panel.library.clone(), id.clone());
    let is_active = move || {
        revision.get();
        state_library.book_active(&state_id)
    };
    let title = display_title(book);
    view! {
        <li class="book-directory-item" data-book-id=book.id.clone()>
            <label class="toggle-row">
                <input type="checkbox" aria-label=label aria-describedby=date.is_some().then(|| date_id.clone())
                    prop:checked=is_active
                    on:change=move |event| {
                        let input = event_target::<web_sys::HtmlInputElement>(&event);
                        save_book_active(&panel.library, id.clone(), input, panel.error);
                    } />
                <span class="toggle-name">{title}</span>
                {date.map(|date| view! { <span class="toggle-date" id=date_id>{date}</span> })}
            </label>
        </li>
    }
    .into_any()
}

fn toggle_list<'a>(books: impl Iterator<Item = &'a BookListEntry>, panel: &Panel) -> AnyView {
    let rows: Vec<AnyView> = books.map(|book| toggle_row(book, panel)).collect();
    view! { <ul class="manage-list">{rows}</ul> }.into_any()
}

/// The id of the page's H1, which can take the focus.
pub(crate) const PAGE_HEADING: &str = "manage-books-heading";

const PRESETS_HEADING: &str = "presets-heading";

fn preset_id(preset: Preset) -> String {
    format!("preset-{}", preset as u8)
}

/// The presets: one row each, pressed when it matches the active set.
fn preset_list(panel: &Panel) -> impl IntoView + use<> {
    let library = &panel.library;
    let books = book_presets::books_of(library.sources());
    let offered = book_presets::offered(&books);
    let rows = offered
        .into_iter()
        .map(|preset| {
            let size = book_presets::size(preset, &books);
            let noun = if size == 1 { " book" } else { " books" };
            let revision = library.selection_revision();
            let pressed_library = library.clone();
            let pressed = move || {
                revision.get();
                let books = book_presets::books_of(pressed_library.sources());
                book_presets::matching(&books, |id| pressed_library.book_active(id))
                    == Some(preset)
            };
            let check = pressed.clone();
            let apply = panel.clone();
            let size_id = format!("preset-size-{}", preset as u8);
            let size_id_for_button = size_id.clone();
            view! {
                <li>
                    <button type="button" class="tool-row preset-row" id=preset_id(preset) aria-label=preset.label()
                        aria-describedby=size_id_for_button
                        aria-pressed=move || if pressed() { "true" } else { "false" }
                        on:click=move |_| apply.apply(preset)>
                        <span class="tool-row-name">{preset.label()}</span>
                        <span class="tool-row-value" id=size_id>
                            {crate::fmt::count(size)}<span class="sr-only">{noun}</span>
                        </span>
                        <span class="preset-mark">{move || check().then(icons::preset_check)}</span>
                    </button>
                </li>
            }
        })
        .collect_view();
    view! { <ul class="tool-rows">{rows}</ul> }
}

/// One group of books on the page.
#[derive(Clone)]
struct Group {
    tier: Tier,
    /// The places of its books in the rows of the page.
    books: Vec<usize>,
    ids: Vec<String>,
    active: Memo<usize>,
}

impl Group {
    fn total(&self) -> usize {
        self.books.len()
    }

    fn route(&self) -> Route {
        Route::BooksManage {
            group: Some(self.tier),
            find: String::new(),
        }
    }

    fn switch_id(&self) -> String {
        format!("group-switch-{}", self.tier.slug())
    }

    /// The row of the group: its name opens its books, and the switch holds them all.
    fn row(&self, panel: &Panel, open: Memo<Option<Tier>>) -> AnyView {
        let (tier, total, active) = (self.tier, self.total(), self.active);
        let to = self.route();
        let href = to.href();
        let all = move || active.get() == total;
        let mixed = move || !matches!(active.get(), 0) && !all();
        let count_id = format!("group-count-{}", tier.slug());
        let described = count_id.clone();
        let name_id = format!("group-name-{}", tier.slug());
        let named = name_id.clone();
        let switch_id = self.switch_id();
        let (panel, ids, control) = (panel.clone(), self.ids.clone(), switch_id.clone());
        let switch = move |event: web_sys::Event| {
            let input = event_target::<web_sys::HtmlInputElement>(&event);
            // The browser has turned a mixed box on. A write that fails turns it back.
            let failed = move || {
                input.set_checked(untrack(all));
                input.set_indeterminate(untrack(mixed));
            };
            let turn_on = !untrack(all);
            panel.set_books(tier.label(), ids.clone(), turn_on, control.clone(), failed);
        };
        view! {
            <li class="tool-row manage-group" data-tier=tier.label()>
                <a class="tool-row-name" href=href aria-labelledby=named aria-describedby=described
                    aria-current=move || (open.get() == Some(tier)).then_some("true")
                    on:click=move |event| open_part(&event, &to)>
                    <span id=name_id>{ui_label(tier.label())}</span>
                    <small id=count_id>{move || some_of(active.get(), total)}</small>
                </a>
                <input type="checkbox" class="tool-switch" id=switch_id
                    aria-label=format!("All {} books", tier.label())
                    prop:checked=all prop:indeterminate=mixed on:change=switch />
                {icons::chevron_right("tool-row-chevron")}
            </li>
        }
        .into_any()
    }

    /// The button that turns the whole group on or off, on the phone's page of the group.
    fn all_button(&self, panel: &Panel) -> AnyView {
        const ID: &str = "manage-all";
        let (tier, total, active) = (self.tier, self.total(), self.active);
        let all = move || active.get() == total;
        let (panel, ids) = (panel.clone(), self.ids.clone());
        view! {
            <button type="button" class="btn manage-all" id=ID
                aria-label=move || format!("Turn {} all {} books", if all() { "off" } else { "on" }, tier.label())
                on:click=move |_| {
                    panel.set_books(tier.label(), ids.clone(), !untrack(all), ID.to_string(), || {});
                }>
                {move || if all() { "All off" } else { "All on" }}
            </button>
        }
        .into_any()
    }

    /// The books of the group: the oldest first, and Adventures by series. `beside` is the wide
    /// page, whose title is not the group's.
    fn books(&self, rows: &[BookListEntry], panel: &Panel, beside: bool) -> AnyView {
        let (tier, total, active) = (self.tier, self.total(), self.active);
        let head = beside.then(|| {
            view! {
                <h2 class="manage-head">
                    {tier.label()}" "<small>{move || some_of(active.get(), total)}</small>
                </h2>
            }
        });
        let books: Vec<BookListEntry> = self.books.iter().map(|&at| rows[at].clone()).collect();
        if tier != Tier::Adventures {
            let list = toggle_list(books.iter(), panel);
            return view! { {head}{list} }.into_any();
        }
        let sections = adventure_sections(&books);
        let paths = sections
            .paths
            .into_iter()
            .map(|path| (path.name, path.books));
        let seasons = sections
            .seasons
            .into_iter()
            .map(|season| (format!("Society Season {}", season.season), season.books));
        let series: Vec<AnyView> = paths
            .chain([("Modules".to_string(), sections.modules)])
            .chain(seasons)
            .chain([("Other".to_string(), sections.other)])
            .filter(|(_, places)| !places.is_empty())
            .enumerate()
            .map(|(nth, (name, places))| {
                let books: Vec<&BookListEntry> = places.iter().map(|&at| &books[at]).collect();
                series(nth, name, &books, panel, beside)
            })
            .collect();
        view! { {head}{series} }.into_any()
    }
}

/// One series of Adventures: its name and count, a button for all its books, and the books.
fn series(
    nth: usize,
    name: String,
    books: &[&BookListEntry],
    panel: &Panel,
    beside: bool,
) -> AnyView {
    let ids: Vec<String> = books.iter().map(|book| book.id.clone()).collect();
    let (total, active) = (ids.len(), active_of(&panel.library, ids.clone()));
    let title = {
        let name = name.clone();
        view! { {name}" "<small>{move || some_of(active.get(), total)}</small> }
    };
    let head = match beside {
        true => view! { <h3>{title}</h3> }.into_any(),
        false => view! { <h2>{title}</h2> }.into_any(),
    };
    let all = move || active.get() == total;
    let button_id = format!("series-all-{nth}");
    let (click_panel, click_name, control) = (panel.clone(), name.clone(), button_id.clone());
    let list = toggle_list(books.iter().copied(), panel);
    let data_series = name.clone();
    view! {
        <section class="manage-series" data-series=data_series>
            <div class="manage-series-head">
                {head}
                <button type="button" class="text-btn" id=button_id
                    aria-label=move || format!("Turn {} all {name} books", if all() { "off" } else { "on" })
                    on:click=move |_| click_panel.set_books(
                        &click_name, ids.clone(), !untrack(all), control.clone(), || {},
                    )>
                    {move || if all() { "All off" } else { "All on" }}
                </button>
            </div>
            {list}
        </section>
    }
    .into_any()
}

/// The books that a search found, under their groups.
fn found_books(
    groups: &[Group],
    rows: &[BookListEntry],
    found: &BTreeSet<String>,
    panel: &Panel,
) -> AnyView {
    groups
        .iter()
        .filter_map(|group| {
            let books = group.books.iter().map(|&at| &rows[at]);
            let books: Vec<&BookListEntry> =
                books.filter(|book| found.contains(&book.id)).collect();
            let count = book_find::match_count(books.len());
            (!books.is_empty()).then(|| {
                let list = toggle_list(books.into_iter(), panel);
                view! {
                    <section>
                        <h2 class="manage-head">{group.tier.label()}" "<small>{count}</small></h2>
                        {list}
                    </section>
                }
                .into_any()
            })
        })
        .collect_view()
        .into_any()
}

/// Manage books: the presets, the groups and sharing, and the books of one group.
#[component]
pub fn ActiveBooks() -> impl IntoView {
    let language = use_ui_language();
    set_title("Manage books");
    let library = use_library();
    let panel = Panel {
        library: library.clone(),
        error: RwSignal::new(None),
        recent: RwSignal::new(None),
        changed_by: RwSignal::new(None),
    };
    let current = use_route();
    let wide = at_least_64rem();
    let rows = Shared::new(book_rows(&library));
    let groups: Vec<Group> = book_groups(&rows)
        .into_iter()
        .map(|group| {
            let ids: Vec<String> = group.books.iter().map(|&at| rows[at].id.clone()).collect();
            Group {
                tier: group.tier,
                active: active_of(&library, ids.clone()),
                books: group.books,
                ids,
            }
        })
        .collect();
    let groups = Shared::new(groups);
    // The group that the address names. A library can lack one.
    let named = {
        let groups = groups.clone();
        Memo::new(move |_| {
            let group = current.with(|route| match route {
                Route::BooksManage { group, .. } => *group,
                _ => None,
            })?;
            groups
                .iter()
                .any(|known| known.tier == group)
                .then_some(group)
        })
    };
    // Beside the groups one is always open.
    let first = groups.first().map(|group| group.tier);
    let open = Memo::new(move |_| named.get().or(first.filter(|_| wide.get())));
    // The phone's page of one group.
    let page = Memo::new(move |_| named.get().filter(|_| !wide.get()));
    let group_of = {
        let groups = groups.clone();
        move |tier: Tier| groups.iter().find(|group| group.tier == tier).cloned()
    };
    // Entering a page moves focus to its heading, after the shell has moved it to `main`. A share
    // link opens with its question, which takes the focus instead, and Back returns to the row.
    // The effect first runs after the page is drawn, when the reader can have focused a control.
    let mut built = Some(FocusTicket::take());
    crate::views::util::effect(move || {
        named.track();
        let built = built.take();
        let is_question = matches!(current.get_untracked(), Route::BooksSet(_));
        if !is_question && !(route::is_current_arrival() && route::restores_offset()) {
            let ticket = built.unwrap_or_else(FocusTicket::take);
            focus_in_second_frame(PAGE_HEADING, true, move || {
                // The page can be gone by now, and its signals with it.
                let beside = wide.try_get_untracked().zip(named.try_get_untracked());
                !ticket.reader_moved_focus()
                    && !route::restores_offset()
                    && beside.is_some_and(|(wide, named)| !(wide && named.is_some()))
            });
        }
    });

    let total = rows.len();
    let active = active_of(&library, rows.iter().map(|row| row.id.clone()).collect());
    let find = Find::new(FindPage::Manage);
    let matched = book_find::matched(rows.clone(), find.needle);
    // The books that the search finds, in the group of the page on a phone.
    let found = {
        let group_of = group_of.clone();
        Memo::new(move |_| {
            let matched = matched.get()?;
            let Some(group) = page.get().and_then(&group_of) else {
                return Some((*matched).clone());
            };
            let ids = group.ids.iter().filter(|id| matched.contains(*id));
            Some(cast_iron_sort::set_of(ids.cloned()))
        })
    };
    let find_name = {
        let group_of = group_of.clone();
        move || match (language.get(), page.get().and_then(&group_of)) {
            (UiLanguage::English, Some(group)) => {
                format!("Find in {} books", crate::fmt::count(group.total()))
            }
            (UiLanguage::German, Some(group)) => {
                format!("In {} Büchern suchen", crate::fmt::count(group.total()))
            }
            (language, None) => ui_text(language, "Find a book").to_string(),
        }
    };
    let books = {
        let (panel, groups, group_of) = (panel.clone(), groups.clone(), group_of.clone());
        let rows = rows.clone();
        move || match (found.get(), open.get().and_then(&group_of)) {
            (Some(found), _) => found_books(&groups, &rows, &found, &panel),
            (None, Some(group)) => group.books(&rows, &panel, wide.get()),
            (None, None) => ().into_any(),
        }
    };
    let all_button = {
        let (panel, group_of) = (panel.clone(), group_of.clone());
        move || {
            page.get()
                .and_then(&group_of)
                .map(|group| group.all_button(&panel))
        }
    };
    let group_rows: Vec<AnyView> = groups.iter().map(|group| group.row(&panel, open)).collect();
    let presets = preset_list(&panel);
    let share = share_parts();
    // One line for every change. It stands under the groups, and on a group's page above its books.
    let undo_line = |shows: Box<dyn Fn() -> bool + Send + Sync>| {
        let live = live_recent(&library, panel.recent);
        let live = Memo::new_with_compare(move |_| live().filter(|_| shows()), |_, _| true);
        let panel = panel.clone();
        view! {
            <p class="undo-line" role="status" class:has-status=move || live.with(Option::is_some)>
                {move || live.get().map(|recent| recent.text)}
                {move || live.get().is_some_and(|recent| recent.has_undo()).then(|| {
                    let panel = panel.clone();
                    view! { <button type="button" class="text-btn" on:click=move |_| panel.undo()>{ui_label("Undo")}</button> }
                })}
            </p>
        }
    };
    let undo_of_page = undo_line(Box::new(move || page.get().is_some()));
    let undo_of_groups = undo_line(Box::new(move || page.get().is_none()));
    let error = panel.error;
    let title = move || {
        ui_text(
            language.get(),
            page.get().map_or("Manage books", Tier::label),
        )
    };
    let back = move || {
        page.get().is_some().then(|| {
            view! {
                <a class="manage-back" href=Route::books_manage().href() aria-label=ui_label("Manage books")
                    on:click=move |event| {
                        // The groups are the entry before, unless the reader came here another way.
                        if plain_click(&event) && route::layer_level(OPENED_FROM_BOOKS) > 1 {
                            event.prevent_default();
                            route::go_back();
                        }
                    }>
                    {icons::chevron_right("manage-back-chevron")}
                </a>
            }
        })
    };
    // On a phone the search and a group take the place of the groups.
    let hides_sets = move || !wide.get() && (page.get().is_some() || find.active());
    view! {
        <div class="wide active-books">
            <div class="manage-bar">
                {back}
                <div class="manage-title">
                    <h1 id=PAGE_HEADING tabindex="-1">{title}</h1>
                    <p class="muted books-count" aria-live="polite">{move || some_of(active.get(), total)}" active"</p>
                </div>
                <button type="button" class="text-btn" on:click=move |_| done()>{ui_label("Done")}</button>
            </div>
            {share.question}
            {move || error.get().map(|message| view! { <p class="error" role="alert">{message}</p> })}
            <div class="manage-parts">
                <div class="manage-find">
                    <div class="manage-find-row">{find.named_field(find_name)}{all_button}</div>
                    {find.status(move || found.with(|ids| ids.as_ref().map_or(0, BTreeSet::len)))}
                    {undo_of_page}
                </div>
                <div class="manage-sets" hidden=hides_sets>
                    <section aria-labelledby=PRESETS_HEADING>
                        <h2 id=PRESETS_HEADING tabindex="-1">{ui_label("Presets")}</h2>
                        {presets}
                    </section>
                    <section aria-labelledby="groups-heading">
                        <h2 id="groups-heading">{ui_label("Books")}</h2>
                        <ul class="tool-rows">{group_rows}</ul>
                        {undo_of_groups}
                    </section>
                    {share.disclosure}
                </div>
                <div class="manage-books">{books}</div>
            </div>
        </div>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_line_after_a_switch_counts_the_books_of_the_group() {
        assert_eq!(
            switched_line("Player Companions", 94, true),
            "Player Companions: 94 books on."
        );
        assert_eq!(
            switched_line("Third party", 1, false),
            "Third party: 1 book off."
        );
        assert_eq!(some_of(28, 1445), "28 of 1,445");
    }
}
