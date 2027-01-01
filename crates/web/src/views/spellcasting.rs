//! Spellcasting: the slots that are left on top, one row for each prepared slot or known spell, and
//! what changes between the days of play below them. The worksheet is saved.

use crate::ui_language::UiLanguage;
use crate::views::tool::{ui, words};
use std::collections::BTreeMap;
use std::rc::Rc;

use cast_iron_schema::{EntryId, EntryKind, RuleEntry, SpellLists, TypedFields};
use leptos::{prelude::*, task::spawn_local};

use crate::library::{Library, use_library};
use crate::route::{self, Route};
use crate::spellcasting::{Ability, CasterClass, Change, MAX_CLASSES, SlotKind, Style, Worksheet};
use crate::views::fresh::IntoFresh;
use crate::views::icons;
use crate::views::tool::*;
use crate::views::util::effect;

mod forms;
mod keep;
mod levels;
mod lists;
mod numbers;
mod picker;
mod prepare;
mod session;
mod setup;
mod spell;
mod swaps;

pub use session::Session;
use spell::Target;

/// Marks the history entry of a spell page that this page opened.
const FROM_WORKSHEET: &str = "fromSpellcasting";
/// Marks the history entry of a tool that the Tools page opened, and the other way.
const TABLE_LINK: &str = "spellcastingTableLink";

/// The id of the page's H1, which can take the focus.
const TITLE: &str = "spellcasting-title";

/// From this size a spell stands beside the levels, and what it takes stands below its row.
const WIDE: &str = "(min-width: 48rem) and (min-height: 40rem)";

/// Whether a click on a link opens it in this tab.
pub fn plain_click(event: &web_sys::MouseEvent) -> bool {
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
            }>{icons::arrow_left("worksheet-link-icon")}<span>{words(ui("Back to Spellcasting", "Zurück zum Zauberbogen"))}</span></a>
        </Show>
    }
}

/// `1st`
fn ordinal(level: u8) -> String {
    match level {
        1 => "1st".into(),
        2 => "2nd".into(),
        3 => "3rd".into(),
        _ => format!("{level}th"),
    }
}

fn ordinal_in(level: u8, language: UiLanguage) -> String {
    match language {
        UiLanguage::English => ordinal(level),
        UiLanguage::German => format!("{level}."),
    }
}

/// `1st level`, or `Cantrips`
fn level_name(level: u8) -> String {
    match level {
        0 => "Cantrips".into(),
        _ => format!("{} level", ordinal(level)),
    }
}

fn level_name_in(level: u8, language: UiLanguage) -> String {
    match (language, level) {
        (UiLanguage::English, _) => level_name(level),
        (UiLanguage::German, 0) => "Zaubertricks".into(),
        (UiLanguage::German, level) => format!("{level}. Grad"),
    }
}

/// `1 slot`, `3 slots`
fn slots(count: usize) -> String {
    crate::fmt::pluralize(count, "slot", "slots")
}

#[derive(Clone, Copy)]
struct Page {
    session: Session,
    sheets: Sheets,
    wide: ReadSignal<bool>,
    library: StoredValue<Library, LocalStorage>,
    lists: RwSignal<Option<Rc<SpellLists>>, LocalStorage>,
    /// Whether the spell lists are read, or there are none.
    has_read: RwSignal<bool>,
    tables: RwSignal<Vec<(String, setup::Table)>>,
    /// The range and the saving throw of the spells on the page, for their rows.
    facts: RwSignal<BTreeMap<EntryId, String>>,
    /// The spell below which the reader chooses what to give up.
    giving: RwSignal<Option<Target>>,
    /// The slot that the open list of spells fills, and whether there is one.
    slot: RwSignal<Target>,
    picking: RwSignal<bool>,
    forms: forms::Forms,
}

