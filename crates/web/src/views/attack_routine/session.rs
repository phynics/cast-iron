//! The characters above the router, and their saved record.
//!
//! The record is kept as the Spellcasting worksheet keeps its own (`views/saved_record.rs`): a
//! write goes through only while the stored text is the one this tab last saw. After a change in
//! another tab, this tab stops writing until the reader loads the other tab's characters.

use leptos::{prelude::*, task::spawn_local};

use crate::attack_routine::{Roster, Source, Undo, Worksheet, saved::SavedCharacters};
use crate::views::saved_record::{self, Failure};

use super::editor::Draft;

/// The name is from version 1.0, which saved only weapons.
const KEY: &str = "attack_routine_weapons";
const WHAT: &str = "characters";

#[derive(Clone, Copy)]
pub(crate) struct Session {
    /// The character on screen.
    pub(super) sheet: RwSignal<Worksheet>,
    /// The roll that the reader looks at. `None` is the single attack. It stays while the reader
    /// follows a link to a rule.
    pub(super) chosen: RwSignal<Option<Source>>,
    /// Whether its sum is open in a sheet.
    pub(super) sum_open: RwSignal<bool>,
    /// The weapon form. It is here, because its input outlives the page: Back can lead out of the
    /// tool, and the page of a weapon can ask for another form.
    pub(super) draft: RwSignal<Draft>,
    others: RwSignal<Vec<Worksheet>>,
    undo: RwSignal<Option<Undo>>,
    /// The stored text that this tab last read or wrote. `None` until it is read, and after
    /// another tab has changed it.
    record: RwSignal<Option<Option<String>>>,
    /// The record of the characters as they were read or written. Another text is a change.
    known: StoredValue<String>,
    loading: RwSignal<bool>,
    saving: RwSignal<bool>,
    /// The characters changed while a write was under way.
    again: RwSignal<bool>,
    failure: RwSignal<Option<Failure>>,
}

impl Session {
    pub(crate) fn provide() {
        let session = Self::new();
        provide_context(session);
        crate::views::util::effect(move || {
            let text = session.roster(text);
            if session.record.with(Option::is_some)
                && session.known.with_value(|known| *known != text)
            {
                session.persist();
            }
        });
    }

    fn new() -> Self {
        Self {
            sheet: RwSignal::new(Worksheet::default()),
            chosen: RwSignal::new(Some(Source::Primary(0))),
            sum_open: RwSignal::new(false),
            draft: RwSignal::new(Draft::default()),
            others: RwSignal::new(Vec::new()),
            undo: RwSignal::new(None),
            known: StoredValue::new(text(&Roster::default())),
            record: RwSignal::new(None),
            loading: RwSignal::new(false),
            saving: RwSignal::new(false),
            again: RwSignal::new(false),
            failure: RwSignal::new(None),
        }
    }

    fn roster<T>(self, read: impl FnOnce(&Roster) -> T) -> T {
        read(&Roster {
            current: self.sheet.get(),
            others: self.others.get(),
        })
    }

    fn set_roster(self, roster: Roster) {
        self.others.set(roster.others);
        self.sheet.set(roster.current);
    }

    /// The name of the character on screen, when there is another one.
    pub(super) fn shown_name(self) -> Option<String> {
        if self.others.with(Vec::is_empty) {
            return None;
        }
        let name = self.sheet.with(|sheet| sheet.who.name.trim().to_string());
        Some(if name.is_empty() {
            "Unnamed".into()
        } else {
            name
        })
    }

    /// Runs an action that clears or removes, and keeps one step back from it.
    pub(super) fn act(self, message: &str, change: impl FnOnce(&mut Roster)) {
        let before = untrack(|| self.roster(Roster::clone));
        let mut after = before.clone();
        change(&mut after);
        self.set_roster(after.clone());
        self.undo
            .set(Some(Undo::new(message.into(), before, after)));
    }

    /// The message of the action that can be taken back. A later change ends it.
    pub(super) fn undo_message(self) -> Option<String> {
        self.undo.with(|undo| {
            let undo = undo.as_ref()?;
            let stands =
                (self.sheet).with(|sheet| self.others.with(|others| undo.stands(sheet, others)));
            stands.then(|| undo.message.clone())
        })
    }

    pub(super) fn undo(self) {
        if let Some(undo) = self.undo.try_update(Option::take).flatten() {
            self.set_roster(undo.before);
        }
    }

    /// Whether the characters may change: the record is read and no other tab has changed it. It
    /// stays so while a later visit reads the record again.
    pub(super) fn can_edit(self) -> bool {
        self.record.with(Option::is_some)
    }

    pub(super) fn error(self) -> Option<String> {
        self.failure.with(|failure| match failure.as_ref()? {
            Failure::Validation(message)
            | Failure::Read(message)
            | Failure::Retryable(message) => Some(message.clone()),
            Failure::Corrupt { .. } => Some("Cast Iron couldn't read your saved characters. They may be damaged or from a newer version.".into()),
        })
    }

    pub(super) fn can_retry(self) -> bool {
        self.failure.with(|failure| {
            matches!(
                failure,
                Some(Failure::Validation(_) | Failure::Read(_) | Failure::Retryable(_))
            )
        })
    }

    pub(super) fn corrupt(self) -> Option<(String, String)> {
        self.failure.with(|failure| match failure {
            Some(Failure::Corrupt { message, raw }) => Some((message.clone(), raw.clone())),
            _ => None,
        })
    }

