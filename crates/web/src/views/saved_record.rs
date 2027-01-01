//! What the tools share to keep a record of the reader's own: read it, replace it only when no
//! other tab has changed it, and never overwrite one that cannot be read.

use crate::ui_language::{UiLanguage, use_ui_language};
use crate::views::tool::ui;
use leptos::{prelude::*, task::spawn_local};

use super::fresh::IntoFresh;
use super::tool::{self, Opener, button, live, memo, on, when, words};
use crate::focus_guard::focus_by_id;
use crate::store;

#[derive(Clone)]
pub enum Failure {
    Read(String),
    Retryable(String),
    Corrupt { message: String, raw: String },
}

/// Reads the stored text.
async fn read(key: &str) -> Result<Option<String>, Failure> {
    store::get_meta::<String>(key)
        .await
        .map_err(|error| Failure::Read(error.to_string()))
}

/// Writes the text if the stored one is still `expected`. Else it writes nothing and gives the
/// stored one, `Some(None)` for no record.
async fn commit_text(
    key: &str,
    expected: Option<&str>,
    raw: &str,
) -> Result<Option<Option<String>>, Failure> {
    store::compare_meta(key, expected, raw)
        .await
        .map_err(|error| Failure::Retryable(error.to_string()))
}

/// The page for a record that cannot be read: what happened, the way out, and the stored text.
pub fn recovery(title: &str, help: &str, actions: AnyView, message: &str, raw: &str) -> AnyView {
    view! {
        <section class="recovery-main">
            <h2>{title.to_string()}</h2>
            <p>{help.to_string()}</p>
            {actions}
            {crate::views::util::recovery_details(format!("{message}\n{raw}"))}
        </section>
    }
    .into_any()
}

/// Keeps the record of a tool: it reads the record on a visit, and writes it after each change. When another tab has changed the record, it puts that one on
/// screen and says so. What is on screen is thus always saved, being saved, or under a failure that
/// `Retry` writes. It knows only texts, so one copy serves every kind of record.
#[derive(Clone, Copy)]
pub(crate) struct Keeper {
    key: &'static str,
    what: &'static str,
    /// What is on screen, as the text of a record.
    text: Signal<String>,
    /// Puts the text of a record on screen, or says why it cannot be read.
    take: Callback<String, Result<(), String>>,
    /// The stored text that this tab last read or wrote. `None` until it is read. A later read that
    /// fails leaves it, so that a sheet that is open then can still save: a write compares the texts.
    record: RwSignal<Option<Option<String>>>,
    /// Whether the page has the saved work on screen. Before that, a change would be lost to the
    /// record that `Retry` finds.
    was_read: RwSignal<bool>,
    /// The text on screen when it was last read or written. Another one is a change.
    known: StoredValue<String>,
    loading: RwSignal<bool>,
    saving: RwSignal<bool>,
    /// There was a change while a write was under way.
    again: RwSignal<bool>,
    failure: RwSignal<Option<Failure>>,
    /// The last change found the record of another tab, which is on screen now.
    replaced: RwSignal<bool>,
}

impl Keeper {
    pub(crate) fn new(
        key: &'static str,
        what: &'static str,
        text: Signal<String>,
        take: Callback<String, Result<(), String>>,
    ) -> Self {
        Self {
            key,
            what,
            text,
            take,
            record: RwSignal::new(None),
            was_read: RwSignal::new(false),
            known: StoredValue::new(text.get_untracked()),
            loading: RwSignal::new(false),
            saving: RwSignal::new(false),
            again: RwSignal::new(false),
            failure: RwSignal::new(None),
            replaced: RwSignal::new(false),
        }
    }

    /// Writes each change from now on.
    pub(crate) fn follow(self) {
        super::util::effect(move || {
            let text = self.text.get();
            if self.record.with(Option::is_some) && self.known.with_value(|known| *known != text) {
                self.persist();
            }
        });
    }

    /// Whether the screen has a change that is not saved.
    fn is_unsaved(self) -> bool {
        let text = self.text.get_untracked();
        self.record.with_untracked(Option::is_some) && self.known.with_value(|known| *known != text)
    }