impl Page {
    /// One value of the worksheet.
    fn of<V: PartialEq + Default + Send + Sync + 'static>(
        self,
        get: impl Fn(&Worksheet) -> V + Send + Sync + 'static,
    ) -> Signal<V> {
        memo(move || self.session.with(&get).unwrap_or_default()).into()
    }

    /// One value of a class.
    fn of_class<V: PartialEq + Default + Send + Sync + 'static>(
        self,
        class_id: u32,
        get: impl Fn(&CasterClass) -> V + Send + Sync + 'static,
    ) -> Signal<V> {
        self.of(move |sheet| sheet.class(class_id).map(&get).unwrap_or_default())
    }

    /// The name of a class where the worksheet has several, else nothing.
    fn class_label(self, class_id: u32) -> Signal<String> {
        self.of(move |sheet| {
            let class = sheet.class(class_id).filter(|_| sheet.is_multiclass());
            class.map(|class| class.name.clone()).unwrap_or_default()
        })
    }

    fn canonical(self, id: &EntryId) -> EntryId {
        self.has_read.track();
        self.library
            .with_value(|library| library.canonical_target(id))
    }

    fn spell_effect(self, id: &EntryId) -> String {
        let spell = self.canonical(id);
        self.lists
            .with(|lists| crate::spell_row::effect(lists.as_deref()?, spell.as_str()))
            .unwrap_or_default()
    }

    fn title(self, id: &EntryId) -> String {
        let canonical = self.canonical(id);
        self.library
            .with_value(|library| {
                let stub = library.stub(&canonical);
                stub.filter(|stub| stub.kind == EntryKind::Spell)
                    .map(|stub| stub.title.clone())
            })
            .unwrap_or_else(|| format!("Unavailable spell ({id})"))
    }

    /// Reads the range and the saving throw of the spells that have a row.
    fn load_facts(self) {
        let spells = memo(move || {
            let ids = self.session.with(Worksheet::spells_in_play);
            let ids = ids.unwrap_or_default();
            cast_iron_sort::set_of(ids.iter().map(|id| self.canonical(id)))
        });
        effect(move || {
            let Some(library) = self.library.try_get_value() else {
                return;
            };
            let ids: Vec<EntryId> = spells.with(|ids| {
                self.facts.with_untracked(|facts| {
                    (ids.iter())
                        .filter(|id| !facts.contains_key(*id) && library.stub(id).is_some())
                        .cloned()
                        .collect()
                })
            });
            if ids.is_empty() {
                return;
            }
            spawn_local(async move {
                if let Ok(rows) = library.read_entries(&ids, facts).await {
                    self.facts.try_update(|facts| facts.extend(rows));
                    return;
                }
                // One entry that cannot be read does not take the facts of the others away.
                for id in ids {
                    if let Ok(entry) = library.entry(&id).await {
                        let read = facts(&entry);
                        self.facts.try_update(|facts| facts.insert(id, read));
                    }
                }
            });
        });
    }
}

/// `Medium · Will save`
fn facts(entry: &RuleEntry) -> String {
    let TypedFields::Spell(fields) = &entry.fields else {
        return String::new();
    };
    let range = crate::spell_row::range(fields.range.as_deref().unwrap_or_default());
    let save = fields.saving_throw.as_deref().unwrap_or_default();
    let save = crate::spell_row::saving_throw(save);
    dots([range, save].into_iter().filter(|text| text != "No save"))
}

/// Joins what there is.
fn dots(parts: impl IntoIterator<Item = String>) -> String {
    let parts = parts.into_iter().filter(|part| !part.is_empty());
    parts.collect::<Vec<_>>().join(" · ")
}

