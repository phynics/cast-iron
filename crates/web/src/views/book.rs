//! The book view: one publication's page, its chapter pages, and the previous/next control that an
//! entry shows for its place in a book. The entries of the book page are `views/book_list.rs`.
//!
//! Nothing in this module sorts. Every list below follows the draft order in `books.json`.
//! The chapter list and the chapter pages leave out every kind that has its own list page
//! (see `cast_iron_schema::books::LEAVE_OUT_LINKED_KINDS`); they keep every chapter's real path, so
//! a chapter link and the trail above an entry mean what they meant. A `?c=` address names its row
//! by identity (`ContentsRow`); an old one that holds a position resolves through the library's
//! legacy table.
//!
//! A corpus-marked node collapses to one row at any level. Otherwise a node below chapter level
//! that is itself an entry collapses when its own page lists every entry below it
//! (`BookNode::lists_children`, computed by the compiler). An unmarked top-level chapter keeps
//! its chapter page. Reading order does not change: previous and next still visit every child in
//! book order.

use crate::book_list::{kinds_by_size, knows_chapters};
use crate::fmt;
use crate::graph::{BookLookup, node_at};
use crate::library::{Library, use_library};
use crate::route::{self, Route, replace, toc_id, use_route};
use crate::store::ContinuePoint;
use crate::views::book_list;
use crate::views::chapter::chapter_body;
use crate::views::continue_reading;
use crate::views::crumbs::{Crumb, Crumbs};
use crate::views::discovery_language::label as ui_label;
use crate::views::icons;
use crate::views::sources::aon_line;
use crate::views::spellcasting::plain_click;
use crate::views::util::{Shared, library_error, local_resource, old_library, set_title};
use cast_iron_schema::books::{
    ChapterRow, ContentsRow, Hide, chapter_rows as schema_chapter_rows, contents_row,
    hidden_from_contents, left_contents, legacy_anchor_path, moved_row_entry, resolve_contents_row,
    resolve_legacy_anchor,
};
use cast_iron_schema::{BookNode, BookTree, EntryId, EntryKind, LegacyBook, LegacySections};
use leptos::prelude::*;
use leptos::task::spawn_local;
use std::collections::{HashMap, HashSet};

/// The kinds a book holds, with their counts, in the order of Home's category directory. Empty
/// kinds and Rules are left out. The rules appear in the chapter text.
pub fn kinds_in_book(counts: &[(EntryKind, usize)]) -> Vec<(EntryKind, usize)> {
    let (primary, more) = crate::views::categories::arrange(counts);
    primary.into_iter().chain(more).collect()
}

/// The Contents row that a route marks.
fn chapter_of(route: &Route, source: &str) -> Option<ContentsRow> {
    match route {
        Route::Book {
            source: s,
            chapter: Some(path),
        } if s == source => Some(path.clone()),
        _ => None,
    }
}

/// True when Contents shows this node as one row and hides its children.
///
/// The corpus marker wins at every level, including a top-level chapter. Without it, a top-level
/// chapter keeps its chapter page and printed sections. Below chapter level the automatic rule
/// still applies: the node is itself an entry and its page lists every entry below it
/// (`BookNode::lists_children`, recorded by the compiler). A hidden entry cannot be the row's
/// link, so an unmarked hub keeps the branch for whatever its children still show.
pub fn node_collapses(node: &BookNode, hide: Hide<'_>, is_chapter: bool) -> bool {
    node.collapse
        || (!is_chapter
            && node.lists_children
            && node.entry.as_ref().is_some_and(|entry| !hide(entry)))
}

/// The chapter pages of a book, in Contents order.
pub fn chapter_rows(book: &BookTree, hide: Hide<'_>) -> Vec<ChapterRow> {
    schema_chapter_rows(book, hide)
        .into_iter()
        .map(|row| ChapterRow {
            title: crate::views::util::section_label(&row.title),
            ..row
        })
        .collect()
}

/// The one line under the chapter list. Every book's order is a draft until its evidence is complete
/// (PRODUCT.md), so a book with review items says so, quietly; the long notes stay in
/// `docs/research/book-order-evidence.md`.
pub const REVIEW_LINE: &str = "Section order not yet fully checked against the printed book";

/// The review line for a book, or `None` when the compiler recorded no open question.
pub fn review_line(review: &[String]) -> Option<&'static str> {
    (!review.is_empty()).then_some(REVIEW_LINE)
}

/// The one line that a book page shows while the book is turned off. It states what the reader
/// loses, and nothing else: the choice itself lives on Manage books.
pub const BOOK_OFF_LINE: &str =
    "This book is turned off. Its entries don't appear in search or lists.";

/// The off line as a paragraph: the words, then a plain link to Manage books. The link is not a
/// toggle; books switch only there. It opens the page as the link on Books does, with no scroll
/// to the book's row.
fn off_line() -> impl IntoView {
    view! {
        <p class="muted book-off-line" data-testid="book-off-line">
            {BOOK_OFF_LINE}" "
            <a class="count-action" href=Route::books_manage().href()>{ui_label("Manage books")}</a>
        </p>
    }
}

/// Draw a chapter's entries only when the reader opens that kind. The book address
/// on each entry keeps the book context, and Back reopens the same disclosure.
fn kind_section(library: &Library, source: &str, node: &BookNode) -> Option<AnyView> {
    let groups = kinds_under(node, |id| library.stub(id).map(|stub| stub.kind));
    if groups.is_empty() {
        return None;
    }
    let rows = groups
        .into_iter()
        .map(|(kind, entries)| {
            let count = fmt::count(entries.len());
            let library = library.clone();
            let source = source.to_owned();
            let opened = RwSignal::new(false);
            let on_toggle = move |event: leptos::ev::Event| {
                if !opened.get_untracked()
                    && event_target::<web_sys::HtmlDetailsElement>(&event).open()
                {
                    opened.set(true);
                }
            };
            view! {
                <li>
                    <details data-keep=kind.slug() on:toggle=on_toggle>
                        <summary class="jump">
                            <span class="book-kind-label">{ui_label(kind.label())}</span>" "
                            <span class="book-kind-count">{count}</span>
                            {icons::chevron_right("disclosure-chevron")}
                        </summary>
                        {move || opened.get().then(|| {
                            let links = chapter_links(&entries, &library, &source);
                            view! { <ul class="rel-list">{links}</ul> }
                        })}
                    </details>
                </li>
            }
        })
        .collect_view();
    Some(
        view! {
            <section class="book-in-this-book" aria-labelledby="chapter-in-this-chapter-head">
                <h2 id="chapter-in-this-chapter-head">{ui_label("In this chapter")}</h2>
                <ul class="jump-list book-kinds">{rows}</ul>
            </section>
        }
        .into_any(),
    )
}

