//! The entries of a book on its own page (#1014).
//!
//! A short book is one list in page order. A longer one has a strip of its parts (the chapters,
//! when they are known, then the kinds with their counts) and the open part under it, with a find
//! field and an order. The part, the order and the text are the address
//! (`#/browse/book/<id>?kind=feat&name=aura&sort=page`), so Back returns to them. The router keeps
//! the page built while only they change; the frame scrolls (`route::page_move`).
//!
//! The first part has the plain address of the book, so one page has one address.

use crate::book_list::{
    Fact, ONE_LIST_MAX, kinds_by_size, knows_chapters, places, row_text, sort_by_page, under_kinds,
};
use crate::fmt;
use crate::graph::BookLookup;
use crate::library::Library;
use crate::list_filter::{Names, needle};
use crate::lru::Lru;
use crate::reading::ReadingNeighbor;
use crate::route::{
    ListSort, Route, late_part, push, replace, returns_to_place, scroll_to_anchor, use_route,
};
use crate::row_parents;
use crate::ui_language::{UiLanguage, use_ui_language};
use crate::views::book::go_to_row;
use crate::views::browse::{RowParents, arranged, row_parents_of};
use crate::views::categories;
use crate::views::discovery_language::label as ui_label;
use crate::views::discovery_language::translate as ui_text;
use crate::views::icons;
use crate::views::live_list::sort_select;
use crate::views::name_filter::name_field;
use crate::views::tool::{Sheets, on};
use crate::views::util::{Shared, drawn_in_frames, kind_name, reveal_current};
use cast_iron_schema::{BookTree, EntryId, EntryKind, EntryStub};
use leptos::prelude::*;
use std::cell::{OnceCell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

/// The element that holds the strip and the open part. A change of part scrolls back to it.
pub const PARTS_ID: &str = "book-parts";
/// The id of the row that an old address names.
const MARKED_ID: &str = "book-row";
/// How many rows one frame adds, so the first screen of the longest list does not wait for the
/// rest. The first frame draws more than a tall screen shows.
const ROWS_PER_FRAME: usize = 80;

/// Goes back to the start of the parts when the page is scrolled past it, so the first rows of the
/// new list are on screen under the strip.
pub fn back_to_parts() {
    let past = web_sys::window()
        .and_then(|window| window.document())
        .and_then(|document| document.get_element_by_id(PARTS_ID))
        .is_some_and(|parts| parts.get_bounding_client_rect().top() < 0.0);
    if past {
        scroll_to_anchor(PARTS_ID);
    }
}

/// A part of the book.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Part {
    Chapters,
    Kind(EntryKind),
}

/// `14 creatures`, `1 class option`.
pub fn kind_count(kind: EntryKind, n: usize) -> String {
    fmt::pluralize(
        n,
        &kind_name(kind).to_lowercase(),
        &kind.label().to_lowercase(),
    )
}

fn localized_count(language: UiLanguage, kind: EntryKind, n: usize) -> String {
    let (one, many) = categories::count_noun(kind);
    fmt::pluralize(n, ui_text(language, one), ui_text(language, many))
}

/// What the page of one book shares between its parts.
#[derive(Clone)]
struct Book {
    library: Library,
    source: String,
    lookup: Shared<BookLookup>,
    index: usize,
    /// The part with the plain address.
    first: Part,
    /// The curated tree of a book with chapters ends with the entries that it does not place, so
    /// its page order needs the page numbers.
    chaptered: bool,
    marked: Signal<Option<EntryId>>,
}

impl Book {
    fn stubs(&self) -> impl Iterator<Item = &EntryStub> {
        self.library
            .catalog()
            .entries
            .iter()
            .filter(|stub| self.library.stub_is_in_source(stub, &self.source))
    }

    /// The place of each row in the order of the book.
    fn places(&self, stubs: &[EntryStub]) -> Vec<usize> {
        let Some(tree) = self.lookup.book_at(self.index) else {
            return vec![0; stubs.len()];
        };
        let places = places(tree);
        stubs
            .iter()
            .map(|stub| places.get(&stub.id).copied().unwrap_or(usize::MAX))
            .collect()
    }

