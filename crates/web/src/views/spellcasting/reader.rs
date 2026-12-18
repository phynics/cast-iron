use super::editor::{ChoiceMenu, Screen, spell_lists};
use super::{Origin, Page, level_name, plain_click, read_id};
use crate::route::Route;
use crate::spellcasting::{Change, Conversion, Worksheet};
use crate::views::{fresh::IntoFresh, rich, sources, util};
use cast_iron_schema::{
    Block, EntryId, EntryKind, Inline, RuleEntry, SpellLists, StatRow, TypedFields,
};
use leptos::{prelude::*, task::spawn_local};
use std::collections::BTreeSet;
use wasm_bindgen::JsCast;

#[derive(Clone)]
pub(super) struct Read {
    pub spell: EntryId,
    pub subtitle: String,
    pub origin: Origin,
}

#[derive(Clone, Copy)]
pub(super) enum Purpose {
    Row { number: u8, row: Option<u32> },
    Book,
    Conversion(Option<u32>),
}

#[derive(Clone)]
pub(super) struct Pick {
    pub purpose: Purpose,
    query: String,
    scope: String,
    focus: Option<EntryId>,
    limit: usize,
    scroll: i32,
}

pub(super) const BOOK: &str = "#book";
pub(super) const LOWER: &str = "#lower:";
const PAGE_SIZE: usize = 40;
const RESULT_ID: &str = "worksheet-result-";

impl Pick {
    pub fn new(purpose: Purpose, worksheet: &Worksheet) -> Self {
        let scope = match purpose {
            Purpose::Row { .. } if worksheet.show_book && !worksheet.book.is_empty() => BOOK.into(),
            Purpose::Row { .. } => worksheet.list.clone(),
            Purpose::Book | Purpose::Conversion(_) => String::new(),
        };
        Self {
            purpose,
            query: String::new(),
            scope,
            focus: None,
            limit: PAGE_SIZE,
            scroll: 0,
        }
    }

    pub fn heading(&self, page: Page) -> (String, String) {
        match self.purpose {
            Purpose::Book => ("Record a spell".into(), "Spellbook".into()),
            Purpose::Conversion(None) => ("Add a conversion".into(), String::new()),
            Purpose::Conversion(Some(_)) => ("Change conversion spell".into(), String::new()),
            Purpose::Row { number, row } => page.sheet.with_untracked(|sheet| {
                let existing = sheet
                    .as_ref()
                    .and_then(|sheet| sheet.level(number))
                    .and_then(|level| {
                        level
                            .rows
                            .iter()
                            .enumerate()
                            .find(|(_, r)| Some(r.key) == row)
                    });
                let mut subtitle = level_name(number);
                if let Some((index, slot)) = existing {
                    if sheet.as_ref().is_some_and(|s| s.individual(number)) {
                        subtitle.push_str(&format!(" · Slot {}", index + 1));
                    }
                    if !slot.notes.label.is_empty() {
                        subtitle.push_str(&format!(" · {}", slot.notes.label));
                    }
                    if slot.notes.nonconvertible {
                        subtitle.push_str(" · No conversion");
                    }
                    if slot.spent {
                        subtitle.push_str(" · Expended");
                    }
                }
                let name = existing
                    .and_then(|(_, row)| row.spell.as_ref())
                    .map(|spell| page.title(spell));
                (
                    name.map_or_else(|| "Choose a spell".into(), |name| format!("Swap {name}")),
                    subtitle,
                )
            }),
        }
    }
}

fn detail<'a>(
    lists: &'a SpellLists,
    id: &EntryId,
) -> Option<&'a cast_iron_schema::SpellListDetail> {
    let index = lists
        .spells
        .binary_search_by(|spell| spell.0.cmp(id))
        .ok()?;
    lists.details.get(index)
}

fn school_short(school: &str) -> &str {
    match school {
        "abjuration" => "Abj.",
        "conjuration" => "Conj.",
        "divination" => "Div.",
        "enchantment" => "Ench.",
        "evocation" => "Evoc.",
        "illusion" => "Illus.",
        "necromancy" => "Necro.",
        "transmutation" => "Transm.",
        "universal" => "Univ.",
        school => school,
    }
}

