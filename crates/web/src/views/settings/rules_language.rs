use super::super::rules_labels::text;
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

fn details(pack: &Pack, german: Memo<bool>) -> impl IntoView + use<> {
    let name = language_name(&pack.source.locale).to_owned();
    let revision = pack.source.revision.clone();
    let bytes = pack.stored_bytes;
    let coverage = &pack.manifest.coverage;
    let translated = coverage.translated_entries;
    let total = coverage.english_entries;
    let summary = move || {
        let revision_label = text(german.get(), "revision", "Version");
        let unit = text(german.get(), "bytes", "Bytes");
        format!("{name} · {revision_label} {revision} · {bytes} {unit}")
    };
    let usable = move || {
        if german.get() {
            format!(
                "Für {translated} von {total} englischen Einträgen liegt eine nutzbare Übersetzung vor."
            )
        } else {
            format!("{translated} of {total} English entries have usable translations.")
        }
    };
    let provisional = pack.manifest.provisional_coverage.as_ref().map(|coverage| {
        let count = coverage.translated_entries;
        move || {
            if german.get() {
                let entries = if count == 1 { "Eintrag" } else { "Einträge" };
                format!("Vorläufige Vorschau für {count} {entries} verfügbar.")
            } else {
                let entries = if count == 1 { "entry" } else { "entries" };
                format!("{count} {entries} available for provisional preview.")
            }
        }
    });
    let notices: Vec<_> = pack
        .source
        .notices
        .iter()
        .map(|(notice, notice_text)| {
            let origins: Vec<_> = pack
                .origins
                .get(notice)
                .into_iter()
                .flatten()
                .map(|origin| {
                    let edition = origin.edition.clone();
                    let revision = origin.revision.clone();
                    let rights = origin.rights.clone();
                    let line = move || {
                        format!(
                            "{edition} · {} {revision} · {rights}",
                            text(german.get(), "source revision", "Quellversion")
                        )
                    };
                    view! { <li>{line}</li> }
                })
                .collect();
            view! {
                <p class="rules-language-notice">{notice_text.clone()}</p>
                {(!origins.is_empty()).then(|| view! { <ul>{origins}</ul> })}
            }
        })
        .collect();
    view! {
        <p>{summary}</p>
        <p>{usable}</p>
        {provisional.map(|summary| view! { <p>{summary}</p> })}
        <details>
            <summary>{move || text(german.get(), "Source and notices", "Quelle und Hinweise")}</summary>
            {notices}
        </details>
    }
}

type Message = (&'static str, &'static str);
const EMPTY: Message = ("", "");
const CHOOSE_AGAIN: Message = (
    "The English library changed in another tab. Choose the pack files again.",
    "Die englische Bibliothek wurde in einem anderen Tab geändert. Wähle die Paketdateien erneut aus.",
);

