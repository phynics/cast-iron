//! Your data in Settings: save the reader's data as a file, and restore one after its changes are
//! confirmed in a sheet. What a file holds and what a restore changes is `crate::backup`, which has the tests.

use crate::app::{AppCtx, use_app};
use crate::backup::{self, Device, Here, Line, MAX_BYTES, Plan, Refusal, Undo};
use crate::density;
use crate::js::{self, Saved};
use crate::library::{Library, use_library};
use crate::single_file::SINGLE_FILE;
use crate::updates::{UpdateCtx, use_updates};
use crate::views::saved_searches::BACKUP_NOTE;
use crate::views::settings::{act, close_button, data_section, iso_date};
use crate::views::tool::{Close, Sheet, Sheets, button, derive, focus_id, live, on, rows};
use crate::{fmt, pwa, route, store, theme};
use leptos::prelude::*;
use leptos::task::spawn_local;
use wasm_bindgen::JsCast;

const STATUS: &str = "backup-status";
const RESTORE: &str = "backup-restore";

const FILE_NOTE: &str =
    "This browser can forget your stars, books and tools when the file is moved or renamed.";

/// What stands below the two rows.
#[derive(Clone)]
enum Shown {
    /// The last restore with its `Undo`, while there is one.
    Last,
    /// What the last press did.
    Status(String),
    Error(String),
}

#[derive(Clone)]
struct Question {
    backup: backup::Backup,
    plan: Plan,
    /// The data changed after the list was shown.
    again: bool,
}

#[derive(Clone)]
struct Panel {
    app: AppCtx,
    library: Library,
    updates: UpdateCtx,
    shown: RwSignal<Shown>,
    /// The changes of a file that waits for an answer, in the sheet.
    question: RwSignal<Option<Question>>,
    sheets: Sheets,
    busy: RwSignal<bool>,
}

/// The changes that a file makes here.
fn plan_for(library: &Library, backup: &backup::Backup, device: &Device) -> Plan {
    backup::plan(
        backup,
        device,
        &here(library, &|id| library.canonical_target(id), &|id| {
            library.stub(id).map(|stub| stub.kind)
        }),
    )
}

fn here<'a>(
    library: &'a Library,
    canonical: &'a dyn Fn(&cast_iron_schema::EntryId) -> cast_iron_schema::EntryId,
    kind: &'a dyn Fn(&cast_iron_schema::EntryId) -> Option<cast_iron_schema::EntryKind>,
) -> Here<'a> {
    let books = library.sources().iter().map(|source| source.id.as_str());
    Here {
        books: books.collect(),
        canonical,
        kind,
    }
}

impl Panel {
    /// Runs one job at a time. What it returns stands below the rows then.
    fn run(self, job: impl Future<Output = Option<Shown>> + 'static) {
        if self.busy.get_untracked() {
            return;
        }
        self.busy.set(true);
        spawn_local(async move {
            let shown = job.await;
            // The reader can have left Settings by then.
            self.busy.try_set(false);
            if let Some(shown) = shown {
                self.shown.try_set(shown);
            }
        });
    }

    fn save(self) {
        self.shown.set(Shown::Last);
        let library = self.library.clone();
        self.run(async move {
            let device = match store::backup_device().await {
                Ok(device) => device,
                Err(error) => {
                    return Some(Shown::Error(format!("The backup was not saved. {error}")));
                }
            };
            let date = iso_date(js::now_ms());
            let here = here(&library, &|id| id.clone(), &|_| None);
            let text = backup::write(&device, &here, env!("CARGO_PKG_VERSION"), &date);
            let name = backup::file_name(&date);
            Some(match js::save_file(&name, &text, pwa::detect_ios()).await {
                Ok(Saved::Downloaded) => Shown::Status(format!("Saved as {name}.")),
                Ok(Saved::Shared) => Shown::Status("Backup saved.".into()),
                Ok(Saved::Stopped) => Shown::Status("The backup was not saved.".into()),
                Err(error) => Shown::Error(format!("The backup was not saved. {error}")),
            })
        });
    }

