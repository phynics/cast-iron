//! The update check: the scheduling rule, the state that the header and Settings read, and the
//! one network request the app makes on its own.
//!
//! The owner narrowed the offline rule for this (#206): the automatic check is on by default,
//! can be switched off, runs at most once a day, and once for each new app build, only while
//! online, and fetches only the app's own `content/manifest.json`. It never downloads the library; downloading still needs a tap.
//! It never blocks a read and failures stay in Settings.

use crate::app::{AppCtx, Boot, use_app};
use crate::install::{
    self, FetchedManifest, UpdateCheck,
    plan::{Failure, FailureKind, Phase, Progress, update_check_message},
};
use crate::js;
use crate::single_file::SINGLE_FILE;
use crate::store::{self, ActiveLibrary, UpdateCheckRecord};
use crate::ui_language::UiLanguage;
use cast_iron_schema::ReleaseNotes;
use leptos::prelude::*;
use leptos::task::spawn_local;
use wasm_bindgen::JsCast;
use wasm_bindgen::closure::Closure;

/// The shortest gap between automatic checks: one day.
pub const CHECK_INTERVAL_MS: f64 = 24.0 * 60.0 * 60.0 * 1000.0;
/// The record of an earlier session says that the check failed, and not why.
const FAILED_BEFORE: (&str, &str) = (
    "The last check for new rules failed.",
    "Die letzte Suche nach neuen Regeln ist fehlgeschlagen.",
);
const AUTO_UNREAD: (&str, &str) = (
    "Cast Iron couldn’t read this setting, so it does not check by itself for now.",
    "Cast Iron konnte diese Einstellung nicht lesen und sucht vorerst nicht automatisch nach Updates.",
);
const AUTO_UNSAVED: (&str, &str) = (
    "Could not save this setting.",
    "Die Einstellung konnte nicht gespeichert werden.",
);

/// What the last check of the library said.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Answer {
    /// This device has never asked.
    #[default]
    None,
    UpToDate,
    Available,
    /// Resume was for another version than the one that the server has now.
    Different,
    /// The check failed, with the words for the reader.
    Failed((&'static str, &'static str)),
    /// This Reader opened on an update that just finished.
    Updated,
    OtherTab,
}

impl Answer {
    /// The answer that the record of an earlier session holds.
    fn of(record: &UpdateCheckRecord, active: &str) -> Self {
        match record.known_version.as_deref() {
            Some(version) if version == active => Self::UpToDate,
            Some(_) => Self::Available,
            None => Self::Failed(FAILED_BEFORE),
        }
    }
}

/// When a check ran, seen from now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Day {
    Today,
    Yesterday,
    On(String),
}

impl Day {
    /// The days are ISO dates of the clock of this device, `yesterday` the one before `today`.
    pub fn of(checked: &str, today: &str, yesterday: &str) -> Self {
        if checked == today {
            Self::Today
        } else if checked == yesterday {
            Self::Yesterday
        } else {
            Self::On(crate::fmt::day_month_year(checked).unwrap_or_else(|| checked.to_string()))
        }
    }

    fn words(&self, language: UiLanguage) -> &str {
        match self {
            Self::Today => language.text("today", "heute"),
            Self::Yesterday => language.text("yesterday", "gestern"),
            Self::On(date) => date,
        }
    }
}

/// What the app may say about its updates. "Up to date" is said only after a check that got an
/// answer, and for a day: later there can be a new version that nobody has asked for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Standing {
    Checking,
    OtherTab,
    Updated,
    Offline(Option<Day>),
    NeverChecked,
    Failed,
    UpToDate(Day),
    Checked(Day),
}

impl Standing {
    pub fn new(
        answer: Answer,
        app_failed: bool,
        checking: bool,
        online: bool,
        checked: Option<Day>,
    ) -> Self {
        if checking {
            return Self::Checking;
        }
        match answer {
            Answer::OtherTab => return Self::OtherTab,
            Answer::Updated => return Self::Updated,
            _ => {}
        }
        if !online {
            return Self::Offline(checked);
        }
        match (answer, checked) {
            (Answer::None, _) | (_, None) => Self::NeverChecked,
            (Answer::Failed(_), _) => Self::Failed,
            _ if app_failed => Self::Failed,
            (Answer::UpToDate, Some(day @ (Day::Today | Day::Yesterday))) => Self::UpToDate(day),
            (_, Some(day)) => Self::Checked(day),
        }
    }