#[derive(Clone, Copy)]
struct Panel {
    app: AppCtx,
    language: RulesLanguage,
    library: StoredValue<Library>,
    pending: RwSignal<Option<SendWrapper<Candidate>>>,
    busy: RwSignal<bool>,
    status: RwSignal<Message>,
    error: RwSignal<Option<(Message, String)>>,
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
        self.status
            .set(("Verifying pack files…", "Paketdateien werden geprüft…"));
        self.busy.set(true);
        let library = self.library.get_value();
        spawn_local(async move {
            match Candidate::from_selection(&library, files).await {
                Ok(candidate) => {
                    self.pending.try_set(Some(SendWrapper::new(candidate)));
                    self.status.try_set((
                        "Pack verified. Review it before saving.",
                        "Paket geprüft. Sieh es vor dem Speichern durch.",
                    ));
                }
                Err(error) => {
                    self.status.try_set(EMPTY);
                    self.error.try_set(Some((
                        (
                            "Couldn’t verify pack:",
                            "Das Paket konnte nicht geprüft werden.",
                        ),
                        error.to_string(),
                    )));
                }
            }
            self.busy.try_set(false);
        });
    }

    fn save(self, candidate: Option<Candidate>, selected: bool, preview: bool, done: Message) {
        if self.busy.get_untracked() || !self.language.snapshot().ready {
            return;
        }
        self.busy.set(true);
        self.error.set(None);
        self.status
            .set(("Saving rules language…", "Regelsprache wird gespeichert…"));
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
                    self.status.try_set(EMPTY);
                    self.error.try_set(Some((
                        (
                            "Couldn’t save rules language:",
                            "Die Regelsprache konnte nicht gespeichert werden.",
                        ),
                        error.to_string(),
                    )));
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
                        self.status.try_set(EMPTY);
                        self.error.try_set(Some((("Couldn’t reopen the current English library. Reload this tab before choosing a pack.", "Die englische Bibliothek konnte nicht erneut geöffnet werden. Lade diesen Tab neu, bevor du ein Paket auswählst."), String::new())));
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
        self.status.set((
            "Checking the English library details…",
            "Daten der englischen Bibliothek werden geprüft…",
        ));
        let library = self.library.get_value();
        spawn_local(async move {
            match crate::install::refresh_manifest(&library).await {
                Ok(Some(refreshed)) => {
                    app.library_updated.set(true);
                    app.boot.set(Boot::Ready(refreshed));
                    request_animation_frame(focus_main);
                }
                Ok(None) => {
                    self.status.try_set((
                        "English library details are current.",
                        "Die Daten der englischen Bibliothek sind aktuell.",
                    ));
                }
                Err(error) => {
                    self.status.try_set(EMPTY);
                    let reason = if error.detail.is_empty() {
                        error.message
                    } else {
                        error.detail
                    };
                    self.error.try_set(Some((("Couldn’t refresh the English library details.", "Die Daten der englischen Bibliothek konnten nicht aktualisiert werden."), reason)));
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
        status: RwSignal::new(if reopened { CHOOSE_AGAIN } else { EMPTY }),
        error: RwSignal::new(None),
    };
    let ui = crate::ui_language::use_ui_language();
    let german = Memo::new(move |_| ui.get() == crate::ui_language::UiLanguage::German);
    let label = move |english: &'static str, deutsch: &'static str| ui.get().text(english, deutsch);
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
        <div class="rules-language-setting" lang=move || label("en", "de")>
            <div class="tool-entry rules-language-choice">
                <label for="rules-language-choice">{move || label("Rules language", "Regelsprache")}</label>
                <select id="rules-language-choice" disabled=move || !ready()
                    aria-disabled=move || disabled().to_string()
                    on:change=move |event| {
                        let select = event_target::<HtmlSelectElement>(&event);
                        let selected = select.value() == "pack";
                        let state = panel.language.snapshot();
                        select.set_value(if state.selected { "pack" } else { "english" });
                        let done = if selected { ("Language pack selected.", "Sprachpaket ausgewählt.") } else { ("English selected.", "Englisch ausgewählt.") };
                        panel.save(state.installed, selected, state.preview, done);
                    }>
                    <option lang="en" value="english" selected=move || !selected() prop:selected=move || !selected()>"English"</option>
                    {move || {
                        let _ = shown_pack.get();
                        let name = untrack(|| panel.language.snapshot().installed)
                            .filter(Candidate::usable)
                            .map(|candidate| {
                                let locale = &candidate.pack.source.locale;
                                (language_name(locale).to_owned(), locale.clone())
                            });
                        name.map(|(name, locale)| view! {
                            <option lang=locale value="pack" selected=selected prop:selected=selected>{name}</option>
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
                    {state.installed.map(|candidate| details(&candidate.pack, german))}
                    {can_preview.then(|| view! {
                        <div class="rules-language-preview">
                            <p id="rules-language-preview-note">
                                {move || label("Provisional translations are awaiting review against English. Preview applies to this pack only.", "Vorläufige Übersetzungen müssen noch mit dem englischen Text abgeglichen werden. Die Vorschau gilt nur für dieses Paket.")}
                            </p>
                            <button class="btn" type="button" aria-describedby="rules-language-preview-note"
                                disabled=move || disabled() || !selected()
                                aria-pressed=move || previewing().to_string()
                                on:click=move |_| {
                                    let state = panel.language.snapshot();
                                    let preview = !state.preview;
                                    let done = if preview { ("Provisional preview enabled.", "Vorläufige Vorschau aktiviert.") } else { ("Reviewed translations only.", "Nur redaktionell geprüfte Übersetzungen.") };
                                    panel.save(state.installed, state.selected, preview, done);
                                }>
                                {move || label("Preview provisional translations", "Vorläufige Übersetzungen anzeigen")}
                                <small class="rules-language-preview-state" aria-hidden="true">
                                    {move || if previewing() { label("On", "An") } else { label("Off", "Aus") }}
                                </small>
                            </button>
                        </div>
                    })}
                    {state.unreadable.map(|message| view! {
                        <p class="notice">{move || label("Saved pack unavailable. Using English. ", "Das gespeicherte Sprachpaket ist nicht verfügbar. Die Regelsprache ist Englisch. ")}<span lang="en">{message}</span></p>
                    })}
                    {can_remove.then(|| view! {
                        <button class="btn" type="button" disabled=disabled on:click=move |_| {
                            panel.save(None, false, false, ("Language pack removed. Using English.", "Sprachpaket entfernt. Die Regelsprache ist Englisch."));
                        }>{move || label("Remove language pack", "Sprachpaket entfernen")}</button>
                    })}
                }
            }}
            <p id="rules-language-files-note">{move || label("Select all files in a local pack folder together, including its manifest, chunks and sidecars.", "Wähle alle Dateien des lokalen Sprachpakets gemeinsam aus.")}</p>
            <label class="rules-language-file-label" for="rules-language-files">{move || label("Choose language pack files", "Dateien des Sprachpakets auswählen")}</label>
            <input id="rules-language-files" type="file" multiple
                aria-describedby="rules-language-files-note"
                disabled=disabled on:change=move |event| panel.select_files(event) />
            {move || panel.pending.get().map(|candidate| {
                let state = panel.language.snapshot();
                let update = state.installed.is_some();
                let usable = candidate.usable();
                view! {
                    <section aria-label=move || label("Language pack preview", "Sprachpaket-Vorschau")>
                        <h4>{move || label("Verified pack preview", "Geprüftes Sprachpaket")}</h4>
                        {details(&candidate.pack, german)}
                        {(!usable).then(|| view! { <p>{move || label("This pack has no usable translations.", "Dieses Paket enthält keine nutzbaren Übersetzungen.")}</p> })}
                        <div class="rules-language-actions">
                        <button class="btn btn-primary" type="button" disabled=move || disabled() || !usable on:click=move |_| {
                            let selected = !update || panel.language.snapshot().selected;
                            let done = if update { ("Language pack updated.", "Sprachpaket aktualisiert.") } else { ("Language pack installed.", "Sprachpaket installiert.") };
                            panel.save(Some(Candidate::clone(&candidate)), selected, false, done);
                        }>{move || if update { label("Update language pack", "Sprachpaket aktualisieren") } else { label("Install language pack", "Sprachpaket installieren") }}</button>
                        <button class="btn" type="button" disabled=disabled on:click=move |_| {
                            panel.pending.set(None);
                            panel.status.set(("Pack selection canceled.", "Paketauswahl abgebrochen."));
                            panel.error.set(None);
                        }>{move || label("Cancel pack selection", "Paketauswahl abbrechen")}</button>
                        </div>
                    </section>
                }
            })}
            <div>
                <button class="text-btn" type="button" disabled=disabled
                    on:click=move |_| panel.refresh_english(app)>{move || label("Refresh English library details", "Daten der englischen Bibliothek aktualisieren")}</button>
            </div>
            <div role="status">{move || { let (english, deutsch) = panel.status.get(); label(english, deutsch) }}</div>
            {move || panel.error.get().map(|((english, deutsch), detail)| view! { <p role="alert">{label(english, deutsch)}" "<span lang="en">{detail}</span></p> })}
        </div>
    }
}
