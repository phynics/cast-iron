//! One casting lives in the shared sheet stack. Keeping the lower sheets
//! mounted preserves the list, its filters, focus and scroll through Back.
mod creature;

use super::fresh::IntoFresh;
use super::tool::{self, Close, Sheet, Sheets, derive, on};
use super::util::local_resource;
use crate::library::{Library, use_library};
use crate::route::Route;
use crate::summon::{self, Choice, Plan, Row, Spell, Stats};
use cast_iron_schema::{EntryId, RuleEntry};
use leptos::prelude::*;

#[derive(Clone, Copy)]
struct Casting {
    spell: Spell,
    library: StoredValue<Library, LocalStorage>,
    sheets: Sheets,
    plan: RwSignal<Plan>,
    undo: RwSignal<Option<Plan>>,
}

impl Casting {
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
        view! { <a href=Route::entry(id).href()>{title}</a> }.into_any()
    }
}

pub(crate) fn opener(entry: &RuleEntry) -> Option<AnyView> {
    let spell = Spell::read(&entry.id)?;
    let library = use_library();
    if !library.is_entry_active(&entry.id) {
        return None;
    }
    let sheets = Sheets::new("summon-open", on(|_| {}));
    let title = entry.title.clone();
    let library = StoredValue::new_local(library);
    let start = move |event| {
        let title = title.clone();
        sheets.open(
            Sheet::new(move || {
                let cast = Casting {
                    spell,
                    library,
                    sheets,
                    plan: RwSignal::new(Plan::default()),
                    undo: RwSignal::new(None),
                };
                let lib = library.get_value();
                let revision = lib.selection_revision();
                let opened = revision.get_untracked();
                super::util::effect(move || {
                    if revision.get() != opened {
                        sheets.close_all(Close::Done);
                    }
                });
                let loaded = local_resource(load(lib, spell));
                let list = move || {
                    loaded.with(|result| match result {
                        None => view! {<p role="status">"Reading summon lists…"</p>}.into_any(),
                        Some(Err(message)) => view! {<p role="alert">{*message}</p>}.into_any(),
                        Some(Ok(items)) => list(cast, items.clone()),
                    })
                };
                sheets.frame(
                    title.clone().into_any(),
                    ().into_any(),
                    vec![list.into_any()],
                    sheets.done(),
                )
            })
            .asks(),
            tool::pressed(&event),
        );
    };
    Some(view! {
        <p class="opt-link entry-use">
            <button type="button" class="page-link text-btn" id="summon-open" aria-haspopup="dialog" on:click=start>
                <span>"Choose a creature"</span>{super::icons::chevron_right_large()}
            </button>
        </p>
        {sheets.dialog(||false)}
    }.into_fresh())
}

#[derive(Clone)]
struct Item {
    row: Row,
    id: Option<EntryId>,
    stats: Option<Stats>,
    problem: &'static str,
}

async fn load(lib: Library, spell: Spell) -> Result<Vec<Item>, &'static str> {
    let base = lib
        .entry(&spell.base())
        .await
        .map_err(|_| "This library could not read the level I spell.")?;
    let rows = spell
        .rows(&base.body)
        .ok_or("Check the printed spell. Its list format is unavailable in this library.")?;
    let ids = rows
        .iter()
        .flat_map(|r| &r.ids)
        .filter(|id| lib.is_entry_active(id))
        .cloned()
        .collect::<Vec<_>>();
    let read = lib
        .read_entries(&ids, summon::sets)
        .await
        .map_err(|_| "Could not read the creature statistics. Check the installed library.")?;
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
    Ok(items)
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

#[derive(Default, Clone)]
struct Filter {
    name: String,
    fields: [String; 4],
}
impl Filter {
    fn matches(&self, item: &Item) -> bool {
        let [level, kind, size, ability] = &self.fields;
        if !level.is_empty() && level != &item.row.level.to_string() {
            return false;
        }
        let stats = item.stats.as_ref();
        let title = stats.map_or("", |s| s.title.as_str());
        let text = format!("{} {title}", item.row.label).to_ascii_lowercase();
        if !self
            .name
            .to_ascii_lowercase()
            .split_whitespace()
            .all(|t| text.contains(t))
        {
            return false;
        }
        let Some(s) = stats else {
            return kind.is_empty() && size.is_empty() && ability.is_empty();
        };
        (kind.is_empty() || kind == &s.kind())
            && (size.is_empty() || s.get("Size").eq_ignore_ascii_case(size))
            && (ability.is_empty() || s.has(ability))
    }
}