    /// For the first row of Settings.
    pub fn short(&self, language: UiLanguage) -> String {
        match self {
            Self::Offline(_) => "Offline".into(),
            Self::UpToDate(_) => language.text("Up to date", "Auf dem neuesten Stand").into(),
            _ => self.long(language),
        }
    }

    /// For the row of About that checks. It says when the last check was.
    pub fn long(&self, language: UiLanguage) -> String {
        match self {
            Self::Checking => language.text("Checking…", "Wird geprüft…").into(),
            Self::OtherTab => language
                .text(
                    "Updating in another tab",
                    "Update läuft in einem anderen Tab",
                )
                .into(),
            Self::Updated => language
                .text("Library updated", "Bibliothek aktualisiert")
                .into(),
            Self::Offline(None) => language
                .text("Offline. Not checked yet", "Offline. Noch nicht geprüft")
                .into(),
            Self::Offline(Some(day)) => format!(
                "{} {}",
                language.text("Offline. Checked", "Offline. Geprüft"),
                day.words(language)
            ),
            Self::NeverChecked => language
                .text("Not checked yet", "Noch nicht geprüft")
                .into(),
            Self::Failed => language
                .text("Check failed", "Prüfung fehlgeschlagen")
                .into(),
            Self::UpToDate(day) => match language {
                UiLanguage::English => format!("Up to date {}", day.words(language)),
                UiLanguage::German => {
                    format!("Auf dem neuesten Stand. Geprüft {}", day.words(language))
                }
            },
            Self::Checked(day) => format!(
                "{} {}",
                language.text("Checked", "Geprüft"),
                day.words(language)
            ),
        }
    }
}

/// Whether an automatic check should run now. A missing `last_checked` means the app has never
/// asked; a clock that went backwards waits instead of asking again. A new build asks at once,
/// because a release often brings a new app and a new library together.
pub fn should_check(
    now: f64,
    last_checked: Option<f64>,
    new_build: bool,
    online: bool,
    enabled: bool,
) -> bool {
    enabled
        && online
        && (new_build || last_checked.is_none_or(|last| now - last >= CHECK_INTERVAL_MS))
}

/// Whether the running build is one that has had no answer yet. An unknown running build is not
/// new: without a service worker there is nothing to compare.
pub fn is_new_build(running: Option<&str>, checked: Option<&str>) -> bool {
    running.is_some() && running != checked
}

/// Whether a half-downloaded version that an earlier session left behind (`pending_install`) is
/// no longer worth resuming. It is when the last check named another version as the newest one:
/// the partial download belongs to a library that is not offered any more.
pub fn pending_is_stale(pending: &str, known: Option<&str>) -> bool {
    known.is_some_and(|known| known != pending)
}

/// How far a download that stopped got. The files are counted from the cache.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PausedProgress {
    pub files_done: usize,
    /// Zero when the marker does not say (written by an older release).
    pub files_total: usize,
}

impl PausedProgress {
    /// The status line, such as `Update paused · 98 of 277 files`.
    pub fn label(&self, language: UiLanguage) -> String {
        let status = language.text("Update paused", "Update pausiert");
        let total = self.files_total;
        if total == 0 {
            return status.to_owned();
        }
        let done = self.files_done.min(total);
        let of = language.text("of", "von");
        let files = language.text("files", "Dateien");
        format!("{status} · {done} {of} {total} {files}")
    }
}

