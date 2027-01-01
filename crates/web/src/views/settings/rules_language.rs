use crate::app::{AppCtx, Boot, use_app};
use crate::focus_guard::focus_main;
use crate::library::{Library, use_library};
use crate::rules_language::{Candidate, Pack, RulesLanguage, SaveError, use_rules_language};
use leptos::ev::Event;
use leptos::{prelude::*, task::spawn_local};
use send_wrapper::SendWrapper;
use web_sys::{HtmlInputElement, HtmlSelectElement};

fn language_name(locale: &str) -> &str {
    if locale == "de" { "Deutsch" } else { locale }
}

fn details(pack: &Pack) -> impl IntoView + use<> {
    let name = language_name(&pack.source.locale);
    let revision = &pack.source.revision;
    let bytes = pack.stored_bytes;
    let coverage = &pack.manifest.coverage;
    let summary = format!("{name} · revision {revision} · {bytes} bytes");
    let usable = format!(
        "{} of {} English entries have usable translations.",
        coverage.translated_entries, coverage.english_entries
    );
    let provisional = pack.manifest.provisional_coverage.as_ref().map(|coverage| {
        let count = coverage.translated_entries;
        let entries = if count == 1 { "entry" } else { "entries" };
        format!("{count} {entries} available for provisional preview.")
    });
    let notices: Vec<_> = pack
        .source
        .notices
        .iter()
        .map(|(notice, text)| {
            let origins: Vec<_> = pack
                .origins
                .get(notice)
                .into_iter()
                .flatten()
                .map(|origin| {
                    let line = format!(
                        "{} · source revision {} · {}",
                        origin.edition, origin.revision, origin.rights
                    );
                    view! { <li>{line}</li> }
                })
                .collect();
            view! {
                <p class="rules-language-notice">{text.clone()}</p>
                {(!origins.is_empty()).then(|| view! { <ul>{origins}</ul> })}
            }
        })
        .collect();
    view! {
        <p>{summary}</p>
        <p>{usable}</p>
        {provisional.map(|summary| view! { <p>{summary}</p> })}
        <details>
            <summary>"Source and notices"</summary>
            {notices}
        </details>
    }
}

const CHOOSE_AGAIN: &str =
    "The English library changed in another tab. Choose the pack files again.";

#[derive(Clone, Copy)]
struct Panel {
    app: AppCtx,
    language: RulesLanguage,
    library: StoredValue<Library>,
    pending: RwSignal<Option<SendWrapper<Candidate>>>,
    busy: RwSignal<bool>,
    status: RwSignal<&'static str>,
    error: RwSignal<Option<String>>,
}

impl Panel {
    fn select_files(self, event: Event) {
        if self.busy.get_untracked() || !self.language.snapshot().ready {
            return;
        }
        let input = event_target::<HtmlInputElement>(&event);
        let Some(files) = input.files().filter(|files| files.length() != 0) else {
            return;
        };
        let files = (0..files.length())
            .filter_map(|index| files.item(index))
            .collect();
        input.set_value("");
        self.pending.set(None);
        self.error.set(None);
        self.status.set("Verifying pack files…");
        self.busy.set(true);
        let library = self.library.get_value();
        spawn_local(async move {
            match Candidate::from_selection(&library, files).await {
                Ok(candidate) => {
                    self.pending.try_set(Some(SendWrapper::new(candidate)));
                    self.status
                        .try_set("Pack verified. Review it before saving.");
                }
                Err(error) => {
                    self.status.try_set("");
                    self.error
                        .try_set(Some(format!("Couldn’t verify pack: {error}")));
                }
            }
            self.busy.try_set(false);
        });
    }

