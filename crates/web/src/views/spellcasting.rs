mod editor;
mod reader;
mod session;

use crate::library::{Library, use_library};
use crate::route::{self, Route};
use crate::spellcasting::{
    Change, Conversion, Level, MAX_CLASSES, MAX_COUNT, MAX_REFERENCES, SlotKind, Style, Worksheet,
};
use crate::views::crumbs::{Crumb, Crumbs};
use crate::views::dialog_entries::DialogEntries;
use crate::views::fresh::IntoFresh;
use crate::views::icons;
use crate::views::util::{effect, set_title};
use cast_iron_schema::{EntryId, SpellLists};
use cast_iron_search::normalize;
use leptos::{prelude::*, task::spawn_local};
use std::{cell::RefCell, collections::BTreeMap, rc::Rc};
use wasm_bindgen::JsCast;

use editor::{Confirm, Screen};
use reader::{Pick, Purpose, Read};
pub use session::Session;

const FROM_WORKSHEET: &str = "fromSpellcasting";
const TABLE_LINK: &str = "spellcastingTableLink";
const VISIT: &str = "spellcastingVisit";

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Mode {
    #[default]
    Play,
    Prepare,
    Book,
}

/// Which view fills the page. A save must not change it, or the worksheet is built again.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Stage {
    Corrupt,
    Loading,
    Empty,
    Sheet,
}

#[derive(Clone, Default)]
struct Visit {
    mode: Mode,
    origin: Option<Origin>,
    book: BookFilter,
}

#[derive(Clone, Default)]
struct BookFilter {
    title: String,
    class: String,
    level: String,
}

#[derive(Clone)]
struct Origin {
    control: String,
    level: Option<u8>,
}

thread_local! {
    static VISITS: RefCell<crate::lru::Lru<u32, Visit>> =
        RefCell::new(crate::lru::Lru::new(100));
}

/// Whether a click on a link opens it in this tab.
pub fn plain_click(event: &web_sys::MouseEvent) -> bool {
    !event.default_prevented()
        && event.button() == 0
        && !event.ctrl_key()
        && !event.meta_key()
        && !event.shift_key()
        && !event.alt_key()
}

/// Drops a press on a button that waits for a read or a save ([`Session::waits`]). It runs on the
/// worksheet before the button's own handler does. Enter in a field presses the form's submit
/// button, so it stops that too.
fn ignore_waiting_press(event: web_sys::MouseEvent) {
    let waiting = event
        .target()
        .and_then(|target| target.dyn_into::<web_sys::Element>().ok())
        .and_then(|target| {
            target
                .closest("button[aria-disabled=\"true\"]")
                .ok()
                .flatten()
        })
        .is_some();
    if waiting {
        event.prevent_default();
        event.stop_propagation();
    }
}

/// Navigates a Tools/Spellcasting cross-link so Back returns to the visit that opened it.
pub fn handle_table_link(ev: &web_sys::MouseEvent, target: &Route) {
    if plain_click(ev) {
        ev.prevent_default();
        if route::current_entry_has_flag(TABLE_LINK) {
            route::go_back();
        } else {
            route::push_flagged(target, TABLE_LINK);
        }
    }
}

pub fn back_link() -> impl IntoView {
    let current = route::use_route();
    view! {
        <Show when=move || {
            current.track();
            route::current_entry_has_flag(FROM_WORKSHEET)
        }>
            <a class="worksheet-link" href=Route::Spellcasting.href() on:click=move |ev| {
                if plain_click(&ev) {
                    ev.prevent_default();
                    route::go_back();
                }
            }>{icons::arrow_left("worksheet-link-icon")}<span>"Back to Spellcasting"</span></a>
        </Show>
    }
}

/// The worksheet's arrival restores its row instead of focusing the main landmark.
pub fn consume_row_focus() -> bool {
    route::current_entry_mark(VISIT).is_some_and(|visit| {
        VISITS.with_borrow_mut(|visits| {
            let mut memory = visits.get(&visit).unwrap_or_default();
            let restore = memory.origin.take().is_some();
            visits.insert(visit, memory);
            restore
        })
    })
}

fn focus_after_render(id: String, level: Option<u8>, reveal: bool) {
    let ticket = crate::focus_guard::FocusTicket::take();
    request_animation_frame(move || {
        request_animation_frame(move || {
            if ticket.verdict() != crate::focus_guard::Verdict::Proceed {
                return;
            }
            let Some(doc) = web_sys::window().and_then(|window| window.document()) else {
                return;
            };
            let target = doc
                .get_element_by_id(&id)
                .filter(|element| !element.has_attribute("disabled"))
                .or_else(|| {
                    let key = id.strip_prefix("worksheet-read-")?.parse().ok()?;
                    doc.get_element_by_id(&act_id(key))
                })
                .or_else(|| level.and_then(|level| doc.get_element_by_id(&level_id(level))))
                .or_else(|| {
                    (id == "worksheet-record-spell")
                        .then(|| doc.get_element_by_id("worksheet-book"))
                        .flatten()
                })
                .or_else(|| doc.get_element_by_id("worksheet-heading"));
            if let Some(element) =
                target.and_then(|element| element.dyn_into::<web_sys::HtmlElement>().ok())
            {
                let options = web_sys::FocusOptions::new();
                options.set_prevent_scroll(true);
                let _ = element.focus_with_options(&options);
                // Back restores the visit's scroll position. A save can move the row or
                // transfer focus to a pool control outside the visible part of the page.
                if reveal {
                    let scroll = web_sys::ScrollIntoViewOptions::new();
                    scroll.set_block(web_sys::ScrollLogicalPosition::Nearest);
                    element.scroll_into_view_with_scroll_into_view_options(&scroll);
                }
            }
        })
    });
}

fn level_id(level: u8) -> String {
    format!("worksheet-level-{level}")
}

fn read_id(key: u32) -> String {
    format!("worksheet-read-{key}")
}

fn act_id(key: u32) -> String {
    format!("worksheet-action-{key}")
}

fn pool_expend_id(class_id: u32, level: u8) -> String {
    format!("worksheet-pool-expend-{class_id}-{level}")
}

fn pool_restore_id(class_id: u32, level: u8) -> String {
    format!("worksheet-pool-{class_id}-{level}")
}

