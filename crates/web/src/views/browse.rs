//! Category browsing and the separate publication directory, with category lenses,
//! A to Z lists, the rules hierarchy, and the old publication page for libraries without books.

use crate::animal_companion;
use crate::book_presets;
use crate::class_options;
use crate::fmt;
use crate::focus_guard::FocusTicket;
use crate::library::{Library, LibraryError, use_library};
use crate::revisions::EffectiveRevisions;
use crate::route::{self, GroupKey, Route, RuleListPage, navigate, replace, use_route};
use crate::row_parents::{self, ParentMap};
use crate::views::active_books::{
    MANAGE_LINK_ID, focus_after_frame, open_from_books, take_link_focus,
};
use crate::views::book_find::{self, Find, Page as FindPage, match_count};
use crate::views::book_series::{
    NamedGroup, SeasonGroup, SeriesFields, adventure_sections, display_title,
};
use crate::views::book_tier::{Tier, group_is_open, remember_group};
use crate::views::categories::{self, Lens, applied_facets};
use crate::views::crumbs::{Crumb, Crumbs, book_route};
use crate::views::encounter::Adds;
use crate::views::filter_menu::{
    FilterMenuButton, FilterMenuPanel, MenuOption, MenuSpec, MenuState, current_option, one_open,
    take_focus_request, trigger_text,
};
use crate::views::icons;
use crate::views::list_order::list_order;
use crate::views::scope::{FilterPill, Scope};
use crate::views::search::{facet_label, sort_facet_pairs};
use crate::views::source_variants::{
    Parent, SourceVariant, SourceVariants, group_variants, prerequisite_line,
};
use crate::views::util::{
    Shared, active_count_line, addon_name, group_letter, kind_name, local_resource, set_title,
    sort_key,
};
use cast_iron_schema::price::price_band;
use cast_iron_schema::{
    ChallengeRating, EntryId, EntryKind, EntryStub, FeatPrerequisites, RelationLabel, SeriesKind,
};
use leptos::prelude::*;
use std::collections::{BTreeSet, HashMap, HashSet};
use wasm_bindgen::JsCast;

// ---- pure helpers -----------------------------------------------------------------------

/// Indices into `letters` grouped by letter, in A to Z order with `#` last. Within a group,
/// entries keep their order, so pass them in display order. The letter of a row is the letter
/// of the place the list gives it (`list_order`), not of its own title: `Greater Weapon Focus`
/// belongs to W.
pub fn group_by_letter(letters: &[char]) -> Vec<(GroupKey, Vec<usize>)> {
    let mut groups: Vec<(char, Vec<usize>)> = Vec::new();
    for (i, letter) in letters.iter().enumerate() {
        match groups.iter_mut().find(|(l, _)| l == letter) {
            Some((_, list)) => list.push(i),
            None => groups.push((*letter, vec![i])),
        }
    }
    cast_iron_sort::sort_by_key(&mut groups, |(l, _)| (*l == '#', *l));
    groups
        .into_iter()
        .map(|(letter, list)| (GroupKey::Letter(letter), list))
        .collect()
}

/// Indices into `values` grouped by `key_of` each value, lowest first or highest first, and by
/// value inside a group. The rows without a value are last either way, and rows of one value keep
/// their order. `key_of` must give neighbouring values one group.
pub fn group_by_value(
    values: &[Option<u64>],
    descending: bool,
    key_of: fn(Option<u64>) -> GroupKey,
) -> Vec<(GroupKey, Vec<usize>)> {
    let mut order: Vec<usize> = (0..values.len()).collect();
    cast_iron_sort::sort_by_key(&mut order, |&i| match values[i] {
        None => (true, 0),
        Some(value) if descending => (false, u64::MAX - value),
        Some(value) => (false, value),
    });
    let mut groups: Vec<(GroupKey, Vec<usize>)> = Vec::new();
    for i in order {
        let key = key_of(values[i]);
        match groups.last_mut() {
            Some((last, list)) if *last == key => list.push(i),
            _ => groups.push((key, vec![i])),
        }
    }
    groups
}

/// The group of a rating, in 24ths.
pub fn rating_key(rating: Option<u64>) -> GroupKey {
    GroupKey::Rating(rating.map(|rating| ChallengeRating {
        twenty_fourths: rating as u32,
    }))
}

/// The group of a price, in copper pieces: its band.
pub fn price_key(copper: Option<u64>) -> GroupKey {
    GroupKey::Price(copper.map(price_band))
}

/// Entries of a kind as `(stub)` sorted by title.
pub(crate) fn sorted_of_kind(library: &Library, kind: EntryKind) -> Vec<EntryStub> {
    let mut list: Vec<EntryStub> = library.discovery().entries_of_kind(kind).cloned().collect();
    sort_rows(&mut list);
    list
}

/// A book's entries of one kind, sorted by title. It reads the catalog, not the active
/// snapshot, so a disabled book still lists what it holds.
pub(crate) fn sorted_of_kind_in_source(
    library: &Library,
    kind: EntryKind,
    source: &str,
) -> Vec<EntryStub> {
    let mut list: Vec<EntryStub> = library
        .entries_of_kind(kind)
        .filter(|stub| library.stub_is_in_source(stub, source))
        .cloned()
        .collect();
    sort_rows(&mut list);
    list
}

/// Puts a list in display order, and returns each row's letter section. The order follows the
/// titles of this list: a modifier title (`Greater Weapon Focus`) sits after its base (see
/// `list_order`), so call this on the list that is shown, after any filter.
pub(crate) fn arranged(list: Vec<EntryStub>) -> (Vec<EntryStub>, Vec<char>) {
    let rows: Vec<(&str, &str)> = list
        .iter()
        .map(|stub| (stub.title.as_str(), stub.id.as_str()))
        .collect();
    let placed = list_order(&rows);
    let letters = placed.iter().map(|p| p.letter).collect();
    let mut slots: Vec<Option<EntryStub>> = list.into_iter().map(Some).collect();
    let ordered = placed
        .iter()
        .filter_map(|p| slots[p.index].take())
        .collect();
    (ordered, letters)
}

fn sort_rows(list: &mut Vec<EntryStub>) {
    *list = arranged(std::mem::take(list)).0;
}

// ---- views ------------------------------------------------------------------------------

type CompanionSummaries = ReadSignal<Option<HashMap<EntryId, Vec<String>>>, LocalStorage>;

fn entry_row(
    stub: &EntryStub,
    source: Option<String>,
    companion_summaries: Option<CompanionSummaries>,
) -> impl IntoView + use<> {
    let summary = companion_summaries.map(|summaries| {
        let id = stub.id.clone();
        move || {
            summaries.with(|rows| {
                let parts = rows.as_ref()?.get(&id)?;
                (!parts.is_empty())
                    .then(|| crate::views::rich::muted_line("companion-summary", parts))
            })
        }
    });
    view! {
        <li class:companion-row=companion_summaries.is_some()>
            <a href=Route::entry(stub.id.clone()).href()>{stub.title.clone()}</a>
            {source.map(|s| view! { <span class="muted row-source">{s}</span> })}
            {summary}
        </li>
    }
}

/// A feat leads to more than this many feats down its chain before its row carries the chain
/// marker. Of the 3,583 feats in the pinned library, 75 pass it (2.1 %).
pub const CHAIN_MARK_MIN: usize = 5;

/// How many feats each marked feat leads to, once the relations have loaded. The outer `None`
/// is "loading"; the inner `None` is a library with no relations. Rows read it, so the list
/// shows at once and the markers appear when the numbers are ready.
///
/// The add-on labels come from the same load: a mythic row reads `Mythic · {book}` and keeps
/// its label even while its base's book is inactive.
#[derive(Debug, Clone, Default)]
pub struct FeatRowInfo {
    pub marks: HashMap<EntryId, usize>,
    pub addons: HashMap<EntryId, RelationLabel>,
}

/// What the rows of a feat list show besides the title and the book.
#[derive(Clone)]
pub struct FeatRows {
    pub marks: ChainMarks,
    /// `None` for a library built before `feat-prerequisites.json`: its rows have no such line.
    pub prerequisites: Option<Shared<FeatPrerequisites>>,
    /// The revisions in force, or `None` in a list that shows the printed originals.
    pub revisions: Option<Shared<EffectiveRevisions>>,
}

impl FeatRows {
    /// The prerequisite line of a row. A row that shows a revision shows the revision's own
    /// prerequisites, and none when the revision removed them.
    fn prerequisites(&self, id: &EntryId) -> Option<String> {
        let revised = self
            .revisions
            .as_ref()
            .filter(|state| state.rows().source_of(id).is_some())
            .and_then(|state| state.view().in_force(id));
        let id = revised.map_or(id, |active| &active.revision);
        self.prerequisites.as_ref()?.line(id).map(str::to_string)
    }
}

pub type ChainMarks = ReadSignal<Option<Option<Shared<FeatRowInfo>>>, LocalStorage>;

/// The accessible suffix of a marked row: `, leads to 93 feats`.
pub fn chain_mark_suffix(leads_to: usize) -> String {
    format!(
        ", leads to {} {}",
        fmt::count(leads_to),
        if leads_to == 1 { "feat" } else { "feats" }
    )
}

/// The marker: a root joined to two feats. The text is for screen readers, the icon for the rest.
fn chain_mark(leads_to: usize) -> impl IntoView {
    let suffix = chain_mark_suffix(leads_to);
    let icon = icons::chain_mark(&suffix);
    view! {
        <span class="sr-only">{suffix.clone()}</span>
        {icon}
    }
}

/// A feat row. The marker follows the title inside the link, so the row stays one target. A
/// mythic version's muted line names its label before the book (`Mythic · Mythic Adventures`),
/// whatever the list's rule for showing a book. The prerequisites sit between the two.
fn feat_row(
    stub: &EntryStub,
    source: Option<String>,
    show_source: bool,
    feats: &FeatRows,
) -> impl IntoView + use<> {
    let info = feats.marks;
    let prerequisites = feats.prerequisites(&stub.id).map(prerequisite_line);
    let id = stub.id.clone();
    let mark_id = id.clone();
    let mark = move || {
        info.with(|loaded| {
            loaded
                .as_ref()
                .and_then(Option::as_ref)
                .and_then(|info| info.marks.get(&mark_id).copied())
                .map(chain_mark)
        })
    };
    let detail = move || {
        info.with(|loaded| {
            let loaded = loaded.as_ref().and_then(Option::as_ref)?;
            if let Some(label) = loaded.addons.get(&id) {
                let book = source.clone().unwrap_or_else(|| "Other".to_string());
                return Some(format!("{} · {book}", addon_name(*label)));
            }
            show_source.then(|| source.clone()).flatten()
        })
    };
    view! {
        <li>
            <a href=Route::entry(stub.id.clone()).href()>{stub.title.clone()}{mark}</a>
            {prerequisites}
            {move || detail().map(|text| view! { <span class="muted row-source">{text}</span> })}
        </li>
    }
}

/// Who each row's parent is, once the lookup behind it has loaded: `None` while it loads. The
/// list renders its rows only after it has, so no row is built twice: a fold that opened, the
/// focus and the scroll position survive. An affliction reads the catalog and is ready at once.
pub(super) type RowParents = ReadSignal<Option<Shared<ParentMap>>, LocalStorage>;

/// The parents of the rows of `kind`, read from where each kind keeps them: a racial trait's
/// race and an archetype's class from `relations.json` (for the entries in `stubs`), a class
/// option's group from `option-groups.json`, an affliction's creature from the catalog. A
/// library without the file, or a file that fails to load, has no parent, and its rows keep the
/// book alone.
pub(super) fn row_parents_of(
    library: &Library,
    kind: EntryKind,
    stubs: &[EntryStub],
) -> RowParents {
    let title_of = {
        let library = library.clone();
        move |id: &EntryId| library.stub(id).map(|stub| stub.title.clone())
    };
    match kind {
        EntryKind::Affliction => {
            let map = row_parents::from_stub_parents(stubs, &title_of);
            signal_local(Some(Shared::new(map))).0
        }
        EntryKind::ClassOption => {
            let library = library.clone();
            local_resource(async move {
                Shared::new(match library.option_groups().await {
                    Ok(Some(index)) => row_parents::from_option_groups(&index),
                    _ => ParentMap::new(),
                })
            })
        }
        _ => {
            let (library, stubs) = (library.clone(), stubs.to_vec());
            local_resource(async move {
                Shared::new(match library.relations().await {
                    Ok(Some(relations)) => {
                        row_parents::from_relations(&relations, kind, &stubs, &title_of)
                    }
                    _ => ParentMap::new(),
                })
            })
        }
    }
}

fn category_card(route: Route, name: &'static str, n: usize, blurb: &'static str) -> AnyView {
    view! {
        <li>
            <a class="cat" href=route.href()>
                <span class="cat-name">{name}</span>
                <span class="cat-count">{fmt::count(n)}</span>
                <span class="cat-blurb">{blurb}</span>
            </a>
        </li>
    }
    .into_any()
}

fn kind_card((kind, n): (EntryKind, usize)) -> AnyView {
    category_card(
        Route::browse_kind(kind),
        kind.label(),
        n,
        categories::blurb(kind),
    )
}

