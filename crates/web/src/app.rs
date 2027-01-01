//! The application shell: boot, theme, service worker, offline state, and the Reader frame.

use crate::content_cache;
use crate::density::{self, Density};
use crate::fmt;
use crate::focus_guard::{FocusTicket, Verdict, focus_main};
use crate::js;
use crate::library::{Library, use_library};
use crate::pwa::InstallCtx;
use crate::report;
use crate::route::{
    self, Move, Route, Screen, page_key, page_move, provide_route, replace, use_route,
};
use crate::single_file::{APP_NAME, SINGLE_FILE, storage_notice};
use crate::store::{self, ActiveLibrary};
use crate::theme::{self, Theme};
use crate::ui_language::label;
use crate::views::fresh::IntoFresh as _;
use crate::views::{
    self,
    active_books::ActiveBooks,
    attack_routine::{AttackRoutine, Session as AttackRoutineSession},
    book::{BookView, ChapterView},
    book_list,
    browse::{Books, BrowseSource},
    chains::FeatChains,
    diagnostics::Diagnostics,
    entry::Entry,
    header_action::{HeaderAction, InstallGuide},
    home::Home,
    installer::{InstallNotice, InstallerScreen, OtherTabScreen},
    legal::Legal,
    live_list::LiveList,
    not_found::NotFound,
    quick::Quick,
    recent::{self, Recent},
    search::Search,
    search_field::{SearchBar, SearchButton, SearchField},
    settings::{About, Settings},
    spells::{SpellListView, SpellsHub},
};
use cast_iron_schema::{NotesSince, notes_since};
use leptos::prelude::*;
use leptos::task::spawn_local;

/// What the app is showing, from boot onward.
#[derive(Clone)]
pub enum Boot {
    Starting,
    /// A plain entry address with no active or unfinished library.
    Visitor,
    /// No usable library. `notice` says why, when a library was expected.
    Install {
        notice: Option<InstallNotice>,
    },
    /// No usable library yet, and another tab is downloading it. This tab waits for that one.
    OtherTab,
    Ready(Library),
    BookSelection {
        active: ActiveLibrary,
        message: String,
    },
    /// The single file holds no complete library. Carries the technical text.
    #[cfg(feature = "single-file")]
    DamagedFile(String),
    /// The browser will not open its store, such as IndexedDB being unavailable. Carries the
    /// engine's own text only; the reader's words are the `STORAGE_*` constants.
    Fatal(String),
}

#[derive(Clone, Copy, PartialEq)]
pub enum AppCheck {
    Idle,
    Checking,
    NoUpdate,
    Reloading,
    ReloadDelayed,
    TimedOut,
    Failed,
}

/// App-wide state. Get it with [`use_app`].
#[derive(Clone, Copy)]
pub struct AppCtx {
    pub boot: RwSignal<Boot>,
    pub theme: RwSignal<Theme>,
    /// The reader's spell-row density. Both the spell lists and Settings read it.
    pub density: RwSignal<Density>,
    /// Recently viewed entries. The entry screen records a visit here; the empty search and Home show them.
    pub recents: RwSignal<Vec<Recent>>,
    pub app_check: RwSignal<AppCheck>,
    /// A newer app shell is installed and waiting for the user to reload.
    pub shell_update: RwSignal<Option<ShellUpdate>>,
    /// Whether an app update waits is known: it was there when the app started, or it was not.
    pub shell_asked: RwSignal<bool>,
    /// A library update just finished. The Reader that opens on the new library takes this.
    pub library_updated: RwSignal<bool>,
    /// The installer is giving way to the reader. Show the result of offline setup.
    pub(crate) from_installer: StoredValue<bool>,
    /// The app version and shell hash that the controlling service worker reports, once it
    /// answers. The report link reads it; Settings asks the same worker.
    pub app_version: RwSignal<Option<String>>,
    pub online: RwSignal<bool>,
    /// The reopened Settings page asks for a new file selection after a stale pack preview.
    #[cfg(not(feature = "single-file"))]
    pub(crate) rules_language_reopened: StoredValue<bool>,
    /// The last restore of a backup, which Settings can take back until the page closes.
    pub(crate) restored: RwSignal<Option<crate::backup::Undo>>,
}

/// A newer app shell that waits for a reload.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShellUpdate {
    /// The installed version, when the update has another number.
    pub from: Option<String>,
    pub label: String,
    pub notes: NotesSince,
}

impl ShellUpdate {
    /// Asks both workers and reads the notes in the waiting worker's cache. No request.
    async fn read() -> Self {
        let Some(waiting) = js::shell_info(true).await else {
            return Self {
                from: None,
                label: "Version and date unavailable".to_string(),
                notes: NotesSince::default(),
            };
        };
        let installed = js::shell_info(false).await.and_then(|info| info.release);
        let notes = content_cache::shell_notes(&waiting.version).await;
        // The number cannot tell two builds of one release apart, so show the hash.
        let rebuilt = waiting.release.is_some() && waiting.release == installed;
        Self {
            label: if rebuilt {
                fmt::app_build(&waiting)
            } else {
                fmt::app_label(&waiting)
            },
            notes: notes_since(&notes, installed.as_deref()),
            from: installed.filter(|_| !rebuilt && waiting.release.is_some()),
        }
    }
}

pub fn use_app() -> AppCtx {
    expect_context::<AppCtx>()
}