    /// Whether the page can show the saved work. It stays so when a write fails. A read that fails
    /// closes the tool until `Retry`, as nobody knows whether another tab has changed the record.
    pub(crate) fn is_ready(self) -> bool {
        let unread = |failure: &Option<Failure>| {
            matches!(failure, Some(Failure::Read(_) | Failure::Corrupt { .. }))
        };
        self.was_read.get() && !self.failure.with(unread)
    }

    pub(crate) fn has_failed(self) -> bool {
        self.failure.with(Option::is_some)
    }

    pub(crate) fn corrupt(self) -> Option<(String, String)> {
        self.failure.with(|failure| match failure {
            Some(Failure::Corrupt { message, raw }) => Some((message.clone(), raw.clone())),
            _ => None,
        })
    }

    fn can_retry(self) -> bool {
        self.failure
            .with(|failure| !matches!(failure, None | Some(Failure::Corrupt { .. })))
    }

    fn error(self, language: UiLanguage) -> String {
        self.failure.with(|failure| match (language, failure) {
            (UiLanguage::English, None) if self.replaced.get() => format!(
                "The {0} changed in another tab, so your last change was not saved. This page now shows the saved {0}.",
                self.what
            ),
            (UiLanguage::German, None) if self.replaced.get() =>
                "Die Daten wurden in einem anderen Tab geändert. Deine letzte Änderung wurde deshalb nicht gespeichert. Hier siehst du den gespeicherten Stand.".into(),
            (_, None) => String::new(),
            (UiLanguage::English, Some(Failure::Read(detail))) =>
                format!("Could not read the saved {}. {detail}", self.what),
            (UiLanguage::German, Some(Failure::Read(detail))) =>
                format!("Die gespeicherten Daten konnten nicht gelesen werden. {detail}"),
            (UiLanguage::English, Some(Failure::Retryable(detail))) =>
                format!("Could not save the {}. {detail}", self.what),
            (UiLanguage::German, Some(Failure::Retryable(detail))) =>
                format!("Die Daten konnten nicht gespeichert werden. {detail}"),
            (UiLanguage::English, Some(Failure::Corrupt { .. })) => format!(
                "Cast Iron couldn't read your saved {}. The data may be damaged or from a newer version.",
                self.what
            ),
            (UiLanguage::German, Some(Failure::Corrupt { .. })) =>
                "Cast Iron konnte die gespeicherten Daten nicht lesen. Sie sind möglicherweise beschädigt oder stammen aus einer neueren Version.".into(),
        })
    }

    /// Reads the record on a visit, as another tab may have changed it. A write that failed waits
    /// for `Retry`: a read would drop what it holds.
    pub(crate) fn refresh(self) {
        if !self.saving.get_untracked() && !self.is_unsaved() {
            self.load();
        }
    }

    fn retry(self) {
        if self.is_unsaved() {
            self.persist();
        } else {
            self.load();
        }
    }

    fn load(self) {
        if self.loading.get_untracked() {
            return;
        }
        self.loading.set(true);
        // After a reload the page keeps its place until the rows of the first read are there.
        let first = self.record.with_untracked(Option::is_none);
        let part = first.then(crate::route::late_part);
        spawn_local(async move {
            self.read_now().await;
            self.loading.try_set(false);
            drop(part);
        });
    }

    async fn read_now(self) {
        match read(self.key).await {
            Ok(raw) => self.accept(raw),
            Err(failure) => {
                self.failure.try_set(Some(failure));
            }
        }
    }

    /// [`Self::refresh`] for a page that waits for the record before it draws.
    pub(crate) async fn refreshed(self) {
        if !self.saving.get_untracked() && !self.is_unsaved() {
            self.read_now().await;
        }
    }

    /// Takes what a read found. The page can be gone by then: a library that replaces the active
    /// one brings a new Reader with its own records.
    fn accept(self, raw: Option<String>) {
        let changed = self
            .record
            .try_with_untracked(|known| known.as_ref() != Some(&raw));
        match changed {
            None => return,
            Some(false) => {
                // The read that failed before did not hide a change, and nothing waits for `Retry`.
                let of_read = self
                    .failure
                    .with_untracked(|failure| matches!(failure, Some(Failure::Read(_))));
                if of_read || !self.is_unsaved() {
                    self.failure.set(None);
                }
                return;
            }
            Some(true) => {}
        }
        // Without a record, what the reader has done already is a change.
        if let Some(stored) = &raw
            && !self.show(stored)
        {
            return;
        }
        self.failure.set(None);
        self.replaced.set(false);
        self.was_read.set(true);
        self.record.set(Some(raw));
    }