    /// The address of a part. The first part in its first state is the book's own address.
    fn route(&self, part: Part, sort: ListSort, name: String) -> Route {
        match part {
            Part::Kind(kind)
                if part != self.first || sort != ListSort::Name || !name.trim().is_empty() =>
            {
                Route::BookKind {
                    source: self.source.clone(),
                    kind,
                    name,
                    sort,
                }
            }
            _ => Route::Book {
                source: self.source.clone(),
                chapter: None,
            },
        }
    }
}

/// Draws the chapter list.
pub type ChapterView = Box<dyn Fn() -> AnyView>;

/// The body of a book page. `chapters` draws the chapter list, and is `None` for a book without
/// known chapters; the number is their count. `marked` is the entry that an old address names.
pub fn book_list(
    library: &Library,
    source: &str,
    lookup: Shared<BookLookup>,
    index: usize,
    chapters: Option<(usize, Shared<ChapterView>)>,
    marked: Signal<Option<EntryId>>,
) -> AnyView {
    // A book can have known chapters of which none is listed.
    let chaptered = lookup.book_at(index).is_some_and(knows_chapters);
    let mut book = Book {
        library: library.clone(),
        source: source.to_string(),
        lookup,
        index,
        first: Part::Chapters,
        chaptered,
        marked,
    };
    let kinds = kinds_by_size(&library.kinds_of_source(source));
    let total: usize = kinds.iter().map(|(_, n)| n).sum();
    let short = chapters.is_none() && total <= ONE_LIST_MAX;

    let route = use_route();
    let own = {
        let source = book.source.clone();
        move |route: &Route| match route {
            Route::BookKind {
                source: of,
                kind,
                name,
                sort,
            } if *of == source => Some((Some(*kind), name.clone(), *sort)),
            Route::Book { source: of, .. } if *of == source => {
                Some((None, String::new(), ListSort::Name))
            }
            _ => None,
        }
    };
    // The route can already name the next page while this one is still drawn; the page then keeps
    // what it shows.
    let state = Memo::new(
        move |previous: Option<&(Option<EntryKind>, String, ListSort)>| {
            route
                .with(&own)
                .or_else(|| previous.cloned())
                .unwrap_or_default()
        },
    );
    {
        // A kind that the book does not hold opens the book, and the address says so.
        let held: Vec<EntryKind> = kinds.iter().map(|(kind, _)| *kind).collect();
        let source = book.source.clone();
        crate::views::util::effect(move || {
            if let Some(kind) = state.with(|state| state.0)
                && (short || !held.contains(&kind))
            {
                replace(&Route::Book {
                    source: source.clone(),
                    chapter: None,
                });
            }
        });
    }
    if short {
        return one_list(book);
    }

    let mut parts: Vec<(Part, usize)> = chapters
        .iter()
        .map(|(count, _)| (Part::Chapters, *count))
        .collect();
    parts.extend(kinds.iter().map(|(kind, n)| (Part::Kind(*kind), *n)));
    book.first = parts[0].0;
    let first = book.first;
    let open = {
        let held: Vec<Part> = parts.iter().map(|(part, _)| *part).collect();
        let library = library.clone();
        Memo::new(move |_| {
            let asked = state
                .with(|state| state.0)
                .or_else(|| marked.with(|id| Some(library.stub(id.as_ref()?)?.kind)));
            asked
                .map(Part::Kind)
                .filter(|part| held.contains(part))
                .unwrap_or(first)
        })
    };
    let strip = (parts.len() > 1).then(|| strip(&book, &parts, open, state));
    let alone = strip.is_none();
    view! {
        <div class="book-parts" class:book-parts-alone=alone id=PARTS_ID>
            {strip}
            {move || match (open.get(), &chapters) {
                (Part::Kind(kind), _) => kind_part(&book, kind, state),
                (Part::Chapters, Some((_, view))) => view(),
                (Part::Chapters, None) => ().into_any(),
            }}
        </div>
    }
    .into_any()
}

type State = Memo<(Option<EntryKind>, String, ListSort)>;

impl Part {
    fn label(self) -> &'static str {
        match self {
            Self::Chapters => "Chapters",
            Self::Kind(kind) => kind.label(),
        }
    }
}

