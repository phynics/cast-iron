//! Settings (#584, #747): eight sections in a fixed order. "Version & updates" comes first and
//! never moves.

#[cfg(not(feature = "single-file"))]
use self::{InstallSection as Install, StorageSection as Storage, VersionSection as Version};
use crate::app::{AppCheck, use_app};
use crate::book_presets;
use crate::content_cache;
use crate::density::{self, Density};
use crate::fmt;
use crate::install::{
    self, UpdateCheck,
    plan::{DamagedFile, Phase, Progress, damage_detail, update_check_message},
};
use crate::js::{self, StorageEstimate};
use crate::library::use_library;
use crate::pwa::use_install;
use crate::report;
use crate::route::{self, Route};
#[cfg(feature = "single-file")]
use crate::single_file::{
    InstallSection as Install, StorageSection as Storage, VersionSection as Version,
};
use crate::single_file::{RELEASES, SINGLE_FILE, storage_off};
use crate::theme::{self, Theme};
use crate::updates::use_updates;
use crate::views::backup::Backup;
use crate::views::icons;
use crate::views::installer::{InstallMode, InstallPanel};
use crate::views::release_notes;
use cast_iron_schema::{ReleaseNotes, notes_since};
use leptos::prelude::*;
use leptos::task::spawn_local;
use wasm_bindgen::{JsCast, JsValue};

/// Opens Settings on its Updates section, without reloading the app. A header action must not
/// apply an update by surprise; it brings the reader to the controls that do.
pub fn open_updates() {
    // On Settings already, the route does not change, so the screen is not rebuilt and nothing
    // would move. Scroll and focus here instead.
    if Route::parse(&route::current_hash()) == Route::Settings {
        focus_updates();
        return;
    }
    route::navigate_hash(route::settings_updates_href());
}

/// Brings the Updates section into view and moves focus to it.
fn focus_updates() {
    let Some(section) = web_sys::window()
        .and_then(|window| window.document())
        .and_then(|document| document.get_element_by_id(route::UPDATES_SECTION_ID))
    else {
        return;
    };
    section.scroll_into_view();
    if let Ok(section) = section.dyn_into::<web_sys::HtmlElement>() {
        let _ = section.focus();
    }
}

/// The day of a time, as the clock of this device has it: `2026-12-25`.
pub(super) fn iso_date(ms: f64) -> String {
    let date = js_sys::Date::new(&JsValue::from_f64(ms));
    format!(
        "{:04}-{:02}-{:02}",
        date.get_full_year(),
        date.get_month() + 1,
        date.get_date()
    )
}

fn format_date(ms: f64) -> String {
    let iso = iso_date(ms);
    fmt::day_month_year(&iso).unwrap_or(iso)
}

const PERSISTED_GRANTED: &str =
    "Granted. The browser will not clear the library, stars and settings on its own.";
/// The longest of the row's texts. The row reserves its height, so the answer cannot move the page.
const PERSISTED_DENIED: &str = "Not granted. The browser may clear the library, stars and settings if the device runs low on space.";

/// What the request answered. The refusal says what to do next, because the browser gives no reason.
const PERSIST_REQUEST_REFUSED: &str =
    "Not granted. On iPhone, add Cast Iron to the Home Screen; other browsers decide on their own.";
const STORAGE_STATUS_ID: &str = "storage-request-status";

/// Moves focus to the storage status line, for when the request button has just gone away.
fn focus_storage_status() {
    let Some(line) = web_sys::window()
        .and_then(|window| window.document())
        .and_then(|document| document.get_element_by_id(STORAGE_STATUS_ID))
    else {
        return;
    };
    if let Ok(line) = line.dyn_into::<web_sys::HtmlElement>() {
        let _ = line.focus();
    }
}