    /// Puts a stored text on screen. Returns whether it can be read.
    pub(crate) fn show(self, stored: &str) -> bool {
        if let Err(message) = self.take.run(stored.into()) {
            let raw = stored.into();
            self.record.set(None);
            self.failure.set(Some(Failure::Corrupt { message, raw }));
            return false;
        }
        // An older record stays as it is until the reader changes something.
        self.known.set_value(self.text.get_untracked());
        true
    }

    /// Takes the record of another tab that a write found. The change on screen gives way to it, and
    /// the page says so: nothing that the reader does next is lost.
    fn give_way(self, stored: String) {
        if self.show(&stored) {
            self.record.set(Some(Some(stored)));
            self.replaced.set(true);
        }
    }

    /// Writes what is on screen. A change during a write is written after it.
    fn persist(self) {
        if self.saving.get_untracked() {
            self.again.set(true);
            return;
        }
        let Some(mut expected) = self.record.get_untracked() else {
            return;
        };
        self.saving.set(true);
        self.failure.set(None);
        self.replaced.set(false);
        spawn_local(async move {
            loop {
                self.again.try_set(false);
                let Some(text) = self.text.try_get_untracked() else {
                    return;
                };
                let wrote = commit_text(self.key, expected.as_deref(), &text).await;
                if self.record.try_with_untracked(|_| ()).is_none() {
                    return;
                }
                match wrote {
                    Ok(None) => {
                        self.known.set_value(text.clone());
                        expected = Some(text);
                        self.record.set(Some(expected.clone()));
                        if !self.again.get_untracked() {
                            break;
                        }
                    }
                    // The record is gone, so there is nothing to give way to.
                    Ok(Some(None)) => expected = None,
                    Ok(Some(Some(stored))) => {
                        self.give_way(stored);
                        break;
                    }
                    Err(failure) => {
                        self.failure.set(Some(failure));
                        break;
                    }
                }
            }
            self.saving.set(false);
        });
    }

    /// Writes what is on screen over a record that cannot be read.
    pub(crate) fn overwrite(self) {
        if let Some((_, raw)) = untrack(|| self.corrupt()) {
            self.was_read.set(true);
            self.record.set(Some(Some(raw)));
        }
        self.persist();
    }

