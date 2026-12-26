//! The application shell: boot, theme, service worker, offline state, and the Reader frame.

use crate::content_cache;
use crate::density::{self, Density};
use crate::fmt;
use crate::focus_guard::{FocusTicket, Verdict, focus_main};
use crate::install;
use crate::js;
use crate::library::{Library, use_library};
use crate::pwa::InstallCtx;
use crate::report;
use crate::route::{self, Route, provide_route, replace, use_route};
use crate::single_file::{APP_NAME, SINGLE_FILE, storage_notice};
use crate::store::{self, ActiveLibrary};
use crate::theme::{self, Theme};
use crate::views::fresh::IntoFresh as _;
use crate::views::{
    self,
    active_books::ActiveBooks,
    attack_routine::{AttackRoutine, Session as AttackRoutineSession},
    book::{BookView, ChapterView, same_book},
    book_list,
    browse::{Books, BrowseKind, BrowseSource},
    categories::filters_in_place,
    chains::FeatChains,
    diagnostics::Diagnostics,
    entry::Entry,
    header_action::{HeaderAction, InstallGuide},
    home::Home,
    installer::{InstallNotice, InstallerScreen, OtherTabScreen},
    legal::Legal,
    live_list::{self, LiveList},
    not_found::NotFound,
    quick::Quick,
    quick_search::{QuickSearch, QuickSearchButton, QuickSearchLayer},
    recent::{self, Recent},
    search::Search,
    settings::{About, Settings},
    spells::{self, SpellListView, SpellsHub},
};
use cast_iron_schema::{NotesSince, notes_since};
use leptos::prelude::*;
use leptos::task::spawn_local;

