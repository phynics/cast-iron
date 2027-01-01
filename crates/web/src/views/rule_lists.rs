//! The lists of rules that are categories of their own (#1168): the occult rituals by level and the
//! universal monster rules A to Z. The rows come from `rule-lists.json`, and each opens its entry.
//!
//! The page filters in place as a kind's list does ([`crate::views::live_list`]): the route holds the
//! choices and the name, and the page reads them without being rebuilt.

use crate::facets::facet_label;
use crate::fmt;
use crate::library::{Library, use_library};
use crate::list_filter::{FacetValue, RowFacets, needle};
use crate::route::{ListSort, Route, RuleListPage, use_route};
use crate::views::browse::focus_heading_later;
use crate::views::filter_menu::MenuSpec;
use crate::views::fresh::IntoFresh as _;
use crate::views::list_controls::{Controls, Filters, LIST_ID, TITLE_ID, controls_row};
use crate::views::live_list::{Facets, RouteWith};
use crate::views::name_filter::{FILTER_BY_NAME, NameEdit, RuleNames};
use crate::views::tool::{Sheets, live, memo, on};
use crate::views::util::{Shared, local_resource, set_title, sort_key};
use cast_iron_schema::EntryId;
use cast_iron_schema::rule_lists::RuleLists;
use leptos::prelude::*;

/// Rituals have the levels 4 to 9.
const LEVEL_MENU: MenuSpec = MenuSpec {
    field: "ritual_level",
    group: "Level",
    all_label: "All levels",
    find_label: "Find a level",
    list_label: "Ritual level",
    singular: "level",
    plural: "levels",
};

/// The tags that a monster rule prints: Ex, Su and Sp.
const ABILITY_MENU: MenuSpec = MenuSpec {
    field: "ability_type",
    group: "Type",
    all_label: "All types",
    find_label: "Find a type",
    list_label: "Ability type",
    singular: "type",
    plural: "types",
};

impl RuleListPage {
    pub fn title(self) -> &'static str {
        match self {
            Self::Rituals => "Occult rituals",
            Self::MonsterRules => "Monster rules",
        }
    }

    fn noun(self) -> (&'static str, &'static str) {
        match self {
            Self::Rituals => ("ritual", "rituals"),
            Self::MonsterRules => ("rule", "rules"),
        }
    }

    pub fn count(self, lists: &RuleLists) -> usize {
        match self {
            Self::Rituals => lists.rituals.len(),
            Self::MonsterRules => lists.universal_monster_rules.len(),
        }
    }
}

/// One row, ready to draw.
struct Row {
    id: EntryId,
    title: String,
    /// The level of a ritual, which is its heading. `None` in a list without headings.
    level: Option<u8>,
    /// The school, or the tags: `Ex, Su`.
    note: String,
    line: String,
}