struct ChapterEntry {
    id: EntryId,
    section: String,
}

/// The catalog may give several entries the same title, even in one chapter.
/// Use the section shown in the book, then the occurrence for identical paths.
fn chapter_links(
    entries: &[ChapterEntry],
    library: &Library,
    source: &str,
) -> impl IntoView + use<> {
    let mut counts = HashMap::new();
    for entry in entries {
        if let Some(stub) = library.stub(&entry.id) {
            *counts.entry(stub.title.as_str()).or_insert(0) += 1;
        }
    }
    let mut occurrences = HashMap::new();
    entries
        .iter()
        .filter_map(|entry| {
            let title = &library.stub(&entry.id)?.title;
            let mut label = title.clone();
            if counts[title.as_str()] > 1 {
                if !entry.section.is_empty() {
                    label = format!("{title} ({})", entry.section);
                }
                let n = occurrences.entry(label.clone()).or_insert(0);
                *n += 1;
                if *n > 1 {
                    label = format!("{label} {n}");
                }
            }
            let href = Route::entry_in_book(entry.id.clone(), source).href();
            Some(view! { <li><a href=href>{label}</a></li> })
        })
        .collect_view()
}

/// Each listed entry belongs to its first placement in this chapter. The count
/// and the links come from the same list, even for repeated or nested entries.
fn kinds_under(
    node: &BookNode,
    kind_of: impl Fn(&EntryId) -> Option<EntryKind>,
) -> Vec<(EntryKind, Vec<ChapterEntry>)> {
    fn walk<'a>(
        node: &'a BookNode,
        path: &mut Vec<&'a str>,
        visit: &mut impl FnMut(&'a EntryId, &[&str]),
    ) {
        if let Some(entry) = &node.entry {
            visit(entry, path);
        }
        path.push(&node.title);
        for child in &node.children {
            walk(child, path, visit);
        }
        path.pop();
    }
    let mut seen = HashSet::new();
    let mut groups: HashMap<_, Vec<_>> = HashMap::new();
    walk(node, &mut Vec::new(), &mut |id, path| {
        if seen.insert(id)
            && let Some(kind) = kind_of(id)
            && kind != EntryKind::Rule
        {
            groups.entry(kind).or_default().push(ChapterEntry {
                id: id.clone(),
                section: path.get(1..).unwrap_or_default().join(" › "),
            });
        }
    });
    let counts: Vec<_> = groups
        .iter()
        .map(|(&kind, ids)| (kind, ids.len()))
        .collect();
    kinds_in_book(&counts)
        .into_iter()
        .filter_map(|(kind, _)| groups.remove(&kind).map(|ids| (kind, ids)))
        .collect()
}

/// What a book address says when the library holds no such book, in the words of a player. It
/// mirrors `Entry unavailable`: an alert, a way to Books and a way Home, and no id.
pub const BOOK_UNAVAILABLE_TITLE: &str = "Book unavailable";
pub const BOOK_UNAVAILABLE_LINE: &str =
    "This book isn't in your library. The link may be old or mistyped.";

/// A book's contents or chapter that cannot be read: no file name, which goes under details.
pub(super) fn unreadable_book(detail: String) -> AnyView {
    library_error(
        (
            "This book's contents can't be read on this device.",
            "Der Inhalt dieses Buchs kann auf diesem Gerät nicht gelesen werden.",
        ),
        detail,
    )
}

const NO_ORDER: (&str, &str) = (
    "This library has no chapter order.",
    "Für diese Bibliothek gibt es keine Kapitelreihenfolge.",
);
const CHAPTER_UNAVAILABLE_TITLE: &str = "Chapter unavailable";

#[component]
pub fn BookUnavailable() -> impl IntoView {
    let title = ui_label(BOOK_UNAVAILABLE_TITLE);
    crate::views::util::effect(move || set_title(title()));
    view! {
        <div class="wide book">
            <h1>{ui_label(BOOK_UNAVAILABLE_TITLE)}</h1>
            <p class="error" role="alert" data-testid="book-unavailable">{ui_label(BOOK_UNAVAILABLE_LINE)}</p>
            <p>
                <a href=Route::books().href()>{ui_label("Browse all books")}</a>{crate::ui_language::label(" or ", " oder ")}
                <a href=Route::Home.href()>{ui_label("go to Home")}</a>"."
            </p>
        </div>
    }
}