#[component]
pub fn Settings() -> impl IntoView {
    let app = use_app();
    let library = use_library();
    let active = library.active().clone();

    // The header's update action asks for the Updates section. The Reader's route effect scrolls
    // to the top and focuses <main> one animation frame later, so wait two frames to land on the
    // section instead.
    crate::views::util::effect(move || {
        if route::wants_updates_section(&route::current_hash()) {
            request_animation_frame(|| request_animation_frame(focus_updates));
        }
    });

    // The conversion is retried on the next load, so this is a notice, not an error.
    let conversion_pending = library.migration_refused();

    // The same link as the footer's, for this page.
    let report_link = {
        let library = library.clone();
        Memo::new(move |_| {
            let active = library.active();
            report::for_route(
                &Route::Settings,
                None,
                app.app_version.get().as_deref().unwrap_or_default(),
                &active.content_version,
                active.schema_version,
            )
        })
    };

    // The Books row repeats the count line of the Books page.
    let books_revision = library.selection_revision();
    let books_library = library.clone();
    let books_line = move || {
        books_revision.get();
        let sources = books_library.sources();
        let active = sources
            .iter()
            .filter(|source| books_library.book_active(&source.id))
            .count();
        let books = book_presets::books_of(sources);
        let preset = book_presets::matching(&books, |id| books_library.book_active(id));
        book_presets::count_line(
            active,
            sources.len(),
            Some(book_presets::name_or_custom(preset)),
        )
    };

    view! {
        <h1>"Settings"</h1>

        <Version />

        <section class="settings-section" aria-labelledby="set-appearance">
            <h2 id="set-appearance">"Appearance"</h2>
            <fieldset class="choice">
                <legend>"Theme"</legend>
                {Theme::ALL.into_iter().map(|choice| view! {
                    <label class="choice-item">
                        <input
                            type="radio"
                            name="theme"
                            value=choice.slug()
                            prop:checked=move || app.theme.get() == choice
                            on:change=move |_| {
                                app.theme.set(choice);
                                spawn_local(theme::set(choice));
                            }
                        />
                        <span>{choice.label()}</span>
                    </label>
                }).collect_view()}
            </fieldset>
            <fieldset class="choice">
                <legend>"Spell row density"</legend>
                {Density::ALL.into_iter().map(|choice| view! {
                    <label class="choice-item">
                        <input
                            type="radio"
                            name=density::SETTINGS_RADIO_GROUP
                            value=choice.slug()
                            prop:checked=move || app.density.get() == choice
                            on:change=move |_| {
                                app.density.set(choice);
                                spawn_local(density::set(choice));
                            }
                        />
                        <span>{choice.label()}</span>
                    </label>
                }).collect_view()}
            </fieldset>
        </section>

        <section class="settings-section" aria-labelledby="set-books">
            <h2 id="set-books">"Books"</h2>
            <dl class="facts">
                <div><dt>"Active"</dt><dd data-testid="books-active">{books_line}</dd></div>
            </dl>
            <p>
                <a class="page-link" href=Route::books_manage().href()>
                    <span>"Manage books"</span>
                    {icons::chevron_right_large()}
                </a>
            </p>
        </section>

        <section class="settings-section" aria-labelledby="set-library">
            <h2 id="set-library">"Library"</h2>
            <dl class="facts">
                <div><dt>"Entries"</dt><dd data-testid="library-entries">{fmt::count(active.entry_count)}</dd></div>
                {(!SINGLE_FILE).then(|| view! {
                    <div><dt>"Installed"</dt><dd>{format_date(active.activated_at)}</dd></div>
                })}
            </dl>
            <LibraryCheck />
            {conversion_pending.then(|| view! {
                <p class="notice" role="status" data-testid="migration-notice">
                    "Saved items will be converted when storage is available."
                </p>
            })}
        </section>

        <Install />

        {(!storage_off()).then(|| view! { <Backup /><Storage /> })}

        <section class="settings-section" aria-labelledby="set-help">
            <h2 id="set-help">"Help"</h2>
            <p>
                <a class="page-link" href=Route::Diagnostics.href()>
                    <span>"Diagnostics"</span>
                    {icons::chevron_right_large()}
                </a>
            </p>
            <p>
                <a
                    class="page-link"
                    href=move || report_link.get().url
                    target="_blank"
                    rel="noopener noreferrer"
                    aria-label=move || report_link.get().label
                >
                    <span>"Report a problem"</span>
                    {icons::chevron_right_large()}
                </a>
            </p>
            <p>
                <a class="page-link" href=Route::Legal.href()>
                    <span>"Legal and attribution"</span>
                    {icons::chevron_right_large()}
                </a>
            </p>
        </section>
    }
}