impl AppCtx {
    /// Opens the library that was just activated and shows the Reader.
    pub fn activate(self, active: ActiveLibrary) {
        spawn_local(async move {
            self.boot.set(match Library::load(&active).await {
                Ok(library) => Boot::Ready(library),
                Err(crate::library::LibraryError::BookSelection(message)) => Boot::BookSelection {
                    active: active.clone(),
                    message,
                },
                Err(error) => Boot::Install {
                    notice: Some(InstallNotice {
                        text: "The library was downloaded, but it can’t be opened. Download it again to continue.",
                        german: "Die Bibliothek wurde heruntergeladen, lässt sich aber nicht öffnen. Lade sie erneut herunter, um fortzufahren.",
                        detail: Some(error.to_string()),
                    }),
                },
            });
            // The installer's focused status line is gone with the screen, and the Reader does
            // not move focus on its first route, so focus would fall to the body (#12).
            request_animation_frame(focus_main);
        });
    }

    /// Shows that another tab is downloading the first library.
    pub fn show_other_tab(self) {
        self.boot.set(Boot::OtherTab);
        // The button that had focus is gone with the installer.
        request_animation_frame(focus_main);
    }

    /// Takes over the theme and the row density that another tab has just saved.
    fn follow_appearance(self) {
        let theme = theme::mirrored();
        if self.theme.get_untracked() != theme {
            theme::apply(theme);
            self.theme.set(theme);
        }
        if let Some(density) = density::mirrored()
            && self.density.get_untracked() != density
        {
            self.density.set(density);
        }
    }

    /// Waits for the tab that downloads the library, then decides again what to show.
    pub fn follow_other_tab(self) {
        spawn_local(async move {
            if !js::install_lock_free().await {
                js::sleep(2_000).await;
            }
            let boot = boot_check().await;
            if self
                .boot
                .with_untracked(|shown| matches!(shown, Boot::OtherTab))
            {
                self.boot.set(boot);
                request_animation_frame(focus_main);
            }
        });
    }

    /// Reopens the Reader on `active` after a write found that the Reader's library (`stale`)
    /// is no longer the active one (#725). Unlike `activate` this is a background refresh: a
    /// library that fails to load leaves the Reader that is on screen in place and shows no
    /// recovery screen, and the result is dropped when the Reader moved while the load ran.
    pub fn refresh(self, stale: String, active: ActiveLibrary) {
        spawn_local(async move {
            let Ok(library) = Library::load(&active).await else {
                return;
            };
            let shown = match self.boot.get_untracked() {
                Boot::Ready(shown) => Some(shown.version().to_string()),
                _ => None,
            };
            if refresh_applies(shown.as_deref(), &stale, library.version()) {
                self.boot.set(Boot::Ready(library));
            }
        });
    }
}

/// Whether a background refresh may replace the Reader: the Reader on screen is still the one
/// that found itself stale (`stale`), and the library the refresh loaded is another version. A
/// Settings install that finished while the load was pending has already moved the Reader, and
/// an older load must not replace it.
fn refresh_applies(shown: Option<&str>, stale: &str, loaded: &str) -> bool {
    shown == Some(stale) && loaded != stale
}

/// Decides between installer and Reader. `active_library` is the only source of "ready".
pub(crate) async fn boot_check() -> Boot {
    #[cfg(feature = "single-file")]
    if SINGLE_FILE {
        return crate::single_file::boot().await;
    }
    match store::active_library().await {
        // A browser without IndexedDB at all gets the install screen's reason (#1048).
        Err(_) if !js::browser_features().indexed_db => Boot::Install { notice: None },
        Err(error) => Boot::Fatal(error.to_string()),
        Ok(None) => {
            let Ok(pending) = store::pending_install().await else {
                return Boot::Install { notice: None };
            };
            if pending.is_none() {
                if views::visitor::destination(&Route::parse(&route::current_hash())).is_some()
                    && js::browser_features().crypto_subtle
                {
                    return Boot::Visitor;
                }
                return Boot::Install { notice: None };
            }
            // The marker means a download that stopped, or one that another tab is still running.
            let (text, german) = match js::install_lock_held().await {
                Some(true) => return Boot::OtherTab,
                Some(false) => (
                    "An earlier download did not finish.",
                    "Ein früherer Download wurde nicht abgeschlossen.",
                ),
                None => (
                    "An earlier download did not finish, or another tab is still downloading.",
                    "Ein früherer Download wurde nicht abgeschlossen oder läuft in einem anderen Tab weiter.",
                ),
            };
            Boot::Install {
                notice: Some(InstallNotice {
                    text,
                    german,
                    detail: None,
                }),
            }
        }
        Ok(Some(active)) => match Library::load(&active).await {
            Ok(library) => Boot::Ready(library),
            Err(crate::library::LibraryError::BookSelection(message)) => Boot::BookSelection {
                active: active.clone(),
                message,
            },
            Err(error) => Boot::Install {
                notice: Some(InstallNotice {
                    text: "The library on this device is incomplete. Download it again to continue.",
                    german: "Die Bibliothek auf diesem Gerät ist unvollständig. Lade sie erneut herunter, um fortzufahren.",
                    detail: Some(error.to_string()),
                }),
            },
        },
    }
}

/// Keeps `/cast-iron/index.html?x#/hash` and `/cast-iron/#/hash` the same document, so that
/// relative `#/...` links never leave the page.
fn normalize_location() {
    let Some(window) = web_sys::window() else {
        return;
    };
    let Some(document) = window.document() else {
        return;
    };
    let location = window.location();
    let (Ok(path), Ok(search), Ok(hash), Ok(Some(base))) = (
        location.pathname(),
        location.search(),
        location.hash(),
        document.base_uri(),
    ) else {
        return;
    };
    let base_path = base
        .split_once("://")
        .and_then(|(_, rest)| rest.find('/').map(|i| &rest[i..]))
        .unwrap_or("/");
    if (path != base_path || !search.is_empty())
        && let Ok(history) = window.history()
    {
        route::replace_url_keeping_state(&history, &format!("{base_path}{hash}"));
    }
}