    fn open(self, file: web_sys::File) {
        self.shown.set(Shown::Last);
        let library = self.library.clone();
        self.clone().run(async move {
            let shown = match read_file(&file).await {
                Err(message) => Shown::Error(message),
                Ok(backup) => {
                    // Without the aliases a star keeps its old id, which every page still resolves.
                    let _ = library.ensure_aliases().await;
                    match store::backup_device().await {
                        Err(error) => Shown::Error(format!("Nothing was changed. {error}")),
                        Ok(device) => {
                            let plan = plan_for(&library, &backup, &device);
                            self.ask(Question {
                                backup,
                                plan,
                                again: false,
                            });
                            return None;
                        }
                    }
                }
            };
            Some(shown)
        });
    }

    fn ask(self, question: Question) {
        // The reader can have left Settings by then.
        if self.question.try_set(Some(question)).is_some() {
            return;
        }
        let (panel, sheets) = (self.clone(), self.sheets);
        let row = document().get_element_by_id(RESTORE);
        let row = row.and_then(|row| row.dyn_into::<web_sys::HtmlElement>().ok());
        sheets.open(Sheet::new(move || question_view(panel.clone())).asks(), row);
    }

    /// Closes the sheet, and the focus goes to what the answer did.
    fn answered(&self) {
        self.sheets.close_all(Close::Done);
        // The sheet gives the focus to the row that opened it in the same frame, before this.
        request_animation_frame(|| {
            focus_id(STATUS);
        });
    }

    fn restore(self) {
        let Some(Question { backup, plan, .. }) = self.question.get_untracked() else {
            return;
        };
        let panel = self.clone();
        self.run(async move {
            let planned = |device: &Device| plan_for(&panel.library, &backup, device);
            match store::restore(&planned, &plan).await {
                Err(error) => {
                    panel.sheets.close_all(Close::Done);
                    Some(Shown::Error(format!("Nothing was changed. {error}")))
                }
                Ok(Err(plan)) => {
                    let again = true;
                    panel.question.try_set(Some(Question {
                        backup,
                        plan,
                        again,
                    }));
                    panel.sheets.to_top();
                    None
                }
                Ok(Ok(undo)) => {
                    panel.app.restored.set(Some(undo));
                    panel.follow().await;
                    panel.answered();
                    Some(Shown::Last)
                }
            }
        });
    }

    fn undo(self, undo: Undo) {
        let panel = self.clone();
        self.run(async move {
            Some(match store::undo_restore(&undo).await {
                Err(error) => Shown::Error(format!("Nothing was changed. {error}")),
                Ok(stay) => {
                    panel.app.restored.set(None);
                    panel.follow().await;
                    request_animation_frame(|| {
                        focus_id(STATUS);
                    });
                    Shown::Status(match stay.is_empty() {
                        true => "Your earlier data is back.".into(),
                        false => format!(
                            "Your earlier data is back. Changed since, so it stays: {}.",
                            stay.join(", ")
                        ),
                    })
                }
            })
        });
    }

    /// Shows what the store now holds, here and in the other open tabs. Those hear of the theme and the
    /// row density through `localStorage`. They read the books and the tools again when the reader comes
    /// back to them, as this tab does with the tools and the stars when their page opens.
    async fn follow(&self) {
        self.app.theme.set(theme::load().await);
        let density = density::load().await;
        self.app.density.set(density);
        density::set(density).await;
        (self.updates).show_auto(store::auto_update_check_enabled().await.ok());
        self.library.refresh_selection(route::hold_place).await;
    }
}

async fn read_file(file: &web_sys::File) -> Result<backup::Backup, String> {
    if file.size() > MAX_BYTES as f64 {
        return Err(Refusal::TooLarge.message().into());
    }
    let text = wasm_bindgen_futures::JsFuture::from(file.text())
        .await
        .map_err(|_| "This file can’t be read. Nothing was changed.")?;
    backup::read(&text.as_string().unwrap_or_default()).map_err(|error| error.message().into())
}