/// The website's Install section, with the way to the same app as one file.
#[component]
#[cfg_attr(feature = "single-file", allow(dead_code))]
fn InstallSection() -> impl IntoView {
    let install_ctx = use_install();
    let prepared_mb = prepared_mb(use_library().manifest().total_bytes);
    view! {
        <section class="settings-section" aria-labelledby="set-install">
            <h2 id="set-install">"Install"</h2>
            {move || if install_ctx.standalone() {
                view! {
                    <dl class="facts" data-testid="app-install">
                        <div><dt>"Installed as an app"</dt><dd>"Yes"</dd></div>
                    </dl>
                }.into_any()
            } else if install_ctx.offer_in_settings() {
                view! {
                    <div class="settings-install" data-testid="app-install">
                        <p>"Install Cast Iron as an app for full-screen reading and an icon on your device."</p>
                        <p>
                            <button class="btn" type="button" on:click=move |event| {
                                let opener = event
                                    .current_target()
                                    .and_then(|target| target.dyn_into::<web_sys::HtmlElement>().ok());
                                install_ctx.request(opener);
                            }>"Install app"</button>
                        </p>
                    </div>
                }.into_any()
            } else {
                view! {
                    <p class="muted" data-testid="app-install">
                        "Your browser's menu may offer Install or Add to Home Screen."
                    </p>
                }.into_any()
            }}
            <p>
                <a class="page-link" href=RELEASES target="_blank" rel="noopener noreferrer" data-testid="prepared-link">
                    <span>"Get Prepared Cast Iron"</span>
                    {icons::external_link()}
                    <span class="sr-only">" (opens in a new tab)"</span>
                </a>
            </p>
            <p class="muted" data-testid="prepared-size">{format!(
                "The whole app in one file, about {prepared_mb} MB. It works offline and never updates."
            )}</p>
        </section>
    }
}

/// The size of the download of Prepared Cast Iron in MB. The library is nearly all of it, so the
/// installed one gives the size: base64 in a zip takes the room of the bytes that it encodes. The
/// app adds about 3 MB.
#[cfg_attr(feature = "single-file", allow(dead_code))]
fn prepared_mb(library_bytes: u64) -> u64 {
    (library_bytes + 3_000_000).div_ceil(1 << 20)
}