fn level_name(level: u8) -> String {
    match level {
        0 => "Cantrips".into(),
        1 => "1st level".into(),
        2 => "2nd level".into(),
        3 => "3rd level".into(),
        _ => format!("{level}th level"),
    }
}

#[derive(Clone, Copy)]
struct Page {
    session: Session,
    visit: u32,
    mode: RwSignal<Mode>,
    book_filter: RwSignal<BookFilter>,
    sheet: Memo<Option<Worksheet>>,
    library: StoredValue<Library, LocalStorage>,
    lists: RwSignal<Option<Rc<SpellLists>>, LocalStorage>,
    aliases_ready: RwSignal<bool>,
    summaries: RwSignal<BTreeMap<EntryId, String>, LocalStorage>,
    screen: RwSignal<Option<Screen>, LocalStorage>,
    error: RwSignal<String>,
    dialog: NodeRef<leptos::html::Dialog>,
    opener: StoredValue<Option<web_sys::HtmlElement>, LocalStorage>,
    entries: DialogEntries,
    /// Whether the reader has put something into the form that the dialog shows.
    touched: StoredValue<bool>,
    /// Whether Back put the dialog away with input in it. The form stays built behind the page.
    kept: RwSignal<bool>,
    /// Whether the page has the dialog open. The browser can close it without the page.
    shown: StoredValue<bool>,
}

impl Page {
    fn is_multiclass(self) -> bool {
        self.sheet
            .with(|s| s.as_ref().is_some_and(Worksheet::is_multiclass))
    }

    fn class_name(self, class_id: u32) -> String {
        self.sheet.with(|s| {
            s.as_ref()
                .and_then(|s| s.class(class_id))
                .map(|c| c.name.clone())
                .unwrap_or_default()
        })
    }

    fn set_mode(self, mode: Mode) {
        self.mode.set(mode);
        VISITS.with_borrow_mut(|visits| {
            let mut visit = visits.get(&self.visit).unwrap_or_default();
            visit.mode = mode;
            visit.origin = None;
            visits.insert(self.visit, visit);
        });
    }

    /// Hides the dialog and gives focus back.
    fn hide(self) {
        self.shown.set_value(false);
        if let Some(dialog) = self.dialog.get_untracked()
            && dialog.open()
        {
            dialog.close();
            if let Some(opener) = self.opener.get_value() {
                let _ = opener.focus();
            }
            self.opener.set_value(None);
        }
        self.error.set(String::new());
    }

    /// Closes the dialog and drops what it holds. A form that Back put away is not on screen, so
    /// it stays when a button of the page saves something.
    fn close(self) {
        if self.kept.get_untracked() {
            return;
        }
        self.hide();
        self.screen.set(None);
        self.entries.set(0);
    }

    /// Back, and the close request of a phone, which close one level at a time. `level` is the one
    /// that stays. A form with input goes out of sight and keeps it (#971).
    fn back_to(self, level: u32) {
        match self.screen.get_untracked() {
            Some(Screen::Review(pick, _)) if level > 0 => self.open(Screen::Pick(pick)),
            Some(screen) if self.touched.get_value() && screen.is_form() => {
                self.kept.set(true);
                self.hide();
                self.entries.set(0);
                self.session
                    .status
                    .set("Your changes are not saved yet.".into());
            }
            _ => self.close(),
        }
    }

    /// Shows the form that Back put away. Returns false when there is none.
    fn resume(self) -> bool {
        if !self.kept.get_untracked() {
            return false;
        }
        self.kept.set(false);
        if self.opener.with_value(Option::is_none) {
            // No button of the page opened the form, so focus goes to the heading after it.
            let heading = web_sys::window()
                .and_then(|window| window.document())
                .and_then(|document| document.get_element_by_id("worksheet-heading"))
                .and_then(|heading| heading.dyn_into::<web_sys::HtmlElement>().ok());
            self.opener.set_value(heading);
        }
        self.session.status.set(String::new());
        self.error
            .set("This form is not saved yet. Save it or close it to go on.".into());
        self.entries.set(1);
        self.show();
        true
    }

    fn open(self, screen: Screen) {
        if !matches!(screen, Screen::Read(_)) && self.session.busy.get_untracked() {
            return;
        }
        self.error.set(String::new());
        self.touched.set_value(false);
        // The rules of a spell lie over the search that found it.
        self.entries.set(if matches!(screen, Screen::Review(..)) {
            2
        } else {
            1
        });
        self.screen.set(Some(screen));
        self.show();
    }

    fn show(self) {
        let ticket = crate::focus_guard::FocusTicket::take();
        request_animation_frame(move || {
            if self.screen.try_with_untracked(Option::is_some) != Some(true)
                || self.kept.get_untracked()
            {
                return;
            }
            if let Some(dialog) = self.dialog.get_untracked() {
                if !dialog.open() {
                    self.shown.set_value(dialog.show_modal().is_ok());
                } else if ticket.verdict() != crate::focus_guard::Verdict::Proceed {
                    // A field of the new screen already has focus: its text must reach it (#927).
                    return;
                }
                if let Ok(Some(title)) = dialog.query_selector("#worksheet-dialog-title")
                    && let Some(title) = title.dyn_ref::<web_sys::HtmlElement>()
                {
                    let _ = title.focus();
                }
            }
        });
    }

    fn open_from(self, event: web_sys::MouseEvent, screen: Screen) {
        if self.screen.with_untracked(Option::is_none) || self.kept.get_untracked() {
            let opener = event
                .target()
                .and_then(|target| target.dyn_into::<web_sys::Element>().ok())
                .and_then(|target| target.closest("button").ok().flatten())
                .and_then(|button| button.dyn_into::<web_sys::HtmlElement>().ok());
            self.opener.set_value(opener);
        }
        if !self.resume() {
            self.open(screen);
        }
    }

    fn change(self, change: Change, message: impl Into<String>, focus: Option<String>, undo: bool) {
        self.close();
        let result = self.session.change(change, |_| message.into(), focus, undo);
        self.session.report_validation(result);
    }

    fn change_with_balance(self, change: Change, number: u8, message: &str, focus: Option<String>) {
        let result = self.session.change(
            change,
            |sheet| {
                sheet.level(number).map_or_else(
                    || message.into(),
                    |level| {
                        format!(
                            "{message} {}. {}.",
                            level_name(number),
                            level.balance(sheet)
                        )
                    },
                )
            },
            focus,
            false,
        );
        self.session.report_validation(result);
    }