#[component]
pub fn BookView(source: String) -> impl IntoView {
    let library = use_library();
    let Some(info) = library.source(&source) else {
        return view! { <BookUnavailable /> }.into_any();
    };
    set_title(&info.title);
    let lookup = {
        let library = library.clone();
        local_resource(async move { library.books().await })
    };
    // The reader's place in this book, read once per mount. The page remounts when Back returns
    // from an entry, so a visit made there shows here without a reload.
    let saved = RwSignal::new(None::<ContinuePoint>);
    let points_loaded = RwSignal::new(false);
    {
        let library = library.clone();
        let source = source.clone();
        let part = route::late_part();
        spawn_local(async move {
            let points = continue_reading::load(&library).await;
            saved.set(continue_reading::for_book(&points, &source).cloned());
            points_loaded.set(true);
            drop(part);
        });
    }
    let current = use_route();
    let initial = chapter_of(&current.get_untracked(), &source);
    let target = RwSignal::new(initial);
    {
        // Back and forward change the chapter in the URL without rebuilding this page.
        let source = source.clone();
        crate::views::util::effect(move || {
            let wanted = chapter_of(&current.get(), &source);
            if wanted != target.get_untracked() {
                target.set(wanted);
            }
        });
    }

    let title = info.title.clone();
    // The catalog count is known at once, so the line does not wait for `books.json`.
    let count = match kinds_by_size(&library.kinds_of_source(&source)).as_slice() {
        [(kind, n)] => book_list::kind_count(*kind, *n),
        _ => {
            let entries = library
                .source_entry_counts()
                .get(&source)
                .copied()
                .unwrap_or(0);
            fmt::pluralize(entries, "entry", "entries")
        }
    };
    let meta = fmt::book_line(info.publication_date.as_deref(), &count);
    let printing = info.printing;
    // The notices are printed once, at the bottom, each distinct notice once.
    let aon = aon_line(info.aon.as_deref());
    let notices = info
        .copyright
        .as_deref()
        .map(fmt::notice_lines)
        .unwrap_or_default()
        .into_iter()
        .map(|line| view! { <p class="copyright">{line}</p> })
        .collect_view();
    // The page shows one plain line while the book is off, and nothing when it is on. The
    // selection is read reactively so a change written elsewhere reaches this page too.
    let revision = library.selection_revision();
    let state_library = library.clone();
    let state_source = source.clone();
    let book_off = move || {
        revision.get();
        !state_library.book_active(&state_source)
    };
    // The saved place in this book, under the meta line. A point whose entry left the library
    // was already dropped by the load, so this only fails when there is nothing to show.
    let continue_link = {
        let library = library.clone();
        move || {
            let point = saved.get()?;
            let stub = library.stub(&point.entry_id)?;
            let to = point.route();
            let (href, place) = (to.href(), point.place);
            // A new tab opens the entry at the top: the address does not name the place.
            let open = move |event: web_sys::MouseEvent| {
                if plain_click(&event) {
                    route::continue_at(to.clone(), place.clone());
                }
            };
            Some(view! {
                <p class="continue-reading" data-testid="continue-reading">
                    <a href=href on:click=open>"Continue reading: "{stub.title.clone()}</a>
                </p>
            })
        }
    };
    view! {
        <div class="wide book" data-points-loaded=move || points_loaded.get().then_some("")>
            <h1>{title}</h1>
            <p class="muted book-meta-line" data-testid="source-count">{meta}</p>
            {printing.map(|n| view! { <p class="muted book-meta-line" data-testid="book-printing">{fmt::printing_line(n)}</p> })}
            {continue_link}
            {move || book_off().then(off_line)}
            {move || {
                let source = source.clone();
                let library = library.clone();
                lookup.with(|state| match state {
                    None => view! { <p class="status" role="status">{ui_label("Loading contents…")}</p> }.into_any(),
                    Some(Err(error)) => unreadable_book(error.to_string()),
                    Some(Ok(None)) => old_library(NO_ORDER),
                    Some(Ok(Some(books))) => match books.books().iter().position(|b| b.source == source) {
                        Some(index) => contents(Shared::from_rc(books.clone()), &library, index, target),
                        None => view! {
                            <p class="notice">{ui_label("This library has no chapter order for this book.")}</p>
                        }.into_any(),
                    },
                })
            }}
            <footer class="colophon">
                {notices}
                {aon}
                <p class="muted"><a class="touch-link" href=Route::Legal.href()>{ui_label("Legal and attribution")}</a></p>
            </footer>
        </div>
    }
    .into_any()
}

