//! One casting lives in the shared sheet stack. Keeping the lower sheets
//! mounted preserves the list, its filters, focus and scroll through Back.
mod creature;

use super::categories::{CREATURE_SIZE_MENU, CREATURE_TYPE_MENU};
use super::filter_menu::{MenuSpec, MenuState, one_open};
use super::forms::ABILITY;
use super::fresh::IntoFresh;
use super::list_controls::{MenuFields, choice_menu};
use super::live_list::{Facets, with_choices};
use super::name_filter::{FILTER_BY_NAME, name_input};
use super::tool::{self, Close, Sheet, Sheets, derive, on};
use super::util::{Shared, local_resource};
use crate::library::{Library, LibraryError, use_library};
use crate::list_filter::{FacetValue, RowFacets};
use crate::route::{self, Route};
use crate::summon::{self, Choice, Plan, Row, Spell, Stats};
use cast_iron_schema::{EntryId, RuleEntry};
use leptos::prelude::*;

const FILTERS: [MenuSpec; 3] = [
    CREATURE_TYPE_MENU,
    CREATURE_SIZE_MENU,
    MenuSpec {
        list_label: "Creature ability",
        ..ABILITY
    },
];

#[derive(Clone, Copy)]
struct Casting {
    spell: Spell,
    origin: StoredValue<Origin>,
    refresh: RwSignal<()>,
    library: StoredValue<Library, LocalStorage>,
    sheets: Sheets,
    plan: RwSignal<Plan>,
    undo: RwSignal<Option<Plan>>,
    name: RwSignal<String>,
    level: RwSignal<String>,
    choices: RwSignal<Facets>,
    slot: RwSignal<usize>,
    slots: StoredValue<Vec<usize>>,
    applied: RwSignal<bool>,
    current: StoredValue<Option<Shared<Selected>>>,
    return_to: RwSignal<Option<ReturnTo>>,
}

#[derive(Clone, Copy)]
enum ReturnTo {
    Row(usize, i32),
    Restrictions,
}

// A link can replace the whole spell page. Only keep the data needed to
// rebuild it, never a DOM node or a signal owned by the departing page.
#[derive(Clone)]
struct Selected {
    key: usize,
    row: Row,
    stats: Stats,
    id: EntryId,
    top: i32,
}

#[derive(Default)]
struct Return {
    plan: Plan,
    undo: Option<Plan>,
    name: String,
    level: String,
    choices: Facets,
    slot: usize,
    slots: Vec<usize>,
    applied: bool,
    current: Option<Shared<Selected>>,
}

// Following the spell under its own sheet changes no hash. Give the
// uncovered spell a history step, keeping its scroll id and no casting data.
const READING: &str = "summonReading";
const TEMPLATE_BUTTON: &str = "summon-template";

#[derive(Clone, Copy, PartialEq)]
struct Visit {
    entry: Option<u32>,
    reading: u32,
}

fn visit() -> Visit {
    Visit {
        entry: route::browser_entry(),
        reading: route::layer_level(READING),
    }
}

// A replacement library starts at revision zero too. Its signal has a
// different identity, even if the reader has exactly the same books on.
#[derive(Clone, Copy, PartialEq)]
struct Origin {
    visit: Visit,
    spell: Spell,
    reader: RwSignal<u64>,
    revision: u64,
}

thread_local! {
    static RETURN: std::cell::RefCell<Option<(Origin, Return)>> = const { std::cell::RefCell::new(None) };
}

impl Casting {
    fn save(self) {
        let saved = Return {
            plan: self.plan.get_untracked(),
            undo: self.undo.get_untracked(),
            name: self.name.get_untracked(),
            level: self.level.get_untracked(),
            choices: self.choices.get_untracked(),
            slot: self.slot.get_untracked(),
            slots: self.slots.get_value(),
            applied: self.applied.get_untracked(),
            current: self.current.get_value(),
        };
        RETURN.set(Some((self.origin.get_value(), saved)));
    }

    fn leave(self, event: web_sys::MouseEvent, same_spell: bool) {
        if !super::spellcasting::plain_click(&event) {
            return;
        }
        // A link from the list replaces the Forward path through the
        // previous creature. Its row is no longer the place to return to.
        if self.sheets.depth() == 1 {
            self.current.set_value(None);
        }
        self.save();
        if same_spell
            && route::push_layer_entry(
                READING,
                self.origin.get_value().visit.reading.saturating_add(1),
                &[],
            )
        {
            event.prevent_default();
            self.refresh.set(());
            crate::focus_guard::FocusTicket::take().focus_if_lost("main");
        }
    }