/// The rows of a list by level and title, and the values that its menus filter by.
fn rows_of(library: &Library, lists: &RuleLists, list: RuleListPage) -> (Vec<Row>, RowFacets) {
    // Each row with its values, in the order of the menus.
    let mut found: Vec<(Row, [Vec<String>; 2])> = Vec::new();
    let mut add = |id: &EntryId, level, note, line: &str, values| {
        if let Some(stub) = library.stub(id) {
            let row = Row {
                id: id.clone(),
                title: stub.title.clone(),
                level,
                note,
                line: line.to_string(),
            };
            found.push((row, values));
        }
    };
    let fields: &[&'static str] = match list {
        RuleListPage::Rituals => {
            for ritual in &lists.rituals {
                add(
                    &ritual.id,
                    Some(ritual.level),
                    facet_label("school", &ritual.school),
                    &ritual.summary,
                    [vec![ritual.level.to_string()], vec![ritual.school.clone()]],
                );
            }
            &["ritual_level", "school"]
        }
        RuleListPage::MonsterRules => {
            for rule in &lists.universal_monster_rules {
                add(
                    &rule.id,
                    None,
                    rule.ability_types.join(", "),
                    &rule.summary,
                    [rule.ability_types.clone(), Vec::new()],
                );
            }
            &["ability_type"]
        }
    };
    cast_iron_sort::sort_by_cached_key(&mut found, |(row, _)| (row.level, sort_key(&row.title)));
    let mut facets: Vec<(&'static str, Vec<FacetValue>)> =
        fields.iter().map(|field| (*field, Vec::new())).collect();
    let mut rows = Vec::with_capacity(found.len());
    for (at, (row, values)) in found.into_iter().enumerate() {
        for ((_, held), own) in facets.iter_mut().zip(values) {
            for value in own.into_iter().filter(|value| !value.is_empty()) {
                match held.iter_mut().find(|known| known.value == value) {
                    Some(known) => known.rows.push(at),
                    None => held.push(FacetValue {
                        value,
                        rows: vec![at],
                    }),
                }
            }
        }
        rows.push(row);
    }
    (rows, RowFacets::new(facets))
}

#[component]
pub fn RuleListView(list: RuleListPage) -> impl IntoView {
    set_title(list.title());
    let library = use_library();
    let lists = {
        let library = library.clone();
        local_resource(async move { library.discovery().rule_lists().await })
    };
    move || {
        lists.with(|loaded| {
            let said = match loaded {
                Some(Ok(Some(lists))) => return page(&library, lists, list),
                None => view! {
                    <p class="muted list-count" role="status" aria-live="polite">"Loading…"</p>
                }
                .into_any(),
                Some(Ok(None)) => super::util::old_library((
                    "This library does not have this list.",
                    "Diese Liste ist in der Bibliothek nicht verfügbar.",
                )),
                Some(Err(error)) => super::util::unreadable(error.to_string()),
            };
            view! { <div class="wide list-page"><h1 tabindex="-1">{list.title()}</h1>{said}</div> }
                .into_any()
        })
    }
}

fn page(library: &Library, lists: &RuleLists, list: RuleListPage) -> AnyView {
    let (rows, facets) = rows_of(library, lists, list);
    let rows = Shared::new(rows);
    let total = rows.len();
    let (one, many) = list.noun();

    // The route can already name the next page while this one is still drawn.
    let route = use_route();
    let state = Memo::new(
        move |previous: Option<&(Facets, String)>| match route.get() {
            Route::RuleList {
                list: routed,
                facets,
                name,
            } if routed == list => (facets, name),
            _ => previous.cloned().unwrap_or_default(),
        },
    );
    let names = RuleNames::new(rows.iter().map(|row| (&row.id, row.title.as_str())));
    let (controls, shown) = controls(
        list.noun(),
        facets,
        names,
        state,
        RouteWith::new(Box::new(move |facets, name, _| Route::RuleList {
            list,
            facets,
            name,
        })),
    );
    let name = controls.name;
    let specs = match list {
        RuleListPage::Rituals => vec![LEVEL_MENU, crate::views::categories::SCHOOL_MENU],
        RuleListPage::MonsterRules => vec![ABILITY_MENU],
    };
    let edit = NameEdit::new(move |route, name| match route {
        Route::RuleList {
            list: current,
            facets,
            ..
        } if current == list => Some(Route::RuleList { list, facets, name }),
        _ => None,
    });
    let body = move || {
        let shown = shown.get();
        if shown.is_empty() {
            let name = name.get();
            let line = match name.trim() {
                _ if total == 0 => format!("No {many} in your active books."),
                "" => format!("No {many} match these filters."),
                name => format!("No {many} match \"{name}\"."),
            };
            return view! { <p>{line}</p> }.into_any();
        }
        if rows[shown[0]].level.is_none() {
            return view! { <h2 class="sr-only">"All, A to Z"</h2>{list_of(&rows, &shown)} }
                .into_any();
        }
        shown
            .chunk_by(|&a, &b| rows[a].level == rows[b].level)
            .map(|group| {
                view! {
                    <section class="letter-group">
                        <h2 class="letter-head">
                            {format!("Level {}", rows[group[0]].level.unwrap_or_default())}
                            " "
                            <span class="letter-count">{fmt::pluralize(group.len(), one, many)}</span>
                        </h2>
                        {list_of(&rows, group)}
                    </section>
                }
            })
            .collect_view()
            .into_any()
    };
    view! {
        <div class="wide list-page rule-lists">
            <h1 id=TITLE_ID tabindex="-1">{list.title()}</h1>
            {filtered_list(controls, specs, edit, shown, total, live(body))}
        </div>
    }
    .into_fresh()
}

/// The lists have the same two inputs. Each one supplies its own route and eligible rows.
pub(super) fn controls(
    noun: (&'static str, &'static str),
    facets: RowFacets,
    names: RuleNames,
    state: Memo<(Facets, String)>,
    route_with: RouteWith,
) -> (Controls, Memo<Vec<usize>>) {
    let facets = Shared::new(facets);
    let applied = memo(move || state.with(|s| s.0.clone()));
    let name = memo(move || state.with(|s| s.1.clone()));
    let named = memo(move || names.matching(&name.with(|n| needle(n))));
    let shown = {
        let facets = facets.clone();
        memo(move || applied.with(|a| named.with(|mask| facets.rows(a, mask))))
    };
    let controls = Controls {
        noun,
        facets: signal_local(Some(Ok(facets))).0,
        applied,
        name,
        named,
        sort: memo(|| ListSort::Name),
        route_with,
    };
    (controls, shown)
}

/// Monster rules, rituals and animal forms all filter an already eligible set of rows.
/// Clear in a sheet edits one field. Show all also drops the name, within the same list.
pub(super) fn filtered_list(
    controls: Controls,
    menus: Vec<MenuSpec>,
    edit: NameEdit,
    shown: Memo<Vec<usize>>,
    total: usize,
    body: AnyView,
) -> AnyView {
    let sheets = Sheets::new(TITLE_ID, on(|()| {}));
    let filters = Filters {
        edit,
        menus,
        strip: None,
        order: None,
        spell_rows: None,
        sheets,
    };
    let field = edit.field(FILTER_BY_NAME.into(), controls.name.into());
    let row = controls_row(&controls, filters, field);
    let (one, many) = controls.noun;
    let all = fmt::pluralize(total, one, many);
    let href = (controls.route_with)(vec![], String::new(), ListSort::Name).href();
    let count = move || {
        if controls.applied.with(Vec::is_empty) && controls.name.with(String::is_empty) {
            return all.clone().into_any();
        }
        view! {
            {format!("{} of {all} · ", fmt::count(shown.with(Vec::len)))}
            <a class="count-action" href=href.clone()
                aria-label=format!("Show all {many}") on:click=focus_heading_later>
                "Show all"
            </a>
        }
        .into_any()
    };
    view! {
        <div class="list-parts list-main" id=LIST_ID>
            {row}
            <p class="muted list-count" role="status" aria-live="polite">{live(count)}</p>
            {body}
        </div>
        {sheets.dialog(|| false)}
    }
    .into_fresh()
}

/// The rows at the positions `shown`: the name, then the school or the tags, then the line.
fn list_of(rows: &[Row], shown: &[usize]) -> AnyView {
    let items = shown
        .iter()
        .map(|&i| {
            let row = &rows[i];
            let note = (!row.note.is_empty())
                .then(|| view! { <span class="muted row-source">{row.note.clone()}</span>" " });
            view! {
                <li>
                    <a href=Route::entry(row.id.clone()).href()>{row.title.clone()}</a>
                    " "
                    {note}
                    <span class="row-line">{row.line.clone()}</span>
                </li>
            }
        })
        .collect_view();
    view! { <ul class="entry-list">{items}</ul> }.into_any()
}