fn list(cast: Casting, items: Vec<Item>) -> AnyView {
    let spell = cast.spell;
    let filter = RwSignal::new(Filter::default());
    let mut types = std::collections::BTreeSet::new();
    let mut sizes = std::collections::BTreeSet::new();
    for s in items.iter().filter_map(|i| i.stats.as_ref()) {
        types.insert(s.kind());
        sizes.insert(s.get("Size").to_ascii_lowercase());
    }
    let abilities = ABILITIES
        .into_iter()
        .filter(|a| {
            items
                .iter()
                .any(|i| i.stats.as_ref().is_some_and(|s| s.has(a)))
        })
        .map(String::from)
        .collect();
    let controls = [
        (
            "List",
            (1..=spell.level)
                .rev()
                .map(|n| n.to_string())
                .collect::<Vec<_>>(),
        ),
        ("Type", types.into_iter().collect()),
        ("Size", sizes.into_iter().collect()),
        ("Ability", abilities),
    ]
    .into_iter()
    .enumerate()
    .map(|(i, (label, options))| {
        let opts = options
            .into_iter()
            .map(|opt| {
                let display = if i == 0 {
                    format!(
                        "List {opt} · {}",
                        spell.quantity(opt.parse().expect("spell level"))
                    )
                } else {
                    opt.clone()
                };
                view! {<option value=opt>{display}</option>}
            })
            .collect_view();
        view! {<label>{label}
            <select prop:value=move || filter.with(|f|f.fields[i].clone())
                on:change=move |ev|filter.update(|f| f.fields[i]=event_target_value(&ev))>
                <option value="">"All"</option>{opts}
            </select>
        </label>}
    })
    .collect_view();
    // Allocate once for the unfiltered list, outside the row render effect.
    let slots = items
        .iter()
        .enumerate()
        .map(|(key, _)| Member {
            key,
            slot: RwSignal::new(0),
        })
        .collect::<Vec<_>>();
    let rows = move || {
        filter.with(|f| {
        let mut groups = vec![];
        for level in (1..=spell.level).rev() {
            let rows = items.iter().enumerate()
                .filter(|(_,i)| i.row.level == level && f.matches(i))
                .map(|(key,i)| item_view(cast, slots[key], i, &f.fields[3]))
                .collect::<Vec<_>>();
            if !rows.is_empty(){
                groups.push(view!{<section class="summon-group">
                    <h3 class="letter-head"><span>{format!("List {level}")}</span><span>{spell.quantity(level)}</span></h3>
                    {tool::rows(rows)}
                </section>}.into_any());
            }
        }
        if groups.is_empty() {groups.push(view!{<p role="status">"No creatures match. Reset filters to see all permitted lists."</p>}.into_any());}
        groups
    })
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
    view!{ <div class="summon-list">
        <p class="tool-note">{scope}" Alignment and elemental subtypes affect the spell."</p>
        <details class="summon-limits"><summary>"Summoning restrictions"</summary>
            <p>"Choose a supporting environment. No summoning or conjuring other creatures, teleportation or planar travel. No spells or spell-like abilities duplicating spells with expensive material components. " {cast.link(spell.base().as_str())}</p>
        </details>
        <div class="summon-find">
            <input type="search" placeholder="Find by name" aria-label="Find by name" prop:value=move ||filter.with(|f|f.name.clone())
                on:input=move |e|filter.update(|f|f.name=event_target_value(&e)) />
            <button type="button" class="text-btn" on:click=move |_|filter.set(Filter::default())>"Reset filters"</button>
        </div>
        <div class="summon-fields">{controls}</div>
        <div class="summon-kept"><span role="status">{summary}</span>{cast.actions()}</div>
        {rows}
    </div> }.into_fresh()
}

#[derive(Clone, Copy)]
struct Member {
    key: usize,
    slot: RwSignal<usize>,
}

fn item_view(cast: Casting, member: Member, item: &Item, ability: &str) -> AnyView {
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
    if !ability.is_empty() {
        notes.push(format!("Has {ability}"));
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
    let (stats, row, id) = (stats.clone(), item.row.clone(), id.clone());
    let show = on(move |opener| {
        let (stats, row, id) = (stats.clone(), row.clone(), id.clone());
        cast.sheets.open(
            Sheet::new(move || creature::view(cast, member, &row, &stats, &id)).asks(),
            opener,
        );
    });
    tool::Row::open(label, show).note(notes.join(" · ")).view()
}
