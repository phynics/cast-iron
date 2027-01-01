//! Settings (#1165): what a reader sets or does. The versions, the check for updates and what the
//! device keeps are in About, which the first row opens. An update that waits takes the place of
//! that row, with the button that applies it.

mod about;
mod library_check;
#[cfg(not(feature = "single-file"))]
mod rules_language;
mod updates;

pub use about::About;
pub(super) use updates::iso_date;

use crate::app::use_app;
use crate::density::{self, Density};
use crate::library::use_library;
use crate::report;
use crate::route::{self, Route};
use crate::single_file::{APP_NAME, SINGLE_FILE, storage_off};
use crate::theme::{self, Theme};
use crate::ui_language::{LanguageChoice, UiLanguage, label, use_ui_language, words as ui_words};
use crate::updates::use_updates;
use crate::views::backup::Backup;
use crate::views::fresh::IntoFresh;
use crate::views::icons;
use crate::views::tool::{
    Close, Row, Sheets, Words, derive, memo, on, rows, segments_noted, words,
};
use leptos::prelude::*;
use leptos::task::spawn_local;
use wasm_bindgen::JsCast;

pub const ABOUT: &str = if SINGLE_FILE {
    "About Prepared Cast Iron"
} else {
    "About Cast Iron"
};

pub const ABOUT_DE: &str = if SINGLE_FILE {
    "Über Prepared Cast Iron"
} else {
    "Über Cast Iron"
};

/// The title of the page, which takes the focus when what opened a sheet has gone.
const TITLE: &str = "settings-title";

/// How long Settings waits for the update rows before it shows without them.
const LATEST_MS: u32 = 1000;

/// Opens Settings on its first box, without reloading the app. A header action must not apply an
/// update by surprise; it brings the reader to the controls that do.
pub fn open_updates() {
    // On Settings already, the route does not change, so the screen is not rebuilt and nothing
    // would move. Scroll and focus here instead.
    if Route::parse(&route::current_hash()) == Route::Settings {
        focus_updates();
        return;
    }
    route::navigate_hash(route::settings_updates_href());
}

/// Brings the first box into view and moves focus to it.
fn focus_updates() {
    let Some(section) = document().get_element_by_id(route::UPDATES_SECTION_ID) else {
        return;
    };
    section.scroll_into_view();
    if let Ok(section) = section.dyn_into::<web_sys::HtmlElement>() {
        let _ = section.focus();
    }
}

#[component]
pub fn Settings() -> impl IntoView {
    let app = use_app();
    let updates = use_updates();
    let sheets = Sheets::new(TITLE, on(|()| {}));

    // An update that waits has more rows than the row of the version. What this device knows about
    // one is read within a few frames of a start, and the page shows after it: nothing moves under
    // a finger (#666).
    let has_answers = move || updates.known.get() && app.shell_asked.get();
    let ready = RwSignal::new(untrack(has_answers));
    crate::views::util::effect(move || {
        if has_answers() {
            ready.set(true);
        }
    });
    if !ready.get_untracked() {
        spawn_local(async move {
            crate::js::sleep(LATEST_MS).await;
            ready.try_set(true);
        });
    }

    // The header's update action asks for the first box. The Reader's route effect scrolls to the
    // top and focuses <main> one animation frame later, so wait two frames to land on the box
    // instead.
    crate::views::util::effect(move || {
        if ready.get() && route::wants_updates_section(&route::current_hash()) {
            request_animation_frame(|| request_animation_frame(focus_updates));
        }
    });

    let data = (!storage_off()).then(|| view! { <Backup sheets /> });
    // The conversion is retried on the next load, so this is a notice, not an error.
    let pending = use_library().migration_refused().then(|| {
        view! {
            <p class="notice" role="status" data-testid="migration-notice">
                {label("Saved items will be converted when storage is available.", "Gespeicherte Einträge werden konvertiert, sobald Speicher verfügbar ist.")}
            </p>
        }
    });
    view! {
        <div class="wide settings-page" class:is-asking=move || !ready.get()>
            <h1 id=TITLE tabindex="-1">{label("Settings", "Einstellungen")}</h1>
            <section class="settings-first" id=route::UPDATES_SECTION_ID tabindex="-1" aria-label=label("Version and updates", "Version und Updates")>
                {first_rows(sheets)}
            </section>
            <div class="settings-columns">
                <div>{section("set-reading", ui_words("Reading", "Lesen"), reading_rows())}</div>
                <div>{data}{pending}{section("set-help", ui_words("Help", "Hilfe"), help_rows())}</div>
            </div>
            {sheets.dialog(|| false)}
        </div>
    }
}

