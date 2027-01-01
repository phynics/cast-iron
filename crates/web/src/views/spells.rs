//! Spell lists: every class with its levels (the hub), and the list of one class. The data is
//! `lists.json`, an index of `SpellFields::levels`.
//!
//! The levels of a class stand below each other on one page (#1041). A heading on a phone or a
//! link in the wide column jumps to a level. The filters work over all levels.

use crate::app::use_app;
use crate::density::{self, Density};
use crate::fmt;
use crate::graph::{ListedSpell, find_list, level_counts, list_total, listed_spells};
use crate::library::{Library, use_library};
use crate::list_filter::{FacetValue, Names, RowFacets, needle};
use crate::page_index::Row as Place;
use crate::route::{self, ListSort, Route, Stop, level_anchor, use_route};
use crate::spell_row;
use crate::views::browse::focus_heading_later;
use crate::views::categories;
use crate::views::crumbs::{Crumb, Crumbs};
use crate::views::fresh::IntoFresh as _;
use crate::views::icons;
use crate::views::list_controls::{
    Controls, Filters, LIST_ID, TITLE_ID, chip, chip_group, controls_row, strip_frame,
};
use crate::views::list_parts::{Part, drawn_near_reader};
use crate::views::live_list::{Facets, LoadedFacets, RouteWith, named_books};
use crate::views::name_filter::{FILTER_BY_NAME, NameEdit};
use crate::views::page_index::Mark;
use crate::views::tool::{Close, Row, Sheet, Sheets, on, pressed, rows, rows_title};
use crate::views::util::{Shared, at_least_64rem, local_resource, set_title};
use cast_iron_schema::{EntryId, EntryKind, SpellListClass, SpellListDetail, SpellLists};
use leptos::prelude::*;
use leptos::task::spawn_local;
use std::cell::OnceCell;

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

const NO_LISTS: (&str, &str) = (
    "This library has no spell lists.",
    "Diese Bibliothek enthält keine Zauberlisten.",
);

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
        <li class="chain-branch">
            <details name="spell-classes" data-keep=list.name.clone()>
                <summary class="chain-row">
                    {icons::chevron_right("disclosure-chevron")}
                    <span class="chain-name">{list.name.clone()}</span>
                    <span class="muted chain-count">{fmt::count(total)}</span>
                </summary>
                <nav class="spell-box" aria-label=format!("{} spell levels", list.name)>
                    <ol style=("--n", list.levels.len().to_string())>
                        {super::class_card::level_cells(list)}
                    </ol>
                </nav>
            </details>
            <a class="chain-open" href=href aria-label=label.clone() title=label>
                {icons::arrow_right("chain-arrow")}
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
                Some(Err(error)) => super::util::unreadable(error.to_string()),
                Some(Ok(None)) => super::util::old_library(NO_LISTS),
                Some(Ok(Some(lists))) => {
                    let (common, rest) = picker_groups(lists);
                    let common_jumps = common.iter().map(|l| class_jump(l)).collect_view();
                    let rest_jumps = rest.iter().map(|l| class_jump(l)).collect_view();
                    let more = (!rest.is_empty()).then(|| {
                        view! {
                            <h3 id="other-classes" class="sub-head">"More classes"</h3>
                            <ul class="chain-rows class-picker" aria-labelledby="other-classes">
                                {rest_jumps}
                            </ul>
                        }
                    });
                    view! {
                        <p class="muted list-count" role="status" aria-live="polite">
                            {fmt::pluralize(lists.classes.len(), "spell list", "spell lists")}
                        </p>
                        <section class="spell-classes" aria-labelledby="class-lists">
                            <h2 id="class-lists" class="sub-head">"Choose a class"</h2>
                            <ul class="chain-rows class-picker" aria-labelledby="class-lists">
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

/// `#/spells/<class>` and `#/spells/<class>/<level>`, with the filters of the query.
#[component]
pub fn SpellListView(class: String) -> impl IntoView {
    let library = use_library();
    set_title(&format!("{class} spells"));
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
                <div class="wide list-page spell-list-page">
                    <div class="list-head"><h1 tabindex="-1">{format!("{class} spells")}</h1></div>
                    <p class="muted list-count" role="status" aria-live="polite">"Loading spell list…"</p>
                </div>
            }
            .into_fresh(),
            Some(Err(error)) => view! {
                <div class="wide list-page">{spell_crumbs(None)}<h1 tabindex="-1">"Spell list"</h1>{super::util::unreadable(error.to_string())}</div>
            }
            .into_fresh(),
            Some(Ok(None)) => view! {
                <div class="wide list-page">{spell_crumbs(None)}<h1 tabindex="-1">"Spell list"</h1>{super::util::old_library(NO_LISTS)}</div>
            }
            .into_fresh(),
            Some(Ok(Some(lists))) => {
                view! { <ListPage lists=Shared::from_rc(lists.clone()) class library /> }.into_fresh()
            }
        })
    }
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