/// The order goes with the reader to the next kind. The text does not.
fn strip(book: &Book, parts: &[(Part, usize)], open: Memo<Part>, state: State) -> AnyView {
    let language = use_ui_language();
    let wide = crate::views::util::at_least_64rem();
    let book = Shared::new(book.clone());
    let parts = Shared::new(parts.to_vec());
    let links = {
        let (book, parts) = (book.clone(), parts.clone());
        move || part_links(&book, &parts, open, state)
    };
    let sections = Sheets::new("part-choice", on(|()| {}));
    let controls = move || {
        if !wide.get() {
            let parts = parts.clone();
            let value = Signal::derive(move || {
                let part = open.get();
                let n = parts
                    .iter()
                    .find(|(p, _)| *p == part)
                    .map_or(0, |(_, n)| *n);
                format!(
                    "{} {}",
                    ui_text(language.get(), part.label()),
                    fmt::count(n)
                )
            });
            return super::list_choices::single(
                sections,
                "Section",
                "Parts of this book",
                value,
                || {},
                links.clone(),
            );
        }
        let row = NodeRef::<leptos::html::Ul>::new();
        reveal_current(row, move || open.track());
        view! {
            <nav class="book-strip" id="part-choice" tabindex="-1" aria-label=ui_label("Parts of this book")>
                <ul class="opt-chips" node_ref=row>{links()}</ul>
            </nav>
        }
        .into_any()
    };
    view! { {controls}{sections.dialog(|| false)} }.into_any()
}

fn part_links(book: &Book, parts: &[(Part, usize)], open: Memo<Part>, state: State) -> AnyView {
    parts
        .iter()
        .map(|&(part, n)| {
            let book = book.clone();
            let href = move || {
                book.route(part, state.with(|state| state.2), String::new())
                    .href()
            };
            let label = ui_label(part.label());
            view! {
                <li class:book-strip-chapters=part == Part::Chapters>
                    <a class="jump" href=href
                        aria-current=move || (open.get() == part).then_some("true")>
                        <span>{label}</span>
                        <span class="jump-count">{fmt::count(n)}</span>
                    </a>
                </li>
            }
        })
        .collect_view()
        .into_any()
}