    fn try_change(
        self,
        change: Change,
        message: impl Into<String>,
        focus: Option<String>,
        undo: bool,
    ) -> Result<(), &'static str> {
        if let Err(error) = self.session.change(change, |_| message.into(), focus, undo) {
            self.error.set(error.into());
            return Err(error);
        }
        self.close();
        Ok(())
    }

    fn canonical(self, id: &EntryId) -> EntryId {
        self.aliases_ready.track();
        self.library
            .with_value(|library| library.canonical_target(id))
    }

    fn title(self, id: &EntryId) -> String {
        let canonical = self.canonical(id);
        self.library
            .with_value(|library| {
                library
                    .stub(&canonical)
                    .filter(|stub| stub.kind == cast_iron_schema::EntryKind::Spell)
                    .map(|stub| stub.title.clone())
            })
            .unwrap_or_else(|| format!("Unavailable spell ({id})"))
    }

    fn read(
        self,
        event: web_sys::MouseEvent,
        spell: EntryId,
        subtitle: String,
        control: String,
        level: Option<u8>,
    ) {
        self.open_from(
            event,
            Screen::Read(Read {
                spell,
                subtitle,
                origin: Origin { control, level },
            }),
        );
    }

    fn open_entry(self, spell: EntryId, origin: Origin) {
        VISITS.with_borrow_mut(|visits| {
            visits.insert(
                self.visit,
                Visit {
                    mode: self.mode.get_untracked(),
                    origin: Some(origin),
                    book: self.book_filter.get_untracked(),
                },
            );
        });
        route::remember_scroll();
        // The spell page takes the entry of the dialog over, so Back returns to the worksheet.
        let over = self.entries.holds_current();
        self.hide();
        self.screen.set(None);
        let to = Route::entry(spell);
        if over {
            route::replace_flagged(&to, FROM_WORKSHEET);
        } else {
            route::push_flagged(&to, FROM_WORKSHEET);
        }
        self.entries.forget();
    }

    fn pick(self, event: web_sys::MouseEvent, purpose: Purpose) {
        let Some(sheet) = self.sheet.get_untracked() else {
            return;
        };
        self.open_from(event, Screen::Pick(Pick::new(purpose, &sheet)));
    }
}

#[component]
pub fn Spellcasting() -> impl IntoView {
    set_title("Spellcasting");
    let session = expect_context::<Session>();
    let visit = route::mark_current_entry(VISIT);
    let memory = VISITS
        .with_borrow_mut(|visits| visits.get(&visit))
        .unwrap_or_default();
    let library = use_library();
    let page = Page {
        session,
        visit,
        mode: RwSignal::new(memory.mode),
        book_filter: RwSignal::new(memory.book),
        sheet: Memo::new(move |_| session.current()),
        library: StoredValue::new_local(library.clone()),
        lists: RwSignal::new_local(None),
        aliases_ready: RwSignal::new(library.aliases_loaded()),
        summaries: RwSignal::new_local(BTreeMap::new()),
        screen: RwSignal::new_local(None),
        error: RwSignal::new(String::new()),
        dialog: NodeRef::new(),
        opener: StoredValue::new_local(None),
        entries: DialogEntries::of_tool(&[VISIT]),
        touched: StoredValue::new(false),
        kept: RwSignal::new(false),
        shown: StoredValue::new(false),
    };
    page.entries
        .watch(move |level| page.back_to(level), move || page.resume());
    session.refresh_on_mount();
    spawn_local(async move {
        let _ = library.ensure_aliases().await;
        page.aliases_ready.try_set(true);
        if let Ok(Some(lists)) = library.spell_lists().await {
            page.lists.try_set(Some(lists));
        }
    });

    if let Some(origin) = memory.origin {
        let pending = StoredValue::new(Some(origin));
        // The rows of the last visit are on screen before the read that `refresh_on_mount` starts is
        // done. A reader who has moved the focus by then keeps it.
        let arrival = crate::focus_guard::FocusTicket::take();
        effect(move || {
            if !session.busy.get()
                && session.ready()
                && let Some(origin) = pending.get_value()
            {
                pending.set_value(None);
                if arrival.verdict() == crate::focus_guard::Verdict::ScrollOnly {
                    return;
                }
                focus_after_render(origin.control, origin.level, false);
            }
        });
    }
    effect(move || {
        if let Some(id) = session.focus.get() {
            session.focus.set(None);
            focus_after_render(id, None, true);
        }
    });
    effect(move || {
        if !session.busy.get()
            && session.ready()
            && page
                .sheet
                .with(|sheet| !sheet.as_ref().is_some_and(Worksheet::show_book))
            && page.mode.get_untracked() == Mode::Book
        {
            page.set_mode(Mode::Play);
        }
    });
    reader::load_summaries(page);
    let configured = move || page.sheet.with(Option::is_some);
    // Every save writes the failure and the snapshot. The memo stops those writes here, so the
    // rows and the scroll position stay (#916).
    let stage = Memo::new(move |_| {
        if session.is_corrupt() {
            Stage::Corrupt
        } else if !session.ready() {
            Stage::Loading
        } else if configured() {
            Stage::Sheet
        } else {
            Stage::Empty
        }
    });
    let busy = session.waits();
    let roster = move || {
        page.sheet.with(|s| {
            s.as_ref()
                .map(Worksheet::roster_summary)
                .unwrap_or_default()
        })
    };
    view! {
        <div class="worksheet" on:click:capture=ignore_waiting_press>
            <Crumbs items=vec![Crumb::new("Tools", Route::Quick)] />
            <header class="worksheet-heading worksheet-page-head">
                <h1 id="worksheet-heading" tabindex="-1">"Spellcasting"</h1>
                <Show when=move || !roster().is_empty()>
                    <p class="worksheet-roster worksheet-muted">{roster}</p>
                </Show>
            </header>
            <div class="worksheet-status-bar">
                <p role="status" class="status worksheet-status">{move || session.status.get()}</p>
                <Show when=move || session.global_undo()>
                    <button class="text-btn" aria-label="Undo last change" aria-disabled=busy on:click=move |_| session.undo()>"Undo"</button>
                </Show>
                <Show when=move || page.kept.get()>
                    <button class="text-btn" on:click=move |_| { page.resume(); }>"Continue editing"</button>
                </Show>
            </div>
            <p class="error worksheet-alert" id="worksheet-error" tabindex="-1" role="alert">{move || session.error()}</p>
            <Show when=move || session.shows_retry()>
                <button class="btn" aria-disabled=busy on:click=move |_| session.retry()>"Retry"</button>
            </Show>
            {move || match stage.get() {
                Stage::Corrupt => {
                    let (message, raw) = session.corrupt().unwrap_or_default();
                    crate::views::saved_record::recovery(
                        "Your saved worksheet can't be read",
                        "Copy the saved data below if you want to keep a copy, then reset the worksheet to start fresh.",
                        view! {
                            <div class="actions">
                                <button class="btn" aria-disabled=busy
                                    on:click=move |event| page.open_from(event, Screen::Confirm(Confirm::reset(false)))>"Reset worksheet"</button>
                            </div>
                        }.into_any(),
                        &message,
                        &raw,
                    )
                }
                Stage::Loading => {
                    if session.busy.get() {
                        view! { <p role="status">"Loading worksheet…"</p> }.into_any()
                    } else {
                        ().into_any()
                    }
                }
                Stage::Empty => {
                    view! {
                        <section class="worksheet-empty">
                            <h2>"Track your daily slots"</h2>
                            <p>"Fill slots from your class table or enter them manually. Add multiple classes as you multiclass."</p>
                            <p class="muted">"Your worksheet will be saved on this device."</p>
                            {move || session.backup_roster().map(|roster| view! {
                                <p>{format!("Your previous worksheet, {roster}, is in Transfer worksheet.")}</p>
                            })}
                            <div class="actions worksheet-empty-actions">
                                <button class="btn btn-primary" aria-disabled=busy
                                    on:click=move |event| page.open_from(event, Screen::Setup)>"Set up worksheet"</button>
                                <button class="btn" hidden=move || session.has_backup()
                                    aria-disabled=busy
                                    on:click=move |event| page.open_from(event, Screen::Transfer)>"Import worksheet"</button>
                            </div>
                        </section>
                    }.into_any()
                }
                Stage::Sheet => view! { <WorksheetBody page /> }.into_any(),
            }}
            {move || (session.ready() && (configured() || session.has_backup())).then(|| view! {
                <footer class="worksheet-tools">
                    <button class="btn btn-quiet" aria-disabled=busy on:click=move |event| page.open_from(event, Screen::Transfer)>"Transfer worksheet"</button>
                </footer>
            })}
            <editor::Dialog page />
        </div>
    }
}