#[component]
pub fn App() -> impl IntoView {
    crate::diagnostics::start();
    // The page is a file with a name of its own, and it has no `<base>`.
    if !SINGLE_FILE {
        normalize_location();
    }
    provide_route();
    crate::ui_language::provide_ui_language();
    // The single file never uses the network, so to its screens it is never offline.
    let online = SINGLE_FILE || web_sys::window().is_none_or(|w| w.navigator().on_line());
    let app = AppCtx {
        boot: RwSignal::new(Boot::Starting),
        theme: RwSignal::new(theme::mirrored()),
        density: RwSignal::new(Density::default()),
        recents: RwSignal::new(Vec::new()),
        app_check: RwSignal::new(AppCheck::Idle),
        shell_update: RwSignal::new(None),
        shell_asked: RwSignal::new(SINGLE_FILE),
        library_updated: RwSignal::new(false),
        from_installer: StoredValue::new(false),
        app_version: RwSignal::new(None),
        online: RwSignal::new(online),
        #[cfg(not(feature = "single-file"))]
        rules_language_reopened: StoredValue::new(false),
        restored: RwSignal::new(None),
    };
    provide_context(app);
    provide_context(InstallCtx::start());

    let online_handle = window_event_listener(leptos::ev::online, move |_| app.online.set(true));
    let offline_handle =
        window_event_listener(leptos::ev::offline, move |_| app.online.set(SINGLE_FILE));
    // The event fires in the other tabs only: the tab that wrote the choice shows it already.
    let storage_handle = window_event_listener_untyped("storage", move |_| app.follow_appearance());
    on_cleanup(move || {
        online_handle.remove();
        offline_handle.remove();
        storage_handle.remove();
    });
    views::number_fields::listen();

    spawn_local(async move {
        app.theme.set(theme::load().await);
    });
    spawn_local(async move {
        app.density.set(density::load().await);
    });
    spawn_local(async move {
        recent::load_into(app.recents).await;
    });
    spawn_local(async move {
        if SINGLE_FILE {
            return;
        }
        let waits = std::rc::Rc::new(std::cell::Cell::new(false));
        let found = waits.clone();
        let result = js::register_service_worker(move || {
            found.set(true);
            spawn_local(async move {
                app.shell_update.set(Some(ShellUpdate::read().await));
                app.shell_asked.set(true);
            });
        })
        .await;
        if !waits.get() {
            app.shell_asked.set(true);
        }
        match result {
            Ok(true) => {}
            Ok(false) => leptos::logging::warn!("service workers are not supported here"),
            Err(error) => leptos::logging::warn!("service worker registration failed: {error}"),
        }
    });
    // The first load has no controlling worker yet, so the report link and Settings wait for
    // the claim. No request leaves the origin: this only asks the worker for its version.
    spawn_local(async move {
        for _ in 0..20 {
            if let Some(info) = js::shell_info(false).await {
                app.app_version.set(Some(fmt::app_report(&info)));
                return;
            }
            js::sleep(250).await;
        }
    });
    spawn_local(async move {
        let boot = boot_check().await;
        if matches!(boot, Boot::Ready(_)) {
            crate::diagnostics::mark_ready();
            if !SINGLE_FILE {
                spawn_local(crate::install::prune_leftovers());
            }
        }
        app.boot.set(boot);
    });

    view! {
        <a class="skip-link" href="#main" on:click=skip_to_main>{label("Skip to content", "Zum Inhalt springen")}</a>
        {move || match app.boot.get() {
            Boot::Starting => view! {
                <div class="app app-loading" role="status">{label("Loading Cast Iron…", "Cast Iron wird geladen…")}</div>
            }.into_any(),
            Boot::Visitor => view! { <views::visitor::Visitor /> }.into_any(),
            Boot::Install { notice } => view! { <InstallerScreen notice /> }.into_any(),
            Boot::OtherTab => view! { <OtherTabScreen /> }.into_any(),
            Boot::Ready(library) => view! { <Reader library /> }.into_any(),
            Boot::BookSelection { active, message } => view! { <BookSelectionRecovery active message /> }.into_any(),
            #[cfg(feature = "single-file")]
            Boot::DamagedFile(detail) => view! { <crate::single_file::DamagedFile detail /> }.into_any(),
            Boot::Fatal(engine) => view! { <StorageFailure engine /> }.into_any(),
        }}
    }
}

/// What the storage failure screen says (#583). The engine's text sits under the disclosure.
pub const STORAGE_HEADING: &str = "Cast Iron can't open its storage";
pub const STORAGE_WHAT: &str = "This browser won't let Cast Iron save its library on this device. A private window or strict privacy settings can cause this.";
pub const STORAGE_NEXT: &str =
    "Open Cast Iron in a normal window, or allow site data for this site, then try again.";

/// The screen for a store that cannot open: the installer's masthead and column, one alert,
/// the next step, and `Try again`, which reloads the page.
#[component]
fn StorageFailure(engine: String) -> impl IntoView {
    view! {
        <div class="app app-install">
            <header class="app-header">
                <span class="brand">
                    <span class="brand-mark" aria-hidden="true"></span>
                    <span class="sr-only">"Cast Iron"</span>
                </span>
            </header>
            <main id="main" tabindex="-1" class="install-main recovery-main">
                <h1>{label(STORAGE_HEADING, "Cast Iron kann den Speicher nicht öffnen")}</h1>
                <p class="error" role="alert">{label(STORAGE_WHAT, "Dieser Browser erlaubt Cast Iron nicht, die Bibliothek auf diesem Gerät zu speichern. Ein privates Fenster oder strenge Datenschutzeinstellungen können die Ursache sein.")}</p>
                <p>{label(STORAGE_NEXT, "Öffne Cast Iron in einem normalen Fenster oder erlaube Websitedaten für diese Website. Versuche es dann erneut.")}</p>
                <div class="actions">
                    <button class="btn btn-primary" on:click=|_| {
                        if let Some(window) = web_sys::window() {
                            let _ = window.location().reload();
                        }
                    }>{label("Try again", "Erneut versuchen")}</button>
                </div>
                {views::util::recovery_details(engine)}
            </main>
        </div>
    }
}

