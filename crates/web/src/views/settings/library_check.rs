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
    Done(String),
}

const NOT_REPAIRED: &str = "The library was not repaired.";
const REPAIR_NEEDS_UPDATE: &str = "The server has a newer library now, so these files can’t be downloaded on their own. Update the library to replace them.";

/// The library check and, when files are damaged, their repair. A repair downloads only those
/// files, and only after the reader asks for it. Until then the library stays in use, and the line
/// says that some pages may not open.
pub(super) fn library_check() -> AnyView {
    let app = use_app();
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
                let text = match install::damaged_files(&manifest, &report).await {
                    Ok(files) if files.is_empty() => format!(
                        "Library verified. All {} files match their checksums ({}).",
                        manifest.files.len(),
                        fmt::bytes(manifest.total_bytes)
                    ),
                    Ok(files) => {
                        let text = damaged_line(files.len());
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
            let stop = |why: &str, more: &str| {
                let _ = detail.try_set(format!("{} {more}", damage_detail(&files)));
                let _ = state.try_set(CheckState::Done(format!("{NOT_REPAIRED} {why}")));
            };
            // The files of a library that was replaced can be gone from the server.
            match updates.check().await {
                Some(Ok(UpdateCheck::UpToDate)) => {}
                Some(Ok(UpdateCheck::Available(_))) => {
                    let _ = replaced.try_set(true);
                    focus_id(DAMAGED);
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
                    ticket.focus_if_lost(VERIFY);
                }
                Err(failure) => stop(&failure.message, &failure.detail),
            }
        });
    };

    // The row says how much is done, and the status only what is being done: a screen reader would
    // read out every step.
    let running = memo(move || match state.get() {
        CheckState::Verifying(_) => "Verifying…",
        CheckState::Asking => "Checking the library on the server…",
        CheckState::Repairing(_) => "Repairing…",
        CheckState::Idle | CheckState::Done(_) => "",
    });
    let done = memo(move || match state.get() {
        CheckState::Done(text) => text,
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
            return act(VERIFY, "Verify library", note, value, derive(busy), verify);
        }
        let bytes: u64 = damaged.with_untracked(|files| {
            files
                .iter()
                .map(|file| manifest.files[file.index].bytes)
                .sum()
        });
        let button = if replaced.get() {
            view! {
                <button class="btn btn-primary" type="button" on:click=|_| { crate::focus_guard::focus_by_id(LIBRARY_NAME); }>"Go to the library update"</button>
            }
            .into_any()
        } else {
            view! {
                <button class="btn btn-primary" type="button" on:click=repair.clone()
                    aria-disabled=move || waits().then_some("true")>{format!("Repair, {}", fmt::bytes(bytes))}</button>
            }
            .into_any()
        };
        // The first line says what the check found; a later answer stands in its place.
        let found = damaged_line(count);
        let note = move || {
            if !running.get().is_empty() {
                return format!(
                    "{}{}",
                    running.get(),
                    value.get().trim_start_matches(running.get())
                );
            }
            let text = done.get();
            if text == found {
                "Some pages may not open.".into()
            } else {
                text
            }
        };
        view! {
            <div class="tool-row update-row">
                <span class="tool-row-name">
                    <span id=DAMAGED tabindex="-1">{damaged_name(count)}</span>
                    <small>{note}</small>
                    <small>{move || (!app.online.get()).then_some("Connect to repair the library.")}</small>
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

fn damaged_name(files: usize) -> String {
    if files == 1 {
        "1 file is damaged".to_string()
    } else {
        format!("{files} files are damaged")
    }
}

/// What the check says to a screen reader, and in the file, which has no repair.
fn damaged_line(files: usize) -> String {
    if SINGLE_FILE {
        return "This file is damaged, so some pages may not open. Get it again.".to_string();
    }
    format!("{}. Some pages may not open.", damaged_name(files))
}

fn repaired_line(files: usize) -> String {
    if files == 1 {
        "Library repaired. 1 file was downloaded again and verified.".to_string()
    } else {
        format!("Library repaired. {files} files were downloaded again and verified.")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_repair_lines_count_the_files() {
        assert_eq!(
            damaged_line(1),
            "1 file is damaged. Some pages may not open."
        );
        assert_eq!(
            damaged_line(3),
            "3 files are damaged. Some pages may not open."
        );
        assert!(repaired_line(1).contains("1 file was"));
        assert!(repaired_line(3).contains("3 files were"));
    }
}