#[component]
fn WorksheetBody(page: Page) -> impl IntoView {
    let book = move || {
        page.sheet
            .with(|sheet| sheet.as_ref().is_some_and(Worksheet::show_book))
    };
    let spent = move || {
        page.sheet
            .with(|sheet| sheet.as_ref().map_or(0, Worksheet::spent))
    };
    let can_add_class = move || {
        page.sheet
            .with(|s| s.as_ref().is_some_and(|s| s.classes.len() < MAX_CLASSES))
    };
    let busy = page.session.waits();
    view! {
        <div class="worksheet-modes">
            <div class="worksheet-mode-tabs" role="group" aria-label="Worksheet mode">
                <button id="worksheet-play" class="worksheet-tab" aria-pressed=move || (page.mode.get() == Mode::Play).to_string()
                    on:click=move |_| page.set_mode(Mode::Play)>"In play"</button>
                <button id="worksheet-prepare" class="worksheet-tab" aria-pressed=move || (page.mode.get() == Mode::Prepare).to_string()
                    on:click=move |_| page.set_mode(Mode::Prepare)>"Prepare"</button>
                <Show when=book>
                    <button class="worksheet-tab" aria-pressed=move || (page.mode.get() == Mode::Book).to_string()
                        on:click=move |_| page.set_mode(Mode::Book)>"Spellbook"</button>
                </Show>
            </div>
            <button class="btn btn-quiet worksheet-restore-btn" hidden=move || page.mode.get() == Mode::Book
                aria-disabled=busy disabled=move || spent() == 0
                on:click=move |event| page.open_from(event, Screen::Confirm(Confirm::restore(spent())))>"Restore all"</button>
        </div>
        <Show when=move || page.mode.get() == Mode::Prepare>
            <div class="worksheet-tools worksheet-prep-bar">
                <button class="btn" aria-disabled=busy
                    on:click=move |event| page.open_from(event, Screen::Classes)>"Casting setup"</button>
                <button class="btn" aria-disabled=busy disabled=move || !can_add_class()
                    on:click=move |event| page.open_from(event, Screen::AddClass)>"Add class"</button>
            </div>
        </Show>
        <Show when=move || page.mode.get() != Mode::Book || !book()>
            <KeyedControls keys=Signal::derive(move || page.sheet.with(|sheet| {
                    let mut levels: Vec<_> = sheet.iter()
                        .flat_map(|sheet| sheet.levels.iter().map(|level| u32::from(level.number))).collect();
                    cast_iron_sort::sort_by(&mut levels, |&a, &b| (a == 0, a).cmp(&(b == 0, b)));
                    levels
                }))
                render=Callback::new(move |level| view! { <LevelView page number=level as u8 /> }.into_fresh())
            />
            <Show when=move || page.mode.get() == Mode::Prepare>
                <div class="worksheet-tools">
                    <button class="btn" aria-disabled=busy
                        disabled=move || page.sheet.with(|s| s.as_ref().is_some_and(|s| s.levels.len() == 10 && !s.is_multiclass()))
                        on:click=move |event| page.open_from(event, Screen::AddLevel)>"Add a spell level"</button>
                </div>
            </Show>
            <Conversions page />
        </Show>
        <Show when=move || page.mode.get() == Mode::Book && book()>
            <Book page />
        </Show>
    }
}

// Worksheet rows are built once per key. Their child signals patch the controls in place.
#[component]
fn KeyedControls(keys: Signal<Vec<u32>>, render: Callback<u32, AnyView>) -> impl IntoView {
    view! { <For each=move || keys.get() key=|key| *key children=move |key| render.run(key) /> }
}