/// What the book-choice recovery screen says, in the words of a player at the table. The
/// engine's own text stays out of it (it sits under the technical-details disclosure), and so
/// does every word the reader would have to look up.
pub const RECOVERY_HEADING: &str = "Your book choices can't be read";
pub const RECOVERY_WHAT: &str = "Cast Iron couldn't read which books you have turned on. Your downloaded library and your stars are safe.";
pub const RECOVERY_NEXT: &str = "Try again. If that doesn't help, reset your book choices: every book turns on, except any third-party books you haven't seen before, which stay off. You can change this in Manage books.";
pub const RECOVERY_RESET_FAILED: &str =
    "Your book choices could not be reset, so nothing was changed. Try again.";

#[component]
fn BookSelectionRecovery(active: ActiveLibrary, message: String) -> impl IntoView {
    let app = use_app();
    let busy = RwSignal::new(false);
    let failure = RwSignal::new(false);
    let retry = active.clone();
    view! {
        <main id="main" class="app install-main recovery-main">
            <h1>{label(RECOVERY_HEADING, "Die Buchauswahl kann nicht gelesen werden")}</h1>
            <p class="error" role="alert">{label(RECOVERY_WHAT, "Cast Iron konnte nicht lesen, welche Bücher du aktiviert hast. Deine heruntergeladene Bibliothek und deine Favoriten sind sicher.")}</p>
            <p>{label(RECOVERY_NEXT, "Versuche es erneut. Falls das nicht hilft, setze deine Buchauswahl zurück. Alle Bücher werden aktiviert. Unbekannte Bücher von Drittanbietern bleiben deaktiviert. Du kannst dies unter „Bücher verwalten“ ändern.")}</p>
            <div class="actions">
                <button class="btn btn-primary" aria-disabled=move || busy.get().then_some("true") on:click=move |_| {
                    if busy.get_untracked() { return; }
                    busy.set(true);
                    app.activate(retry.clone());
                }>{label("Try again", "Erneut versuchen")}</button>
                <button class="btn" aria-disabled=move || busy.get().then_some("true") on:click=move |_| {
                    if busy.get_untracked() { return; }
                    busy.set(true);
                    failure.set(false);
                    let active = active.clone();
                    spawn_local(async move {
                        match store::set_disabled_books(&Default::default()).await {
                            Ok(()) => app.activate(active),
                            Err(_) => { failure.set(true); busy.set(false); }
                        }
                    });
                }>{label("Reset book choices", "Buchauswahl zurücksetzen")}</button>
            </div>
            {move || failure.get().then(|| view! { <p class="error" role="alert">{label(RECOVERY_RESET_FAILED, "Die Buchauswahl konnte nicht zurückgesetzt werden. Es wurde nichts geändert. Versuche es erneut.")}</p> })}
            {views::util::recovery_details(message)}
        </main>
    }
}

fn skip_to_main(event: leptos::ev::MouseEvent) {
    // A plain `#main` link would replace the route hash.
    event.prevent_default();
    focus_main();
}

/// Follows the book choice of another tab: each time the reader comes back to this page it reads
/// the stored set again. The page keeps the reader's place when it is another set.
fn follow_book_choice(library: Library) {
    views::util::on_return(move || {
        let library = library.clone();
        spawn_local(async move { library.refresh_selection(route::hold_place).await });
    });
}

/// Keep the fixed phone tabs outside the masthead that Search hides (#1292).
/// Move the same links only at the breakpoint. On wide screens they follow
/// the brand in both the row and the keyboard order.
fn place_primary_nav(header: NodeRef<leptos::html::Header>, nav: NodeRef<leptos::html::Nav>) {
    use wasm_bindgen::JsCast;

    let phone = views::util::matches_media("(max-width: 47.99rem)");
    views::util::effect(move || {
        let (Some(header), Some(nav)) = (header.get(), nav.get()) else {
            return;
        };
        let in_header = !phone.get();
        if header.contains(Some(&nav)) == in_header {
            return;
        }
        // Reparenting blurs a focused link. Keep it without scrolling the page.
        let focused = nav.query_selector(":focus").ok().flatten();
        if in_header {
            if let Some(brand) = header.first_element_child() {
                let _ = brand.after_with_node_1(&nav);
            }
        } else {
            let _ = header.after_with_node_1(&nav);
        }
        if let Some(link) = focused.and_then(|el| el.dyn_into::<web_sys::HtmlElement>().ok()) {
            let options = web_sys::FocusOptions::new();
            options.set_prevent_scroll(true);
            let _ = link.focus_with_options(&options);
        }
    });
}

