use crate::library::{Library, use_library};
use crate::rules_language::{Candidate, Pack, RulesLanguage, use_rules_language};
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
        <details>
            <summary>"Source and notices"</summary>
            {notices}
        </details>
    }
}

#[derive(Clone, Copy)]
struct Panel {
    language: RulesLanguage,
    library: StoredValue<Library>,
    pending: RwSignal<Option<SendWrapper<Candidate>>>,
    busy: RwSignal<bool>,
    status: RwSignal<&'static str>,
    error: RwSignal<Option<String>>,
}

impl Panel {
    fn select_files(self, event: Event) {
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

    fn save(self, candidate: Option<Candidate>, selected: bool, done: &'static str) {
        if self.busy.get_untracked() {
            return;
        }
        self.busy.set(true);
        self.error.set(None);
        self.status.set("Saving rules language…");
        let library = self.library.get_value();
        spawn_local(async move {
            match self.language.save(library, candidate, selected).await {
                Ok(()) => {
                    self.pending.try_set(None);
                    self.status.try_set(done);
                }
                Err(error) => {
                    self.status.try_set("");
                    self.error
                        .try_set(Some(format!("Couldn’t save rules language: {error}")));
                }
            }
            self.busy.try_set(false);
        });
    }
}

#[component]
pub(super) fn RulesLanguageSettings() -> impl IntoView {
    let panel = Panel {
        language: use_rules_language(),
        library: StoredValue::new(use_library()),
        pending: RwSignal::new(None),
        busy: RwSignal::new(false),
        status: RwSignal::new(""),
        error: RwSignal::new(None),
    };
    let disabled = move || panel.busy.get() || !panel.language.snapshot().ready;
    view! {
        <div class="rules-language-setting">
            {move || {
                let state = panel.language.snapshot();
                let name = state.installed.as_ref().map(|candidate| {
                    language_name(&candidate.pack.source.locale).to_owned()
                });
                let can_remove = name.is_some() || state.unreadable.is_some();
                view! {
                    <div class="tool-entry rules-language-choice">
                        <label for="rules-language-choice">"Rules language"</label>
                        <select id="rules-language-choice" disabled=disabled
                        on:change=move |event| {
                            let select = event_target::<HtmlSelectElement>(&event);
                            let selected = select.value() == "pack";
                            let state = panel.language.snapshot();
                            select.set_value(if state.selected { "pack" } else { "english" });
                            let done = if selected { "Language pack selected." } else { "English selected." };
                            panel.save(state.installed, selected, done);
                        }>
                        <option value="english" selected=!state.selected>"English"</option>
                        {name.map(|name| view! { <option value="pack" selected=state.selected>{name}</option> })}
                        </select>
                    </div>
                    {state.installed.map(|candidate| details(&candidate.pack))}
                    {state.unreadable.map(|message| view! {
                        <p class="notice">"Saved pack unavailable. Using English. "{message}</p>
                    })}
                    {can_remove.then(|| view! {
                        <button class="btn" type="button" disabled=disabled on:click=move |_| {
                            panel.save(None, false, "Language pack removed. Using English.");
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
                let usable = candidate.pack.manifest.coverage.translated_entries != 0;
                view! {
                    <section aria-label="Language pack preview">
                        <h4>"Verified pack preview"</h4>
                        {details(&candidate.pack)}
                        {(!usable).then(|| view! { <p>"This pack has no usable translations."</p> })}
                        <div class="rules-language-actions">
                        <button class="btn btn-primary" type="button" disabled=move || disabled() || !usable on:click=move |_| {
                            let selected = !update || panel.language.snapshot().selected;
                            let done = if update { "Language pack updated." } else { "Language pack installed." };
                            panel.save(Some(Candidate::clone(&candidate)), selected, done);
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
            <div role="status">{move || panel.status.get()}</div>
            {move || panel.error.get().map(|error| view! { <p role="alert">{error}</p> })}
        </div>
    }
}