/// The entries of one kind, with the find field and the order.
fn kind_part(book: &Book, kind: EntryKind, state: State) -> AnyView {
    let (stubs, _) = arranged(book.stubs().filter(|s| s.kind == kind).cloned().collect());
    let total = stubs.len();
    let place = Shared::new(book.places(&stubs));
    let stubs = Shared::new(stubs);
    let facts = read_facts(book, &stubs);
    let name = Memo::new(move |_| state.with(|state| state.1.clone()));
    let sort = Memo::new(move |_| state.with(|state| state.2));
    let wanted = Memo::new(move |_| name.with(|name| needle(name)));

    let field = {
        let book = book.clone();
        name_field(
            match use_ui_language().get() {
                UiLanguage::English => format!("Find in {}", kind_count(kind, total)),
                UiLanguage::German => format!(
                    "In {} suchen",
                    localized_count(UiLanguage::German, kind, total)
                ),
            },
            name.into(),
            move |route, name| {
                let sort = match &route {
                    Route::BookKind { source, sort, .. } if *source == book.source => *sort,
                    Route::Book { source, .. } if *source == book.source => ListSort::Name,
                    _ => return None,
                };
                Some(book.route(Part::Kind(kind), sort, name))
            },
        )
    };
    let order = {
        let book = book.clone();
        sort_select(sort, &[ListSort::Page], move |sort| {
            push(&book.route(Part::Kind(kind), sort, name.get_untracked()));
        })
    };
    let filter = categories::has_filters(kind).then(|| {
        let limited = Route::browse_kind(kind).with_source(Some(book.source.clone()));
        let href = move || limited.clone().with_name(name.get()).href();
        let title = book
            .library
            .source(&book.source)
            .map(|source| source.title.as_str());
        let label = format!(
            "Filter the {} of {}",
            kind_count(kind, total),
            title.unwrap_or_default()
        );
        view! {
            <a class="page-link" href=href aria-label=label>
                <span>{ui_label("Filter")}</span>
                {icons::chevron_right_large()}
            </a>
        }
    });

    // The numbers decide the page order of a book with chapters, so its rows wait for all of them.
    let waits = book.chaptered;
    #[cfg(not(feature = "single-file"))]
    let language = crate::rules_language::use_rules_language();
    let shown = {
        let (stubs, names) = (stubs.clone(), Shared::new(OnceCell::<Names>::new()));
        Memo::new(move |_| {
            let mut rows: Vec<usize> = wanted.with(|needle| {
                if needle.is_empty() {
                    return (0..stubs.len()).collect();
                }
                let named = names
                    .get_or_init(|| Names::new(stubs.iter().map(|stub| stub.title.as_str())))
                    .matching(needle);
                #[cfg(not(feature = "single-file"))]
                let named = {
                    let mut named = named;
                    crate::list_filter::include_localized_names(
                        language,
                        needle,
                        false,
                        &mut named,
                        stubs.iter().map(|stub| (&stub.id, None)),
                    );
                    named
                };
                named
                    .into_iter()
                    .enumerate()
                    .filter_map(|(row, matches)| matches.then_some(row))
                    .collect()
            });
            if sort.get() == ListSort::Page {
                if !waits {
                    sort_by_page(&mut rows, &place, None);
                } else if !facts.with(|facts| {
                    if facts.done {
                        sort_by_page(&mut rows, &place, Some(&facts.rows));
                    }
                    facts.done
                }) {
                    return None;
                }
            }
            Some(rows)
        })
    };
    let language = use_ui_language();
    let status = move || {
        let language = language.get();
        let Some(rows) = shown.with(|rows| rows.as_ref().map(Vec::len)) else {
            return language
                .text("Loading page numbers…", "Seitenzahlen werden geladen …")
                .to_string();
        };
        if wanted.with(String::is_empty) {
            String::new()
        } else if rows == 0 {
            name.with(|name| {
                let name = name.trim();
                match language {
                    UiLanguage::English => {
                        format!("No {} match \"{name}\".", kind.label().to_lowercase())
                    }
                    UiLanguage::German => format!("Keine Treffer für „{name}“."),
                }
            })
        } else {
            match language {
                UiLanguage::English => {
                    format!("{} of {}", fmt::count(rows), kind_count(kind, total))
                }
                UiLanguage::German => format!(
                    "{} von {}",
                    fmt::count(rows),
                    localized_count(language, kind, total)
                ),
            }
        }
    };
    let row = row_maker(book, kind, &stubs, facts);
    let marked = book.marked;
    let list = move || {
        let rows = shown.get()?;
        (!rows.is_empty()).then(|| {
            let whole = returns_to_place() || marked.with(Option::is_some);
            let items = in_frames(rows, whole, row.clone());
            view! { <ul class="entry-list book-rows">{items}</ul> }
        })
    };
    view! {
        <section class="book-part" aria-labelledby="book-part-head">
            <h2 class="sr-only" id="book-part-head">{ui_label(kind.label())}</h2>
            <div class="book-part-tools">
                {field}
                <div class="book-part-order">{order}{filter}</div>
            </div>
            <p class="status book-part-status" role="status">{status}</p>
            {list}
        </section>
    }
    .into_any()
}

fn short_groups(tree: &BookTree, stubs: &[&EntryStub]) -> Vec<(EntryKind, Vec<usize>)> {
    let place = places(tree);
    let positions: Vec<_> = stubs
        .iter()
        .map(|s| place.get(&s.id).copied().unwrap_or(usize::MAX))
        .collect();
    let mut rows: Vec<usize> = (0..stubs.len()).collect();
    sort_by_page(&mut rows, &positions, None);
    under_kinds(&rows, |row| stubs[row].kind)
}