/// A verified library alone cannot reopen the app. Check the controlling worker
/// after activation and retry only the shell, leaving the reader and its data in place.
#[component]
fn OfflineSetup() -> impl IntoView {
    let from_installer = use_app().from_installer;
    let show = RwSignal::new(from_installer.get_value());
    from_installer.set_value(false);
    let ready = RwSignal::new(None);
    let check = move |repair| {
        ready.set(None);
        spawn_local(async move {
            let ok = js::check_offline_shell(repair)
                .await
                .is_ok_and(|v| v.is_truthy());
            if !ok {
                show.try_set(true);
            }
            ready.try_set(Some(ok));
            if ok && show.try_get_untracked() == Some(true) {
                js::sleep(6000).await;
                if ready.try_get_untracked() == Some(Some(true)) {
                    show.try_set(false);
                }
            }
        });
    };
    check(false);
    let controller = window_event_listener_untyped("cast-iron-controller-change", move |_| {
        if ready.get_untracked().is_some() {
            check(false);
        }
    });
    on_cleanup(move || controller.remove());
    view! {
        <div role="status" data-testid="offline-setup">
            {move || match ready.get() {
                state @ (None | Some(true)) => view! {
                    <span class=move || if show.get() { "offline-message" } else { "sr-only" }>
                        {if state.is_some() { label("Ready for offline use.", "Offline verfügbar.") } else { label("Checking offline access…", "Offline-Zugriff wird geprüft…") }}
                    </span>
                }.into_any(),
                Some(false) => view! {
                    <p class="notice">
                        {label("Your library is saved, but the app may not reopen offline. Try again online or reload the page. ", "Die Bibliothek ist gespeichert, aber die App lässt sich offline möglicherweise nicht erneut öffnen. Versuche es online erneut oder lade die Seite neu. ")}
                        <button class="btn" on:click=move |_| check(true)>{label("Retry offline setup", "Offline-Einrichtung erneut versuchen")}</button>
                        <button class="btn" on:click=|_| {
                            if let Some(window) = web_sys::window() {
                                let _ = window.location().reload();
                            }
                        }>{label("Reload page", "Seite neu laden")}</button>
                    </p>
                }.into_any(),
            }}
        </div>
    }
}

/// The frame around every screen once a library is ready.
#[component]
fn Reader(library: Library) -> impl IntoView {
    let updates = crate::updates::UpdateCtx::provide(library.active().clone());
    crate::reading_place::install(library.version());
    follow_book_choice(library.clone());
    provide_context(library.clone());
    #[cfg(not(feature = "single-file"))]
    crate::rules_language::RulesLanguage::provide(library.clone());
    provide_context(updates);
    let app = use_app();
    let current = use_route();
    let field = SearchField::provide();
    views::spellcasting::Session::provide();
    AttackRoutineSession::provide();
    views::fractional_bonuses::Session::provide();
    views::encounter::Session::provide();
    views::race_cart::Session::provide();
    views::share_set::Session::provide();

    // After each route change: scroll to the anchor or the top, or on Back and Forward to where
    // the reader left the page, and move focus to <main> so that screen readers announce the new
    // page. `route::page_move` says when the page on screen has only changed its own address.
    Effect::new(move |previous: Option<Route>| {
        let route = current.get();
        let first = previous.is_none();
        let arrival = screen(library.has_books(), views::stat_note::takes_jump());
        let moved = previous
            .as_ref()
            .map_or(Move::New, |shown| page_move(shown, &route, arrival));
        // The page has changed its own address: the frame leaves the scroll and the focus alone.
        let stays = moved == Move::Same;
        let section_jump = moved == Move::Section;
        // Another part or order of the book that is on screen is a new entry of the history. The
        // page goes back to the start of the list when the reader is past it, and focus stays on
        // the control.
        let book_jump = moved == Move::Part;
        route::count_search_steps(first, &route);
        let takes_focus = route.takes_focus();
        let next = route.clone();
        // Back and Forward to an entry that was left earlier return to its scroll offset, also when
        // it is another choice on the page that is on screen.
        let restore = if stays {
            route::stay_at_entry()
        } else {
            route::arrive_at_entry(&route, matches!(previous, Some(Route::Search { .. })))
        };
        // A newer navigation cancels this frame (the route signal bumps the generation when it
        // changes), and a control the reader focused since keeps focus: the frame then scrolls
        // and leaves focus alone (#419).
        let ticket = FocusTicket::take();
        request_animation_frame(move || {
            let verdict = ticket.verdict();
            if verdict == Verdict::Stale {
                return;
            }
            if stays {
                // The focus is the reader's: the page has stayed.
                if let Some(y) = restore {
                    route::restore_offset(y);
                    route::activate_arrival_scroll();
                }
                return;
            }
            let moves_focus = verdict == Verdict::Proceed;
            match (route.anchor(), route.section(), restore) {
                // Back and Forward return to the offset, also when the address names a place
                // (#956).
                (_, _, Some(y)) => route::restore_offset(y),
                (Some(anchor), _, None) => {
                    route::scroll_to_anchor_with(&anchor, section_jump && moves_focus);
                }
                // The page is not in the document yet on a first load: it jumps itself when it
                // has rendered (`EntryView`). The jump moves focus to the section's heading,
                // unless the reader has focused a control since.
                (None, Some(section), None) => route::arrive_at_section(section, moves_focus),
                (None, None, None) if book_jump => book_list::back_to_parts(),
                (None, None, None) => route::open_at_start(),
            }
            // A new entry of a page that stays built starts with the disclosures on screen.
            if section_jump && restore.is_none() {
                route::keep_disclosures();
            }
            route::activate_arrival_scroll();
            let to_main = !first && !takes_focus && !section_jump && !book_jump;
            if !moves_focus {
                return;
            }
            if route::restores_offset() {
                // Between two sections of the page on screen the focus goes with the section. A
                // reload leaves the focus alone as each first load does, but for such a section.
                if !first || route.section().is_some() {
                    route::return_focus(first || section_jump, to_main);
                }
            } else if to_main {
                focus_main();
            }
        });
        next
    });

    let language = crate::ui_language::use_ui_language();
    views::util::effect(move || {
        if let Some((english, german)) = static_title(&current.get()) {
            views::util::set_title(language.get().text(english, german));
        }
    });
    field.install_shortcuts();
    let scroll = window_event_listener(leptos::ev::scroll, |_| route::remember_scroll());
    on_cleanup(move || scroll.remove());
    let header = NodeRef::new();
    let nav = NodeRef::new();
    place_primary_nav(header, nav);

    view! {
        <div class="app" class:on-search=move || matches!(current.get(), Route::Search { .. })>
            <header class="app-header" node_ref=header>
                <a class="brand" href=Route::Home.href()>
                    <span class="brand-mark" aria-hidden="true"></span>
                    <span class="sr-only">{APP_NAME}</span>
                </a>
                <nav class="primary-nav" aria-label=label("Primary", "Hauptnavigation") node_ref=nav>
                    <NavLink label="Home" german="Start" route=Route::Home />
                    <NavLink label="Books" german="Bücher" route=Route::books() />
                    <NavLink label="Tools" german="Werkzeuge" route=Route::Quick />
                    <NavLink label="Settings" german="Einstellungen" route=Route::Settings />
                </nav>
                <HeaderAction />
                <Show when=move || !app.online.get()>
                    <span class="offline-mark">
                        {views::icons::offline()}
                        <span class="offline-text">{label("Offline", "Offline")}</span>
                        <span class="sr-only">{label(". Everything here still works.", ". Alles hier funktioniert weiterhin.")}</span>
                    </span>
                </Show>
                <SearchButton />
            </header>
            <SearchBar />
            <InstallGuide />
            <main id="main" tabindex="-1">
                {(!SINGLE_FILE).then(|| view! { <OfflineSetup /> })}
                {storage_notice()}
                <RouteView />
            </main>
            <footer class="app-footer">
                <p>
                    {label("Cast Iron is an unofficial fan project. It is not published, endorsed, or approved by Paizo Inc. ", "Cast Iron ist ein inoffizielles Fanprojekt. Es wird von Paizo Inc. weder veröffentlicht noch unterstützt oder genehmigt. ")}
                    <a href=Route::Legal.href()>{label("Legal and attribution", "Rechtliches und Quellenangaben")}</a>
                </p>
                <p class="footer-links">
                    <a href="https://github.com/phynics/cast-iron" rel="noopener noreferrer">{label("Source on GitHub", "Quellcode auf GitHub")}</a>
                    " · "
                    <ReportProblem />
                </p>
            </footer>
            {crate::short_view::probe()}
        </div>
    }
}