/// A newer library that a check found. The manifest is kept for this session so Download needs
/// no second fetch; after a reload only the version and size are known until the next check.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LibraryUpdate {
    pub version: String,
    /// What the update downloads: less than the library when files did not change.
    pub bytes: u64,
    pub label: String,
    /// The version tag of its rules. `None` when the manifest or an older saved check has none.
    pub tag: Option<String>,
    /// What this library and the ones before it changed. Settings leaves out the releases that
    /// the reader already has.
    pub notes: Vec<ReleaseNotes>,
    pub manifest: Option<FetchedManifest>,
    /// Set when an earlier session started downloading this version and stopped. Nothing
    /// downloads until the reader taps Resume.
    pub paused: Option<PausedProgress>,
}

impl LibraryUpdate {
    fn found(manifest: &FetchedManifest, bytes: u64) -> Self {
        Self {
            version: manifest.content_version.clone(),
            bytes,
            label: crate::fmt::library_release(manifest),
            tag: manifest.corpus_tag.clone(),
            notes: manifest.releases.clone(),
            manifest: Some(manifest.clone()),
            paused: None,
        }
    }
}

/// Shared by the first install, a new update and an explicitly resumed download.
pub(crate) fn start_download(
    app: AppCtx,
    phase: RwSignal<Phase>,
    progress: RwSignal<Progress>,
    found: FetchedManifest,
) {
    progress.set(Progress::default());
    phase.set(Phase::Scanning);
    spawn_local(async move {
        let report = move |next: Phase, done: Progress| {
            let _ = phase.try_set(next);
            let _ = progress.try_set(done);
        };
        match install::install(&found, &report).await {
            Ok(active) => {
                let _ = phase.try_set(Phase::Done);
                // The Reader that opens on the new library says so: this one goes away.
                if app
                    .boot
                    .with_untracked(|boot| matches!(boot, Boot::Ready(_)))
                {
                    app.library_updated.set(true);
                }
                app.activate(active);
            }
            Err(failure)
                if failure.kind == FailureKind::Busy
                    && app.boot.with_untracked(|boot| {
                        matches!(boot, Boot::Install { .. } | Boot::Visitor)
                    }) =>
            {
                app.show_other_tab();
            }
            Err(failure) => {
                let _ = phase.try_set(Phase::Failed(failure));
            }
        }
    });
}

/// App-wide update state. Get it with [`use_updates`].
#[derive(Clone, Copy)]
pub struct UpdateCtx {
    /// A newer library that the last check found, and that is not the active one.
    pub library_update: RwSignal<Option<LibraryUpdate>>,
    /// When the last check ran, in milliseconds since the Unix epoch.
    pub last_checked: RwSignal<Option<f64>>,
    /// The Settings switch, "Check for updates automatically". On by default. `None` when the
    /// stored choice could not be read: the app then does not check by itself.
    pub auto: RwSignal<Option<bool>>,
    /// Why the switch does not show a stored choice.
    pub auto_note: RwSignal<(&'static str, &'static str)>,
    /// A check is running. Guards against a start event and a visibility event, or a manual
    /// check, from asking the network twice at once.
    pub checking: RwSignal<bool>,
    /// The download belongs to the Reader. Settings can unmount while it is running.
    pub phase: RwSignal<Phase>,
    pub progress: RwSignal<Progress>,
    pub answer: RwSignal<Answer>,
    /// What the store knows about updates has been read.
    pub known: RwSignal<bool>,
    /// This Reader opened on an update that just finished. The header says so until the reader
    /// has been to Settings.
    pub updated: RwSignal<bool>,
    /// The shell hash of the running app, when its service worker answered.
    running_build: StoredValue<Option<String>>,
    /// The build of the last check that got an answer.
    checked_build: StoredValue<Option<String>>,
    /// The active library's version, which a check compares against the manifest.
    active_version: RwSignal<String>,
    app: AppCtx,
}

pub fn use_updates() -> UpdateCtx {
    expect_context::<UpdateCtx>()
}