/// A separate link at the end of the name line, also on the spell page.
pub(super) fn versions(library: &Library, id: &EntryId) -> Option<AnyView> {
    let series = crate::graph::spell_series(id)?;
    let books = library.discovery();
    if !books.is_eligible(series.page) {
        return None;
    }
    let page = EntryId::parse(series.page).ok()?;
    let total = series
        .members
        .iter()
        .filter(|id| books.is_eligible(id))
        .count();
    let label = fmt::pluralize(total, "version", "versions");
    let title = &library.stub(&page)?.title;
    Some(
        view! {
            <a class="spell-versions" href=Route::entry(page).href()
                aria-label=format!("All {label} of {title}")>
                <span>{format!("All {label}")}</span><span>"Versions"</span>
            </a>
        }
        .into_any(),
    )
}

/// Only the title names the stretched link. The series link sits above it. The
/// school stays whole for a screen reader, even when a phone draws the short form.
fn spell_row(library: &Library, spell: ListedSpell<'_>) -> impl IntoView + use<> {
    let source = library
        .entry_row_book(spell.id)
        .and_then(|id| library.source(id).cloned());
    let row = RowText::new(spell.detail, source.as_ref().map(|s| s.title.as_str()));
    let gist = (!row.gist.is_empty()).then(|| {
        let (main, rest) = spell_row::main_sentence(&row.gist);
        view! { <span class="spell-gist">{main.to_string()}{part("spell-rest", rest.to_string())}</span> }
    });
    view! {
        <li class="spell-row">
            <div class="spell-row-head">
                <span class="spell-title">
                    <a class="spell-name" href=Route::entry(spell.id.clone()).href()>{spell.title.to_string()}</a>
                    {versions(library, spell.id)}
                </span>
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
                {part("spell-cast", row.cast)}
                {gist}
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
                    {part("spell-gist", line.to_string())}
                </p>
            })}
        </li>
    })
}

/// The Compact / Expanded choice of a wide screen, as one quiet text button named for the layout that
/// a press switches to. The state lives in the app context, so Settings and every spell list show the
/// same choice; `said` is the live line that names the layout that is now shown.
fn density_button(said: RwSignal<&'static str>) -> AnyView {
    let app = use_app();
    view! {
        <button type="button" class="text-btn"
            on:click=move |_| choose_density(app.density, app.density.get_untracked().other(), said)>
            {move || app.density.get().other().rows_label()}
        </button>
    }
    // Mounted only on entering the wide layout. The label updates in place.
    .into_fresh()
}

/// The phone sheet keeps a pending choice across field switches. Until the reader
/// picks a layout, follow the saved preference (including changes from other tabs).
#[derive(Clone, Copy)]
pub(super) struct SpellRows {
    shown: RwSignal<Density>,
    pending: RwSignal<Option<Density>>,
    said: RwSignal<&'static str>,
}

impl SpellRows {
    pub(super) fn reset(self) {
        self.pending.set(None);
    }

    pub(super) fn apply(self) {
        if let Some(next) = self.pending.get_untracked()
            && next != self.shown.get_untracked()
        {
            choose_density(self.shown, next, self.said);
        }
    }

    pub(super) fn chips(self) -> AnyView {
        let chips = [Density::Expanded, Density::Compact]
            .into_iter()
            .map(|density| {
                chip(
                    density.label().to_string(),
                    Signal::derive(move || {
                        self.pending.get().unwrap_or_else(|| self.shown.get()) == density
                    }),
                    Callback::new(move |()| self.pending.set(Some(density))),
                )
            })
            .collect();
        chip_group("Rows", chips)
    }
}