/// The one footer control. An entry routes to the content issue form; every other page
/// routes to the app form. It is a plain anchor, so GitHub is not contacted until the click.
#[component]
fn ReportProblem() -> impl IntoView {
    let route = use_route();
    let library = use_library();
    let app = use_app();
    let language = crate::ui_language::use_ui_language();
    let link = Memo::new(move |_| {
        let route = route.get();
        let title = match &route {
            Route::Entry { id, .. } => library.stub(id).map(|stub| stub.title.clone()),
            _ => None,
        };
        let active = library.active();
        report::for_route(
            &route,
            title.as_deref(),
            app.app_version.get().as_deref().unwrap_or_default(),
            &active.content_version,
            active.schema_version,
        )
    });
    view! {
        <a
            class="report-problem"
            href=move || link.get().url
            target="_blank"
            rel="noopener noreferrer"
            aria-label=move || match language.get() {
                crate::ui_language::UiLanguage::English => link.get().label,
                crate::ui_language::UiLanguage::German => "Ein Problem melden (öffnet GitHub in einem neuen Tab)".into(),
            }
        >
            {label("Report a problem", "Ein Problem melden")}
        </a>
    }
}

/// What the masthead asks of the loaded library to place a route (#571).
struct Held<'a> {
    /// The library has `books.json`, so an old publication address is a book page.
    book_pages: bool,
    /// True when the library holds the book with this source id.
    holds: &'a dyn Fn(&str) -> bool,
}

/// The tab that holds `current`, or `None` for a page that belongs to none (#571). A tab is the
/// section that holds the route: Books for the Books family, and for an entry or a kind list that
/// names a book the library holds; Tools for worksheets and quick rule links; Settings for Settings,
/// Diagnostics and Legal; Home for everything else that has a tab, including an entry reached
/// without a book, an unavailable entry and a book the library does not hold. Search and Not
/// found highlight none.
fn section_of(current: &Route, held: &Held) -> Option<&'static str> {
    Some(match current {
        Route::Books { .. }
        | Route::BooksSet(_)
        | Route::BookRemoved(_)
        | Route::BooksManage { .. }
        | Route::Book { .. }
        | Route::BookKind { .. }
        | Route::BookChapter { .. } => "Books",
        Route::BrowseSource(_) if held.book_pages => "Books",
        Route::Entry {
            book: Some(book), ..
        }
        | Route::BrowseKind {
            source: Some(book), ..
        } if (held.holds)(book) => "Books",
        Route::BrowseKind { adds: true, .. } => "Tools",
        Route::Home
        | Route::BrowseKind { .. }
        | Route::BrowseSource(_)
        | Route::Spells
        | Route::SpellList { .. }
        | Route::FeatChains { .. }
        | Route::RuleList { .. }
        | Route::Forms { .. }
        | Route::Form { .. }
        | Route::Entry { .. } => "Home",
        Route::Quick
        | Route::QuickReference(_)
        | Route::Spellcasting
        | Route::AttackRoutine
        | Route::Dice
        | Route::FractionalBonuses
        | Route::Encounter => "Tools",
        Route::Settings | Route::About | Route::Diagnostics | Route::Legal => "Settings",
        Route::Search { .. } | Route::NotFound(_) => return None,
    })
}

