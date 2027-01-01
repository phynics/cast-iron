//! The rows of an app update and of a library update that wait, each with the button that applies
//! it. They stand in the first box of Settings, and in About below the check that finds them.

use super::{act, close_button};
use crate::app::{AppCheck, AppCtx, use_app};
use crate::fmt;
use crate::install::plan::{Failure, FailureKind, Phase};
use crate::js;
use crate::library::use_library;
use crate::ui_language::{UiLanguage, label, use_ui_language, words as ui_words};
use crate::updates::{Answer, Day, LibraryUpdate, Standing, UpdateCtx, use_updates};
use crate::views::fresh::IntoFresh;
use crate::views::release_notes;
use crate::views::tool::{Row, Sheet, Sheets, derive, focus_id, live, memo, on, words};
use crate::views::util::recovery_details;
use cast_iron_schema::{NotesSince, notes_since};
use leptos::prelude::*;
use leptos::task::spawn_local;
use wasm_bindgen::JsValue;

/// The name of the library row. It stands while its buttons come and go, so it takes the focus of
/// a button that goes away with its press.
pub(super) const LIBRARY_NAME: &str = "update-library";

const APP_FAILED: &str =
    "Couldn’t check for an app update. Reload this page while online and try again.";
const APP_TIMED_OUT: &str = "The app check is taking longer than expected. Try Check now again. If it stalls, quit and reopen your browser.";

/// Whether a press would do nothing now. The buttons that wait for this stay `aria-disabled`:
/// `disabled` would drop the focus of a reader who has just pressed one (#983).
fn is_checking(app: AppCtx, updates: UpdateCtx) -> bool {
    updates.checking.get()
        || updates.phase.with(Phase::is_busy)
        || matches!(
            app.app_check.get(),
            AppCheck::Checking | AppCheck::Reloading
        )
}

fn cannot_check(app: AppCtx, updates: UpdateCtx) -> bool {
    !app.online.get() || is_checking(app, updates)
}

/// Checks the library and the app.
fn check_both(app: AppCtx, updates: UpdateCtx) {
    updates.check_now(false);
    let app_check = app.app_check;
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
}

/// What the app may say about its updates now.
pub(super) fn standing(app: AppCtx, updates: UpdateCtx) -> Standing {
    let day = |checked: f64| {
        let now = js::now_ms();
        let date = |ms: f64| super::iso_date(ms);
        // The clock of the device names the days, so a change of the hour can move this by one.
        Day::of(&date(checked), &date(now), &date(now - 86_400_000.0))
    };
    let answer = match updates.answer.get() {
        // The library is, and the app is not.
        Answer::UpToDate if app.shell_update.with(Option::is_some) => Answer::Available,
        answer => answer,
    };
    Standing::new(
        answer,
        matches!(app.app_check.get(), AppCheck::Failed | AppCheck::TimedOut),
        is_checking(app, updates),
        app.online.get(),
        updates.last_checked.get().map(day),
    )
}

/// Why the last check failed.
fn why_failed(app: AppCtx, updates: UpdateCtx, language: UiLanguage) -> String {
    let library = match updates.answer.get() {
        Answer::Failed((en, de)) => language.text(en, de),
        _ => "",
    };
    let app = match app.app_check.get() {
        AppCheck::Failed => language.text(APP_FAILED, "Die Suche nach einem App-Update ist fehlgeschlagen. Lade diese Seite online neu und versuche es erneut."),
        AppCheck::TimedOut => language.text(APP_TIMED_OUT, "Die Suche nach einem App-Update dauert länger als erwartet. Prüfe erneut. Falls die Suche hängen bleibt, schließe den Browser und öffne ihn erneut."),
        _ => "",
    };
    let gap = if library.is_empty() || app.is_empty() {
        ""
    } else {
        " "
    };
    format!("{library}{gap}{app}")
}

/// `Check now`, with what the last check said.
pub(super) fn check_row() -> AnyView {
    let (app, updates) = (use_app(), use_updates());
    let language = use_ui_language();
    let state = memo(move || standing(app, updates).long(language.get()));
    let why = memo(move || match standing(app, updates) {
        Standing::Failed => why_failed(app, updates, language.get()),
        _ => String::new(),
    });
    let row = act(
        "check-now",
        ui_words("Check now", "Jetzt prüfen"),
        derive(move || why.get()),
        derive(move || state.get()),
        derive(move || cannot_check(app, updates)),
        on(move |()| check_both(app, updates)),
    );
    let spoken = move || match why.get() {
        why if why.is_empty() => state.get(),
        why => format!("{}. {why}", state.get()),
    };
    view! {
        {row}
        <p class="sr-only" role="status" data-testid="update-status">{spoken}</p>
    }
    .into_fresh()
}

