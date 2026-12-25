//! The characters above the router, and their saved record. `Keeper` in `views/saved_record.rs`
//! reads and writes it.

use leptos::prelude::*;

use crate::attack_routine::{Roster, Source, Undo, Worksheet, saved::SavedCharacters};
use crate::store;
use crate::views::saved_record::Keeper;

use super::editor::Draft;
use super::picker::Shelf;

const KEY: &str = store::KEY_ATTACK_ROUTINE;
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
    /// The weapons of the library, so that a return to the tool reads no file again (#1137), and
    /// the choice of books that they were read for.
    pub(super) shelf: RwSignal<Shelf>,
    pub(super) shelf_revision: StoredValue<u64>,
    others: RwSignal<Vec<Worksheet>>,
    undo: RwSignal<Option<Undo>>,
    pub(super) keeper: Keeper,
}

impl Session {
    pub(crate) fn provide() {
        let session = Self::new();
        provide_context(session);
        session.keeper.follow();
    }

    fn new() -> Self {
        let sheet = RwSignal::new(Worksheet::default());
        let others = RwSignal::new(Vec::new());
        // A read keeps the options of the turn, which are not saved.
        let take = move |raw: String| {
            let saved = SavedCharacters::parse(&raw)?;
            let roster = untrack(|| Roster {
                current: sheet.get(),
                others: others.get(),
            });
            set_roster(sheet, others, roster.restore(saved));
            Ok(())
        };
        let record = Signal::derive(move || {
            Roster {
                current: sheet.get(),
                others: others.get(),
            }
            .record()
        });
        Self {
            sheet,
            chosen: RwSignal::new(Some(Source::Primary(0))),
            sum_open: RwSignal::new(false),
            draft: RwSignal::new(Draft::default()),
            shelf: RwSignal::new(Shelf::Closed),
            shelf_revision: StoredValue::new(0),
            others,
            undo: RwSignal::new(None),
            keeper: Keeper::new(KEY, WHAT, record, Callback::new(take)),
        }
    }

    fn roster(self) -> Roster {
        Roster {
            current: self.sheet.get(),
            others: self.others.get(),
        }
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
        let before = untrack(|| self.roster());
        let mut after = before.clone();
        change(&mut after);
        set_roster(self.sheet, self.others, after.clone());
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
            set_roster(self.sheet, self.others, undo.before);
        }
    }

    /// The name of the main weapon of the character on screen, for the Tools page. Nothing when the
    /// record is not read.
    pub(crate) fn main_weapon(self) -> String {
        let name = |sheet: &Worksheet| Some(sheet.main_weapon()?.name.trim().to_string());
        self.sheet.with(name).unwrap_or_default()
    }

    /// Reads the record on a visit, as another tab may have changed it.
    pub(crate) fn refresh_on_mount(self) {
        self.keeper.refresh();
    }

    /// Clears the worksheet and the saved characters, also when the record cannot be read.
    pub(super) fn reset(self) {
        let mut roster = untrack(|| self.roster());
        roster.reset();
        set_roster(self.sheet, self.others, roster);
        self.undo.set(None);
        self.keeper.overwrite();
    }
}

fn set_roster(sheet: RwSignal<Worksheet>, others: RwSignal<Vec<Worksheet>>, roster: Roster) {
    others.set(roster.others);
    sheet.set(roster.current);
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
        Roster {
            current: sheet,
            others: Vec::new(),
        }
        .record()
    }

    #[test]
    fn a_read_takes_new_weapons_and_keeps_the_options_of_the_turn() {
        Owner::new().with(|| {
            let session = Session::new();
            session.sheet.update(|s| s.combat.haste = true);
            assert!(session.keeper.show(&stored("Axe")));
            let name = || session.sheet.with(|s| s.weapons[0].1.name.clone());
            assert_eq!(name(), "Axe");
            assert!(session.sheet.with(|s| s.combat.haste));

            assert!(!session.keeper.show("{broken"));
            assert_eq!(session.keeper.corrupt().unwrap().1, "{broken");
            assert_eq!(name(), "Axe");
        });
    }

    #[test]
    fn an_action_can_be_undone_until_the_next_change() {
        Owner::new().with(|| {
            let session = Session::new();
            session.keeper.show(&stored("Axe"));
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
}
