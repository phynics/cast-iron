//! `Verify library` in About and, when files are damaged, their repair.

use super::{act, updates::LIBRARY_NAME};
use crate::app::use_app;
use crate::fmt;
use crate::focus_guard::FocusTicket;
use crate::install::{
    self, UpdateCheck,
    plan::{DamagedFile, Phase, Progress, damage_detail, update_check_message},
};
use crate::library::use_library;
use crate::single_file::SINGLE_FILE;
use crate::ui_language::{UiLanguage, label, use_ui_language, words as ui_words};
use crate::updates::use_updates;
use crate::views::fresh::IntoFresh;
use crate::views::tool::{derive, focus_id, live, memo, on, words};
use crate::views::util::recovery_details;
use leptos::prelude::*;
use leptos::task::spawn_local;

const VERIFY: &str = "library-verify";
/// The name of the row that takes the place of `Verify library`.
const DAMAGED: &str = "library-damaged";

/// What "Verify library" and "Repair library" are doing.
#[derive(Clone)]
enum CheckState {
    Idle,
    Verifying(Progress),
    /// Asking the server whether it still offers the installed library.
    Asking,
    Repairing(Progress),
    Done(CheckResult),
}

#[derive(Clone)]
enum CheckResult {
    Verified(usize, u64),
    Damaged(usize),
    VerifyFailed(install::plan::Failure),
    RepairNeedsUpdate,
    RepairCheckFailed(Option<install::plan::FailureKind>),
    RepairFailed(install::plan::Failure),
    Repaired(usize),
}

impl CheckResult {
    fn text(&self, language: UiLanguage) -> String {
        match self {
            Self::Verified(files, bytes) => {
                let size = fmt::bytes(*bytes);
                match language {
                    UiLanguage::English => format!("Library verified. All {files} files match their checksums ({size})."),
                    UiLanguage::German => format!("Bibliothek geprüft. Alle {files} Dateien stimmen mit ihren Prüfsummen überein ({size})."),
                }
            }
            Self::Damaged(files) => damaged_line(*files, language),
            Self::VerifyFailed(failure) => failure.message(language).into(),
            Self::RepairNeedsUpdate => language.text(REPAIR_NEEDS_UPDATE, "Der Server bietet eine neuere Bibliothek an. Die Dateien lassen sich deshalb nur mit einem Bibliotheksupdate ersetzen.").into(),
            Self::RepairCheckFailed(kind) => {
                let why = kind.map_or_else(
                    || language.text("Another check or download is running. Try again when it ends.", "Eine andere Prüfung oder ein Download läuft. Versuche es danach erneut."),
                    |kind| update_check_message(kind, language),
                );
                repair_error(why, language)
            }
            Self::RepairFailed(failure) => repair_error(failure.message(language), language),
            Self::Repaired(files) => repaired_line(*files, language),
        }
    }
}

fn repair_error(why: &str, language: UiLanguage) -> String {
    let intro = language.text(NOT_REPAIRED, "Die Bibliothek wurde nicht repariert.");
    format!("{intro} {why}")
}

const NOT_REPAIRED: &str = "The library was not repaired.";
const REPAIR_NEEDS_UPDATE: &str = "The server has a newer library now, so these files can’t be downloaded on their own. Update the library to replace them.";