    fn change(self, edit: impl FnOnce(&mut Plan)) {
        let old = self.plan.get_untracked();
        let mut next = old.clone();
        edit(&mut next);
        if old != next {
            self.undo.set(Some(old));
            self.plan.set(next);
        }
    }
    fn actions(self) -> AnyView {
        let clear = tool::button(
            "text-btn",
            "Clear",
            on(move |_| self.change(|p| *p = Plan::default())),
        );
        let undo = tool::button(
            "text-btn",
            "Undo",
            on(move |_| {
                if let Some(prior) = self.undo.get_untracked() {
                    self.plan.set(prior);
                    self.undo.set(None);
                }
            }),
        );
        view! { <div class="summon-actions">
            {tool::when(derive(move || self.plan.with(|p| *p!=Plan::default())),vec![clear])}
            {tool::when(derive(move || self.undo.get().is_some()),vec![undo])}
        </div> }
        .into_fresh()
    }
    fn active(self, path: &str) -> bool {
        EntryId::parse(path).is_ok_and(|id| self.library.with_value(|lib| lib.is_entry_active(&id)))
    }
    fn link(self, path: &str) -> AnyView {
        let Ok(id) = EntryId::parse(path) else {
            return ().into_any();
        };
        let Some(title) = self
            .library
            .with_value(|lib| lib.stub(&id).map(|s| s.title.clone()))
        else {
            return "Rule unavailable".into_any();
        };
        if !self.active(path) {
            return format!("{title} (book off)").into_any();
        }
        let same = Spell::read(&id) == Some(self.spell);
        view! { <a href=Route::entry(id).href() on:click=move |event| self.leave(event, same)>{title}</a> }.into_fresh()
    }
}

pub(crate) fn opener(entry: &RuleEntry) -> Option<AnyView> {
    let spell = Spell::read(&entry.id)?;
    let library = use_library();
    if !library.is_entry_active(&entry.id) {
        return None;
    }
    let title = entry.title.clone();
    let library = StoredValue::new_local(library);
    let refresh = RwSignal::new(());
    Some(tool::live(move || {
        refresh.track();
        casting(spell, title.clone(), library, refresh)
    }))
}

