//! The sheet that adds creatures of the library. It stays open, so that several can be added.

use std::sync::Arc;

use cast_iron_schema::EntryKind;
use cast_iron_search::normalize;

use super::*;
use crate::library::{Library, LibraryError};
use crate::list_filter::RowFacets;

/// The creatures that the list shows at first, and that `Show more creatures` adds.
const PAGE_SIZE: usize = 40;

/// A creature of the library.
pub(super) struct Listed {
    entry: EntryId,
    title: String,
    search: String,
    /// The book, when another creature has the same name.
    book: Option<String>,
    /// The printed ratings. Several stat sets have several.
    ratings: Vec<Cr>,
}

/// The creatures of the books that are on. They are read when the sheet first opens.
#[derive(Clone)]
pub(super) enum Shelf {
    Closed,
    Loading,
    Open(Arc<Vec<Listed>>),
    /// Why the library cannot be read.
    Failed(&'static str),
}

impl Shelf {
    fn all(&self) -> &[Listed] {
        match self {
            Self::Open(all) => all,
            _ => &[],
        }
    }
}

/// The names come from the catalog and the ratings from the search index, so no entry is read.
async fn list(library: &Library) -> Result<Vec<Listed>, LibraryError> {
    let index = library.search_index().await?;
    let stubs = library.entries_of_kind(EntryKind::Creature);
    let stubs: Vec<_> = stubs.filter(|stub| library.is_stub_active(stub)).collect();
    let ids: Vec<&str> = stubs.iter().map(|stub| stub.id.as_str()).collect();
    let facets = RowFacets::read(&index, &["cr"], &ids);
    let listed = stubs.iter().map(|stub| Listed {
        entry: stub.id.clone(),
        title: stub.title.clone(),
        search: normalize(&stub.title),
        book: (library.row_book(stub))
            .and_then(|id| library.source(id))
            .map(|book| book.title.clone()),
        ratings: Vec::new(),
    });
    let mut listed: Vec<_> = listed.collect();
    for value in facets.values("cr") {
        if let Some(cr) = Cr::parse(&value.value) {
            for &row in &value.rows {
                listed[row].ratings.push(cr);
            }
        }
    }
    cast_iron_sort::sort_by(&mut listed, |a, b| {
        a.search.cmp(&b.search).then_with(|| a.entry.cmp(&b.entry))
    });
    let names: Vec<_> = listed.iter().map(|one| one.search.clone()).collect();
    for (at, one) in listed.iter_mut().enumerate() {
        let same = |other: Option<&String>| other == Some(&names[at]);
        if !same(names.get(at + 1)) && !same(at.checked_sub(1).and_then(|at| names.get(at))) {
            one.book = None;
        }
    }
    Ok(listed)
}

fn load(page: Page) {
    page.shelf.set(Shelf::Loading);
    let library = page.library.get_value();
    leptos::task::spawn_local(async move {
        let read = match list(&library).await {
            Ok(all) => Shelf::Open(Arc::new(all)),
            Err(error) => Shelf::Failed(error.reader_message()),
        };
        page.shelf.try_set(read);
    });
}

pub(super) fn sheet(page: Page) -> AnyView {
    let shelf = page.shelf;
    if shelf.with_untracked(|shelf| matches!(shelf, Shelf::Closed | Shelf::Failed(_))) {
        load(page);
    }
    let query = RwSignal::new(String::new());
    let limit = RwSignal::new(PAGE_SIZE);
    let found = memo(move || {
        let needle = query.with(|query| normalize(query));
        shelf.with(|shelf| {
            let names = shelf.all().iter().map(|one| one.search.as_str());
            matches(names, &needle)
        })
    });
    let shown = derive(move || {
        let limit = limit.get();
        found.with(|found| found.iter().take(limit).copied().collect::<Vec<_>>())
    });
    let row = move |place: u32| {
        shelf.with_untracked(|shelf| match shelf.all().get(place as usize) {
            Some(listed) => creature_row(page, listed),
            None => ().into_any(),
        })
    };
    let status = derive(move || {
        shelf.with(|shelf| match shelf {
            Shelf::Closed | Shelf::Loading => "Loading creatures…".to_string(),
            Shelf::Failed(why) => why.to_string(),
            Shelf::Open(_) => match found.with(Vec::len) {
                0 => "No matching creatures.".into(),
                count => crate::fmt::pluralize(count, "creature", "creatures"),
            },
        })
    });
    let has_some = derive(move || found.with(|found| !found.is_empty()));
    let failed = derive(move || shelf.with(|shelf| matches!(shelf, Shelf::Failed(_))));
    let find = move |event| {
        query.set(event_target_value(&event));
        limit.set(PAGE_SIZE);
    };
    let retry = move |_| {
        // The button goes away with its press.
        page.sheets.focus_title();
        load(page);
    };
    let more = move |_| limit.update(|limit| *limit += PAGE_SIZE);
    let body = vec![
        view! {
            <input type="search" class="tool-find" aria-label="Find a creature" placeholder="Find a creature" autofocus
                autocomplete="off" autocapitalize="off" spellcheck="false" on:input=find />
        }
        .into_fresh(),
        view! { <p class="tool-note" class:sr-only=move || has_some.get() role="status">{words(status)}</p> }
            .into_fresh(),
        when(failed, vec![button("btn", "Retry", on(retry))]),
        when(has_some, vec![rows(vec![keyed(shown, row)])]),
        when(
            derive(move || found.with(Vec::len) > limit.get()),
            vec![button("btn", "Show more creatures", on(more))],
        ),
    ];
    (page.sheets).frame(words("Add a creature"), ().into_any(), body, page.foot())
}

fn creature_row(page: Page, listed: &Listed) -> AnyView {
    let entry = listed.entry.clone();
    let with_book = |rating: String| match &listed.book {
        Some(book) => format!("{rating} · {book}"),
        None => rating,
    };
    if listed.ratings.len() < 2 {
        let cr = listed.ratings.first().copied();
        let found = Found {
            entry,
            name: listed.title.clone(),
            set: None,
            cr,
        };
        return found_row(page, found, with_book(rating_text(cr)));
    }
    let count = {
        let entry = entry.clone();
        derive(move || {
            let number = (page.session.saved).with(|saved| saved.open().number_of_entry(&entry));
            if number == 0 {
                String::new()
            } else {
                number.to_string()
            }
        })
    };
    let open = move |opener| {
        let entry = entry.clone();
        let sheet = Sheet::new(move || creature::sets_sheet(page, entry.clone(), None));
        page.sheets.open(sheet, opener);
    };
    Row::open(listed.title.clone(), on(open))
        .note(with_book(range_text(&listed.ratings)))
        .value(count)
        .view()
}

/// A creature that a press adds, with its number. The room for the number is there from the start,
/// so that nothing moves with the first press.
pub(super) fn found_row(page: Page, found: Found, note: String) -> AnyView {
    let saved = page.session.saved;
    let name = found.name.clone();
    let found = StoredValue::new(found);
    let number =
        derive(move || found.with_value(|found| saved.with(|s| s.open().number_of(found))));
    let set = on(move |number| {
        found.with_value(|found| saved.update(|saved| saved.set_number_of(found, number)));
    });
    let add = move |_| set.run((number.get_untracked() + 1).min(MAX_NUMBER.into()));
    let head = view! {
        <button type="button" class="tool-row-name encounter-name encounter-add" on:click=add>
            {name.clone()}<small>{note}</small>
        </button>
    };
    let step = step(name, number, set)
        .count(0, MAX_NUMBER.into())
        .head(head.into_fresh());
    view! {
        <div class="encounter-found" data-none=move || (number.get() == 0).then_some("")>{step.view()}</div>
    }
    .into_fresh()
}