/// The library check and, when files are damaged, their repair. A repair downloads only those
/// files, and only after the reader asks for it. Until then the library stays in use, and the line
/// says that some pages may not open.
pub(super) fn library_check() -> AnyView {
    let app = use_app();
    let language = use_ui_language();
    let updates = use_updates();
    let library = use_library();
    let manifest = library.manifest().clone();
    let state = RwSignal::new(CheckState::Idle);
    let damaged = RwSignal::new(Vec::<DamagedFile>::new());
    // The server offers another version: the repair is an update.
    let replaced = RwSignal::new(false);
    let detail = RwSignal::new(String::new());
    let busy = move || !state.with(|state| matches!(state, CheckState::Idle | CheckState::Done(_)));

    let verify = {
        let library = library.clone();
        move |()| {
            // The row of damaged files takes the place of the button.
            let ticket = FocusTicket::take();
            let manifest = library.manifest().clone();
            damaged.set(Vec::new());
            replaced.set(false);
            detail.set(String::new());
            state.set(CheckState::Verifying(Progress::default()));
            spawn_local(async move {
                let report = move |_: Phase, progress: Progress| {
                    let _ = state.try_set(CheckState::Verifying(progress));
                };
                let result = match install::damaged_files(&manifest, &report).await {
                    Ok(files) if files.is_empty() => {
                        CheckResult::Verified(manifest.files.len(), manifest.total_bytes)
                    }
                    Ok(files) => {
                        let result = CheckResult::Damaged(files.len());
                        let _ = detail.try_set(damage_detail(&files));
                        let _ = damaged.try_set(files);
                        result
                    }
                    Err(failure) => {
                        let _ = detail.try_set(failure.detail.clone());
                        CheckResult::VerifyFailed(failure)
                    }
                };
                let _ = state.try_set(CheckState::Done(result));
                ticket.focus_if_lost(DAMAGED);
            });
        }
    };

    let waits = move || {
        busy() || !app.online.get() || updates.checking.get() || updates.phase.with(Phase::is_busy)
    };
    let repair = move |_| {
        if untrack(waits) {
            return;
        }
        let ticket = FocusTicket::take();
        let manifest = library.manifest().clone();
        let files = damaged.get_untracked();
        state.set(CheckState::Asking);
        spawn_local(async move {
            let stop = |result, more: &str| {
                let _ = detail.try_set(format!("{} {more}", damage_detail(&files)));
                let _ = state.try_set(CheckState::Done(result));
            };
            // The files of a library that was replaced can be gone from the server.
            match updates.check().await {
                Some(Ok(UpdateCheck::UpToDate)) => {}
                Some(Ok(UpdateCheck::Available(_))) => {
                    let _ = replaced.try_set(true);
                    focus_id(DAMAGED);
                    let _ = state.try_set(CheckState::Done(CheckResult::RepairNeedsUpdate));
                    return;
                }
                Some(Err(failure)) => {
                    stop(
                        CheckResult::RepairCheckFailed(Some(failure.kind)),
                        &failure.detail,
                    );
                    return;
                }
                None => {
                    stop(CheckResult::RepairCheckFailed(None), "");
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
                    let _ = state.try_set(CheckState::Done(CheckResult::Repaired(files.len())));
                    ticket.focus_if_lost(VERIFY);
                }
                Err(failure) => {
                    let more = failure.detail.clone();
                    stop(CheckResult::RepairFailed(failure), &more);
                }
            }
        });
    };

    // The row says how much is done, and the status only what is being done: a screen reader would
    // read out every step.
    let running = memo(move || match state.get() {
        CheckState::Verifying(_) => language.get().text("Verifying…", "Wird geprüft…"),
        CheckState::Asking => language.get().text(
            "Checking the library on the server…",
            "Bibliothek auf dem Server wird geprüft…",
        ),
        CheckState::Repairing(_) => language.get().text("Repairing…", "Wird repariert…"),
        CheckState::Idle | CheckState::Done(_) => "",
    });
    let done = memo(move || match state.get() {
        CheckState::Done(result) => result.text(language.get()),
        _ => String::new(),
    });
    let value = derive(move || match state.get() {
        CheckState::Verifying(p) | CheckState::Repairing(p) => {
            format!("{} {}%", running.get(), p.percent())
        }
        _ => String::new(),
    });
    let verify = on(verify);
    // The count is a memo: a check that starts or ends without damage must not draw the button
    // again, because the new one would not have the focus.
    let count = memo(move || damaged.with(Vec::len));
    let row = move || {
        let count = count.get();
        if SINGLE_FILE || count == 0 {
            let note = derive(move || done.get());
            return act(
                VERIFY,
                ui_words("Verify library", "Bibliothek prüfen"),
                note,
                value,
                derive(busy),
                verify,
            );
        }
        let bytes: u64 = damaged.with_untracked(|files| {
            files
                .iter()
                .map(|file| manifest.files[file.index].bytes)
                .sum()
        });
        let button = if replaced.get() {
            view! {
                <button class="btn btn-primary" type="button" on:click=|_| { crate::focus_guard::focus_by_id(LIBRARY_NAME); }>{label("Go to the library update", "Zum Bibliotheksupdate")}</button>
            }
            .into_any()
        } else {
            view! {
                <button class="btn btn-primary" type="button" on:click=repair.clone()
                    aria-disabled=move || waits().then_some("true")>{move || format!("{}, {}", language.get().text("Repair", "Reparieren"), fmt::bytes(bytes))}</button>
            }
            .into_any()
        };
        // The first line says what the check found; a later answer stands in its place.

        let note = move || {
            if !running.get().is_empty() {
                return format!(
                    "{}{}",
                    running.get(),
                    value.get().trim_start_matches(running.get())
                );
            }
            let text = done.get();
            if state.with(|state| matches!(state, CheckState::Done(CheckResult::Damaged(_)))) {
                language
                    .get()
                    .text(
                        "Some pages may not open.",
                        "Einige Seiten lassen sich möglicherweise nicht öffnen.",
                    )
                    .into()
            } else {
                text
            }
        };
        view! {
            <div class="tool-row update-row">
                <span class="tool-row-name">
                    <span id=DAMAGED tabindex="-1">{move || damaged_name(count, language.get())}</span>
                    <small>{note}</small>
                    <small>{move || (!app.online.get()).then_some(language.get().text("Connect to repair the library.", "Stelle eine Verbindung her, um die Bibliothek zu reparieren."))}</small>
                </span>
                {button}
            </div>
        }
        .into_fresh()
    };
    let details = move || {
        let detail = detail.get();
        if detail.is_empty() {
            return ().into_any();
        }
        view! { <div class="tool-row">{recovery_details(detail)}</div> }.into_any()
    };
    let spoken = derive(move || format!("{}{}", running.get(), done.get()));
    view! {
        <div class="library-check" data-testid="library-check">
            {live(row)}
            {live(details)}
            <span class="sr-only" role="status" data-testid="verify-status">{words(spoken)}</span>
        </div>
    }
    .into_fresh()
}

