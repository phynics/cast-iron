//! Spell lists: every class with its levels (the hub), and the list of one class, whole or by
//! level. The data is `lists.json`, an index of `SpellFields::levels`.

use crate::app::use_app;
use crate::density;
use crate::fmt;
use crate::graph::{ListedSpell, filter_list, find_list, level_counts, list_schools, list_total};
use crate::library::{Library, LibraryError, use_library};
use crate::route::{Route, push, returns_to_place, use_route};
use crate::spell_row;
use crate::views::categories;
use crate::views::crumbs::{Crumb, Crumbs};
use crate::views::filter_menu::{
    FilterMenuButton, MenuState, MultiFilterMenuPanel, MultiOption, multi_trigger_text,
};
use crate::views::fresh::IntoFresh as _;
use crate::views::icons;
use crate::views::name_filter::{FILTER_BY_NAME, name_field};
use crate::views::util::{Shared, drawn_in_frames, local_resource, set_title};
use cast_iron_schema::{EntryId, EntryKind, SpellListClass, SpellListDetail, SpellLists};
use leptos::prelude::*;
use leptos::task::spawn_local;

/// The classes that most players look for, in the order that the picker lists them. Names
/// compare without regard to case.
pub(super) const COMMON_CLASSES: [&str; 7] = [
    "wizard", "sorcerer", "cleric", "druid", "bard", "ranger", "paladin",
];

/// The class picker's two groups: the common classes that the library lists, in
/// [`COMMON_CLASSES`] order, then every other list by name.
pub fn picker_groups(lists: &SpellLists) -> (Vec<&SpellListClass>, Vec<&SpellListClass>) {
    let common: Vec<&SpellListClass> = COMMON_CLASSES
        .iter()
        .filter_map(|name| {
            lists
                .classes
                .iter()
                .find(|l| l.name.to_lowercase() == *name)
        })
        .collect();
    let mut rest: Vec<&SpellListClass> = lists
        .classes
        .iter()
        .filter(|l| !COMMON_CLASSES.contains(&l.name.to_lowercase().as_str()))
        .collect();
    cast_iron_sort::sort_by_key(&mut rest, |l| l.name.to_lowercase());
    (common, rest)
}

/// `evocation` as `Evocation`.
fn school_label(school: &str) -> String {
    let mut chars = school.chars();
    chars
        .next()
        .map(|c| c.to_uppercase().chain(chars).collect())
        .unwrap_or_default()
}

/// `1 spell` or `22 spells`.
pub fn spells_noun(n: usize) -> String {
    fmt::pluralize(n, "spell", "spells")
}

fn level_label(level: u8) -> String {
    fmt::spell_level(level)
}

/// The compact text inside a level-number tab on a spell page: `Cantrips`, or the numeral.
fn level_tab(level: u8) -> String {
    if level == 0 {
        fmt::spell_level(level)
    } else {
        level.to_string()
    }
}

/// The heading and document title of a class list: `Wizard spells`, `Wizard cantrips` for level
/// 0, `Wizard spells, level 5` otherwise.
fn list_heading(name: &str, level: Option<u8>) -> String {
    match level {
        Some(0) => format!("{name} cantrips"),
        Some(level) => format!("{name} spells, level {level}"),
        None => format!("{name} spells"),
    }
}

fn missing_lists() -> impl IntoView {
    view! {
        <p class="notice">
            "This library has no spell lists. It was installed before they existed. "
            "Open Settings and check for a library update."
        </p>
        <p><a href=Route::Settings.href()>"Open Settings"</a></p>
    }
}

fn load_failed(error: &LibraryError) -> impl IntoView + use<> {
    view! {
        <p class="error" role="alert">{error.to_string()}</p>
        <p><a href=Route::Settings.href()>"Open Settings"</a></p>
    }
}

