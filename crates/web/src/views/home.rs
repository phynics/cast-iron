//! Home: saved entries and the category directory.

use crate::focus_guard::FocusTicket;
use crate::library::use_library;
use crate::route::{self, Route};
use crate::single_file::storage_off;
use crate::store::{self, Bookmark};
use crate::views::browse::CategoryDirectory;
use crate::views::icons;
use crate::views::util::{kind_name, set_title};
use cast_iron_schema::{EntryId, EntryKind};
use leptos::prelude::*;
use leptos::task::spawn_local;
use std::collections::BTreeSet;
use wasm_bindgen::JsCast;

/// Starred rows shown before the reader asks for the rest.
const STARRED_PREVIEW: usize = 6;

/// What one Home row shows.
struct RowData {
    id: EntryId,
    title: String,
    kind: Option<EntryKind>,
    book: Option<String>,
    /// False for a starred entry the installed library no longer holds.
    in_library: bool,
}

/// Moves focus to the star at `index` in the Starred list, or to the last one when the list is
/// shorter now. Runs after two frames, when the list has been drawn again without the removed row.
fn focus_star_near(index: usize) {
    use wasm_bindgen::JsCast;
    request_animation_frame(move || {
        request_animation_frame(move || {
            let Some(document) = web_sys::window().and_then(|window| window.document()) else {
                return;
            };
            let Ok(stars) = document.query_selector_all(".home-bookmarks .star-btn") else {
                return;
            };
            let Some(last) = stars.length().checked_sub(1) else {
                return;
            };
            if let Some(star) = stars
                .item((index as u32).min(last))
                .and_then(|node| node.dyn_into::<web_sys::HtmlElement>().ok())
            {
                let _ = star.focus();
            }
        });
    });
}

/// The id of the star of a row in the Starred list.
fn star_id(id: &EntryId) -> String {
    format!("home-star-{id}")
}

/// Lower-cased titles that occur more than once, so those rows can also name their book.
fn duplicate_titles<'a>(titles: impl Iterator<Item = &'a str>) -> BTreeSet<String> {
    let mut seen = BTreeSet::new();
    let mut duplicates = BTreeSet::new();
    for title in titles {
        let key = title.to_lowercase();
        if !seen.insert(key.clone()) {
            duplicates.insert(key);
        }
    }
    duplicates
}

/// One line: a link (title that truncates, then a muted kind and, when titles collide, the
/// book), and an optional trailing action.
fn entry_row(row: &RowData, show_book: bool, action: Option<AnyView>) -> AnyView {
    let meta = if row.in_library {
        let kind = row.kind.map(kind_name);
        let book = show_book.then(|| row.book.clone()).flatten();
        match (kind, book) {
            (Some(kind), Some(book)) => format!("{kind} · {book}"),
            (Some(kind), None) => kind.to_string(),
            (None, Some(book)) => book,
            (None, None) => String::new(),
        }
    } else {
        "Not in this library".to_string()
    };
    // The name is the bare title, except when titles collide: then it carries the kind and
    // book, so a screen reader can tell the rows apart as a sighted reader does.
    let name = if show_book && row.in_library {
        format!("{}, {}", row.title, meta.replace(" · ", ", "))
    } else {
        row.title.clone()
    };
    let body = view! {
        <span class="home-row-title">{row.title.clone()}</span>
        <span class="home-row-meta">{meta}</span>
    };
    let main = if row.in_library {
        view! { <a class="home-row-link" aria-label=name href=Route::entry(row.id.clone()).href()>{body}</a> }.into_any()
    } else {
        view! { <span class="home-row-link home-bookmark-missing">{body}</span> }.into_any()
    };
    view! { <li class="home-row">{main}{action}</li> }.into_any()
}

