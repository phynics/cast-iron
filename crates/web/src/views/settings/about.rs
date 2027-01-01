//! About (#1165): the versions with what they changed, the check for updates, and what this device
//! keeps of the app. Settings leads here with its first row.

use super::{ABOUT, ABOUT_DE, TITLE, act, outside, section, way_back};
use crate::content_cache;
use crate::fmt;
use crate::js::{self, StorageEstimate};
use crate::library::use_library;
use crate::pwa::use_install;
use crate::route::Route;
use crate::single_file::{RELEASES, SINGLE_FILE, WEBSITE};
use crate::ui_language::{UiLanguage, label, use_ui_language, words as ui_words};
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
const REFUSED_DE: &str = "Nicht gewährt. Bei knappem Speicher kann der Browser deine Favoriten und Einstellungen löschen. Füge Cast Iron auf dem iPhone zum Home-Bildschirm hinzu.";
const PERSISTENT: &str = "storage-persistent";

#[component]
pub fn About() -> impl IntoView {
    let sheets = Sheets::new(TITLE, on(|()| {}));
    let app = section("about-app", ui_words("App", "App"), app_part());
    let library = section(
        "about-library",
        ui_words("Rules library", "Regelbibliothek"),
        library_part(),
    );
    let (check, device) = if SINGLE_FILE {
        let newer = vec![
            outside(
                ui_words("Look for a newer file", "Nach einer neueren Datei suchen"),
                ui_words(
                    "This file never updates.",
                    "Diese Datei wird nicht automatisch aktualisiert.",
                ),
                RELEASES.into(),
                None,
            ),
            outside(
                ui_words(
                    "Install the app that updates",
                    "App mit Updates installieren",
                ),
                "",
                WEBSITE.into(),
                None,
            ),
        ];
        let help = vec![diagnostics_row()];
        let device = view! {
            {section("about-newer", ui_words("Newer versions", "Neuere Versionen"), rows(newer))}
            {section("about-help", ui_words("Help", "Hilfe"), rows(help))}
        };
        (().into_any(), device.into_any())
    } else {
        let device = section(
            "about-device",
            ui_words("On this device", "Auf diesem Gerät"),
            rows(device_rows()),
        );
        (
            section(
                "about-updates",
                ui_words("Updates", "Updates"),
                check_part(sheets),
            ),
            device,
        )
    };
    view! {
        <div class="wide settings-page">
            {way_back(Route::Settings, ui_words("Settings", "Einstellungen"))}
            <h1 id=TITLE tabindex="-1">{label(ABOUT, ABOUT_DE)}</h1>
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
    let language = use_ui_language();
    let auto = derive(move || updates.auto.get() == Some(true));
    let set = on(move |enabled| updates.set_auto(enabled));
    let list = rows(vec![
        check_row(),
        waiting_rows(sheets, true),
        Row::switch(
            ui_words(
                "Check for new rules daily",
                "Täglich nach neuen Regeln suchen",
            ),
            auto,
            set,
        )
        .view(),
    ]);
    view! {
        {list}
        <p class="error" role="alert" hidden=move || updates.auto_note.get().0.is_empty()>
            {move || { let (en, de) = updates.auto_note.get(); language.get().text(en, de) }}
        </p>
    }
    .into_any()
}

/// The version of the app and its notes.
#[derive(Clone, PartialEq)]
struct Shell {
    /// `1.5.0 · 26 Dec 2026`.
    line: Option<String>,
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
            line: None,
            release: None,
            build: String::new(),
            notes: Vec::new(),
        };
    };
    Shell {
        line: Some(fmt::app_line(&info)),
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
        line: Some(fmt::dated(
            release,
            own.and_then(|notes| notes.date.as_deref()),
        )),
        release: Some(release.into()),
        build: String::new(),
        notes,
    }
}