pub(super) fn load_summaries(page: Page) {
    let requested = StoredValue::new_local(BTreeSet::new());
    util::effect(move || {
        let ids = page.sheet.with(|sheet| {
            let mut ids = Vec::new();
            if let Some(sheet) = sheet {
                for spell in sheet
                    .levels
                    .iter()
                    .flat_map(|level| level.rows.iter().filter_map(|row| row.spell.as_ref()))
                {
                    ids.push(page.canonical(spell));
                }
            }
            ids
        });
        let Some(library) = page.library.try_get_value() else {
            return;
        };
        let ids: Vec<_> = ids
            .into_iter()
            .filter(|id| {
                let mut inserted = false;
                requested.update_value(|requested| inserted = requested.insert(id.clone()));
                inserted
                    && library
                        .stub(id)
                        .is_some_and(|stub| stub.kind == EntryKind::Spell)
            })
            .collect();
        if ids.is_empty() {
            return;
        }
        spawn_local(async move {
            let read = |entry: &RuleEntry| {
                if let TypedFields::Spell(fields) = &entry.fields {
                    return fields
                        .effects
                        .iter()
                        .map(|(_, value)| value.as_str())
                        .collect::<Vec<_>>()
                        .join(" · ");
                }
                String::new()
            };
            if let Ok(rows) = library.read_entries(&ids, read).await {
                page.summaries
                    .try_update(|summaries| summaries.extend(rows));
            } else {
                for id in ids {
                    if let Ok(entry) = library.entry(&id).await {
                        page.summaries.try_update(|summaries| {
                            summaries.insert(id, read(&entry));
                        });
                    }
                }
            }
        });
    });
}

#[component]
pub(super) fn Summary(page: Page, spell: Memo<Option<EntryId>>) -> impl IntoView {
    let canonical = Memo::new(move |_| spell.with(|id| id.as_ref().map(|id| page.canonical(id))));
    let facts = Memo::new(move |_| {
        page.lists.with(|lists| {
            canonical.with(|id| Some(detail(lists.as_deref()?, id.as_ref()?)?.clone()))
        })
    });
    view! {
        <span class="worksheet-school">{move || facts.with(|facts| facts.as_ref().map(|d| school_short(&d.school).to_owned()))}</span>
        <strong class="worksheet-target">{move || canonical.with(|id| page.summaries.with(|rows|
            id.as_ref().and_then(|id| rows.get(id).cloned())))}</strong>
        <span class="worksheet-gist">{move || facts.with(|facts| facts.as_ref().map(|d| d.gist.clone()))}</span>
    }
}

fn body_scroll() -> Option<web_sys::Element> {
    web_sys::window()?
        .document()?
        .get_element_by_id("worksheet-dialog-body")
}

#[allow(clippy::too_many_arguments)]
pub(super) fn filter_picker_spells(
    lists: Option<&SpellLists>,
    fallback: impl FnOnce() -> Vec<(EntryId, String)>,
    is_active: impl Fn(&EntryId) -> bool,
    scope: &str,
    level: Option<u8>,
    book: &BTreeSet<EntryId>,
    excluded: &BTreeSet<EntryId>,
    query: &str,
) -> Vec<(EntryId, String)> {
    let needle = query.trim().to_lowercase();
    let mut out = Vec::new();
    let mut add = |id: &EntryId, title: &str| {
        if (scope == BOOK && book.contains(id) || scope != BOOK && is_active(id))
            && !excluded.contains(id)
            && title.to_lowercase().contains(&needle)
        {
            out.push((id.clone(), title.to_owned()));
        }
    };
    let (class_name, or_lower) = match scope.strip_prefix(LOWER) {
        Some(name) => (name, true),
        None => (scope, false),
    };
    match lists {
        Some(lists) => {
            if let Some(class) = lists.classes.iter().find(|class| class.name == class_name) {
                for list in class.levels.iter().filter(|list| {
                    level.is_none_or(|wanted| {
                        if or_lower {
                            list.level <= wanted
                        } else {
                            list.level == wanted
                        }
                    })
                }) {
                    for &index in &list.spells {
                        if let Some(spell) = lists.spells.get(index as usize) {
                            add(&spell.0, &spell.1);
                        }
                    }
                }
            } else {
                for spell in &lists.spells {
                    add(&spell.0, &spell.1);
                }
            }
        }
        None => {
            for (id, title) in fallback() {
                add(&id, &title);
            }
        }
    }
    cast_iron_sort::sort_by(&mut out, |a, b| a.1.cmp(&b.1).then_with(|| a.0.cmp(&b.0)));
    let mut seen = BTreeSet::new();
    out.retain(|(id, _)| seen.insert(id.clone()));
    out
}