fn question_view(panel: Panel) -> AnyView {
    let (question, sheets) = (panel.question, panel.sheets);
    let is_empty = move || {
        question.with(|question| (question.as_ref()).is_none_or(|q| q.plan.lines.is_empty()))
    };
    let title = move || match is_empty() {
        true => "Nothing to restore",
        false => "Restore this backup?",
    };
    let body = move || {
        let Some(Question {
            backup,
            plan,
            again,
        }) = question.get()
        else {
            return ().into_any();
        };
        let note = match (plan.lines.is_empty(), again) {
            (true, _) => Some("Everything in this file is already here."),
            (_, true) => Some("Your data has changed meanwhile. This is the new list."),
            _ => None,
        };
        let left_out = (!plan.left_out.is_empty()).then(|| {
            format!(
                "Left out, because this version of Cast Iron can’t read it: {}.",
                plan.left_out.join(", ")
            )
        });
        let saved = fmt::day_month_year(&backup.date).map(|date| Line {
            label: "Saved".into(),
            text: date,
        });
        let facts = saved.into_iter().chain(plan.lines);
        let facts = facts.map(|Line { label, text }| {
            view! { <div><dt>{label}</dt><dd>{text}</dd></div> }
        });
        view! {
            {note.map(|note| view! { <p>{note}</p> })}
            <dl class="sheet-facts" data-testid="backup-changes">{facts.collect_view()}</dl>
            {left_out.map(|text| view! { <p class="muted">{text}</p> })}
        }
        .into_any()
    };
    let restore = panel.clone();
    let foot = move || {
        let close = on(move |_| sheets.close(Close::Done));
        if is_empty() {
            return button("btn", "Close", close);
        }
        let (busy, restore) = (panel.busy, restore.clone());
        view! {
            {button("btn", "Cancel", close)}
            <button type="button" class="btn btn-primary tool-sheet-end"
                aria-disabled=move || busy.get().then_some("true")
                on:click=move |_| restore.clone().restore()>"Restore"</button>
        }
        .into_any()
    };
    sheets.frame(
        title.into_any(),
        close_button(sheets),
        vec![live(body)],
        vec![live(foot)],
    )
}

#[component]
pub fn Backup(sheets: Sheets) -> impl IntoView {
    let app = use_app();
    let panel = Panel {
        app,
        library: use_library(),
        updates: use_updates(),
        shown: RwSignal::new(Shown::Last),
        question: RwSignal::new(None),
        sheets,
        busy: RwSignal::new(false),
    };
    let file = NodeRef::<leptos::html::Input>::new();
    let (save, open, undo) = (panel.clone(), panel.clone(), panel.clone());
    let chosen = move |_| {
        let Some(input) = file.get_untracked() else {
            return;
        };
        let input: &web_sys::HtmlInputElement = input.unchecked_ref();
        let chosen = input.files().and_then(|files| files.get(0));
        // The same file can be chosen again.
        input.set_value("");
        if let Some(chosen) = chosen {
            open.clone().open(chosen);
        }
    };
    let shown = panel.shown;
    // It stays while the reader looks at the result on other pages.
    let last =
        move || (app.restored.get()).filter(|_| shown.with(|shown| matches!(shown, Shown::Last)));
    let status = move || match shown.get() {
        Shown::Status(text) => text,
        _ if last().is_some() => "Backup restored.".into(),
        _ => String::new(),
    };
    let undo = move || {
        let last = last()?;
        let undo = undo.clone();
        Some(view! {
            <button type="button" class="text-btn" on:click=move |_| undo.clone().undo(last.clone())>"Undo"</button>
        })
    };
    let busy = derive(move || panel.busy.get());
    let none = derive(String::new);
    let note = derive(|| {
        if SINGLE_FILE {
            format!("{FILE_NOTE} {BACKUP_NOTE}")
        } else {
            BACKUP_NOTE.to_string()
        }
    });
    let pick = on(move |()| {
        if let Some(input) = file.get_untracked() {
            input.click();
        }
    });
    let save = on(move |()| save.clone().save());
    let list = rows(vec![
        act("backup-save", "Save a backup", note, none, busy, save),
        act(RESTORE, "Restore a backup", none, none, busy, pick),
    ]);
    data_section(
        view! {
            {list}
            <input type="file" hidden accept=".json,application/json" aria-label="Backup file"
                node_ref=file on:change=chosen />
            <p class="undo-line share-status" role="status" id=STATUS tabindex="-1"
                class:has-status=move || !status().is_empty()>
                {status}
                {undo}
            </p>
            {move || match shown.get() {
                Shown::Last | Shown::Status(_) => ().into_any(),
                Shown::Error(message) => view! { <p class="error" role="alert">{message}</p> }.into_any(),
            }}
        }
        .into_any(),
    )
}