/// Whether an update waits.
pub(super) fn waits() -> Signal<bool> {
    let (app, updates) = (use_app(), use_updates());
    derive(move || {
        app.shell_update.with(Option::is_some) || updates.library_update.with(Option::is_some)
    })
}

/// The rows of what waits. `has_check` is whether `Check now` stands beside them.
pub(super) fn waiting_rows(sheets: Sheets, has_check: bool) -> AnyView {
    let (app, updates) = (use_app(), use_updates());
    // The header's "Updated" has done its work once the reader has seen this.
    on_cleanup(move || {
        let _ = updates.updated.try_set(false);
    });
    let has_app = memo(move || app.shell_update.with(Option::is_some));
    let has_library = memo(move || updates.library_update.with(Option::is_some));
    view! {
        {live(move || if has_app.get() { app_rows(app, updates, sheets) } else { ().into_any() })}
        {live(move || if has_library.get() { library_rows(app, updates, sheets, has_check) } else { ().into_any() })}
    }
    .into_any()
}

/// The row that opens what an update changes.
fn notes_row(sheets: Sheets, since: NotesSince, row: &'static str) -> AnyView {
    if since.releases.is_empty() {
        return ().into_any();
    }
    let language = use_ui_language();
    let notes = since.clone();
    let title = derive(move || {
        release_notes::waiting_summary(&notes, row, language.get()).unwrap_or_default()
    });
    let open = on(move |opener| {
        let since = since.clone();
        let view = move || {
            let notes = release_notes::waiting(since.clone());
            let body = view! { <div class="sheet-notes">{notes}</div> }.into_any();
            sheets.frame(words(title), close_button(sheets), vec![body], Vec::new())
        };
        sheets.open(Sheet::new(view), opener);
    });
    Row::open(title, open).view()
}

/// `1.5.0 is ready.` and what else the label of an app update says.
fn app_words(from: Option<&str>, label: &str, language: UiLanguage) -> (String, String) {
    let (version, rest) = match label.split_once(" · ") {
        Some((version, rest)) => (version, rest),
        // A worker of v1.0.0 or older names its build alone.
        None if label.starts_with(|c: char| c.is_ascii_digit()) => (label, ""),
        None => (language.text("An update", "Ein Update"), label),
    };
    let rest = from.map_or_else(
        || rest.to_string(),
        |from| match language {
            UiLanguage::English => format!("You have {from}."),
            UiLanguage::German => format!("Installiert ist {from}."),
        },
    );
    let phrase = language.text("is ready.", "ist verfügbar.");
    (format!("{version} {phrase}"), rest)
}

fn app_rows(app: AppCtx, updates: UpdateCtx, sheets: Sheets) -> AnyView {
    let app_check = app.app_check;
    let language = use_ui_language();
    let update = memo(move || app.shell_update.get());
    let line = move || {
        let update = update.get()?;
        let (ready, rest) = app_words(update.from.as_deref(), &update.label, language.get());
        Some(view! { <b>{ready}</b>" "{rest} })
    };
    let reloading = move || updates.checking.get() || app_check.get() == AppCheck::Reloading;
    let state = move || {
        match app_check.get() {
        AppCheck::Reloading => language.get().text("Waiting for the new app to take over…", "Die neue App-Version wird gestartet…"),
        AppCheck::ReloadDelayed => {
            language.get().text("The app hasn’t reloaded yet. Try Reload app again or quit and reopen your browser.", "Die App wurde noch nicht neu geladen. Lade sie erneut oder schließe den Browser und öffne ihn wieder.")
        }
        _ => "",
    }
    };
    let warning = move || {
        (updates.phase.with(Phase::is_busy)).then_some(
            language.get().text("Reloading interrupts the download. Resume in Settings after the app reopens.", "Das Neuladen unterbricht den Download. Setze ihn nach dem Neustart in den Einstellungen fort."),
        )
    };
    let reload = move |_| {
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
    };
    view! {
        <div class="tool-row update-row" data-testid="app-update">
            <span class="tool-row-name">
                <span>{label("App", "App")}</span>
                <small>{line}</small>
                <small role="status" data-testid="app-check-status">{state}</small>
                <small>{warning}</small>
            </span>
            <button class="btn btn-primary" type="button" on:click=reload
                aria-disabled=move || reloading().then_some("true")>{label("Reload app", "App neu laden")}</button>
        </div>
        {live(move || update.get().map_or_else(|| ().into_any(), |update| notes_row(sheets, update.notes, "app")))}
    }
    .into_fresh()
}