#[component]
#[cfg_attr(feature = "single-file", allow(dead_code))]
fn StorageSection() -> impl IntoView {
    let estimate = RwSignal::new(None::<StorageEstimate>);
    let persisted = RwSignal::new(None::<bool>);
    // The answer to the last "Request persistent storage" press; None until pressed.
    let persist_answer = RwSignal::new(None::<bool>);
    let refresh_storage = move || {
        spawn_local(async move {
            estimate.set(Some(js::storage_estimate().await));
            persisted.set(Some(js::storage_persisted().await));
        });
    };
    refresh_storage();

    view! {
        <section class="settings-section" aria-labelledby="set-storage">
            <h2 id="set-storage">"Storage"</h2>
            <p class="muted">"Your stars, book choices and worksheets are kept only in this browser on this device."</p>
            <dl class="facts">
                <div><dt>"Used"</dt><dd data-testid="storage-usage">{move || match estimate.get() {
                    None => "Checking…".to_string(),
                    Some(e) => e.usage.map_or("Not reported".to_string(), |u| fmt::bytes(u as u64)),
                }}</dd></div>
                <div><dt>"Available to this app"</dt><dd data-testid="storage-quota">{move || match estimate.get() {
                    None => "Checking…".to_string(),
                    Some(e) => e.quota.map_or("Not reported".to_string(), |q| fmt::bytes(q as u64)),
                }}</dd></div>
                <div><dt>"Persistent storage"</dt><dd class="reserve-text" data-testid="storage-persisted" data-reserve=PERSISTED_DENIED><span>{move || match persisted.get() {
                    None => "Checking…".to_string(),
                    Some(true) => PERSISTED_GRANTED.to_string(),
                    Some(false) => PERSISTED_DENIED.to_string(),
                }}</span></dd></div>
            </dl>
            <Show when=move || persisted.get() == Some(false)>
                <p>
                    <button class="btn" type="button" on:click=move |_| {
                        spawn_local(async move {
                            let granted = js::storage_persist().await;
                            persist_answer.set(Some(granted));
                            refresh_storage();
                            if granted {
                                // The button goes with the grant; keep focus on the page.
                                request_animation_frame(focus_storage_status);
                            }
                        });
                    }>"Request persistent storage"</button>
                </p>
            </Show>
            <div role="status" id=STORAGE_STATUS_ID tabindex="-1" data-testid="storage-request-status">
                {move || persist_answer.get().map(|granted| view! {
                    <p class="muted">{if granted { PERSISTED_GRANTED } else { PERSIST_REQUEST_REFUSED }}</p>
                })}
            </div>
        </section>
    }
}

/// What "Verify library" and "Repair library" are doing.
#[derive(Clone)]
enum CheckState {
    Idle,
    Verifying(Progress),
    /// Asking the server whether it still offers the installed library.
    Asking,
    Repairing(Progress),
    Done(String),
}

const NOT_REPAIRED: &str = "The library was not repaired.";
const REPAIR_NEEDS_UPDATE: &str = "The server has a newer library now, so these files can’t be downloaded on their own. Update the library to replace them.";