#[component]
pub(super) fn Picker(page: Page, pick: Pick) -> impl IntoView {
    let query = RwSignal::new(pick.query.clone());
    let scope = RwSignal::new(pick.scope.clone());
    let limit = RwSignal::new(pick.limit);
    let pick = StoredValue::new(pick);
    let level = match pick.get_value().purpose {
        Purpose::Row { number, .. } => Some(number),
        _ => None,
    };
    let field = NodeRef::<leptos::html::Input>::new();
    util::effect(move || {
        if let Some(field) = field.get() {
            let pick = pick.get_value();
            request_animation_frame(move || {
                let options = web_sys::FocusOptions::new();
                options.set_prevent_scroll(true);
                let doc = web_sys::window().and_then(|window| window.document());
                if let Some(target) = pick
                    .focus
                    .and_then(|id| doc?.get_element_by_id(&format!("{RESULT_ID}{id}")))
                    .and_then(|element| element.dyn_into::<web_sys::HtmlElement>().ok())
                {
                    if let Some(body) = body_scroll() {
                        body.set_scroll_top(pick.scroll);
                    }
                    let _ = target.focus_with_options(&options);
                } else {
                    let _ = field.focus_with_options(&options);
                }
            });
        }
    });
    let book_available = move || {
        !matches!(pick.get_value().purpose, Purpose::Book)
            && page
                .sheet
                .with(|sheet| sheet.as_ref().is_some_and(|sheet| sheet.show_book))
    };
    let matches = Memo::new(move |_| {
        let _revision = page
            .library
            .with_value(|library| library.selection_revision().get());
        let query = query.get();
        let scope = scope.get();
        let purpose = pick.get_value().purpose;
        let (book, excluded) = page.sheet.with(|s| {
            let Some(s) = s else {
                return (BTreeSet::new(), BTreeSet::new());
            };
            let mut book = BTreeSet::new();
            book.extend(s.book.iter().map(|id| page.canonical(id)));
            let mut excluded = BTreeSet::new();
            match purpose {
                Purpose::Book => excluded.extend(book.iter().cloned()),
                Purpose::Row { number, row } if !s.individual(number) => {
                    if let Some(level) = s.level(number) {
                        excluded.extend(
                            level
                                .rows
                                .iter()
                                .filter(|r| Some(r.key) != row)
                                .filter_map(|r| r.spell.as_ref())
                                .map(|id| page.canonical(id)),
                        );
                    }
                }
                _ => {}
            }
            (book, excluded)
        });
        page.lists.with(|lists| {
            filter_picker_spells(
                lists.as_deref(),
                || {
                    page.library.with_value(|library| {
                        library
                            .entries_of_kind(EntryKind::Spell)
                            .map(|stub| (stub.id.clone(), stub.title.clone()))
                            .collect()
                    })
                },
                |id| {
                    page.library
                        .with_value(|library| library.is_entry_active(id))
                },
                &scope,
                level,
                &book,
                &excluded,
                &query,
            )
        })
    });
    let current_row = move || match pick.get_value().purpose {
        Purpose::Row {
            number,
            row: Some(key),
        } => page.sheet.with(|sheet| {
            let worksheet = sheet.as_ref()?;
            let row = worksheet
                .level(number)?
                .rows
                .iter()
                .find(|r| r.key == key)?
                .clone();
            Some((number, worksheet.individual(number), row))
        }),
        _ => None,
    };
    view! {
        <div class="worksheet-picker">
            <input aria-label="Find a spell" placeholder="Find a spell" type="search" autocomplete="off"
                node_ref=field prop:value=move || query.get()
                on:input=move |event| { query.set(event_target_value(&event)); limit.set(PAGE_SIZE); } />
            <ChoiceMenu label="Spell list" options=Signal::derive(move || spell_lists(page, book_available(), level))
                selected=Signal::derive(move || scope.get())
                choose=Callback::new(move |value| { scope.set(value); limit.set(PAGE_SIZE); }) />

        </div>
        <Show when=move || current_row().is_some_and(|(_, _, row)| row.spent)>
            <p class="notice">"Swapping keeps this slot expended."</p>
        </Show>
        <Show when=move || current_row().is_some_and(|(_, individual, row)| individual && !row.spent && row.spell.is_some())>
            <button class="btn" disabled=page.session.busy.read_only() on:click=move |_| {
                if let Some((level, _, row)) = current_row() {
                    page.change(Change::LeaveOpen(level, row.key), "Slot left open.", Some(super::act_id(row.key)), true);
                }
            }>"Leave slot open"</button>
        </Show>
        <p class="worksheet-muted" role="status">{move || matches.with(|matches| format!("{} spells", matches.len()))}</p>
        <ul class="worksheet-rows">
            <For each=move || matches.with(|rows| rows.iter().take(limit.get()).cloned().collect::<Vec<_>>())
                key=|(id, _)| id.clone()
                children=move |(spell, title)| {
                    let dom_id = format!("{RESULT_ID}{spell}");
                    view! {
                        <li><button class="quick-search-row worksheet-result" id=dom_id type="button"
                            on:click=move |_| {
                                let mut pick = pick.get_value();
                                pick.query = query.get_untracked();
                                pick.scope = scope.get_untracked();
                                pick.focus = Some(spell.clone());
                                pick.limit = limit.get_untracked();
                                pick.scroll = body_scroll().map_or(0, |body| body.scroll_top());
                                page.open(Screen::Review(pick, spell.clone()));
                            }>{title}</button></li>
                    }
                }
            />
        </ul>
        <Show when=move || matches.with(|rows| rows.len() > limit.get())>
            <button class="btn" on:click=move |_| limit.update(|limit| *limit += PAGE_SIZE)>"Show more spells"</button>
        </Show>
    }
}