/// True when `link` is the tab that holds `current`.
fn in_section(link: &Route, current: &Route, held: &Held) -> bool {
    let tab = match link {
        Route::Home => "Home",
        Route::Books { .. } => "Books",
        Route::Quick => "Tools",
        Route::Settings => "Settings",
        _ => return false,
    };
    section_of(current, held) == Some(tab)
}

#[component]
fn NavLink(label: &'static str, german: &'static str, route: Route) -> impl IntoView {
    let current = use_route();
    let library = use_library();
    let href = route.href();
    let nav_label = crate::ui_language::label(label, german);
    view! {
        <a
            class="nav-link"
            href=href
            aria-current=move || {
                let holds = |book: &str| library.source(book).is_some();
                let held = Held {
                    book_pages: library.has_books(),
                    holds: &holds,
                };
                in_section(&route, &current.get(), &held).then_some("page")
            }
        >
            <span class="nav-icon" aria-hidden="true">{views::icons::nav(label)}</span>
            <span class="nav-label">{nav_label}</span>
        </a>
    }
}

/// Titles for screens that do not set their own.
fn static_title(route: &Route) -> Option<(&'static str, &'static str)> {
    match route {
        Route::Settings => Some(("Settings", "Einstellungen")),
        Route::About => Some((views::settings::ABOUT, views::settings::ABOUT_DE)),
        Route::Diagnostics => Some(("Diagnostics", "Diagnose")),
        Route::Legal => Some(("Legal and attribution", "Rechtliches und Quellenangaben")),
        Route::NotFound(_) => Some(("Page not found", "Seite nicht gefunden")),
        _ => None,
    }
}

/// What the browser adds to the comparison of two addresses.
fn screen(book_pages: bool, asked: bool) -> Screen {
    Screen {
        current: route::is_current_arrival(),
        wide: views::util::at_least_64rem().get_untracked(),
        book_pages,
        asked,
        indexed: views::page_index::shows,
        holds: route::has_anchor,
    }
}

