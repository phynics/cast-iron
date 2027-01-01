//! Home: what the reader was doing, their starred entries, and every category.

use crate::focus_guard::FocusTicket;
use crate::library::{Library, use_library};
use crate::route::{self, Route, RuleListPage};
use crate::single_file::storage_off;
use crate::store::{self, Bookmark, BookmarkKey};
use crate::views::continue_reading::{self, Stop};
use crate::views::discovery_language::label as ui_label;
use crate::views::util::{kind_name, local_resource, set_title};
use crate::views::{
    attack_routine, categories, encounter, fractional_bonuses, icons, recent, spellcasting,
};
use cast_iron_schema::EntryKind;
use leptos::prelude::*;
use leptos::task::spawn_local;
use std::collections::BTreeSet;
use wasm_bindgen::JsCast;

/// Starred names shown before the reader asks for the rest.
const STARRED_PREVIEW: usize = 6;
/// How long the categories wait for what stands above them, so that they do not move. A device that
/// takes longer to answer shows them first.
const SETTLE_MS: u32 = 150;

/// One starred entry.
struct Starred {
    key: BookmarkKey,
    title: String,
    kind: EntryKind,
    /// False when the installed library no longer holds it.
    in_library: bool,
}

/// Moves focus to the star at `index` in the Starred list, or to the last one when the list is
/// shorter now. Runs after two frames, when the list has been drawn again without the removed row.
fn focus_star_near(index: usize, ticket: FocusTicket) {
    use wasm_bindgen::JsCast;
    request_animation_frame(move || {
        request_animation_frame(move || {
            // A fast keyboard user may already have moved to Undo.
            if ticket.verdict() != crate::focus_guard::Verdict::Proceed {
                return;
            }
            let Some(document) = web_sys::window().and_then(|window| window.document()) else {
                return;
            };
            let Ok(stars) = document.query_selector_all(".home-starred .star-btn") else {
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
fn star_id(key: &BookmarkKey) -> String {
    format!("home-star-{}", String::from(key.clone()))
}

/// Lower-cased titles that occur more than once: those rows also name their kind.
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

/// The name of a starred entry, with what tells it apart where the name does not.
fn starred_name(library: &Library, row: &Starred, note: Option<&'static str>) -> AnyView {
    let label = match &row.key.anchor {
        Some(anchor) => {
            super::translated::saved_heading(row.key.id.clone(), anchor.clone(), row.title.clone())
        }
        None => super::translated::saved_name(row.key.id.clone(), row.title.clone()),
    };
    let body = view! {
        <span>{label}</span>
        {note.map(|note| view! { " " <span class="home-count">{note}</span> })}
    };
    if let Some(anchor) = row.key.anchor.clone()
        && let Some(parent) = library.stub(&row.key.id)
    {
        // Only the visible heading stars need a shard. A failed read does not
        // establish that a heading disappeared: let the entry report that error.
        let parent_link = Route::entry(row.key.id.clone()).href();
        let parent_title = parent.title.clone();
        let link = Route::entry_at(row.key.id.clone(), Some(anchor.clone())).href();
        let id = row.key.id.clone();
        let library = library.clone();
        let race_session = use_context::<super::race_cart::Session>();
        let missing = local_resource(async move {
            matches!(
                super::entry::has_heading(&library, &id, &anchor, race_session).await,
                Ok(false)
            )
        });
        view! {
            <a class="home-heading" href=move || if missing.get() == Some(true) { parent_link.clone() } else { link.clone() }>
                {body}
                {move || (missing.get() == Some(true)).then(|| view! {
                    <span class="home-count">{format!("Heading no longer in this library. Open {parent_title}.")}</span>
                })}
            </a>
        }.into_any()
    } else if row.in_library {
        view! { <a href=Route::entry(row.key.id.clone()).href()>{body}</a> }.into_any()
    } else {
        view! { <span class="home-missing">{body}</span> }.into_any()
    }
}

/// One row of Continue: the name, where the reader was in it, and an arrow.
fn line(
    href: String,
    name: impl IntoView,
    value: impl IntoView,
    click: impl Fn(leptos::ev::MouseEvent) + 'static,
) -> AnyView {
    view! {
        <li><a href=href on:click=click>
            <span class="home-line-name">{name}</span>" "
            <span class="home-line-value">{value}</span>
            {icons::chevron_right("home-line-chevron")}
        </a></li>
    }
    .into_any()
}

/// The tools with saved work.
fn tool_lines() -> impl Fn() -> Vec<AnyView> {
    let attack = expect_context::<attack_routine::Session>();
    let casting = expect_context::<spellcasting::Session>();
    let fractional = expect_context::<fractional_bonuses::Session>();
    let encounter = expect_context::<encounter::Session>();
    attack.refresh_on_mount();
    casting.refresh_on_mount();
    fractional.refresh_on_mount();
    encounter.refresh_on_mount();
    move || {
        [
            ("Attack routine", Route::AttackRoutine, attack.main_weapon()),
            (
                "Spellcasting",
                Route::Spellcasting,
                casting.short().unwrap_or_default(),
            ),
            (
                "Fractional bonuses",
                Route::FractionalBonuses,
                fractional.short(),
            ),
            ("Encounter", Route::Encounter, encounter.short()),
        ]
        .into_iter()
        .filter(|(_, _, value)| !value.is_empty())
        .map(|(name, route, value)| {
            line(route.href(), name.to_string(), value, move |event| {
                if route == Route::Spellcasting {
                    spellcasting::handle_table_link(&event, &route);
                }
            })
        })
        .collect()
    }
}

/// Every category with its count, in two columns.
#[component]
fn Categories(hint: Signal<bool>) -> impl IntoView {
    let library = use_library();
    // The counts are totals for the effective rows: a revision replaces its base and a removed
    // or merged feat leaves the kind, so neither inflates the number. The adjustment arrives with
    // the relation graph; the rows render once without it, then settle. Without a third-party book
    // there is nothing to adjust, so the graph waits for the search index.
    if library.has_third_party_on() {
        let library = library.clone();
        let part = route::late_part();
        spawn_local(async move {
            let _ = library.revisions().await;
            drop(part);
        });
    }
    // A memo, because revisions that hide nothing leave the rows as they are.
    let counts = {
        let library = library.clone();
        Memo::new(move |_: Option<&Vec<(EntryKind, usize)>>| library.shown_kind_counts())
    };
    // The lists of rules stand in a file of their own.
    let loaded = {
        let library = library.clone();
        local_resource(async move { library.discovery().rule_lists().await.ok().flatten() })
    };
    let has_spell_lists = library.has_spell_lists();
    let row = |route: Route, name: &'static str, count: Option<usize>| {
        view! {
            <li><a href=route.href()>
                <span>{ui_label(name)}</span>
                {count.map(|count| view! {
                    " " <span class="home-count">{crate::fmt::count(count)}</span>
                })}
            </a></li>
        }
        .into_any()
    };
    let rows = move || {
        let lists = loaded.get().flatten().unwrap_or_default();
        let none = library.discovery().entries().next().is_none();
        // Without a book every category stands there with nothing in it.
        let arranged = counts.with(|counts| match none {
            true => {
                let all: Vec<_> = EntryKind::ALL.into_iter().map(|kind| (kind, 1)).collect();
                categories::arrange(&all)
            }
            false => categories::arrange(counts),
        });
        let kinds = arranged.0.into_iter().chain(arranged.1);
        let mut rows: Vec<AnyView> = kinds
            .map(|(kind, count)| {
                let count = if none { 0 } else { count };
                row(Route::browse_kind(kind), kind.label(), Some(count))
            })
            .collect();
        rows.extend(RuleListPage::ALL.into_iter().filter_map(|list| {
            let count = list.count(&lists);
            (count > 0).then(|| row(Route::rule_list(list), list.title(), Some(count)))
        }));
        if has_spell_lists {
            rows.push(row(Route::Spells, "Spell lists", None));
            rows.push(row(Route::feat_chains(), "Feat chains", None));
        }
        rows
    };
    let books = {
        let library = use_library();
        move || {
            let sources = library.sources();
            let active = sources.iter().filter(|book| library.book_active(&book.id));
            let (active, all) = (active.count(), sources.len());
            format!(
                "{} of {} books",
                crate::fmt::count(active),
                crate::fmt::count(all)
            )
        }
    };
    view! {
        <section class="home-categories" aria-labelledby="by-kind">
            <div class="home-head">
                <h2 id="by-kind">{crate::ui_language::label("Categories", "Kategorien")}</h2>
                <a id="home-books" href=Route::books_manage().href()>{books}<span class="sr-only">" active. Manage books"</span></a>
            </div>
            // Teaches the star until the first one exists.
            <Show when=move || hint.get()>
                <p class="muted home-hint">"Tap "{icons::star()}<span class="sr-only">"the star"</span>" on an entry to keep it here."</p>
            </Show>
            <ul class="home-columns" aria-describedby="home-books">{rows}</ul>
        </section>
    }
}

#[component]
pub fn Home() -> impl IntoView {
    set_title("");
    let library = use_library();
    let bookmarks = RwSignal::new(None::<Result<Vec<Bookmark>, String>>);
    // The parts above the categories come from the device. The categories wait for them, and on Back
    // to an offset, which counts them, as long as they take (#956).
    let returns = route::returns_below_top();
    let slow = RwSignal::new(false);
    spawn_local(async move {
        crate::js::sleep(SETTLE_MS).await;
        slow.try_set(true);
    });
    let tools = tool_lines();
    let recents = crate::app::use_app().recents;
    // The place in a book to continue at, when the history has been read.
    let stop = RwSignal::new(None::<Option<Stop>>);
    {
        let library = library.clone();
        let part = route::late_part();
        crate::reading_place::save();
        spawn_local(async move {
            recent::ready(&library, recents).await;
            stop.try_set(Some(continue_reading::latest(&library).await));
            drop(part);
        });
    }
    {
        let library = library.clone();
        let part = route::late_part();
        spawn_local(async move {
            let result = store::list_bookmarks().await.map_err(|e| e.to_string());
            if let Ok(list) = &result
                && list.iter().any(|b| library.stub(&b.key.id).is_none())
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
                        // The first search waits for these, and the counts below read them.
                        // Neither is worth holding up the start for.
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
    let settled = Memo::new(move |_| {
        (slow.get() && !returns) || (bookmarks.with(Option::is_some) && stop.with(Option::is_some))
    });
    let continue_library = library.clone();
    let continues = move || {
        let stop = stop.get()?;
        let library = &continue_library;
        library.selection_revision().track();
        let mut lines = Vec::new();
        let last = recents.with(|recents| recent::viewed(library, recents).into_iter().next());
        if let Some((id, (title, kind))) = last {
            lines.push(line(
                Route::entry(id.clone()).href(),
                super::translated::saved_name(id, title),
                kind.to_string(),
                |_| {},
            ));
        }
        if let Some(stop) = stop.filter(|stop| library.book_active(&stop.source)) {
            let (route, place) = (stop.route, stop.place);
            lines.push(line(
                route.href(),
                stop.book,
                super::translated::saved_name(stop.entry_id, stop.entry),
                move |_| {
                    route::continue_at(route.clone(), place.clone());
                },
            ));
        }
        lines.extend(tools());
        (!lines.is_empty()).then(|| {
            view! {
                <section class="home-continue" aria-labelledby="home-continue">
                    <div class="home-head"><h2 id="home-continue">"Continue"</h2></div>
                    <ul class="home-lines">{lines}</ul>
                </section>
            }
        })
    };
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
            <h1 id="home-title" class="sr-only" tabindex="-1" node_ref=title_ref>"Home"</h1>
            <Show when=move || use_library().discovery().entries().next().is_none()>
                <p class="home-note">"No books are active. "<a href=Route::books_manage().href()>{ui_label("Manage books")}</a></p>
            </Show>
            <Show when=move || third_party_notice.get()>
                <p class="home-note" role="status">
                    "Third-party books are now off by default. "
                    <a href=Route::books_manage().href()>{ui_label("Manage books")}</a>" "
                    <button
                        class="text-btn"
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
            <div class="home-grid">
            {continues}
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
                    let rows: Vec<Starred> = shown.iter().map(|item| {
                        let stub = library.stub(&item.key.id);
                        Starred {
                            key: item.key.clone(),
                            title: stub.filter(|_| item.key.anchor.is_none()).map_or_else(|| item.title_snapshot.clone(), |s| s.title.clone()),
                            kind: stub.map_or(item.kind, |s| s.kind),
                            in_library: stub.is_some(),
                        }
                    }).collect();
                    let ambiguous = duplicate_titles(rows.iter().map(|r| r.title.as_str()));
                    let visible = move || {
                        let take = if expanded.get() { usize::MAX } else { STARRED_PREVIEW };
                        rows.iter().take(take).enumerate().map(|(index, row)| {
                            let note = match row.in_library {
                                false => Some("Not in this library"),
                                true => ambiguous.contains(&row.title.to_lowercase()).then(|| kind_name(row.kind)),
                            };
                            let name = starred_name(&library, row, note);
                            // The stars come with the whole list.
                            if !expanded.get() {
                                return view! { <li>{name}</li> }.into_any();
                            }
                            let key = row.key.clone();
                            let bookmark_snapshot = Bookmark {
                                key: row.key.clone(),
                                title_snapshot: row.title.clone(),
                                kind: row.kind,
                                added_at: js_sys::Date::now(),
                            };
                            let star_name = format!("Star {}", row.title);
                            let library = library.clone();
                            let button = view! {
                                <button class="btn star-btn is-on" type="button" id=star_id(&row.key) aria-label=star_name aria-pressed="true" aria-disabled=move || unstarring.get().then_some("true") on:click=move |_| {
                                    if unstarring.get_untracked() { return; }
                                    unstarring.set(true);
                                    let ticket = FocusTicket::take();
                                    let key = key.clone();
                                    let snapshot = bookmark_snapshot.clone();
                                    let library = library.clone();
                                    spawn_local(async move {
                                        // Every row that resolves to this item goes, so a
                                        // legacy row cannot resurrect after unstar.
                                        let matches = |stored: &BookmarkKey| library.resolves_bookmark(stored, &key);
                                        match store::delete_bookmarks_matching(matches).await {
                                            Ok(_) => {
                                                star_error.set(None);
                                                restored.try_set(None);
                                                last_unstarred.set(Some(snapshot));
                                                let list = store::list_bookmarks().await.map_err(|e| e.to_string());
                                                // The section goes with the last star; keep focus on the page.
                                                let emptied = matches!(&list, Ok(items) if items.is_empty());
                                                bookmarks.set(Some(list));
                                                if emptied && ticket.verdict() == crate::focus_guard::Verdict::Proceed
                                                    && let Some(title) = title_ref.try_get_untracked().flatten() {
                                                    let _ = title.focus();
                                                } else if !emptied {
                                                    // The row is gone; the next star, or the last, takes the focus.
                                                    focus_star_near(index, ticket);
                                                }
                                            }
                                            Err(error) => star_error.set(Some(format!("Could not unstar this entry: {error}"))),
                                        }
                                        unstarring.set(false);
                                    });
                                }>
                                    {icons::star()}
                                </button>
                            };
                            view! { <li class="home-starred-row">{name}{button}</li> }.into_any()
                        }).collect_view()
                    };
                    view! {
                        <section class="home-starred" class:home-starred-all=move || expanded.get() aria-labelledby="home-bookmarks">
                            <div class="home-head">
                                <h2 id="home-bookmarks">"Starred"</h2>
                                <button type="button" class="text-btn" aria-controls="home-bookmarks-list"
                                    aria-expanded=move || expanded.get().to_string()
                                    on:click=move |_| {
                                        expanded.update(|open| *open = !*open);
                                        route::keep_shown(u32::from(expanded.get_untracked()));
                                    }>
                                    {move || if expanded.get() { "Done".to_string() } else { format!("All {}", crate::fmt::count(total)) }}
                                </button>
                            </div>
                            <ul class="home-columns" id="home-bookmarks-list">{visible}</ul>
                            <p class="sr-only" role="status">{move || if expanded.get() { format!("Showing all {} starred entries", crate::fmt::count(total)) } else { String::new() }}</p>
                        </section>
                    }.into_any()
                }
            }}
            <Show when=move || settled.get()>
                <Categories hint=Signal::derive(move || matches!(bookmarks.get(), Some(Ok(ref items)) if items.is_empty())) />
            </Show>
            </div>
            // Undo line for an accidental unstar.
            <p class="undo-line home-undo" role="status" class:has-status=move || last_unstarred.with(Option::is_some)>
                {move || last_unstarred.with(|item| item.as_ref().map(|b| format!("Removed “{}” from Starred.", b.title_snapshot)).unwrap_or_default())}
                <button type="button" class="text-btn" hidden=move || last_unstarred.with(Option::is_none) on:click=move |_| {
                    let Some(removed) = last_unstarred.get_untracked() else { return; };
                    let library = undo_library.clone();
                    // Undo goes away with its own success; the star it put back takes the focus.
                    let ticket = FocusTicket::take();
                    spawn_local(async move {
                        let matches = |stored: &BookmarkKey| library.resolves_bookmark(stored, &removed.key);
                        match store::put_bookmark_unless_matching(&removed, matches).await {
                            Ok(_) => {
                                restored.try_set(Some(removed.title_snapshot.clone()));
                                last_unstarred.set(None);
                                star_error.set(None);
                                let list = store::list_bookmarks().await.map_err(|e| e.to_string());
                                bookmarks.set(Some(list));
                                ticket.focus_after_render(vec![
                                    star_id(&removed.key),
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
