//! About (#1165): the versions with what they changed, the check for updates, and what this device
//! keeps of the app. Settings leads here with its first row.

use super::{ABOUT, TITLE, act, outside, section, way_back};
use crate::content_cache;
use crate::fmt;
use crate::js::{self, StorageEstimate};
use crate::library::use_library;
use crate::pwa::use_install;
use crate::route::Route;
use crate::single_file::{RELEASES, SINGLE_FILE, WEBSITE};
use crate::updates::use_updates;
use crate::views::fresh::IntoFresh;
use crate::views::release_notes;
use crate::views::tool::{Row, Sheets, derive, fact, focus_id, live, memo, on, rows, words};
use cast_iron_schema::ReleaseNotes;
use leptos::prelude::*;
use leptos::task::spawn_local;

use super::library_check::library_check;
use super::updates::{check_row, waiting_rows};

/// What the request answered. The refusal says what to do next, because the browser gives no reason.
const REFUSED: &str = "Not granted, so the browser may clear your stars and settings if space runs low. On iPhone, add Cast Iron to the Home Screen.";
const PERSISTENT: &str = "storage-persistent";

#[component]
pub fn About() -> impl IntoView {
    let sheets = Sheets::new(TITLE, on(|()| {}));
    let app = section("about-app", "App", app_part());
    let library = section("about-library", "Rules library", library_part());
    let (check, device) = if SINGLE_FILE {
        let newer = vec![
            outside(
                "Look for a newer file",
                "This file never updates.",
                RELEASES.into(),
                None,
            ),
            outside("Install the app that updates", "", WEBSITE.into(), None),
        ];
        let help = vec![diagnostics_row()];
        let device = view! {
            {section("about-newer", "Newer versions", rows(newer))}
            {section("about-help", "Help", rows(help))}
        };
        (().into_any(), device.into_any())
    } else {
        let device = section("about-device", "On this device", rows(device_rows()));
        (
            section("about-updates", "Updates", check_part(sheets)),
            device,
        )
    };
    view! {
        <div class="wide settings-page">
            {way_back(Route::Settings, "Settings")}
            <h1 id=TITLE tabindex="-1">{ABOUT}</h1>
            <div class="settings-columns">
                <div>{check}{app}{library}</div>
                <div>{device}</div>
            </div>
            {sheets.dialog(|| false)}
        </div>
    }
}

fn check_part(sheets: Sheets) -> AnyView {
    let updates = use_updates();
    let auto = derive(move || updates.auto.get() == Some(true));
    let set = on(move |enabled| updates.set_auto(enabled));
    let list = rows(vec![
        check_row(),
        waiting_rows(sheets, true),
        Row::switch("Check for new rules daily", auto, set).view(),
    ]);
    view! {
        {list}
        <p class="error" role="alert" hidden=move || updates.auto_note.get().is_empty()>
            {move || updates.auto_note.get()}
        </p>
    }
    .into_any()
}

/// The version of the app and its notes.
#[derive(Clone, PartialEq)]
struct Shell {
    /// `1.5.0 · 26 Dec 2026`.
    line: String,
    release: Option<String>,
    /// The hash of the build, which Diagnostics shows.
    build: String,
    notes: Vec<ReleaseNotes>,
}

/// The worker and its notes arrive together, so that the rows change once.
#[cfg(not(feature = "single-file"))]
async fn shell() -> Shell {
    let Some(info) = js::shell_info(false).await else {
        return Shell {
            line: "Unknown until you reload".into(),
            release: None,
            build: String::new(),
            notes: Vec::new(),
        };
    };
    Shell {
        line: fmt::app_line(&info),
        notes: content_cache::shell_notes(&info.version).await,
        release: info.release,
        build: info.version,
    }
}

#[cfg(feature = "single-file")]
async fn shell() -> Shell {
    let release = env!("CARGO_PKG_VERSION");
    let notes = content_cache::shell_notes(crate::single_file::APP_NAME).await;
    let own = notes.iter().find(|notes| notes.version == release);
    Shell {
        line: fmt::dated(release, own.and_then(|notes| notes.date.as_deref())),
        release: Some(release.into()),
        build: String::new(),
        notes,
    }
}

/// `Version` with its value. `build` tells two builds of one version apart for the tests.
fn version_row(id: &'static str, line: Signal<String>, build: Signal<String>) -> AnyView {
    view! {
        <div class="tool-row">
            <span class="tool-row-name">"Version"</span>
            <span class="tool-row-value" data-testid=id data-build=move || build.get()>{words(line)}</span>
        </div>
    }
    .into_fresh()
}

fn app_part() -> AnyView {
    let found = RwSignal::new(None::<Shell>);
    spawn_local(async move {
        let _ = found.try_set(Some(shell().await));
    });
    let line = derive(move || {
        found.with(|shell| match shell {
            Some(shell) => shell.line.clone(),
            None => "Checking…".into(),
        })
    });
    let build = derive(move || {
        found.with(|shell| {
            shell
                .as_ref()
                .map(|shell| shell.build.clone())
                .unwrap_or_default()
        })
    });
    let notes = live(move || match found.get() {
        // Holds the space of the row: the answer must not move the page (#666).
        None => release_notes::placeholder(),
        Some(shell) => {
            release_notes::installed(shell.notes, shell.release.as_deref(), "app").into_any()
        }
    });
    rows(vec![version_row("shell-version", line, build), notes])
}