/// The library check and, when files are damaged, their repair. A repair downloads only those
/// files, and only after the reader asks for it. Until then the library stays in use, and the line
/// says that some pages may not open.
#[component]
fn LibraryCheck() -> impl IntoView {
    let app = use_app();
    let updates = use_updates();
    let library = use_library();
    let state = RwSignal::new(CheckState::Idle);
    let damaged = RwSignal::new(Vec::<DamagedFile>::new());
    // The server offers another version: the repair is an update.
    let replaced = RwSignal::new(false);
    let detail = RwSignal::new(String::new());
    let status = NodeRef::<leptos::html::P>::new();
    let busy = move || !state.with(|state| matches!(state, CheckState::Idle | CheckState::Done(_)));

    let verify = {
        let library = library.clone();
        move |_: leptos::ev::MouseEvent| {
            if untrack(busy) {
                return;
            }
            let manifest = library.manifest().clone();
            damaged.set(Vec::new());
            replaced.set(false);
            detail.set(String::new());
            state.set(CheckState::Verifying(Progress::default()));
            spawn_local(async move {
                let report = move |_: Phase, progress: Progress| {
                    let _ = state.try_set(CheckState::Verifying(progress));
                };
                let text = match install::damaged_files(&manifest, &report).await {
                    Ok(files) if files.is_empty() => format!(
                        "Library verified. All {} files match their checksums ({}).",
                        manifest.files.len(),
                        fmt::bytes(manifest.total_bytes)
                    ),
                    Ok(files) => {
                        let bytes: u64 = files
                            .iter()
                            .map(|file| manifest.files[file.index].bytes)
                            .sum();
                        let text = damaged_line(files.len(), bytes);
                        let _ = detail.try_set(damage_detail(&files));
                        let _ = damaged.try_set(files);
                        text
                    }
                    Err(failure) => {
                        let _ = detail.try_set(failure.detail);
                        failure.message
                    }
                };
                let _ = state.try_set(CheckState::Done(text));
            });
        }
    };

    let repair = move |_: leptos::ev::MouseEvent| {
        if let Some(status) = status.get_untracked() {
            let _ = status.focus();
        }
        let manifest = library.manifest().clone();
        let files = damaged.get_untracked();
        state.set(CheckState::Asking);
        spawn_local(async move {
            let stop = |why: &str, more: &str| {
                let _ = detail.try_set(format!("{} {more}", damage_detail(&files)));
                let _ = state.try_set(CheckState::Done(format!("{NOT_REPAIRED} {why}")));
            };
            // The files of a library that was replaced can be gone from the server.
            match updates.check().await {
                Some(Ok(UpdateCheck::UpToDate)) => {}
                Some(Ok(UpdateCheck::Available(_))) => {
                    let _ = replaced.try_set(true);
                    let _ = state.try_set(CheckState::Done(REPAIR_NEEDS_UPDATE.to_string()));
                    return;
                }
                Some(Err(failure)) => {
                    stop(update_check_message(failure.kind), &failure.detail);
                    return;
                }
                None => {
                    stop(
                        "Another check or download is running. Try again when it ends.",
                        "",
                    );
                    return;
                }
            }
            let report = move |_: Phase, progress: Progress| {
                let _ = state.try_set(CheckState::Repairing(progress));
            };
            match install::repair(&manifest, &files, &report).await {
                Ok(()) => {
                    let _ = damaged.try_set(Vec::new());
                    let _ = detail.try_set(String::new());
                    let _ = state.try_set(CheckState::Done(repaired_line(files.len())));
                }
                Err(failure) => stop(&failure.message, &failure.detail),
            }
        });
    };

    view! {
        <p>
            <button class="btn" type="button" on:click=verify
                aria-disabled=move || busy().then_some("true")>
                "Verify library"
            </button>
        </p>
        <p class="status" role="status" aria-live="polite" tabindex="-1" node_ref=status data-testid="verify-status">
            {move || match state.get() {
                CheckState::Idle => String::new(),
                CheckState::Verifying(p) => format!("Verifying… {}", p.summary()),
                CheckState::Asking => "Checking the library on the server…".to_string(),
                CheckState::Repairing(p) => format!("Repairing… {}", p.summary()),
                CheckState::Done(text) => text,
            }}
        </p>
        {move || (!SINGLE_FILE && !damaged.with(Vec::is_empty)).then(|| {
            let repair = repair.clone();
            view! {
                <p>
                    {move || if replaced.get() {
                        view! {
                            <button class="btn btn-primary" type="button" on:click=|_| open_updates()>
                                "Go to the library update"
                            </button>
                        }.into_any()
                    } else {
                        view! {
                            <button class="btn btn-primary" type="button" on:click=repair.clone()
                                prop:disabled=move || busy() || !app.online.get()
                                    || updates.checking.get() || updates.phase.with(Phase::is_busy)>
                                "Repair library"
                            </button>
                        }.into_any()
                    }}
                </p>
                <Show when=move || !app.online.get()>
                    <p class="muted">"Connect to repair the library."</p>
                </Show>
            }
        })}
        {move || {
            let detail = detail.get();
            (!detail.is_empty()).then(|| crate::views::util::recovery_details(detail))
        }}
    }
}

fn damaged_line(files: usize, bytes: u64) -> String {
    if SINGLE_FILE {
        return "This file is damaged, so some pages may not open. Get it again.".to_string();
    }
    let size = fmt::bytes(bytes);
    if files == 1 {
        format!(
            "1 library file is damaged, so some pages may not open. Repair downloads only that file ({size})."
        )
    } else {
        format!(
            "{files} library files are damaged, so some pages may not open. Repair downloads only those files ({size})."
        )
    }
}