/// The version that a library update brings.
fn library_name(found: &LibraryUpdate) -> String {
    found.tag.clone().unwrap_or_else(|| {
        // Without a tag the label starts with the hash.
        let name = found.label.split(" · ").next().unwrap_or_default();
        name.to_string()
    })
}

/// What the button of the library row does.
#[derive(Clone, PartialEq)]
enum Offer {
    Resume,
    /// Only the name of the version is known, from an earlier session.
    Check,
    Download,
    Running,
    Failed(Failure),
}

impl Offer {
    fn of(found: Option<&LibraryUpdate>, phase: &Phase) -> Self {
        match (found, phase) {
            (_, phase) if phase.is_busy() => Self::Running,
            (Some(found), _) if found.paused.is_some() => Self::Resume,
            (Some(found), _) if found.manifest.is_none() => Self::Check,
            (_, Phase::Failed(failure)) => Self::Failed(failure.clone()),
            (_, Phase::Done) => Self::Running,
            _ => Self::Download,
        }
    }
}

fn library_rows(app: AppCtx, updates: UpdateCtx, sheets: Sheets, has_check: bool) -> AnyView {
    let library = use_library();
    let language = use_ui_language();
    let tag = library.manifest().corpus_tag.clone();
    let (phase, progress) = (updates.phase, updates.progress);
    let found = memo(move || updates.library_update.get());
    let offer =
        memo(move || found.with(|found| phase.with(|phase| Offer::of(found.as_ref(), phase))));
    let name =
        memo(move || found.with(|found| found.as_ref().map(library_name).unwrap_or_default()));

    let size = move || {
        let bytes = found.with(|found| found.as_ref().map_or(0, |found| found.bytes));
        (bytes > 0).then(|| fmt::bytes(bytes))
    };
    let line = move || match offer.get() {
        Offer::Running => {
            let text = match phase.get() {
                Phase::Downloading => match language.get() {
                    UiLanguage::English => format!("Downloading {}", name.get()),
                    UiLanguage::German => format!("{} wird heruntergeladen", name.get()),
                },
                phase => phase.label(language.get()).to_string(),
            };
            text.into_any()
        }
        Offer::Resume => {
            let paused = found.with(|found| {
                let paused = found.as_ref().and_then(|found| found.paused);
                paused.map(|paused| paused.label(language.get()))
            });
            view! { <b data-testid="update-paused">{paused}</b>" "{size()} }.into_any()
        }
        _ => view! { <b>{name.get()}{label(" is ready.", " ist verfügbar.")}</b>" "{size()} }
            .into_any(),
    };
    let same_rules = move || {
        found.with(|found| {
            let found = found.as_ref()?;
            let since = notes_since(&found.notes, tag.as_deref());
            release_notes::same_rules(&since, tag.as_deref(), found.tag.as_deref(), language.get())
        })
    };
    let note = move || match (offer.get(), updates.answer.get()) {
        (Offer::Running, _) => "",
        (Offer::Resume, _) if !app.online.get() => language.get().text(
            "Connect to resume.",
            "Stelle eine Verbindung her, um fortzufahren.",
        ),
        (_, _) if !app.online.get() => language.get().text(
            "Connect to download.",
            "Stelle eine Verbindung her, um den Download zu starten.",
        ),
        (_, Answer::Different) => language.get().text(
            "This is another version than the one that was paused.",
            "Diese Version unterscheidet sich von der Version im pausierten Download.",
        ),
        // `Check now` says it where it stands.
        (_, Answer::Failed(why)) if !has_check => language.get().text(why.0, why.1),
        (Offer::Check, _) if has_check => language.get().text(
            "Check now to download it.",
            "Prüfe jetzt erneut, um den Download zu starten.",
        ),
        _ => "",
    };
    // What a screen reader announces: the phase, and the percentage only in tens, so a download
    // of many files says about ten things, not one per progress tick (#12).
    let announce = memo(move || match phase.get() {
        Phase::Downloading => match progress.get().percent() / 10 * 10 {
            0 => Phase::Downloading.label(language.get()).to_string(),
            // The last bytes still have to verify, so 100% waits for the next phase.
            tens => format!(
                "{}: {}%",
                Phase::Downloading.label(language.get()),
                tens.min(90)
            ),
        },
        Phase::Checking | Phase::Offer | Phase::Failed(_) => String::new(),
        other => other.label(language.get()).to_string(),
    });
    let button = move |text: (&'static str, &'static str),
                       spoken: Option<(&'static str, &'static str)>,
                       press: Callback<()>| {
        let off = move || cannot_check(app, updates);
        let press = move |_| {
            if untrack(off) {
                return;
            }
            // The press takes the button away.
            focus_id(LIBRARY_NAME);
            press.run(());
        };
        view! {
            <button class="btn" class:btn-primary=move || app.shell_update.with(Option::is_none) type="button"
                aria-label=move || spoken.map(|(en, de)| language.get().text(en, de)) aria-disabled=move || off().then_some("true") on:click=press>{label(text.0, text.1)}</button>
        }
        .into_fresh()
    };
    let start = on(move |()| {
        let manifest = found.with_untracked(|found| found.as_ref()?.manifest.clone());
        if let Some(manifest) = manifest {
            crate::updates::start_download(app, phase, progress, manifest);
        }
    });
    let check = on(move |()| check_both(app, updates));
    let resume = on(move |()| updates.check_now(true));
    let action = move || {
        match offer.get() {
        Offer::Running => view! {
            <span class="tool-row-value">{move || {
                let progress = progress.get();
                fmt::bytes_of(progress.bytes_done, progress.bytes_total)
            }}</span>
            <progress max="100" prop:value=move || f64::from(progress.get().percent()) aria-label=label("Download progress", "Downloadfortschritt")></progress>
        }
        .into_any(),
        Offer::Resume => button(("Resume", "Fortsetzen"), None, resume),
        Offer::Download => button(("Download", "Herunterladen"), Some(("Download library update", "Bibliotheksupdate herunterladen")), start),
        Offer::Check if has_check => ().into_any(),
        Offer::Check => button(("Check now", "Jetzt prüfen"), None, check),
        Offer::Failed(failure) => {
            // A list of files that this app cannot use has to be read again.
            let button = if failure.kind == FailureKind::Schema {
                button(("Check again", "Erneut prüfen"), None, check)
            } else {
                button(("Retry", "Erneut versuchen"), None, start)
            };
            let error = NodeRef::<leptos::html::Div>::new();
            crate::views::util::effect(move || {
                if let Some(error) = error.get() {
                    let _ = error.focus();
                }
            });
            let keeps = failure.keeps_files();
            let detail = failure.detail.clone();
            view! {
                {button}
                <div class="update-error" tabindex="-1" node_ref=error>
                    <p class="error" role="alert">{move || failure.message(language.get()).to_owned()}</p>
                    {keeps.then(|| view! {
                        <p>{label("Files that were verified are kept, so a retry continues where it stopped.", "Geprüfte Dateien bleiben erhalten. Der Download wird an der Stelle fortgesetzt, an der er unterbrochen wurde.")}</p>
                    })}
                    {(!detail.is_empty()).then(|| recovery_details(detail))}
                </div>
            }
            .into_any()
        }
    }
    };
    let since_tag = library.manifest().corpus_tag.clone();
    let notes = move || {
        let found = found.get().filter(|_| offer.get() != Offer::Running);
        let since = found.map(|found| notes_since(&found.notes, since_tag.as_deref()));
        since.map_or_else(
            || ().into_any(),
            |since| notes_row(sheets, since, "library"),
        )
    };
    view! {
        <div class="tool-row update-row" data-testid="library-update">
            <span class="tool-row-name">
                <span id=LIBRARY_NAME tabindex="-1">{label("Rules library", "Regelbibliothek")}</span>
                <small data-testid="install-status">{line}</small>
                <small>{same_rules}</small>
                <small>{note}</small>
            </span>
            {live(action)}
            <span class="sr-only" role="status" data-testid="install-announce">{words(derive(move || announce.get()))}</span>
        </div>
        {live(notes)}
    }
    .into_fresh()
}

/// The day of a time, as the clock of this device has it: `2026-12-25`.
pub(crate) fn iso_date(ms: f64) -> String {
    let date = js_sys::Date::new(&JsValue::from_f64(ms));
    format!(
        "{:04}-{:02}-{:02}",
        date.get_full_year(),
        date.get_month() + 1,
        date.get_date()
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_app_row_names_the_new_version_and_the_installed_one() {
        let says = |from, label| {
            let (ready, rest) = app_words(from, label, UiLanguage::English);
            format!("{ready} {rest}")
        };
        assert_eq!(
            says(Some("1.4.0"), "1.5.0 · Released 26 Dec 2026"),
            "1.5.0 is ready. You have 1.4.0."
        );
        // The same version, built again.
        assert_eq!(
            says(None, "1.5.0 · Released 26 Dec 2026 (941cbfc6…)"),
            "1.5.0 is ready. Released 26 Dec 2026 (941cbfc6…)"
        );
        assert_eq!(
            says(None, "Released 26 Dec 2026 (941cbfc6…)"),
            "An update is ready. Released 26 Dec 2026 (941cbfc6…)"
        );
    }
}
