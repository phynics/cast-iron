mod editor;
mod reader;
mod session;

use crate::library::{Library, use_library};
use crate::route::{self, Route};
use crate::spellcasting::{
    Change, Conversion, Level, MAX_CLASSES, MAX_COUNT, SlotKind, Style, Worksheet,
};
use crate::views::crumbs::{Crumb, Crumbs};
use crate::views::icons;
use crate::views::util::{effect, set_title};
use cast_iron_schema::{EntryId, SpellLists};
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

#[derive(Clone, Default)]
struct Visit {
    mode: Mode,
    origin: Option<Origin>,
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

fn plain_click(event: &web_sys::MouseEvent) -> bool {
    !event.default_prevented()
        && event.button() == 0
        && !event.ctrl_key()
        && !event.meta_key()
        && !event.shift_key()
        && !event.alt_key()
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
pub fn restores_row_focus() -> bool {
    route::current_entry_mark(VISIT).is_some_and(|visit| {
        VISITS.with_borrow_mut(|visits| {
            visits
                .get(&visit)
                .is_some_and(|visit| visit.origin.is_some())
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
                .or_else(|| level.and_then(|level| doc.get_element_by_id(&level_id(level))))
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
    sheet: Memo<Option<Worksheet>>,
    library: StoredValue<Library, LocalStorage>,
    lists: RwSignal<Option<Rc<SpellLists>>, LocalStorage>,
    aliases_ready: RwSignal<bool>,
    summaries: RwSignal<BTreeMap<EntryId, String>, LocalStorage>,
    screen: RwSignal<Option<Screen>, LocalStorage>,
    error: RwSignal<String>,
    dialog: NodeRef<leptos::html::Dialog>,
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

    fn close(self) {
        if let Some(dialog) = self.dialog.get_untracked() {
            dialog.close();
        }
        self.error.set(String::new());
        self.screen.set(None);
    }

    fn open(self, screen: Screen) {
        if !matches!(screen, Screen::Read(_)) && self.session.busy.get_untracked() {
            return;
        }
        self.error.set(String::new());
        self.screen.set(Some(screen));
        if let Some(dialog) = self.dialog.get_untracked() {
            if dialog.open() {
                if let Ok(Some(close)) = dialog.query_selector("#worksheet-dialog-close")
                    && let Some(close) = close.dyn_ref::<web_sys::HtmlElement>()
                {
                    let _ = close.focus();
                }
            } else {
                let _ = dialog.show_modal();
            }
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

    fn read(self, spell: EntryId, subtitle: String, control: String, level: Option<u8>) {
        self.open(Screen::Read(Read {
            spell,
            subtitle,
            origin: Origin { control, level },
        }));
    }

    fn open_entry(self, spell: EntryId, origin: Origin) {
        VISITS.with_borrow_mut(|visits| {
            visits.insert(
                self.visit,
                Visit {
                    mode: self.mode.get_untracked(),
                    origin: Some(origin),
                },
            );
        });
        route::remember_scroll();
        self.close();
        route::push_flagged(&Route::entry(spell), FROM_WORKSHEET);
    }

    fn pick(self, purpose: Purpose) {
        let Some(sheet) = self.sheet.get_untracked() else {
            return;
        };
        self.open(Screen::Pick(Pick::new(purpose, &sheet)));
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
        sheet: Memo::new(move |_| session.current()),
        library: StoredValue::new_local(library.clone()),
        lists: RwSignal::new_local(None),
        aliases_ready: RwSignal::new(library.aliases_loaded()),
        summaries: RwSignal::new_local(BTreeMap::new()),
        screen: RwSignal::new_local(None),
        error: RwSignal::new(String::new()),
        dialog: NodeRef::new(),
    };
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
        effect(move || {
            if !session.busy.get()
                && session.ready()
                && let Some(origin) = pending.get_value()
            {
                pending.set_value(None);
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
    let busy = session.busy.read_only();
    let roster = move || {
        page.sheet.with(|s| {
            s.as_ref()
                .map(Worksheet::roster_summary)
                .unwrap_or_default()
        })
    };
    view! {
        <div class="worksheet">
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
                    <button class="text-btn" aria-label="Undo last change" disabled=busy on:click=move |_| session.undo()>"Undo"</button>
                </Show>
            </div>
            <Show when=move || session.error().is_some()>
                <div class="notice error">
                    <p role="alert">{move || session.error()}</p>
                    <Show when=move || session.can_retry()>
                        <button class="btn" disabled=busy on:click=move |_| session.retry()>"Retry"</button>
                    </Show>
                </div>
            </Show>
            {move || {
                if let Some((message, raw)) = session.corrupt() {
                    view! {
                        <section class="recovery-main">
                            <h2>"Your saved worksheet can't be read"</h2>
                            <p class="error" role="alert">
                                "Cast Iron couldn't read your saved spellcasting worksheet. It may be damaged or from a newer version."
                            </p>
                            <p>"Copy the saved data below if you want to keep a copy, then reset the worksheet to start fresh."</p>
                            <div class="actions">
                                <button class="btn" disabled=busy
                                    on:click=move |_| page.open(Screen::Confirm(Confirm::reset(false)))>"Reset worksheet"</button>
                            </div>
                            {crate::views::util::recovery_details(format!("{message}\n{raw}"))}
                        </section>
                    }.into_any()
                } else if !session.ready() {
                    if session.busy.get() {
                        view! { <p role="status">"Loading worksheet…"</p> }.into_any()
                    } else {
                        ().into_any()
                    }
                } else if !configured() {
                    view! {
                        <section class="worksheet-empty">
                            <h2>"Track your daily slots"</h2>
                            <p>"Fill slots from your class table or enter them manually. Add multiple classes as you multiclass."</p>
                            <p class="muted">"Saved offline on this device."</p>
                            <div class="actions worksheet-empty-actions">
                                <button class="btn btn-primary" disabled=move || !session.can_configure(true)
                                    on:click=move |_| page.open(Screen::Setup)>"Set up worksheet"</button>
                                <button class="btn" hidden=move || session.has_backup()
                                    disabled=move || !session.can_configure(true)
                                    on:click=move |_| page.open(Screen::Transfer)>"Import worksheet"</button>
                            </div>
                        </section>
                    }.into_any()
                } else {
                    view! { <WorksheetBody page /> }.into_any()
                }
            }}
            {move || (session.ready() && (configured() || session.has_backup())).then(|| view! {
                <footer class="worksheet-tools">
                    <button class="btn btn-quiet" disabled=busy on:click=move |_| page.open(Screen::Transfer)>"Transfer worksheet"</button>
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
        !page.session.busy.get()
            && page
                .sheet
                .with(|s| s.as_ref().is_some_and(|s| s.classes.len() < MAX_CLASSES))
    };
    let busy = page.session.busy.read_only();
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
            <button class="btn btn-quiet worksheet-restore-btn" disabled=move || spent() == 0 || busy.get()
                on:click=move |_| page.open(Screen::Confirm(Confirm::restore(spent())))>"Restore all"</button>
        </div>
        <Show when=move || page.mode.get() == Mode::Prepare>
            <div class="worksheet-tools worksheet-prep-bar">
                <button class="btn" disabled=busy
                    on:click=move |_| page.open(Screen::Classes)>"Casting setup"</button>
                <button class="btn" disabled=move || !can_add_class()
                    on:click=move |_| page.open(Screen::AddClass)>"Add class"</button>
            </div>
        </Show>
        <Show when=move || page.mode.get() != Mode::Book || !book()>
            <For
                each=move || page.sheet.with(|sheet| {
                    let mut levels: Vec<_> = sheet.iter().flat_map(|sheet| sheet.levels.iter().map(|level| level.number)).collect();
                    cast_iron_sort::sort_by(&mut levels, |&a, &b| (a == 0, a).cmp(&(b == 0, b)));
                    levels
                })
                key=|number| *number
                children=move |number| view! { <LevelView page number /> }
            />
            <Show when=move || page.mode.get() == Mode::Prepare>
                <div class="worksheet-tools">
                    <button class="btn" disabled=move || page.session.busy.get()
                        || page.sheet.with(|s| s.as_ref().is_some_and(|s| s.levels.len() == 10 && !s.is_multiclass()))
                        on:click=move |_| page.open(Screen::AddLevel)>"Add a level"</button>
                </div>
            </Show>
            <Conversions page />
        </Show>
        <Show when=move || page.mode.get() == Mode::Book && book()>
            <Book page />
        </Show>
    }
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
                        .map(|c| (c.id, c.name.clone(), c.style))
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default()
        })
    };
    let busy = page.session.busy.read_only();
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
            <For
                each=move || level.with(|l| l.iter().flat_map(|l| l.pools.iter().map(|p| p.class_id)).collect::<Vec<_>>())
                key=|cid| *cid
                children=move |class_id| {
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
                                    disabled=move || busy.get() || pool().is_none_or(|p| p.used >= p.capacity)
                                    on:click=move |_| pool_change(page, class_id, number, true)>"Expend one"</button>
                                <button id=pool_restore_id(class_id, number) class="btn"
                                    disabled=move || busy.get() || pool().is_none_or(|p| p.used == 0)
                                    on:click=move |_| pool_change(page, class_id, number, false)>"Restore one"</button>
                                <Show when=move || page.mode.get() == Mode::Prepare>
                                    <button class="btn" disabled=busy
                                        on:click=move |_| page.open(Screen::Capacity(class_id, number))>"Edit pool size"</button>
                                </Show>
                            </div>
                        </div>
                    }
                }
            />
            <ul class="worksheet-rows">
                <For
                    each=move || level.with(|level| {
                        level.iter().flat_map(|l| l.rows.iter().map(|row| row.key)).collect::<Vec<_>>()
                    })
                    key=|key| *key
                    children=move |key| view! { <Slot page number row_key=key level /> }
                />
            </ul>
            <Show when=move || page.mode.get() == Mode::Prepare>
                <div class="worksheet-tools">
                    <Show when=move || number == 0>
                        <button class="btn" disabled=move || busy.get()
                            || level.with(|l| l.as_ref().is_none_or(|l| l.rows.len() >= usize::from(MAX_COUNT)))
                            on:click=move |_| {
                                let cid = page.sheet.with_untracked(|s| s.as_ref().map_or(0, |s| s.primary_class().id));
                                page.pick(Purpose::Row { class_id: cid, number: 0, row: None });
                            }>"Add cantrip"</button>
                    </Show>
                    <Show when=has_individual>
                        <button class="btn" disabled=move || busy.get()
                            || level.with(|l| l.as_ref().is_none_or(|l| l.rows.len() >= usize::from(MAX_COUNT)))
                            on:click=move |_| {
                                if page.is_multiclass() {
                                    page.open(Screen::AddSlot(number));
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
                    <For
                        each=shared_classes
                        key=|(id, _, _)| *id
                        children=move |(cid, cname, style)| {
                            let base_label = if style == Style::Hybrid { "Prepare a spell" } else { "Add known spell" };
                            let label = if page.is_multiclass() {
                                format!("{base_label} ({cname})")
                            } else {
                                base_label.into()
                            };
                            view! {
                                <button class="btn" disabled=move || busy.get()
                                    || level.with(|l| l.as_ref().is_none_or(|l| l.rows.len() >= usize::from(MAX_COUNT)))
                                    on:click=move |_| page.pick(Purpose::Row { class_id: cid, number, row: None })>{label}</button>
                            }
                        }
                    />
                    <button class="btn btn-quiet"
                        disabled=move || !can_remove_level(page, number)
                        on:click=move |_| page.open(Screen::Confirm(Confirm::change(
                            "Remove this level?",
                            format!("Remove {} and its slots from the worksheet.", level_name(number)),
                            "Remove level",
                            Change::RemoveLevel(number),
                            "Level removed.",
                            Some("worksheet-heading".into()),
                        )))>"Remove level"</button>
                </div>
            </Show>
        </section>
    }
}

fn can_remove_level(page: Page, number: u8) -> bool {
    !page.session.busy.get()
        && page.sheet.with(|s| {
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
    let slot_kind = move || row.with(|r| r.as_ref().map_or(SlotKind::Standard, |r| r.notes.kind));
    let busy = page.session.busy.read_only();
    view! {
        <li class="worksheet-row" class:worksheet-spent=spent data-slot=row_key>
            <div class="worksheet-spell">
                <Show when=has_spell fallback=move || view! { <strong class="worksheet-open-label">"Open slot"</strong> }>
                    <reader::Summary page spell=summary>
                        <button class="worksheet-name" id=read_id(row_key)
                            aria-label=move || format!("{} · {}, {} {}", title(), level_name(number),
                                if individual() { "slot" } else { "spell" }, position())
                            on:click=move |_| {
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
                                    page.read(spell, subtitle, read_id(row_key), Some(number));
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
                        let is_specialty = matches!(kind, SlotKind::Domain | SlotKind::School);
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
                        disabled=move || busy.get() || (action() == "Expend" && !individual()
                            && level.with(|l| l.as_ref().and_then(|l| l.pool(class_id())).is_none_or(|p| p.used >= p.capacity)))
                        aria-label=move || format!("{} {} · {}, {} {}", action(), title(), level_name(number),
                            if individual() { "slot" } else { "spell" }, position())
                        on:click=move |_| match action() {
                            "Prepare" | "Swap" => page.pick(Purpose::Row {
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
                    <button class="btn btn-quiet" disabled=busy
                        aria-label=move || format!("Edit {} · {}, {} {}", title(), level_name(number),
                            if individual() { "slot" } else { "spell" }, position())
                        on:click=move |_| page.open(Screen::Notes(number, row_key))>"Edit"</button>
                </Show>
            </div>
            <Show when=move || page.session.row_undo(row_key)>
                <div class="worksheet-row-undo">
                    // The persistent status region above announces the same message.
                    <span aria-hidden="true">{move || page.session.status.get()}</span>
                    <button class="text-btn" aria-label="Undo last change" disabled=busy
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
    let busy = page.session.busy.read_only();
    view! {
        <Show when=move || page.mode.get() == Mode::Prepare || references.with(|r| !r.is_empty())>
            <section class="worksheet-level" aria-labelledby="worksheet-conversions">
                <h2 id="worksheet-conversions">"Conversions"</h2>
                <Show when=move || page.mode.get() == Mode::Prepare>
                    <div class="worksheet-tools">
                        <button class="btn" disabled=busy
                            on:click=move |_| page.pick(Purpose::Conversion(None))>"Add a conversion"</button>
                        <button class="btn" disabled=busy
                            on:click=move |_| page.open(Screen::StartingLists)>"Add a starting list"</button>
                    </div>
                    <p class="worksheet-muted">"Record each source and its conditions, then use the slot’s Expend action during play."</p>
                </Show>
                <ul class="worksheet-rows">
                    <For each=move || references.with(|items| {
                        let mut items: Vec<_> = items.iter().map(|item| (item.minimum, item.key)).collect();
                        cast_iron_sort::sort_by(&mut items, Ord::cmp);
                        items
                    })
                    key=|(_, key)| *key
                    children=move |(_, key)| {
                        let reference = move || references.with(|items| items.iter().find(|item| item.key == key).cloned());
                        view! {
                            <li class="worksheet-row">
                                <div>
                                    <button class="worksheet-name" id=read_id(key) on:click=move |_| {
                                        if let Some(item) = reference() {
                                            let context = format!("Conversion · {} · {}", item.source, conversion_note(&item));
                                            page.read(item.spell, context, read_id(key), None);
                                        }
                                    }>{move || reference().map(|item| page.title(&item.spell))}</button>
                                    <div class="worksheet-muted worksheet-note">{move || reference().map(|item|
                                        format!("{} · {}", item.source, conversion_note(&item)))}</div>
                                </div>
                                <Show when=move || page.mode.get() == Mode::Prepare>
                                    <button class="btn btn-quiet" disabled=busy on:click=move |_| {
                                        if let Some(item) = reference() {
                                            page.open(Screen::Conversion(item));
                                        }
                                    }>"Edit conversion"</button>
                                </Show>
                            </li>
                        }
                    }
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
    let busy = page.session.busy.read_only();
    view! {
        <section class="worksheet-level" aria-labelledby="worksheet-book">
            <h2 id="worksheet-book">"Spellbook"</h2>
            <button class="btn" disabled=busy
                on:click=move |_| page.pick(Purpose::Book)>"Record a spell"</button>
            <ul class="worksheet-rows">
                <For each=move || page.sheet.with(|s| s.as_ref().map(|s| s.book.clone()).unwrap_or_default())
                    key=|id| id.clone()
                    children=move |spell| {
                        let id = format!("worksheet-book-{spell}");
                        let open = spell.clone();
                        let read_control = id.clone();
                        let title_spell = spell.clone();
                        view! {
                            <li class="worksheet-row">
                                <button class="worksheet-name" id=id
                                    on:click=move |_| page.read(open.clone(), "Spellbook".into(), read_control.clone(), None)>
                                    {move || page.title(&title_spell)}
                                </button>
                                <button class="btn btn-quiet" disabled=busy
                                    on:click=move |_| page.open(Screen::Confirm(Confirm::change(
                                        "Remove from spellbook?", format!("Remove {} from the book. Preparations will be kept.", page.title(&spell)),
                                        "Remove", Change::Forget(spell.clone()), "Spell removed from the book.", None,
                                    )))>"Remove"</button>
                            </li>
                        }
                    }
                />
            </ul>
        </section>
    }
}