/// `Version` with its value. `build` tells two builds of one version apart for the tests.
fn version_row(id: &'static str, line: Signal<String>, build: Signal<String>) -> AnyView {
    view! {
        <div class="tool-row">
            <span class="tool-row-name">{label("Version", "Version")}</span>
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
    let language = use_ui_language();
    let line = derive(move || {
        found.with(|shell| match shell {
            Some(shell) => shell.line.clone().unwrap_or_else(|| {
                language
                    .get()
                    .text("Unknown until you reload", "Bis zum Neuladen unbekannt")
                    .into()
            }),
            None => language.get().text("Checking…", "Wird geprüft…").into(),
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
    let language = use_ui_language();
    let entry_count = library.active().entry_count;
    let entries = move || {
        let book = language.get().text("book", "Buch");
        let books_label = language.get().text("books", "Büchern");
        let books = fmt::pluralize(books, book, books_label);
        format!("{} in {books}", fmt::count(entry_count))
    };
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
                <span class="tool-row-name">{label("Entries", "Einträge")}</span>
                <span class="tool-row-value" data-testid="library-entries">{entries}</span>
            </div>
        }
        .into_fresh(),
        notes.into_any(),
        library_check(),
    ])
}

fn diagnostics_row() -> AnyView {
    Row::link(
        ui_words("Diagnostics", "Diagnose"),
        Route::Diagnostics.href(),
    )
    .view()
}

fn device_rows() -> Vec<AnyView> {
    let language = use_ui_language();
    let size = prepared_mb(use_library().manifest().total_bytes);
    let mut rows = vec![
        view! { <div data-testid="app-install">{live(install_row)}</div> }.into_any(),
        outside(
            "Prepared Cast Iron",
            derive(move || match language.get() {
                UiLanguage::English => format!("The whole app in one file, {size} MB"),
                UiLanguage::German => format!("Die ganze App in einer Datei, {size} MB"),
            }),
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
        fact(
            ui_words("Installed as an app", "Als App installiert"),
            ui_words("Yes", "Ja"),
        )
    } else if install.offer_in_settings() {
        Row::open(
            ui_words("Install as an app", "Als App installieren"),
            on(move |opener| install.request(opener)),
        )
        .view()
    } else {
        // One line, so that a late offer of the browser moves nothing (#666).
        view! {
            <div class="tool-row">
                <span class="tool-row-name">ui_words("Install as an app", "Als App installieren")<small>{label("The menu of your browser may offer it.", "Möglicherweise findest du diese Option im Browsermenü.")}</small></span>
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
    let language = use_ui_language();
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
        None => language
            .get()
            .text("Checking…", "Wird geprüft…")
            .to_string(),
        Some(found) => match (found.usage, found.quota) {
            (Some(used), Some(quota)) => fmt::bytes_of(used as u64, quota as u64),
            (Some(used), None) => fmt::bytes(used as u64),
            _ => language
                .get()
                .text("Not reported", "Nicht gemeldet")
                .to_string(),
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
        Some(false) => language.get().text(REFUSED, REFUSED_DE).to_string(),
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
                    ui_words(
                        "Request persistent storage",
                        "Dauerhaften Speicher anfragen",
                    ),
                    refused,
                    none,
                    idle,
                    request,
                );
            }
            Some(true) => language.get().text("Granted", "Gewährt"),
            None => language.get().text("Checking…", "Wird geprüft…"),
        };
        view! {
            <div class="tool-row" id=PERSISTENT tabindex="-1">
                <span class="tool-row-name">{label("Persistent storage", "Dauerhafter Speicher")}</span>
                <span class="tool-row-value" data-testid="storage-persisted">{granted}</span>
            </div>
        }
        .into_fresh()
    });
    let status = move || {
        match answer.get() {
        Some(true) => {
            language.get().text("Granted. The browser will not clear the library, stars and settings on its own.", "Gewährt. Der Browser löscht die Bibliothek, Favoriten und Einstellungen nicht selbstständig.")
        }
        Some(false) => language.get().text(REFUSED, REFUSED_DE),
        None => "",
    }
    };
    vec![
        view! {
            <div class="tool-row">
                <span class="tool-row-name">{label("Storage used", "Belegter Speicher")}</span>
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