/// Entry addresses carry the book, but no sort or filter. Follow the default
/// list: the whole short book under its headings, or the current kind A to Z.
pub(super) fn list_neighbors(
    library: &Library,
    tree: &BookTree,
    id: &EntryId,
    short: bool,
) -> (Option<ReadingNeighbor>, Option<ReadingNeighbor>) {
    let Some(here) = library.stub(id) else {
        return (None, None);
    };
    let stubs: Vec<_> = library
        .catalog()
        .entries
        .iter()
        .filter(|s| (short || s.kind == here.kind) && library.stub_is_in_source(s, &tree.source))
        .collect();
    let mut order = Vec::with_capacity(stubs.len());
    if short {
        for (_, mut group) in short_groups(tree, &stubs) {
            order.append(&mut group);
        }
    } else {
        let rows: Vec<_> = stubs
            .iter()
            .map(|s| (s.title.as_str(), s.id.as_str()))
            .collect();
        for row in super::list_order::list_order(&rows) {
            order.push(row.index);
        }
    }
    let Some(at) = order.iter().position(|&i| &stubs[i].id == id) else {
        return (None, None);
    };
    let step = |&i: &usize| ReadingNeighbor {
        entry: stubs[i].id.clone(),
        title: stubs[i].title.clone(),
        chapter: String::new(),
        crossing: false,
    };
    (order[..at].last().map(step), order.get(at + 1).map(step))
}

/// A short book: every entry in one list in page order, under its kind when there are several.
fn one_list(book: Book) -> AnyView {
    let Some(tree) = book.lookup.book_at(book.index) else {
        return ().into_any();
    };
    let stubs: Vec<_> = book.stubs().collect();
    if stubs.is_empty() {
        return view! { <p class="muted">{ui_label("This book has no entries to show.")}</p> }
            .into_any();
    }
    let groups = short_groups(tree, &stubs);
    let stubs: Vec<EntryStub> = stubs.into_iter().cloned().collect();
    let headed = groups.len() > 1;
    let stubs = Shared::new(stubs);
    let facts = read_facts(&book, &stubs);
    let groups = groups
        .into_iter()
        .map(|(kind, rows)| {
            let row = row_maker(&book, kind, &stubs, facts);
            let head =
                headed.then(|| view! { <h2 class="book-kind-head">{ui_label(kind.label())}</h2> });
            let marked = book.marked;
            // An old address names its row a moment after the list is drawn.
            let items = move || {
                marked.track();
                go_to_row(MARKED_ID.to_string());
                rows.iter().map(|&index| row(index)).collect_view()
            };
            view! {
                {head}
                <ul class="entry-list book-rows">{items}</ul>
            }
        })
        .collect_view();
    view! { <div class="book-one-list">{groups}</div> }.into_any()
}

type RowMaker = Shared<Box<dyn Fn(usize) -> AnyView>>;

/// Draws one row: the title, then what tells it from the others and where it is printed. The
/// text arrives with the entry's file, so the title stands before it.
fn row_maker(
    book: &Book,
    kind: EntryKind,
    stubs: &Shared<Vec<EntryStub>>,
    facts: RwSignal<Facts, LocalStorage>,
) -> RowMaker {
    let parents: Option<RowParents> =
        row_parents::names_parent(kind).then(|| row_parents_of(&book.library, kind, stubs));
    let (stubs, source, marked) = (stubs.clone(), book.source.clone(), book.marked);
    Shared::new(Box::new(move |row: usize| {
        let stub = &stubs[row];
        let href = Route::Entry {
            id: stub.id.clone(),
            anchor: None,
            book: Some(source.clone()),
            chain: None,
            section: None,
            arch: Default::default(),
        }
        .href();
        let is_marked = marked.with_untracked(|marked| marked.as_ref() == Some(&stub.id));
        let (id, alternate) = (stub.id.clone(), row_parents::is_alternate(stub));
        let text = move || {
            let parent = parents.and_then(|parents| {
                parents.with(|map| {
                    row_parents::line(alternate, map.as_ref().and_then(|map| map.get(&id)), None)
                })
            });
            let text = facts.with(|facts| row_text(parent.as_deref(), facts.rows[row].as_ref()));
            (!text.is_empty()).then(|| view! { <span class="muted row-source">{text}</span> })
        };
        view! {
            <li>
                <a href=href id=is_marked.then_some(MARKED_ID)
                    aria-current=is_marked.then_some("location")>{stub.title.clone()}</a>
                {text}
            </li>
        }
        .into_any()
    }))
}