/// The category directory shared by Home and any other screen that lists every category.
/// `note` adds the line about what the counts mean, which only Home shows.
#[component]
pub fn CategoryDirectory(#[prop(optional)] note: bool) -> impl IntoView {
    let library = use_library();
    // The counts are totals for the effective rows: a revision replaces its base and a removed
    // or merged feat leaves the kind, so neither inflates the number on Home. The adjustment
    // arrives with the relation graph; the cards render once without it, then settle. The lists of
    // rules stand in a file of their own and come with it.
    let loaded = {
        let library = library.clone();
        local_resource(async move {
            let mut counts = HashMap::<EntryKind, usize>::new();
            let lists = library.discovery().rule_lists().await.ok().flatten();
            if let Ok(Some(revisions)) = library.revisions().await {
                for id in revisions.rows().hidden_ids() {
                    if let Some(stub) = library.stub(id) {
                        *counts.entry(stub.kind).or_default() += 1;
                    }
                }
            }
            (counts, lists.unwrap_or_default())
        })
    };
    let directory = move || {
        let (hidden, lists) = loaded.get().unwrap_or_default();
        let counts: Vec<(EntryKind, usize)> = library
            .discovery()
            .kind_counts()
            .into_iter()
            .map(|(kind, n)| {
                (
                    kind,
                    n.saturating_sub(hidden.get(&kind).copied().unwrap_or(0)),
                )
            })
            .filter(|(_, n)| *n > 0)
            .collect();
        let (primary, more) = categories::arrange(&counts);
        let primary = primary.into_iter().map(kind_card).collect_view();
        let mut more: Vec<AnyView> = more.into_iter().map(kind_card).collect();
        more.extend(RuleListPage::ALL.into_iter().filter_map(|list| {
            let n = list.count(&lists);
            (n > 0).then(|| category_card(Route::rule_list(list), list.title(), n, list.blurb()))
        }));
        let more_section = (!more.is_empty()).then(|| {
            view! {
                <section aria-labelledby="by-kind-more">
                    <h2 id="by-kind-more" class="sub-head">"More categories"</h2>
                    <ul class="cats cats-quiet" aria-describedby=note.then_some("by-kind-scope")>{more}</ul>
                </section>
            }
        });
        let shortcuts = library.has_spell_lists().then(|| {
            view! {
                <section aria-labelledby="shortcuts">
                    <h2 id="shortcuts" class="sub-head">"Shortcuts"</h2>
                    <ul class="jump-list">
                        <li><a class="jump" href=Route::Spells.href()>"Spell lists by class and level"</a></li>
                        <li><a class="jump" href=Route::feat_chains().href()>"Feat chains"</a></li>
                    </ul>
                </section>
            }
        });
        let scope_note = note.then(|| {
            let sources = library.sources();
            let total = sources.len();
            let active = sources
                .iter()
                .filter(|source| library.book_active(&source.id))
                .count();
            let count = crate::book_presets::count_line(active, total, None);
            view! {
                <p id="by-kind-scope" class="muted cats-note">
                    {count}
                    {(active > 0).then(|| view! {
                        " · "
                        <a class="count-action" href=Route::books_manage().href()>"Manage books"</a>
                    })}
                </p>
            }
            .into_any()
        });
        view! {
            <section aria-labelledby="by-kind">
                <h2 id="by-kind">"Categories"</h2>
                {scope_note}
                <ul class="cats" aria-describedby=note.then_some("by-kind-scope")>{primary}</ul>
            </section>
            {shortcuts}
            {more_section}
        }
    };
    view! { {directory} }
}

/// One publication row. Grouping is a pure function over these so the order can be tested
/// without a browser.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BookListEntry {
    pub id: String,
    pub title: String,
    pub category: Option<String>,
    pub publication_date: Option<String>,
    pub count: usize,
    /// The corpus third-party marker (#189). It outweighs the category when grouping.
    pub third_party: bool,
    /// The optional series fields (#159). A book without them stays in the Adventures plain
    /// list, and a book in another tier keeps its tier.
    pub series_kind: Option<SeriesKind>,
    pub series: Option<String>,
    pub series_number: Option<String>,
    pub season: Option<u16>,
}

impl SeriesFields for BookListEntry {
    fn id(&self) -> &str {
        &self.id
    }

    fn title(&self) -> &str {
        &self.title
    }

    fn series_kind(&self) -> Option<SeriesKind> {
        self.series_kind
    }

    fn series(&self) -> Option<&str> {
        self.series.as_deref()
    }

    fn series_number(&self) -> Option<&str> {
        self.series_number.as_deref()
    }

    fn season(&self) -> Option<u16> {
        self.season
    }

    fn publication_date(&self) -> Option<&str> {
        self.publication_date.as_deref()
    }
}

/// One displayed group of publications: a priority tier and the books in it, in display order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BookGroup {
    pub tier: Tier,
    pub books: Vec<usize>,
}

/// The date of a book when it starts with a four-digit year, else `None`.
fn dated(date: Option<&str>) -> Option<&str> {
    let date = date?;
    (date.len() >= 4 && date.as_bytes()[..4].iter().all(u8::is_ascii_digit)).then_some(date)
}

fn title_order(books: &[BookListEntry], a: usize, b: usize) -> std::cmp::Ordering {
    sort_key(&books[a].title)
        .cmp(&sort_key(&books[b].title))
        .then_with(|| books[a].id.cmp(&books[b].id))
}

/// Groups publications for the one order of Books and Manage books: tiers in priority order
/// (empty tiers are left out), and inside a tier the oldest book first. A book with no usable
/// date comes last; ties are alphabetical.
pub fn book_groups(books: &[BookListEntry]) -> Vec<BookGroup> {
    Tier::ALL
        .into_iter()
        .filter_map(|tier| {
            let mut indices: Vec<usize> = (0..books.len())
                .filter(|&index| {
                    Tier::of_parts(
                        books[index].third_party,
                        books[index].category.as_deref(),
                        books[index].series_kind,
                    ) == tier
                })
                .collect();
            if indices.is_empty() {
                return None;
            }
            cast_iron_sort::sort_by(&mut indices, |&a, &b| {
                let left = dated(books[a].publication_date.as_deref());
                let right = dated(books[b].publication_date.as_deref());
                // ISO dates compare as text. A missing or malformed date sorts after all others.
                left.is_none()
                    .cmp(&right.is_none())
                    .then_with(|| left.cmp(&right))
                    .then_with(|| title_order(books, a, b))
            });
            Some(BookGroup {
                tier,
                books: indices,
            })
        })
        .collect()
}

/// One book row: a single link to the book page, where the contents and the Active checkbox
/// live. The row carries no checkbox; Manage books changes the choice. The
/// meta line reads `Aug 2009 · 2,994 entries`, and a book that is not active ends it with the
/// plain label `Inactive`.
fn book_row(row: BookListEntry, library: Library) -> AnyView {
    let meta = fmt::book_meta(row.publication_date.as_deref(), row.count);
    let href = Route::Book {
        source: row.id.clone(),
        chapter: None,
    }
    .href();
    let id = row.id;
    let title = row.title;
    let revision = library.selection_revision();
    let state_id = id.clone();
    let is_active = move || {
        revision.get();
        library.book_active(&state_id)
    };
    view! {
        <li class="book-directory-item" data-book-id=id>
            <a class="book-directory-row book-card" href=href>
                <span class="book-card-text">
                    <span class="cat-name">{title}</span>
                    <span class="cat-blurb">
                        {meta}
                        {move || (!is_active()).then(|| view! {
                            <span class="book-meta-sep" aria-hidden="true">" · "</span>
                            <span class="tag book-inactive">"Inactive"</span>
                        })}
                    </span>
                </span>
                {icons::book_chevron()}
            </a>
        </li>
    }
    .into_any()
}

// ---- Adventures series grouping -----------------------------------------------------------

pub(crate) type RowFactory = dyn Fn(BookListEntry) -> AnyView + Send + Sync;
pub(crate) type CountFactory = dyn Fn(&[String]) -> String + Send + Sync;
pub(crate) type BulkFactory = dyn Fn(&str, Vec<String>) -> AnyView + Send + Sync;
type ItemsFactory = dyn Fn() -> AnyView + Send + Sync;

/// How a page draws the rows and counts inside the Adventures series groups: Books uses links
/// and total counts, Manage books uses toggle rows, active tallies and a bulk button per group.
#[derive(Clone)]
pub(crate) struct SeriesRender {
    row: Shared<Box<RowFactory>>,
    count: Shared<Box<CountFactory>>,
    bulk: Option<Shared<Box<BulkFactory>>>,
    /// The ids of the books that match the `Find a book` text (#587), while a search is on.
    /// Only those rows are drawn, and a heading counts matches. A bulk button still acts on its
    /// whole group, whatever the search shows.
    find: Option<Shared<BTreeSet<String>>>,
}

impl SeriesRender {
    pub(crate) fn new(
        row: Box<RowFactory>,
        count: Box<CountFactory>,
        bulk: Option<Box<BulkFactory>>,
    ) -> Self {
        Self {
            row: Shared::new(row),
            count: Shared::new(count),
            bulk: bulk.map(Shared::new),
            find: None,
        }
    }

    /// The same page furniture, narrowed to the books of a search (`None`: no search).
    pub(crate) fn found(&self, find: Option<Shared<BTreeSet<String>>>) -> Self {
        Self {
            find,
            ..self.clone()
        }
    }

    /// Whether a search is on.
    fn searching(&self) -> bool {
        self.find.is_some()
    }

    /// The rows of `indices` to draw: all of them, or the books that match the search.
    fn shown(&self, books: &[BookListEntry], indices: &[usize]) -> Vec<usize> {
        indices
            .iter()
            .copied()
            .filter(|&index| {
                self.find
                    .as_ref()
                    .is_none_or(|found| found.contains(&books[index].id))
            })
            .collect()
    }

    fn row(&self, book: BookListEntry) -> AnyView {
        let row: &RowFactory = &**self.row;
        row(book)
    }

    fn count(&self, ids: &[String]) -> String {
        if self.searching() {
            return match_count(ids.len());
        }
        let count: &CountFactory = &**self.count;
        count(ids)
    }

    fn bulk(&self, label: &str, ids: Vec<String>) -> Option<AnyView> {
        let bulk = self.bulk.as_ref()?;
        let bulk: &BulkFactory = &**bulk;
        Some(bulk(label, ids))
    }
}

#[derive(Clone, Copy)]
enum SeriesLevel {
    Section,
    Subsection,
}

fn series_ids(books: &[BookListEntry], indices: &[usize]) -> Vec<String> {
    indices
        .iter()
        .map(|&index| books[index].id.clone())
        .collect()
}

fn series_count(render: &SeriesRender, ids: &[String]) -> impl Fn() -> String + Send + 'static {
    let render = render.clone();
    let ids = ids.to_vec();
    move || render.count(&ids)
}

fn series_rows(
    books: Shared<Vec<BookListEntry>>,
    indices: Vec<usize>,
    render: SeriesRender,
    clean_titles: bool,
) -> AnyView {
    indices
        .into_iter()
        .map(|index| {
            let mut book = books[index].clone();
            if clean_titles {
                book.title = display_title(&book);
            }
            render.row(book)
        })
        .collect_view()
        .into_any()
}

fn series_list(
    books: Shared<Vec<BookListEntry>>,
    indices: Vec<usize>,
    render: SeriesRender,
    clean_titles: bool,
) -> Shared<Box<ItemsFactory>> {
    Shared::new(Box::new(move || {
        let rows = series_rows(books.clone(), indices.clone(), render.clone(), clean_titles);
        view! { <ul class="book-directory">{rows}</ul> }.into_any()
    }))
}

/// A nested native disclosure inside the Adventures tier. `Class` names the level (an
/// Adventure Path, a season), and `data-series` gives the e2e selectors a stable value without
/// a second naming scheme.
#[allow(clippy::too_many_arguments)]
fn series_block(
    level: SeriesLevel,
    class: &'static str,
    data_series: String,
    label: String,
    count: impl Fn() -> String + Send + 'static,
    items: Shared<Box<ItemsFactory>>,
    bulk: Option<AnyView>,
    start_open: bool,
) -> AnyView {
    static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let serial = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let body_id = format!("adventure-series-{serial}");
    let controls = body_id.clone();
    let open = RwSignal::new(start_open);
    let built = RwSignal::new(start_open);
    let count_for = count;
    let toggle = view! {
        <button type="button" class="series-toggle" aria-controls=controls
            aria-expanded=move || if open.get() { "true" } else { "false" }
            on:click=move |_| {
                let next = !open.get_untracked();
                open.set(next);
                if next {
                    built.set(true);
                }
            }>
            {icons::tier_chevron()}
            <span class="series-name">{label}</span>
            <span class="series-count">{move || count_for()}</span>
        </button>
    };
    let heading = match level {
        SeriesLevel::Section => view! { <h3 class="series-head">{toggle}</h3> }.into_any(),
        SeriesLevel::Subsection => view! { <h4 class="series-head">{toggle}</h4> }.into_any(),
    };
    let head_row = match bulk {
        Some(bulk) => view! { <div class="series-head-row">{heading}{bulk}</div> }.into_any(),
        None => heading,
    };
    view! {
        <section class=class data-series=data_series>
            {head_row}
            <div id=body_id class="series-body" hidden=move || !open.get()>
                {move || built.get().then(|| {
                    let items: &ItemsFactory = &**items;
                    items()
                })}
            </div>
        </section>
    }
    .into_any()
}