    fn save(self, candidate: Option<Candidate>, selected: bool, preview: bool, done: &'static str) {
        if self.busy.get_untracked() || !self.language.snapshot().ready {
            return;
        }
        self.busy.set(true);
        self.error.set(None);
        self.status.set("Saving rules language…");
        let library = self.library.get_value();
        spawn_local(async move {
            match self
                .language
                .save(library.clone(), candidate, selected, preview)
                .await
            {
                Ok(()) => {
                    self.pending.try_set(None);
                    self.status.try_set(done);
                }
                Err(SaveError::Other(error)) => {
                    self.status.try_set("");
                    self.error
                        .try_set(Some(format!("Couldn’t save rules language: {error}")));
                }
                Err(SaveError::LibraryChanged(current)) => {
                    self.pending.try_set(None);
                    if let Some(current) = current
                        && let Ok(reader) = Library::load(&current).await
                        && crate::store::active_library().await.is_ok_and(|latest| latest.as_ref() == Some(&current))
                        && self.app.boot.with_untracked(|boot| {
                            matches!(boot, Boot::Ready(shown) if shown.active() == library.active())
                        })
                    {
                        self.app.rules_language_reopened.set_value(true);
                        self.app.boot.set(Boot::Ready(reader));
                        request_animation_frame(focus_main);
                    } else {
                        self.status.try_set("");
                        self.error.try_set(Some("Couldn’t reopen the current English library. Reload this tab before choosing a pack.".into()));
                    }
                }
            }
            self.busy.try_set(false);
        });
    }

    fn refresh_english(self, app: AppCtx) {
        if self.busy.get_untracked() || !self.language.snapshot().ready {
            return;
        }
        self.busy.set(true);
        self.error.set(None);
        self.status.set("Checking the English library details…");
        let library = self.library.get_value();
        spawn_local(async move {
            match crate::install::refresh_manifest(&library).await {
                Ok(Some(refreshed)) => {
                    app.library_updated.set(true);
                    app.boot.set(Boot::Ready(refreshed));
                    request_animation_frame(focus_main);
                }
                Ok(None) => {
                    self.status.try_set("English library details are current.");
                }
                Err(error) => {
                    self.status.try_set("");
                    let reason = if error.detail.is_empty() {
                        error.message
                    } else {
                        error.detail
                    };
                    self.error.try_set(Some(format!(
                        "Couldn’t refresh the English library details. {reason}"
                    )));
                }
            }
            self.busy.try_set(false);
        });
    }
}