/// The rows of a long list, some in each frame. `whole` draws them at once.
fn in_frames(rows: Vec<usize>, whole: bool, row: RowMaker) -> impl IntoView {
    let drawn = drawn_in_frames(rows.len().div_ceil(ROWS_PER_FRAME), whole);
    if whole {
        go_to_row(MARKED_ID.to_string());
    }
    rows.chunks(ROWS_PER_FRAME)
        .enumerate()
        .map(|(at, part)| {
            let on = Memo::new(move |_| drawn.get() > at);
            let (part, row) = (part.to_vec(), row.clone());
            move || {
                on.get()
                    .then(|| part.iter().map(|&index| row(index)).collect_view())
            }
        })
        .collect_view()
}

/// What the rows of a list know from the files of their entries.
#[derive(Clone, Default)]
struct Facts {
    rows: Vec<Option<Fact>>,
    /// Every file has been read, or could not be.
    done: bool,
}

/// The books whose facts are kept.
const KEPT_BOOKS: usize = 4;

type BookFacts = Rc<RefCell<HashMap<EntryId, Fact>>>;

thread_local! {
    /// The facts of the last few books, so that a return to one reads no file again (#1137). The
    /// key names the library version and the book.
    static KEPT: RefCell<Lru<String, BookFacts>> = RefCell::new(Lru::new(KEPT_BOOKS));
}

/// Reads the page and the rating of each row from the entry files, in the order of the list, so
/// the rows on the first screen have theirs first. A file that cannot be read leaves its rows with
/// their title.
fn read_facts(book: &Book, stubs: &Shared<Vec<EntryStub>>) -> RwSignal<Facts, LocalStorage> {
    let key = format!("{}/{}", book.library.version(), book.source);
    let kept = KEPT.with_borrow_mut(|books| {
        books.get(&key).unwrap_or_else(|| {
            let kept = BookFacts::default();
            books.insert(key.clone(), kept.clone());
            kept
        })
    });
    let rows: Vec<Option<Fact>> = stubs
        .iter()
        .map(|stub| kept.borrow().get(&stub.id).cloned())
        .collect();
    let done = rows.iter().all(Option::is_some);
    let facts = RwSignal::new_local(Facts { rows, done });
    if done {
        return facts;
    }
    let (library, source, stubs) = (book.library.clone(), book.source.clone(), stubs.clone());
    let mut part = late_part();
    leptos::task::spawn_local(async move {
        let mut files: Vec<(&str, Vec<usize>)> = Vec::new();
        for (row, stub) in stubs.iter().enumerate() {
            match files.iter_mut().find(|(file, _)| *file == stub.shard) {
                Some((_, rows)) => rows.push(row),
                None => files.push((&stub.shard, vec![row])),
            }
        }
        // Every update visits each row on screen, so the updates get rarer: after 1, 2, 4, … files.
        let (last, mut due) = (files.len() - 1, 0);
        let mut read: Vec<(usize, Fact)> = Vec::new();
        for (at, (file, rows)) in files.into_iter().enumerate() {
            // A big list is in most files of its kind. Each is read for this one look and not kept,
            // and the reading ends when the reader has left the list.
            if facts.is_disposed() {
                return;
            }
            for entry in library.shard_once(file).await.unwrap_or_default().iter() {
                let Some(&row) = rows.iter().find(|&&row| stubs[row].id == entry.id) else {
                    continue;
                };
                let fact = Fact::read(entry, &source);
                kept.borrow_mut().insert(entry.id.clone(), fact.clone());
                read.push((row, fact));
            }
            if at < due && at < last {
                continue;
            }
            due = 2 * at + 1;
            let read = std::mem::take(&mut read);
            let held = facts.try_update(|facts| {
                for (row, fact) in read {
                    facts.rows[row] = Some(fact);
                }
                facts.done = at == last;
            });
            if held.is_none() {
                return;
            }
            // The rows that have their text now are one part, and the next ones another.
            part = late_part();
        }
        drop(part);
    });
    facts
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_count_names_the_kind() {
        assert_eq!(kind_count(EntryKind::Creature, 14), "14 creatures");
        assert_eq!(kind_count(EntryKind::ClassOption, 1), "1 class option");
        assert_eq!(kind_count(EntryKind::Item, 1022), "1,022 items");
    }
}