fn spell_crumbs(last: Option<(&'static str, Route)>) -> impl IntoView {
    let mut items = vec![Crumb::new("Spells", Route::browse_kind(EntryKind::Spell))];
    items.extend(last.map(|(label, route)| Crumb::new(label, route)));
    view! { <Crumbs items /> }
}

fn class_jump(list: &SpellListClass) -> impl IntoView + use<> {
    let href = Route::spell_list(list.name.clone(), None).href();
    let total = list_total(list);
    let label = format!("{} spells, {}", list.name, spells_noun(total));
    view! {
        <li>
            <a class="jump class-jump" href=href aria-label=label>
                <span>{list.name.clone()}</span>
                <small class="muted">{fmt::count(total)}</small>
            </a>
        </li>
    }
}

/// `#/spells`: the way into every spell list. A list page's head: the crumb, the title and the
/// count line, then the class picker. The picker's classes are navigation, not a filter, so the
/// page has no filter row; a school is chosen on a list, or on the Spells page.
#[component]
pub fn SpellsHub() -> impl IntoView {
    set_title("Spell lists");
    let library = use_library();
    let lists = {
        let library = library.clone();
        let revision = library.selection_revision();
        local_resource(async move {
            let _ = revision.get();
            library.discovery().spell_lists().await
        })
    };
    let body = {
        move || {
            lists.with(|state| match state {
                None => {
                    view! { <p class="muted list-count" role="status" aria-live="polite">"Loading spell lists…"</p> }.into_fresh()
                }
                Some(Err(error)) => load_failed(error).into_fresh(),
                Some(Ok(None)) => missing_lists().into_fresh(),
                Some(Ok(Some(lists))) => {
                    let (common, rest) = picker_groups(lists);
                    let common_jumps = common.iter().map(|l| class_jump(l)).collect_view();
                    let rest_jumps = rest.iter().map(|l| class_jump(l)).collect_view();
                    let more = (!rest.is_empty()).then(|| {
                        view! {
                            <h3 id="other-classes" class="sub-head">"More classes"</h3>
                            <ul class="jump-list class-picker" aria-labelledby="other-classes">
                                {rest_jumps}
                            </ul>
                        }
                    });
                    view! {
                        <p class="muted list-count" role="status" aria-live="polite">
                            {fmt::pluralize(lists.classes.len(), "spell list", "spell lists")}
                        </p>
                        <section aria-labelledby="class-lists">
                            <h2 id="class-lists" class="sub-head">"Choose a class"</h2>
                            <ul class="jump-list class-picker" aria-labelledby="class-lists">
                                {common_jumps}
                            </ul>
                            {more}
                        </section>
                    }
                    .into_fresh()
                }
            })
        }
    };
    view! {
        <div class="wide list-page">
            {spell_crumbs(None)}
            <h1 tabindex="-1">"Spell lists"</h1>
            {body}
        </div>
    }
}

/// `#/spells/<class>` and `#/spells/<class>/<level>`, with the schools of the query.
#[component]
pub fn SpellListView(class: String, level: Option<u8>) -> impl IntoView {
    let library = use_library();
    set_title(&list_heading(&class, level));
    let lists = {
        let library = library.clone();
        let revision = library.selection_revision();
        local_resource(async move {
            let _ = revision.get();
            library.discovery().spell_lists().await
        })
    };
    move || {
        let (class, library) = (class.clone(), library.clone());
        lists.with(|state| match state {
            None => view! {
                <div class="wide list-page">
                    {spell_crumbs(None)}
                    <h1 tabindex="-1">{format!("{class} spells")}</h1>
                    <p class="muted list-count" role="status" aria-live="polite">"Loading spell list…"</p>
                </div>
            }
            .into_fresh(),
            Some(Err(error)) => view! {
                <div class="wide list-page">{spell_crumbs(None)}<h1 tabindex="-1">"Spell list"</h1>{load_failed(error)}</div>
            }
            .into_fresh(),
            Some(Ok(None)) => view! {
                <div class="wide list-page">{spell_crumbs(None)}<h1 tabindex="-1">"Spell list"</h1>{missing_lists()}</div>
            }
            .into_fresh(),
            Some(Ok(Some(lists))) => {
                view! { <ListPage lists=Shared::from_rc(lists.clone()) class level library /> }.into_fresh()
            }
        })
    }
}

/// True when `next` is the list that `previous` already shows, with other schools chosen. The
/// frame then leaves scroll and focus alone: the reader is looking at it.
pub fn same_spell_list(previous: &Route, next: &Route) -> bool {
    matches!(
        (previous, next),
        (
            Route::SpellList { class: a, level: la, .. },
            Route::SpellList { class: b, level: lb, .. },
        ) if a == b && la == lb
    )
}

/// One row of a list. A text that the spell does not have is empty and leaves no element.
#[derive(Debug, Default, PartialEq)]
struct RowText {
    school: String,
    /// The school where the row has little room, when a shorter name exists.
    school_short: String,
    /// Only an unusual casting time.
    cast: String,
    save: String,
    gist: String,
    book: String,
}

impl RowText {
    fn new(detail: Option<&SpellListDetail>, book: Option<&str>) -> Self {
        let mut text = Self {
            book: book.unwrap_or_default().to_string(),
            ..Self::default()
        };
        if let Some(d) = detail {
            text.school = school_label(&d.school);
            text.school_short = school_label(spell_row::school_short(&d.school));
            text.cast = spell_row::casting_time(&d.casting_time);
            text.save = spell_row::saving_throw(&d.saving_throw);
            text.gist = d.gist.clone();
        }
        text
    }
}

/// A part of a row, followed by a space, so that two parts never read as one word.
fn part(class: &'static str, text: String) -> Option<impl IntoView> {
    (!text.is_empty()).then(|| view! { <span class=class>{text}</span>" " })
}

/// How many rows one frame adds. A whole list has more than a thousand, and an older phone needs
/// seconds for them.
const ROWS_PER_FRAME: usize = 40;

/// A part of the list that is put on the page when it is its turn.
fn once_drawn(drawn: RwSignal<usize>, at: usize, part: AnyView) -> impl IntoView {
    let on = Memo::new(move |_| drawn.get() > at);
    let part = StoredValue::new_local(Some(part));
    move || {
        let taken = on.get().then(|| part.try_update_value(Option::take));
        taken.flatten().flatten()
    }
}

/// One row. The link wraps the name only, so its accessible name stays the title; a stretched
/// overlay makes the whole row the tap target. The markup has the reading order: name, save, school,
/// book, summary. The stylesheet gives each layout its order and draws the dots.
///
/// A phone draws two texts a second time, hidden from a screen reader: the short school, and the save,
/// which floats at the end of the summary and so has to stand inside it.
fn spell_row(library: &Library, spell: ListedSpell<'_>) -> impl IntoView + use<> {
    let source = library
        .entry_row_book(spell.id)
        .and_then(|id| library.source(id).cloned());
    let row = RowText::new(spell.detail, source.as_ref().map(|s| s.title.as_str()));
    let save_end = (!row.save.is_empty()).then(
        || view! { <span class="spell-save-end" aria-hidden="true">{row.save.clone()}</span> },
    );
    view! {
        <li class="spell-row">
            <div class="spell-row-head">
                <a class="spell-name" href=Route::entry(spell.id.clone()).href()>{spell.title.to_string()}</a>
                " "
                {part("spell-save", row.save)}
                <span class="spell-tags">
                    {(!row.school.is_empty()).then(|| view! {
                        <span class="tag spell-school">{row.school}</span>
                        <span class="spell-school-short" aria-hidden="true">{row.school_short}</span>
                        " "
                    })}
                    {part("spell-book", row.book)}
                </span>
            </div>
            <p class="spell-row-meta">
                <span class="spell-flow">
                    <span class="spell-lead">
                        {save_end}
                        {part("spell-cast", row.cast)}
                        {part("spell-gist", row.gist)}
                    </span>
                </span>
            </p>
        </li>
    }
}

/// The row of a mythic version, below its spell (#1168): its name, its book and its line. The drawing
/// rules of a spell row hold for it; `web/styles.css` sets it in. A Compact row is the name alone.
fn mythic_row(library: &Library, id: &EntryId, line: &str) -> Option<impl IntoView + use<>> {
    let stub = library.stub(id)?;
    let book = library
        .row_book(stub)
        .and_then(|id| library.source(id))
        .map(|source| source.title.clone())
        .unwrap_or_default();
    Some(view! {
        <li class="spell-row mythic-row">
            <div class="spell-row-head">
                <a class="spell-name" href=Route::entry(id.clone()).href()>{stub.title.clone()}</a>
                " "
                <span class="spell-tags">{part("spell-book", book)}</span>
            </div>
            {(!line.is_empty()).then(|| view! {
                <p class="spell-row-meta">
                    <span class="spell-flow">
                        <span class="spell-lead">{part("spell-gist", line.to_string())}</span>
                    </span>
                </p>
            })}
        </li>
    })
}

/// The Compact / Expanded choice, as one quiet text button: a `.text-btn` named for the layout that a
/// press switches to. The state lives in the app context, so Settings and every spell list show
/// the same choice. The button is a plain button with a changing name, not a pressed toggle,
/// because its name already states the action; `said` is the live line that names the layout
/// that is now shown, which the new name of the button does not.
fn density_toggle(said: RwSignal<&'static str>) -> impl IntoView {
    let app = use_app();
    view! {
        <li class="lvl-density">
            <button
                type="button"
                class="text-btn"
                on:click=move |_| {
                    let next = app.density.get_untracked().other();
                    app.density.set(next);
                    said.set(next.rows_label());
                    spawn_local(density::set(next));
                }
            >
                {move || app.density.get().other().rows_label()}
            </button>
        </li>
    }
}

/// The count line of a list: `199 spells`, `1 cantrip`, or `12 of 199 spells` once a school or the
/// name filter narrows it. `total` is what the page lists with nothing chosen.
fn count_line(level: Option<u8>, shown: usize, total: usize, narrowed: bool) -> String {
    let noun = |n: usize| {
        if level == Some(0) {
            fmt::pluralize(n, "cantrip", "cantrips")
        } else {
            spells_noun(n)
        }
    };
    if narrowed {
        format!("{} of {}", fmt::count(shown), noun(total))
    } else {
        noun(total)
    }
}

#[component]
fn ListPage(
    lists: Shared<SpellLists>,
    class: String,
    level: Option<u8>,
    library: Library,
) -> impl IntoView {
    let app = use_app();
    let Some(list) = find_list(&lists, &class) else {
        return view! {
            <div class="wide list-page">
                {spell_crumbs(Some(("Spell lists", Route::Spells)))}
                <h1 tabindex="-1">"No such spell list"</h1>
                <p>{format!("No spell is listed for the class {class:?} in this library.")}</p>
                <p><a href=Route::Spells.href()>"See all spell lists"</a></p>
            </div>
        }
        .into_fresh();
    };
    // The schools and the name are the route's: a school is one more history entry and the name
    // replaces the current one, and this page reads both without being rebuilt.
    let route = use_route();
    let schools = Memo::new(move |_| match route.get() {
        Route::SpellList { schools, .. } => schools,
        _ => Vec::new(),
    });
    let filter = Memo::new(move |_| match route.get() {
        Route::SpellList { name, .. } => name,
        _ => String::new(),
    });
    let name = list.name.clone();
    let counts = level_counts(list);
    let known_level = level.is_none_or(|l| counts.iter().any(|(c, _)| *c == l));
    let class_href = list
        .class
        .as_ref()
        .map(|id| Route::entry(id.clone()).href());
    // What the page lists with nothing chosen: the whole list, or its one level.
    let total = match level {
        Some(wanted) => counts
            .iter()
            .find(|(l, _)| *l == wanted)
            .map_or(0, |(_, n)| *n),
        None => list_total(list),
    };
    let route_class = class.clone();
    let route_with = {
        let route_class = route_class.clone();
        move |schools: Vec<String>, name: String| Route::SpellList {
            class: route_class.clone(),
            level,
            schools,
            name,
        }
    };

    let said = RwSignal::new("");
    let level_links = {
        let all_href = {
            let route_class = route_class.clone();
            move || {
                Route::SpellList {
                    class: route_class.clone(),
                    level: None,
                    schools: schools.get(),
                    name: filter.get(),
                }
                .href()
            }
        };
        let items = counts
            .iter()
            .map(|&(l, n)| {
                let route_class = route_class.clone();
                let href = move || {
                    Route::SpellList {
                        class: route_class.clone(),
                        level: Some(l),
                        schools: schools.get(),
                        name: filter.get(),
                    }
                    .href()
                };
                let label = format!("{}, {}", level_label(l), spells_noun(n));
                view! {
                    <li>
                        <a class="lvl" href=href aria-label=label
                            aria-current=(level == Some(l)).then_some("page")>
                            <span class="lvl-n">{level_tab(l)}</span>
                            <span class="lvl-count">{fmt::count(n)}</span>
                        </a>
                    </li>
                }
            })
            .collect_view();
        view! {
            <nav class="level-nav" aria-label=format!("{name} spell levels")>
                <a class="jump level-all" href=all_href aria-current=level.is_none().then_some("page")>
                    "All levels"
                </a>
                <ol class="lvls">{items}{density_toggle(said)}</ol>
            </nav>
        }
    };

    let heading = list_heading(&name, level);
    let lists_for_body = lists.clone();
    let list_name = name.clone();
    let library_for_body = library.clone();
    let body = move || {
        let Some(list) = find_list(&lists_for_body, &list_name) else {
            return ().into_any();
        };
        let chosen = schools.get();
        let groups = filter_list(&lists_for_body, list, level, &filter.get(), &chosen);
        if groups.is_empty() {
            let text = filter.get();
            let narrowed = !chosen.is_empty();
            // A level page names its own category: a list of cantrips has no "spells" on it.
            let empty_level = if level == Some(0) {
                "No cantrips on this list.".to_string()
            } else {
                "No spells at this level.".to_string()
            };
            let noun = if level == Some(0) { "cantrip" } else { "spell" };
            return view! {
                <p class="empty" role="status">
                    {if text.trim().is_empty() && !narrowed {
                        empty_level
                    } else if text.trim().is_empty() {
                        format!("No {noun} on this list is in the chosen schools.")
                    } else {
                        format!("No {noun} on this list matches {:?}.", text.trim())
                    }}
                </p>
            }
            .into_any();
        }
        let all: usize = groups.iter().map(|(_, spells)| spells.len()).sum();
        let drawn = drawn_in_frames(all.div_ceil(ROWS_PER_FRAME), returns_to_place());
        let mut before = 0;
        let sections = groups
            .into_iter()
            .map(|(l, spells)| {
                let n = spells.len();
                // The first rows of a level belong to the same part as the last ones of the level
                // before it, so a list that is short after a filter is drawn at once.
                let first = before / ROWS_PER_FRAME;
                let same_part = n.min(ROWS_PER_FRAME - before % ROWS_PER_FRAME);
                before += n;
                let (start, rest) = spells.split_at(same_part);
                let items = std::iter::once(start)
                    .chain(rest.chunks(ROWS_PER_FRAME))
                    .zip(first..)
                    .map(|(spells, at)| {
                        let rows = spells
                            .iter()
                            .map(|&spell| {
                                let mythic = spell
                                    .mythic
                                    .iter()
                                    .map(|(_, id, line)| mythic_row(&library_for_body, id, line))
                                    .collect_view();
                                (spell_row(&library_for_body, spell), mythic)
                            })
                            .collect_view();
                        once_drawn(drawn, at, rows.into_any())
                    })
                    .collect_view();
                let head = level.is_none().then(|| {
                    // A level link keeps the chosen schools, like the level bar's links.
                    let href = Route::SpellList {
                        class: list_name.clone(),
                        level: Some(l),
                        schools: chosen.clone(),
                        name: filter.get(),
                    }
                    .href();
                    view! {
                        <h2 class="level-head">
                            <a href=href>{level_label(l)}</a>
                            <span class="muted">{spells_noun(n)}</span>
                        </h2>
                    }
                });
                let section = view! {
                    <section class="level-group" data-level=l>
                        {head}
                        <ul class="spell-rows">{items}</ul>
                    </section>
                };
                once_drawn(drawn, first, section.into_any())
            })
            .collect_view();
        // `data-density` is the reader's choice of row layout: "wide" (the Expanded rows) has at most three
        // lines, "compact" two, and one where the list is wide. The CSS under each value selects the layout.
        // The note says what a row without a casting time means. A Compact row has no save, which a
        // screen reader hears from the same note.
        let note = (!lists_for_body.details.is_empty()).then(|| {
            view! {
                <p class="muted list-note">
                    "Casting time is 1 standard action unless shown."
                    <span class="sr-only spell-save-note">" Expanded rows also show the saving throw."</span>
                </p>
            }
        });
        view! {
            <div class="spell-list" data-density=move || app.density.get().slug()>{note}{sections}</div>
        }
        .into_any()
    };

    // The count line follows the page: what the list shows now, out of what it holds.
    let shown = {
        let (lists, list_name) = (lists.clone(), name.clone());
        Memo::new(move |_| {
            find_list(&lists, &list_name).map_or(0, |list| {
                filter_list(&lists, list, level, &filter.get(), &schools.get())
                    .iter()
                    .map(|(_, spells)| spells.len())
                    .sum()
            })
        })
    };
    let name_filter =
        name_field(
            FILTER_BY_NAME.to_string(),
            filter.into(),
            |route, name| match route {
                Route::SpellList {
                    class,
                    level,
                    schools,
                    ..
                } => Some(Route::SpellList {
                    class,
                    level,
                    schools,
                    name,
                }),
                _ => None,
            },
        );
    let show_all_href = route_with(Vec::new(), String::new()).href();
    let count_view = move || {
        let narrowed = schools.with(|s| !s.is_empty()) || !filter.with(|f| f.trim().is_empty());
        let show_all = narrowed.then(|| {
            view! {
                " · "
                <a class="count-action" href=show_all_href.clone()
                    aria-label=if level == Some(0) { "Show all cantrips" } else { "Show all spells" }>
                    "Show all"
                </a>
            }
        });
        view! { {count_line(level, shown.get(), total, narrowed)}{show_all} }
    };

    // Counts follow the page: on a level page they are that level's. A school that is chosen
    // stays listed, with its count, so it can be cleared.
    let mut school_counts = list_schools(&lists, list, level);
    for chosen in schools.get_untracked() {
        if !school_counts.iter().any(|(s, _)| *s == chosen) {
            school_counts.push((chosen, 0));
        }
    }
    cast_iron_sort::sort(&mut school_counts);
    let options: Vec<MultiOption> = school_counts
        .into_iter()
        .map(|(value, count)| MultiOption {
            label: school_label(&value),
            value,
            count,
        })
        .collect();
    let school_menu = (options.len() > 1).then(|| {
        let spec = categories::SCHOOL_MENU;
        let state = MenuState::new();
        let labels: Vec<(String, String)> = options
            .iter()
            .map(|o| (o.value.clone(), o.label.clone()))
            .collect();
        let text = Signal::derive(move || {
            let chosen = schools.get();
            let names: Vec<String> = chosen
                .iter()
                .map(|value| {
                    labels
                        .iter()
                        .find(|(v, _)| v.eq_ignore_ascii_case(value))
                        .map_or_else(|| school_label(value), |(_, label)| label.clone())
                })
                .collect();
            Some(multi_trigger_text(&spec, &names))
        });
        let narrowed = Signal::derive(move || schools.with(|s| !s.is_empty()));
        let chosen = Signal::derive(move || schools.get());
        let on_change = {
            let route_with = route_with.clone();
            Callback::new(move |next: Vec<String>| {
                push(&route_with(next, filter.get_untracked()));
            })
        };
        let button = view! {
            <div class="filter-menu">
                <FilterMenuButton spec state text narrowed focus=false />
            </div>
        };
        // "All schools" keeps the name that is typed now.
        let all_href = Signal::derive({
            let route_with = route_with.clone();
            move || route_with(Vec::new(), filter.get()).href()
        });
        let panel = view! {
            <MultiFilterMenuPanel spec state options chosen all_href count_noun=("spell", "spells")
                on_change />
        };
        (button, panel)
    });
    let (school_button, school_panel) = match school_menu {
        Some((button, panel)) => (Some(button), Some(panel)),
        None => (None, None),
    };
    let class_page = class_href.map(|href| {
        view! {
            <a class="page-link" href=href aria-label=format!("{name} class page")>
                <span>"Class page"</span>
                {icons::chevron_right_large()}
            </a>
        }
    });
    let filter_row = (school_button.is_some() || class_page.is_some())
        .then(|| view! { <div class="filter-row">{school_button}{class_page}</div> });

    view! {
        <div class="wide list-page spell-list-page">
            {spell_crumbs(Some(("Spell lists", Route::Spells)))}
            <h1 tabindex="-1">{heading}</h1>
            <p class="muted list-count" role="status" aria-live="polite">{count_view}</p>
            {filter_row}
            {school_panel}
            {name_filter}
            {level_links}
            <p class="sr-only" role="status">{move || said.get()}</p>
            {(!known_level).then(|| view! {
                <p class="notice">
                    {match level {
                        Some(0) => format!("{name} has no cantrips. The levels it has are listed above."),
                        Some(l) => format!("{name} has no spells at level {l}. The levels it has are listed above."),
                        None => format!("{name} has no spells at this level. The levels it has are listed above."),
                    }}
                </p>
            })}
            {body}
        </div>
    }
    .into_fresh()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn list(name: &str, class: Option<&str>) -> SpellListClass {
        SpellListClass {
            name: name.into(),
            class: class.map(|c| EntryId::parse(c).unwrap()),
            levels: vec![],
        }
    }

    #[test]
    fn the_picker_leads_with_the_common_classes_in_their_own_order() {
        let lists = SpellLists {
            classes: ["Witch", "Wizard", "Hunter", "bard", "Cleric", "Arcanist"]
                .iter()
                .map(|n| list(n, None))
                .collect(),
            ..Default::default()
        };
        let (common, rest) = picker_groups(&lists);
        let names = |lists: &[&SpellListClass]| -> Vec<String> {
            lists.iter().map(|l| l.name.clone()).collect()
        };
        assert_eq!(names(&common), ["Wizard", "Cleric", "bard"]);
        assert_eq!(names(&rest), ["Arcanist", "Hunter", "Witch"]);
    }

    #[test]
    fn a_row_leaves_out_what_it_does_not_have() {
        let detail = SpellListDetail {
            school: "evocation".into(),
            casting_time: "1 standard action".into(),
            saving_throw: "Reflex half".into(),
            gist: "Fire leaps from your hand".into(),
        };
        let text = |[school, school_short, cast, save, gist, book]: [&str; 6]| RowText {
            school: school.into(),
            school_short: school_short.into(),
            cast: cast.into(),
            save: save.into(),
            gist: gist.into(),
            book: book.into(),
        };
        assert_eq!(
            RowText::new(Some(&detail), Some("Core Rulebook")),
            text([
                "Evocation",
                "Evoc.",
                "",
                "Reflex save, half",
                "Fire leaps from your hand",
                "Core Rulebook"
            ])
        );
        assert_eq!(
            RowText::new(None, Some("Core Rulebook")),
            text(["", "", "", "", "", "Core Rulebook"])
        );
        assert_eq!(RowText::new(None, None), RowText::default());
    }

    #[test]
    fn schools_read_with_a_capital() {
        assert_eq!(school_label("evocation"), "Evocation");
        assert_eq!(school_label(""), "");
    }

    #[test]
    fn counts_read_as_words() {
        assert_eq!(spells_noun(1), "1 spell");
        assert_eq!(spells_noun(0), "0 spells");
        assert_eq!(spells_noun(131), "131 spells");
    }

    #[test]
    fn level_zero_is_cantrips_in_headings_tabs_and_labels() {
        assert_eq!(level_label(0), "Cantrips");
        assert_eq!(level_label(5), "Level 5");
        assert_eq!(level_tab(0), "Cantrips");
        assert_eq!(level_tab(5), "5");
        // The heading names the page's own noun, and level 0 needs no "level" qualifier.
        assert_eq!(list_heading("Wizard", None), "Wizard spells");
        assert_eq!(list_heading("Wizard", Some(0)), "Wizard cantrips");
        assert_eq!(list_heading("Wizard", Some(5)), "Wizard spells, level 5");
    }
}