#[component]
pub fn Spellcasting() -> impl IntoView {
    crate::views::tool::title("Spellcasting", "Zauberbogen");
    let session = expect_context::<Session>();
    let library = use_library();
    let page = Page {
        session,
        sheets: Sheets::new(TITLE, on(|()| {})),
        wide: crate::views::util::matches_media(WIDE),
        library: StoredValue::new_local(library.clone()),
        lists: RwSignal::new_local(None),
        has_read: RwSignal::new(false),
        tables: RwSignal::new(Vec::new()),
        facts: session.facts,
        giving: RwSignal::new(None),
        slot: RwSignal::new(Target::default()),
        picking: RwSignal::new(false),
        forms: forms::Forms::new(),
    };
    session.refused.set(None);
    session.spoken.set(None);
    spawn_local(async move {
        let _ = library.ensure_aliases().await;
        let lists = library.spell_lists().await;
        page.lists.try_set(lists.ok().flatten());
        page.has_read.try_set(true);
    });
    // The reader followed a link in a sheet and comes back.
    let came_back = page.sheets.come_back();
    if let Some(target) = session.spell.get_untracked()
        && !page.wide.get_untracked()
    {
        session.spell.set(None);
        if came_back {
            page.open_spell(target, None);
        }
    }
    let keeper = session.keeper;
    session.refresh_on_mount();
    // Another tab may have changed the worksheet while this one was out of view.
    crate::views::util::on_return(move || session.refresh_on_mount());
    page.load_facts();
    setup::read_tables(page);

    let stage = memo(move || {
        let ready = keeper.is_ready();
        ready.then(|| session.with(|_| ()).is_some())
    });
    let tool = live(move || match stage.get() {
        None => ().into_any(),
        Some(false) => setup::first_visit(page),
        Some(true) => main_parts(page),
    });
    let ask_delete = move |opener| {
        page.sheets.ask(
            ui(
                "Delete saved worksheet",
                "Gespeicherten Zauberbogen löschen",
            ),
            ui(
                "Delete the worksheet on this device? You cannot undo this.",
                "Den Zauberbogen auf diesem Gerät endgültig löschen?",
            ),
            ui("Delete", "Löschen"),
            move || session.delete(),
            opener,
        );
    };
    let notices = page.notices();
    let spent = page.of(Worksheet::spent);
    let restore_all = move |_| {
        page.sheets.focus_title();
        page.giving.set(None);
        let message = format!("{} restored", slots(spent.get_untracked()));
        session.act(message, Change::RestoreAll, None);
    };
    let head = view! {
        <div class="tool-head">
            {crate::views::tool::breadcrumb()}
            <h1 id=TITLE tabindex="-1">{words(ui("Spellcasting", "Zauberbogen"))}</h1>
            // The button keeps its room while nothing is spent, so that the first cast moves nothing.
            <div class="cast-restore" hidden=move || stage.get() != Some(true)
                data-idle=move || (spent.get() == 0).then_some("")>
                {button("text-btn", ui("Restore all", "Alles wiederherstellen"), on(restore_all))}
            </div>
        </div>
    };
    let parts = vec![
        head.into_fresh(),
        keeper.problems(TITLE, on(ask_delete)),
        announcer(
            "spellcasting-announcement",
            derive(move || stage.get().is_some()),
            memo(move || session.spoken.get()),
        ),
        tool,
        toasts(notices.clone()),
    ];
    view! {
        <div class="wide tool-page cast-page">
            <div class="cast-view">{parts}</div>
            {page.sheets.dialog_with(notices, move || page.resume_any())}
        </div>
    }
    .into_fresh()
}

impl Page {
    fn notices(self) -> Vec<Signal<Option<Notice>>> {
        let session = self.session;
        let refused = derive(move || {
            let close = move |_| {
                self.sheets.focus_title();
                session.refused.set(None);
            };
            Some(Notice {
                text: session.refused.get()?.into(),
                actions: vec![("Close", on(close))],
            })
        });
        let undo = derive(move || {
            let undo = move |_| {
                self.sheets.focus_title();
                if let Some(slot) = session.undo() {
                    self.pick_slot(slot);
                }
            };
            Some(Notice {
                text: session.undo_message()?,
                actions: vec![("Undo", on(undo))],
            })
        });
        vec![
            refused,
            undo,
            self.kept_notice::<setup::ClassForm>(),
            self.kept_notice::<prepare::SlotForm>(),
            self.kept_notice::<swaps::SwapForm>(),
            self.kept_notice::<keep::ImportForm>(),
        ]
    }
}

/// What is left, the levels, and the setup.
fn main_parts(page: Page) -> AnyView {
    view! {
        <div class="cast-bar" aria-hidden="true">{numbers::numbers(page, true)}</div>
        <div class="cast-aside">
            {numbers::numbers(page, false)}
            {spell::panel(page)}
        </div>
        <div class="cast-main">
            {levels::levels(page)}
            {setup::setup(page)}
        </div>
    }
    .into_fresh()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_row_leaves_out_what_there_is_not() {
        let parts = ["Domain", "", "Close"].map(String::from);
        assert_eq!(dots(parts), "Domain · Close");
        assert_eq!(level_name(2), "2nd level");
        assert_eq!(level_name(0), "Cantrips");
        assert_eq!((slots(1), slots(4)), ("1 slot".into(), "4 slots".into()));
    }
}
