//! The worksheet above the router, and the saved record of its weapons.
//!
//! The record is kept as the Spellcasting worksheet keeps its own (`views/saved_record.rs`): a
//! write goes through only while the stored text is the one this tab last saw. After a change in
//! another tab, this tab stops writing until the reader loads the other tab's weapons.

use leptos::{prelude::*, task::spawn_local};

use crate::attack_routine::{Routine, Source, Worksheet, saved::SavedWeapons};
use crate::views::saved_record::{self, Failure};

const KEY: &str = "attack_routine_weapons";
const WHAT: &str = "weapons";

#[derive(Clone, Copy)]
pub(crate) struct Session {
    pub(super) sheet: RwSignal<Worksheet>,
    pub(super) expanded: RwSignal<Vec<(Routine, Source)>>,
    pub(super) follow_up_open: RwSignal<bool>,
    /// The stored text that this tab last read or wrote. `None` until it is read, and after
    /// another tab has changed it.
    record: RwSignal<Option<Option<String>>>,
    loading: RwSignal<bool>,
    saving: RwSignal<bool>,
    /// The weapons changed while a write was under way.
    again: RwSignal<bool>,
    failure: RwSignal<Option<Failure>>,
}

impl Session {
    pub(crate) fn provide() {
        provide_context(Self {
            sheet: RwSignal::new(Worksheet::default()),
            expanded: RwSignal::new(Vec::new()),
            follow_up_open: RwSignal::new(false),
            record: RwSignal::new(None),
            loading: RwSignal::new(false),
            saving: RwSignal::new(false),
            again: RwSignal::new(false),
            failure: RwSignal::new(None),
        });
    }

    pub(super) fn forget_roll(self, source: Source) {
        let key = (self.sheet.with_untracked(|s| s.routine), source);
        self.expanded
            .update(|list| list.retain(|item| *item != key));
    }

    /// Whether the weapons may change: the record is read and no other tab has changed it.
    pub(super) fn can_edit(self) -> bool {
        !self.loading.get() && self.record.with(Option::is_some)
    }

    pub(super) fn error(self) -> Option<String> {
        self.failure.with(|failure| match failure.as_ref()? {
            Failure::Validation(message)
            | Failure::Read(message)
            | Failure::Retryable(message) => Some(message.clone()),
            Failure::Corrupt { .. } => Some("Cast Iron couldn't read your saved weapons. They may be damaged or from a newer version.".into()),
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

    /// Reads the record on a visit, as another tab may have changed it. A write that failed waits
    /// for `Retry`: a read would drop what it holds.
    pub(super) fn refresh_on_mount(self) {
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
        spawn_local(async move {
            match saved_record::read(KEY, WHAT).await {
                Ok(raw) => self.accept(raw),
                Err(failure) => {
                    self.record.set(None);
                    self.failure.set(Some(failure));
                }
            }
            self.loading.set(false);
        });
    }

    fn accept(self, raw: Option<String>) {
        if self
            .record
            .with_untracked(|known| known.as_ref() == Some(&raw))
        {
            return;
        }
        match SavedWeapons::parse(raw.as_deref()) {
            Ok(saved) => {
                self.failure.set(None);
                self.sheet.update(|sheet| sheet.restore_weapons(saved));
                self.record.set(Some(raw));
            }
            Err(message) => {
                self.record.set(None);
                self.failure.set(Some(Failure::Corrupt {
                    message,
                    raw: raw.unwrap_or_default(),
                }));
            }
        }
    }

    /// Writes the weapons after a change to them. A change during a write is written after it.
    pub(super) fn persist(self) {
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
                self.again.set(false);
                let weapons = self.sheet.with_untracked(Worksheet::saved_weapons);
                match saved_record::commit(KEY, WHAT, expected.as_deref(), &weapons).await {
                    Ok(Some(raw)) => {
                        expected = Some(raw);
                        self.record.set(Some(expected.clone()));
                        if !self.again.get_untracked() {
                            break;
                        }
                    }
                    Ok(None) => {
                        self.record.set(None);
                        self.failure.set(Some(Failure::Retryable(
                            "The weapons changed in another tab, so your last change was not saved. Retry to load the saved weapons.".into(),
                        )));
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

    /// Clears the worksheet and its saved weapons, also when the record cannot be read.
    pub(super) fn reset(self) {
        if let Some((_, raw)) = untrack(|| self.corrupt()) {
            self.record.set(Some(Some(raw)));
        }
        self.sheet.update(Worksheet::reset);
        self.expanded.set(Vec::new());
        self.follow_up_open.set(false);
        self.persist();
    }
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
        serde_json::to_string(&sheet.saved_weapons()).unwrap()
    }

    #[test]
    fn a_read_takes_new_weapons_and_blocks_a_record_it_cannot_read() {
        Owner::new().with(|| {
            Session::provide();
            let session = expect_context::<Session>();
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
}