#[component]
pub(super) fn RulesLanguageSettings() -> impl IntoView {
    let app = use_app();
    let reopened = app.rules_language_reopened.get_value();
    app.rules_language_reopened.set_value(false);
    let panel = Panel {
        app,
        language: use_rules_language(),
        library: StoredValue::new(use_library()),
        pending: RwSignal::new(None),
        busy: RwSignal::new(false),
        status: RwSignal::new(if reopened { CHOOSE_AGAIN } else { "" }),
        error: RwSignal::new(None),
    };
    let ready = move || panel.language.snapshot().ready;
    let disabled = move || panel.busy.get() || !ready();
    let selected = move || panel.language.snapshot().selected;
    let previewing = move || {
        let state = panel.language.snapshot();
        state.selected && state.preview
    };
    let shown_pack = Memo::new(move |_| {
        let state = panel.language.snapshot();
        let pack = state
            .installed
            .as_ref()
            .map(|candidate| std::rc::Rc::as_ptr(&candidate.pack) as usize);
        (pack, state.unreadable)
    });
    view! {
        <div class="rules-language-setting">
            <div class="tool-entry rules-language-choice">
                <label for="rules-language-choice">"Rules language"</label>
                <select id="rules-language-choice" disabled=move || !ready()
                    aria-disabled=move || disabled().to_string()
                    on:change=move |event| {
                        let select = event_target::<HtmlSelectElement>(&event);
                        let selected = select.value() == "pack";
                        let state = panel.language.snapshot();
                        select.set_value(if state.selected { "pack" } else { "english" });
                        let done = if selected { "Language pack selected." } else { "English selected." };
                        panel.save(state.installed, selected, state.preview, done);
                    }>
                    <option value="english" selected=move || !selected() prop:selected=move || !selected()>"English"</option>
                    {move || {
                        let _ = shown_pack.get();
                        let name = untrack(|| panel.language.snapshot().installed)
                            .filter(Candidate::usable)
                            .map(|candidate| language_name(&candidate.pack.source.locale).to_owned());
                        name.map(|name| view! {
                            <option value="pack" selected=selected prop:selected=selected>{name}</option>
                        })
                    }}
                </select>
            </div>
            {move || {
                let _ = shown_pack.get();
                let state = untrack(|| panel.language.snapshot());
                let can_remove = state.installed.is_some() || state.unreadable.is_some();
                let can_preview = state.installed.as_ref().is_some_and(|candidate| candidate.pack.has_provisional());
                view! {
                    {state.installed.map(|candidate| details(&candidate.pack))}
                    {can_preview.then(|| view! {
                        <div class="rules-language-preview">
                            <p id="rules-language-preview-note">
                                "Provisional translations are awaiting review against English. Preview applies to this pack only."
                            </p>
                            <button class="btn" type="button" aria-describedby="rules-language-preview-note"
                                disabled=move || disabled() || !selected()
                                aria-pressed=move || previewing().to_string()
                                on:click=move |_| {
                                    let state = panel.language.snapshot();
                                    let preview = !state.preview;
                                    let done = if preview { "Provisional preview enabled." } else { "Reviewed translations only." };
                                    panel.save(state.installed, state.selected, preview, done);
                                }>
                                "Preview provisional translations"
                                <small class="rules-language-preview-state" aria-hidden="true">
                                    {move || if previewing() { "On" } else { "Off" }}
                                </small>
                            </button>
                        </div>
                    })}
                    {state.unreadable.map(|message| view! {
                        <p class="notice">"Saved pack unavailable. Using English. "{message}</p>
                    })}
                    {can_remove.then(|| view! {
                        <button class="btn" type="button" disabled=disabled on:click=move |_| {
                            panel.save(None, false, false, "Language pack removed. Using English.");
                        }>"Remove language pack"</button>
                    })}
                }
            }}
            <p id="rules-language-files-note">"Select all files in a local pack folder together, including its manifest, chunks and sidecars."</p>
            <label class="rules-language-file-label" for="rules-language-files">"Choose language pack files"</label>
            <input id="rules-language-files" type="file" multiple
                aria-describedby="rules-language-files-note"
                disabled=disabled on:change=move |event| panel.select_files(event) />
            {move || panel.pending.get().map(|candidate| {
                let state = panel.language.snapshot();
                let update = state.installed.is_some();
                let usable = candidate.usable();
                view! {
                    <section aria-label="Language pack preview">
                        <h4>"Verified pack preview"</h4>
                        {details(&candidate.pack)}
                        {(!usable).then(|| view! { <p>"This pack has no usable translations."</p> })}
                        <div class="rules-language-actions">
                        <button class="btn btn-primary" type="button" disabled=move || disabled() || !usable on:click=move |_| {
                            let selected = !update || panel.language.snapshot().selected;
                            let done = if update { "Language pack updated." } else { "Language pack installed." };
                            panel.save(Some(Candidate::clone(&candidate)), selected, false, done);
                        }>{if update { "Update language pack" } else { "Install language pack" }}</button>
                        <button class="btn" type="button" disabled=disabled on:click=move |_| {
                            panel.pending.set(None);
                            panel.status.set("Pack selection canceled.");
                            panel.error.set(None);
                        }>"Cancel pack selection"</button>
                        </div>
                    </section>
                }
            })}
            <div>
                <button class="text-btn" type="button" disabled=disabled
                    on:click=move |_| panel.refresh_english(app)>"Refresh English library details"</button>
            </div>
            <div role="status">{move || panel.status.get()}</div>
            {move || panel.error.get().map(|error| view! { <p role="alert">{error}</p> })}
        </div>
    }
}