/// One chapter page: the text of the chapter (`views::chapter`), and the way to the chapters around
/// it.
#[component]
pub fn ChapterView(
    source: String,
    chapter: String,
    /// A section row to scroll to after the chapter page renders.
    anchor: Option<String>,
) -> impl IntoView {
    let library = use_library();
    if library.source(&source).is_none() {
        return view! { <BookUnavailable /> }.into_any();
    }
    let lookup = {
        let library = library.clone();
        local_resource(async move { library.books().await })
    };
    let current = use_route();
    // A saved `toc-2-26` address names a row by its old position. It opens the row it stood for,
    // as a stable address: the table of the library decides, or, for a library without one, the
    // library's own tree. A row that has left the book opens its chapter.
    if let Some(old) = anchor
        .clone()
        .filter(|anchor| legacy_anchor_path(anchor).is_some())
    {
        let here = Route::BookChapter {
            source: source.clone(),
            chapter: chapter.clone(),
            anchor: Some(old.clone()),
        };
        let chapter = chapter.clone();
        let table_library = library.clone();
        replace_from_legacy_table(&library, &source, here, move |tree, hide, rows| {
            let moved = rows
                .as_ref()
                .and_then(|book| book.sections.get(&old))
                .and_then(|anchor| moved_route(&table_library, tree, &chapter, Some(anchor)));
            if let Some(route) = moved {
                return route;
            }
            let target = resolve_legacy_anchor(
                tree,
                hide,
                rows.as_ref().map(|book| &book.sections),
                &chapter,
                &old,
            );
            Route::BookChapter {
                source: tree.source.clone(),
                chapter: target
                    .as_ref()
                    .map_or(chapter, |target| target.chapter.clone()),
                anchor: target.map(|target| target.anchor),
            }
        });
    }
    {
        // An address of a deity or template row, or of a chapter that is one, opens the entry.
        let (moved_library, moved_source) = (library.clone(), source.clone());
        let (moved_chapter, moved_anchor) = (chapter.clone(), anchor.clone());
        crate::views::util::effect(move || {
            lookup.with(|state| {
                let Some(Ok(Some(books))) = state else {
                    return;
                };
                let Some(tree) = books.book(&moved_source) else {
                    return;
                };
                // The list by page is no chapter. Its old address opens the book at the entry. A
                // positional anchor is replaced by a stable one first (see above).
                if !knows_chapters(tree) {
                    if moved_anchor
                        .as_deref()
                        .is_none_or(|anchor| legacy_anchor_path(anchor).is_none())
                    {
                        replace(&Route::Book {
                            source: tree.source.clone(),
                            chapter: moved_anchor.clone().map(|anchor| ContentsRow::Stable {
                                chapter: moved_chapter.clone(),
                                anchor: Some(anchor),
                            }),
                        });
                    }
                } else if let Some(route) = moved_route(
                    &moved_library,
                    tree,
                    &moved_chapter,
                    moved_anchor.as_deref(),
                ) {
                    replace(&route);
                }
            });
        });
        // The chapter page arrives after `books.json` loads, so the frame's own anchor scroll
        // may run before the row exists. Repeat it when the content is on screen. The same goes
        // for the offset that Back restores, which wins over the anchor (#956).
        crate::views::util::effect(move || {
            let wanted = anchor
                .clone()
                .or_else(|| current.with(|route| route.anchor().map(|a| a.into_owned())));
            let ready = lookup.with(|state| matches!(state, Some(Ok(Some(_)))));
            if let (true, Some(anchor)) = (ready, wanted) {
                go_to_row(anchor);
            }
        });
    }
    let revision = library.selection_revision();
    let state_library = library.clone();
    let state_source = source.clone();
    let book_off = move || {
        revision.get();
        !state_library.book_active(&state_source)
    };
    let source_for_view = source.clone();
    view! {
        <div class="wide book chapter-page">
            {move || {
                let source = source_for_view.clone();
                let library = library.clone();
                lookup.with(|state| match state {
                    None => view! { <p class="status" role="status">{ui_label("Loading chapter…")}</p> }.into_any(),
                    Some(Err(error)) => {
                        set_title(ui_label(CHAPTER_UNAVAILABLE_TITLE)());
                        view! {
                            <h1>{ui_label(CHAPTER_UNAVAILABLE_TITLE)}</h1>
                            {unreadable_book(error.to_string())}
                        }.into_any()
                    }
                    Some(Ok(None)) => old_library(NO_ORDER),
                    Some(Ok(Some(books))) => {
                        let Some(tree) = books.book(&source) else {
                            return view! {
                                <p class="notice">{ui_label("This library has no chapter order for this book.")}</p>
                            }.into_any();
                        };
                        if !knows_chapters(tree) {
                            return ().into_any();
                        }
                        let hide = hides_from_contents(&library);
                        let rows = chapter_rows(tree, &hide);
                        let Some(row) = rows.iter().find(|row| row.id == chapter) else {
                            set_title(ui_label(CHAPTER_UNAVAILABLE_TITLE)());
                            return view! {
                                <h1>{ui_label(CHAPTER_UNAVAILABLE_TITLE)}</h1>
                                <p class="error" role="alert">{ui_label("This chapter isn't in this book. The link may be old or mistyped.")}</p>
                                <p>
                                    <a href=Route::Book { source: source.clone(), chapter: None }.href()>{ui_label("Open the book")}</a>{crate::ui_language::label(" or ", " oder ")}
                                    <a href=Route::books().href()>{ui_label("Browse all books")}</a>"."
                                </p>
                            }.into_any();
                        };
                        let Some(node) = node_at(tree, &row.path) else {
                            return ().into_any();
                        };
                        set_title(&row.title);
                        let book_route = Route::Book {
                            source: source.clone(),
                            chapter: None,
                        };
                        let kinds = kind_section(&library, &source, node);
                        let text = chapter_body(&library, &source, &row.id, node, &row.path, &hide, kinds);
                        let steps = chapter_steps(tree, &rows, row, &hide);
                        let book_off = book_off.clone();
                        view! {
                            <Crumbs items=vec![Crumb::new(tree.title.clone(), book_route)] />
                            <h1 data-testid="chapter-title">{row.title.clone()}</h1>
                            {move || book_off().then(off_line)}
                            {text}
                            {steps}
                        }.into_any()
                    }
                })
            }}
        </div>
    }
    .into_any()
}

/// Where a chapter address opens when what it named left Contents with its kind (#673): the
/// entry page of a deity or template row, or the book page, with its kinds, for a chapter
/// that holds nothing else. `None` for every other address.
fn moved_route(
    library: &Library,
    tree: &BookTree,
    chapter: &str,
    anchor: Option<&str>,
) -> Option<Route> {
    let moved = |id: &EntryId| {
        library
            .stub(id)
            .is_some_and(|stub| left_contents(stub.kind))
    };
    if let Some(id) = moved_row_entry(tree, &moved, chapter, anchor) {
        return Some(Route::Entry {
            id,
            anchor: None,
            book: Some(tree.source.clone()),
            chain: None,
            section: None,
            arch: Default::default(),
        });
    }
    let hide = hides_from_contents(library);
    let before = |id: &EntryId| hide(id) && !moved(id);
    let listed = |hide: Hide<'_>| {
        schema_chapter_rows(tree, hide)
            .iter()
            .any(|row| row.id == chapter)
    };
    (listed(&before) && !listed(&hide)).then(|| Route::Book {
        source: tree.source.clone(),
        chapter: None,
    })
}

/// Whether Contents leaves an entry out: the kinds that `hidden_from_contents` names.
fn hides_from_contents(library: &Library) -> impl Fn(&EntryId) -> bool + '_ {
    move |id| {
        library
            .stub(id)
            .is_some_and(|stub| hidden_from_contents(stub.kind))
    }
}