#[component]
fn LevelView(page: Page, number: u8) -> impl IntoView {
    let level = Memo::new(move |_| {
        page.sheet
            .with(|sheet| sheet.as_ref()?.level(number).cloned())
    });
    let has_individual = move || {
        number > 0
            && page.sheet.with(|s| {
                s.as_ref()
                    .is_some_and(|s| s.classes.iter().any(|c| c.style == Style::Individual))
            })
    };
    let shared_classes = move || {
        if number == 0 {
            return Vec::new();
        }
        page.sheet.with(|s| {
            s.as_ref()
                .map(|s| {
                    s.classes
                        .iter()
                        .filter(|c| c.style != Style::Individual)
                        .map(|c| c.id)
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default()
        })
    };
    let busy = page.session.waits();
    view! {
        <section class="worksheet-level" aria-labelledby=level_id(number)>
            <header class="worksheet-heading">
                <h2 id=level_id(number) tabindex="-1">{level_name(number)}</h2>
                <span class="worksheet-muted worksheet-balance">{move || {
                    page.sheet.with(|sheet| {
                        let sheet = sheet.as_ref()?;
                        Some(sheet.level(number)?.balance(sheet))
                    })
                }}</span>
            </header>
            <KeyedControls
                keys=Signal::derive(move || level.with(|l| l.iter().flat_map(|l| l.pools.iter().map(|p| p.class_id)).collect()))
                render=Callback::new(move |class_id| {
                    let pool = move || level.with(|l| l.as_ref().and_then(|l| l.pool(class_id).cloned()));
                    let show_label = move || {
                        page.is_multiclass()
                            || level.with(|l| l.as_ref().is_some_and(|l| {
                                l.rows.iter().any(|r| page.sheet.with(|s| s.as_ref().is_some_and(|s| s.class_is_individual(r.class_id, number))))
                            }))
                    };
                    view! {
                        <div class="worksheet-pool-bar">
                            <Show when=show_label>
                                <span class="worksheet-muted worksheet-pool-label">{move || {
                                    pool().map(|p| format!("{} · {}", page.class_name(class_id), p.balance()))
                                }}</span>
                            </Show>
                            <div class="worksheet-tools worksheet-pool-actions">
                                <button id=pool_expend_id(class_id, number) class="btn"
                                    aria-disabled=busy disabled=move || pool().is_none_or(|p| p.used >= p.capacity)
                                    on:click=move |_| pool_change(page, class_id, number, true)>"Expend one"</button>
                                <button id=pool_restore_id(class_id, number) class="btn"
                                    aria-disabled=busy disabled=move || pool().is_none_or(|p| p.used == 0)
                                    on:click=move |_| pool_change(page, class_id, number, false)>"Restore one"</button>
                                <Show when=move || page.mode.get() == Mode::Prepare>
                                    <button class="btn" aria-disabled=busy
                                        on:click=move |event| page.open_from(event, Screen::Capacity(class_id, number))>"Edit pool size"</button>
                                </Show>
                            </div>
                        </div>
                    }.into_fresh()
                })
            />
            <ul class="worksheet-rows">
                <KeyedControls
                    keys=Signal::derive(move || level.with(|level| {
                        level.iter().flat_map(|l| l.rows.iter().map(|row| row.key)).collect()
                    }))
                    render=Callback::new(move |key| view! { <Slot page number row_key=key level /> }.into_fresh())
                />
            </ul>
            <Show when=move || page.mode.get() == Mode::Prepare>
                <div class="worksheet-tools">
                    <Show when=move || number == 0>
                        <button class="btn" aria-disabled=busy
                            disabled=move || level.with(|l| l.as_ref().is_none_or(|l| l.rows.len() >= usize::from(MAX_COUNT)))
                            on:click=move |event| {
                                if page.is_multiclass() {
                                    page.open_from(event, Screen::AddSlot(0));
                                } else {
                                    let cid = page.sheet.with_untracked(|s| s.as_ref().map_or(0, |s| s.primary_class().id));
                                    page.pick(event, Purpose::Row { class_id: cid, number: 0, row: None });
                                }
                            }>"Add cantrip"</button>
                    </Show>
                    <Show when=has_individual>
                        <button class="btn" aria-disabled=busy
                            disabled=move || level.with(|l| l.as_ref().is_none_or(|l| l.rows.len() >= usize::from(MAX_COUNT)))
                            on:click=move |event| {
                                if page.is_multiclass() {
                                    page.open_from(event, Screen::AddSlot(number));
                                } else {
                                    let cid = page.sheet.with_untracked(|s| s.as_ref().map_or(0, |s| s.primary_class().id));
                                    page.change(
                                        Change::AddRow { class_id: cid, number, spell: None, kind: SlotKind::Standard },
                                        "Open slot added.",
                                        None,
                                        false,
                                    );
                                }
                            }>"Add open slot"</button>
                    </Show>
                    <KeyedControls keys=Signal::derive(shared_classes)
                        render=Callback::new(move |cid| {
                            let label = move || page.sheet.with(|sheet| {
                                let sheet = sheet.as_ref()?;
                                let class = sheet.class(cid)?;
                                let base = if class.style == Style::Hybrid { "Prepare a spell" } else { "Add known spell" };
                                Some(if sheet.is_multiclass() { format!("{base} ({})", class.name) } else { base.into() })
                            });
                            view! {
                                <button class="btn" aria-disabled=busy
                                    disabled=move || level.with(|l| l.as_ref().is_none_or(|l| l.rows.len() >= usize::from(MAX_COUNT)))
                                    on:click=move |event| page.pick(event, Purpose::Row { class_id: cid, number, row: None })>{label}</button>
                            }.into_fresh()
                        })
                    />
                    <button class="btn btn-quiet"
                        aria-disabled=busy disabled=move || !can_remove_level(page, number)
                        on:click=move |event| page.open_from(event, Screen::Confirm(Confirm::change(
                            "Remove this spell level?",
                            format!("Remove {} and its slots from the worksheet.", level_name(number)),
                            "Remove spell level",
                            Change::RemoveLevel(number),
                            "Spell level removed.",
                            Some("worksheet-heading".into()),
                        )))>"Remove spell level"</button>
                </div>
            </Show>
        </section>
    }
}

fn can_remove_level(page: Page, number: u8) -> bool {
    page.sheet.with(|s| {
        s.as_ref().is_some_and(|s| {
            s.level(number).is_some_and(|l| l.spent() == 0)
                && (number == 0 || s.levels.iter().any(|l| l.number > 0 && l.number != number))
        })
    })
}

fn pool_change(page: Page, class_id: u32, number: u8, expend: bool) {
    let (change, message, focus) = if expend {
        let exhausted = page.sheet.with_untracked(|s| {
            s.as_ref()
                .and_then(|s| s.level(number))
                .and_then(|l| l.pool(class_id))
                .is_some_and(|p| p.used + 1 >= p.capacity)
        });
        (
            Change::ExpendPool { class_id, number },
            "Slot expended.",
            Some(if exhausted {
                pool_restore_id(class_id, number)
            } else {
                pool_expend_id(class_id, number)
            }),
        )
    } else {
        let focus = page
            .sheet
            .with_untracked(|s| {
                let lvl = s.as_ref()?.level(number)?;
                let pool = lvl.pool(class_id)?;
                if pool.used > 1 {
                    Some(pool_restore_id(class_id, number))
                } else {
                    lvl.rows
                        .iter()
                        .find(|r| r.class_id == class_id)
                        .map(|r| act_id(r.key))
                }
            })
            .or_else(|| Some(level_id(number)));
        (
            Change::Restore {
                class_id: Some(class_id),
                number,
                key: 0,
            },
            "Slot restored.",
            focus,
        )
    };
    page.change_with_balance(change, number, message, focus);
}

#[component]
fn Slot(page: Page, number: u8, row_key: u32, level: Memo<Option<Level>>) -> impl IntoView {
    let row = Memo::new(move |_| {
        level.with(|level| {
            level
                .as_ref()?
                .rows
                .iter()
                .find(|row| row.key == row_key)
                .cloned()
        })
    });
    let class_id = move || row.with(|r| r.as_ref().map_or(0, |r| r.class_id));
    let position = move || {
        level.with(|level| {
            level
                .as_ref()
                .and_then(|l| l.rows.iter().position(|row| row.key == row_key))
                .map_or(0, |i| i + 1)
        })
    };
    let individual = move || {
        let cid = class_id();
        page.sheet.with(|s| {
            s.as_ref()
                .is_some_and(|s| s.class_is_individual(cid, number))
        })
    };
    let title = move || {
        row.with(|r| {
            r.as_ref()
                .and_then(|r| r.spell.as_ref())
                .map_or_else(|| "Open slot".into(), |id| page.title(id))
        })
    };
    let has_spell = move || row.with(|r| r.as_ref().is_some_and(|r| r.spell.is_some()));
    let spent = move || row.with(|r| r.as_ref().is_some_and(|r| r.spent));
    let preparing = move || page.mode.get() == Mode::Prepare;
    let summary = Memo::new(move |_| row.with(|row| row.as_ref()?.spell.clone()));
    let action = move || {
        if !has_spell() {
            "Prepare"
        } else if preparing() {
            "Swap"
        } else if spent() {
            "Restore"
        } else {
            "Expend"
        }
    };
    // The pool's own line can be far above the row, so the row says what is left in it.
    let pool_left = move || {
        if number == 0 || preparing() || individual() {
            return None;
        }
        level.with(|level| {
            let pool = level.as_ref()?.pool(class_id())?;
            Some(format!(
                "{} of {} slots left",
                pool.available(),
                pool.capacity
            ))
        })
    };
    let slot_kind = move || row.with(|r| r.as_ref().map_or(SlotKind::Standard, |r| r.notes.kind));
    let busy = page.session.waits();
    view! {
        <li class="worksheet-row" class:worksheet-spent=spent data-slot=row_key>
            <div class="worksheet-spell">
                <Show when=has_spell fallback=move || view! { <strong class="worksheet-open-label">"Open slot"</strong> }>
                    <reader::Summary page spell=summary>
                        <button class="worksheet-name" id=read_id(row_key)
                            aria-label=move || format!("{} · {}, {} {}", title(), level_name(number),
                                if individual() { "slot" } else { "spell" }, position())
                            on:click=move |event| {
                                if let Some(row) = row.get_untracked() && let Some(spell) = row.spell {
                                    let mut subtitle = format!("{} · {}", level_name(number),
                                        if individual() { format!("Slot {}", position()) } else { "Repertoire".into() });
                                    if page.is_multiclass() {
                                        subtitle.push_str(&format!(" · {}", page.class_name(row.class_id)));
                                    }
                                    if let Some(badge) = row.notes.kind.badge() {
                                        subtitle.push_str(&format!(" · {badge}"));
                                    }
                                    if row.spent { subtitle.push_str(" · Expended"); }
                                    if !row.notes.label.is_empty() { subtitle.push_str(&format!(" · {}", row.notes.label)); }
                                    page.read(event, spell, subtitle, read_id(row_key), Some(number));
                                }
                            }>{title}</button>
                    </reader::Summary>
                </Show>
                <span class="worksheet-muted worksheet-note">
                    {move || {
                        let cid = class_id();
                        let kind = slot_kind();
                        let class_label = page.is_multiclass().then(|| page.class_name(cid));
                        let extra = row.with(|r| {
                            r.as_ref().map(|r| {
                                let mut notes = Vec::new();
                                if r.spent { notes.push("Expended"); }
                                if !r.notes.label.is_empty() { notes.push(&r.notes.label); }
                                if r.notes.nonconvertible { notes.push("No conversion"); }
                                notes.join(" · ")
                            }).unwrap_or_default()
                        });
                        let badge = kind.badge();
                        let mut parts: Vec<String> = Vec::new();
                        if let Some(cls) = class_label && !cls.is_empty() {
                            parts.push(cls);
                        }
                        if let Some(b) = badge {
                            parts.push(b.to_owned());
                        }
                        if !extra.is_empty() {
                            parts.push(extra);
                        }
                        parts.extend(pool_left());
                        let is_specialty = kind.is_specialty();
                        let is_bonus = kind == SlotKind::Bonus;
                        let text = parts.join(" · ");
                        if text.is_empty() {
                            ().into_any()
                        } else if is_specialty {
                            view! { <span class="worksheet-kind-specialty">{text}</span> }.into_any()
                        } else if is_bonus {
                            view! { <span class="worksheet-kind-bonus">{text}</span> }.into_any()
                        } else {
                            view! { {text} }.into_any()
                        }
                    }}
                </span>
            </div>
            <div class="worksheet-row-actions">
                <Show when=move || number != 0 || preparing()>
                    <button class="btn worksheet-action" id=act_id(row_key)
                        aria-disabled=busy
                        disabled=move || action() == "Expend" && !individual()
                            && level.with(|l| l.as_ref().and_then(|l| l.pool(class_id())).is_none_or(|p| p.used >= p.capacity))
                        aria-label=move || format!("{} {} · {}, {} {}", action(), title(), level_name(number),
                            if individual() { "slot" } else { "spell" }, position())
                        on:click=move |event| match action() {
                            "Prepare" | "Swap" => page.pick(event, Purpose::Row {
                                class_id: class_id(),
                                number,
                                row: Some(row_key),
                            }),
                            "Restore" => {
                                let change = Change::Restore {
                                    class_id: None,
                                    number,
                                    key: row_key,
                                };
                                page.change_with_balance(change, number, "Slot restored.", Some(act_id(row_key)));
                            }
                            _ => {
                                let cid = class_id();
                                let change = Change::Expend(number, row_key);
                                let focus = if !individual()
                                    && level.with_untracked(|l| {
                                        l.as_ref()
                                            .and_then(|l| l.pool(cid))
                                            .is_some_and(|p| p.used + 1 == p.capacity)
                                    })
                                {
                                    pool_restore_id(cid, number)
                                } else {
                                    act_id(row_key)
                                };
                                page.change_with_balance(change, number, "Slot expended.", Some(focus));
                            }
                        }>{action}</button>
                </Show>
                <Show when=preparing>
                    <button class="btn btn-quiet" aria-disabled=busy
                        aria-label=move || format!("Edit {} · {}, {} {}", title(), level_name(number),
                            if individual() { "slot" } else { "spell" }, position())
                        on:click=move |event| page.open_from(event, Screen::Notes(number, row_key))>"Edit"</button>
                </Show>
            </div>
            <Show when=move || page.session.row_undo(row_key)>
                <div class="worksheet-row-undo">
                    // The persistent status region above announces the same message.
                    <span aria-hidden="true">{move || page.session.status.get()}</span>
                    <button class="text-btn" aria-label="Undo last change" aria-disabled=busy
                        on:click=move |_| page.session.undo()>"Undo"</button>
                </div>
            </Show>
        </li>
    }
}

#[component]
fn Conversions(page: Page) -> impl IntoView {
    let references = Memo::new(move |_| {
        page.sheet.with(|s| {
            s.as_ref()
                .map(|s| s.conversions.clone())
                .unwrap_or_default()
        })
    });
    let busy = page.session.waits();
    view! {
        <Show when=move || page.mode.get() == Mode::Prepare || references.with(|r| !r.is_empty())>
            <section class="worksheet-level" aria-labelledby="worksheet-conversions">
                <h2 id="worksheet-conversions" tabindex="-1">"Conversions"</h2>
                <p class="worksheet-muted">"For casting a different spell from a prepared slot, such as a cleric’s cure spells or a druid’s summons. To convert, use the Expend action of the slot."</p>
                <Show when=move || page.mode.get() == Mode::Prepare>
                    <div class="worksheet-tools">
                        <button class="btn" aria-disabled=busy
                            on:click=move |event| page.pick(event, Purpose::Conversion(None))>"Add a conversion"</button>
                        <button class="btn" aria-disabled=busy
                            on:click=move |event| page.open_from(event, Screen::StartingLists)>"Add a starting list"</button>
                    </div>
                </Show>
                <ul class="worksheet-rows">
                    <KeyedControls keys=Signal::derive(move || references.with(|items| {
                        let mut items: Vec<_> = items.iter().map(|item| (item.minimum, item.key)).collect();
                        cast_iron_sort::sort_by(&mut items, Ord::cmp);
                        items.into_iter().map(|(_, key)| key).collect()
                    }))
                    render=Callback::new(move |key| {
                        let reference = move || references.with(|items| items.iter().find(|item| item.key == key).cloned());
                        view! {
                            <li class="worksheet-row">
                                <div>
                                    <button class="worksheet-name" id=read_id(key) on:click=move |event| {
                                        if let Some(item) = reference() {
                                            let context = format!("Conversion · {} · {}", item.source, conversion_note(&item));
                                            page.read(event, item.spell, context, read_id(key), None);
                                        }
                                    }>{move || reference().map(|item| page.title(&item.spell))}</button>
                                    <div class="worksheet-muted worksheet-note">{move || reference().map(|item|
                                        format!("{} · {}", item.source, conversion_note(&item)))}</div>
                                </div>
                                <Show when=move || page.mode.get() == Mode::Prepare>
                                    <button class="btn btn-quiet" aria-disabled=busy
                                        aria-label=move || reference().map(|item|
                                            format!("Edit conversion for {} · {}", page.title(&item.spell), item.source))
                                        on:click=move |event| {
                                        if let Some(item) = reference() {
                                            page.open_from(event, Screen::Conversion(item));
                                        }
                                    }>"Edit conversion"</button>
                                </Show>
                            </li>
                        }.into_fresh()
                    })
                    />
                </ul>
            </section>
        </Show>
    }
}

fn conversion_note(item: &Conversion) -> String {
    let minimum = format!("{} or higher", level_name(item.minimum));
    if item.conditions.is_empty() {
        minimum
    } else {
        format!("{minimum} · {}", item.conditions)
    }
}

#[component]
fn Book(page: Page) -> impl IntoView {
    let book_size = Memo::new(move |_| page.sheet.with(|s| s.as_ref().map_or(0, |s| s.book.len())));
    let full = move || book_size.get() >= MAX_REFERENCES;
    let filter = page.book_filter;
    let class_options = Memo::new(move |_| {
        page.sheet.with(|sheet| {
            let mut options = vec![(String::new(), "All classes".into())];
            if let Some(sheet) = sheet.as_ref() {
                for class in &sheet.classes {
                    let list = class.list.trim();
                    if !list.is_empty()
                        && !options
                            .iter()
                            .any(|(key, _)| key.eq_ignore_ascii_case(list))
                    {
                        options.push((list.to_owned(), list.to_owned()));
                    }
                }
            }
            options
        })
    });
    let class_choice = Memo::new(move |_| {
        filter.with(|filter| {
            if class_options.with(|options| options.iter().any(|(key, _)| *key == filter.class)) {
                filter.class.clone()
            } else {
                String::new()
            }
        })
    });
    let rows = Memo::new(move |_| {
        let class = class_choice.get();
        page.sheet.with(|sheet| {
            let Some(sheet) = sheet.as_ref() else {
                return Vec::new();
            };
            page.lists.with(|lists| {
                let lists = lists.as_deref();
                let classes = class_options.with(|options| {
                    options
                        .iter()
                        .filter(|(key, _)| !key.is_empty())
                        .filter_map(|(key, _)| crate::graph::find_list(lists?, key))
                        .collect::<Vec<_>>()
                });
                let selected = lists.and_then(|lists| crate::graph::find_list(lists, &class));
                let mut rows = Vec::new();
                for id in &sheet.book {
                    let spell = page.canonical(id);
                    let level = lists.and_then(|lists| {
                        let index = reader::spell_index(lists, &spell)?;
                        if let Some(class) = selected {
                            reader::class_spell_level(class, index)
                        } else {
                            let level = |class| reader::class_spell_level(class, index);
                            if classes.is_empty() {
                                lists.classes.iter().filter_map(level).min()
                            } else {
                                classes.iter().copied().filter_map(level).min()
                            }
                        }
                    });
                    if selected.is_none() || level.is_some() {
                        rows.push((id.clone(), level, normalize(&page.title(&spell))));
                    }
                }
                cast_iron_sort::sort_by(&mut rows, |a, b| {
                    a.1.unwrap_or(u8::MAX)
                        .cmp(&b.1.unwrap_or(u8::MAX))
                        .then_with(|| a.2.cmp(&b.2))
                        .then_with(|| a.0.cmp(&b.0))
                });
                rows
            })
        })
    });
    let matches = Memo::new(move |_| {
        let (title, level) = filter.with(|f| (normalize(&f.title), f.level.parse::<u8>().ok()));
        rows.with(|rows| {
            rows.iter()
                .filter(|(_, number, name)| {
                    name.contains(&title) && level.is_none_or(|n| Some(n) == *number)
                })
                .map(|(id, _, _)| id.clone())
                .collect::<Vec<_>>()
        })
    });
    let level_options = Signal::derive(|| {
        std::iter::once((String::new(), "All levels".into()))
            .chain((0..=9).map(|n| (n.to_string(), level_name(n))))
            .collect()
    });
    let busy = page.session.waits();
    view! {
        <section class="worksheet-level" aria-labelledby="worksheet-book">
            <h2 id="worksheet-book" tabindex="-1">"Spellbook"</h2>
            <button class="btn" id="worksheet-record-spell" aria-disabled=busy disabled=full
                aria-describedby=move || full().then_some("worksheet-book-limit")
                on:click=move |event| page.pick(event, Purpose::Book)>"Record a spell"</button>
            <Show when=full>
                <p id="worksheet-book-limit" class="worksheet-muted">
                    {format!("The spellbook holds up to {MAX_REFERENCES} spells. Remove a spell before recording another.")}
                </p>
            </Show>
            <Show when=move || book_size.get() == 0>
                <p class="worksheet-muted">"Your spellbook is empty. Record a spell to use it when preparing slots."</p>
            </Show>
            <Show when=move || book_size.get() != 0>
                <div class="worksheet-picker worksheet-book-filters">
                    <editor::FilterField label="Find in spellbook"
                        value=Signal::derive(move || filter.with(|f| f.title.clone()))
                        change=Callback::new(move |title| filter.update(|f| f.title = title)) />
                    <Show when=move || class_options.with(|options| options.len() > 1)>
                        <editor::ChoiceMenu label="Class" options=Signal::derive(move || class_options.get())
                            selected=Signal::derive(move || class_choice.get())
                            choose=Callback::new(move |class| filter.update(|f| f.class = class)) />
                    </Show>
                    <editor::ChoiceMenu label="Spell level" options=level_options
                        selected=Signal::derive(move || filter.with(|f| f.level.clone()))
                        choose=Callback::new(move |level| filter.update(|f| f.level = level)) />
                </div>
                <p class="worksheet-muted" role="status">{move || matches.with(|rows| {
                    if rows.is_empty() {
                        "No spells match. Try another name, class, or level.".to_owned()
                    } else {
                        crate::fmt::pluralize(rows.len(), "spell", "spells")
                    }
                })}</p>
            </Show>
            <ul class="worksheet-rows">
                <reader::SpellRows rows=Signal::derive(move || matches.get())
                    render=Callback::new(move |spell: EntryId| {
                        let id = format!("worksheet-book-{spell}");
                        let facts_id = format!("{id}-facts");
                        let description = facts_id.clone();
                        let open = spell.clone();
                        let read_control = id.clone();
                        let title_spell = spell.clone();
                        let remove_spell = spell.clone();
                        let open_for_remove = spell.clone();
                        let facts = Memo::new(move |_| page.lists.with(|lists| {
                            let id = page.canonical(&spell);
                            let number = rows.with(|rows| rows.iter().find(|row| row.0 == spell).and_then(|row| row.1));
                            lists.as_deref().map(|lists| reader::spell_meta(lists, &id, number)).unwrap_or_default()
                        }));
                        view! {
                            <li class="worksheet-row">
                                <div class="worksheet-spell">
                                    <button class="worksheet-name" id=id aria-describedby=description
                                        on:click=move |event| page.read(event, open.clone(), "Spellbook".into(), read_control.clone(), None)>
                                        {move || page.title(&title_spell)}
                                    </button>
                                    <reader::SpellFacts id=facts_id facts />
                                </div>
                                <button class="btn btn-quiet" aria-disabled=busy
                                    aria-label=move || format!("Remove {} from spellbook", page.title(&remove_spell))
                                    on:click=move |event| page.open_from(event, Screen::Confirm(Confirm::change(
                                        "Remove from spellbook?", format!("Remove {} from the book. Preparations will be kept.", page.title(&open_for_remove)),
                                        "Remove", Change::Forget(open_for_remove.clone()), "Spell removed from the book.", Some("worksheet-record-spell".into()),
                                    )))>"Remove"</button>
                            </li>
                        }.into_fresh()
                    })
                />
            </ul>
        </section>
    }
}