fn casting(
    spell: Spell,
    title: String,
    library: StoredValue<Library, LocalStorage>,
    refresh: RwSignal<()>,
) -> AnyView {
    let sheets = Sheets::keeping("summon-open", on(|_| {}), &[READING]);
    let reader = library.with_value(Library::selection_revision);
    let here = move || Origin {
        visit: visit(),
        spell,
        reader,
        revision: reader.get_untracked(),
    };
    let origin = StoredValue::new(here());
    let take = move || {
        let origin = origin.get_value();
        RETURN
            .with_borrow_mut(|slot| slot.take_if(|(from, _)| *from == origin))
            .map(|(_, saved)| saved)
    };
    let saved = sheets.come_back().then(take).flatten();
    let resume = saved.is_some();
    let saved = saved.unwrap_or_default();
    let depth = route::layer_level(route::DIALOG_FIELD);
    // A history jump can skip the creature on the way back to its list.
    // Retain the skipped row for a trip Forward and back to the creature,
    // but only open the levels requested by the destination.
    let return_to = (resume && depth == 1).then(|| match &saved.current {
        Some(s) => ReturnTo::Row(s.key, s.top),
        None => ReturnTo::Restrictions,
    });
    let cast = Casting {
        spell,
        origin,
        refresh,
        library,
        sheets,
        plan: RwSignal::new(saved.plan),
        undo: RwSignal::new(saved.undo),
        name: RwSignal::new(saved.name),
        level: RwSignal::new(saved.level),
        choices: RwSignal::new(saved.choices),
        slot: RwSignal::new(saved.slot),
        slots: StoredValue::new(saved.slots),
        applied: RwSignal::new(saved.applied),
        current: StoredValue::new(saved.current),
        return_to: RwSignal::new(return_to),
    };
    // Forward leaves without a click. Save the latest edits before the
    // dialog processes popstate, using the visit we are leaving.
    let returning = StoredValue::new(resume);
    let history = window_event_listener(leptos::ev::popstate, move |_| {
        let page = origin.get_value().visit;
        let next = visit();
        if next != page {
            if returning.get_value() && sheets.depth() > 0 {
                cast.save();
            }
            if next.entry == page.entry {
                refresh.set(());
            }
        }
    });
    on_cleanup(move || history.remove());
    let chooser = Sheet::new(move || {
        let lib = library.get_value();
        let revision = lib.selection_revision();
        let opened = revision.get_untracked();
        super::util::effect(move || {
            if revision.get() != opened {
                sheets.close_all(Close::Done);
            }
        });
        let loaded = local_resource(load(lib, spell));
        let menus = FILTERS.map(|_| MenuState::new());
        one_open(&menus);
        let list = tool::live(move || {
            loaded.with(|result| match result {
                None => view! {<p role="status">"Reading summon lists…"</p>}.into_any(),
                Some(Err(error)) => super::util::unreadable(error.to_string()),
                Some(Ok(None)) => view! {
                    <p role="alert">"Check the printed spell. Its list format is unavailable in this library."</p>
                }.into_any(),
                Some(Ok(Some(items))) => list(cast, items.clone(), menus),
            })
        });
        let frame = sheets.frame(
            title.clone().into_any(),
            ().into_any(),
            vec![list],
            sheets.done(),
        );
        let escape = move |event: web_sys::KeyboardEvent| {
            if event.key() != "Escape" {
                return;
            }
            // The panel handles Escape itself unless Tab took focus outside it.
            if !event.default_prevented() {
                let Some(index) = menus.iter().position(|menu| menu.open.get_untracked()) else {
                    return;
                };
                event.prevent_default();
                menus[index].dismiss(&FILTERS[index]);
            }
            // Either path can return focus to a button above the visible rows.
            if let Some(button) = document().active_element() {
                super::util::scroll_nearest(&button);
            }
        };
        view! { <div class="tool-sheet-form" on:keydown=escape>{frame}</div> }.into_fresh()
    })
    .asks()
    .closed(move |_| {
        if visit() == origin.get_value().visit {
            drop(take());
        }
        returning.set_value(false);
        cast.plan.set(Plan::default());
        cast.undo.set(None);
        cast.name.set(String::new());
        cast.level.set(String::new());
        cast.choices.set(vec![]);
        cast.slot.set(0);
        cast.applied.set(false);
        cast.current.set_value(None);
        cast.return_to.set(None);
        cast.slots.set_value(vec![]);
    });
    if resume {
        if depth > 1 && cast.current.with_value(Option::is_some) {
            sheets.push(chooser.clone(), None);
            cast.open_creature(None, depth == 3);
        } else {
            sheets.open(chooser.clone(), None);
        }
    }
    let start = move |event| {
        // Removing a heading anchor can start another visit without
        // rebuilding this spell. Bind the casting to the visit that opens it.
        origin.set_value(here());
        sheets.open(chooser.clone(), tool::pressed(&event));
    };
    view! {
        <p class="opt-link entry-use">
            <button type="button" class="page-link text-btn" id="summon-open" aria-haspopup="dialog" on:click=start>
                <span>"Choose a creature"</span>{super::icons::chevron_right_large()}
            </button>
        </p>
        // Back from the level I spell can belong to another spell’s picker.
        {sheets.dialog(move || cast.forward())}
    }.into_fresh()
}

#[derive(Clone)]
struct Item {
    row: Row,
    id: Option<EntryId>,
    stats: Option<Stats>,
    problem: &'static str,
}