/// Replace the address `here`, an old positional one, by the route `next` computes from the
/// library's legacy table. It loads the table of `source` (`legacy_rows` keeps the rule for a
/// missing or unreadable one) and replaces only if the route is still `here`: the books load can
/// take seconds on a cold start, the reader may have gone Back or followed a link meanwhile, and
/// a `replace` now would overwrite that page.
fn replace_from_legacy_table(
    library: &Library,
    source: &str,
    here: Route,
    next: impl FnOnce(&BookTree, Hide<'_>, Option<LegacyBook>) -> Route + 'static,
) {
    // One boxed callback, so the async body below is compiled once, not once per caller.
    replace_from_legacy_table_with(library, source, here, Box::new(next));
}

type NextRoute = Box<dyn FnOnce(&BookTree, Hide<'_>, Option<LegacyBook>) -> Route>;

fn replace_from_legacy_table_with(library: &Library, source: &str, here: Route, next: NextRoute) {
    let (library, source, current) = (library.clone(), source.to_string(), use_route());
    spawn_local(async move {
        let Ok(Some(books)) = library.books().await else {
            return;
        };
        let Some(tree) = books.book(&source) else {
            return;
        };
        let rows = legacy_rows(library.legacy_sections().await, &source);
        let target = next(tree, &hides_from_contents(&library), rows);
        if current.get_untracked() == here {
            replace(&target);
        }
    });
}

/// The rows of the legacy table for `source`, as `resolve_legacy_anchor` and
/// `resolve_contents_row` take them.
///
/// `Ok(None)` is a library without the table: `None`, which resolves an old address against the
/// library's own tree. A table that exists but could not be read is an empty table, never `None`:
/// reading the address by position against the tree is the bug the table fixes, so the address
/// opens its chapter instead.
fn legacy_rows<E>(
    table: Result<Option<std::rc::Rc<LegacySections>>, E>,
    source: &str,
) -> Option<LegacyBook> {
    match table {
        Ok(Some(table)) => Some(table.book(source)),
        Ok(None) => None,
        Err(_) => Some(LegacyBook::default()),
    }
}

/// An entry link for a row of the chapters, with the book context that keeps previous/next on this
/// book after a reload.
fn entry_link(node: &BookNode, source: &str, hide: Hide<'_>) -> Option<String> {
    let entry = node.entry.as_ref().filter(|entry| !hide(entry))?;
    Some(
        Route::Entry {
            id: entry.clone(),
            anchor: node.anchor.clone(),
            book: Some(source.to_string()),
            chain: None,
            section: None,
            arch: Default::default(),
        }
        .href(),
    )
}

/// The parts of one book: its chapters, when they are known, and its entries by kind.
fn contents(
    lookup: Shared<BookLookup>,
    library: &Library,
    book: usize,
    target: RwSignal<Option<ContentsRow>>,
) -> AnyView {
    let Some(tree) = lookup.book_at(book) else {
        return ().into_any();
    };
    let target = resolve_target(lookup.clone(), library.clone(), book, target);
    let rows = if knows_chapters(tree) {
        chapter_rows(tree, &hides_from_contents(library))
    } else {
        Vec::new()
    };
    let chaptered = !rows.is_empty();
    // A row of a book without chapters is an entry of its list. A row inside a chapter is on the
    // page of the chapter.
    let marked = {
        let lookup = lookup.clone();
        Signal::derive(move || {
            let path = target.get().filter(|_| !chaptered)?;
            node_at(lookup.book_at(book)?, &path)?.entry.clone()
        })
    };
    if chaptered {
        let (lookup, library) = (lookup.clone(), library.clone());
        crate::views::util::effect(move || {
            let Some(path) = target.get().filter(|path| path.len() > 1) else {
                return;
            };
            if let Some(tree) = lookup.book_at(book)
                && let Some(ContentsRow::Stable { chapter, anchor }) =
                    contents_row(tree, &hides_from_contents(&library), &path)
            {
                replace(&Route::BookChapter {
                    source: tree.source.clone(),
                    chapter,
                    anchor,
                });
            }
        });
    }
    let chapters = chaptered.then(|| {
        let (lookup, library, count) = (lookup.clone(), library.clone(), rows.len());
        let view = move || match lookup.book_at(book) {
            Some(tree) => chapter_list(tree, &library, &rows, target),
            None => ().into_any(),
        };
        (count, Shared::new(Box::new(view) as book_list::ChapterView))
    });
    let source = tree.source.clone();
    book_list::book_list(library, &source, lookup, book, chapters, marked)
}

/// The page of a chapter. A chapter that the corpus marks to collapse opens its entry, whose page
/// lists what is under it.
fn chapter_href(tree: &BookTree, row: &ChapterRow, node: &BookNode, hide: Hide<'_>) -> String {
    let entry = node_collapses(node, hide, true)
        .then(|| entry_link(node, &tree.source, hide))
        .flatten();
    entry.unwrap_or_else(|| {
        Route::BookChapter {
            source: tree.source.clone(),
            chapter: row.id.clone(),
            anchor: None,
        }
        .href()
    })
}

/// The end of a chapter page: the chapters before and after it, in the form of the reading footer
/// of an entry.
fn chapter_steps(
    tree: &BookTree,
    rows: &[ChapterRow],
    here: &ChapterRow,
    hide: Hide<'_>,
) -> Option<AnyView> {
    let at = rows.iter().position(|row| row.id == here.id)?;
    let step = |row: Option<&ChapterRow>, next: bool| {
        let row = row?;
        let href = chapter_href(tree, row, node_at(tree, &row.path)?, hide);
        let dir = if next {
            "Next chapter"
        } else {
            "Previous chapter"
        };
        Some(step_link(href, next, dir.to_string(), row.title.clone()))
    };
    let before = step(at.checked_sub(1).and_then(|at| rows.get(at)), false);
    let after = step(rows.get(at + 1), true);
    if before.is_none() && after.is_none() {
        return None;
    }
    Some(
        view! {
            <nav class="book-bar" aria-label=ui_label("Chapters") data-testid="chapter-steps">
                <p class="book-where">{where_line(&tree.review)}</p>
                <div class="book-steps">{before}{after}</div>
            </nav>
        }
        .into_any(),
    )
}

/// One link of a reading footer.
fn step_link(href: String, next: bool, dir: String, title: String) -> AnyView {
    let class = if next {
        "step step-next"
    } else {
        "step step-prev"
    };
    view! {
        <a class=class href=href rel=if next { "next" } else { "prev" }>
            <span class="step-dir">
                {(!next).then(|| icons::arrow_left("step-arrow"))}
                {dir}
                {next.then(|| icons::arrow_right("step-arrow"))}
            </span>
            <span class="step-title">{title}</span>
        </a>
    }
    .into_any()
}

/// The chapters of a book, each a row that opens its page.
fn chapter_list(
    tree: &BookTree,
    library: &Library,
    rows: &[ChapterRow],
    target: RwSignal<Option<Vec<usize>>>,
) -> AnyView {
    let hide = hides_from_contents(library);
    let items = rows
        .iter()
        .filter_map(|row| {
            let node = node_at(tree, &row.path)?;
            let href = chapter_href(tree, row, node, &hide);
            let path = row.path.clone();
            let current = move || {
                target
                    .with(|target| target.as_ref() == Some(&path))
                    .then_some("location")
            };
            Some(view! {
                <li>
                    <a id=toc_id(&row.path) href=href aria-current=current>
                        <span>{row.title.clone()}</span>
                        {icons::chevron_right("book-row-chevron")}
                    </a>
                </li>
            })
        })
        .collect_view();
    view! {
        <section class="book-part" aria-labelledby="book-part-head">
            <h2 class="sr-only" id="book-part-head">{ui_label("Chapters")}</h2>
            <ol class="entry-list book-rows">{items}</ol>
            {review_line(&tree.review).map(|line| view! { <p class="muted review-line">{line}</p> })}
        </section>
    }
    .into_any()
}

/// The path of the row that the address marks, in the tree that is loaded. A stable address
/// resolves at once. An old positional one (`?c=3.2`) needs the library's legacy table, so it
/// resolves when the table has loaded, and then the address is replaced by the stable form of the
/// row, or by the plain book address when the row has left the book. The path scrolls into view
/// when it changes.
fn resolve_target(
    lookup: Shared<BookLookup>,
    library: Library,
    book: usize,
    target: RwSignal<Option<ContentsRow>>,
) -> RwSignal<Option<Vec<usize>>> {
    let resolved = RwSignal::new(None::<Vec<usize>>);
    crate::views::util::effect(move || {
        let row = target.get();
        resolved.set(None);
        let Some(row) = row else {
            return;
        };
        let Some(tree) = lookup.book_at(book) else {
            return;
        };
        let ContentsRow::Position(_) = &row else {
            resolved.set(resolve_contents_row(
                tree,
                &hides_from_contents(&library),
                None,
                &row,
            ));
            return;
        };
        let here = Route::Book {
            source: tree.source.clone(),
            chapter: Some(row.clone()),
        };
        replace_from_legacy_table(&library, &tree.source, here, move |tree, hide, rows| {
            let path = resolve_contents_row(tree, hide, rows.as_ref(), &row);
            Route::Book {
                source: tree.source.clone(),
                chapter: path
                    .as_deref()
                    .and_then(|path| contents_row(tree, hide, path)),
            }
        });
    });
    crate::views::util::effect(move || {
        if let Some(path) = resolved.get().filter(|path| path.len() == 1) {
            go_to_row(toc_id(&path));
        }
    });
    resolved
}

/// Scrolls to a row that is on screen now. Back returns to the offset instead.
pub(super) fn go_to_row(anchor: String) {
    request_animation_frame(move || {
        if !crate::route::restores_offset() {
            crate::route::scroll_to_anchor(&anchor);
        }
    });
}

/// The eyebrow of the reading footer: `In the book`, plus `· draft order` while the book has open
/// order questions (the same source as the review line under the chapters).
fn where_line(review: &[String]) -> &'static str {
    if review_line(review).is_some() {
        "In the book · draft order"
    } else {
        "In the book"
    }
}

/// The place of an entry in its book: its neighbours in book order. The chapters above it are the
/// entry's breadcrumb (#571), not part of this footer. It loads `books.json` after the entry is on
/// screen and shows nothing when the library has no book order or the entry is in no book. The
/// footer belongs to `?book=`: an entry opened without it does not load that file, which is large.
#[component]
pub fn BookPosition(library: Library, id: EntryId, book: Option<String>) -> impl IntoView {
    let source = book?;
    let lookup = {
        let library = library.clone();
        local_resource(async move { library.books().await })
    };
    let footer = move || {
        let id = id.clone();
        lookup.with(|state| {
            let Some(Ok(Some(books))) = state else {
                return ().into_any();
            };
            let Some(index) = books.books().iter().position(|tree| tree.source == source) else {
                return ().into_any();
            };
            let book = &books.books()[index];
            let Some(reading) = library.reading(index) else {
                return ().into_any();
            };
            let short = !reading.has_chapters()
                && library
                    .source_entry_counts()
                    .get(&source)
                    .is_some_and(|&n| n <= crate::book_list::ONE_LIST_MAX);
            // Keep the two directions in the same order. A rule omitted from
            // chapter navigation must not lead into it through an unrelated list.
            let (before, after) = if !short
                && library
                    .stub(&id)
                    .is_some_and(|s| !hidden_from_contents(s.kind))
            {
                reading.neighbors(&id)
            } else {
                book_list::list_neighbors(&library, book, &id, short)
            };
            if before.is_none() && after.is_none() {
                return ().into_any();
            }
            let step = |neighbor: Option<&crate::reading::ReadingNeighbor>, next: bool| {
                neighbor.map(|neighbor| {
                    let href = Route::entry_in_book(neighbor.entry.clone(), &source).href();
                    let chapter = crate::views::util::section_label(&neighbor.chapter);
                    let dir = match (next, neighbor.crossing) {
                        (false, false) => "Previous".to_string(),
                        (false, true) => format!("Previous in {chapter}"),
                        (true, false) => format!("Next in {}", book.title),
                        (true, true) => format!("Next in {} · {chapter}", book.title),
                    };
                    step_link(
                        href,
                        next,
                        dir,
                        crate::views::util::section_label(&neighbor.title),
                    )
                })
            };
            view! {
                <nav class="book-bar" aria-label=ui_label("Position in the book") data-testid="book-bar">
                    <p class="book-where">{where_line(&book.review)}</p>
                    <div class="book-steps">
                        {step(before.as_ref(), false)}
                        {step(after.as_ref(), true)}
                    </div>
                </nav>
            }
            .into_any()
        })
    };
    Some(footer)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_unreadable_legacy_table_never_falls_back_to_position() {
        let table = LegacySections {
            format: 1,
            books: [(
                "b".to_string(),
                [("toc-2-1".to_string(), "row-x".to_string())].into(),
            )]
            .into(),
            chapters: [(
                "b".to_string(),
                [("toc-2".to_string(), "classes".to_string())].into(),
            )]
            .into(),
        };
        let rc = std::rc::Rc::new(table);
        // The table lists the book: its rows and its chapter rows.
        let rows = legacy_rows::<()>(Ok(Some(rc.clone())), "b").unwrap();
        assert_eq!(rows.sections["toc-2-1"], "row-x");
        assert_eq!(rows.chapters["toc-2"], "classes");
        // The table lacks the book: no row resolves, so every address opens its chapter.
        assert_eq!(
            legacy_rows::<()>(Ok(Some(rc)), "other"),
            Some(LegacyBook::default())
        );
        // A library without the table resolves against its own tree.
        assert_eq!(legacy_rows::<()>(Ok(None), "b"), None);
        // A table that is listed but cannot be read is empty, not absent.
        assert_eq!(
            legacy_rows(Err("corrupt"), "b"),
            Some(LegacyBook::default())
        );
    }
    use cast_iron_schema::books::{
        contents_roots, linked_kind, listed_children, shows_in_contents,
    };

    fn node(title: &str, entry: Option<&str>, children: Vec<BookNode>) -> BookNode {
        BookNode {
            title: title.to_string(),
            entry: entry.map(|s| EntryId::parse(s).unwrap()),
            anchor: None,
            review: None,
            collapse: false,
            lists_children: false,
            children,
        }
    }

    /// Kinds by the middle part of the id, as the catalog would say them.
    fn kind_of(id: &EntryId) -> Option<EntryKind> {
        match id.as_str().split('/').nth(1)? {
            "spell" => Some(EntryKind::Spell),
            "feat" => Some(EntryKind::Feat),
            "magic-ring" | "item" => Some(EntryKind::Item),
            "class" => Some(EntryKind::Class),
            "prestige-class" => Some(EntryKind::PrestigeClass),
            "archetype" => Some(EntryKind::Archetype),
            "rule" => Some(EntryKind::Rule),
            "race" => Some(EntryKind::Race),
            "skill" => Some(EntryKind::Skill),
            _ => None,
        }
    }

    /// The rule with the exclusion on, as #158 runs it.
    fn hide(id: &EntryId) -> bool {
        kind_of(id).is_some_and(linked_kind)
    }

    #[test]
    fn the_exclusion_is_on_with_the_kind_links() {
        for kind in EntryKind::ALL {
            assert_eq!(hidden_from_contents(kind), linked_kind(kind), "{kind:?}");
        }
    }

    #[test]
    fn in_this_book_lists_home_order_without_rules_or_empty_kinds() {
        let counts: Vec<(EntryKind, usize)> = EntryKind::ALL
            .into_iter()
            .map(|kind| (kind, if kind == EntryKind::Rule { 7 } else { 1 }))
            .collect();
        let listed = kinds_in_book(&counts);
        let names: Vec<&str> = listed.iter().map(|(kind, _)| kind.label()).collect();
        assert_eq!(
            names,
            [
                "Spells",
                "Creatures",
                "Feats",
                "Items",
                "Classes",
                "Prestige classes",
                "Class options",
                "Races",
                "Traits",
                "Archetypes",
                "Racial traits",
                "Skills",
                "Afflictions",
                "Traps",
                "Haunts",
                "Deities",
                "Templates"
            ]
        );
        assert!(!listed.iter().any(|(kind, _)| *kind == EntryKind::Rule));
        assert!(
            kinds_in_book(&[(EntryKind::Spell, 0), (EntryKind::Trap, 2)])
                == vec![(EntryKind::Trap, 2)]
        );
    }

    #[test]
    fn contents_leaves_out_every_kind_with_a_list_page() {
        for kind in EntryKind::ALL {
            assert_eq!(linked_kind(kind), kind != EntryKind::Rule, "{kind:?}");
        }
    }

    #[test]
    fn a_chapter_is_listed_unless_everything_under_it_is_a_hidden_kind() {
        let spells = node(
            "Spells",
            None,
            vec![
                node("Acid Arrow", Some("ref/spell/acid-arrow"), vec![]),
                node("Alarm", Some("ref/spell/alarm"), vec![]),
            ],
        );
        assert!(!shows_in_contents(&spells, &hide));
        let mixed = node(
            "Combat",
            None,
            vec![
                node("Power Attack", Some("ref/feat/power-attack"), vec![]),
                node("Grapple", Some("ref/rule/grapple"), vec![]),
            ],
        );
        assert!(shows_in_contents(&mixed, &hide));
        assert_eq!(listed_children(&mixed, &hide), vec![1]);
        // A heading with no entry under it, and an entry the catalog does not know, stay.
        assert!(shows_in_contents(&node("Credits", None, vec![]), &hide));
        assert!(shows_in_contents(
            &node("Mystery", Some("ref/unknown/thing"), vec![]),
            &hide
        ));
        // A chapter with its own rule entry is listed even when its children are all hidden.
        let own = node(
            "Magic",
            Some("ref/rule/magic"),
            vec![node("Alarm", Some("ref/spell/alarm"), vec![])],
        );
        assert!(shows_in_contents(&own, &hide));
        assert!(listed_children(&own, &hide).is_empty());
    }

    #[test]
    fn the_catch_all_is_never_listed_and_never_becomes_the_top_level() {
        assert_eq!(
            crate::views::util::section_label("Actions In Combat"),
            "Actions in Combat"
        );

        let catch_all = node(
            "New entries (page order)",
            None,
            vec![
                node("Goblin", Some("ref/race/goblin"), vec![]),
                node("Fireball", Some("ref/spell/fireball"), vec![]),
                node("Rules", Some("ref/rule/rules"), vec![]),
            ],
        );
        let combat = node(
            "Combat",
            None,
            vec![node("Alarm", Some("ref/rule/alarm"), vec![])],
        );
        // Races and spells have list pages, so their chapters are left out; the catch-all is
        // left out too, and its rows never move to the top level.
        let books = vec![
            node("Races", Some("ref/race/human"), vec![]),
            node(
                "Spells",
                None,
                vec![node("Fireball", Some("ref/spell/fireball"), vec![])],
            ),
            combat.clone(),
            catch_all.clone(),
        ];
        assert_eq!(contents_roots(&books, &hide), vec![vec![2]]);
        let alone = vec![combat, catch_all];
        assert_eq!(contents_roots(&alone, &hide), vec![vec![0]]);
        assert!(contents_roots(&alone[1..], &hide).is_empty());
        // A chapter page leaves the catch-all out too.
        let tree = BookTree {
            source: "core".into(),
            title: "Core".into(),
            basis: String::new(),
            review: vec![],
            chapters: alone,
        };
        assert_eq!(chapter_rows(&tree, &hide).len(), 1);
    }

    #[test]
    fn the_review_line_is_shown_for_a_book_with_open_questions() {
        assert_eq!(
            review_line(&["The Classes tree is incomplete.".to_string()]),
            Some("Section order not yet fully checked against the printed book")
        );
        assert_eq!(review_line(&[]), None);
    }

    #[test]
    fn the_reading_footer_says_draft_order_only_while_the_book_has_open_questions() {
        assert_eq!(where_line(&[]), "In the book");
        assert_eq!(
            where_line(&["The Classes tree is incomplete.".to_string()]),
            "In the book · draft order"
        );
    }

    #[test]
    fn in_this_chapter_counts_each_listed_kind_once_in_home_order() {
        let tree = node(
            "Skills",
            Some("ref/skill/a"),
            vec![
                node(
                    "One",
                    Some("ref/skill/b"),
                    vec![node("Deep", Some("ref/skill/c"), vec![])],
                ),
                node("Again", Some("ref/skill/b"), vec![]),
                node("Spell", Some("ref/spell/s"), vec![]),
                node("Rule", Some("ref/rule/r"), vec![]),
                node("Unknown", Some("ref/other/x"), vec![]),
            ],
        );
        let groups = kinds_under(&tree, kind_of);
        assert_eq!(groups.len(), 2);
        assert_eq!(groups[0].0, EntryKind::Spell);
        assert_eq!(groups[0].1[0].id.as_str(), "ref/spell/s");
        assert_eq!(groups[1].0, EntryKind::Skill);
        assert_eq!(
            groups[1]
                .1
                .iter()
                .map(|e| (e.id.as_str(), e.section.as_str()))
                .collect::<Vec<_>>(),
            [
                ("ref/skill/a", ""),
                ("ref/skill/b", ""),
                ("ref/skill/c", "One")
            ]
        );
        let rules = node(
            "Combat",
            Some("ref/rule/r"),
            vec![node("Turn", None, vec![])],
        );
        assert!(kinds_under(&rules, kind_of).is_empty());
    }

    fn chapter_tree() -> BookTree {
        BookTree {
            source: "core".into(),
            title: "Core Rulebook".into(),
            basis: String::new(),
            review: vec![],
            chapters: vec![
                node(
                    "Combat",
                    Some("core/rule/combat"),
                    vec![
                        node("Actions", Some("core/rule/actions"), vec![]),
                        node("Power Attack", Some("core/feat/power-attack"), vec![]),
                        node(
                            "Cover",
                            None,
                            vec![node(
                                "Partial Cover",
                                Some("core/rule/partial-cover"),
                                vec![],
                            )],
                        ),
                    ],
                ),
                node(
                    "Magic",
                    Some("core/rule/magic"),
                    vec![node(
                        "Spells",
                        None,
                        vec![node("Fireball", Some("core/spell/fireball"), vec![])],
                    )],
                ),
                node("Credits", None, vec![]),
            ],
        }
    }

    #[test]
    fn chapter_rows_follow_contents_and_carry_permanent_ids() {
        let tree = chapter_tree();
        let rows = chapter_rows(&tree, &hide);
        assert_eq!(
            rows.iter()
                .map(|row| (row.id.as_str(), row.title.as_str()))
                .collect::<Vec<_>>(),
            [
                ("combat", "Combat"),
                ("magic", "Magic"),
                ("credits", "Credits")
            ]
        );
        // The row's path is the real tree path, so a chapter that is an entry still opens.
        assert_eq!(rows[1].path, vec![1]);
    }

    #[test]
    fn a_hub_collapses_below_chapter_level_only_with_a_visible_entry() {
        let mut hub = node(
            "Combat",
            Some("core/rule/combat"),
            vec![node("Actions", Some("core/rule/actions"), vec![])],
        );
        assert!(!node_collapses(&hub, &hide, false));
        hub.lists_children = true;
        assert!(node_collapses(&hub, &hide, false));
        // A top-level chapter keeps its chapter page even when its entry lists the children.
        assert!(!node_collapses(&hub, &hide, true));
        // A hidden hub entry has no row link, so the branch stays.
        let only_combat = |id: &EntryId| id.as_str() == "core/rule/combat";
        assert!(!node_collapses(&hub, &only_combat, false));
        // A heading without an entry never collapses by the automatic rule.
        hub.entry = None;
        assert!(!node_collapses(&hub, &hide, false));
    }

    #[test]
    fn a_marked_node_collapses_at_every_level_even_without_an_entry() {
        let mut marked = node(
            "Long list",
            Some("core/rule/long-list"),
            vec![node("Child", Some("core/rule/child"), vec![])],
        );
        marked.collapse = true;
        assert!(node_collapses(&marked, &hide, false));
        assert!(node_collapses(&marked, &hide, true));
        // The marker does not need the automatic body-link flag.
        let mut heading = node("Appendix", None, vec![]);
        heading.collapse = true;
        assert!(node_collapses(&heading, &hide, true));
        // A hidden entry still collapses a marked node; the row keeps its chapter link.
        let hidden = |id: &EntryId| id.as_str() == "core/rule/long-list";
        assert!(node_collapses(&marked, &hidden, true));
    }

    #[test]
    fn the_chapter_of_a_route_belongs_to_its_own_book() {
        let route = Route::Book {
            source: "a".into(),
            chapter: Some(ContentsRow::Position(vec![2])),
        };
        assert_eq!(
            chapter_of(&route, "a"),
            Some(ContentsRow::Position(vec![2]))
        );
        assert_eq!(chapter_of(&route, "b"), None);
        assert_eq!(chapter_of(&Route::Home, "a"), None);
    }
}