impl UpdateCtx {
    /// Creates the state, reads what the device remembers, and asks for a check when the rule
    /// allows one. Call once, in the Reader.
    pub fn provide(active: ActiveLibrary) -> Self {
        let app = use_app();
        let ctx = Self {
            library_update: RwSignal::new(None),
            last_checked: RwSignal::new(None),
            auto: RwSignal::new(Some(true)),
            auto_note: RwSignal::new(("", "")),
            checking: RwSignal::new(true),
            phase: RwSignal::new(Phase::Offer),
            progress: RwSignal::new(Progress::default()),
            answer: RwSignal::new(Answer::None),
            known: RwSignal::new(false),
            updated: RwSignal::new(false),
            running_build: StoredValue::new(None),
            checked_build: StoredValue::new(None),
            active_version: RwSignal::new(active.content_version),
            app,
        };
        spawn_local(async move {
            let record = store::update_check().await.ok().flatten();
            let auto = store::auto_update_check_enabled().await.ok();
            if ctx.is_gone() {
                return;
            }
            ctx.show_auto(auto);
            if let Some(record) = &record {
                ctx.checked_build.set_value(record.build.clone());
                ctx.last_checked.set(Some(record.last_checked));
                (ctx.answer).set(Answer::of(record, &ctx.active_version.get_untracked()));
                ctx.show_known(record);
            }
            ctx.restore_paused(record.as_ref()).await;
            if ctx.is_gone() {
                return;
            }
            // The worker can take a second to answer. Settings does not wait for it.
            ctx.known.set(true);
            let running = js::shell_info(false).await.map(|info| info.version);
            if ctx.is_gone() {
                return;
            }
            ctx.running_build.set_value(running);
            ctx.checking.set(false);
            // Set after the Reader is on screen, so that the live regions announce the change.
            if app.library_updated.get_untracked() {
                app.library_updated.set(false);
                ctx.updated.set(true);
                ctx.answer.set(Answer::Updated);
            }
            ctx.maybe_check();
        });
        ctx.follow_visibility();
        ctx
    }

    /// Whether the Reader has been replaced, as after an update in another tab. Ask after an await:
    /// reading a disposed signal panics. The new Reader has its own state and runs its own check.
    fn is_gone(self) -> bool {
        self.checking.try_get_untracked().is_none()
    }

    /// Runs the automatic check when the rule allows it. Called at app start and whenever the
    /// document becomes visible again. The flag is set before the task starts, so two events in
    /// one turn cannot both spawn a fetch.
    pub fn maybe_check(self) {
        if SINGLE_FILE {
            return;
        }
        if should_check(
            js::now_ms(),
            self.last_checked.get_untracked(),
            is_new_build(
                self.running_build.get_value().as_deref(),
                self.checked_build.get_value().as_deref(),
            ),
            self.app.online.get_untracked(),
            self.auto.get_untracked() == Some(true),
        ) {
            self.check_now(false);
        }
    }

    /// Manual and automatic checks share a guard. Only the Resume button passes true.
    /// Recheck before continuing so a changed offer never starts without consent.
    pub fn check_now(self, resume: bool) {
        if self.checking.get_untracked() || self.phase.get_untracked().is_busy() {
            return;
        }
        self.checking.set(true);
        spawn_local(async move {
            self.run_check(resume).await;
            let _ = self.checking.try_set(false);
        });
    }

    /// The same check, for a caller that needs the answer: a repair asks whether the server still
    /// offers the installed library. `None` when a check or a download is already running, or when
    /// the Reader was replaced on the way.
    pub async fn check(self) -> Option<Result<UpdateCheck, Failure>> {
        if self.checking.get_untracked() || self.phase.get_untracked().is_busy() {
            return None;
        }
        self.checking.set(true);
        let answer = self.run_check(false).await;
        let _ = self.checking.try_set(false);
        answer
    }