async fn load(lib: Library, spell: Spell) -> Result<Option<Vec<Item>>, LibraryError> {
    let base = lib.entry(&spell.base()).await?;
    let Some(rows) = spell.rows(&base.body) else {
        return Ok(None);
    };
    let ids = rows
        .iter()
        .flat_map(|r| &r.ids)
        .filter(|id| lib.is_entry_active(id))
        .cloned()
        .collect::<Vec<_>>();
    let read = lib.read_entries(&ids, summon::sets).await?;
    let mut items = vec![];
    for row in rows {
        let mut problem = "";
        if row.ids.is_empty() {
            problem = "No reviewed match. Check the spell.";
        }
        for id in &row.ids {
            if lib.stub(id).is_none() {
                problem = "An entry is missing in this library. Check the spell.";
                continue;
            }
            if !lib.is_entry_active(id) {
                problem = "A matching book is off. Check Manage books.";
                continue;
            }
            let Some((_, sets)) = read
                .iter()
                .find(|(k, _)| k == id)
                .filter(|(_, s)| !s.is_empty())
            else {
                problem = "Check the printed entry. No matching stat block.";
                continue;
            };
            if row.label.contains("(drone)")
                && !lib
                    .is_entry_active(&EntryId::parse("ref/template/advanced").expect("Advanced id"))
            {
                problem = "The drone requires the Advanced template. Check Manage books.";
                continue;
            }
            for stats in sets {
                let Some(stats) = stats.variant(&row.label) else {
                    problem =
                        "Check the Giant Ant entry. This soldier needs a manual variant rebuild.";
                    continue;
                };
                items.push(Item {
                    row: row.clone(),
                    id: Some(id.clone()),
                    stats: Some(stats),
                    problem: if sets.len() > 1 {
                        "Several stat sets. Check your choice."
                    } else {
                        ""
                    },
                });
            }
        }
        if !problem.is_empty() {
            items.push(Item {
                row,
                id: None,
                stats: None,
                problem,
            });
        }
    }
    Ok(Some(items))
}

const ABILITIES: [&str; 18] = [
    "fly",
    "climb",
    "swim",
    "burrow",
    "darkvision",
    "low-light vision",
    "scent",
    "blindsense",
    "tremorsense",
    "grab",
    "trip",
    "pounce",
    "poison",
    "constrict",
    "trample",
    "web",
    "rake",
    "rend",
];

// Index each eligible stat set once, after applying the printed variants. Missing
// stat blocks still have a list and a name, but cannot satisfy a stat filter.
fn facets(items: &[Item]) -> RowFacets {
    let (mut types, mut sizes, mut abilities) = (vec![], vec![], vec![]);
    for (key, item) in items.iter().enumerate() {
        let Some(stats) = &item.stats else { continue };
        FacetValue::put(&mut types, &stats.kind(), key);
        FacetValue::put(&mut sizes, &stats.get("Size").to_ascii_lowercase(), key);
        for ability in ABILITIES {
            if stats.has(ability) {
                FacetValue::put(&mut abilities, ability, key);
            }
        }
    }
    RowFacets::new(vec![
        (CREATURE_TYPE_MENU.field, types),
        (CREATURE_SIZE_MENU.field, sizes),
        (ABILITY.field, abilities),
    ])
}

