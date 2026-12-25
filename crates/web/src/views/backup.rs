//! Backup in Settings: save the reader's data as a file, and restore one after its changes are
//! confirmed. What a file holds and what a restore changes is `crate::backup`, which has the tests.

use crate::app::{AppCtx, use_app};
use crate::backup::{self, Device, Here, Line, MAX_BYTES, Plan, Refusal, Undo};
use crate::density;
use crate::focus_guard::{focus_after_render, focus_by_id};
use crate::js::{self, Saved};
use crate::library::{Library, use_library};
use crate::updates::{UpdateCtx, use_updates};
use crate::views::fresh::IntoFresh;
use crate::views::settings::iso_date;
use crate::{fmt, pwa, route, store, theme};
use leptos::prelude::*;
use leptos::task::spawn_local;
use wasm_bindgen::JsCast;

const HEADING: &str = "backup-question";
const STATUS: &str = "backup-status";
const RESTORE: &str = "backup-restore";

/// What stands below the two buttons.
#[derive(Clone)]
enum Shown {
    /// The last restore with its `Undo`, while there is one.
    Last,
    /// What the last press did.
    Status(String),
    Error(String),
    /// The changes of a file that waits for an answer.
    Question(Box<Question>),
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
    /// Runs one job at a time. What it returns stands below the buttons then.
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
        self.run(async move {
            let shown = match read_file(&file).await {
                Err(message) => Shown::Error(message),
                Ok(backup) => {
                    // Without the aliases a star keeps its old id, which every page still resolves.
                    let _ = library.ensure_aliases().await;
                    match store::backup_device().await {
                        Err(error) => Shown::Error(format!("Nothing was changed. {error}")),
                        Ok(device) => {
                            let plan = plan_for(&library, &backup, &device);
                            Shown::Question(Box::new(Question {
                                backup,
                                plan,
                                again: false,
                            }))
                        }
                    }
                }
            };
            if matches!(shown, Shown::Question(_)) {
                focus_after_render(HEADING.into());
            }
            Some(shown)
        });
    }

    fn close(self) {
        self.shown.set(Shown::Last);
        focus_by_id(RESTORE);
    }

    fn restore(self, question: Question) {
        let panel = self.clone();
        self.run(async move {
            let Question { backup, plan, .. } = question;
            let planned = |device: &Device| plan_for(&panel.library, &backup, device);
            Some(match store::restore(&planned, &plan).await {
                Err(error) => Shown::Error(format!("Nothing was changed. {error}")),
                Ok(Err(plan)) => {
                    focus_after_render(HEADING.into());
                    let again = true;
                    Shown::Question(Box::new(Question {
                        backup,
                        plan,
                        again,
                    }))
                }
                Ok(Ok(undo)) => {
                    panel.app.restored.set(Some(undo));
                    panel.follow().await;
                    focus_after_render(STATUS.into());
                    Shown::Last
                }
            })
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
                    focus_after_render(STATUS.into());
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

fn question_view(panel: Panel, question: Question) -> AnyView {
    let Question { backup, plan, .. } = &question;
    let is_empty = plan.lines.is_empty();
    let title = match is_empty {
        true => "Nothing to restore",
        false => "Restore this backup?",
    };
    let saved = fmt::day_month_year(&backup.date).map(|date| format!("Saved {date}."));
    let note = match (is_empty, question.again) {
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
    let rows = plan.lines.iter().cloned().map(|Line { label, text }| {
        view! { <div><dt>{label}</dt><dd>{text}</dd></div> }
    });
    let rows = rows.collect_view();
    let line = |text: Option<String>| text.map(|text| view! { <p class="muted">{text}</p> });
    let close = panel.clone();
    let restore = (!is_empty).then(|| {
        view! {
            <button type="button" class="btn btn-primary"
                on:click=move |_| panel.clone().restore(question.clone())>"Restore"</button>
        }
    });
    view! {
        <section class="share-confirm" aria-labelledby=HEADING>
            <h3 id=HEADING tabindex="-1">{title}</h3>
            {line(saved)}
            {line(note.map(String::from))}
            <dl class="facts" data-testid="backup-changes">{rows}</dl>
            {line(left_out)}
            <div class="share-actions">
                {restore}
                <button type="button" class="btn" on:click=move |_| close.clone().close()>
                    {if is_empty { "Close" } else { "Cancel" }}
                </button>
            </div>
        </section>
    }
    .into_fresh()
}

#[component]
pub fn Backup() -> impl IntoView {
    let app = use_app();
    let panel = Panel {
        app,
        library: use_library(),
        updates: use_updates(),
        shown: RwSignal::new(Shown::Last),
        busy: RwSignal::new(false),
    };
    let file = NodeRef::<leptos::html::Input>::new();
    let (save, open, undo, view) = (panel.clone(), panel.clone(), panel.clone(), panel.clone());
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
    let busy = panel.busy;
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
    view! {
        <section class="settings-section" aria-labelledby="set-backup">
            <h2 id="set-backup">"Backup"</h2>
            <div class="share-actions">
                <button type="button" class="btn" aria-disabled=move || busy.get().then_some("true")
                    on:click=move |_| save.clone().save()>"Save a backup"</button>
                <button type="button" class="btn" id=RESTORE aria-disabled=move || busy.get().then_some("true")
                    on:click=move |_| {
                        if let Some(input) = file.get_untracked() {
                            input.click();
                        }
                    }>"Restore a backup"</button>
                <input type="file" hidden accept=".json,application/json" aria-label="Backup file"
                    node_ref=file on:change=chosen />
            </div>
            <p class="undo-line share-status" role="status" id=STATUS tabindex="-1"
                class:has-status=move || !status().is_empty()>
                {status}
                {undo}
            </p>
            {move || match shown.get() {
                Shown::Last | Shown::Status(_) => ().into_any(),
                Shown::Error(message) => view! { <p class="error" role="alert">{message}</p> }.into_any(),
                Shown::Question(question) => question_view(view.clone(), *question),
            }}
        </section>
    }
}