/// What the app is showing, from boot onward.
#[derive(Clone)]
pub enum Boot {
    Starting,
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
    /// Recently viewed entries. The entry screen records a visit here; Quick search shows them.
    pub recents: RwSignal<Vec<Recent>>,
    pub app_check: RwSignal<AppCheck>,
    /// A newer app shell is installed and waiting for the user to reload.
    pub shell_update: RwSignal<Option<ShellUpdate>>,
    /// Whether an app update waits is known: it was there when the app started, or it was not.
    pub shell_asked: RwSignal<bool>,
    /// A library update just finished. The Reader that opens on the new library takes this.
    pub library_updated: RwSignal<bool>,
    /// The app version and shell hash that the controlling service worker reports, once it
    /// answers. The report link reads it; Settings asks the same worker.
    pub app_version: RwSignal<Option<String>>,
    pub online: RwSignal<bool>,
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
async fn boot_check() -> Boot {
    #[cfg(feature = "single-file")]
    if SINGLE_FILE {
        return crate::single_file::boot().await;
    }
    match store::active_library().await {
        // A browser without IndexedDB at all gets the install screen's reason (#1048).
        Err(_) if !js::browser_features().indexed_db => Boot::Install { notice: None },
        Err(error) => Boot::Fatal(error.to_string()),
        Ok(None) => {
            if store::pending_install().await.ok().flatten().is_none() {
                return Boot::Install { notice: None };
            }
            // The marker means a download that stopped, or one that another tab is still running.
            let text = match js::install_lock_held().await {
                Some(true) => return Boot::OtherTab,
                Some(false) => "An earlier download did not finish.",
                None => "An earlier download did not finish, or another tab is still downloading.",
            };
            Boot::Install {
                notice: Some(InstallNotice { text, detail: None }),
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
        app_version: RwSignal::new(None),
        online: RwSignal::new(online),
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
        }
        app.boot.set(boot);
    });

    view! {
        <a class="skip-link" href="#main" on:click=skip_to_main>"Skip to content"</a>
        {move || match app.boot.get() {
            Boot::Starting => view! {
                <div class="app app-loading" role="status">"Loading Cast Iron…"</div>
            }.into_any(),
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
                <h1>{STORAGE_HEADING}</h1>
                <p class="error" role="alert">{STORAGE_WHAT}</p>
                <p>{STORAGE_NEXT}</p>
                <div class="actions">
                    <button class="btn btn-primary" on:click=|_| {
                        if let Some(window) = web_sys::window() {
                            let _ = window.location().reload();
                        }
                    }>"Try again"</button>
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
            <h1>{RECOVERY_HEADING}</h1>
            <p class="error" role="alert">{RECOVERY_WHAT}</p>
            <p>{RECOVERY_NEXT}</p>
            <div class="actions">
                <button class="btn btn-primary" aria-disabled=move || busy.get().then_some("true") on:click=move |_| {
                    if busy.get_untracked() { return; }
                    busy.set(true);
                    app.activate(retry.clone());
                }>"Try again"</button>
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
                }>"Reset book choices"</button>
            </div>
            {move || failure.get().then(|| view! { <p class="error" role="alert">{RECOVERY_RESET_FAILED}</p> })}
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

/// The frame around every screen once a library is ready.
#[component]
fn Reader(library: Library) -> impl IntoView {
    let updates = crate::updates::UpdateCtx::provide(library.active().clone());
    crate::reading_place::install(library.version());
    follow_book_choice(library.clone());
    provide_context(library);
    provide_context(updates);
    let app = use_app();
    let current = use_route();
    let quick = QuickSearch::provide();
    views::spellcasting::Session::provide();
    AttackRoutineSession::provide();
    views::fractional_bonuses::Session::provide();
    views::encounter::Session::provide();
    views::race_cart::Session::provide();

    // After each route change: scroll to the anchor or the top, or on Back and Forward to where
    // the reader left the page, and move focus to <main> so that screen readers announce the new
    // page. Search edits its own route while the user types, so a change from one search route to
    // another leaves scroll and focus alone.
    Effect::new(move |previous: Option<Route>| {
        let route = current.get();
        let first = previous.is_none();
        // Typing in the find field of a book page edits this history entry, which changes nothing
        // the reader should be moved for.
        let in_book = previous.as_ref().is_some_and(|p| same_book(p, &route));
        let within_search = matches!(
            (&previous, &route),
            (Some(Route::Search { .. }), Route::Search { .. })
        ) || (in_book && route::is_current_arrival())
            // Choosing a school edits the schools in the URL of the spell list that is on screen.
            || previous.as_ref().is_some_and(|p| spells::same_spell_list(p, &route))
            // So does a choice or a name on a kind list that filters in place (#919).
            || previous.as_ref().is_some_and(|p| live_list::same_list(p, &route))
            // And on a list of rules (#1168).
            || matches!(
                (&previous, &route),
                (Some(Route::RuleList { list: a, .. }), Route::RuleList { list: b, .. }) if a == b
            )
            // A disclosure edits this history entry. A new visit to the same
            // page still needs its own scroll and focus arrival.
            || (matches!(
                (&previous, &route),
                (Some(Route::FeatChains { .. }), Route::FeatChains { .. })
            ) && route::is_current_arrival())
            // So does opening a rule or a group of Quick reference.
            || (matches!(
                (&previous, &route),
                (Some(Route::QuickReference(_)), Route::QuickReference(_))
            ) && route::is_current_arrival())
            // Typing in the Find a book field of Books or Manage books edits `?q=` of the page.
            || previous.as_ref().is_some_and(|p| views::book_find::same_page(p, &route))
            // So does opening a group of Manage books beside the groups.
            || previous.as_ref().is_some_and(|p| views::active_books::opens_beside(p, &route))
            // So does choosing an archetype filter on the class page that is on screen.
            || previous.as_ref().is_some_and(|p| p.only_arch_differs(&route))
            // So does choosing a group or a filter in the Options section (#739).
            || previous.as_ref().is_some_and(|p| p.only_options_differ(&route))
            // So does narrowing the alternate traits of a race (#1104).
            || previous.as_ref().is_some_and(|p| p.only_race_differs(&route));
        // A burst can leave us at the same address on a different history entry (#778).
        // That entry gets its own arrival, including its own Back/Forward offset.
        let within_search =
            within_search && (previous.as_ref() != Some(&route) || route::is_current_arrival());
        // A jump to another section or feature of the entry page that is on screen, also from an
        // `?a=` address. The page scrolls, and focus moves to the heading of the place, not to
        // <main>.
        let section_jump = previous.as_ref().is_some_and(|p| {
            p.is_section_jump(&route)
                || p.anchor_jump(&route).is_some_and(|anchor| {
                    views::stat_note::takes_jump()
                        || views::page_index::shows(anchor)
                        || (p.same_chapter(&route) && route::has_anchor(anchor))
                })
        });
        // Another part or order of the book that is on screen is a new entry of the history. The
        // page goes back to the start of the list when the reader is past it, and focus stays on
        // the control.
        let book_jump = in_book && !within_search;
        // The Search screen focuses its own box, so the frame leaves focus alone there.
        let to_search = matches!(route, Route::Search { .. });
        if let Some(title) = static_title(&route) {
            views::util::set_title(title);
        }
        let next = route.clone();
        // Back and Forward to an entry that was left earlier return to its scroll offset, also when
        // it is another choice on the page that is on screen.
        let restore = if within_search {
            route::stay_at_entry()
        } else {
            route::arrive_at_entry(&route)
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
            if within_search {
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
            let to_main = !first && !to_search && !section_jump && !book_jump;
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

    views::search::install_slash_shortcut(quick);
    let scroll = window_event_listener(leptos::ev::scroll, |_| route::remember_scroll());
    on_cleanup(move || scroll.remove());

    view! {
        <div class="app">
            <header class="app-header">
                <a class="brand" href=Route::Home.href()>
                    <span class="brand-mark" aria-hidden="true"></span>
                    <span class="sr-only">{APP_NAME}</span>
                </a>
                <nav aria-label="Primary">
                    <NavLink label="Home" route=Route::Home />
                    <NavLink label="Books" route=Route::books() />
                    <NavLink label="Tools" route=Route::Quick />
                    <NavLink label="Settings" route=Route::Settings />
                </nav>
                <HeaderAction />
                <Show when=move || !app.online.get()>
                    <span class="offline-mark">
                        {views::icons::offline()}
                        <span class="offline-text">"Offline"</span>
                        <span class="sr-only">". Everything here still works."</span>
                    </span>
                </Show>
                <QuickSearchButton />
            </header>
            <InstallGuide />
            <QuickSearchLayer />
            <main id="main" tabindex="-1">
                {storage_notice()}
                <RouteView />
            </main>
            <footer class="app-footer">
                <p>
                    "Cast Iron is an unofficial fan project. It is not published, endorsed, or approved by Paizo Inc. "
                    <a href=Route::Legal.href()>"Legal and attribution"</a>
                </p>
                <p class="footer-links">
                    <a href="https://github.com/phynics/cast-iron" rel="noopener noreferrer">"Source on GitHub"</a>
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
            aria-label=move || link.get().label
        >
            "Report a problem"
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
fn NavLink(label: &'static str, route: Route) -> impl IntoView {
    let current = use_route();
    let library = use_library();
    let href = route.href();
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
            <span class="nav-label">{label}</span>
        </a>
    }
}

/// Titles for screens that do not set their own.
fn static_title(route: &Route) -> Option<&'static str> {
    match route {
        Route::Settings => Some("Settings"),
        Route::About => Some(views::settings::ABOUT),
        Route::Diagnostics => Some("Diagnostics"),
        Route::Legal => Some("Legal and attribution"),
        Route::NotFound(_) => Some("Page not found"),
        _ => None,
    }
}

#[component]
fn RouteView() -> impl IntoView {
    let current = use_route();
    // The Search screen reads and edits its own route, so edits must not rebuild it.
    // So does a book page: the open part, the order and the find text are its own state.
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
        let wanted = current.get();
        let route = match wanted.clone() {
            Route::Search { .. } => Route::search(""),
            Route::Book { source, .. } | Route::BookKind { source, .. } => Route::Book {
                source,
                chapter: None,
            },
            // An old link to a publication is its book page when the library has book order.
            Route::BrowseSource(id) if has_books => Route::Book {
                source: id,
                chapter: None,
            },
            // A share link is Manage books with a question on top. Clearing the code after the
            // reader answers must not rebuild the page, which would drop the Undo line it just
            // wrote.
            Route::BooksSet(_) | Route::BooksManage { .. } => Route::books_manage(),
            // The find text of Books and Manage books is the page's own state: it reads the text
            // from the route and must not be rebuilt for a keystroke, which would drop the focus
            // in the field. The removed-book line is the same page, so a search clears it without
            // a rebuild.
            Route::Books { .. } | Route::BookRemoved(_) => Route::books(),
            // The schools of a spell list are the list's own state: it reads them from the route
            // and must not be rebuilt for a choice, which would close its open menu.
            Route::SpellList { class, level, .. } => Route::spell_list(class, level),
            // So are the letter, the choices and the name of a kind list that filters in place.
            Route::BrowseKind {
                kind, source, adds, ..
            } if filters_in_place(kind) => live_list::page_key(kind, source, adds),
            Route::RuleList { list, .. } => Route::rule_list(list),
            // The open chain of the feat chains page is the page's own state: opening a head
            // writes it into the URL, and that must not rebuild the page and close the rest.
            Route::FeatChains { .. } => Route::feat_chains(),
            // So are the group and the open rule of Quick reference.
            Route::QuickReference(_) => Route::QuickReference(Default::default()),
            // The section of a class page is a place on the page that is already on screen: a
            // jump scrolls it and must not rebuild it, which would drop open disclosures. The page
            // reads its section from the route itself. A section chosen from an `?a=` address
            // clears the anchor; the page that shows that entry keeps its key, so the clear is not
            // a rebuild either. Nor is a move to a heading that the index of the page names.
            Route::Entry {
                id, anchor, book, ..
            } => {
                let kept = previous.and_then(|(shown, _, _)| match shown {
                    Route::Entry {
                        id: shown_id,
                        anchor: shown_anchor,
                        book: shown_book,
                        ..
                    } if *shown_id == id
                        && *shown_book == book
                        && anchor.as_deref().is_none_or(views::page_index::shows) =>
                    {
                        Some(shown_anchor.clone())
                    }
                    _ => None,
                });
                Route::Entry {
                    id,
                    anchor: kept.unwrap_or(anchor),
                    book,
                    section: None,
                    arch: Default::default(),
                }
            }
            // Nor is a move to another place of the chapter on screen, which draws its text in parts.
            Route::BookChapter { ref anchor, .. } => match previous {
                Some((shown, _, _))
                    if shown.same_chapter(&wanted)
                        && anchor.as_deref().is_none_or(route::has_anchor) =>
                {
                    shown.clone()
                }
                _ => wanted,
            },
            other => other,
        };
        // Keep Books mounted so toggles preserve disclosure, focus, and scroll state.
        // Other screens rebuild their discovery snapshot after a saved selection change.
        // Manage books and a book page write the selection themselves, so they stay mounted too:
        // a rebuild after each toggle would drop focus and the scroll position.
        // Settings restores a backup, and its answer and `Undo` stand on the page.
        let selection = if matches!(
            route,
            Route::Books { .. }
                | Route::BooksSet(_)
                | Route::BookRemoved(_)
                | Route::BooksManage { .. }
                | Route::Book { .. }
                | Route::BookChapter { .. }
                | Route::Settings
        ) {
            0
        } else {
            revision.get()
        };
        // Two hash changes can skip rendering the intervening page (#846).
        // Keep disclosures only within one visit. replaceState preserves this
        // mark when a toggle updates ?open= without adding a history entry.
        let chain_visit = matches!(route, Route::FeatChains { .. })
            .then(|| route::mark_current_entry("chainVisit"));
        (route, selection, chain_visit)
    });
    move || match page.get().0 {
        Route::Home => view! { <Home /> }.into_fresh(),
        Route::Search { .. } => view! { <Search /> }.into_any(),
        Route::BrowseKind {
            kind, source, adds, ..
        } if filters_in_place(kind) => view! { <LiveList kind source adds /> }.into_fresh(),
        Route::BrowseKind {
            kind,
            group,
            facets,
            source,
            ..
        } => view! { <BrowseKind kind letter=group facets=facets source=source /> }.into_fresh(),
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
        Route::SpellList { class, level, .. } => {
            view! { <SpellListView class level /> }.into_fresh()
        }
        Route::FeatChains { .. } => view! { <FeatChains /> }.into_fresh(),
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

/// Used by Settings to leave no doubt which version of the check ran.
pub use install::UpdateCheck;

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
                schools: Vec::new(),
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