fn list(cast: Casting, items: Vec<Item>, menus: [MenuState; 3]) -> AnyView {
    let spell = cast.spell;
    let total = items.len();
    let Casting {
        name,
        level,
        choices,
        ..
    } = cast;
    let names = items
        .iter()
        .map(|item| {
            let title = item.stats.as_ref().map_or("", |s| s.title.as_str());
            (
                item.row.level.to_string(),
                format!("{} {title}", item.row.label).to_ascii_lowercase(),
            )
        })
        .collect::<Vec<_>>();
    let named = tool::memo(move || {
        let query = name.get().to_ascii_lowercase();
        let list = level.get();
        names
            .iter()
            .map(|(n, text)| {
                (list.is_empty() || n == &list)
                    && query.split_whitespace().all(|t| text.contains(t))
            })
            .collect::<Vec<_>>()
    });
    let facets = Shared::new(facets(&items));
    let fields = MenuFields {
        facets: signal_local(Some(Ok(facets.clone()))).0,
        named,
        applied: tool::memo(move || choices.get()),
        noun: ("creature", "creatures"),
    };
    let shown = tool::memo(move || choices.with(|c| named.with(|mask| facets.rows(c, mask))));
    let field = name_input(
        FILTER_BY_NAME.into(),
        name.into(),
        on(move |value| name.set(value)),
    );
    let lists = (1..=spell.level).rev().map(|n| {
        view! { <option value=n.to_string()>{format!("List {n} · {}", spell.quantity(n))}</option> }
    }).collect_view();
    let mut buttons = Vec::new();
    let mut panels = Vec::new();
    for (spec, menu) in FILTERS.into_iter().zip(menus) {
        let change = on(move |values: Vec<String>| {
            choices.update(|c| *c = with_choices(c, spec.field, &values));
        });
        let (button, panel) = choice_menu(fields, spec, menu, change, None);
        buttons.push(button);
        panels.push(panel);
    }
    let reset = move |_| {
        for menu in menus {
            menu.close();
        }
        name.set(String::new());
        level.set(String::new());
        choices.set(vec![]);
        cast.sheets.to_top();
    };
    let narrowed = move || {
        !name.with(String::is_empty)
            || !level.with(String::is_empty)
            || !choices.with(Vec::is_empty)
    };
    let count = move || {
        if narrowed() {
            format!("{} of {total} creatures · ", shown.with(Vec::len))
        } else {
            crate::fmt::pluralize(total, "creature", "creatures")
        }
    };
    cast.slots.update_value(|slots| slots.resize(total, 0));
    let rows = move || {
        let visible = shown.get();
        let chosen = choices.get();
        let mut groups = vec![];
        for level in (1..=spell.level).rev() {
            let rows = visible
                .iter()
                .copied()
                .filter(|&key| items[key].row.level == level)
                .map(|key| item_view(cast, key, &items[key], &chosen))
                .collect::<Vec<_>>();
            if !rows.is_empty() {
                groups.push(view!{<section class="summon-group">
                    <h3 class="letter-head"><span>{format!("List {level}")}</span><span>{spell.quantity(level)}</span></h3>
                    {tool::rows(rows)}
                </section>}.into_any());
            }
        }
        if groups.is_empty() {
            groups.push(view!{<p role="status">"No creatures match. Reset filters to see all permitted lists."</p>}.into_any());
        }
        groups
    };
    let summary = move || {
        let chosen = cast.plan.with(Plan::summary);
        (!chosen.is_empty()).then(|| format!("Kept where eligible: {chosen}."))
    };
    let scope = if spell.nature {
        "Without an alignment subtype, the creature matches your alignment."
    } else {
        "* Celestial for good, fiendish for evil. Neutral casters choose. Marked creatures match your alignment."
    };
    // A reference rebuilds this list asynchronously. Consume a return only
    // once its own rows are mounted, even if Back beat the library read.
    let restrictions = matches!(cast.return_to.get_untracked(), Some(ReturnTo::Restrictions));
    let root = NodeRef::<leptos::html::Div>::new();
    super::util::effect(move || {
        let Some(list) = root.get() else { return };
        let Some(place) = cast.return_to.get() else {
            return;
        };
        cast.return_to.set(None);
        let Ok(Some(body)) = list.closest(".tool-sheet-body") else {
            return;
        };
        let before = body.scroll_top();
        // Sheets restores the original opener in its frame, or the title
        // when the reference replaced it. Respect any newer interaction.
        request_animation_frame(move || {
            if !list.is_connected()
                || body.scroll_top() != before
                || route::layer_level(route::DIALOG_FIELD) != 1
                || !matches!(list.closest(".tool-sheet:not([hidden])"), Ok(Some(_)))
            {
                return;
            }
            let Some(active) = document().active_element() else {
                return;
            };
            let title = active.id().starts_with("tool-sheet-");
            let ReturnTo::Row(key, top) = place else {
                if title {
                    tool::focus_field(".summon-list .summon-limits[open] a");
                }
                return;
            };
            let id = row_id(key);
            if !(active.id() == id || title && tool::focus_id(&id)) {
                return;
            }
            // The kept choices above the list can grow. Correct only the
            // displacement the browser's own scroll anchoring left behind.
            if let Some(row) = document().get_element_by_id(&id) {
                // Rotation can put the old position below the new sheet.
                let bounds = body.get_bounding_client_rect();
                let rect = row.get_bounding_client_rect();
                // scrollTop is integral. Round each limit inward so a
                // fractional edge cannot leave part of the row clipped.
                let delta = (rect.top() - f64::from(top))
                    .round()
                    .max((rect.bottom() - bounds.bottom()).ceil())
                    .min((rect.top() - bounds.top()).floor()) as i32;
                if delta != 0 {
                    body.set_scroll_top(before + delta);
                }
            }
        });
    });
    view!{ <div class="summon-list" node_ref=root>
        <p class="tool-note">{scope}" Alignment and elemental subtypes affect the spell."</p>
        <details class="summon-limits" open=restrictions><summary>"Summoning restrictions"</summary>
            <p>"Choose a supporting environment. No summoning or conjuring other creatures, teleportation or planar travel. No spells or spell-like abilities duplicating spells with expensive material components. " {cast.link(spell.base().as_str())}</p>
        </details>
        {field}
        <label class="select-field">"List"
            <select prop:value=move || level.get()
                on:change=move |ev| level.set(event_target_value(&ev))>
                <option value="">"All"</option>{lists}
            </select>
        </label>
        <div class="lenses">
            <div class="filter-row">{buttons}</div>
            {panels}
        </div>
        <p class="muted list-count" role="status" aria-live="polite">
            {count}
            <button type="button" class="count-action" hidden=move || !narrowed() on:click=reset>"Reset filters"</button>
        </p>
        <div class="summon-kept"><span role="status">{summary}</span>{cast.actions()}</div>
        {rows}
    </div> }.into_fresh()
}