    async fn run_check(self, resume: bool) -> Option<Result<UpdateCheck, Failure>> {
        let active_version = self.active_version.get_untracked();
        let checked_at = js::now_ms();
        let result = install::check_for_update(&active_version).await;
        let size = match &result {
            Ok(UpdateCheck::Available(manifest)) => install::download_size(manifest).await,
            _ => 0,
        };
        if self.is_gone() {
            return None;
        }
        // The rate limit counts the attempt, so a failing server is not asked on every focus.
        self.last_checked.set(Some(checked_at));
        self.answer.set(match &result {
            Ok(UpdateCheck::UpToDate) => Answer::UpToDate,
            Ok(UpdateCheck::Available(_)) => Answer::Available,
            Err(failure) => Answer::Failed((
                update_check_message(failure.kind, UiLanguage::English),
                update_check_message(failure.kind, UiLanguage::German),
            )),
        });
        let previous = self.library_update.get_untracked();
        let mut restart = None;
        let found = match &result {
            Ok(UpdateCheck::Available(manifest)) => {
                let mut found = LibraryUpdate::found(manifest, size);
                if let Some(previous) = &previous
                    && previous.version == found.version
                {
                    // Resume is consent for this exact version only.
                    if resume && previous.paused.is_some() {
                        restart = Some(manifest.clone());
                    } else {
                        found.paused = previous.paused;
                    }
                }
                Some(found)
            }
            Ok(UpdateCheck::UpToDate) => None,
            Err(_) => previous.clone(),
        };
        if let Some(previous) = previous
            && previous.paused.is_some()
            && found
                .as_ref()
                .is_none_or(|next| next.version != previous.version)
        {
            install::discard_pending(&previous.version).await;
        }
        // A check that failed leaves the new build due.
        if result.is_ok() {
            self.checked_build.set_value(self.running_build.get_value());
        }
        let record = UpdateCheckRecord {
            build: self.checked_build.get_value(),
            last_checked: checked_at,
            known_version: found
                .as_ref()
                .map(|update| update.version.clone())
                .or_else(|| matches!(&result, Ok(UpdateCheck::UpToDate)).then_some(active_version)),
            known_bytes: found.as_ref().map_or(0, |update| update.bytes),
            known_label: found.as_ref().map(|update| update.label.clone()),
            known_tag: found.as_ref().and_then(|update| update.tag.clone()),
            known_notes: found
                .as_ref()
                .map(|update| update.notes.clone())
                .unwrap_or_default(),
        };
        // Keep Reload disabled until the remembered offer is committed.
        let _ = store::set_update_check(&record).await;
        if self.is_gone() {
            return None;
        }
        if result.is_ok() {
            self.phase.set(Phase::Offer);
            self.library_update.set(found);
            // The reader may have left Settings while the manifest was in flight.
            if let Some(manifest) = restart {
                start_download(self.app, self.phase, self.progress, manifest);
            } else if resume && matches!(result, Ok(UpdateCheck::Available(_))) {
                self.answer.set(Answer::Different);
            }
        }
        Some(result)
    }

    /// Shows the switch as it was just read from the store. `None` is a read that failed.
    pub fn show_auto(self, stored: Option<bool>) {
        self.auto.set(stored);
        let note = if stored.is_none() {
            AUTO_UNREAD
        } else {
            ("", "")
        };
        self.auto_note.set(note);
    }

    /// Stores the switch and follows it at once. A failed write puts the switch back, as the
    /// stored choice is still the old one.
    pub fn set_auto(self, enabled: bool) {
        let before = self.auto.get_untracked();
        self.auto.set(Some(enabled));
        self.auto_note.set(("", ""));
        spawn_local(async move {
            if store::set_auto_update_check(enabled).await.is_err()
                && self.auto.try_get_untracked() == Some(Some(enabled))
            {
                self.auto.try_set(before);
                self.auto_note.try_set(AUTO_UNSAVED);
            }
        });
    }

    /// Shows a newer library that an earlier session found, before this session has checked.
    fn show_known(self, record: &UpdateCheckRecord) {
        let known = record
            .known_version
            .as_ref()
            .filter(|version| **version != self.active_version.get_untracked());
        self.library_update.set(known.map(|version| {
            LibraryUpdate {
                version: version.clone(),
                bytes: record.known_bytes,
                label: record
                    .known_label
                    .clone()
                    .unwrap_or_else(|| version.clone()),
                tag: record.known_tag.clone(),
                notes: record.known_notes.clone(),
                manifest: None,
                paused: None,
            }
        }));
    }

