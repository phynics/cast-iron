//! About, Diagnostics (#423): the timings, storage and memory that this device recorded, as
//! plain text. The text on screen is the text that Copy puts on the clipboard. Nothing is sent
//! anywhere (rule 1).

use crate::diagnostics::{self, Cleared, LibraryFacts, Report, Snapshot, StorageFacts};
use crate::fmt;
use crate::js;
use crate::library::{Library, use_library};
use crate::route::Route;
use crate::ui_language::label;
use crate::views::settings::{ABOUT, iso_date, way_back};
use crate::views::tool::focus_id;
use leptos::prelude::*;
use leptos::task::spawn_local;

/// Reads everything the text needs. With `store`, it also stores this launch first, so the launch
/// has its number.
async fn collect(library: &Library, store: bool) -> Report {
    if store {
        diagnostics::persist().await;
    }
    let stored = diagnostics::load().await;
    let launch = diagnostics::current();
    let estimate = js::storage_estimate().await;
    let persisted = js::storage_persisted().await;
    let shell = js::shell_info(false).await;
    let window = web_sys::window();
    let manifest = library.manifest();
    let active = library.active();
    let snapshot = Snapshot {
        made_at: js_sys::Date::new_0().to_iso_string().into(),
        app: shell.map_or_else(
            || "not available until the app has been reloaded once".to_string(),
            |info| fmt::app_build(&info),
        ),
        library: LibraryFacts {
            label: fmt::corpus_label(manifest.corpus_tag.as_deref(), &active.content_version),
            content_version: active.content_version.clone(),
            installed: iso_date(active.activated_at),
            schema_version: active.schema_version,
            entries: u64::from(manifest.entry_count),
            files: manifest.files.len(),
            bytes: manifest.total_bytes,
        },
        device: window
            .as_ref()
            .and_then(|w| w.navigator().user_agent().ok())
            .unwrap_or_default(),
        online_now: window.as_ref().is_none_or(|w| w.navigator().on_line()),
        storage: StorageFacts {
            usage: estimate.usage.map(|v| v as u64),
            quota: estimate.quota.map(|v| v as u64),
            persisted: Some(persisted),
        },
        memory: diagnostics::js_heap(),
        install: stored.install.clone(),
        earlier: diagnostics::earlier_launches(&stored, &launch),
        launch,
        typing_pause_ms: crate::views::search::ONE_LETTER_MS,
    };
    diagnostics::report(&snapshot)
}

const STATUS: &str = "diagnostics-status";

/// `Install (the last one on this device)`: the title, and what stands small beside it.
fn heading(title: &'static str) -> AnyView {
    match title.split_once(" (") {
        Some((title, aside)) => {
            let aside = aside.trim_end_matches(')');
            view! { {title}" "<small>{aside}</small> }.into_any()
        }
        None => title.into_any(),
    }
}

#[component]
pub fn Diagnostics() -> impl IntoView {
    let library = use_library();
    let report = RwSignal::new(None::<Report>);
    let status = RwSignal::new(String::new());
    // What the last `Clear` removed, until this launch is stored again.
    let cleared = RwSignal::new(None::<Cleared>);
    // From here on, the pages that are opened are measured. Nothing measures them before.
    diagnostics::start_page_probe();

    let read = {
        let library = library.clone();
        move |store: bool| {
            let library = library.clone();
            async move {
                report.try_set(Some(collect(&library, store).await));
            }
        }
    };
    let refresh = {
        let read = read.clone();
        move || {
            status.set(String::new());
            cleared.set(None);
            spawn_local(read(true));
        }
    };
    refresh();

    let clear = {
        let read = read.clone();
        move |_| {
            let read = read(false);
            status.set(String::new());
            spawn_local(async move {
                let removed = diagnostics::clear().await;
                read.await;
                // A second press removes nothing, and Undo keeps the first record.
                cleared.try_update(|kept| {
                    kept.get_or_insert(removed);
                });
                status.try_set("Cleared.".to_string());
            });
        }
    };
    let undo = move |_| {
        let Some(removed) = cleared.try_update(Option::take).flatten() else {
            return;
        };
        let read = read(false);
        spawn_local(async move {
            diagnostics::undo_clear(removed).await;
            read.await;
            status.try_set("The results are back.".to_string());
            // Undo has gone with its press.
            focus_id(STATUS);
        });
    };

    let copy = move |_| {
        let Some(text) = report.get_untracked().map(|r| r.text()) else {
            return;
        };
        status.set(String::new());
        spawn_local(async move {
            let line = match js::copy_text(&text).await {
                Ok(()) => "Copied the results.".to_string(),
                Err(error) => format!(
                    "Could not copy: {error} Press and hold the text below to select it, then copy it."
                ),
            };
            status.try_set(line);
        });
    };

    view! {
        <div class="wide settings-page diagnostics-page">
            {way_back(Route::About, crate::ui_language::words(ABOUT, crate::views::settings::ABOUT_DE))}
            <h1>{label("Diagnostics", "Diagnose")}</h1>
            <p class="diagnostics-actions">
                <button class="btn btn-primary" type="button" on:click=copy
                    prop:disabled=move || report.get().is_none()>
                    {label("Copy results", "Ergebnisse kopieren")}
                </button>
                <button class="btn" type="button" on:click=move |_| refresh()>{label("Refresh", "Aktualisieren")}</button>
                <button class="btn" type="button" on:click=clear>{label("Clear", "Löschen")}</button>
            </p>
            <p class="muted">{label("Nothing here is sent anywhere.", "Diese Daten werden nicht übertragen.")}</p>
            <p class="undo-line diagnostics-status" class:has-status=move || !status.get().is_empty()>
                <span id=STATUS tabindex="-1" role="status" data-testid=STATUS>{move || status.get()}</span>
                {move || cleared.with(Option::is_some).then(|| view! {
                    <button type="button" class="text-btn" on:click=undo.clone()>{label("Undo", "Rückgängig")}</button>
                })}
            </p>
            {move || match report.get() {
                None => view! { <p class="muted" role="status">{label("Collecting…", "Daten werden erfasst…")}</p> }.into_any(),
                Some(report) => report
                    .sections
                    .into_iter()
                    .map(|section| view! {
                        <section class="settings-section diagnostics-section" aria-label=section.title>
                            <h2>{heading(section.title)}</h2>
                            <pre data-testid="diagnostics-text" tabindex="0">{section.lines.join("\n")}</pre>
                        </section>
                    })
                    .collect_view()
                    .into_any(),
            }}
        </div>
    }
}