fn repaired_line(files: usize) -> String {
    if files == 1 {
        "Library repaired. 1 file was downloaded again and verified.".to_string()
    } else {
        format!("Library repaired. {files} files were downloaded again and verified.")
    }
}

/// "Version & updates", always first: the app and the rules library that are installed, what
/// waits (one row each, with the control that applies it), the automatic-check switch, and the
/// explicit check.
#[component]
#[cfg_attr(feature = "single-file", allow(dead_code))]
fn VersionSection() -> impl IntoView {
    let app = use_app();
    let updates = use_updates();
    let library = use_library();
    let active = library.active().clone();
    let corpus_label = fmt::corpus_label(
        library.manifest().corpus_tag.as_deref(),
        &active.content_version,
    );
    let book_count = library.sources().len();
    // The worker and its notes arrive together, so that the row changes once.
    let shell = RwSignal::new(None::<Option<(js::ShellInfo, Vec<ReleaseNotes>)>>);
    spawn_local(async move {
        let found = match js::shell_info(false).await {
            Some(info) => {
                let notes = content_cache::shell_notes(&info.version).await;
                Some((info, notes))
            }
            None => None,
        };
        let _ = shell.try_set(Some(found));
    });
    let library_tag = library.manifest().corpus_tag.clone();
    let library_notes = release_notes::installed(
        library.manifest().releases.clone(),
        library_tag.as_deref(),
        "library",
    );
    let released = fmt::library_date(library.manifest());
    let app_check = app.app_check;
    // The header's "Updated" has done its work once the reader has seen this section.
    on_cleanup(move || {
        let _ = updates.updated.try_set(false);
    });
    let library_heading = NodeRef::<leptos::html::H3>::new();
    // The buttons that wait for this stay `aria-disabled` and ignore a press: `disabled` would
    // drop the focus of a reader who has just pressed one (#983).
    let checking = move || {
        !app.online.get()
            || updates.checking.get()
            || updates.phase.with(Phase::is_busy)
            || matches!(app_check.get(), AppCheck::Checking | AppCheck::Reloading)
    };

    let reloading = move || updates.checking.get() || app_check.get() == AppCheck::Reloading;

    let check_now = move |_| {
        if untrack(checking) {
            return;
        }
        updates.check_now(false);
        app_check.set(AppCheck::Checking);
        spawn_local(async move {
            // Only bound the UI wait. The browser can still finish and announce an update.
            use futures::future::{Either, select};
            let check = js::check_shell_update();
            let timeout = js::sleep(30_000);
            futures::pin_mut!(check, timeout);
            let outcome = match select(check, timeout).await {
                Either::Left((Ok(()), _)) => AppCheck::NoUpdate,
                Either::Left((Err(_), _)) => AppCheck::Failed,
                Either::Right(_) => AppCheck::TimedOut,
            };
            if app_check.get_untracked() == AppCheck::Checking {
                app_check.set(outcome);
            }
        });
    };

    view! {
        <section class="settings-section" id="set-updates" tabindex="-1" aria-labelledby="set-updates-title">
            <h2 id="set-updates-title">"Version & updates"</h2>

            <section class="update-row" aria-labelledby="update-app">
                <h3 id="update-app">"App"</h3>
                <p class="muted">"Updates the reader and its offline features."</p>
                <p><span class="muted">"Installed · "</span><span data-testid="shell-version">{move || match shell.get() {
                    None => "Checking…".to_string(),
                    Some(Some((info, _))) => fmt::app_label(&info),
                    Some(None) => "Version unavailable until you reload".to_string(),
                }}</span></p>
                {move || shell.get().map_or_else(|| Some(view! {
                    // Holds the space of both lines: the answer must not move Install (#666).
                    <div class="shell-pending"><p>"Build"</p>{release_notes::placeholder()}</div>
                }.into_any()), |found| found.map(|(info, notes)| {
                    let release = info.release.as_deref();
                    // Without a version, the line above already names the build.
                    let build = release.map(|_| view! {
                        <p class="muted" data-testid="shell-build">{format!("Build {}", fmt::short_hash(&info.version))}</p>
                    });
                    view! { {build}{release_notes::installed(notes, release, "app")} }.into_any()
                }))}
                <p role="status" data-testid="app-check-status">
                    {move || match app_check.get() {
                        AppCheck::Reloading => "Waiting for the new app to take over…",
                        AppCheck::ReloadDelayed => "The app hasn’t reloaded yet. Try Reload app again or quit and reopen your browser.",
                        _ if app.shell_update.with(Option::is_some) => "",
                        AppCheck::Idle => "Not checked this session.",
                        AppCheck::Checking => "Checking the app…",
                        AppCheck::NoUpdate if !app.online.get() => "Offline. The last check found no app update.",
                        AppCheck::NoUpdate => "No app update found.",
                        AppCheck::TimedOut => "The app check is taking longer than expected. Try Check now again. If it stalls, quit and reopen your browser.",
                        AppCheck::Failed => "Couldn’t check for an app update. Reload this page while online and try again.",
                    }}
                </p>
                {move || app.shell_update.get().map(|update| view! {
                    <div data-testid="app-update">
                        <p>
                            <strong>"Update ready"</strong>" · "
                            {update.from.map(|from| view! {
                                {from}<span class="sr-only">" to "</span>{icons::arrow_right("version-arrow")}
                            })}
                            {update.label}
                        </p>
                        {release_notes::waiting(update.notes, "app")}
                        <button class="btn btn-primary" type="button" aria-disabled=move || reloading().then_some("true")
                            on:click=move |_| {
                                if untrack(reloading) {
                                    return;
                                }
                                app_check.set(AppCheck::Reloading);
                                js::apply_shell_update();
                                spawn_local(async move {
                                    js::sleep(10_000).await;
                                    if app_check.get_untracked() == AppCheck::Reloading {
                                        app_check.set(AppCheck::ReloadDelayed);
                                    }
                                });
                            }>"Reload app"</button>
                        <p class="muted">{move || if updates.phase.with(Phase::is_busy) {
                            "Reloading interrupts the download. Resume in Settings after the app reopens."
                        } else {
                            "Reload to use the new app. Your library stays installed."
                        }}</p>
                    </div>
                })}
            </section>

            <section class="update-row" aria-labelledby="update-library" data-testid="library-facts">
                <h3 id="update-library" node_ref=library_heading tabindex="-1">"Rules library"</h3>
                <p class="muted">"Updates the rules, books and search index."</p>
                <p><span class="muted">"Installed · "</span><span data-testid="library-version">{corpus_label}</span>" · "{released}</p>
                <p class="muted"><span data-testid="library-size">{fmt::bytes(active.total_bytes)}</span>" on this device · "<span data-testid="library-books">{fmt::count(book_count)}</span>" books"</p>
                {library_notes}
                <p role="status" data-testid="update-status">
                    {move || if updates.checking.get() { "Checking the library…" } else if !app.online.get() && updates.result.get() == crate::updates::UP_TO_DATE { "Offline. The library was up to date at the last check." } else { updates.result.get() }}
                </p>
                {move || updates.library_update.get().map(|found| {
                    let is_paused = found.paused.is_some();
                    let since = notes_since(&found.notes, library_tag.as_deref());
                    let same_rules = release_notes::same_rules(
                        &since,
                        library_tag.as_deref(),
                        found.tag.as_deref(),
                    );
                    let changes = release_notes::waiting(since, "library");
                    let mut label = found.label;
                    if found.bytes > 0 {
                        label.push_str(&format!(" · {}", fmt::bytes(found.bytes)));
                    }
                    view! {
                        <div data-testid="library-update">
                            <p><strong>{move || if updates.phase.with(Phase::is_busy) { "Updating" } else { "Update available" }}</strong>" · "{label}</p>
                            {changes}
                            {same_rules.map(|text| view! { <p>{text}</p> })}
                            {if let Some(paused) = found.paused {
                                view! {
                                    <p role="status" data-testid="update-paused">{paused.label()}</p>
                                    <button class="btn" class:btn-primary=move || app.shell_update.with(Option::is_none)
                                        type="button" on:click=move |_| {
                                            if untrack(checking) {
                                                return;
                                            }
                                            // This heading survives even when a different offer replaces Resume.
                                            if let Some(heading) = library_heading.get_untracked() {
                                                let _ = heading.focus();
                                            }
                                            updates.check_now(true);
                                        }
                                        aria-disabled=move || checking().then_some("true")>
                                        "Resume"
                                    </button>
                                    <p class="muted">{move || if app.online.get() {
                                        "Files already downloaded are checked and reused."
                                    } else {
                                        "Connect to resume."
                                    }}</p>
                                }.into_any()
                            } else if let Some(manifest) = found.manifest {
                                view! {
                                    <InstallPanel mode=InstallMode::Update manifest />
                                    <p class="muted">"Your stars and book choices stay. The current library keeps working until the new one is verified."</p>
                                }.into_any()
                            } else {
                                view! {
                                    <p class="muted">"Saved from your last check. Choose Check now to refresh the file list before downloading."</p>
                                }.into_any()
                            }}
                            {move || {
                                let text = if app.online.get() {
                                    Some("You can read in Cast Iron during the download. Switching tabs may pause it. Closing or reloading stops it. Return here to resume.")
                                } else if is_paused {
                                    // The line under Resume already says it.
                                    None
                                } else {
                                    Some("You’re offline. Connect to download the library.")
                                };
                                text.map(|text| view! { <p class="muted">{text}</p> })
                            }}
                        </div>
                    }
                })}
                <p class="muted" data-testid="last-checked">
                    {move || match updates.last_checked.get() {
                        Some(ms) => format!("Last checked: {}", format_date(ms)),
                        None => "Last checked: not yet".to_string(),
                    }}
                </p>
            </section>

            <p class="update-check">
                <button class="btn" type="button" on:click=check_now
                    aria-disabled=move || checking().then_some("true")>
                    "Check now"
                </button>
                <span class="muted">{move || if app.online.get() {
                    "Checks both the app and the rules library."
                } else { "You are offline. Connect to check for updates." }}</span>
            </p>
            <label class="toggle-row">
                <input
                    type="checkbox"
                    prop:checked=move || updates.auto.get() == Some(true)
                    prop:indeterminate=move || updates.auto.get().is_none()
                    on:change=move |event| {
                        let enabled = event
                            .target()
                            .and_then(|target| target.dyn_into::<web_sys::HtmlInputElement>().ok())
                            .is_some_and(|input| input.checked());
                        updates.set_auto(enabled);
                    }
                />
                <span>"Check for updates automatically"</span>
            </label>
            <p class="error" role="alert" hidden=move || updates.auto_note.get().is_empty()>
                {move || updates.auto_note.get()}
            </p>
            <p class="muted">
                "When this is on, Cast Iron checks only the rules library, once a day while you are online. Downloads always wait for\u{00a0}you."
            </p>
        </section>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_repair_lines_count_the_files() {
        assert!(damaged_line(1, 2048).starts_with("1 library file is damaged"));
        assert!(
            damaged_line(1, 2048).ends_with(&format!("only that file ({}).", fmt::bytes(2048)))
        );
        assert!(damaged_line(3, 2048).starts_with("3 library files are damaged"));
        assert!(repaired_line(1).contains("1 file was"));
        assert!(repaired_line(3).contains("3 files were"));
    }
}