    /// Shows a download that an earlier session started and left unfinished, as a paused update.
    /// It only reads: the cache's key list and the marker. Nothing is fetched and nothing
    /// downloads until the reader taps Resume (AGENTS.md rule 1). A marker for a version that
    /// the last check no longer offers is dropped with its partial cache.
    async fn restore_paused(self, record: Option<&UpdateCheckRecord>) {
        let Ok(Some(pending)) = store::pending_install().await else {
            return;
        };
        let version = pending.content_version;
        if self.is_gone() || version == self.active_version.get_untracked() {
            return;
        }
        let known = record.and_then(|record| record.known_version.as_deref());
        if pending_is_stale(&version, known) {
            install::discard_pending(&version).await;
            return;
        }
        // Another tab is still downloading it: nothing is paused.
        if js::install_lock_held().await == Some(true) {
            if !self.is_gone() {
                self.answer.set(Answer::OtherTab);
                self.follow_other_tab();
            }
            return;
        }
        let paused = PausedProgress {
            files_done: install::cached_file_count(&version).await,
            files_total: pending.files_total as usize,
        };
        if self.is_gone() {
            return;
        }
        self.library_update.update(|slot| match slot {
            Some(update) if update.version == version => update.paused = Some(paused),
            _ => {
                *slot = Some(LibraryUpdate {
                    label: version.clone(),
                    tag: None,
                    notes: vec![],
                    version,
                    bytes: record.map_or(0, |record| record.known_bytes),
                    manifest: None,
                    paused: Some(paused),
                });
            }
        });
    }

    /// Waits for the tab that downloads the update. If it finished, this Reader opens the new
    /// library, because the old one's files are gone; if it stopped, the update shows as paused.
    fn follow_other_tab(self) {
        spawn_local(async move {
            if !js::install_lock_free().await {
                return;
            }
            let active = store::active_library().await.ok().flatten();
            let record = store::update_check().await.ok().flatten();
            if self.is_gone() {
                return;
            }
            if self.answer.get_untracked() == Answer::OtherTab {
                let shown = self.active_version.get_untracked();
                let answer = (record.as_ref()).map(|record| Answer::of(record, &shown));
                self.answer.set(answer.unwrap_or_default());
            }
            let shown = self.active_version.get_untracked();
            match active {
                Some(active) if active.content_version != shown => self.app.refresh(shown, active),
                _ => self.restore_paused(record.as_ref()).await,
            }
        });
    }