fn library_part() -> AnyView {
    let library = use_library();
    let manifest = library.manifest();
    let (line, build) = (
        fmt::library_line(manifest),
        manifest.content_version.clone(),
    );
    let books = library.sources().len();
    let entries = format!(
        "{} in {}",
        fmt::count(library.active().entry_count),
        fmt::pluralize(books, "book", "books")
    );
    let notes = release_notes::installed(
        manifest.releases.clone(),
        manifest.corpus_tag.as_deref(),
        "library",
    );
    rows(vec![
        version_row(
            "library-version",
            derive(move || line.clone()),
            derive(move || build.clone()),
        ),
        view! {
            <div class="tool-row">
                <span class="tool-row-name">"Entries"</span>
                <span class="tool-row-value" data-testid="library-entries">{entries}</span>
            </div>
        }
        .into_fresh(),
        notes.into_any(),
        library_check(),
    ])
}

fn diagnostics_row() -> AnyView {
    Row::link("Diagnostics", Route::Diagnostics.href()).view()
}

fn device_rows() -> Vec<AnyView> {
    let size = prepared_mb(use_library().manifest().total_bytes);
    let mut rows = vec![
        view! { <div data-testid="app-install">{live(install_row)}</div> }.into_any(),
        outside(
            "Prepared Cast Iron",
            &format!("The whole app in one file, {size} MB"),
            RELEASES.into(),
            None,
        ),
    ];
    rows.extend(storage_rows());
    rows.push(diagnostics_row());
    rows
}

fn install_row() -> AnyView {
    let install = use_install();
    if install.standalone() {
        fact("Installed as an app", "Yes")
    } else if install.offer_in_settings() {
        Row::open(
            "Install as an app",
            on(move |opener| install.request(opener)),
        )
        .view()
    } else {
        // One line, so that a late offer of the browser moves nothing (#666).
        view! {
            <div class="tool-row">
                <span class="tool-row-name">"Install as an app"<small>"The menu of your browser may offer it."</small></span>
            </div>
        }
        .into_fresh()
    }
}

/// The size of the download of Prepared Cast Iron in MB. The library is nearly all of it, so the
/// installed one gives the size: base64 in a zip takes the room of the bytes that it encodes. The
/// app adds about 3 MB.
fn prepared_mb(library_bytes: u64) -> u64 {
    (library_bytes + 3_000_000).div_ceil(1 << 20)
}

fn storage_rows() -> Vec<AnyView> {
    let estimate = RwSignal::new(None::<StorageEstimate>);
    let persisted = RwSignal::new(None::<bool>);
    // The answer to the last request; None until pressed.
    let answer = RwSignal::new(None::<bool>);
    let refresh = move || {
        spawn_local(async move {
            estimate.try_set(Some(js::storage_estimate().await));
            persisted.try_set(Some(js::storage_persisted().await));
        });
    };
    refresh();
    let used = derive(move || match estimate.get() {
        None => "Checking…".to_string(),
        Some(found) => match (found.usage, found.quota) {
            (Some(used), Some(quota)) => fmt::bytes_of(used as u64, quota as u64),
            (Some(used), None) => fmt::bytes(used as u64),
            _ => "Not reported".to_string(),
        },
    });
    let request = on(move |()| {
        spawn_local(async move {
            let granted = js::storage_persist().await;
            answer.try_set(Some(granted));
            refresh();
            if granted {
                persisted.try_set(Some(true));
                // The button goes with the grant; keep focus on the row.
                request_animation_frame(|| {
                    focus_id(PERSISTENT);
                });
            }
        });
    });
    let shown = memo(move || persisted.get());
    let refused = derive(move || match answer.get() {
        Some(false) => REFUSED.to_string(),
        _ => String::new(),
    });
    // One row in each state, of the same height (#666).
    let persistent = live(move || {
        let granted = match shown.get() {
            Some(false) => {
                let none = derive(String::new);
                let idle = derive(|| false);
                return act(
                    PERSISTENT,
                    "Request persistent storage",
                    refused,
                    none,
                    idle,
                    request,
                );
            }
            Some(true) => "Granted",
            None => "Checking…",
        };
        view! {
            <div class="tool-row" id=PERSISTENT tabindex="-1">
                <span class="tool-row-name">"Persistent storage"</span>
                <span class="tool-row-value" data-testid="storage-persisted">{granted}</span>
            </div>
        }
        .into_fresh()
    });
    let status = move || match answer.get() {
        Some(true) => {
            "Granted. The browser will not clear the library, stars and settings on its own."
        }
        Some(false) => REFUSED,
        None => "",
    };
    vec![
        view! {
            <div class="tool-row">
                <span class="tool-row-name">"Storage used"</span>
                <span class="tool-row-value" data-testid="storage-usage">{words(used)}</span>
            </div>
        }
        .into_fresh(),
        view! {
            {persistent}
            <span class="sr-only" role="status" data-testid="storage-request-status">{status}</span>
        }
        .into_any(),
    ]
}