fn item_view(cast: Casting, key: usize, item: &Item, choices: &Facets) -> AnyView {
    let (Some(stats), Some(id)) = (&item.stats, &item.id) else {
        return tool::unusable(
            item.row.label.clone(),
            format!("Review · {} {}", item.problem, item.row.note()),
        );
    };
    let mut notes = vec![format!(
        "{} · {} · CR {}",
        stats.kind(),
        stats.get("Size"),
        stats.get("CR")
    )];
    let mut matched = vec![];
    for (field, ability) in choices {
        if field == ABILITY.field && stats.has(ability) {
            matched.push(ability.as_str());
        }
    }
    if !matched.is_empty() {
        notes.push(format!("Has {}", matched.join(", ")));
    }
    let mut label = item.row.label.clone();
    if !label
        .trim_end_matches('*')
        .eq_ignore_ascii_case(&stats.title)
    {
        label.push_str(&format!(" · {}", stats.title));
    }
    if !item.problem.is_empty() {
        notes.push(item.problem.into());
    }
    let note = item.row.note();
    if !note.is_empty() {
        notes.push(note);
    }
    let selected = Selected {
        key,
        row: item.row.clone(),
        stats: stats.clone(),
        id: id.clone(),
        top: 0,
    };
    let show = on(move |opener: tool::Opener| {
        let mut selected = selected.clone();
        selected.top = opener
            .as_ref()
            .map_or(0, |row| row.get_bounding_client_rect().top().round() as i32);
        cast.current.set_value(Some(Shared::new(selected)));
        cast.slot.set(cast.slots.with_value(|slots| slots[key]));
        cast.applied.set(true);
        cast.open_creature(opener, false);
    });
    tool::Row::open(label, show)
        .id(row_id(key))
        .note(notes.join(" · "))
        .view()
}

fn row_id(key: usize) -> String {
    format!("summon-row-{key}")
}

impl Casting {
    // Forward within this visit can traverse the same stack one sheet at a
    // time or jump straight to the picker. Never revive a closed casting.
    fn forward(self) -> bool {
        if visit() != self.origin.get_value().visit {
            return true;
        }
        if self.current.with_value(Option::is_none) {
            return false;
        }
        match (self.sheets.depth(), route::layer_level(route::DIALOG_FIELD)) {
            (1, depth @ (2 | 3)) => self.open_creature(None, depth == 3),
            (2, 3) => {
                use wasm_bindgen::JsCast;
                let opener = document()
                    .get_element_by_id(TEMPLATE_BUTTON)
                    .and_then(|button| button.dyn_into().ok());
                self.open_picker(opener);
            }
            _ => return false,
        }
        true
    }

    fn open_creature(self, opener: tool::Opener, picker: bool) {
        let Some(selected) = self.current.get_value() else {
            return;
        };
        let sheet = Sheet::new(move || creature::view(self, &selected))
            .asks()
            .closed(move |_| {
                // A later Forward can skip the creature on its way to a
                // reference. Keep it until another row or the chooser's exit.
                if let Some(selected) = self.current.get_value() {
                    self.return_to
                        .set(Some(ReturnTo::Row(selected.key, selected.top)));
                }
            });
        if picker {
            self.sheets.push(sheet, opener);
            self.open_picker(None);
        } else {
            self.sheets.open(sheet, opener);
        }
    }

    fn open_picker(self, opener: tool::Opener) {
        let Some(selected) = self.current.get_value() else {
            return;
        };
        self.sheets.open(
            Sheet::new(move || {
                creature::picker(
                    self,
                    &selected.row,
                    &selected.stats,
                    self.slot.get_untracked(),
                    self.applied,
                )
            })
            .asks(),
            opener,
        );
    }
}