/// The version of the app with its update state, or what waits.
fn first_rows(sheets: Sheets) -> AnyView {
    let about = Route::About.href();
    if SINGLE_FILE {
        let row = Row::link(APP_NAME, about).value(env!("CARGO_PKG_VERSION"));
        return rows(vec![row.view()]);
    }
    let (app, updates) = (use_app(), use_updates());
    let waits = updates::waits();
    let language = use_ui_language();
    let state = memo(move || updates::standing(app, updates).short(language.get()));
    let name = derive(move || {
        if waits.get() {
            language.get().text(ABOUT, ABOUT_DE)
        } else {
            APP_NAME
        }
        .to_string()
    });
    let value = derive(move || {
        if waits.get() {
            String::new()
        } else {
            state.get()
        }
    });
    rows(vec![
        updates::waiting_rows(sheets, false),
        Row::link(name, about).value(value).view(),
    ])
}

fn reading_rows() -> AnyView {
    let app = use_app();
    let theme = derive(move || place(&Theme::ALL, app.theme.get()));
    let set_theme = on(move |at: usize| {
        let choice = Theme::ALL[at];
        app.theme.set(choice);
        spawn_local(theme::set(choice));
    });
    let density = derive(move || place(&Density::ALL, app.density.get()));
    let set_density = on(move |at: usize| {
        let choice = Density::ALL[at];
        app.density.set(choice);
        spawn_local(density::set(choice));
    });
    let library = use_library();
    let revision = library.selection_revision();
    let ui = use_ui_language();
    let books = derive(move || {
        revision.get();
        let sources = library.sources();
        let active = (sources.iter()).filter(|source| library.book_active(&source.id));
        format!(
            "{} {} {}",
            active.count(),
            ui.get().text("of", "von"),
            sources.len()
        )
    });
    let themes = Theme::ALL.map(|theme| {
        ui_words(
            theme.label(),
            match theme {
                Theme::System => "System",
                Theme::Light => "Hell",
                Theme::Dark => "Dunkel",
            },
        )
    });
    let densities = Density::ALL.map(|density| {
        ui_words(
            density.label(),
            match density {
                Density::Compact => "Kompakt",
                Density::Expanded => "Ausführlich",
            },
        )
    });
    #[cfg(not(feature = "single-file"))]
    let language = view! { <rules_language::RulesLanguageSettings /> }.into_any();
    #[cfg(feature = "single-file")]
    let language = ().into_any();
    rows(vec![
        segments_noted(
            ui_words("Theme", "Farbschema"),
            "",
            true,
            &themes,
            theme,
            set_theme,
        ),
        segments_noted(
            ui_words("Spell rows", "Zauberzeilen"),
            "",
            true,
            &densities,
            density,
            set_density,
        ),
        view! { <LanguageChoice /> }.into_any(),
        language,
        Row::link(ui_words("Books", "Bücher"), Route::books_manage().href())
            .value(books)
            .view(),
    ])
}

fn place<T: PartialEq>(all: &[T], chosen: T) -> usize {
    all.iter()
        .position(|choice| *choice == chosen)
        .unwrap_or_default()
}