/// The Adventures tier: Adventure Paths by path, Modules in one dated list, Pathfinder Society
/// by season, and a plain Other list for the publications with no series. Every series block
/// starts open inside the tier, so opening Adventures shows the same rows it did before the
/// grouping; a reader folds a path or a season to shorten the list.
pub(crate) fn adventure_tier_section(
    books: Vec<BookListEntry>,
    ids: Vec<String>,
    render: SeriesRender,
    library: Library,
) -> AnyView {
    let sections = adventure_sections(&books);
    let books = Shared::new(books);
    // A search keeps the series that hold a match, each with only its matches. The bulk button
    // of a series still names the whole series.
    let found = render.searching();
    let body = {
        let books = books.clone();
        let render = render.clone();
        move || {
            let mut blocks: Vec<AnyView> = Vec::new();
            // One series: its name, the rows to draw, and every book it holds.
            let paths: Vec<(String, Vec<usize>, Vec<usize>)> = sections
                .paths
                .iter()
                .filter_map(|NamedGroup { name, books: all }| {
                    let shown = render.shown(&books, all);
                    (!shown.is_empty()).then(|| (name.clone(), shown, all.clone()))
                })
                .collect();
            if !paths.is_empty() {
                let ap_ids: Vec<String> = paths
                    .iter()
                    .flat_map(|(_, shown, _)| series_ids(&books, shown))
                    .collect();
                let items: Shared<Box<ItemsFactory>> = {
                    let books = books.clone();
                    let render = render.clone();
                    Shared::new(Box::new(move || {
                        let children = paths
                            .iter()
                            .map(|(name, shown, all)| {
                                let child_ids = series_ids(&books, shown);
                                let rows =
                                    series_list(books.clone(), shown.clone(), render.clone(), true);
                                let bulk = render.bulk(name, series_ids(&books, all));
                                series_block(
                                    SeriesLevel::Subsection,
                                    "adventure-series",
                                    name.clone(),
                                    name.clone(),
                                    series_count(&render, &child_ids),
                                    rows,
                                    bulk,
                                    true,
                                )
                            })
                            .collect_view();
                        view! { {children} }.into_any()
                    }))
                };
                blocks.push(series_block(
                    SeriesLevel::Section,
                    "adventure-group",
                    "adventure-paths".to_string(),
                    "Adventure Paths".to_string(),
                    series_count(&render, &ap_ids),
                    items,
                    None,
                    true,
                ));
            }

            let modules = render.shown(&books, &sections.modules);
            if !modules.is_empty() {
                let module_ids = series_ids(&books, &modules);
                let rows = series_list(books.clone(), modules, render.clone(), true);
                let bulk = render.bulk("Modules", series_ids(&books, &sections.modules));
                blocks.push(series_block(
                    SeriesLevel::Section,
                    "adventure-group",
                    "modules".to_string(),
                    "Modules".to_string(),
                    series_count(&render, &module_ids),
                    rows,
                    bulk,
                    true,
                ));
            }

            let seasons: Vec<(u16, Vec<usize>, Vec<usize>)> = sections
                .seasons
                .iter()
                .filter_map(|SeasonGroup { season, books: all }| {
                    let shown = render.shown(&books, all);
                    (!shown.is_empty()).then(|| (*season, shown, all.clone()))
                })
                .collect();
            if !seasons.is_empty() {
                let society_ids: Vec<String> = seasons
                    .iter()
                    .flat_map(|(_, shown, _)| series_ids(&books, shown))
                    .collect();
                let items: Shared<Box<ItemsFactory>> = {
                    let books = books.clone();
                    let render = render.clone();
                    Shared::new(Box::new(move || {
                        let children = seasons
                            .iter()
                            .map(|(season, shown, all)| {
                                let season_ids = series_ids(&books, shown);
                                let label = format!("Season {season}");
                                let rows =
                                    series_list(books.clone(), shown.clone(), render.clone(), true);
                                let bulk = render.bulk(&label, series_ids(&books, all));
                                series_block(
                                    SeriesLevel::Subsection,
                                    "adventure-season",
                                    format!("season-{season}"),
                                    label,
                                    series_count(&render, &season_ids),
                                    rows,
                                    bulk,
                                    true,
                                )
                            })
                            .collect_view();
                        view! { {children} }.into_any()
                    }))
                };
                blocks.push(series_block(
                    SeriesLevel::Section,
                    "adventure-group",
                    "society".to_string(),
                    "Pathfinder Society".to_string(),
                    series_count(&render, &society_ids),
                    items,
                    None,
                    true,
                ));
            }

            let other = render.shown(&books, &sections.other);
            if !other.is_empty() {
                let other_ids = series_ids(&books, &other);
                let rows = series_list(books.clone(), other, render.clone(), false);
                blocks.push(series_block(
                    SeriesLevel::Section,
                    "adventure-group",
                    "other".to_string(),
                    "Other".to_string(),
                    series_count(&render, &other_ids),
                    rows,
                    None,
                    true,
                ));
            }
            blocks.into_iter().collect_view()
        }
    };

    let label = Tier::Adventures.label();
    let total = ids.len();
    let heading_id = "book-tier-adventures".to_string();
    let list_id = "book-tier-list-adventures".to_string();
    let labelled_by = heading_id.clone();
    let controls = list_id.clone();
    // A search opens every group that holds a match, whatever the reader had open, and what it
    // opens or folds is not remembered: the choice that the reader made before is back when the
    // search ends.
    let starts_open = found || group_is_open(Tier::Adventures);
    let open = RwSignal::new(starts_open);
    let built = RwSignal::new(starts_open);
    let revision = library.selection_revision();
    let active_ids = ids;
    let count_text = move || {
        revision.get();
        if found {
            return match_count(total);
        }
        let active = active_ids
            .iter()
            .filter(|id| library.book_active(id))
            .count();
        group_count_text(active, total)
    };
    view! {
        <section class="book-tier adventure-tier" aria-labelledby=labelled_by data-tier=label>
            <h2 class="book-group-head" id=heading_id>
                <button type="button" class="tier-toggle" aria-controls=controls
                    aria-expanded=move || if open.get() { "true" } else { "false" }
                    on:click=move |_| {
                        let next = !open.get_untracked();
                        open.set(next);
                        if next {
                            built.set(true);
                        }
                        if !found {
                            remember_group(Tier::Adventures, next);
                        }
                    }>
                    {icons::tier_chevron()}
                    <span class="tier-name">{label}</span>
                    <span class="tier-active">{count_text}</span>
                </button>
            </h2>
            <div class="adventure-series-groups" id=list_id hidden=move || !open.get()>
                {move || built.get().then(&body)}
            </div>
        </section>
    }
    .into_any()
}

/// The tier groups of Books and Manage books, from one list of rows. Each group is empty-checked
/// first: a search leaves out the groups with no match, so they are not in the accessibility
/// tree. A page draws a row with `render`, and a search is on while `render` holds one.
pub(crate) fn groups_view(
    rows: &Shared<Vec<BookListEntry>>,
    render: &SeriesRender,
    library: &Library,
) -> AnyView {
    let found = render.searching();
    book_groups(rows)
        .into_iter()
        .filter_map(|group| {
            let tier = group.tier;
            let shown = render.shown(rows, &group.books);
            if shown.is_empty() {
                return None;
            }
            let ids = series_ids(rows, &shown);
            if tier == Tier::Adventures {
                let books = group.books.iter().map(|&i| rows[i].clone()).collect();
                return Some(adventure_tier_section(
                    books,
                    ids,
                    render.clone(),
                    library.clone(),
                ));
            }
            // Rows are built when the group opens; see `tier_section`.
            let lazy_rows = rows.clone();
            let lazy_render = render.clone();
            let items = move || {
                shown
                    .iter()
                    .map(|&i| lazy_render.row(lazy_rows[i].clone()))
                    .collect_view()
                    .into_any()
            };
            Some(tier_section(tier, ids, items, library.clone(), found))
        })
        .collect_view()
        .into_any()
}

/// The rows of both pages: one per publication, with its entry count.
pub(crate) fn book_rows(library: &Library) -> Vec<BookListEntry> {
    // One cached pass over the catalog gives every row its count. Counting per row rescanned
    // the whole catalog for each publication and stalled the page for seconds.
    let counts = library.source_entry_counts();
    library
        .sources()
        .iter()
        .map(|source| BookListEntry {
            id: source.id.clone(),
            title: source.title.clone(),
            category: source.category.clone(),
            publication_date: source.publication_date.clone(),
            count: counts.get(&source.id).copied().unwrap_or(0),
            third_party: source.third_party,
            series_kind: source.series_kind,
            series: source.series.clone(),
            series_number: source.series_number.clone(),
            season: source.season,
        })
        .collect()
}

/// The publication directory: a heading, one live count line, the `Find a book` field beside a
/// link to Manage books, and one link row per book in the tier groups. There is one order (tier
/// order, oldest first) and no sort control; a search narrows the rows and keeps that order. The
/// checkboxes and the presets live on Manage books.
#[component]
pub fn Books() -> impl IntoView {
    set_title("Books");
    let library = use_library();
    // Back from Manage books lands here: Done asks for focus on the link it was left from.
    if take_link_focus() {
        focus_after_frame(MANAGE_LINK_ID);
    }
    let rows = Shared::new(book_rows(&library));
    let total = rows.len();
    // The line above the groups reads the route: an old address of a removed book is this page.
    let route = use_route();
    let removed = move || matches!(route.get(), Route::BookRemoved(_));
    // The count line names the preset that the active set matches, or Custom.
    let revision = library.selection_revision();
    let count_library = library.clone();
    let count_line = move || {
        revision.get();
        let sources = count_library.sources();
        let active = sources
            .iter()
            .filter(|source| count_library.book_active(&source.id))
            .count();
        let books = book_presets::books_of(sources);
        let preset = book_presets::matching(&books, |id| count_library.book_active(id));
        book_presets::count_line(active, total, Some(book_presets::name_or_custom(preset)))
    };
    // The rows of a closed group are built when it opens, so a mount builds one group's rows.
    let row_library = library.clone();
    let row: Box<RowFactory> = Box::new(move |row| book_row(row, row_library.clone()));
    // A series uses the tier's count form, and follows the selection as the tier's count does.
    let series_library = library.clone();
    let series_revision = library.selection_revision();
    let count: Box<CountFactory> = Box::new(move |ids: &[String]| {
        series_revision.get();
        let active = ids
            .iter()
            .filter(|id| series_library.book_active(id))
            .count();
        group_count_text(active, ids.len())
    });
    let render = SeriesRender::new(row, count, None);
    let find = Find::new(FindPage::Books);
    let matched = book_find::matched(rows.clone(), find.needle);
    let groups = {
        let (rows, library) = (rows.clone(), library.clone());
        move || groups_view(&rows, &render.found(matched.get()), &library)
    };
    let topics = {
        let library = library.clone();
        let revision = library.selection_revision();
        move || {
            revision.get();
            // Find a book looks for books, and a topic page is in none.
            if matched.get().is_some() {
                return ().into_any();
            }
            topic_group(&library)
        }
    };
    let found = move || matched.get().map_or(0, |ids| ids.len());
    view! {
        <div class="wide">
            <h1>"Books"</h1>
            {move || removed().then(|| view! {
                <p class="notice" role="status" data-testid="book-removed">{BOOK_REMOVED_LINE}</p>
            })}
            <p class="muted books-count" aria-live="polite">{count_line}</p>
            <div class="filter-row book-find-row">
                {find.field()}
                <a class="page-link" id=MANAGE_LINK_ID href=Route::books_manage().href()
                    on:click=open_from_books>
                    <span>"Manage books"</span>
                    {icons::chevron_right_large()}
                </a>
            </div>
            {find.status(found)}
            {groups}
            {topics}
        </div>
    }
}

/// The line above Books when an old address named a book that was removed from the library.
/// Its entries are not gone: each sits in the printed book it came from.
pub const BOOK_REMOVED_LINE: &str =
    "That book is no longer in the library. Its entries are still in the books they came from.";

/// The count at the right of a group heading: `31 books` when every book in it is active,
/// otherwise `28 of 31 active` (including `0 of 151 active`).
pub fn group_count_text(active: usize, total: usize) -> String {
    if active == total {
        format!(
            "{} {}",
            fmt::count(total),
            if total == 1 { "book" } else { "books" }
        )
    } else {
        format!("{} of {} active", fmt::count(active), fmt::count(total))
    }
}

/// One tier: an `h2` that holds a disclosure button (a chevron, the name, and a muted count of
/// active books), then the rows. The button is the only control; there is no group action of any
/// kind, and the presets on Manage books are the only bulk change. Rulebooks start open and the
/// other groups closed; the reader's choice is kept for the session ([`remember_group`]).
///
/// A closed group holds an empty list: `items` runs when the group first opens, so a mount builds
/// the rows of the open groups only. The rows stay after the group closes again, so reopening
/// costs nothing, and a group that starts open still has its rows on the first paint (Back to
/// Books restores the scroll position of a group the reader left open).
pub(crate) fn tier_section(
    tier: Tier,
    ids: Vec<String>,
    items: impl Fn() -> AnyView + Send + 'static,
    library: Library,
    found: bool,
) -> AnyView {
    let total = ids.len();
    let revision = library.selection_revision();
    let active_ids = ids;
    let count_text = move || {
        revision.get();
        if found {
            return match_count(total);
        }
        let active = active_ids
            .iter()
            .filter(|id| library.book_active(id))
            .count();
        group_count_text(active, total)
    };
    group_section(
        "book-tier",
        tier.label(),
        Box::new(count_text),
        found || group_is_open(tier),
        Box::new(move |open| {
            if !found {
                remember_group(tier, open);
            }
        }),
        Box::new(items),
    )
}

/// The heading and the rows of one group on Books or Manage books. See [`tier_section`] for how it
/// opens; `remember` hears each choice of the reader. `class` names the section, because only a
/// group of books is a `book-tier`.
fn group_section(
    class: &'static str,
    label: &'static str,
    count_text: Box<dyn Fn() -> String + Send>,
    starts_open: bool,
    remember: Box<dyn Fn(bool) + Send>,
    items: Box<dyn Fn() -> AnyView + Send>,
) -> AnyView {
    let slug = label.to_ascii_lowercase().replace(' ', "-");
    let heading_id = format!("book-tier-{slug}");
    let list_id = format!("book-tier-list-{slug}");
    let labelled_by = heading_id.clone();
    let controls = list_id.clone();
    let open = RwSignal::new(starts_open);
    let built = RwSignal::new(starts_open);
    view! {
        <section class=class aria-labelledby=labelled_by data-tier=label>
            <h2 class="book-group-head" id=heading_id>
                <button type="button" class="tier-toggle" aria-controls=controls
                    aria-expanded=move || if open.get() { "true" } else { "false" }
                    on:click=move |_| {
                        let next = !open.get_untracked();
                        open.set(next);
                        if next {
                            built.set(true);
                        }
                        remember(next);
                    }>
                    {icons::tier_chevron()}
                    <span class="tier-name">{label}</span>
                    <span class="tier-active">{count_text}</span>
                </button>
            </h2>
            <ul class="book-directory" id=list_id hidden=move || !open.get()>
                {move || built.get().then(&items)}
            </ul>
        </section>
    }
    .into_any()
}