#[component]
fn RouteView() -> impl IntoView {
    let current = use_route();
    let library = use_library();
    let has_books = library.has_books();
    let revision = library.selection_revision();
    if has_books {
        // The address follows the page: `#/browse/source/<id>` becomes the book's own address,
        // so the Books tab is the one highlighted (the old route belongs to Home) and the
        // history holds one entry for the page, not a redirect to step back through.
        crate::views::util::effect(move || {
            if let Route::BrowseSource(id) = current.get() {
                replace(&Route::Book {
                    source: id,
                    chapter: None,
                });
            }
        });
    }
    let page = Memo::new(move |previous: Option<&(Route, u64, Option<u32>)>| {
        let shown = previous.map(|(key, _, _)| key);
        let route = page_key(shown, &current.get(), screen(has_books, false));
        // Other screens rebuild their discovery snapshot after a saved selection change.
        let selection = if route.outlives_book_choice() {
            0
        } else {
            revision.get()
        };
        // Two hash changes can skip rendering the intervening page (#846).
        // Keep disclosures only within one visit. replaceState preserves this
        // mark when a toggle updates ?open= without adding a history entry.
        let visit = route
            .is_new_each_visit()
            .then(|| route::mark_current_entry("chainVisit"));
        (route, selection, visit)
    });
    move || match page.get().0 {
        Route::Home => view! { <Home /> }.into_fresh(),
        Route::Search { .. } => view! { <Search /> }.into_any(),
        Route::BrowseKind {
            kind, source, adds, ..
        } => view! { <LiveList kind source adds /> }.into_fresh(),
        Route::BrowseSource(id) => view! { <BrowseSource id /> }.into_fresh(),
        Route::Books { .. } | Route::BookRemoved(_) => view! { <Books /> }.into_fresh(),
        Route::BooksManage { .. } | Route::BooksSet(_) => view! { <ActiveBooks /> }.into_fresh(),
        Route::Book { source, .. } | Route::BookKind { source, .. } => {
            view! { <BookView source /> }.into_fresh()
        }
        Route::BookChapter {
            source,
            chapter,
            anchor,
        } => view! { <ChapterView source chapter anchor=anchor /> }.into_fresh(),
        Route::Spells => view! { <SpellsHub /> }.into_fresh(),
        Route::SpellList { class, .. } => view! { <SpellListView class /> }.into_fresh(),
        Route::FeatChains { .. } => view! { <FeatChains /> }.into_fresh(),
        Route::Forms { spell, .. } => views::forms::page(spell, None).into_fresh(),
        Route::Form { spell, id } => views::forms::page(spell, Some(id)).into_fresh(),
        Route::RuleList { list, .. } => {
            view! { <views::rule_lists::RuleListView list /> }.into_fresh()
        }
        Route::Entry {
            id, anchor, book, ..
        } => view! { <Entry id anchor book /> }.into_fresh(),
        Route::Quick => view! { <Quick /> }.into_fresh(),
        Route::QuickReference(_) => {
            view! { <views::quick_reference::QuickReference /> }.into_fresh()
        }
        Route::Spellcasting => view! { <views::spellcasting::Spellcasting /> }.into_fresh(),
        Route::AttackRoutine => view! { <AttackRoutine /> }.into_fresh(),
        Route::Dice => view! { <views::dice::Dice /> }.into_fresh(),
        Route::FractionalBonuses => {
            view! { <views::fractional_bonuses::FractionalBonuses /> }.into_fresh()
        }
        Route::Encounter => view! { <views::encounter::EncounterBuilder /> }.into_fresh(),
        Route::Settings => view! { <Settings /> }.into_fresh(),
        Route::About => view! { <About /> }.into_fresh(),
        Route::Diagnostics => view! { <Diagnostics /> }.into_fresh(),
        Route::Legal => view! { <Legal /> }.into_fresh(),
        Route::NotFound(_) => view! { <NotFound /> }.into_fresh(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_refresh_replaces_only_the_reader_that_found_itself_stale() {
        assert!(refresh_applies(Some("v1"), "v1", "v2"));
        // A Settings install moved the Reader to another version while the load ran.
        assert!(!refresh_applies(Some("v3"), "v1", "v2"));
        // The load found the version that the Reader already shows.
        assert!(!refresh_applies(Some("v1"), "v1", "v1"));
        // The Reader is no longer on screen.
        assert!(!refresh_applies(None, "v1", "v2"));
    }

    /// The tab of `current` in a library that holds only `core-rulebook`, with book pages.
    fn tab(current: &Route) -> Option<&'static str> {
        tab_in(current, true)
    }

    fn tab_in(current: &Route, book_pages: bool) -> Option<&'static str> {
        let holds = |book: &str| book == "core-rulebook";
        let held = Held {
            book_pages,
            holds: &holds,
        };
        let tabs = [
            ("Home", Route::Home),
            ("Books", Route::books()),
            ("Tools", Route::Quick),
            ("Settings", Route::Settings),
        ];
        let on: Vec<&str> = tabs
            .iter()
            .filter(|(_, link)| in_section(link, current, &held))
            .map(|(name, _)| *name)
            .collect();
        assert!(on.len() <= 1, "{current:?} highlights {on:?}");
        on.first().copied()
    }

    fn entry_of(book: Option<&str>) -> Route {
        match Route::entry(cast_iron_schema::EntryId::parse("ref/rule/bleed").unwrap()) {
            Route::Entry {
                id,
                anchor,
                section,
                arch,
                ..
            } => Route::Entry {
                id,
                anchor,
                book: book.map(str::to_string),
                chain: None,
                section,
                arch,
            },
            other => other,
        }
    }

    #[test]
    fn nav_highlights_the_containing_section() {
        let spell = Route::browse_kind(cast_iron_schema::EntryKind::Spell);
        assert_eq!(tab(&spell), Some("Home"));
        assert_eq!(tab(&Route::Home), Some("Home"));
        for inside in [
            Route::Spells,
            Route::SpellList {
                class: "Wizard".into(),
                level: Some(3),
                facets: Vec::new(),
                name: String::new(),
            },
            Route::feat_chains(),
            Route::rule_list(crate::route::RuleListPage::Rituals),
        ] {
            assert_eq!(tab(&inside), Some("Home"), "{inside:?}");
        }
        for inside in [
            Route::books(),
            Route::books_manage(),
            Route::BooksSet("code".into()),
            Route::BookRemoved("gone".into()),
            Route::Book {
                source: "core-rulebook".into(),
                chapter: Some(cast_iron_schema::books::ContentsRow::Position(vec![1])),
            },
            Route::BookKind {
                source: "core-rulebook".into(),
                kind: cast_iron_schema::EntryKind::Feat,
                name: String::new(),
                sort: Default::default(),
            },
            Route::BookChapter {
                source: "core-rulebook".into(),
                chapter: "combat".into(),
                anchor: None,
            },
        ] {
            assert_eq!(tab(&inside), Some("Books"), "{inside:?}");
        }
    }

    #[test]
    fn a_kind_list_of_a_held_book_highlights_books() {
        let list = |source: &str| {
            Route::browse_kind(cast_iron_schema::EntryKind::Spell)
                .with_source(Some(source.to_string()))
        };
        assert_eq!(tab(&list("core-rulebook")), Some("Books"));
        // A book the library does not hold shows the whole list, under Home.
        assert_eq!(tab(&list("no-such-book")), Some("Home"));
    }

    #[test]
    fn an_old_publication_address_follows_the_book_pages() {
        let old = Route::BrowseSource("core-rulebook".into());
        assert_eq!(tab_in(&old, true), Some("Books"));
        assert_eq!(tab_in(&old, false), Some("Home"));
    }

    #[test]
    fn an_entry_highlights_books_only_for_a_held_book() {
        assert_eq!(tab(&entry_of(Some("core-rulebook"))), Some("Books"));
        assert_eq!(tab(&entry_of(Some("no-such-book"))), Some("Home"));
        assert_eq!(tab(&entry_of(None)), Some("Home"));
    }

    #[test]
    fn settings_pages_and_pages_without_a_tab() {
        for settings in [
            Route::Settings,
            Route::About,
            Route::Diagnostics,
            Route::Legal,
        ] {
            assert_eq!(tab(&settings), Some("Settings"), "{settings:?}");
        }
        // Tools holds the quick rule links and interactive tool pages.
        assert_eq!(tab(&Route::Quick), Some("Tools"));
        let reference = Route::QuickReference(Default::default());
        assert_eq!(tab(&reference), Some("Tools"));
        assert_eq!(tab(&Route::AttackRoutine), Some("Tools"));
        assert_eq!(tab(&Route::Dice), Some("Tools"));
        assert_eq!(tab(&Route::Spellcasting), Some("Tools"));
        assert_eq!(tab(&Route::FractionalBonuses), Some("Tools"));
        assert_eq!(tab(&Route::Encounter), Some("Tools"));
        let adds = Route::encounter_creatures(Vec::new());
        assert_eq!(tab(&adds), Some("Tools"));
        assert_eq!(tab(&adds.with_adds(false)), Some("Home"));
        assert_eq!(tab(&Route::search("fire")), None);
        assert_eq!(tab(&Route::NotFound("#/nowhere".into())), None);
    }
}
