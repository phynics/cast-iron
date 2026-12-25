//! The encounters above the router and their saved record.

use leptos::prelude::*;

use super::by_cr::PutAway;
use crate::encounter::saved::{Creature, Encounter, Encounters, Outcome};
use crate::store;
use crate::views::saved_record::Keeper;
use crate::views::tool::{derive, on, read};

/// The saved things, as the messages name them.
const WHAT: &str = "encounters";

/// A sheet with a link, which is there again when the reader comes back.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Open {
    Creature(u32),
    Sum,
}

/// The step back from an action that removes.
#[derive(Clone)]
struct Undo {
    message: String,
    before: Encounters,
    after: Encounters,
}

#[derive(Clone, Copy)]
pub(crate) struct Session {
    pub(super) saved: RwSignal<Encounters>,
    undo: RwSignal<Option<Undo>>,
    pub(super) keeper: Keeper,
    pub(super) sheet: RwSignal<Option<Open>>,
    pub(super) put_away: RwSignal<Option<PutAway>>,
}

impl Session {
    pub(crate) fn provide() {
        let session = Self::new();
        provide_context(session);
        session.keeper.follow();
    }

    fn new() -> Self {
        let saved = RwSignal::new(Encounters::default());
        let take = move |raw: String| {
            saved.set(Encounters::parse(&raw)?);
            Ok(())
        };
        Self {
            saved,
            undo: RwSignal::new(None),
            keeper: Keeper::new(
                store::KEY_ENCOUNTER_BUILDER,
                WHAT,
                read(saved, Encounters::text),
                Callback::new(take),
            ),
            sheet: RwSignal::new(None),
            put_away: RwSignal::new(None),
        }
    }

    /// `CR 8`, for the Tools page.
    pub(crate) fn short(self) -> String {
        self.saved.with(Encounters::short)
    }

    /// Reads the record on a visit.
    pub(crate) fn refresh_on_mount(self) {
        self.keeper.refresh();
    }

    pub(super) fn result(self) -> Outcome {
        self.saved.with(|saved| saved.open().result())
    }

    /// Removes a creature.
    pub(super) fn remove(self, id: u32) {
        let name = |saved: &Encounters| saved.open().creature(id).map(Creature::shown_name);
        if let Some(name) = self.saved.with_untracked(name) {
            self.act(format!("Removed {name}"), |saved| {
                saved.open_mut().remove(id)
            });
        }
    }

    /// Opens a new encounter.
    pub(super) fn add(self) {
        self.act("New encounter".into(), Encounters::add);
    }

    pub(super) fn duplicate(self) {
        let name = self.shown_name();
        self.act(format!("Duplicated {name}"), Encounters::duplicate);
    }

    /// Removes the encounter on screen.
    pub(super) fn remove_open(self) {
        let name = self.shown_name();
        self.act(format!("Removed {name}"), Encounters::remove_open);
    }

    fn shown_name(self) -> String {
        (self.saved).with_untracked(|saved| saved.open().shown_name())
    }

    /// Changes the encounters, and keeps one step back.
    fn act(self, message: String, change: impl FnOnce(&mut Encounters)) {
        let before = self.saved.get_untracked();
        self.saved.update(change);
        let after = self.saved.get_untracked();
        self.undo.set(Some(Undo {
            message,
            before,
            after,
        }));
    }

    /// The message of the action that can be taken back. A later change ends it.
    pub(super) fn undo_message(self) -> Option<String> {
        self.undo.with(|undo| {
            let undo = undo.as_ref()?;
            let stands = self.saved.with(|saved| *saved == undo.after);
            stands.then(|| undo.message.clone())
        })
    }

    pub(super) fn undo(self) {
        if let Some(undo) = self.undo.try_update(Option::take).flatten() {
            self.saved.set(undo.before);
        }
    }

    /// Clears the saved encounters, also when the record cannot be read.
    pub(super) fn reset(self) {
        self.saved.set(Encounters::default());
        self.undo.set(None);
        self.keeper.overwrite();
    }

    /// `read` for the encounter on screen.
    pub(super) fn of<V: Send + Sync + 'static>(self, get: fn(&Encounter) -> V) -> Signal<V> {
        derive(move || self.saved.with(|saved| get(saved.open())))
    }

    /// `write` for the encounter on screen.
    pub(super) fn change<V: Send + Sync + 'static>(
        self,
        set: fn(&mut Encounter, V),
    ) -> Callback<V> {
        on(move |value| self.saved.update(|saved| set(saved.open_mut(), value)))
    }

    /// `read` for one creature.
    pub(super) fn of_creature<V: Default + Send + Sync + 'static>(
        self,
        id: u32,
        get: fn(&Creature) -> V,
    ) -> Signal<V> {
        derive(move || {
            let read = |saved: &Encounters| saved.open().creature(id).map(get);
            self.saved.with(read).unwrap_or_default()
        })
    }

    /// `write` for one creature.
    pub(super) fn change_creature<V: Send + Sync + 'static>(
        self,
        id: u32,
        set: fn(&mut Creature, V),
    ) -> Callback<V> {
        on(move |value| {
            self.saved.update(|saved| {
                if let Some(creature) = saved.open_mut().creature_mut(id) {
                    set(creature, value);
                }
            });
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::encounter::Cr;

    #[test]
    fn a_removed_creature_comes_back_until_the_next_change() {
        Owner::new().with(|| {
            let session = Session::new();
            session.saved.update(|saved| {
                saved.add_by_cr("Pit", Cr::ONE, 1);
                saved.add_by_cr("Ogre", Cr::HIGHEST, 2);
            });
            let order = || session.saved.with(|saved| saved.open().order());
            let ids = order();
            session.remove(ids[0]);
            assert_eq!(order(), ids[1..]);
            assert_eq!(session.undo_message().unwrap(), "Removed Ogre");
            session.undo();
            assert_eq!(order(), ids);
            assert_eq!(session.undo_message(), None);

            session.remove(ids[0]);
            (session.change_creature(ids[1], Creature::set_number)).run(4);
            assert_eq!(session.undo_message(), None);
            assert_eq!(session.short(), "CR 5");

            session.add();
            assert_eq!(session.short(), "");
            assert_eq!(session.undo_message().unwrap(), "New encounter");
            session.undo();
            assert_eq!(session.short(), "CR 5");
            let kept = session.saved.get_untracked();
            session.remove_open();
            assert_eq!(session.undo_message().unwrap(), "Removed 4 × Pit");
            assert!(session.saved.with(|saved| saved.open().is_blank()));
            session.undo();
            assert_eq!(session.saved.get_untracked(), kept);
        });
    }
}