thread_local! {
    /// Whether the reader left `Rules by topic` open on this visit.
    static TOPICS_OPEN: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// The topic pages that the reader sees, A to Z (#989). They only list rules of several books, so
/// no book holds them and no book's Contents leads to them.
fn topic_pages(entries: &[EntryStub], visible: impl Fn(&EntryStub) -> bool) -> Vec<&EntryStub> {
    let mut pages: Vec<&EntryStub> = entries
        .iter()
        .filter(|stub| !stub.listed_books.is_empty() && visible(stub))
        .collect();
    cast_iron_sort::sort_by_cached_key(&mut pages, |stub| sort_key(&stub.title));
    pages
}

/// The last group of Books: the topic pages, one link row each with no book. Nothing at all while
/// the reader sees no topic page.
fn topic_group(library: &Library) -> AnyView {
    let pages: Vec<(String, String)> = topic_pages(&library.catalog().entries, |stub| {
        library.is_stub_active(stub)
    })
    .into_iter()
    .map(|stub| (Route::entry(stub.id.clone()).href(), stub.title.clone()))
    .collect();
    if pages.is_empty() {
        return ().into_any();
    }
    let count = fmt::pluralize(pages.len(), "page", "pages");
    let items = move || {
        pages
            .iter()
            .cloned()
            .map(|(href, title)| {
                view! {
                    <li class="topic-item">
                        <a class="book-card" href=href>
                            <span class="book-card-text">
                                <span class="cat-name">{title}</span>
                            </span>
                            {icons::book_chevron()}
                        </a>
                    </li>
                }
            })
            .collect_view()
            .into_any()
    };
    group_section(
        "topic-tier",
        "Rules by topic",
        Box::new(move || count.clone()),
        TOPICS_OPEN.get(),
        Box::new(|open| TOPICS_OPEN.set(open)),
        Box::new(items),
    )
}

/// The facets with one value changed: `value` replaces the field's value, and `None` removes the
/// field. The other fields keep theirs, so two menus on one page do not undo each other.
pub fn facets_with(
    current: &[(String, String)],
    field: &str,
    value: Option<&str>,
) -> Vec<(String, String)> {
    let mut next: Vec<(String, String)> = current
        .iter()
        .filter(|(f, _)| f != field)
        .cloned()
        .collect();
    if let Some(value) = value {
        next.push((field.to_string(), value.to_string()));
    }
    next
}

/// The choices of a menu from the index's values: the label as the page says it, the count,
/// and the filtered list each one opens.
fn menu_options(
    kind: EntryKind,
    spec: &MenuSpec,
    current: &[(String, String)],
    source: Option<String>,
    values: &[(String, u32)],
) -> Vec<MenuOption> {
    values
        .iter()
        .map(|(value, count)| MenuOption {
            value: value.clone(),
            label: facet_label(spec.field, value),
            count: *count,
            href: Route::browse_kind_facets(kind, facets_with(current, spec.field, Some(value)))
                .with_source(source.clone())
                .href(),
        })
        .collect()
}

type FacetValues = ReadSignal<Option<Result<Vec<(String, u32)>, LibraryError>>, LocalStorage>;

/// One filter menu, as the button for the filter row and the panel that goes under the row.
/// Both read the values of the facet from the search index, which the page loads once.
fn filter_menu(
    library: &Library,
    kind: EntryKind,
    spec: MenuSpec,
    state: MenuState,
    applied: &[(String, String)],
    source: Option<String>,
    focus: bool,
) -> (AnyView, AnyView) {
    let values: FacetValues = {
        let library = library.clone();
        local_resource(async move {
            library
                .discovery()
                .facet_values(spec.field)
                .await
                .map(|mut values| {
                    sort_facet_pairs(spec.field, &mut values);
                    values
                })
        })
    };
    let value = applied
        .iter()
        .find(|(field, _)| field == spec.field)
        .map(|(_, value)| value.clone());
    let applied_for_text = applied.to_vec();
    let value_for_text = value.clone();
    let source_for_text = source.clone();
    let text = Signal::derive(move || {
        values.with(|loaded| match loaded {
            None => None,
            Some(Err(_)) => Some(trigger_text(&spec, None)),
            Some(Ok(values)) => {
                let options = menu_options(
                    kind,
                    &spec,
                    &applied_for_text,
                    source_for_text.clone(),
                    values,
                );
                Some(trigger_text(
                    &spec,
                    current_option(&options, value_for_text.as_deref()),
                ))
            }
        })
    });
    let value_for_narrowed = value.clone();
    let applied_for_narrowed = applied.to_vec();
    let source_for_narrowed = source.clone();
    let narrowed = Signal::derive(move || {
        values.with(|loaded| match loaded {
            Some(Ok(values)) => {
                let options = menu_options(
                    kind,
                    &spec,
                    &applied_for_narrowed,
                    source_for_narrowed.clone(),
                    values,
                );
                current_option(&options, value_for_narrowed.as_deref()).is_some()
            }
            _ => false,
        })
    });
    let applied_for_panel = applied.to_vec();
    let source_for_panel = source.clone();
    let all_href = Route::browse_kind_facets(kind, facets_with(applied, spec.field, None))
        .with_source(source.clone())
        .href();
    let button = move || {
        values.with(|loaded| match loaded {
            // The filters could not be loaded: the hint under the row says so.
            Some(Err(_)) => None,
            Some(Ok(values)) if values.is_empty() => None,
            _ => Some(view! { <FilterMenuButton spec state text narrowed focus /> }),
        })
    };
    let panel = move || {
        values.with(|loaded| match loaded {
            Some(Ok(values)) if !values.is_empty() => {
                let options = menu_options(
                    kind,
                    &spec,
                    &applied_for_panel,
                    source_for_panel.clone(),
                    values,
                );
                Some(view! {
                    <FilterMenuPanel spec state options current=value.clone() all_href=all_href.clone() />
                }.into_any())
            }
            Some(Err(_)) => Some(view! {
                <p class="hint">"The filters could not be loaded. Search still works."</p>
            }
            .into_any()),
            _ => None,
        })
    };
    (
        view! { <div class="filter-menu">{button}</div> }.into_any(),
        panel.into_any(),
    )
}

/// The class-option group menu. Its choices and labels come from `option-groups.json`, because
/// the search index has no `group` field: a slug such as `arcane-discovery` does not print as
/// `Arcane discoveries`. A group with no option in the active books is left out, except the one
/// the URL selects, so the button can still name it.
fn class_option_menu(
    library: &Library,
    kind: EntryKind,
    spec: MenuSpec,
    state: MenuState,
    applied: &[(String, String)],
    source: Option<String>,
    focus: bool,
) -> (AnyView, AnyView) {
    let wanted = applied
        .iter()
        .find(|(field, _)| field == spec.field)
        .map(|(_, value)| value.clone());
    let applied_for_values = applied.to_vec();
    let source_for_values = source.clone();
    let wanted_for_values = wanted.clone();
    let values: ReadSignal<Option<Result<Vec<MenuOption>, LibraryError>>, LocalStorage> = {
        let library = library.clone();
        local_resource(async move {
            let Some(index) = library.option_groups().await? else {
                return Ok(Vec::new());
            };
            let discovery = library.discovery();
            let mut options: Vec<MenuOption> = index
                .groups
                .iter()
                .filter_map(|group| {
                    let count = group
                        .entries
                        .iter()
                        .filter(|id| discovery.is_eligible(id.as_str()))
                        .count();
                    if count == 0 && wanted_for_values.as_deref() != Some(group.slug.as_str()) {
                        return None;
                    }
                    Some(MenuOption {
                        value: group.slug.clone(),
                        label: group.label.clone(),
                        count: u32::try_from(count).unwrap_or(u32::MAX),
                        href: Route::browse_kind_facets(
                            kind,
                            facets_with(&applied_for_values, spec.field, Some(group.slug.as_str())),
                        )
                        .with_source(source_for_values.clone())
                        .href(),
                    })
                })
                .collect();
            cast_iron_sort::sort_by_key(&mut options, |option| option.label.to_lowercase());
            Ok(options)
        })
    };
    let value_for_text = wanted.clone();
    let text = Signal::derive(move || {
        values.with(|loaded| match loaded {
            None => None,
            Some(Err(_)) => Some(trigger_text(&spec, None)),
            Some(Ok(options)) => Some(trigger_text(
                &spec,
                current_option(options, value_for_text.as_deref()),
            )),
        })
    });
    let value_for_narrowed = wanted.clone();
    let narrowed = Signal::derive(move || {
        values.with(|loaded| match loaded {
            Some(Ok(options)) => current_option(options, value_for_narrowed.as_deref()).is_some(),
            _ => false,
        })
    });
    let all_href = Route::browse_kind_facets(kind, facets_with(applied, spec.field, None))
        .with_source(source)
        .href();
    let button = move || {
        values.with(|loaded| match loaded {
            Some(Err(_)) => None,
            Some(Ok(options)) if options.is_empty() => None,
            _ => Some(view! { <FilterMenuButton spec state text narrowed focus /> }),
        })
    };
    let panel = move || {
        values.with(|loaded| {
            match loaded {
            Some(Ok(options)) if !options.is_empty() => Some(
                view! {
                    <FilterMenuPanel spec state options=options.clone() current=wanted.clone()
                        all_href=all_href.clone() />
                }
                .into_any(),
            ),
            Some(Err(_)) => Some(
                view! { <p class="hint">"The filters could not be loaded. Search still works."</p> }
                    .into_any(),
            ),
            _ => None,
        }
        })
    };
    (
        view! { <div class="filter-menu">{button}</div> }.into_any(),
        panel.into_any(),
    )
}

/// The filter row of a list page: the filter menus on the left, the related pages as plain
/// links on the right, and each menu's panel under the row.
#[component]
fn Lenses(
    kind: EntryKind,
    /// The facets that narrow the list now.
    applied: Vec<(String, String)>,
    /// The book the list is limited to, kept by every filter link.
    source: Option<String>,
    /// The field of the menu whose choice just opened this page, if any.
    focus: Option<&'static str>,
) -> impl IntoView {
    let all = categories::lenses(kind);
    if all.is_empty() {
        return ().into_any();
    }
    let library = use_library();
    let mut buttons = Vec::new();
    let mut panels = Vec::new();
    let mut states = Vec::new();
    let mut links = Vec::new();
    for lens in all {
        match lens {
            Lens::Menu(spec) => {
                let menu_focus = focus == Some(spec.field);
                let (state, source) = (MenuState::new(), source.clone());
                states.push(state);
                let (button, panel) = if kind == EntryKind::ClassOption
                    && spec.field == categories::CLASS_OPTION_GROUP_MENU.field
                {
                    class_option_menu(&library, kind, spec, state, &applied, source, menu_focus)
                } else {
                    filter_menu(&library, kind, spec, state, &applied, source, menu_focus)
                };
                buttons.push(button);
                panels.push(panel);
            }
            Lens::Link { label, route } => {
                // The spell and feat pages need the schema-3 files; an old library has none.
                let usable = match route {
                    Route::Spells => library.has_spell_lists(),
                    Route::FeatChains { .. } => library.has_relations(),
                    _ => true,
                };
                if usable {
                    links.push((label, route));
                }
            }
        }
    }
    one_open(&states);
    let companions = animal_companion::is_list(kind, &applied);
    if companions {
        let overview = animal_companion::overview_id();
        if library.stub(&overview).is_some() {
            links.push(("Companion rules", Route::entry(overview)));
        }
    }
    let row = (!buttons.is_empty() || !links.is_empty()).then(|| {
        let links = links
            .into_iter()
            .map(|(label, route)| {
                view! {
                    <a class="page-link" href=route.href()>
                        <span>{label}</span>
                        {icons::chevron_right_large()}
                    </a>
                }
            })
            .collect_view();
        view! { <div class="filter-row" class:companion-filters=companions>{buttons}{links}</div> }
    });
    view! {
        <div class="lenses">
            {row}
            {panels}
        </div>
    }
    .into_any()
}

/// Kinds with more entries than this open one letter group at a time. Shorter kinds stay a
/// plain list.
pub(crate) const GROUP_THRESHOLD: usize = 200;

thread_local! {
    /// Set when the book pill is removed, so the rebuilt list puts focus on its first filter
    /// control. The page is rebuilt for the new route, so the request has to outlive it.
    static FOCUS_FILTER_NEXT: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

pub(crate) fn request_filter_focus() {
    FOCUS_FILTER_NEXT.with(|flag| flag.set(true));
}

/// Reads and clears the request left by the book pill. Called once while a list page is built.
pub(crate) fn take_filter_focus() -> bool {
    FOCUS_FILTER_NEXT.with(|flag| flag.replace(false))
}

fn focus_element(element: &web_sys::Element) {
    let Some(element) = element.clone().dyn_into::<web_sys::HtmlElement>().ok() else {
        return;
    };
    let options = web_sys::FocusOptions::new();
    options.set_prevent_scroll(true);
    let _ = element.focus_with_options(&options);
}

/// Focuses the first filter control, or the H1 when the page has none. A filter button is
/// disabled until its choices load, so wait while one is present, then fall back to the H1.
pub(crate) fn focus_first_filter(tries: u32) {
    let Some(document) = web_sys::window().and_then(|window| window.document()) else {
        return;
    };
    if let Some(control) = document
        .query_selector(".filter-btn:not([disabled])")
        .ok()
        .flatten()
    {
        focus_element(&control);
        return;
    }
    let pending = document
        .query_selector(".filter-btn")
        .ok()
        .flatten()
        .is_some();
    if pending && tries > 0 {
        request_animation_frame(move || focus_first_filter(tries - 1));
        return;
    }
    // The shell focuses <main> one frame after the route change. Wait it out, as the Active
    // books H1 does, so the heading keeps focus.
    focus_heading_later();
}

pub(crate) fn focus_heading_later() {
    request_animation_frame(|| {
        request_animation_frame(|| {
            let Some(heading) = web_sys::window()
                .and_then(|window| window.document())
                .and_then(|document| document.query_selector("main h1").ok().flatten())
            else {
                return;
            };
            focus_element(&heading);
        });
    });
}

/// The count line under a list page's title: `3,583 feats`, `1 feat`. It names the kind, so it
/// reads as the size of this list. The counts are totals for the active books.
pub fn kind_count_line(kind: EntryKind, n: usize) -> String {
    let noun = if n == 1 {
        kind_name(kind).to_lowercase()
    } else {
        kind.label().to_lowercase()
    };
    format!("{} {noun}", fmt::count(n))
}

/// The jump bar for a long kind. It is one wrapping row on desktop and one horizontally
/// scrolling row on phones, where a wrapped sticky bar would cover too much of the viewport.
#[component]
pub(crate) fn LetterNav(
    /// The list as it is shown. Every link keeps its filters and its order.
    base: Route,
    keys: Vec<GroupKey>,
    selected: Option<GroupKey>,
) -> impl IntoView {
    let nav_label = match keys.first() {
        Some(GroupKey::Rating(_)) => "Jump to challenge rating",
        Some(GroupKey::Price(_)) => "Jump to price",
        _ => "Jump to letter",
    };
    crate::views::util::effect(move || {
        // Keep the open letter visible in the phone's single scrolling row. Read the DOM
        // directly: a pending frame against a disposed NodeRef would panic after remount.
        let Some(document) = web_sys::window().and_then(|window| window.document()) else {
            return;
        };
        let Some(nav) = document
            .query_selector(".letter-nav")
            .ok()
            .flatten()
            .and_then(|element| element.dyn_into::<web_sys::HtmlElement>().ok())
        else {
            return;
        };
        let Some(link) = document
            .query_selector(".letter-btn[aria-current='true']")
            .ok()
            .flatten()
            .and_then(|element| element.dyn_into::<web_sys::HtmlElement>().ok())
        else {
            return;
        };
        let target = link.offset_left() - (nav.client_width() - link.client_width()) / 2;
        nav.set_scroll_left(target.max(0));
    });
    let links = keys
        .into_iter()
        .map(|key| {
            let label = key.short();
            let jump_label = key.heading();
            let href = base.with_group(Some(key)).href();
            let current = Some(key) == selected;
            if current {
                view! {
                    <li>
                        <a
                            class="letter-btn"
                            href=href
                            aria-current="true"
                            aria-label=format!("Jump to {jump_label}")
                        >{label}</a>
                    </li>
                }
                .into_any()
            } else {
                view! {
                    <li>
                        <a class="letter-btn" href=href aria-label=format!("Jump to {jump_label}")>
                            {label}
                        </a>
                    </li>
                }
                .into_any()
            }
        })
        .collect_view();
    view! {
        <nav class="letter-nav" aria-label=nav_label>
            <ul>{links}</ul>
        </nav>
    }
}

/// A row's muted line with its note in front: `1,500 gp · Core Rulebook`.
fn noted(note: Option<&str>, line: Option<String>) -> Option<String> {
    match (note, line) {
        (Some(note), Some(line)) => Some(format!("{note} · {line}")),
        (note, line) => line.or_else(|| note.map(str::to_owned)),
    }
}

/// An A to Z list. A long kind groups its rows by first letter and renders only the selected
/// group, so a 3,000-entry category no longer puts every link in the document. Short kinds
/// render as one flat list.
#[component]
pub(crate) fn AzList(
    kind: EntryKind,
    /// The list as it is shown. The link of a closed group keeps its filters and its order.
    base: Route,
    /// Set for a feat list, whose rows carry more than a title and a book.
    #[prop(optional_no_strip)]
    feats: Option<FeatRows>,
    groups: Vec<(GroupKey, Vec<usize>)>,
    stubs: Vec<EntryStub>,
    source_titles: Vec<Option<String>>,
    show_source: bool,
    /// Who each row's parent is, so a row can name it and a fold can keep two rules apart.
    /// `None` for a kind with no parent, and for a list that the parent's own menu narrows.
    parents: Option<Shared<ParentMap>>,
    /// What each row's muted line starts with, such as its price in price order. Printings of
    /// one rule fold only while they say the same.
    #[prop(optional_no_strip)]
    notes: Option<Shared<Vec<Option<String>>>>,
    selected: Option<GroupKey>,
    focus: bool,
    /// The rows and the headings of the list that adds to the encounter. Each entry has a row of
    /// its own there, because a press adds that one.
    #[prop(optional_no_strip)]
    adds: Option<Adds>,
) -> impl IntoView {
    let groups = Shared::new(groups);
    let stubs = Shared::new(stubs);
    let companions = match &base {
        Route::BrowseKind { facets, .. } => animal_companion::is_list(kind, facets),
        _ => false,
    };
    let source_titles = Shared::new(source_titles);
    let library = use_library();

    // One list item per entry, with printings of one rule folded into one disclosure. The
    // indices belong to one letter group, or to the whole list when the kind is short. The
    // fold and the order follow the parents, which the list has before it builds a row.
    // The group still counts source records, so the counts match the category total.
    let rows_for = {
        let stubs = stubs.clone();
        let source_titles = source_titles.clone();
        let adds = adds.clone();
        move |indices: &[usize]| {
            if let Some(adds) = &adds {
                let rows = indices.iter();
                let rows = rows.map(|&i| view! { <li>{adds.row(i, &stubs[i])}</li> }.into_any());
                return rows.collect();
            }
            // Only the open letter needs comparison facts. Keep the row links available while
            // their summaries are read from the installed library.
            let summaries = companions.then(|| {
                let ids: Vec<EntryId> = indices.iter().map(|&i| stubs[i].id.clone()).collect();
                let library = library.clone();
                local_resource(async move {
                    let rows = library
                        .read_entries(&ids, animal_companion::summary)
                        .await
                        .unwrap_or_default();
                    let mut summaries = HashMap::with_capacity(rows.len());
                    summaries.extend(rows);
                    summaries
                })
            });
            let parent_of = |stub: &EntryStub| -> Option<Parent> {
                parents.as_ref().and_then(|map| map.get(&stub.id)).cloned()
            };
            let mut order = indices.to_vec();
            if parents.is_some() {
                // Rows of one title sort by their parent's title, then by id. The rows come in
                // list order, which places a modifier title after its base, so a run of equal
                // titles is the unit to keep in place, not the title's own spelling.
                let mut run = HashMap::with_capacity(order.len());
                let mut current = 0_usize;
                let mut last: Option<String> = None;
                for &i in &order {
                    let title = sort_key(&stubs[i].title);
                    if last.as_deref() != Some(title.as_str()) {
                        current += 1;
                        last = Some(title);
                    }
                    run.insert(i, current);
                }
                cast_iron_sort::sort_by_cached_key(&mut order, |&i| {
                    let stub = &stubs[i];
                    (
                        run[&i],
                        parent_of(stub).map(|parent| sort_key(&parent.title)),
                        stub.id.clone(),
                    )
                });
            }
            // Only rows of this group fold: in rating order, printings of one title with two
            // ratings are rows of two groups.
            let note_of = |i: usize| notes.as_ref().and_then(|notes| notes[i].as_deref());
            let variant = |&i: &usize| {
                let stub = &stubs[i];
                SourceVariant {
                    id: stub.id.clone(),
                    title: stub.title.clone(),
                    source: source_titles[i]
                        .clone()
                        .unwrap_or_else(|| "Source".to_string()),
                    kind: stub.kind,
                    parent: parent_of(stub),
                    order: library.printing_order(stub),
                }
            };
            let presentation_groups: Vec<_> = order
                .chunk_by(|&a, &b| note_of(a) == note_of(b))
                .flat_map(|run| group_variants(run.iter().map(variant).collect()))
                .collect();
            let variant_group_by_id = presentation_groups
                .iter()
                .enumerate()
                .flat_map(|(group_index, group)| {
                    group
                        .variants
                        .iter()
                        .map(move |v| (v.id.clone(), group_index))
                })
                .collect::<std::collections::HashMap<_, _>>();
            let entry_index_by_id = order
                .iter()
                .map(|&index| (stubs[index].id.clone(), index))
                .collect::<std::collections::HashMap<_, _>>();
            let mut rendered = Vec::<AnyView>::new();
            let mut consumed = std::collections::HashSet::new();
            for i in order {
                if !consumed.insert(i) {
                    continue;
                }
                let stub = &stubs[i];
                let group = variant_group_by_id
                    .get(&stub.id)
                    .and_then(|group_index| presentation_groups.get(*group_index));
                if let Some(group) = group.filter(|g| g.variants.len() > 1) {
                    for variant in &group.variants {
                        if let Some(index) = entry_index_by_id.get(&variant.id) {
                            consumed.insert(*index);
                        }
                    }
                    let line =
                        row_parents::line(row_parents::is_alternate(stub), group.parent(), None);
                    let line = noted(note_of(i), line).unwrap_or_default();
                    let prerequisites = feats
                        .iter()
                        .flat_map(|feats| group.variants.iter().map(|v| feats.prerequisites(&v.id)))
                        .collect();
                    rendered.push(
                        view! {
                            <li><SourceVariants group=group.clone() line prerequisites /></li>
                        }
                        .into_any(),
                    );
                } else {
                    let source = source_titles[i].clone();
                    rendered.push(match &feats {
                        Some(feats) => feat_row(stub, source, show_source, feats).into_any(),
                        None => {
                            let book = show_source.then_some(source).flatten();
                            let line = row_parents::line(
                                row_parents::is_alternate(stub),
                                parent_of(stub).as_ref(),
                                book.as_deref(),
                            );
                            entry_row(stub, noted(note_of(i), line), summaries).into_any()
                        }
                    });
                }
            }
            rendered
        }
    };

    // Short lists keep the plain, ungrouped list. In another order than the name the rows alone
    // do not show the groups, so the headings stay, with every group open.
    let short = stubs.len() <= GROUP_THRESHOLD;
    let by_name = !matches!(
        groups.first(),
        Some((GroupKey::Rating(_) | GroupKey::Price(_), _))
    );
    if short && by_name {
        let indices: Vec<usize> = (0..stubs.len()).collect();
        let rows = move || rows_for(&indices);
        return view! { <ul class="entry-list">{rows}</ul> }.into_any();
    }

    if focus && let Some(key) = selected {
        // The route frame scrolls to the top and focuses <main> in the next frame, so wait one
        // more frame before moving focus to the group heading. Query the DOM by id: a pending
        // frame against a disposed NodeRef would panic when the route changes again.
        let heading_id = format!("{}-heading", key.dom_id());
        // Taken before the list is drawn: the reader can focus a control before the effect runs.
        let mut ticket = Some(FocusTicket::take());
        crate::views::util::effect(move || {
            let heading_id = heading_id.clone();
            let Some(ticket) = ticket.take() else {
                return;
            };
            request_animation_frame(move || {
                request_animation_frame(move || {
                    let Some(heading) = web_sys::window()
                        .and_then(|window| window.document())
                        .and_then(|document| document.get_element_by_id(&heading_id))
                        .and_then(|element| element.dyn_into::<web_sys::HtmlElement>().ok())
                    else {
                        return;
                    };
                    // Back returns the focus to the row that the reader left by, and a control that
                    // the reader has focused by now keeps it.
                    if !route::restores_offset() && !ticket.reader_moved_focus() {
                        let _ = heading.focus();
                    }
                });
            });
        });
    }

    let rows_for = Shared::new(rows_for);
    let sections = groups
        .iter()
        .map(|(key, indices)| {
            let n = indices.len();
            let count = kind_count_line(kind, n);
            let label = key.heading();
            let dom_id = key.dom_id();
            let count = match adds.as_ref().and_then(|adds| adds.heading(*key)) {
                Some(fit) => fit,
                None => Signal::stored(count),
            };
            if short || Some(*key) == selected {
                let (rows_for, indices) = (rows_for.clone(), indices.clone());
                let rows = move || rows_for(&indices);
                view! {
                    <section class="letter-group" id=dom_id data-letter=label.clone()>
                        <h2 class="letter-head" id=format!("{dom_id}-heading") tabindex="-1">
                            {label.clone()}<span class="letter-count">" "{count}</span>
                        </h2>
                        <ul class="entry-list">{rows}</ul>
                    </section>
                }
                .into_any()
            } else {
                let href = base.with_group(Some(*key)).href();
                let group_name = {
                    let label = label.clone();
                    move || format!("{label}, {}", count.get())
                };
                view! {
                    <section class="letter-group" id=dom_id data-letter=label.clone()>
                        <h2 class="letter-head">
                            // The whole collapsed row is the one link to this letter.
                            <a class="letter-head-link" href=href aria-label=group_name>
                                {label.clone()}<span class="letter-count">" "{count}</span>
                                {icons::chevron_right("letter-head-chevron")}
                            </a>
                        </h2>
                    </section>
                }
                .into_any()
            }
        })
        .collect_view();

    view! { {sections} }.into_any()
}

/// The count line of a narrowed list: `1,324 of 3,583 feats`. The value that narrows it is in
/// the filter button, so the line does not repeat it.
pub fn narrowed_count_line(kind: EntryKind, shown: usize, total: usize) -> String {
    format!("{} of {}", fmt::count(shown), kind_count_line(kind, total))
}

/// What a narrowed list says when nothing is left: `No Combat feats in your active books.`
pub fn empty_filter_line(kind: EntryKind, applied: &[(String, String)]) -> String {
    let scope = Scope {
        kind,
        facets: applied.to_vec(),
        source: None,
        source_title: None,
    };
    format!("No {} in your active books.", scope.label())
}

/// The count line of a book-filtered list. It counts the book's set and never repeats the book
/// name: `626 spells` for the book alone, `48 of 626 spells` once a facet narrows that set.
pub fn book_count_line(
    kind: EntryKind,
    shown: usize,
    total: usize,
    facet_narrowed: bool,
) -> String {
    if facet_narrowed {
        narrowed_count_line(kind, shown, total)
    } else {
        kind_count_line(kind, total)
    }
}

/// What a book-filtered list says when the book has none of the kind: `No spells in Core
/// Rulebook.`
pub fn book_empty_line(kind: EntryKind, book: &str) -> String {
    format!("No {} in {book}.", kind.label().to_lowercase())
}

/// The way out of a book's empty kind list: `Browse all spells`.
pub fn browse_all_label(kind: EntryKind) -> String {
    format!("Browse all {}", kind.label().to_lowercase())
}

/// The notice for a source id that the library does not publish. It is never a missing page, so
/// a bookmark survives a renamed book. It says what the page does instead, and shows no id.
pub fn unknown_source_notice(kind: EntryKind) -> String {
    format!(
        "That book isn't in your library, so this list shows all {}.",
        kind.label().to_lowercase()
    )
}

/// A kind's A to Z list. The URL may narrow it by a facet (`?facet=feat_type:Combat`) and by a
/// publication (`?source=core-rulebook`); the index then names the entries that carry the value,
/// and the list, its letters and its count all follow. Without a facet the list is built at
/// once. An unknown source is the plain list with a notice, never a missing page.
#[component]
pub fn BrowseKind(
    kind: EntryKind,
    letter: Option<GroupKey>,
    #[prop(optional)] facets: Vec<(String, String)>,
    source: Option<String>,
) -> impl IntoView {
    let label = if animal_companion::is_list(kind, &facets) {
        animal_companion::LABEL
    } else {
        kind.label()
    };
    set_title(label);
    let library = use_library();
    // A choice in a filter menu asks the page it opens to focus the menu's button. Removing the
    // book pill asks the same page to focus its first filter control.
    let focus_menu = take_focus_request();
    let focus_first = take_filter_focus();
    let applied = applied_facets(kind, &facets);
    let known = source.as_deref().and_then(|id| {
        library
            .source(id)
            .map(|source| (id.to_string(), source.title.clone()))
    });
    let unknown = source
        .as_deref()
        .filter(|id| library.source(id).is_none())
        .map(str::to_owned);
    let source_id = known.as_ref().map(|(id, _)| id.clone());
    let source_title = known.as_ref().map(|(_, title)| title.clone());
    // A class page names itself when it opens a group that serves several classes. The value
    // is a scope only: the group's options already apply to every class it serves.
    let class_scope = (kind == EntryKind::ClassOption)
        .then(|| {
            facets
                .iter()
                .find(|(field, _)| field == "class_scope")
                .map(|(_, value)| value.clone())
        })
        .flatten();
    // A book's set comes from the whole catalog, so a disabled book still lists what it holds.
    let all = Shared::new(match &source_id {
        Some(source) => sorted_of_kind_in_source(&library, kind, source),
        None => sorted_of_kind(&library, kind),
    });
    if source_id.is_none()
        && let Some(field) = categories::grouped_by(kind)
    {
        if focus_first {
            focus_heading_later();
        }
        // An old link that names a group shows the grouped list; make the address match it.
        if facets.iter().any(|(name, _)| name == field) {
            let rest = facets
                .iter()
                .filter(|(name, _)| name != field)
                .cloned()
                .collect();
            let route = Route::browse_kind_facets(kind, rest).with_source(source.clone());
            crate::views::util::effect(move || replace(&route));
        }
        return view! { <GroupedKind kind field all /> }.into_any();
    }
    if applied.is_empty() {
        let stubs = all.to_vec();
        return view! {
            <BrowseList kind letter applied=applied source=source_id source_title
                unknown stubs total=all.len() focus_menu focus_first
                class_scope=class_scope.clone().unwrap_or_default() />
        }
        .into_any();
    }

    let ids = {
        let (library, applied, source) = (library.clone(), applied.clone(), source_id.clone());
        local_resource(async move {
            // Several facets narrow together: a feat has to carry every value. A book filter
            // reads the whole index, because the book may be disabled and its entries are then
            // not eligible; a plain list keeps the active-book snapshot.
            let full = library.search_index().await?;
            let index = source.is_some().then_some(&full);
            let discovery = library.discovery();
            // A library compiled before the index held the class-option group has no `group`
            // field: its list reads `option-groups.json` instead, as a book filter does the
            // whole catalog and a plain list the active books.
            if kind == EntryKind::ClassOption
                && !full.facet_fields().iter().any(|field| field == "group")
            {
                let groups = library.option_groups().await?.unwrap_or_default();
                let mut ids: Option<HashSet<String>> = None;
                for (field, value) in &applied {
                    if field != "group" {
                        continue;
                    }
                    let found = class_options::group_ids(&groups, value, |id| match &source {
                        Some(source) => library
                            .stub(id)
                            .is_some_and(|stub| library.stub_is_in_source(stub, source)),
                        None => discovery.is_eligible(id.as_str()),
                    });
                    ids = Some(match ids {
                        None => found,
                        Some(earlier) => earlier.intersection(&found).cloned().collect(),
                    });
                }
                return Ok(ids.unwrap_or_default());
            }
            let mut ids: Option<HashSet<String>> = None;
            for (field, value) in &applied {
                let found: HashSet<String> = match &index {
                    Some(index) => index
                        .facet_ids_eligible(field, value, |_| true)
                        .into_iter()
                        .map(str::to_owned)
                        .collect(),
                    None => discovery.facet_entry_ids(field, value).await?,
                };
                ids = Some(match ids {
                    None => found,
                    Some(earlier) => earlier.intersection(&found).cloned().collect(),
                });
            }
            Ok::<_, LibraryError>(ids.unwrap_or_default())
        })
    };
    let page = move || {
        ids.with(|loaded| match loaded {
            None => view! {
                <div class="wide list-page">
                    <h1 tabindex="-1">{label}</h1>
                    <p class="muted list-count" role="status" aria-live="polite">"Loading…"</p>
                </div>
            }
            .into_any(),
            Some(Err(error)) => view! {
                <div class="wide list-page">
                    <h1 tabindex="-1">{label}</h1>
                    <p class="error" role="alert">{error.to_string()}</p>
                </div>
            }
            .into_any(),
            Some(Ok(ids)) => {
                let stubs: Vec<EntryStub> = all
                    .iter()
                    .filter(|stub| ids.contains(stub.id.as_str()))
                    .cloned()
                    .collect();
                view! {
                    <BrowseList kind letter applied=applied.clone() source=source_id.clone()
                        source_title=source_title.clone() unknown=unknown.clone() stubs
                        total=all.len() focus_menu focus_first
                        class_scope=class_scope.clone().unwrap_or_default() />
                }
                .into_any()
            }
        })
    };
    view! { {page} }.into_any()
}

/// Entries under headings by a facet, for a short kind whose few groups are better seen than
/// chosen: classes by type and races by printed group. The groups come from the search index, so they follow the active
/// books and show a group only while one of its entries is active. Until the index answers the
/// page shows its head alone, and if it fails the list falls back to plain A to Z.
#[component]
fn GroupedKind(kind: EntryKind, field: &'static str, all: Shared<Vec<EntryStub>>) -> impl IntoView {
    let library = use_library();
    let focus_menu = None;
    let total = all.len();
    let groups = {
        let library = library.clone();
        local_resource(async move {
            let discovery = library.discovery();
            let values: Vec<String> = discovery
                .facet_values(field)
                .await?
                .into_iter()
                .map(|(value, _)| value)
                .collect();
            let mut found = Vec::new();
            for value in categories::order_groups(kind, &values) {
                let ids = discovery.facet_entry_ids(field, &value).await?;
                found.push((value, ids));
            }
            Ok::<_, LibraryError>(found)
        })
    };
    let page = move || {
        groups.with(|loaded| match loaded {
            None => view! {
                <div class="wide list-page">
                    <h1 tabindex="-1">{kind.label()}</h1>
                    <p class="muted list-count" role="status" aria-live="polite">"Loading…"</p>
                </div>
            }
            .into_any(),
            Some(Err(_)) => {
                let stubs = all.to_vec();
                view! {
                    <BrowseList kind letter=None applied=Vec::new() source=None source_title=None
                        unknown=None stubs total focus_menu focus_first=false />
                }
                .into_any()
            }
            Some(Ok(found)) => {
                let sections = sections_by_group(field, &all, found);
                let stubs = all.to_vec();
                view! {
                    <BrowseList kind letter=None applied=Vec::new() source=None source_title=None
                        unknown=None stubs total focus_menu focus_first=false sections />
                }
                .into_any()
            }
        })
    };
    view! { {page} }
}

/// A group heading and the entries under it.
type Section = (String, Vec<EntryStub>);

/// The heading of a group: the page's label for the value, which the value itself does not
/// change. A race group drops the book suffix that the search facet carries, because the order
/// of the groups already names the Advanced Race Guide.
fn group_heading(field: &str, value: &str) -> String {
    match (field, value) {
        ("race_group", "core_race") => "Core races".into(),
        _ => facet_label(field, value),
    }
}

/// The entries under their group headings, in the order given, then the entries no group holds
/// under a final `Other`. For races that final section is `Other races`, the heading of the
/// group of races printed outside the Advanced Race Guide, so the two are one section. A group
/// with no entry is left out, so the page never shows an empty heading. Entries keep the A to
/// Z order of `all` inside each section.
fn sections_by_group(
    field: &str,
    all: &[EntryStub],
    groups: &[(String, HashSet<String>)],
) -> Vec<Section> {
    let mut sections = Vec::new();
    for (value, ids) in groups {
        let members: Vec<EntryStub> = all
            .iter()
            .filter(|stub| ids.contains(stub.id.as_str()))
            .cloned()
            .collect();
        if !members.is_empty() {
            sections.push((group_heading(field, value), members));
        }
    }
    let rest: Vec<EntryStub> = all
        .iter()
        .filter(|stub| !groups.iter().any(|(_, ids)| ids.contains(stub.id.as_str())))
        .cloned()
        .collect();
    if !rest.is_empty() {
        let fallback = if field == categories::RACE_GROUP_FIELD {
            group_heading(field, "other_race")
        } else {
            "Other".to_string()
        };
        match sections.iter_mut().find(|(label, _)| *label == fallback) {
            Some((_, members)) => {
                members.extend(rest);
                let position: HashMap<&str, usize> = all
                    .iter()
                    .enumerate()
                    .map(|(i, stub)| (stub.id.as_str(), i))
                    .collect();
                cast_iron_sort::sort_by_key(members, |stub| position[stub.id.as_str()]);
            }
            None => sections.push((fallback, rest)),
        }
    }
    sections
}

/// The list page itself, over the entries that are left after the filter. The list-page
/// template (DESIGN.md): title, count, the filter row, the letter bar, the rows. No lede or
/// search link, and a breadcrumb only for a list that a held book filters (the book). The tab
/// bar and the brand lead home, the category cards on Home carry the blurb, and the header
/// search icon opens Quick search scoped to this list.
#[component]
fn BrowseList(
    kind: EntryKind,
    letter: Option<GroupKey>,
    applied: Vec<(String, String)>,
    /// The book the list is limited to, if any.
    source: Option<String>,
    /// The book's display name, so the pill can name it.
    source_title: Option<String>,
    /// A source id the library does not publish: the list stays whole and says so.
    unknown: Option<String>,
    stubs: Vec<EntryStub>,
    /// The size of the whole kind before a facet filter. With a book, the book's size.
    total: usize,
    /// The field of the menu whose choice opened this page, if any.
    focus_menu: Option<&'static str>,
    /// True when the book pill was just removed: focus the first filter control.
    #[prop(optional)]
    focus_first: bool,
    /// The class that opened a shared option group, named by a scope pill. It does not narrow
    /// the group's options, which are the same for every class the group serves. Empty when the
    /// list has no class context.
    #[prop(optional)]
    class_scope: String,
    /// A short list under headings, in order: `(heading, entries)`. Without it the list is one
    /// A to Z list.
    #[prop(optional)]
    sections: Option<Vec<Section>>,
) -> impl IntoView {
    let library = use_library();
    // The order and the letter sections follow the titles of this list, after the filter: a
    // modifier title sits after its base only while the base is in the list, and under the
    // base's letter.
    let (stubs, letters) = if sections.is_some() {
        let letters = stubs.iter().map(|s| group_letter(&s.title)).collect();
        (stubs, letters)
    } else {
        arranged(stubs)
    };
    let count = stubs.len();
    let companions = animal_companion::is_list(kind, &applied);
    let narrowed = !applied.is_empty();
    let book = source_title.is_some();
    // A row names the book the list is filtered by, else the member book the active books
    // select, so it never names a disabled primary book that another member keeps visible.
    let chosen: Vec<String> = source.iter().cloned().collect();
    let row_source = |stub: &EntryStub| -> String {
        crate::membership::listed_book(None, stub, &chosen, || library.row_book(stub))
            .unwrap_or_default()
            .to_owned()
    };
    let multi_source = stubs
        .first()
        .is_some_and(|first| stubs.iter().any(|s| row_source(s) != row_source(first)));
    let groups = group_by_letter(&letters);
    let requested = letter.filter(|letter| groups.iter().any(|(group, _)| group == letter));
    let selected = requested.or_else(|| groups.first().map(|(letter, _)| *letter));
    // A class scope is part of the URL but not an applied facet, so the letter links and the
    // letter-mismatch rewrite have to put it back beside the facets that narrow the list.
    let mut letter_facets = applied.clone();
    if !class_scope.is_empty()
        && !letter_facets
            .iter()
            .any(|(field, _)| field == "class_scope")
    {
        letter_facets.push(("class_scope".to_string(), class_scope.clone()));
    }
    let base = Route::browse_kind_facets(kind, letter_facets).with_source(source.clone());
    // A letter the list does not have still renders the first group; make the URL match it.
    if letter.is_some() && requested.is_none() {
        let route = base.clone();
        crate::views::util::effect(move || replace(&route));
    }
    // Removing the book pill rebuilds this page; take focus after the route frame has moved it.
    if focus_first {
        request_animation_frame(|| focus_first_filter(120));
    }
    let jump = (count > GROUP_THRESHOLD).then(|| {
        let keys = groups.iter().map(|(key, _)| *key).collect();
        view! { <LetterNav base=base.clone() keys selected=selected /> }
    });

    // A racial trait, an archetype, a class option and an affliction name their parent on the
    // muted line, and printings of one rule fold only under the same parent. The list builds its
    // rows once the lookup has resolved (near-instant once cached), so no row is built twice. A
    // list that the parent's own menu narrows names the parent once, in the menu, so its rows
    // need no lookup.
    let parents: Option<RowParents> = (row_parents::names_parent(kind)
        && !row_parents::parent_facet(kind)
            .is_some_and(|field| applied.iter().any(|(name, _)| name == field)))
    .then(|| row_parents_of(&library, kind, &stubs));

    let sectioned = sections.is_some();
    let body = if count == 0
        && total == 0
        && let Some(title) = &source_title
    {
        // The book holds none of this kind.
        view! {
            <p>{book_empty_line(kind, title)}</p>
            <p class="empty-actions">
                <a class="count-action" href=Route::browse_kind(kind).href()>
                    {browse_all_label(kind)}
                </a>
            </p>
        }
        .into_any()
    } else if count == 0 {
        // The value is not in the active books. Say so, and offer the two ways out.
        view! {
            <p>{empty_filter_line(kind, &applied)}</p>
            <p class="empty-actions">
                <a class="count-action" href=Route::browse_kind(kind).href()>
                    {format!("Show all {}", kind.label().to_lowercase())}
                </a>
                " · "
                <a class="count-action" href=Route::books_manage().href()>"Manage books"</a>
            </p>
        }
        .into_any()
    } else if let Some(sections) = sections {
        let sections = sections
            .into_iter()
            .enumerate()
            .map(|(i, (label, group))| {
                let heading_id = format!("group-{i}");
                let labelled_by = heading_id.clone();
                let n = group.len();
                let source_titles: Vec<Option<String>> = group
                    .iter()
                    .map(|s| library.source(&row_source(s)).map(|src| src.title.clone()))
                    .collect();
                view! {
                    <section class="letter-group" aria-labelledby=labelled_by>
                        <h2 class="letter-head" id=heading_id>
                            {label}<span class="letter-count">{fmt::count(n)}</span>
                        </h2>
                        <AzList kind base=Route::browse_kind(kind) groups=Vec::new()
                            stubs=group source_titles show_source=multi_source
                            parents=None selected=None focus=false />
                    </section>
                }
            })
            .collect_view();
        view! { {sections} }.into_any()
    } else {
        let source_titles: Vec<Option<String>> = stubs
            .iter()
            .map(|s| library.source(&row_source(s)).map(|src| src.title.clone()))
            .collect();
        let focus = requested.is_some() && focus_menu.is_none() && !focus_first;
        let list = {
            let (base, stubs) = (base.clone(), stubs.clone());
            move |parents: Option<Shared<ParentMap>>| {
                view! {
                    <AzList kind base=base.clone()
                        groups=groups.clone() stubs=stubs.clone()
                        source_titles=source_titles.clone() show_source=multi_source || (companions && !book)
                        parents selected=selected focus=focus />
                }
                .into_any()
            }
        };
        match parents {
            None => list(None),
            Some(ready) => (move || match ready.get() {
                None => view! { <p class="muted" role="status">"Loading…"</p> }.into_any(),
                Some(map) => list(Some(map)),
            })
            .into_any(),
        }
    };

    let count_line = if companions {
        fmt::pluralize(count, "animal companion", "animal companions")
    } else if book {
        book_count_line(kind, count, total, narrowed)
    } else if narrowed {
        narrowed_count_line(kind, count, total)
    } else {
        kind_count_line(kind, total)
    };
    // A facet widens back to the book's whole kind when a book filter is on. Without a book it
    // widens to the whole kind, as before.
    let show_all_route = Route::browse_kind(kind).with_source(source.clone());
    // An empty result says `Show all` once, in the block below the line.
    let show_all = (narrowed && count > 0).then(|| {
        view! {
            " · "
            <a class="count-action" href=show_all_route.href()
                aria-label=format!("Show all {}", kind.label().to_lowercase())>
                {if companions { "All class options" } else { "Show all" }}
            </a>
        }
    });
    let remove_route = base.with_source(None).with_group(letter);
    let pill = source_title.clone().map(|title| {
        let route = remove_route.clone();
        view! {
            <div class="book-filter">
                <FilterPill label=title.clone() name=format!("Remove filter: {title}")
                    on_remove=Callback::new(move |()| {
                        request_filter_focus();
                        navigate(&route);
                    }) />
            </div>
        }
    });
    // A shared class-option group opened from a class page names that class. Removing the pill
    // keeps the group and drops the class context.
    let class_pill = EntryId::parse(&class_scope).ok().map(|class| {
        let title = library
            .stub(&class)
            .map_or_else(|| class.to_string(), |stub| stub.title.clone());
        let route = Route::browse_kind_facets(kind, applied.clone())
            .with_source(source.clone())
            .with_group(letter);
        view! {
            <div class="book-filter">
                <FilterPill label=title.clone() name=format!("Remove filter: {title}")
                    on_remove=Callback::new(move |()| {
                        request_filter_focus();
                        navigate(&route);
                    }) />
            </div>
        }
    });
    let notice = unknown
        .is_some()
        .then(|| view! { <p class="notice" role="status">{unknown_source_notice(kind)}</p> });
    // A list filtered by a book the library holds sits under that book (#571).
    let crumbs = source
        .as_deref()
        .zip(source_title.as_deref())
        .map(|(id, title)| vec![Crumb::new(title, book_route(&library, id))])
        .unwrap_or_default();

    view! {
        <div class="wide list-page">
        <Crumbs items=crumbs />
        <h1 tabindex="-1">{if companions { animal_companion::LABEL } else { kind.label() }}</h1>
        {notice}
        {pill}
        {class_pill}
        <p class="muted list-count" role="status" aria-live="polite">{count_line}{show_all}</p>
        <Lenses kind applied=applied.clone() source=source.clone() focus=focus_menu />
        {jump}
        {(!sectioned).then(|| view! { <h2 class="sr-only">"All, A to Z"</h2> })}
        {body}
        </div>
    }
}

#[component]
pub fn BrowseSource(id: String, #[prop(optional)] bare: bool) -> impl IntoView {
    let library = use_library();
    let Some(source) = library.source(&id).cloned() else {
        return view! { <crate::views::book::BookUnavailable /> }.into_any();
    };
    set_title(&source.title);
    let groups = EntryKind::ALL
        .into_iter()
        .filter_map(|kind| {
            let mut stubs: Vec<EntryStub> = library
                .discovery()
                .entries_of_source(&id)
                .filter(|s| s.kind == kind)
                .cloned()
                .collect();
            if stubs.is_empty() {
                return None;
            }
            sort_rows(&mut stubs);
            Some((kind, stubs))
        })
        .map(|(kind, stubs)| {
            let n = stubs.len();
            let opened = RwSignal::new(n <= 30);
            let stubs = StoredValue::new(stubs);
            view! {
                <details
                    class="kind-group"
                    open=n <= 30
                    on:toggle=move |ev| {
                        let open = event_target::<web_sys::HtmlDetailsElement>(&ev).open();
                        if open { opened.set(true); }
                    }
                >
                    <summary>
                        {icons::chevron_right("disclosure-chevron")}
                        <span class="tile-name">{kind.label()}</span>
                        <span class="tile-count">{fmt::count(n)}</span>
                    </summary>
                    {move || opened.get().then(|| {
                        let rows = stubs.with_value(|list| {
                            list.iter().map(|s| entry_row(s, None, None).into_any()).collect::<Vec<_>>()
                        });
                        view! { <ul class="entry-list">{rows}</ul> }
                    })}
                </details>
            }
        })
        .collect_view();
    if bare {
        // Inside the book view, which already has the title, copyright line, and legal link.
        return view! { <div class="kind-groups">{groups}</div> }.into_any();
    }
    let copyright = source.copyright.clone();
    let count = active_count_line(library.discovery().entries_of_source(&id).count());
    view! {
        <div class="wide">
        <h1>{source.title.clone()}</h1>
        <p class="muted" data-testid="source-count">{count}</p>
        {copyright.map(|line| view! { <p class="copyright">{line}</p> })}
        <p class="muted"><a href=Route::Legal.href()>"Legal and attribution"</a></p>
        <div class="kind-groups">{groups}</div>
        </div>
    }
    .into_any()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id(s: &str) -> EntryId {
        EntryId::parse(s).unwrap()
    }

    #[test]
    fn the_count_line_names_the_kind() {
        assert_eq!(kind_count_line(EntryKind::Feat, 3583), "3,583 feats");
        assert_eq!(kind_count_line(EntryKind::Feat, 999), "999 feats");
        assert_eq!(kind_count_line(EntryKind::Feat, 1), "1 feat");
        assert_eq!(kind_count_line(EntryKind::Feat, 0), "0 feats");
        assert_eq!(
            kind_count_line(EntryKind::PrestigeClass, 40),
            "40 prestige classes"
        );
        assert_eq!(kind_count_line(EntryKind::Class, 1), "1 class");
    }

    #[test]
    fn letters_group_in_order_with_other_last() {
        let titles = ["1st Strike", "Acid", "Alarm", "Bless", "(Zone)"];
        let letters: Vec<char> = titles.iter().map(|t| group_letter(t)).collect();
        let groups = group_by_letter(&letters);
        assert_eq!(
            groups,
            vec![
                (GroupKey::Letter('A'), vec![1, 2]),
                (GroupKey::Letter('B'), vec![3]),
                (GroupKey::Letter('Z'), vec![4]),
                (GroupKey::Letter('#'), vec![0])
            ]
        );
    }

    #[test]
    fn ratings_group_in_numeric_order_either_way_with_the_unrated_last() {
        let rating = |text: &str| crate::rating::rank(text).map(u64::from);
        let rows = [rating("10"), None, rating("1/2"), rating("2"), rating("10")];
        let headings = |descending| -> Vec<(String, Vec<usize>)> {
            group_by_value(&rows, descending, rating_key)
                .into_iter()
                .map(|(key, rows)| (key.heading(), rows))
                .collect()
        };
        let of = |text: &str, rows: &[usize]| (text.to_string(), rows.to_vec());
        assert_eq!(
            headings(false),
            [
                of("CR 1/2", &[2]),
                of("CR 2", &[3]),
                of("CR 10", &[0, 4]),
                of("No CR", &[1])
            ]
        );
        assert_eq!(
            headings(true),
            [
                of("CR 10", &[0, 4]),
                of("CR 2", &[3]),
                of("CR 1/2", &[2]),
                of("No CR", &[1])
            ]
        );
    }

    #[test]
    fn prices_group_by_band_and_order_by_the_exact_amount_with_the_unpriced_last() {
        // The rows come in title order. Two cost 5 gp; 1 gp and 2 gp are on two sides of a limit.
        let rows = [Some(500), None, Some(200), Some(100), Some(500), None];
        let headings = |descending| -> Vec<(String, Vec<usize>)> {
            group_by_value(&rows, descending, price_key)
                .into_iter()
                .map(|(key, rows)| (key.heading(), rows))
                .collect()
        };
        let of = |text: &str, rows: &[usize]| (text.to_string(), rows.to_vec());
        assert_eq!(
            headings(false),
            [
                of("Up to 1 gp", &[3]),
                of("Over 1, up to 10 gp", &[2, 0, 4]),
                of("No single price", &[1, 5])
            ]
        );
        assert_eq!(
            headings(true),
            [
                of("Over 1, up to 10 gp", &[0, 4, 2]),
                of("Up to 1 gp", &[3]),
                of("No single price", &[1, 5])
            ]
        );
    }

    #[test]
    fn a_note_leads_the_muted_line_of_its_row() {
        let line = || Some("Core Rulebook".to_string());
        assert_eq!(noted(Some("5 sp"), line()).unwrap(), "5 sp · Core Rulebook");
        assert_eq!(noted(Some("5 sp"), None).unwrap(), "5 sp");
        assert_eq!(noted(None, line()), line());
        assert_eq!(noted(None, None), None);
    }

    fn facet(field: &str, value: &str) -> (String, String) {
        (field.to_string(), value.to_string())
    }

    #[test]
    fn a_narrowed_count_line_gives_the_part_of_the_whole_without_the_value() {
        assert_eq!(
            narrowed_count_line(EntryKind::Feat, 1324, 3583),
            "1,324 of 3,583 feats"
        );
        assert_eq!(
            narrowed_count_line(EntryKind::Feat, 0, 3583),
            "0 of 3,583 feats"
        );
        assert_eq!(narrowed_count_line(EntryKind::Feat, 1, 1), "1 of 1 feat");
        assert_eq!(
            empty_filter_line(EntryKind::Feat, &[facet("feat_type", "Combat")]),
            "No Combat feats in your active books."
        );
        assert_eq!(
            empty_filter_line(EntryKind::Feat, &[facet("feat_type", "armor mastery")]),
            "No Armor mastery feats in your active books."
        );
        assert_eq!(
            empty_filter_line(
                EntryKind::Creature,
                &[facet("creature_type", "dragon"), facet("cr", "1/8")]
            ),
            "No CR 1/8 Dragon creatures in your active books."
        );
        assert_eq!(
            empty_filter_line(EntryKind::Spell, &[facet("spell_level", "5")]),
            "No Level 5 spells in your active books."
        );
        assert_eq!(
            empty_filter_line(EntryKind::Spell, &[facet("spell_level", "0")]),
            "No Cantrips in your active books."
        );
    }

    #[test]
    fn a_book_count_line_counts_the_book_and_never_repeats_its_name() {
        assert_eq!(
            book_count_line(EntryKind::Spell, 626, 626, false),
            "626 spells"
        );
        assert_eq!(
            book_count_line(EntryKind::Spell, 48, 626, true),
            "48 of 626 spells"
        );
        assert_eq!(book_count_line(EntryKind::Spell, 1, 1, false), "1 spell");
        assert_eq!(book_count_line(EntryKind::Spell, 0, 0, false), "0 spells");
        assert_eq!(
            book_empty_line(EntryKind::Spell, "Core Rulebook"),
            "No spells in Core Rulebook."
        );
        assert_eq!(
            book_empty_line(EntryKind::PrestigeClass, "Core Rulebook"),
            "No prestige classes in Core Rulebook."
        );
        assert_eq!(browse_all_label(EntryKind::Spell), "Browse all spells");
        assert_eq!(
            unknown_source_notice(EntryKind::Spell),
            "That book isn't in your library, so this list shows all spells."
        );
        assert_eq!(
            unknown_source_notice(EntryKind::PrestigeClass),
            "That book isn't in your library, so this list shows all prestige classes."
        );
    }

    #[test]
    fn choosing_a_value_replaces_that_field_and_keeps_the_others() {
        let current = [facet("feat_type", "Combat"), facet("cr", "5")];
        assert_eq!(
            facets_with(&current, "feat_type", Some("General")),
            [facet("cr", "5"), facet("feat_type", "General")]
        );
        assert_eq!(facets_with(&current, "feat_type", None), [facet("cr", "5")]);
        assert_eq!(
            facets_with(&[], "feat_type", Some("Combat")),
            [facet("feat_type", "Combat")]
        );
    }

    #[test]
    fn every_menu_option_opens_the_list_filtered_at_its_first_letter() {
        let values = vec![("Combat".to_string(), 1324), ("General".to_string(), 600)];
        let options = menu_options(
            EntryKind::Feat,
            &crate::views::categories::FEAT_TYPE_MENU,
            &[facet("feat_type", "General")],
            None,
            &values,
        );
        assert_eq!(options.len(), 2);
        assert_eq!(options[0].label, "Combat");
        assert_eq!(options[0].count, 1324);
        // No `l=`: choosing a value resets the letter.
        assert_eq!(options[0].href, "#/browse/kind/feat?facet=feat_type:Combat");
        // A book filter survives a choice.
        let in_book = menu_options(
            EntryKind::Feat,
            &crate::views::categories::FEAT_TYPE_MENU,
            &[],
            Some("core-rulebook".into()),
            &values,
        );
        assert_eq!(
            in_book[0].href,
            "#/browse/kind/feat?source=core-rulebook&facet=feat_type:Combat"
        );
        // The href parses back to the route the page then renders.
        assert_eq!(
            Route::parse(&options[1].href),
            Route::browse_kind_facets(EntryKind::Feat, vec![facet("feat_type", "General")])
        );
    }

    fn stub(id: &str, title: &str) -> EntryStub {
        EntryStub {
            id: self::id(id),
            kind: EntryKind::Class,
            title: title.into(),
            source: "core-rulebook".into(),
            books: vec![],
            listed_books: vec![],
            parent: None,
            shard: "entries/class-000.json".into(),
        }
    }

    #[test]
    fn rules_by_topic_lists_the_visible_topic_pages_from_a_to_z() {
        let page = |id: &str, title: &str, books: &[&str]| EntryStub {
            kind: EntryKind::Rule,
            source: String::new(),
            listed_books: books.iter().map(|book| book.to_string()).collect(),
            ..stub(id, title)
        };
        let entries = [
            page("ref/rule/b", "Specific Rulesets", &["uc", "taverns"]),
            page("ref/rule/c", "Optional Magic Rules", &["um"]),
            page("ref/rule/d", "basics", &["core"]),
            stub("ref/class/fighter", "Fighter"),
        ];
        let titles = |off: &[&str]| -> Vec<String> {
            let disabled = off.iter().map(|book| book.to_string()).collect();
            let choice = crate::membership::BookMembership::new(&disabled);
            topic_pages(&entries, |stub| choice.is_visible(stub))
                .iter()
                .map(|stub| stub.title.clone())
                .collect()
        };
        assert_eq!(
            titles(&["taverns"]),
            ["basics", "Optional Magic Rules", "Specific Rulesets"]
        );
        assert_eq!(titles(&["um", "uc", "taverns"]), ["basics"]);
    }

    #[test]
    fn a_moved_row_counts_in_its_base_letter_section_and_the_sections_agree_with_the_rows() {
        let list: Vec<EntryStub> = [
            "Greater Weapon Focus",
            "Weapon Focus, Mythic",
            "Weapon Focus",
            "Greater Fortitude",
            "Gather Information",
        ]
        .iter()
        .enumerate()
        .map(|(i, title)| stub(&format!("ref/feat/f{i}"), title))
        .collect();
        let (ordered, letters) = arranged(list);
        let titles: Vec<&str> = ordered.iter().map(|s| s.title.as_str()).collect();
        assert_eq!(
            titles,
            [
                "Gather Information",
                "Greater Fortitude",
                "Weapon Focus",
                "Weapon Focus, Mythic",
                "Greater Weapon Focus",
            ]
        );
        let groups = group_by_letter(&letters);
        let sections: Vec<(GroupKey, Vec<&str>)> = groups
            .iter()
            .map(|(letter, rows)| (*letter, rows.iter().map(|&i| titles[i]).collect()))
            .collect();
        assert_eq!(
            sections,
            [
                (
                    GroupKey::Letter('G'),
                    vec!["Gather Information", "Greater Fortitude"]
                ),
                (
                    GroupKey::Letter('W'),
                    vec![
                        "Weapon Focus",
                        "Weapon Focus, Mythic",
                        "Greater Weapon Focus"
                    ]
                ),
            ]
        );
        // A list without the base keeps the modifier title under its own letter.
        let (_, letters) = arranged(vec![stub("ref/feat/g0", "Greater Weapon Focus")]);
        assert_eq!(letters, ['G']);
    }

    fn ids(list: &[&str]) -> HashSet<String> {
        list.iter().map(|id| id.to_string()).collect()
    }

    #[test]
    fn classes_sit_under_their_group_headings_in_the_given_order_and_none_is_lost() {
        let all = [
            stub("ref/class/alchemist", "Alchemist"),
            stub("ref/class/bard", "Bard"),
            stub("ref/class/commoner", "Commoner"),
            stub("ref/class/mystery", "Mystery"),
        ];
        let groups = [
            ("core".to_string(), ids(&["ref/class/bard"])),
            ("base".to_string(), ids(&["ref/class/alchemist"])),
            // A group none of the active books holds shows no heading.
            ("hybrid".to_string(), ids(&[])),
            ("npc".to_string(), ids(&["ref/class/commoner"])),
        ];
        let sections = sections_by_group("class_type", &all, &groups);
        let names: Vec<&str> = sections.iter().map(|(label, _)| label.as_str()).collect();
        // An entry with no group is shown last, not dropped.
        assert_eq!(names, ["Core", "Base", "NPC", "Other"]);
        assert_eq!(sections[0].1[0].title, "Bard");
        assert_eq!(sections[3].1[0].title, "Mystery");
        let shown: usize = sections.iter().map(|(_, list)| list.len()).sum();
        assert_eq!(shown, all.len());

        // With every class in a group there is no `Other`.
        let none = sections_by_group("class_type", &all[..2], &groups[..2]);
        assert_eq!(none.len(), 2);
    }

    #[test]
    fn races_sit_under_the_printed_chapters_and_a_race_without_a_group_joins_other_races() {
        let all = [
            stub("ref/race/aasimar", "Aasimar"),
            stub("ref/race/dwarf", "Dwarf"),
            stub("ref/race/elf", "Elf"),
            stub("ref/race/legacy", "Legacy"),
            stub("ref/race/oread", "Oread"),
        ];
        let groups = [
            (
                "core_race".to_string(),
                ids(&["ref/race/dwarf", "ref/race/elf"]),
            ),
            // A group no active book holds shows no heading.
            ("featured_race".to_string(), ids(&[])),
            ("uncommon_race".to_string(), ids(&[])),
            (
                "other_race".to_string(),
                ids(&["ref/race/aasimar", "ref/race/oread"]),
            ),
        ];
        let sections = sections_by_group("race_group", &all, &groups);
        let names: Vec<&str> = sections.iter().map(|(label, _)| label.as_str()).collect();
        // The core heading drops the book suffix; the ungrouped race joins Other races, in
        // its A to Z place, and no second `Other` heading appears.
        assert_eq!(names, ["Core races", "Other races"]);
        let titles =
            |i: usize| -> Vec<&str> { sections[i].1.iter().map(|s| s.title.as_str()).collect() };
        assert_eq!(titles(0), ["Dwarf", "Elf"]);
        assert_eq!(titles(1), ["Aasimar", "Legacy", "Oread"]);

        // With no other group present the ungrouped race still gets the `Other races` heading.
        let only_core = sections_by_group("race_group", &all, &groups[..1]);
        let names: Vec<&str> = only_core.iter().map(|(label, _)| label.as_str()).collect();
        assert_eq!(names, ["Core races", "Other races"]);
    }

    #[test]
    fn an_item_category_count_line_and_empty_state_name_the_kind() {
        assert_eq!(
            narrowed_count_line(EntryKind::Item, 1324, 8151),
            "1,324 of 8,151 items"
        );
        assert_eq!(kind_count_line(EntryKind::Item, 8151), "8,151 items");
        assert_eq!(
            empty_filter_line(EntryKind::Item, &[facet("item_category", "Rods")]),
            "No Rods in your active books."
        );
        assert_eq!(
            empty_filter_line(EntryKind::Spell, &[facet("school", "evocation")]),
            "No Evocation spells in your active books."
        );
    }

    #[test]
    fn the_chain_marker_names_how_many_feats_it_leads_to() {
        assert_eq!(chain_mark_suffix(93), ", leads to 93 feats");
        assert_eq!(chain_mark_suffix(1234), ", leads to 1,234 feats");
        assert_eq!(chain_mark_suffix(1), ", leads to 1 feat");
        assert_eq!(CHAIN_MARK_MIN, 5);
    }

    fn book(id: &str, title: &str, category: Option<&str>, date: Option<&str>) -> BookListEntry {
        BookListEntry {
            id: id.into(),
            title: title.into(),
            category: category.map(str::to_string),
            publication_date: date.map(str::to_string),
            count: 0,
            third_party: false,
            series_kind: None,
            series: None,
            series_number: None,
            season: None,
        }
    }

    fn tiers_of(groups: &[BookGroup]) -> Vec<Tier> {
        groups.iter().map(|group| group.tier).collect()
    }

    #[test]
    fn groups_follow_the_priority_tiers_and_omit_empty_ones() {
        let books = vec![
            book("m", "Mid", Some("Module"), None),
            book("z", "Zeta", Some("RPG"), None),
            book("u", "Unknown", None, None),
            book("a", "Alpha", Some("RPG"), None),
            book("c", "Companion", Some("Player Companion"), None),
            book("s", "Society", Some("Society"), None),
            book("o", "Other line", Some("Something new"), None),
            book("x", "Misc", Some("Miscellaneous"), None),
        ];
        let groups = book_groups(&books);
        assert_eq!(
            tiers_of(&groups),
            [
                Tier::Rulebooks,
                Tier::PlayerCompanions,
                Tier::Adventures,
                Tier::Other
            ],
            "no Campaign Setting book, so no Campaign Setting group"
        );
        assert_eq!(
            groups[0].books,
            vec![3, 1],
            "undated books are alphabetical inside a tier"
        );
        assert_eq!(
            groups[2].books,
            vec![0, 5],
            "Module and Society in one tier"
        );
        assert_eq!(
            groups[3].books,
            vec![7, 6, 2],
            "Miscellaneous, an unrecognized value and Unknown share Other"
        );
        let all: usize = groups.iter().map(|group| group.books.len()).sum();
        assert_eq!(all, books.len(), "no book is dropped");
    }

    #[test]
    fn a_marked_book_groups_last_whatever_its_category() {
        let mut indie = book("indie", "Indie", Some("RPG"), None);
        indie.third_party = true;
        let books = vec![book("core", "Core", Some("RPG"), None), indie];
        let groups = book_groups(&books);
        assert_eq!(tiers_of(&groups), [Tier::Rulebooks, Tier::ThirdParty]);
        assert_eq!(
            groups[1].books,
            vec![1],
            "the marker outweighs the category"
        );
        assert!(Tier::ThirdParty.collapsed_by_default());
    }

    #[test]
    fn inside_a_tier_the_oldest_book_comes_first_undated_last_and_ties_are_alphabetical() {
        let books = vec![
            book("a", "Alpha", Some("RPG"), Some("2009-08-01")),
            book("b", "Beta", Some("RPG"), Some("2014-08-14")),
            book("c", "Aardvark", Some("RPG"), Some("2014-08-14")),
            book("d", "Dated", Some("RPG"), Some("2014-07-01")),
            book("u", "Unknown", Some("RPG"), None),
            book("bad", "Bad", Some("RPG"), Some("not-a-date")),
            book("m", "Module", Some("Module"), Some("2020-01-01")),
            book("e", "Early module", Some("Module"), Some("2008-03-01")),
        ];
        let groups = book_groups(&books);
        assert_eq!(tiers_of(&groups), [Tier::Rulebooks, Tier::Adventures]);
        assert_eq!(
            groups[0].books,
            vec![0, 3, 2, 1, 5, 4],
            "oldest date first, the shared date by title, then the undated by title"
        );
        assert_eq!(groups[1].books, vec![7, 6], "the order holds in every tier");
    }

    #[test]
    fn a_group_counts_every_book_only_when_all_are_active() {
        assert_eq!(group_count_text(31, 31), "31 books");
        assert_eq!(group_count_text(1, 1), "1 book");
        assert_eq!(group_count_text(28, 31), "28 of 31 active");
        assert_eq!(group_count_text(0, 151), "0 of 151 active");
        assert_eq!(group_count_text(1_000, 1_200), "1,000 of 1,200 active");
        assert_eq!(group_count_text(0, 0), "0 books");
    }
}