fn choose_density(shown: RwSignal<Density>, next: Density, said: RwSignal<&'static str>) {
    shown.set(next);
    said.set(next.rows_label());
    spawn_local(density::set(next));
}

/// The count line of a list: `199 spells`, or `12 of 199 spells` once a filter narrows it.
fn count_line(shown: usize, total: usize, narrowed: bool) -> String {
    if narrowed {
        format!("{} of {}", fmt::count(shown), spells_noun(total))
    } else {
        spells_noun(total)
    }
}

/// What an empty list says.
fn empty_line(filtered: bool, name: &str) -> String {
    match (name.trim(), filtered) {
        ("", false) => "No spells on this list.".to_string(),
        ("", true) => "No spell on this list fits the filters.".to_string(),
        (name, _) => format!("No spell on this list matches {name:?}."),
    }
}

/// The values of the filters for the spells of one list.
fn spell_facets(library: &Library, spells: &[ListedSpell<'_>]) -> RowFacets {
    let mut fields = [const { Vec::<FacetValue>::new() }; 4];
    for (row, spell) in spells.iter().enumerate() {
        let [schools, saves, casts, books] = &mut fields;
        if let Some(detail) = spell.detail {
            if !detail.school.is_empty() {
                FacetValue::put(schools, &detail.school, row);
            }
            for save in spell_row::saves(&detail.saving_throw) {
                FacetValue::put(saves, save, row);
            }
            for cast in spell_row::cast_groups(&detail.casting_time) {
                FacetValue::put(casts, cast, row);
            }
        }
        if let Some(book) = library.entry_row_book(spell.id) {
            FacetValue::put(books, book, row);
        }
    }
    let [schools, saves, casts, books] = fields;
    RowFacets::new(vec![
        (categories::SCHOOL_MENU.field, schools),
        (categories::SPELL_SAVE_MENU.field, saves),
        (categories::SPELL_CAST_MENU.field, casts),
        (categories::BOOK_MENU.field, named_books(library, books)),
    ])
}

/// The sheet with the other lists, from the title.
fn lists_sheet(lists: &SpellLists, own: &str, sheets: Sheets) -> AnyView {
    let (common, rest) = picker_groups(lists);
    let lines = |lists: Vec<&SpellListClass>| {
        let lines = lists.into_iter().map(|list| {
            let href = Route::spell_list(list.name.clone(), None).href();
            Row::link(list.name.clone(), href)
                .value(fmt::count(list_total(list)))
                .calls(list.name == own)
                .view()
        });
        rows(lines.collect())
    };
    let mut body = vec![lines(common)];
    if !rest.is_empty() {
        body.push(rows_title("More classes"));
        body.push(lines(rest));
    }
    sheets.frame("Spell lists".into_any(), ().into_any(), body, sheets.done())
}

/// The level heading opens every level, including empty ones. Its arrows step over empty
/// levels, as there is no heading to land on. The address keeps the filters and the name.
struct Levels {
    sheets: Sheets,
    wide: ReadSignal<bool>,
    counts: Vec<(u8, usize)>,
    target: Box<dyn Fn(u8) -> Route>,
}

impl Levels {
    fn jump(&self, level: u8) {
        let target = (self.target)(level);
        if target.href() == route::current_hash() {
            route::scroll_to_anchor_with(&level_anchor(level), true);
        } else {
            route::push(&target);
        }
    }

    fn picker(this: &Shared<Self>, current: u8) -> AnyView {
        let sheets = this.sheets;
        let links = this
            .counts
            .iter()
            .map(|&(l, n)| {
                let levels = this.clone();
                let pick = move |_| {
                    let levels = levels.clone();
                    sheets.close_all(Close::Done);
                    super::list_controls::on_page_entry(move || levels.jump(l), 60);
                };
                view! {
                    <li>
                        <button class="jump" type="button" disabled=n == 0
                            aria-current=(l == current).then_some("true") on:click=pick>
                            <span>{level_label(l)}</span>" "
                            <span class="jump-count">{spells_noun(n)}</span>
                        </button>
                    </li>
                }
            })
            .collect_view();
        // Each opening builds a new sheet with a fixed set of levels.
        let list = view! { <ul class="single-choices">{links}</ul> }.into_fresh();
        sheets.frame(
            "Go to a level".into_any(),
            ().into_any(),
            vec![list],
            super::list_choices::close(sheets),
        )
    }

    fn heading(this: &Shared<Self>, level: u8, count: usize, total: usize) -> AnyView {
        let levels = this.clone();
        let content = move || {
            let label = view! {
                {level_label(level)}" "<span class="muted">{count_line(count, total, count < total)}</span>
            };
            if levels.wide.get() {
                return label.into_any();
            }
            let prev = levels
                .counts
                .iter()
                .rev()
                .find(|&&(l, n)| l < level && n > 0)
                .map(|x| x.0);
            let next = levels
                .counts
                .iter()
                .find(|&&(l, n)| l > level && n > 0)
                .map(|x| x.0);
            let step = |name, to: Option<u8>, icon: AnyView| {
                let levels = levels.clone();
                view! {
                    <button type="button" aria-label=name disabled=to.is_none()
                        on:click=move |_| { if let Some(l) = to { levels.jump(l); } }>{icon}</button>
                }
            };
            let open = {
                let levels = levels.clone();
                move |event| {
                    let levels = levels.clone();
                    let sheets = levels.sheets;
                    sheets.open(
                        Sheet::new(move || Self::picker(&levels, level)),
                        pressed(&event),
                    );
                }
            };
            view! {
                <button type="button" class="level-pick" aria-haspopup="dialog" on:click=open>
                    {label}{icons::chevron_down("filter-btn-chevron")}
                </button>
                {step("Previous level", prev, icons::arrow_left("level-arrow").into_any())}
                {step("Next level", next, icons::arrow_right("level-arrow").into_any())}
            }
            .into_any()
        };
        let head = NodeRef::<leptos::html::H2>::new();
        super::list_choices::measure_bar(move || head.get().map(Into::into));
        view! {
            <h2 class="level-head" node_ref=head id=level_anchor(level) tabindex="-1">{content}</h2>
        }
        .into_any()
    }
}

#[component]
fn ListPage(lists: Shared<SpellLists>, class: String, library: Library) -> impl IntoView {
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
    let name = list.name.clone();
    let counts = level_counts(list);
    let class_href = list
        .class
        .as_ref()
        .map(|id| Route::entry(id.clone()).href());
    let spells: Vec<(u8, u32, ListedSpell<'_>)> = listed_spells(&lists, list).collect();
    let total = spells.len();
    // A level in the path jumps to a heading. A level in the filters restricts rows to that
    // level for this class, even when the same spell has a different level on another list.
    let listed: Vec<ListedSpell<'_>> = spells.iter().map(|(_, _, spell)| *spell).collect();
    let mut facets = spell_facets(&library, &listed);
    let mut levels = Vec::new();
    for (row, (level, _, _)) in spells.iter().enumerate() {
        FacetValue::put(&mut levels, &level.to_string(), row);
    }
    facets.add(categories::SPELL_LEVEL_MENU.field, levels);
    // The rows of the list: the level and the place in the file.
    let places: Shared<Vec<(u8, u32)>> =
        Shared::new(spells.iter().map(|(level, at, _)| (*level, *at)).collect());

    // The level, the filters and the name are the route's, and this page reads them without being
    // rebuilt. The route can already name the next page while this one is still drawn.
    let current = use_route();
    let state = {
        let class = class.clone();
        Memo::new(
            move |previous: Option<&(Option<u8>, Facets, String)>| match current.get() {
                Route::SpellList {
                    class: routed,
                    level,
                    facets,
                    name,
                } if routed == class => (level, facets, name),
                _ => previous.cloned().unwrap_or_default(),
            },
        )
    };
    let level = Memo::new(move |_| state.with(|s| s.0));
    let applied = Memo::new(move |_| state.with(|s| s.1.clone()));
    let text = Memo::new(move |_| state.with(|s| s.2.clone()));
    #[cfg(not(feature = "single-file"))]
    let language = crate::rules_language::use_rules_language();
    let named = {
        let (lists, places) = (lists.clone(), places.clone());
        let names = Shared::new(OnceCell::<Names>::new());
        Memo::new(move |_| {
            let wanted = text.with(|text| needle(text));
            if wanted.is_empty() {
                return vec![true; places.len()];
            }
            let names = names.get_or_init(|| {
                let title = |(_, at): &(u8, u32)| lists.spells[*at as usize].1.as_str();
                Names::new(places.iter().map(title))
            });
            let named = names.matching(&wanted);
            #[cfg(not(feature = "single-file"))]
            let named = {
                let mut named = named;
                crate::list_filter::include_localized_names(
                    language,
                    &wanted,
                    false,
                    &mut named,
                    places
                        .iter()
                        .map(|&(_, at)| (&lists.spells[at as usize].0, None)),
                );
                named
            };
            named
        })
    };
    let facets = Shared::new(facets);
    let shown: Memo<Vec<usize>> = {
        let facets = facets.clone();
        Memo::new(move |_| applied.with(|a| named.with(|named| facets.rows(a, named))))
    };
    let narrowed =
        Memo::new(move |_| applied.with(|a| !a.is_empty()) || !text.with(|t| t.trim().is_empty()));
    let route_with = {
        let class = class.clone();
        RouteWith::new(Box::new(move |facets, name, _| Route::SpellList {
            class: class.clone(),
            level: level.get(),
            facets,
            name,
        }))
    };

    // ---- the strip ----
    let of_level = {
        let places = places.clone();
        let levels: Vec<u8> = counts.iter().map(|(level, _)| *level).collect();
        Memo::new(move |_| {
            let mut held = vec![0_usize; levels.len()];
            shown.with(|shown| {
                for &row in shown {
                    if let Some(at) = levels.iter().position(|level| *level == places[row].0) {
                        held[at] += 1;
                    }
                }
            });
            held
        })
    };
    let marks: Vec<Place> = counts
        .iter()
        .map(|(level, _)| Place::part(Some(Stop::Anchor(level_anchor(*level))), "", None))
        .collect();
    let at_level = {
        let levels: Vec<u8> = counts.iter().map(|(level, _)| *level).collect();
        Memo::new(move |_| {
            let level = level.get()?;
            levels.iter().position(|known| *known == level)
        })
    };
    let mark = Mark::of_page(Shared::new(marks), at_level);
    let in_view = mark.shown;
    // Above the first heading the reader is about to read the first level that has rows.
    let first = Memo::new(move |_| of_level.with(|held| held.iter().position(|n| *n > 0)));
    let is_current = move |at: usize| in_view.get().or(first.get()) == Some(at);
    let items = counts
        .iter()
        .enumerate()
        .map(|(at, &(l, _))| {
            let class = class.clone();
            let target = move || Route::SpellList {
                class: class.clone(),
                level: Some(l),
                facets: applied.get(),
                name: text.get(),
            };
            let href = {
                let target = target.clone();
                move || target().href()
            };
            let count = Signal::derive(move || of_level.with(|held| held[at]));
            let mark = mark.clone();
            let choose = move |event: web_sys::MouseEvent| {
                let plain = event.button() == 0
                    && !(event.ctrl_key() || event.meta_key())
                    && !(event.shift_key() || event.alt_key());
                if !plain {
                    return;
                }
                if count.get_untracked() == 0 {
                    event.prevent_default();
                    return;
                }
                mark.choose(Some(at));
                // The address names this level already, and the reader has scrolled away from it.
                if current.get_untracked() == untrack(&target) {
                    event.prevent_default();
                    route::scroll_to_anchor_with(&level_anchor(l), true);
                }
            };
            view! {
                <li>
                    <a class="jump lvl" class:choice-empty=move || count.get() == 0 href=href
                        aria-disabled=move || (count.get() == 0).then_some("true")
                        aria-current=move || is_current(at).then_some("true") on:click=choose>
                        <span class="lvl-name">{level_label(l)}</span>
                        <span class="lvl-n" aria-hidden="true">{l.to_string()}</span>" "
                        <span class="jump-count" aria-hidden="true">{move || fmt::count(count.get())}</span>
                        <span class="sr-only">{move || spells_noun(count.get())}</span>
                    </a>
                </li>
            }
        })
        .collect_view();
    let wide = at_least_64rem();
    let track = Signal::derive(move || {
        in_view.track();
        first.track();
    });
    let strip = strip_frame(
        format!("{name} spell levels"),
        "level-strip",
        // The class owns a fixed list of levels. Each link updates its count in place.
        items.into_fresh(),
        track,
    );

    // ---- the controls ----
    let loaded: LoadedFacets = signal_local(Some(Ok(facets))).0;
    let controls = Controls {
        noun: ("spell", "spells"),
        facets: loaded,
        applied,
        name: text,
        sort: Memo::new(|_| ListSort::Name),
        named,
        route_with,
    };
    let said = RwSignal::new("");
    let sheets = Sheets::new(TITLE_ID, on(|()| {}));
    let edit = NameEdit::new(|route, name| match route {
        Route::SpellList {
            class,
            level,
            facets,
            ..
        } => Some(Route::SpellList {
            class,
            level,
            facets,
            name,
        }),
        _ => None,
    });
    let filters = Filters {
        edit,
        menus: vec![
            categories::SCHOOL_MENU,
            categories::SPELL_LEVEL_MENU,
            categories::SPELL_SAVE_MENU,
            categories::SPELL_CAST_MENU,
            categories::BOOK_MENU,
        ],
        strip: None,
        order: None,
        spell_rows: Some(SpellRows {
            shown: app.density,
            pending: RwSignal::new(None),
            said,
        }),
        sheets,
    };
    let field = edit.field(FILTER_BY_NAME.to_string(), text.into());
    let row = controls_row(&controls, filters, field);

    // ---- the rows ----
    let show_all_href = Route::spell_list(class.clone(), None).href();
    let empty_href = show_all_href.clone();
    let counts_for_heads = counts.clone();
    let body = {
        let (lists, library, name) = (lists.clone(), library.clone(), name.clone());
        move || {
            let shown = shown.get();
            if shown.is_empty() {
                let filtered = applied.with_untracked(|a| !a.is_empty());
                let line = text.with_untracked(|text| empty_line(filtered, text));
                let show_all = narrowed.get_untracked().then(|| {
                    view! {
                        <p class="empty-actions">
                            <a class="count-action" href=empty_href.clone()
                                on:click=focus_heading_later>
                                "Show all spells"
                            </a>
                        </p>
                    }
                });
                return view! { <p class="empty" role="status">{line}</p>{show_all} }.into_any();
            }
            // Runs of one level, in the order of the list.
            let mut parts: Vec<Part> = Vec::new();
            for run in shown.chunk_by(|&a, &b| places[a].0 == places[b].0) {
                parts.push(Part {
                    anchor: level_anchor(places[run[0]].0),
                    rows: run.to_vec(),
                });
            }
            let levels = Shared::new(Levels {
                sheets,
                wide,
                counts: counts_for_heads
                    .iter()
                    .map(|(l, _)| *l)
                    .zip(of_level.get_untracked())
                    .collect(),
                target: {
                    let class = class.clone();
                    Box::new(move |l| Route::SpellList {
                        class: class.clone(),
                        level: Some(l),
                        facets: applied.get_untracked(),
                        name: text.get_untracked(),
                    })
                },
            });
            let heads = parts
                .iter()
                .map(|part| {
                    let level = places[part.rows[0]].0;
                    let total = counts_for_heads
                        .iter()
                        .find(|(l, _)| *l == level)
                        .map_or(part.rows.len(), |(_, n)| *n);
                    Levels::heading(&levels, level, part.rows.len(), total)
                })
                .collect();
            let draw = {
                let (lists, library, places) = (lists.clone(), library.clone(), places.clone());
                move |rows: &[usize]| {
                    let rows = rows.iter().filter_map(|&row| {
                        let spell = ListedSpell::at(&lists, places[row].1)?;
                        let mythic = spell
                            .mythic
                            .iter()
                            .map(|(_, id, line)| mythic_row(&library, id, line))
                            .collect_view();
                        Some((spell_row(&library, spell), mythic))
                    });
                    // A chunk draws its rows once. Filtering builds new chunks.
                    rows.collect_view().into_fresh()
                }
            };
            let density = app.density.get_untracked().slug();
            let key = applied
                .with_untracked(|a| format!("{name} {density} {a:?} {}", text.get_untracked()));
            let sections = drawn_near_reader(key, parts, heads, at_level_anchor(level), draw);
            // `data-density` is the reader's choice of row layout: "wide" (the Expanded rows) has at
            // most three lines, "compact" two. The CSS under each value selects the layout.
            view! {
                <div class="spell-list" data-density=move || app.density.get().slug()>{sections}</div>
            }
            .into_any()
        }
    };

    let count_view = move || {
        let narrowed = narrowed.get();
        let n = shown.with(Vec::len);
        let show_all = (narrowed && n > 0).then(|| {
            view! {
                " · "
                <a class="count-action" href=show_all_href.clone() aria-label="Show all spells"
                    on:click=focus_heading_later>
                    "Show all"
                </a>
            }
        });
        view! { {count_line(n, total, narrowed)}{show_all} }
    };
    let class_page = class_href.map(|href| {
        view! {
            <a class="page-link" href=href aria-label=format!("{name} class page")>
                <span>"Class page"</span>
                {icons::chevron_right_large()}
            </a>
        }
    });
    let pick = {
        let (lists, name) = (lists.clone(), name.clone());
        move |event: web_sys::MouseEvent| {
            let (lists, name) = (lists.clone(), name.clone());
            let sheet = Sheet::new(move || lists_sheet(&lists, &name, sheets));
            sheets.open(sheet, pressed(&event));
        }
    };
    let unknown = {
        let (name, levels) = (name.clone(), counts.clone());
        move || {
            let l = level.get()?;
            (!levels.iter().any(|(known, _)| *known == l)).then(|| {
                let missing = match l {
                    0 => format!("{name} has no cantrips."),
                    l => format!("{name} has no spells at level {l}."),
                };
                view! { <p class="notice" role="status">{missing}" The list shows the levels that it has."</p> }
            })
        }
    };
    // An address of a level opens the list at it. The arrival frame can run before the rows are in
    // the document, so the page goes there itself when it is.
    if let Some(l) = level.get_untracked() {
        request_animation_frame(move || {
            if !route::restores_offset() {
                route::scroll_to_anchor(&level_anchor(l));
            }
        });
    }

    view! {
        <div class="wide list-page spell-list-page">
            <div class="list-head">
                <h1 id=TITLE_ID tabindex="-1">
                    <button type="button" class="title-pick" aria-haspopup="dialog" on:click=pick>
                        {format!("{name} spells")}{icons::chevron_down("filter-btn-chevron")}
                    </button>
                </h1>
                <span class="list-total" aria-hidden="true">{fmt::count(total)}</span>
                {move || wide.get().then(|| density_button(said))}
                {class_page}
            </div>
            <div class="list-parts has-strip" id=LIST_ID>
                <div class="list-side">{strip}</div>
                <div class="list-main">
                    {row}
                    {super::saved_searches::list(edit, loaded)}
                    <p class="muted list-count" class:sr-only=move || !narrowed.get() && wide.get()
                        role="status" aria-live="polite">{count_view}</p>
                    <p class="sr-only" role="status">{move || said.get()}</p>
                    {unknown}
                    {body}
                </div>
            </div>
            {sheets.dialog(|| false)}
        </div>
    }
    .into_fresh()
}

/// The heading that the address names, as the list draws the rows below it first.
fn at_level_anchor(level: Memo<Option<u8>>) -> Memo<Option<String>> {
    Memo::new(move |_| level.get().map(level_anchor))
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
    fn an_empty_list_says_what_narrowed_it() {
        assert_eq!(level_label(0), "Cantrips");
        assert_eq!(level_label(5), "Level 5");
        assert_eq!(count_line(12, 199, true), "12 of 199 spells");
        assert_eq!(count_line(1, 1, false), "1 spell");
        assert_eq!(
            empty_line(true, " "),
            "No spell on this list fits the filters."
        );
        assert_eq!(
            empty_line(true, "xyz "),
            "No spell on this list matches \"xyz\"."
        );
    }
}
