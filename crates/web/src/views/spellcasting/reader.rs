use super::editor::{ChoiceMenu, FilterField, Screen, spell_lists};
use super::{Origin, Page, level_name, plain_click, read_id};
use crate::route::Route;
use crate::spellcasting::{Change, Conversion, SlotKind, Worksheet};
use crate::views::{fresh::IntoFresh, icons, rich, sources, util};
use cast_iron_schema::{
    Block, EntryId, EntryKind, Inline, RuleEntry, SpellLists, StatRow, TypedFields,
};
use cast_iron_search::normalize;
use leptos::{prelude::*, task::spawn_local};
use std::collections::BTreeSet;
use wasm_bindgen::JsCast;

#[derive(Clone)]
pub(super) struct Read {
    pub spell: EntryId,
    pub subtitle: String,
    pub origin: Origin,
}

#[derive(Clone)]
pub(super) enum Purpose {
    Row {
        class_id: u32,
        number: u8,
        row: Option<u32>,
    },
    Book,
    Conversion(Option<Conversion>),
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
pub(super) const BOOK_ALL: &str = "#book-all";
pub(super) const LOWER: &str = "#lower:";
const PAGE_SIZE: usize = 40;
const RESULT_ID: &str = "worksheet-result-";

impl Pick {
    pub fn new(purpose: Purpose, worksheet: &Worksheet) -> Self {
        let scope = match purpose {
            Purpose::Row { class_id, .. } => {
                let class = worksheet
                    .class(class_id)
                    .unwrap_or_else(|| worksheet.primary_class());
                if class.show_book && !worksheet.book.is_empty() {
                    BOOK.into()
                } else {
                    class.list.clone()
                }
            }
            // The class that keeps the spellbook, which can be the second class of the worksheet.
            Purpose::Book => worksheet
                .classes
                .iter()
                .find(|class| class.show_book)
                .map(|class| class.list.clone())
                .unwrap_or_default(),
            Purpose::Conversion(_) => String::new(),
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
            Purpose::Row {
                class_id,
                number,
                row,
            } => page.sheet.with_untracked(|sheet| {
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
                if let Some(sheet) = sheet.as_ref()
                    && sheet.is_multiclass()
                    && let Some(class) = sheet.class(class_id)
                {
                    subtitle.push_str(&format!(" · {}", class.name));
                }
                if let Some((index, slot)) = existing {
                    if sheet
                        .as_ref()
                        .is_some_and(|s| s.class_is_individual(slot.class_id, number))
                    {
                        subtitle.push_str(&format!(" · Slot {}", index + 1));
                    }
                    if let Some(badge) = slot.notes.kind.badge() {
                        subtitle.push_str(&format!(" · {badge}"));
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

pub(super) fn detail<'a>(
    lists: &'a SpellLists,
    id: &EntryId,
) -> Option<&'a cast_iron_schema::SpellListDetail> {
    let index = lists
        .spells
        .binary_search_by(|spell| spell.0.cmp(id))
        .ok()?;
    lists.details.get(index)
}

pub(super) fn school_short(school: &str) -> &str {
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
    let spells = Memo::new(move |_| {
        page.sheet.with(|sheet| {
            let mut ids = BTreeSet::new();
            ids.extend(
                sheet
                    .iter()
                    .flat_map(|sheet| &sheet.levels)
                    .flat_map(|level| level.rows.iter().filter_map(|row| row.spell.as_ref()))
                    .map(|id| page.canonical(id)),
            );
            ids
        })
    });
    util::effect(move || {
        let Some(library) = page.library.try_get_value() else {
            return;
        };
        let ids: Vec<_> = spells.with(|ids| {
            page.summaries.with_untracked(|summaries| {
                ids.iter()
                    .filter(|id| {
                        !summaries.contains_key(*id)
                            && library
                                .stub(id)
                                .is_some_and(|stub| stub.kind == EntryKind::Spell)
                    })
                    .cloned()
                    .collect()
            })
        });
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

pub(super) fn spell_index(lists: &SpellLists, spell: &EntryId) -> Option<u32> {
    lists
        .spells
        .binary_search_by(|entry| entry.0.cmp(spell))
        .ok()
        .map(|index| index as u32)
}

pub(super) fn class_spell_level(
    class: &cast_iron_schema::SpellListClass,
    index: u32,
) -> Option<u8> {
    class
        .levels
        .iter()
        .find(|level| level.spells.contains(&index))
        .map(|level| level.level)
}

fn conversion_minimum<'a>(
    lists: &SpellLists,
    spell: &EntryId,
    class_names: impl IntoIterator<Item = &'a str>,
) -> u8 {
    let Some(index) = spell_index(lists, spell) else {
        return 1;
    };
    class_names
        .into_iter()
        .find_map(|name| class_spell_level(crate::graph::find_list(lists, name)?, index))
        .or_else(|| {
            lists
                .classes
                .iter()
                .filter_map(|class| class_spell_level(class, index))
                .min()
        })
        .unwrap_or(1)
        .clamp(1, 9)
}

pub(super) fn spell_meta(lists: &SpellLists, id: &EntryId, level: Option<u8>) -> (String, String) {
    let mut meta = level.map(level_name).unwrap_or_default();
    let mut gist = String::new();
    if let Some(detail) = detail(lists, id) {
        if !detail.school.is_empty() {
            if !meta.is_empty() {
                meta.push_str(" · ");
            }
            meta.push_str(school_short(&detail.school));
        }
        gist.clone_from(&detail.gist);
    }
    (meta, gist)
}

#[component]
pub(super) fn Summary(
    page: Page,
    spell: Memo<Option<EntryId>>,
    children: Children,
) -> impl IntoView {
    let canonical = Memo::new(move |_| spell.with(|id| id.as_ref().map(|id| page.canonical(id))));
    let facts = Memo::new(move |_| {
        page.lists.with(|lists| {
            canonical.with(|id| Some(detail(lists.as_deref()?, id.as_ref()?)?.clone()))
        })
    });
    view! {
        <div class="worksheet-title">
            {children()}
            <span class="worksheet-school">{move || facts.with(|facts| facts.as_ref().map(|d| school_short(&d.school).to_owned()))}</span>
        </div>
        <span class="worksheet-target">{move || canonical.with(|id| page.summaries.with(|rows|
            id.as_ref().and_then(|id| rows.get(id).cloned())))}</span>
        // As in the reader, leave sentence fragments to the full spell text.
        <span class="worksheet-gist">{move || facts.with(|facts| facts.as_ref()
            .filter(|d| !d.gist.ends_with('…')).map(|d| d.gist.clone()))}</span>
    }
}

/// Both spell lists keep the DOM identity of a visible spell when the filter or order changes.
#[component]
pub(super) fn SpellRows(
    rows: Signal<Vec<EntryId>>,
    render: Callback<EntryId, AnyView>,
) -> impl IntoView {
    view! { <For each=move || rows.get() key=|id| id.clone() children=move |id| render.run(id) /> }
}

#[component]
pub(super) fn SpellFacts(id: String, facts: Memo<(String, String)>) -> impl IntoView {
    view! {
        <span class="worksheet-result-meta" id=id>
            <span class="worksheet-school">{move || facts.with(|(meta, _)| meta.clone())}</span>
            <span class="worksheet-gist">{move || facts.with(|(_, gist)| gist.clone())}</span>
        </span>
    }
}

fn body_scroll() -> Option<web_sys::Element> {
    web_sys::window()?
        .document()?
        .get_element_by_id("worksheet-dialog-body")
}

fn push_all_spells(
    lists: &SpellLists,
    book: Option<&BTreeSet<EntryId>>,
    push: &mut impl FnMut(&EntryId, &str),
) {
    for spell in &lists.spells {
        if book.is_none_or(|book| book.contains(&spell.0)) {
            push(&spell.0, &spell.1);
        }
    }
}

fn push_class_spells(
    lists: &SpellLists,
    class: &cast_iron_schema::SpellListClass,
    level: Option<u8>,
    or_lower: bool,
    book: Option<&BTreeSet<EntryId>>,
    push: &mut impl FnMut(&EntryId, &str),
) {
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
            if let Some(spell) = lists.spells.get(index as usize)
                && book.is_none_or(|book| book.contains(&spell.0))
            {
                push(&spell.0, &spell.1);
            }
        }
    }
}

#[derive(Clone, PartialEq, Eq)]
struct Candidate {
    id: EntryId,
    #[cfg(test)]
    title: String,
    folded: String,
}

/// Builds and sorts the scope of candidate spells for the worksheet picker.
///
/// - `scope == ""` ("All spells") and `scope == BOOK_ALL` ("My spellbook · All levels") are
///   explicit unfiltered overrides across all spell levels and classes.
/// - `scope == BOOK` restricts to `book` and, when `level` is `Some(slot_level)`, keeps only
///   spells at `slot_level` on `default_list` (or on any class list if `default_list` is empty).
/// - `scope` prefixed with `LOWER` (`#lower:<Class>`) keeps spells at or below `level` on that
///   class list.
/// - Any other non-empty `scope` is a class list name and keeps only spells on that list (at
///   `level`, when given). An unknown class name yields no spells rather than falling back to all
///   spells.
/// - Non-spellbook scopes filter candidates through `is_active`; spellbook scopes keep recorded
///   spells even if their book was later turned off.
#[allow(clippy::too_many_arguments)]
fn scoped_spells(
    lists: Option<&SpellLists>,
    fallback: impl FnOnce() -> Vec<(EntryId, String)>,
    is_active: impl Fn(&EntryId) -> bool,
    scope: &str,
    default_list: &str,
    level: Option<u8>,
    book: &BTreeSet<EntryId>,
    excluded: &BTreeSet<EntryId>,
) -> Vec<Candidate> {
    let scope = scope.trim();
    let book_scope = scope == BOOK || scope == BOOK_ALL;
    let mut out = Vec::new();
    let mut push = |id: &EntryId, title: &str| {
        if (book_scope || is_active(id)) && !excluded.contains(id) {
            out.push(Candidate {
                id: id.clone(),
                #[cfg(test)]
                title: title.to_owned(),
                folded: normalize(title),
            });
        }
    };

    match lists {
        Some(lists) => {
            if scope.is_empty() {
                push_all_spells(lists, None, &mut push);
            } else if scope == BOOK_ALL {
                push_all_spells(lists, Some(book), &mut push);
            } else if scope == BOOK {
                match level {
                    None => push_all_spells(lists, Some(book), &mut push),
                    Some(slot_level) if default_list.trim().is_empty() => {
                        for class in &lists.classes {
                            push_class_spells(
                                lists,
                                class,
                                Some(slot_level),
                                false,
                                Some(book),
                                &mut push,
                            );
                        }
                    }
                    Some(slot_level) => {
                        if let Some(class) = crate::graph::find_list(lists, default_list) {
                            push_class_spells(
                                lists,
                                class,
                                Some(slot_level),
                                false,
                                Some(book),
                                &mut push,
                            );
                        }
                    }
                }
            } else {
                let (class_name, or_lower) = match scope.strip_prefix(LOWER) {
                    Some(name) => (name, true),
                    None => (scope, false),
                };
                if let Some(class) = crate::graph::find_list(lists, class_name) {
                    push_class_spells(lists, class, level, or_lower, None, &mut push);
                }
            }
        }
        None => {
            for (id, title) in fallback() {
                if !book_scope || book.contains(&id) {
                    push(&id, &title);
                }
            }
        }
    }
    cast_iron_sort::sort_by(&mut out, |a, b| {
        a.folded.cmp(&b.folded).then_with(|| a.id.cmp(&b.id))
    });
    let mut seen = BTreeSet::new();
    out.retain(|row| seen.insert(row.id.clone()));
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
    if let Some(id) = pick.with_value(|pick| pick.focus.clone()) {
        let scroll = pick.with_value(|pick| pick.scroll);
        let ticket = crate::focus_guard::FocusTicket::take();
        request_animation_frame(move || {
            if ticket.verdict() == crate::focus_guard::Verdict::Stale {
                return;
            }
            if let Some(body) = body_scroll()
                && let Some(target) = body
                    .owner_document()
                    .and_then(|doc| doc.get_element_by_id(&format!("{RESULT_ID}{id}")))
                    .and_then(|target| target.dyn_into::<web_sys::HtmlElement>().ok())
            {
                body.set_scroll_top(scroll);
                let options = web_sys::FocusOptions::new();
                options.set_prevent_scroll(true);
                let _ = target.focus_with_options(&options);
            }
        });
    }
    let book_available = move || {
        !matches!(pick.get_value().purpose, Purpose::Book)
            && page
                .sheet
                .with(|sheet| sheet.as_ref().is_some_and(Worksheet::show_book))
    };
    let lists_loading = move || {
        page.lists.with(Option::is_none)
            && page.library.with_value(|library| library.has_spell_lists())
    };
    let scoped = Memo::new(move |_| {
        let _revision = page
            .library
            .with_value(|library| library.selection_revision().get());
        if lists_loading() {
            return Vec::new();
        }
        let scope = scope.get();
        let purpose = pick.get_value().purpose;
        let (default_list, book, excluded) = page.sheet.with(|s| {
            let Some(s) = s else {
                return (String::new(), BTreeSet::new(), BTreeSet::new());
            };
            let mut book = BTreeSet::new();
            book.extend(s.book.iter().map(|id| page.canonical(id)));
            let mut excluded = BTreeSet::new();
            let default_list = match purpose {
                // A recorded spell stays in the results with a mark, so that a search finds it.
                Purpose::Book => s.primary_class().list.clone(),
                Purpose::Row {
                    class_id,
                    number,
                    row,
                } => {
                    if !s.class_is_individual(class_id, number)
                        && let Some(level) = s.level(number)
                    {
                        excluded.extend(
                            level
                                .rows
                                .iter()
                                .filter(|r| r.class_id == class_id && Some(r.key) != row)
                                .filter_map(|r| r.spell.as_ref())
                                .map(|id| page.canonical(id)),
                        );
                    }
                    s.class(class_id)
                        .unwrap_or_else(|| s.primary_class())
                        .list
                        .clone()
                }
                Purpose::Conversion(_) => s.primary_class().list.clone(),
            };
            (default_list, book, excluded)
        });
        page.lists.with(|lists| {
            scoped_spells(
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
                &default_list,
                level,
                &book,
                &excluded,
            )
        })
    });
    let recorded = Memo::new(move |_| {
        let mut ids = BTreeSet::new();
        if matches!(pick.get_value().purpose, Purpose::Book) {
            page.sheet.with(|sheet| {
                ids.extend(
                    sheet
                        .iter()
                        .flat_map(|sheet| &sheet.book)
                        .map(|id| page.canonical(id)),
                );
            });
        }
        ids
    });
    let matches = Memo::new(move |_| {
        let needle = query.with(|query| normalize(query));
        scoped.with(|rows| {
            rows.iter()
                .enumerate()
                .filter(|(_, row)| row.folded.contains(&needle))
                .map(|(index, _)| index)
                .collect::<Vec<_>>()
        })
    });
    let metadata = move |id: &EntryId| {
        page.lists.with(|lists| {
            let Some(lists) = lists.as_deref() else {
                return (String::new(), String::new());
            };
            let level = spell_index(lists, id).and_then(|index| {
                let selected = scope.get();
                let class = selected.strip_prefix(LOWER).unwrap_or(&selected);
                if let Some(class) = crate::graph::find_list(lists, class) {
                    return class_spell_level(class, index);
                }
                let class_level = page.sheet.with(|sheet| {
                    let sheet = sheet.as_ref()?;
                    let class_id = match pick.with_value(|pick| pick.purpose.clone()) {
                        Purpose::Row { class_id, .. } => Some(class_id),
                        _ => None,
                    };
                    let selected = class_id
                        .and_then(|id| sheet.class(id))
                        .and_then(|class| crate::graph::find_list(lists, &class.list))
                        .and_then(|class| class_spell_level(class, index));
                    selected.or_else(|| {
                        sheet
                            .classes
                            .iter()
                            .filter_map(|class| crate::graph::find_list(lists, &class.list))
                            .filter_map(|class| class_spell_level(class, index))
                            .min()
                    })
                });
                if selected == BOOK && level.is_some() {
                    level
                } else {
                    class_level.or_else(|| {
                        lists
                            .classes
                            .iter()
                            .filter_map(|class| class_spell_level(class, index))
                            .min()
                    })
                }
            });
            spell_meta(lists, id, level)
        })
    };
    let current_row = move || match pick.get_value().purpose {
        Purpose::Row {
            number,
            row: Some(key),
            ..
        } => page.sheet.with(|sheet| {
            let worksheet = sheet.as_ref()?;
            let row = worksheet
                .level(number)?
                .rows
                .iter()
                .find(|r| r.key == key)?
                .clone();
            Some((
                number,
                worksheet.class_is_individual(row.class_id, number),
                row,
            ))
        }),
        _ => None,
    };
    view! {
        <div class="worksheet-picker">
            <FilterField label="Find a spell" value=Signal::derive(move || query.get())
                change=Callback::new(move |value| { query.set(value); limit.set(PAGE_SIZE); }) />
            <ChoiceMenu group_classes=true label="Spell list" options=Signal::derive(move || spell_lists(page, book_available(), level))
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
        <p class="worksheet-muted" role="status">{move || {
            if lists_loading() {
                "Loading spell lists…".to_owned()
            } else {
                matches.with(|matches| crate::fmt::pluralize(matches.len(), "spell", "spells"))
            }
        }}</p>
        <Show when=move || !lists_loading() && matches.with(Vec::is_empty)>
            <p class="worksheet-muted">"No matching spells. Try another name or spell list."</p>
            <Show when=move || !scope.with(String::is_empty) && current_row().is_some_and(|(_, _, row)|
                matches!(row.notes.kind, SlotKind::Domain | SlotKind::School))>
                <p class="worksheet-muted">"A domain or school can add spells that are not on this list."</p>
                <button type="button" class="btn" on:click=move |_| {
                    scope.set(String::new());
                    limit.set(PAGE_SIZE);
                    // This button leaves the page. The list it changed takes the focus.
                    if let Some(trigger) = body_scroll()
                        .and_then(|body| body.query_selector(".worksheet-choice-trigger").ok().flatten())
                        .and_then(|trigger| trigger.dyn_into::<web_sys::HtmlElement>().ok())
                    {
                        let _ = trigger.focus();
                    }
                }>"Search all spells"</button>
            </Show>
        </Show>
        <ul class="worksheet-rows">
            <SpellRows rows=Signal::derive(move || matches.with(|indices| scoped.with(|rows| {
                indices.iter().take(limit.get()).filter_map(|&index| rows.get(index))
                    .map(|row| row.id.clone()).collect::<Vec<_>>()
            })))
                render=Callback::new(move |spell: EntryId| {
                    let title = page.title(&spell);
                    let name = title.clone();
                    let dom_id = format!("{RESULT_ID}{spell}");
                    let facts_id = format!("{dom_id}-facts");
                    let description = facts_id.clone();
                    let facts = Memo::new({
                        let spell = spell.clone();
                        move |_| {
                            let (mut meta, gist) = metadata(&spell);
                            if recorded.with(|recorded| recorded.contains(&spell)) {
                                if !meta.is_empty() {
                                    meta.push_str(" · ");
                                }
                                meta.push_str("In spellbook");
                            }
                            (meta, gist)
                        }
                    });
                    view! {
                        <li><button class="quick-search-row worksheet-result" id=dom_id type="button" aria-label=name aria-describedby=description
                            on:click=move |_| {
                                let mut pick = pick.get_value();
                                pick.query = query.get_untracked();
                                pick.scope = scope.get_untracked();
                                pick.focus = Some(spell.clone());
                                pick.limit = limit.get_untracked();
                                pick.scroll = body_scroll().map_or(0, |body| body.scroll_top());
                                page.open(Screen::Review(pick, spell.clone()));
                            }>{title}
                                <SpellFacts id=facts_id facts />
                            </button>
                        </li>
                    }.into_fresh()
                })
            />
        </ul>
        <Show when=move || matches.with(|rows| rows.len() > limit.get())>
            <button class="btn" on:click=move |_| limit.update(|limit| *limit += PAGE_SIZE)>"Show more spells"</button>
        </Show>
    }
}

#[component]
pub(super) fn Review(page: Page, pick: Pick, spell: EntryId) -> impl IntoView {
    // `same` is the reason why the action would change nothing.
    let (action, change, spent, same) = match pick.purpose {
        Purpose::Book => (
            "Record spell",
            Some(Change::Record(spell.clone())),
            false,
            page.sheet
                .with_untracked(|sheet| {
                    sheet
                        .iter()
                        .flat_map(|sheet| &sheet.book)
                        .any(|id| page.canonical(id) == spell)
                })
                .then_some("This spell is already in your spellbook."),
        ),
        Purpose::Conversion(_) => ("Use for conversion", None, false, None),
        Purpose::Row {
            class_id,
            number,
            row: None,
        } => (
            "Add spell",
            Some(Change::AddRow {
                class_id,
                number,
                spell: Some(spell.clone()),
                kind: SlotKind::Standard,
            }),
            false,
            None,
        ),
        Purpose::Row {
            number,
            row: Some(key),
            ..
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
                assigned
                    .is_some_and(|id| page.canonical(id) == spell)
                    .then_some(
                        "This spell is already in this slot. Choose a different spell to swap.",
                    ),
            )
        }
    };
    let spell_for_commit = spell.clone();
    let back = pick.clone();
    let focus = match pick.purpose {
        Purpose::Row { row: Some(key), .. } => Some(read_id(key)),
        Purpose::Book => Some("worksheet-record-spell".into()),
        _ => None,
    };
    view! {
        {spent.then(|| view! { <p class="notice">"This slot will stay expended."</p> })}
        {same.map(|reason| view! { <p id="worksheet-swap-reason" class="worksheet-muted">{reason}</p> })}
        <div class="worksheet-tools">
            <button class="btn" on:click=move |_| page.open(Screen::Pick(back.clone()))>"Back to results"</button>
            <button class="btn btn-primary" disabled=move || same.is_some() || page.session.busy.get()
                aria-describedby=same.map(|_| "worksheet-swap-reason") on:click=move |_| {
                if let Some(change) = &change {
                    let undo = matches!(change, Change::Assign(..));
                    let _ = page.try_change(change.clone(), format!("{} saved.", page.title(&spell_for_commit)), focus.clone(), undo);
                } else if let Purpose::Conversion(draft) = &pick.purpose {
                    page.open(Screen::Conversion(Conversion {
                        spell: spell_for_commit.clone(),
                        ..draft.clone().unwrap_or_else(|| Conversion {
                            key: 0,
                            minimum: page.lists.with_untracked(|lists| {
                                let Some(lists) = lists.as_deref() else { return 1; };
                                page.sheet.with_untracked(|sheet| conversion_minimum(
                                    lists,
                                    &spell_for_commit,
                                    std::iter::once(pick.scope.as_str())
                                        .chain(sheet.iter().flat_map(|sheet| sheet.classes.iter().map(|class| class.list.as_str()))),
                                ))
                            }),
                            source: String::new(),
                            conditions: String::new(),
                            spell: spell_for_commit.clone(),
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
            }><span>"Open spell page"</span>{icons::chevron_right("worksheet-link-icon")}</a>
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
                    <details class="worksheet-spell-lists">
                        <summary>{icons::chevron_right("disclosure-chevron")}<span>"School and spell lists"</span></summary>
                        <p>{school}</p><p>{ranks}</p>
                    </details>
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
    #[allow(clippy::too_many_arguments)]
    fn filter_picker_spells(
        lists: Option<&SpellLists>,
        fallback: impl FnOnce() -> Vec<(EntryId, String)>,
        active: impl Fn(&EntryId) -> bool,
        scope: &str,
        default_list: &str,
        level: Option<u8>,
        book: &BTreeSet<EntryId>,
        excluded: &BTreeSet<EntryId>,
        query: &str,
    ) -> Vec<(EntryId, String)> {
        let needle = normalize(query);
        scoped_spells(
            lists,
            fallback,
            active,
            scope,
            default_list,
            level,
            book,
            excluded,
        )
        .into_iter()
        .filter(|row| row.folded.contains(&needle))
        .map(|row| (row.id, row.title))
        .collect()
    }

    use super::*;
    use crate::spellcasting::Style;
    use cast_iron_schema::{SpellListClass, SpellListLevel, SpellListSpell};

    fn spell_id(slug: &str) -> EntryId {
        EntryId::parse(format!("ref/spell/{slug}")).unwrap()
    }

    #[test]
    fn conversion_minimum_uses_class_rank_and_supports_overrides() {
        let lists = sample_lists();
        let spell = spell_id("lesser-restoration");
        assert_eq!(conversion_minimum(&lists, &spell, ["Cleric", "Paladin"]), 2);
        assert_eq!(conversion_minimum(&lists, &spell, ["Paladin", "Cleric"]), 1);
        assert_eq!(
            conversion_minimum(&lists, &spell_id("fireball"), ["Cleric"]),
            3
        );
        assert_eq!(
            conversion_minimum(&lists, &spell_id("light"), ["Cleric"]),
            1
        );
        assert_eq!(
            conversion_minimum(&lists, &spell_id("missing"), ["Cleric"]),
            1
        );
    }

    fn sample_lists() -> SpellLists {
        // 0: Bless (Cleric 1, Paladin 1)
        // 1: Command (Cleric 1)
        // 2: Dispel Magic (Cleric 3, Paladin 3, Wizard 3)
        // 3: Fireball (Wizard 3)
        // 4: Hold Person (Cleric 2, Wizard 3)
        // 5: Invisibility (Wizard 2)
        // 6: Lesser Restoration (Cleric 2, Paladin 1)
        // 7: Magic Missile (Wizard 1)
        // 8: Light (Cleric 0, Wizard 0)
        SpellLists {
            spells: vec![
                SpellListSpell(spell_id("bless"), "Bless".into()),
                SpellListSpell(spell_id("command"), "Command".into()),
                SpellListSpell(spell_id("dispel-magic"), "Dispel Magic".into()),
                SpellListSpell(spell_id("fireball"), "Fireball".into()),
                SpellListSpell(spell_id("hold-person"), "Hold Person".into()),
                SpellListSpell(spell_id("invisibility"), "Invisibility".into()),
                SpellListSpell(spell_id("lesser-restoration"), "Lesser Restoration".into()),
                SpellListSpell(spell_id("magic-missile"), "Magic Missile".into()),
                SpellListSpell(spell_id("light"), "Light".into()),
            ],
            classes: vec![
                SpellListClass {
                    name: "Cleric".into(),
                    class: None,
                    levels: vec![
                        SpellListLevel {
                            level: 0,
                            spells: vec![8],
                        },
                        SpellListLevel {
                            level: 1,
                            spells: vec![0, 1],
                        },
                        SpellListLevel {
                            level: 2,
                            spells: vec![4, 6],
                        },
                        SpellListLevel {
                            level: 3,
                            spells: vec![2],
                        },
                    ],
                },
                SpellListClass {
                    name: "Paladin".into(),
                    class: None,
                    levels: vec![
                        SpellListLevel {
                            level: 1,
                            spells: vec![0, 6],
                        },
                        SpellListLevel {
                            level: 3,
                            spells: vec![2],
                        },
                    ],
                },
                SpellListClass {
                    name: "Wizard".into(),
                    class: None,
                    levels: vec![
                        SpellListLevel {
                            level: 0,
                            spells: vec![8],
                        },
                        SpellListLevel {
                            level: 1,
                            spells: vec![7],
                        },
                        SpellListLevel {
                            level: 2,
                            spells: vec![5],
                        },
                        SpellListLevel {
                            level: 3,
                            spells: vec![2, 3, 4],
                        },
                    ],
                },
            ],
            details: Vec::new(),
        }
    }

    fn titles(items: Vec<(EntryId, String)>) -> Vec<String> {
        items.into_iter().map(|(_, title)| title).collect()
    }

    #[test]
    fn class_scope_filters_by_slot_level_and_uses_selected_caster_level() {
        let lists = sample_lists();
        let cleric =
            Worksheet::new_simple(Style::Individual, "Cleric".into(), false, 1, 2, false).unwrap();
        let cid = cleric.primary_class().id;
        let cleric = cleric
            .apply(Change::AddLevel {
                class_id: cid,
                number: 2,
                capacity: 1,
                bonus: 0,
                specialty: None,
            })
            .unwrap()
            .apply(Change::AddLevel {
                class_id: cid,
                number: 3,
                capacity: 1,
                bonus: 0,
                specialty: None,
            })
            .unwrap();
        let pick_l1 = Pick::new(
            Purpose::Row {
                class_id: cid,
                number: 1,
                row: Some(cleric.level(1).unwrap().rows[0].key),
            },
            &cleric,
        );
        assert_eq!(pick_l1.scope, "Cleric");
        // Lesser Restoration is Paladin 1 / Cleric 2, so Cleric 1st-level picker excludes it.
        assert_eq!(
            titles(filter_picker_spells(
                Some(&lists),
                Vec::new,
                |_| true,
                &pick_l1.scope,
                &cleric.primary_class().list,
                Some(1),
                &BTreeSet::new(),
                &BTreeSet::new(),
                "",
            )),
            vec!["Bless", "Command"]
        );
        // On a Paladin worksheet, Lesser Restoration IS 1st-level.
        assert_eq!(
            titles(filter_picker_spells(
                Some(&lists),
                Vec::new,
                |_| true,
                "Paladin",
                "Paladin",
                Some(1),
                &BTreeSet::new(),
                &BTreeSet::new(),
                "",
            )),
            vec!["Bless", "Lesser Restoration"]
        );
        // Level 2 and level 3 pickers stay isolated to their levels.
        assert_eq!(
            titles(filter_picker_spells(
                Some(&lists),
                Vec::new,
                |_| true,
                "Cleric",
                &cleric.primary_class().list,
                Some(2),
                &BTreeSet::new(),
                &BTreeSet::new(),
                "",
            )),
            vec!["Hold Person", "Lesser Restoration"]
        );
        assert_eq!(
            titles(filter_picker_spells(
                Some(&lists),
                Vec::new,
                |_| true,
                "Cleric",
                &cleric.primary_class().list,
                Some(3),
                &BTreeSet::new(),
                &BTreeSet::new(),
                "",
            )),
            vec!["Dispel Magic"]
        );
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
                "Cleric",
                Some(2),
                &BTreeSet::new(),
                &BTreeSet::new(),
                "",
            )),
            vec![
                "Command",
                "Dispel Magic",
                "Hold Person",
                "Invisibility",
                "Lesser Restoration",
                "Light",
                "Magic Missile",
            ]
        );
        // Lower-level class scope keeps Cleric 0..=2 while still filtering inactive books.
        assert_eq!(
            titles(filter_picker_spells(
                Some(&lists),
                Vec::new,
                active,
                &format!("{LOWER}Cleric"),
                "Cleric",
                Some(2),
                &BTreeSet::new(),
                &BTreeSet::new(),
                "",
            )),
            vec!["Command", "Hold Person", "Lesser Restoration", "Light"]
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
                "Cleric",
                Some(1),
                &book,
                &BTreeSet::new(),
                "",
            )),
            vec!["Bless"]
        );
    }

    #[test]
    fn spellbook_default_scope_filters_by_slot_level_and_caster_list() {
        let lists = sample_lists();
        let wizard =
            Worksheet::new_simple(Style::Individual, "Wizard".into(), true, 1, 2, false).unwrap();
        let wid = wizard.primary_class().id;
        let mut wizard = wizard
            .apply(Change::AddLevel {
                class_id: wid,
                number: 2,
                capacity: 1,
                bonus: 0,
                specialty: None,
            })
            .unwrap()
            .apply(Change::AddLevel {
                class_id: wid,
                number: 3,
                capacity: 1,
                bonus: 0,
                specialty: None,
            })
            .unwrap();
        for slug in [
            "bless",
            "lesser-restoration",
            "magic-missile",
            "invisibility",
            "fireball",
        ] {
            wizard = wizard.apply(Change::Record(spell_id(slug))).unwrap();
        }
        let mut book = BTreeSet::new();
        book.extend(wizard.book.iter().cloned());

        let pick_l1 = Pick::new(
            Purpose::Row {
                class_id: wid,
                number: 1,
                row: Some(wizard.level(1).unwrap().rows[0].key),
            },
            &wizard,
        );
        assert_eq!(pick_l1.scope, BOOK);
        // Only Wizard 1st-level spells in the spellbook appear (excludes Invisibility/Fireball
        // and excludes Bless/Lesser Restoration which are 1st-level only for other classes).
        assert_eq!(
            titles(filter_picker_spells(
                Some(&lists),
                Vec::new,
                |_| true,
                &pick_l1.scope,
                &wizard.primary_class().list,
                Some(1),
                &book,
                &BTreeSet::new(),
                "",
            )),
            vec!["Magic Missile"]
        );
        assert_eq!(
            titles(filter_picker_spells(
                Some(&lists),
                Vec::new,
                |_| true,
                BOOK,
                &wizard.primary_class().list,
                Some(2),
                &book,
                &BTreeSet::new(),
                "",
            )),
            vec!["Invisibility"]
        );
        assert_eq!(
            titles(filter_picker_spells(
                Some(&lists),
                Vec::new,
                |_| true,
                BOOK,
                &wizard.primary_class().list,
                Some(3),
                &book,
                &BTreeSet::new(),
                "",
            )),
            vec!["Fireball"]
        );
        // With no default class list selected, My spellbook · 1st level keeps spells at level 1
        // on at least one class list and excludes 2nd/3rd-level-only spells.
        assert_eq!(
            titles(filter_picker_spells(
                Some(&lists),
                Vec::new,
                |_| true,
                BOOK,
                "",
                Some(1),
                &book,
                &BTreeSet::new(),
                "",
            )),
            vec!["Bless", "Lesser Restoration", "Magic Missile"]
        );
    }

    #[test]
    fn explicit_broader_overrides_return_higher_level_spells_and_unknown_lists_stay_empty() {
        let lists = sample_lists();
        let mut book = BTreeSet::new();
        for slug in ["magic-missile", "invisibility", "fireball", "bless"] {
            book.insert(spell_id(slug));
        }

        // Explicit "My spellbook · All levels" returns every spell in the book.
        assert_eq!(
            titles(filter_picker_spells(
                Some(&lists),
                Vec::new,
                |_| true,
                BOOK_ALL,
                "Wizard",
                Some(1),
                &book,
                &BTreeSet::new(),
                "",
            )),
            vec!["Bless", "Fireball", "Invisibility", "Magic Missile"]
        );

        // Explicit "All spells" returns every spell across classes and levels.
        assert_eq!(
            titles(filter_picker_spells(
                Some(&lists),
                Vec::new,
                |_| true,
                "",
                "Wizard",
                Some(1),
                &book,
                &BTreeSet::new(),
                "",
            ))
            .len(),
            lists.spells.len()
        );

        // Case-insensitive matching works, while an unknown class returns nothing.
        assert_eq!(
            titles(filter_picker_spells(
                Some(&lists),
                Vec::new,
                |_| true,
                "cleric",
                "cleric",
                Some(1),
                &BTreeSet::new(),
                &BTreeSet::new(),
                "",
            )),
            vec!["Bless", "Command"]
        );
        assert!(
            filter_picker_spells(
                Some(&lists),
                Vec::new,
                |_| true,
                "UnknownClass",
                "UnknownClass",
                Some(1),
                &book,
                &BTreeSet::new(),
                "",
            )
            .is_empty()
        );
        assert!(
            filter_picker_spells(
                Some(&lists),
                Vec::new,
                |_| true,
                BOOK,
                "UnknownClass",
                Some(1),
                &book,
                &BTreeSet::new(),
                "",
            )
            .is_empty()
        );
    }

    /// A phone types a curly apostrophe, and the library prints a straight one (#975).
    #[test]
    fn the_picker_finds_a_name_with_either_apostrophe_or_none() {
        let id = EntryId::parse("ref/spell/bulls-strength").unwrap();
        for query in ["bull's str", "bull\u{2019}s str", "bulls str"] {
            let found = filter_picker_spells(
                None,
                || vec![(id.clone(), "Bull's Strength".to_owned())],
                |_| true,
                "",
                "",
                None,
                &BTreeSet::new(),
                &BTreeSet::new(),
                query,
            );
            assert_eq!(found.len(), 1, "{query}");
        }
    }
}