    /// Checks again when a hidden tab becomes visible, as the app start rule does.
    fn follow_visibility(self) {
        let Some(document) = web_sys::window().and_then(|window| window.document()) else {
            return;
        };
        let watched = document.clone();
        let callback = Closure::<dyn FnMut()>::new(move || {
            if watched.visibility_state() == web_sys::VisibilityState::Visible {
                self.maybe_check();
            }
        })
        .into_js_value();
        let _ =
            document.add_event_listener_with_callback("visibilitychange", callback.unchecked_ref());
        // `on_cleanup` needs a `Send + Sync` closure; the values stay on this thread.
        let document = send_wrapper::SendWrapper::new(document);
        let callback = send_wrapper::SendWrapper::new(callback);
        on_cleanup(move || {
            let _ = document
                .remove_event_listener_with_callback("visibilitychange", callback.unchecked_ref());
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_marker_is_stale_only_when_the_newest_version_is_another() {
        assert!(!pending_is_stale("v2", Some("v2")));
        assert!(pending_is_stale("v2", Some("v3")));
        // The active version is the newest: nothing newer is offered, so the marker is stale.
        assert!(pending_is_stale("v2", Some("v1")));
        // Nothing is known: keep it, and let Resume find out.
        assert!(!pending_is_stale("v2", None));
    }

    #[test]
    fn the_paused_line_counts_files_and_never_overstates() {
        let line = |files_done, files_total| {
            PausedProgress {
                files_done,
                files_total,
            }
            .label(UiLanguage::English)
        };
        assert_eq!(line(98, 277), "Update paused · 98 of 277 files");
        assert_eq!(line(0, 277), "Update paused · 0 of 277 files");
        assert_eq!(line(300, 277), "Update paused · 277 of 277 files");
        assert_eq!(line(5, 0), "Update paused");
    }

    #[test]
    fn checks_once_a_day_only_when_online_and_enabled() {
        let day = CHECK_INTERVAL_MS;
        assert!(should_check(0.0, None, false, true, true));
        assert!(!should_check(0.0, None, false, false, true));
        assert!(!should_check(0.0, None, false, true, false));
        assert!(!should_check(day - 1.0, Some(0.0), false, true, true));
        assert!(should_check(day, Some(0.0), false, true, true));
        assert!(should_check(day + 5.0, Some(0.0), false, true, true));
        // A clock that moved backwards waits instead of asking again.
        assert!(!should_check(0.0, Some(day), false, true, true));
        // Neither the online state nor the switch can be papered over by an old timestamp.
        assert!(!should_check(day, Some(0.0), false, false, true));
        assert!(!should_check(day, Some(0.0), false, true, false));
    }

    #[test]
    fn up_to_date_needs_an_answer_of_the_last_day() {
        let day = |checked| Day::of(checked, "2026-12-26", "2026-12-25");
        let says = |answer, app_failed, online, checked: Option<&'static str>| {
            let standing = Standing::new(answer, app_failed, false, online, checked.map(day));
            (
                standing.short(UiLanguage::English),
                standing.long(UiLanguage::English),
            )
        };
        let words = |short: &str, long: &str| (short.to_string(), long.to_string());
        let (today, old) = (Some("2026-12-26"), Some("2026-12-01"));
        let current = Answer::UpToDate;
        assert_eq!(
            says(current, false, true, today),
            words("Up to date", "Up to date today")
        );
        assert_eq!(
            says(current, false, true, Some("2026-12-25")),
            words("Up to date", "Up to date yesterday")
        );
        assert_eq!(
            says(current, false, true, old),
            words("Checked 1 Dec 2026", "Checked 1 Dec 2026")
        );
        // Another answer, no answer, and a check of the app that failed.
        assert_eq!(
            says(current, false, false, today),
            words("Offline", "Offline. Checked today")
        );
        assert_eq!(
            says(Answer::None, false, false, None),
            words("Offline", "Offline. Not checked yet")
        );
        assert_eq!(
            says(Answer::None, false, true, None),
            words("Not checked yet", "Not checked yet")
        );
        for (answer, app_failed) in [(Answer::Failed(("why", "")), false), (current, true)] {
            assert_eq!(
                says(answer, app_failed, true, today),
                words("Check failed", "Check failed")
            );
        }
        assert_eq!(
            says(Answer::Available, false, true, today).1,
            "Checked today"
        );
        let checking = Standing::new(current, false, true, true, Some(Day::Today));
        assert_eq!(checking.short(UiLanguage::English), "Checking…");
    }

    #[test]
    fn a_record_answers_for_the_library_that_is_active() {
        let record = |known: Option<&str>| UpdateCheckRecord {
            last_checked: 0.0,
            known_version: known.map(String::from),
            known_bytes: 0,
            known_label: None,
            known_tag: None,
            known_notes: vec![],
            build: None,
        };
        assert_eq!(Answer::of(&record(Some("v1")), "v1"), Answer::UpToDate);
        assert_eq!(Answer::of(&record(Some("v2")), "v1"), Answer::Available);
        assert_eq!(
            Answer::of(&record(None), "v1"),
            Answer::Failed(FAILED_BEFORE)
        );
    }

    #[test]
    fn a_new_build_asks_at_once_but_only_online_and_enabled() {
        let asked_now = Some(0.0);
        assert!(should_check(1.0, asked_now, true, true, true));
        assert!(!should_check(1.0, asked_now, true, false, true));
        assert!(!should_check(1.0, asked_now, true, true, false));
        assert!(!should_check(1.0, asked_now, false, true, true));
        // A record from before the field is another build's; an unknown running build is not new.
        assert!(is_new_build(Some("b"), None));
        assert!(is_new_build(Some("b"), Some("a")));
        assert!(!is_new_build(Some("b"), Some("b")));
        assert!(!is_new_build(None, Some("a")));
        assert!(!is_new_build(None, None));
    }
}