    /// What went wrong with the record, and the way out. `title` is the id of what takes the focus
    /// when the button goes away, and `delete` asks before it deletes.
    pub(crate) fn problems(self, title: &'static str, delete: Callback<Opener>) -> AnyView {
        let retry = button(
            "btn",
            ui("Retry", "Erneut versuchen"),
            on(move |_| {
                focus_by_id(title);
                self.retry();
            }),
        );
        let corrupt = memo(move || self.corrupt());
        let language = use_ui_language();
        let unreadable = live(move || {
            let parts = corrupt.get().map(|(message, raw)| {
                let what = self.what;
                let (action, heading, help) = match language.get() {
                    UiLanguage::English => (
                        format!("Delete saved {what}"),
                        format!("Your saved {what} can't be read"),
                        format!("Copy the saved data below if you want to keep a copy, then delete the saved {what} to start fresh."),
                    ),
                    UiLanguage::German => (
                        "Gespeicherte Daten löschen".into(),
                        "Gespeicherte Daten konnten nicht gelesen werden".into(),
                        "Kopiere die unten stehenden Daten, wenn du sie behalten möchtest. Lösche anschließend die gespeicherten Daten, um neu anzufangen.".into(),
                    ),
                };
                let delete = button("btn", action, delete);
                recovery(
                    &heading,
                    &help,
                    view! { <div class="actions">{delete}</div> }.into_any(),
                    &message,
                    &raw,
                )
            });
            parts.into_any()
        });
        let reload = button(
            "btn",
            ui("Reload", "Neu laden"),
            on(|_| {
                if let Some(window) = web_sys::window() {
                    let _ = window.location().reload();
                }
            }),
        );
        let error = tool::derive(move || self.error(language.get()));
        // Both follow `failure`, which changes after each new try at the connection.
        let lost = move || self.can_retry() && store::connection_lost();
        view! {
            <div class="tool-notices">
                <p class="error" role="alert" hidden=move || error.with(String::is_empty)>{words(error)}</p>
                {when(tool::derive(move || self.can_retry() && !lost()), vec![retry])}
                {when(tool::derive(lost), vec![reload])}
                {unreadable}
            </div>
        }
        .into_fresh()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A record that is one word on screen. `!` cannot be read.
    fn keeper() -> (Keeper, RwSignal<String>) {
        let word = RwSignal::new(String::new());
        let take = on_take(word);
        let text = Signal::derive(move || word.get());
        (Keeper::new("test", "words", text, take), word)
    }

    fn on_take(word: RwSignal<String>) -> Callback<String, Result<(), String>> {
        Callback::new(move |raw: String| {
            if raw == "!" {
                return Err("No word.".into());
            }
            word.set(raw);
            Ok(())
        })
    }

    #[test]
    fn a_read_takes_a_new_text_and_never_writes_over_one_it_cannot_read() {
        Owner::new().with(|| {
            let (keeper, word) = keeper();
            assert!(!keeper.is_ready());
            // Nothing is saved yet: what the reader did before the read ended is a change.
            word.set("early".into());
            keeper.accept(None);
            assert!(keeper.is_unsaved());
            assert_ne!(keeper.known.get_value(), "early");

            keeper.accept(Some("axe".into()));
            assert_eq!(word.get(), "axe");
            assert_eq!(keeper.known.get_value(), "axe");
            // The same text again keeps what is on screen.
            word.set("edited".into());
            keeper.accept(Some("axe".into()));
            assert_eq!(word.get(), "edited");

            keeper.accept(Some("!".into()));
            assert!(!keeper.is_unsaved() && !keeper.is_ready() && !keeper.can_retry());
            assert_eq!(keeper.corrupt().unwrap().1, "!");
            assert!(keeper.error(UiLanguage::English).contains("saved words"));
            assert_eq!(word.get(), "edited");
        });
    }

    #[test]
    fn nothing_can_be_edited_before_the_first_read() {
        Owner::new().with(|| {
            let (keeper, _) = keeper();
            (keeper.failure).set(Some(Failure::Read("Could not read.".into())));
            assert!(!keeper.is_ready() && keeper.can_retry());
            keeper.accept(Some("axe".into()));
            assert!(keeper.is_ready() && !keeper.can_retry());
        });
    }

    #[test]
    fn a_later_read_that_fails_closes_the_tool_and_loses_no_change() {
        Owner::new().with(|| {
            let (keeper, word) = keeper();
            keeper.accept(Some("axe".into()));
            (keeper.failure).set(Some(Failure::Read("Could not read.".into())));
            assert!(!keeper.is_ready() && keeper.can_retry());
            // A sheet that was open can still make a change, which has a record to compare with.
            word.set("bow".into());
            assert!(keeper.is_unsaved());
            // A read that finds the same record opens the tool and keeps the change.
            keeper.accept(Some("axe".into()));
            assert!(keeper.is_ready() && !keeper.can_retry() && keeper.is_unsaved());
            assert_eq!(word.get(), "bow");
        });
    }

    #[test]
    fn a_change_gives_way_to_the_record_of_another_tab() {
        Owner::new().with(|| {
            let (keeper, word) = keeper();
            keeper.accept(Some("axe".into()));
            word.set("bow".into());
            keeper.give_way("club".into());
            assert_eq!(word.get(), "club");
            assert!(keeper.is_ready() && !keeper.is_unsaved() && !keeper.can_retry());
            assert!(
                keeper
                    .error(UiLanguage::English)
                    .contains("changed in another tab")
            );
            // The next change has the record of the other tab to compare with.
            assert_eq!(keeper.record.get(), Some(Some("club".into())));

            word.set("bow".into());
            keeper.give_way("!".into());
            assert!(!keeper.is_ready() && !keeper.is_unsaved());
            assert_eq!(keeper.corrupt().unwrap().1, "!");
        });
    }

    #[test]
    fn a_read_that_ends_after_the_page_is_gone_is_safe() {
        let owner = Owner::new();
        let (keeper, _) = owner.with(keeper);
        owner.cleanup();
        keeper.accept(Some("axe".into()));
        assert!(keeper.record.try_get_untracked().is_none());
    }
}