#[component]
pub fn Home() -> impl IntoView {
    set_title("");
    let library = use_library();
    let bookmarks = RwSignal::new(None::<Result<Vec<Bookmark>, String>>);
    // On Back the page returns to an offset that counts the starred entries above the directory,
    // so the directory waits for them (#956).
    let returns = route::returns_below_top();
    {
        let library = library.clone();
        let part = route::late_part();
        spawn_local(async move {
            let result = store::list_bookmarks().await.map_err(|e| e.to_string());
            if let Ok(list) = &result
                && list.iter().any(|b| library.stub(&b.entry_id).is_none())
            {
                let _ = library.ensure_aliases().await;
            }
            bookmarks.try_set(Some(result));
            drop(part);
        });
    }
    // Defer background search-index pre-warm until after first paint (two rAFs + macrotask
    // yield) so it does not compete with LCP or first interaction (#795). `data-index-ready`
    // marks the end of that read, so a test can wait for it before it reloads the page.
    let index_ready = RwSignal::new(false);
    {
        let library = library.clone();
        request_animation_frame(move || {
            request_animation_frame(move || {
                crate::diagnostics::mark_home();
                let library = library.clone();
                let cb = wasm_bindgen::closure::Closure::once_into_js(move || {
                    spawn_local(async move {
                        let _ = library.search_index().await;
                        crate::diagnostics::mark_index_ready();
                        // The first suggestions of Quick search wait for these, and the counts
                        // below read them. Neither is worth holding up the start for.
                        let _ = library.revisions().await;
                        index_ready.try_set(true);
                    });
                });
                if let Some(window) = web_sys::window() {
                    let _ = window.set_timeout_with_callback_and_timeout_and_arguments_0(
                        cb.as_ref().unchecked_ref(),
                        0,
                    );
                }
            });
        });
    }
    let star_error = RwSignal::new(None::<String>);
    let unstarring = RwSignal::new(false);
    let last_unstarred = RwSignal::new(None::<Bookmark>);
    // The title that Undo put back. Only a screen reader needs to hear it: the row is there.
    let restored = RwSignal::new(None::<String>);
    // Back shows the list as the reader left it (#971).
    let expanded = RwSignal::new(route::kept_shown() == Some(1));
    let starred_library = library.clone();
    let undo_library = library.clone();
    let title_ref = NodeRef::<leptos::html::H1>::new();
    // The load that turns third-party books off for an existing profile queues this once
    // (#189). Showing it retires the flag, so a reload does not repeat it.
    let third_party_notice = RwSignal::new(false);
    let part = route::late_part();
    spawn_local(async move {
        let pending = store::third_party_notice().await.ok().flatten().as_deref()
            == Some(store::THIRD_PARTY_NOTICE_PENDING);
        if pending {
            third_party_notice.set(true);
            drop(part);
            let _ = store::settle_third_party_notice().await;
        }
    });

    view! {
        <div class="wide home-page" data-index-ready=move || index_ready.get().then_some("true")>
            <h1 id="home-title" tabindex="-1" node_ref=title_ref>"Your rules reference"</h1>
            <Show when=move || use_library().discovery().entries().next().is_none()>
                <p class="notice">"No books are active. Turn some on in "<a href=Route::books_manage().href()>"Manage books"</a>"."</p>
            </Show>
            <Show when=move || third_party_notice.get()>
                <p class="notice third-party-notice" role="status">
                    "Third-party books are now off by default. Turn them on in "
                    <a href=Route::books_manage().href()>"Manage books"</a>". "
                    <button
                        class="btn btn-quiet"
                        type="button"
                        on:click=move |_| {
                            // The notice takes its button away.
                            if let Some(title) = title_ref.get_untracked() {
                                let _ = title.focus();
                            }
                            third_party_notice.set(false);
                        }
                    >
                        "Dismiss"
                    </button>
                </p>
            </Show>
            {move || star_error.get().map(|error| view! { <p class="error" role="alert">{error}</p> })}
            {move || match bookmarks.get() {
                // Nothing while loading and nothing when empty: the section appears with the first star.
                None => ().into_any(),
                // The notice above the page already says that no star is kept.
                Some(Err(_)) if storage_off() => ().into_any(),
                Some(Err(_)) => view! { <p class="error" role="alert">"Could not load starred entries."</p> }.into_any(),
                Some(Ok(items)) if items.is_empty() => ().into_any(),
                Some(Ok(items)) => {
                    let library = starred_library.clone();
                    // One row per saved item: legacy rows that resolve to a canonical id
                    // join it instead of appearing twice after a refused migration.
                    let shown = crate::views::bookmarks::shown_items(&items, |id| {
                        library.canonical_target(id)
                    });
                    let total = shown.len();
                    let rows: Vec<RowData> = shown.iter().map(|item| {
                        let stub = library.stub(&item.entry_id);
                        RowData {
                            id: item.entry_id.clone(),
                            title: stub.map_or_else(|| item.title_snapshot.clone(), |s| s.title.clone()),
                            kind: Some(stub.map_or(item.kind, |s| s.kind)),
                            book: stub.and_then(|s| library.source(&s.source)).map(|s| s.title.clone()),
                            in_library: stub.is_some(),
                        }
                    }).collect();
                    let ambiguous = duplicate_titles(rows.iter().map(|r| r.title.as_str()));
                    let visible = move || {
                        let take = if expanded.get() { usize::MAX } else { STARRED_PREVIEW };
                        rows.iter().take(take).enumerate().map(|(index, row)| {
                            let id = row.id.clone();
                            let bookmark_snapshot = Bookmark {
                                entry_id: row.id.clone(),
                                title_snapshot: row.title.clone(),
                                kind: row.kind.unwrap_or(EntryKind::Rule),
                                added_at: js_sys::Date::now(),
                            };
                            let star_name = format!("Star {}", row.title);
                            let library = library.clone();
                            let button = view! {
                                <button class="btn star-btn is-on" type="button" id=star_id(&row.id) aria-label=star_name aria-pressed="true" aria-disabled=move || unstarring.get().then_some("true") on:click=move |_| {
                                    if unstarring.get_untracked() { return; }
                                    unstarring.set(true);
                                    let id = id.clone();
                                    let snapshot = bookmark_snapshot.clone();
                                    let library = library.clone();
                                    spawn_local(async move {
                                        // Every row that resolves to this item goes, so a
                                        // legacy row cannot resurrect after unstar.
                                        let matches = |stored: &EntryId| library.resolves_to(stored, &id);
                                        match store::delete_bookmarks_matching(matches).await {
                                            Ok(_) => {
                                                star_error.set(None);
                                                restored.try_set(None);
                                                last_unstarred.set(Some(snapshot));
                                                let list = store::list_bookmarks().await.map_err(|e| e.to_string());
                                                // The section goes with the last star; keep focus on the page.
                                                let emptied = matches!(&list, Ok(items) if items.is_empty());
                                                bookmarks.set(Some(list));
                                                if emptied && let Some(title) = title_ref.try_get_untracked().flatten() {
                                                    let _ = title.focus();
                                                } else if !emptied {
                                                    // The row is gone; the next star, or the last, takes the focus.
                                                    focus_star_near(index);
                                                }
                                            }
                                            Err(error) => star_error.set(Some(format!("Could not unstar this entry: {error}"))),
                                        }
                                        unstarring.set(false);
                                    });
                                }>
                                    {icons::star()}
                                </button>
                            }.into_any();
                            entry_row(row, ambiguous.contains(&row.title.to_lowercase()), Some(button))
                        }).collect_view()
                    };
                    let more = (total > STARRED_PREVIEW).then(|| view! {
                        <button
                            class="btn btn-quiet home-list-more"
                            type="button"
                            aria-controls="home-bookmarks-list"
                            aria-expanded=move || if expanded.get() { "true" } else { "false" }
                            on:click=move |_| {
                                expanded.update(|open| *open = !*open);
                                route::keep_shown(u32::from(expanded.get_untracked()));
                            }
                        >
                            {move || if expanded.get() { "Show fewer".to_string() } else { format!("See all ({})", crate::fmt::count(total)) }}
                        </button>
                    });
                    view! {
                        <section aria-labelledby="home-bookmarks">
                            <h2 id="home-bookmarks">"Starred"</h2>
                            <ul class="home-list home-bookmarks" id="home-bookmarks-list">{visible}</ul>
                            <p class="sr-only" role="status">{move || if expanded.get() { format!("Showing all {} starred entries", crate::fmt::count(total)) } else { String::new() }}</p>
                            {more}
                        </section>
                    }.into_any()
                }
            }}
            // Undo line for an accidental unstar on Home.
            <p class="undo-line home-undo" role="status" class:has-status=move || last_unstarred.with(Option::is_some)>
                {move || last_unstarred.with(|item| item.as_ref().map(|b| format!("Removed “{}” from Starred.", b.title_snapshot)).unwrap_or_default())}
                <button type="button" class="text-btn" hidden=move || last_unstarred.with(Option::is_none) on:click=move |_| {
                    let Some(removed) = last_unstarred.get_untracked() else { return; };
                    let library = undo_library.clone();
                    // Undo goes away with its own success; the star it put back takes the focus.
                    let ticket = FocusTicket::take();
                    spawn_local(async move {
                        let target = removed.entry_id.clone();
                        let matches = |stored: &EntryId| library.resolves_to(stored, &target);
                        match store::put_bookmark_unless_matching(&removed, matches).await {
                            Ok(_) => {
                                restored.try_set(Some(removed.title_snapshot.clone()));
                                last_unstarred.set(None);
                                star_error.set(None);
                                let list = store::list_bookmarks().await.map_err(|e| e.to_string());
                                bookmarks.set(Some(list));
                                ticket.focus_after_render(vec![
                                    star_id(&removed.entry_id),
                                    "home-title".to_string(),
                                ]);
                            }
                            Err(error) => star_error.set(Some(format!("Could not restore star: {error}"))),
                        }
                    });
                }>"Undo"</button>
            </p>
            <p class="sr-only" role="status">
                {move || restored.get().map(|title| format!("Restored “{title}” to Starred."))}
            </p>
            // Teaches the star until the first one exists.
            <Show when=move || matches!(bookmarks.get(), Some(Ok(ref items)) if items.is_empty())>
                <p class="muted home-hint">"Tap "{icons::star()}<span class="sr-only">"the star"</span>" on an entry to keep it here."</p>
            </Show>
            <Show when=move || !returns || bookmarks.with(Option::is_some)>
                <CategoryDirectory note=true />
            </Show>
        </div>
    }
}

#[cfg(test)]
mod tests {
    use super::duplicate_titles;

    #[test]
    fn equal_titles_are_flagged_regardless_of_case() {
        let found = duplicate_titles(["Dragon, Red", "Fireball", "dragon, red"].into_iter());
        assert_eq!(found.into_iter().collect::<Vec<_>>(), ["dragon, red"]);
        assert!(duplicate_titles(["A", "B"].into_iter()).is_empty());
    }
}