fn help_rows() -> AnyView {
    let app = use_app();
    let library = use_library();
    // The same link as the footer's, for this page.
    let report = Memo::new(move |_| {
        let active = library.active();
        report::for_route(
            &Route::Settings,
            None,
            app.app_version.get().as_deref().unwrap_or_default(),
            &active.content_version,
            active.schema_version,
        )
    });
    let href = derive(move || report.get().url);
    let language = use_ui_language();
    let label = derive(move || match language.get() {
        UiLanguage::English => report.get().label,
        UiLanguage::German => "Ein Problem melden (öffnet GitHub in einem neuen Tab)".into(),
    });
    rows(vec![
        outside(
            ui_words("Report a problem", "Ein Problem melden"),
            "",
            href.into(),
            Some(label),
        ),
        Row::link(
            ui_words("Legal and attribution", "Rechtliches und Quellenangaben"),
            Route::Legal.href(),
        )
        .view(),
    ])
}

/// A box of rows under its name.
fn section(id: &'static str, title: impl Into<Words>, content: AnyView) -> AnyView {
    view! {
        <section class="settings-section" aria-labelledby=id>
            <h2 id=id>{words(title)}</h2>
            {content}
        </section>
    }
    .into_fresh()
}

/// The rows of a reader's data, for `Backup`.
pub(super) fn data_section(content: AnyView) -> AnyView {
    section("set-backup", ui_words("Your data", "Deine Daten"), content)
}

/// The way to the page above, at the top.
pub(super) fn way_back(to: Route, name: impl Into<Words>) -> AnyView {
    view! {
        <p class="way-back"><a href=to.href()>{icons::chevron_right("way-back-icon")}{words(name)}</a></p>
    }
    .into_fresh()
}

/// A row that leaves the app. `label` replaces the words that a screen reader gets.
fn outside(
    name: impl Into<Words>,
    note: impl Into<Words>,
    href: Words,
    accessible_name: Option<Signal<String>>,
) -> AnyView {
    let href = move || match &href {
        Words::Fixed(href) => href.clone(),
        Words::Live(href) => href.get(),
    };
    let opens = accessible_name
        .is_none()
        .then(|| view! { <span class="sr-only">{label(" (opens in a new tab)", " (öffnet in einem neuen Tab)")}</span> });
    view! {
        <a class="tool-row" href=href target="_blank" rel="noopener noreferrer"
            aria-label=move || accessible_name.map(|name| name.get())>
            <span class="tool-row-name">{words(name)}<small>{words(note)}</small></span>
            {opens}
            <span class="tool-row-chevron">{icons::external_link()}</span>
        </a>
    }
    .into_fresh()
}

/// A row that does something at once, with a note below its name and a value at its end. While
/// `busy` it keeps the focus and ignores a press (#983).
pub(super) fn act(
    id: &'static str,
    name: impl Into<Words>,
    note: Signal<String>,
    value: Signal<String>,
    busy: Signal<bool>,
    press: Callback<()>,
) -> AnyView {
    let (note_id, value_id) = (format!("{id}-note"), format!("{id}-value"));
    let described = format!("{value_id} {note_id}");
    let named = format!("{id}-name");
    let spoken = named.clone();
    view! {
        <button type="button" class="tool-row" id=id aria-labelledby=spoken
            aria-describedby=described
            aria-disabled=move || busy.get().then_some("true")
            on:click=move |_| {
                if !busy.get_untracked() {
                    press.run(());
                }
            }>
            <span class="tool-row-name"><span id=named data-calls="">{words(name)}</span><small id=note_id>{words(note)}</small></span>
            <span class="tool-row-value" id=value_id>{words(value)}</span>
        </button>
    }
    .into_fresh()
}

/// The cross at the head of a sheet.
pub(super) fn close_button(sheets: Sheets) -> AnyView {
    view! {
        <button type="button" class="sheet-close" aria-label=label("Close", "Schließen") on:click=move |_| sheets.close(Close::Done)>
            {icons::close()}
        </button>
    }
    .into_fresh()
}