#[component]
pub(super) fn Review(page: Page, pick: Pick, spell: EntryId) -> impl IntoView {
    let (action, change, spent, same) = match pick.purpose {
        Purpose::Book => (
            "Record spell",
            Some(Change::Record(spell.clone())),
            false,
            false,
        ),
        Purpose::Conversion(_) => ("Use for conversion", None, false, false),
        Purpose::Row { number, row: None } => (
            "Add spell",
            Some(Change::AddRow(number, Some(spell.clone()))),
            false,
            false,
        ),
        Purpose::Row {
            number,
            row: Some(key),
        } => {
            let current = page.sheet.with_untracked(|sheet| {
                sheet
                    .as_ref()?
                    .level(number)?
                    .rows
                    .iter()
                    .find(|row| row.key == key)
                    .cloned()
            });
            let assigned = current.as_ref().and_then(|row| row.spell.as_ref());
            (
                if assigned.is_some() {
                    "Swap spell"
                } else {
                    "Prepare spell"
                },
                Some(Change::Assign(number, key, spell.clone())),
                current.as_ref().is_some_and(|row| row.spent),
                assigned.is_some_and(|id| page.canonical(id) == spell),
            )
        }
    };
    let spell_for_commit = spell.clone();
    let back = pick.clone();
    let focus = match pick.purpose {
        Purpose::Row { row: Some(key), .. } => Some(read_id(key)),
        _ => None,
    };
    view! {
        {spent.then(|| view! { <p class="notice">"This slot will stay expended."</p> })}
        <div class="worksheet-tools">
            <button class="btn" on:click=move |_| page.open(Screen::Pick(back.clone()))>"Back to results"</button>
            <button class="btn btn-primary" disabled=move || same || page.session.busy.get() on:click=move |_| {
                if let Some(change) = &change {
                    let undo = matches!(change, Change::Assign(..));
                    page.change(change.clone(), format!("{} saved.", page.title(&spell_for_commit)), focus.clone(), undo);
                } else if let Purpose::Conversion(key) = pick.purpose {
                    let existing = page.sheet.with_untracked(|s| {
                        s.as_ref()?.conversions.iter().find(|item| Some(item.key) == key).cloned()
                    });
                    page.open(Screen::Conversion(Conversion {
                        spell: spell_for_commit.clone(),
                        ..existing.unwrap_or_else(|| Conversion {
                            key: 0, minimum: 1, source: String::new(), conditions: String::new(), spell: spell_for_commit.clone()
                        })
                    }));
                }
            }>{action}</button>
        </div>
        <SpellDetails page spell />
    }
}