fn damaged_name(files: usize, language: UiLanguage) -> String {
    match (language, files) {
        (UiLanguage::English, 1) => "1 file is damaged".into(),
        (UiLanguage::German, 1) => "1 Datei ist beschädigt".into(),
        (UiLanguage::English, _) => format!("{files} files are damaged"),
        (UiLanguage::German, _) => format!("{files} Dateien sind beschädigt"),
    }
}

fn damaged_line(files: usize, language: UiLanguage) -> String {
    if SINGLE_FILE {
        return language.text("This file is damaged, so some pages may not open. Get it again.", "Diese Datei ist beschädigt. Einige Seiten lassen sich möglicherweise nicht öffnen. Lade die Datei erneut herunter.").into();
    }
    let damaged = damaged_name(files, language);
    let note = language.text(
        "Some pages may not open.",
        "Einige Seiten lassen sich möglicherweise nicht öffnen.",
    );
    format!("{damaged}. {note}")
}

fn repaired_line(files: usize, language: UiLanguage) -> String {
    match (language, files) {
        (UiLanguage::English, 1) => {
            "Library repaired. 1 file was downloaded again and verified.".into()
        }
        (UiLanguage::English, _) => {
            format!("Library repaired. {files} files were downloaded again and verified.")
        }
        (UiLanguage::German, 1) => {
            "Bibliothek repariert. 1 Datei wurde erneut heruntergeladen und geprüft.".into()
        }
        (UiLanguage::German, _) => format!(
            "Bibliothek repariert. {files} Dateien wurden erneut heruntergeladen und geprüft."
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_repair_lines_count_the_files() {
        assert_eq!(
            damaged_line(1, UiLanguage::English),
            "1 file is damaged. Some pages may not open."
        );
        assert_eq!(
            damaged_line(3, UiLanguage::English),
            "3 files are damaged. Some pages may not open."
        );
        assert!(repaired_line(1, UiLanguage::English).contains("1 file was"));
        assert!(repaired_line(3, UiLanguage::English).contains("3 files were"));
    }
}
