//! The Search page before the reader types: the recent searches, and the entries viewed last.

use crate::library::use_library;
use crate::route::{self, Route};
use crate::store;
use crate::views::continue_reading::{self, Stop};
use crate::views::discovery_language::label as ui_label;
use crate::views::recent;
use crate::views::recent_searches::{self, RecentSearch};
use crate::views::search_field::use_search_field;
use leptos::prelude::*;
use leptos::task::spawn_local;

fn row(href: String, name: impl IntoView, value: impl IntoView, stop: Option<Stop>) -> AnyView {
    view! {
        <li class="hit">
            <a class="hit-link" href=href on:click=move |_| {
                if let Some(stop) = &stop {
                    route::continue_at(stop.route.clone(), stop.place.clone());
                }
            }>
                <span class="hit-title">{name}</span>
                <span class="hit-meta">{value}</span>
            </a>
        </li>
    }
    .into_any()
}

fn head(id: &'static str, title: &'static str, clear: Callback<()>) -> AnyView {
    view! {
        <div class="search-start-head">
            <h2 id=id>{ui_label(title)}</h2>
            <button type="button" class="text-btn" aria-label=format!("Clear {}", title.to_lowercase())
                on:click=move |_| clear.run(())>{ui_label("Clear")}</button>
        </div>
    }
    .into_any()
}

#[component]
pub fn SearchStart() -> impl IntoView {
    let library = use_library();
    let recents = crate::app::use_app().recents;
    let field = use_search_field();
    // `None` until the device has answered, so a line for a new reader does not flash.
    let language = crate::ui_language::use_ui_language();
    let searches = RwSignal::new(None::<Vec<RecentSearch>>);
    let stop = RwSignal::new(None::<Stop>);
    let revision = library.selection_revision();
    {
        let library = library.clone();
        let part = route::late_part();
        crate::reading_place::save();
        spawn_local(async move {
            recent::ready(&library, recents).await;
            stop.try_set(continue_reading::latest(&library).await);
            searches.try_set(Some(recent_searches::load().await));
            drop(part);
        });
    }
    let clear_searches = Callback::new(move |()| {
        searches.set(Some(Vec::new()));
        field.focus();
        spawn_local(recent_searches::clear());
    });
    let clear_viewed = Callback::new(move |()| {
        stop.set(None);
        field.focus();
        spawn_local(async move {
            recent::clear(recents).await;
            let _ = store::clear_continue_points().await;
        });
    });
    let history = move || {
        let searches = searches.get()?;
        revision.track();
        let viewed = recents.with(|recents| recent::viewed(&library, recents));
        let stop = stop.get().filter(|stop| library.book_active(&stop.source));
        if searches.is_empty() && viewed.is_empty() && stop.is_none() {
            return Some(
                view! {
                    <p class="muted search-first">
                        {crate::ui_language::label("Choose a kind, or type a name or words from the text.", "Wähle eine Kategorie oder gib einen Namen oder Wörter aus dem Regeltext ein.")}
                    </p>
                }
                .into_any(),
            );
        }
        let words = (!searches.is_empty()).then(|| {
            let links = searches.iter().map(|search| {
                let language = language.get();
                let scope = search
                    .scope
                    .as_ref()
                    .map(|scope| scope.localized_label(language));
                let name = match language {
                    crate::ui_language::UiLanguage::English => search.name(),
                    crate::ui_language::UiLanguage::German => scope.as_ref().map_or_else(
                        || search.text.clone(),
                        |scope| format!("{} · {scope}", search.text),
                    ),
                };
                view! {
                    <li><a class="jump" href=search.route().href() aria-label=name>
                        {search.text.clone()}
                        {scope.map(|scope| view! { <span class="jump-count">{scope}</span> })}
                    </a></li>
                }
            });
            let links = links.collect_view();
            view! {
                <section aria-labelledby="recent-searches">
                    {head("recent-searches", "Recent searches", clear_searches)}
                    <ul class="jump-list recent-searches">{links}</ul>
                </section>
            }
        });
        let rows = (!viewed.is_empty() || stop.is_some()).then(|| {
            let first = stop.map(|stop| {
                let name = format!("Continue {}", stop.book);
                row(
                    stop.route.href(),
                    name,
                    super::translated::saved_name(stop.entry_id.clone(), stop.entry.clone()),
                    Some(stop),
                )
            });
            let rest = viewed.into_iter().map(|(id, (title, kind))| {
                row(
                    Route::entry(id.clone()).href(),
                    super::translated::saved_name(id, title),
                    kind.to_string(),
                    None,
                )
            });
            let rest = rest.collect_view();
            view! {
                <section aria-labelledby="recently-viewed">
                    {head("recently-viewed", "Recently viewed", clear_viewed)}
                    <ol class="results">{first}{rest}</ol>
                </section>
            }
        });
        Some(view! { {words}{rows} }.into_any())
    };
    view! { {super::saved_searches::saved()}{history} }
}