#[component]
pub(super) fn ReadSpell(page: Page, request: Read) -> impl IntoView {
    let canonical = page.canonical(&request.spell);
    let has_entry = page.library.with_value(|library| {
        library
            .stub(&canonical)
            .is_some_and(|stub| stub.kind == EntryKind::Spell)
    });
    let route = Route::entry(canonical.clone()).href();
    let spell = canonical.clone();
    view! {
        <SpellDetails page spell=request.spell />
        {has_entry.then(|| view! {
            <a class="worksheet-link" href=route on:click=move |event| {
                if plain_click(&event) {
                    event.prevent_default();
                    page.open_entry(spell.clone(), request.origin.clone());
                }
            }>"Open spell page ›"</a>
        })}
    }
}

#[component]
fn SpellDetails(page: Page, spell: EntryId) -> impl IntoView {
    let library = page.library.get_value();
    let canonical = page.canonical(&spell);
    let loader = library.clone();
    let id = canonical.clone();
    let entry = util::local_resource(async move { loader.entry(&id).await });
    view! {
        {move || entry.with(|state| match state {
            None => view! { <p role="status">"Loading spell…"</p> }.into_fresh(),
            Some(Err(_)) => view! { <p class="notice">"Spell details are unavailable in this library. You can still edit the worksheet row."</p> }.into_fresh(),
            Some(Ok(entry)) => {
                let gist = page.lists.with_untracked(|lists| lists.as_deref().and_then(|lists| detail(lists, &canonical))
                    .map(|detail| detail.gist.clone())).filter(|gist| !gist.is_empty() && !gist.ends_with('…'));
                let (statistics, school, ranks) = spell_statistics(entry);
                let body = entry.body.iter().filter(|block| !matches!(block, Block::StatBlock { title: Some(title), .. } if title.eq_ignore_ascii_case("Spell statistics"))).cloned().collect::<Vec<_>>();
                view! {
                    {sources::source_line(&entry.sources, &library, entry.source_ids.first().map(String::as_str))}
                    {gist.map(|gist| view! { <p>{gist}</p> })}
                    <div class="rich">{rich::blocks(&statistics)}{rich::blocks(&body)}</div>
                    <details><summary>"School and spell lists"</summary><p>{school}</p><p>{ranks}</p></details>
                }.into_fresh()
            }
        })}
    }
}

