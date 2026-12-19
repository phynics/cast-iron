//! Settings (#584, #747): seven sections in a fixed order. "Version & updates" comes first and
//! never moves.

use crate::app::{AppCheck, use_app};
use crate::book_presets;
use crate::density::{self, Density};
use crate::fmt;
use crate::install::{
    self,
    plan::{Phase, Progress},
};
use crate::js::{self, StorageEstimate};
use crate::library::use_library;
use crate::pwa::use_install;
use crate::report;
use crate::route::{self, Route};
use crate::theme::{self, Theme};
use crate::updates::use_updates;
use crate::views::icons;
use crate::views::installer::{InstallMode, InstallPanel};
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

#[derive(Clone)]
enum VerifyState {
    Idle,
    Running(Progress),
    Passed(install::VerifyReport),
    Failed(String),
}

fn format_date(ms: f64) -> String {
    let date = js_sys::Date::new(&JsValue::from_f64(ms));
    let iso = format!(
        "{:04}-{:02}-{:02}",
        date.get_full_year(),
        date.get_month() + 1,
        date.get_date()
    );
    fmt::day_month_year(&iso).unwrap_or(iso)
}

const PERSISTED_GRANTED: &str = "Granted. The browser will not clear the library on its own.";
/// The longest of the row's texts. The row reserves its height, so the answer cannot move the page.
const PERSISTED_DENIED: &str =
    "Not granted. The browser may clear the library if the device runs low on space.";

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
    let install_ctx = use_install();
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

    let verify = RwSignal::new(VerifyState::Idle);

    let run_verify = {
        let library = library.clone();
        move |_| {
            let manifest = library.manifest().clone();
            verify.set(VerifyState::Running(Progress::default()));
            spawn_local(async move {
                let report =
                    move |_: Phase, progress: Progress| verify.set(VerifyState::Running(progress));
                verify.set(match install::verify_installed(&manifest, &report).await {
                    Ok(done) => VerifyState::Passed(done),
                    Err(failure) => VerifyState::Failed(failure.message),
                });
            });
        }
    };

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

        <VersionSection />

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
                <div><dt>"Installed"</dt><dd>{format_date(active.activated_at)}</dd></div>
            </dl>
            <p>
                <button class="btn" type="button" on:click=run_verify
                    prop:disabled=move || matches!(verify.get(), VerifyState::Running(_))>
                    "Verify library"
                </button>
            </p>
            <p class="status" role="status" aria-live="polite" data-testid="verify-status">
                {move || match verify.get() {
                    VerifyState::Idle => String::new(),
                    VerifyState::Running(p) => format!("Verifying… {}", p.summary()),
                    VerifyState::Passed(done) => format!(
                        "Library verified. All {} files match their checksums ({}).",
                        done.files,
                        fmt::bytes(done.bytes)
                    ),
                    VerifyState::Failed(message) => format!("Verification failed: {message}"),
                }}
            </p>
            {conversion_pending.then(|| view! {
                <p class="notice" role="status" data-testid="migration-notice">
                    "Saved items will be converted when storage is available."
                </p>
            })}
        </section>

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
        </section>

        <section class="settings-section" aria-labelledby="set-storage">
            <h2 id="set-storage">"Storage"</h2>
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

/// "Version & updates", always first: the app and the rules library that are installed, what
/// waits (one row each, with the control that applies it), the automatic-check switch, and the
/// explicit check.
#[component]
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
    let shell = RwSignal::new(None::<Option<js::ShellInfo>>);
    spawn_local(async move { shell.set(Some(js::shell_info(false).await)) });
    let released = fmt::library_date(library.manifest());
    let app_check = app.app_check;
    let library_heading = NodeRef::<leptos::html::H3>::new();
    let checking = move || {
        !app.online.get()
            || updates.checking.get()
            || updates.phase.with(Phase::is_busy)
            || matches!(app_check.get(), AppCheck::Checking | AppCheck::Reloading)
    };

    let check_now = move |_| {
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
                    Some(Some(info)) => fmt::app_label(info.date.as_deref(), &info.version),
                    Some(None) => "Version unavailable until you reload".to_string(),
                }}</span></p>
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
                {move || app.shell_update.get().map(|label| view! {
                    <div data-testid="app-update">
                        <p><strong>"Update ready"</strong>" · "{label}</p>
                        <button class="btn btn-primary" type="button" prop:disabled=move || updates.checking.get() || app_check.get() == AppCheck::Reloading
                            on:click=move |_| {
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
                <p role="status" data-testid="update-status">
                    {move || if updates.checking.get() { "Checking the library…" } else if !app.online.get() && updates.result.get() == crate::updates::UP_TO_DATE { "Offline. The library was up to date at the last check." } else { updates.result.get() }}
                </p>
                {move || updates.library_update.get().map(|found| {
                    let mut label = found.label;
                    if found.bytes > 0 {
                        label.push_str(&format!(" · {}", fmt::bytes(found.bytes)));
                    }
                    view! {
                        <div data-testid="library-update">
                            <p><strong>{move || if updates.phase.with(Phase::is_busy) { "Updating" } else { "Update available" }}</strong>" · "{label}</p>
                            {if let Some(paused) = found.paused {
                                view! {
                                    <p role="status" data-testid="update-paused">{paused.label()}</p>
                                    <button class="btn" class:btn-primary=move || app.shell_update.with(Option::is_none)
                                        type="button" on:click=move |_| {
                                            // This heading survives even when a different offer replaces Resume.
                                            if let Some(heading) = library_heading.get_untracked() {
                                                let _ = heading.focus();
                                            }
                                            updates.check_now(true);
                                        }
                                        prop:disabled=checking>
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
                            <p class="muted">{move || if !app.online.get() {
                                "You’re offline. Connect to download the library."
                            } else {
                                "You can read in Cast Iron during the download. Switching tabs may pause it. Closing or reloading stops it. Return here to resume."
                            }}</p>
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
                <button class="btn" type="button" on:click=check_now prop:disabled=checking>
                    "Check now"
                </button>
                <span class="muted">{move || if app.online.get() {
                    "Checks both the app and the rules library."
                } else { "You are offline. Connect to check for updates." }}</span>
            </p>
            <label class="toggle-row">
                <input
                    type="checkbox"
                    prop:checked=move || updates.auto.get()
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
            <p class="muted">
                "Once a day when online, Cast Iron checks only the rules library. Downloads always wait for\u{00a0}you."
            </p>
        </section>
    }
}
