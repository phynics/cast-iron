//! What the tools share to keep a record of the reader's own: read it, replace it only when no
//! other tab has changed it, and never overwrite one that cannot be read.

use leptos::{prelude::*, task::spawn_local};
use serde::Serialize;

use super::fresh::IntoFresh;
use super::tool::{self, Opener, button, live, memo, on, when, words};
use crate::focus_guard::focus_by_id;
use crate::store;

#[derive(Clone)]
pub enum Failure {
    Validation(String),
    Read(String),
    Retryable(String),
    Corrupt { message: String, raw: String },
}

/// Reads the stored text. `what` names the record in a failure: `worksheet`.
pub async fn read(key: &str, what: &str) -> Result<Option<String>, Failure> {
    store::get_meta::<String>(key)
        .await
        .map_err(|error| Failure::Read(format!("Could not read the saved {what}. {error}")))
}

/// Writes the record if the stored text is still `expected`, and gives the text it wrote. `None`
/// says that another tab has changed the record, and that nothing was written.
pub async fn commit<T: Serialize>(
    key: &str,
    what: &str,
    expected: Option<&str>,
    record: &T,
) -> Result<Option<String>, Failure> {
    let raw = serde_json::to_string(record)
        .map_err(|error| Failure::Validation(format!("Could not encode the {what}. {error}")))?;
    commit_text(key, what, expected, raw).await
}

async fn commit_text(
    key: &str,
    what: &str,
    expected: Option<&str>,
    raw: String,
) -> Result<Option<String>, Failure> {
    let matches = store::compare_meta(key, expected, &raw)
        .await
        .map_err(|error| Failure::Retryable(format!("Could not save the {what}. {error}")))?;
    Ok(matches.then_some(raw))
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

/// Keeps the record of a tool as the attack routine keeps its own: it reads the record on a visit,
/// writes it after each change, and stops writing when another tab has changed it. It knows only
/// texts, so one copy serves every kind of record.
#[derive(Clone, Copy)]
pub(crate) struct Keeper {
    key: &'static str,
    what: &'static str,
    /// What is on screen, as the text of a record.
    text: Signal<String>,
    /// Puts the text of a record on screen, or says why it cannot be read.
    take: Callback<String, Result<(), String>>,
    /// The stored text that this tab last read or wrote. `None` until it is read, and after
    /// another tab has changed it.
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
        }
    }

    /// Writes each change from now on.
    pub(crate) fn follow(self) {
        super::util::effect(move || {
            let text = self.text.get();
            if self.can_edit() && self.known.with_value(|known| *known != text) {
                self.persist();
            }
        });
    }

    /// Whether the record is read and no other tab has changed it. It stays so while a later visit
    /// reads the record again.
    fn can_edit(self) -> bool {
        self.record.with(Option::is_some)
    }

    /// Whether the page can show the saved work. It stays so when a later read or a write fails.
    pub(crate) fn is_ready(self) -> bool {
        self.was_read.get() && self.corrupt().is_none()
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

    fn error(self) -> String {
        self.failure.with(|failure| match failure {
            None => String::new(),
            Some(
                Failure::Validation(message) | Failure::Read(message) | Failure::Retryable(message),
            ) => message.clone(),
            Some(Failure::Corrupt { .. }) => format!(
                "Cast Iron couldn't read your saved {}. The data may be damaged or from a newer version.",
                self.what
            ),
        })
    }

    /// Reads the record on a visit, as another tab may have changed it. A write that failed waits
    /// for `Retry`: a read would drop what it holds.
    pub(crate) fn refresh(self) {
        if !self.saving.get_untracked() && !untrack(|| self.can_retry()) {
            self.load();
        }
    }

    fn retry(self) {
        if self.record.with_untracked(Option::is_some) {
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
        let part = untrack(|| !self.can_edit()).then(crate::route::late_part);
        spawn_local(async move {
            match read(self.key, self.what).await {
                Ok(raw) => self.accept(raw),
                Err(failure) => {
                    self.record.try_set(None);
                    self.failure.try_set(Some(failure));
                }
            }
            self.loading.try_set(false);
            drop(part);
        });
    }

    /// Takes what a read found. The page can be gone by then: a library that replaces the active
    /// one brings a new Reader with its own records.
    fn accept(self, raw: Option<String>) {
        let changed = self
            .record
            .try_with_untracked(|known| known.as_ref() != Some(&raw));
        if changed != Some(true) {
            return;
        }
        // Without a record, what the reader has done already is a change.
        if let Some(stored) = &raw {
            if let Err(message) = self.take.run(stored.clone()) {
                let raw = stored.clone();
                self.record.set(None);
                self.failure.set(Some(Failure::Corrupt { message, raw }));
                return;
            }
            // An older record stays as it is until the reader changes something.
            self.known.set_value(self.text.get_untracked());
        }
        self.failure.set(None);
        self.was_read.set(true);
        self.record.set(Some(raw));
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
        spawn_local(async move {
            loop {
                self.again.try_set(false);
                let Some(text) = self.text.try_get_untracked() else {
                    return;
                };
                match commit_text(self.key, self.what, expected.as_deref(), text).await {
                    Ok(Some(raw)) => {
                        self.known.try_set_value(raw.clone());
                        expected = Some(raw);
                        self.record.try_set(Some(expected.clone()));
                        if self.again.try_get_untracked() != Some(true) {
                            break;
                        }
                    }
                    Ok(None) => {
                        let what = self.what;
                        self.record.try_set(None);
                        self.failure.try_set(Some(Failure::Retryable(format!(
                            "The {what} changed in another tab, so your last change was not saved. Retry to load the saved {what}."
                        ))));
                        break;
                    }
                    Err(failure) => {
                        self.failure.try_set(Some(failure));
                        break;
                    }
                }
            }
            self.saving.try_set(false);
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
            "Retry",
            on(move |_| {
                focus_by_id(title);
                self.retry();
            }),
        );
        let corrupt = memo(move || self.corrupt());
        let unreadable = live(move || {
            let parts = corrupt.get().map(|(message, raw)| {
                let what = self.what;
                let delete = button("btn", format!("Delete saved {what}"), delete);
                recovery(
                    &format!("Your saved {what} can't be read"),
                    &format!("Copy the saved data below if you want to keep a copy, then delete the saved {what} to start fresh."),
                    view! { <div class="actions">{delete}</div> }.into_any(),
                    &message,
                    &raw,
                )
            });
            parts.into_any()
        });
        let error = tool::derive(move || self.error());
        view! {
            <div class="tool-notices">
                <p class="error" role="alert" hidden=move || error.with(String::is_empty)>{words(error)}</p>
                {when(tool::derive(move || self.can_retry()), vec![retry])}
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
            assert!(keeper.can_edit());
            assert_ne!(keeper.known.get_value(), "early");

            keeper.accept(Some("axe".into()));
            assert_eq!(word.get(), "axe");
            assert_eq!(keeper.known.get_value(), "axe");
            // The same text again keeps what is on screen.
            word.set("edited".into());
            keeper.accept(Some("axe".into()));
            assert_eq!(word.get(), "edited");

            keeper.accept(Some("!".into()));
            assert!(!keeper.can_edit() && !keeper.is_ready() && !keeper.can_retry());
            assert_eq!(keeper.corrupt().unwrap().1, "!");
            assert!(keeper.error().contains("saved words"));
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
            assert!(keeper.is_ready());
            // The saved work is on screen already, so it stays there.
            keeper.record.set(None);
            (keeper.failure).set(Some(Failure::Retryable("Changed.".into())));
            assert!(keeper.is_ready());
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