fn spell_statistics(entry: &RuleEntry) -> (Vec<Block>, String, String) {
    let TypedFields::Spell(fields) = &entry.fields else {
        return (Vec::new(), String::new(), String::new());
    };
    let mut rows = Vec::new();
    let mut add = |label: &str, value: &str| {
        if !value.is_empty() {
            rows.push(StatRow {
                label: label.into(),
                value: vec![Inline::text(value)],
            });
        }
    };
    for (label, value) in &fields.effects {
        add(label, value);
    }
    for (label, value) in [
        ("Range", &fields.range),
        ("Casting time", &fields.casting_time),
        ("Duration", &fields.duration),
        ("Saving throw", &fields.saving_throw),
        ("Spell resistance", &fields.spell_resistance),
        ("Components", &fields.components),
    ] {
        if let Some(value) = value {
            add(label, value);
        }
    }
    let school = std::iter::once(fields.school.as_str())
        .chain(fields.subschools.iter().map(String::as_str))
        .chain(fields.descriptors.iter().map(String::as_str))
        .collect::<Vec<_>>()
        .join(" · ");
    let ranks = fields
        .levels
        .iter()
        .map(|rank| format!("{} {}", rank.class, rank.level))
        .collect::<Vec<_>>()
        .join(", ");
    (vec![Block::StatBlock { title: None, rows }], school, ranks)
}

#[cfg(test)]
mod tests {
    use super::*;
    use cast_iron_schema::{SpellListClass, SpellListLevel, SpellListSpell};

    fn spell_id(slug: &str) -> EntryId {
        EntryId::parse(format!("ref/spell/{slug}")).unwrap()
    }

    fn sample_lists() -> SpellLists {
        SpellLists {
            spells: vec![
                SpellListSpell(spell_id("bless"), "Bless".into()),
                SpellListSpell(
                    spell_id("cure-moderate-wounds"),
                    "Cure Moderate Wounds".into(),
                ),
                SpellListSpell(spell_id("light"), "Light".into()),
                SpellListSpell(spell_id("fireball"), "Fireball".into()),
            ],
            classes: vec![SpellListClass {
                name: "Cleric".into(),
                class: None,
                levels: vec![
                    SpellListLevel {
                        level: 0,
                        spells: vec![2],
                    },
                    SpellListLevel {
                        level: 1,
                        spells: vec![0],
                    },
                    SpellListLevel {
                        level: 2,
                        spells: vec![1],
                    },
                ],
            }],
            details: Vec::new(),
        }
    }

    fn titles(items: Vec<(EntryId, String)>) -> Vec<String> {
        items.into_iter().map(|(_, title)| title).collect()
    }

    #[test]
    fn picker_filters_active_books_and_allows_class_lower_levels() {
        let lists = sample_lists();
        let active = |id: &EntryId| *id != spell_id("fireball") && *id != spell_id("bless");
        // All spells skips inactive entries (Fireball, Bless).
        assert_eq!(
            titles(filter_picker_spells(
                Some(&lists),
                Vec::new,
                active,
                "",
                Some(2),
                &BTreeSet::new(),
                &BTreeSet::new(),
                "",
            )),
            vec!["Cure Moderate Wounds", "Light"]
        );
        // Exact class level keeps only 2nd-level Cleric spells.
        assert_eq!(
            titles(filter_picker_spells(
                Some(&lists),
                Vec::new,
                |_| true,
                "Cleric",
                Some(2),
                &BTreeSet::new(),
                &BTreeSet::new(),
                "",
            )),
            vec!["Cure Moderate Wounds"]
        );
        // Lower-level class scope keeps Cleric 0..=2 while still filtering inactive books.
        assert_eq!(
            titles(filter_picker_spells(
                Some(&lists),
                Vec::new,
                active,
                &format!("{LOWER}Cleric"),
                Some(2),
                &BTreeSet::new(),
                &BTreeSet::new(),
                "",
            )),
            vec!["Cure Moderate Wounds", "Light"]
        );
        // Spellbook scope preserves recorded spells even if their book is inactive.
        let mut book = BTreeSet::new();
        book.insert(spell_id("bless"));
        assert_eq!(
            titles(filter_picker_spells(
                Some(&lists),
                Vec::new,
                active,
                BOOK,
                Some(1),
                &book,
                &BTreeSet::new(),
                "",
            )),
            vec!["Bless"]
        );
    }
}