    /// The name of the main weapon of the character on screen, for the Tools page. Nothing when the
    /// record is not read.
    pub(crate) fn main_weapon(self) -> String {
        let name = |sheet: &Worksheet| Some(sheet.main_weapon()?.name.trim().to_string());
        self.sheet.with(name).unwrap_or_default()
    }

    /// Reads the record on a visit, as another tab may have changed it. A write that failed waits
    /// for `Retry`: a read would drop what it holds.
    pub(crate) fn refresh_on_mount(self) {
        if !self.saving.get_untracked() && !untrack(|| self.can_retry()) {
            self.load();
        }
    }

    pub(super) fn retry(self) {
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
            match saved_record::read(KEY, WHAT).await {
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

    /// Takes what a read found. The session can be gone by then: a library that replaces the active
    /// one brings a new Reader with its own.
    fn accept(self, raw: Option<String>) {
        let changed = self
            .record
            .try_with_untracked(|known| known.as_ref() != Some(&raw));
        if changed != Some(true) {
            return;
        }
        let Some(text_read) = &raw else {
            // Nothing is saved yet. What the reader has typed already is a change.
            self.failure.set(None);
            self.record.set(Some(raw));
            return;
        };
        match SavedCharacters::parse(text_read) {
            Ok(saved) => {
                self.failure.set(None);
                let roster = untrack(|| self.roster(Roster::clone)).restore(saved);
                // An older record stays as it is until the reader changes something.
                self.known.set_value(text(&roster));
                self.set_roster(roster);
                self.record.set(Some(raw));
            }
            Err(message) => {
                self.record.set(None);
                self.failure.set(Some(Failure::Corrupt {
                    message,
                    raw: text_read.clone(),
                }));
            }
        }
    }

    /// Writes the characters after a change to them. A change during a write is written after it.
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
                let saved = self.sheet.try_with_untracked(|sheet| {
                    self.others
                        .try_with_untracked(|others| SavedCharacters::of(sheet, others))
                });
                let Some(saved) = saved.flatten() else {
                    return;
                };
                match saved_record::commit(KEY, WHAT, expected.as_deref(), &saved).await {
                    Ok(Some(raw)) => {
                        self.known.try_set_value(raw.clone());
                        expected = Some(raw);
                        self.record.try_set(Some(expected.clone()));
                        if self.again.try_get_untracked() != Some(true) {
                            break;
                        }
                    }
                    Ok(None) => {
                        self.record.try_set(None);
                        self.failure.try_set(Some(Failure::Retryable(
                            "The characters changed in another tab, so your last change was not saved. Retry to load the saved characters.".into(),
                        )));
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

    /// Clears the worksheet and the saved characters, also when the record cannot be read.
    pub(super) fn reset(self) {
        if let Some((_, raw)) = untrack(|| self.corrupt()) {
            self.record.set(Some(Some(raw)));
        }
        let mut roster = untrack(|| self.roster(Roster::clone));
        roster.reset();
        self.set_roster(roster);
        self.undo.set(None);
        self.persist();
    }
}

fn text(roster: &Roster) -> String {
    let saved = SavedCharacters::of(&roster.current, &roster.others);
    serde_json::to_string(&saved).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::attack_routine::Weapon;

    fn stored(name: &str) -> String {
        let mut sheet = Worksheet::default();
        sheet.add_weapon(Weapon {
            name: name.into(),
            base: "1d6".into(),
            ..Weapon::default()
        });
        text(&Roster {
            current: sheet,
            others: Vec::new(),
        })
    }

    #[test]
    fn a_read_takes_new_weapons_and_blocks_a_record_it_cannot_read() {
        Owner::new().with(|| {
            let session = Session::new();
            assert!(!session.can_edit());
            session.accept(None);
            assert!(session.can_edit());

            session.accept(Some(stored("Axe")));
            let name = || session.sheet.with(|s| s.weapons[0].1.name.clone());
            assert_eq!(name(), "Axe");
            // The same text again keeps what is on screen.
            session
                .sheet
                .update(|s| s.weapons[0].1.name = "Edited".into());
            session.accept(Some(stored("Axe")));
            assert_eq!(name(), "Edited");

            session.accept(Some("{broken".into()));
            assert!(!session.can_edit());
            assert!(!session.can_retry());
            assert_eq!(session.corrupt().unwrap().1, "{broken");
        });
    }

    #[test]
    fn an_action_can_be_undone_until_the_next_change() {
        Owner::new().with(|| {
            let session = Session::new();
            session.accept(Some(stored("Axe")));
            session.sheet.update(|s| s.combat.haste = true);
            let clear = || session.act("Turn cleared.", |all| all.current.clear_turn());
            clear();
            assert!(!session.sheet.with(Worksheet::has_turn));
            assert_eq!(session.undo_message().unwrap(), "Turn cleared.");
            session.undo();
            assert!(session.sheet.with(|s| s.combat.haste));
            assert_eq!(session.undo_message(), None);
            clear();
            session.sheet.update(|s| s.who.bab = 3);
            assert_eq!(session.undo_message(), None);
        });
    }

    #[test]
    fn a_read_that_ends_after_the_session_is_gone_is_safe() {
        let owner = Owner::new();
        let session = owner.with(Session::new);
        owner.cleanup();
        session.accept(Some(stored("Axe")));
        session.accept(Some("{broken".into()));
        assert!(session.record.try_get_untracked().is_none());
    }
}
