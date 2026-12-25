//! The worksheet above the router and its saved record. A change is on screen at once, and the
//! record follows it.

use std::collections::BTreeMap;

use cast_iron_schema::EntryId;
use leptos::prelude::*;

use super::spell::Target;
use crate::spellcasting::{Change, ImportBackup, Saved, Transfer, Worksheet};
use crate::views::saved_record::Keeper;
use crate::views::tool::read;

const KEY: &str = crate::store::KEY_SPELLCASTING;
const WHAT: &str = "worksheet";

/// One step back from an action, and what it can put back on screen.
#[derive(Clone)]
struct Undo {
    message: String,
    before: Saved,
    after: Saved,
    /// The slot that the action filled, which the list of spells goes back to.
    slot: Option<Target>,
}

#[derive(Clone, Copy)]
pub struct Session {
    saved: RwSignal<Saved>,
    undo: RwSignal<Option<Undo>>,
    pub(super) keeper: Keeper,
    /// The range and the saving throw of the spells that have had a row, so that a return to the
    /// tool reads no spell file again (#1137).
    pub(super) facts: RwSignal<BTreeMap<EntryId, String>>,
    /// The spell that the reader reads: in a sheet, or beside the levels where there is room. It
    /// stays while the reader follows a link.
    pub(super) spell: RwSignal<Option<Target>>,
    /// What a screen reader hears about the last press.
    pub(super) spoken: RwSignal<Option<String>>,
    /// Why the last change was not made.
    pub(super) refused: RwSignal<Option<&'static str>>,
}

impl Session {
    pub fn provide() {
        let session = Self::new();
        provide_context(session);
        session.keeper.follow();
    }

    fn new() -> Self {
        let saved = RwSignal::new(Saved::default());
        let take = move |raw: String| {
            let next = Saved::parse(Some(&raw))?;
            saved.set(next);
            Ok(())
        };
        let text = read(saved, |saved| {
            serde_json::to_string(saved).unwrap_or_default()
        });
        Self {
            saved,
            facts: RwSignal::new(BTreeMap::new()),
            undo: RwSignal::new(None),
            keeper: Keeper::new(KEY, WHAT, text, on_take(take)),
            spell: RwSignal::new(None),
            spoken: RwSignal::new(None),
            refused: RwSignal::new(None),
        }
    }

    pub fn refresh_on_mount(self) {
        self.keeper.refresh();
    }

    /// `Cleric 3 / Wizard 4`, for the Tools page.
    pub fn short(self) -> Option<String> {
        self.with(Worksheet::short_roster)
            .filter(|_| self.keeper.is_ready())
    }

    /// Reads the worksheet. `None` when there is none.
    pub(super) fn with<V>(self, get: impl FnOnce(&Worksheet) -> V) -> Option<V> {
        self.saved
            .with(|saved| saved.current.as_ref().map(|item| get(&item.worksheet)))
    }

    /// The classes of the copy that the latest import, reset or restore kept. An empty text stands
    /// for a page without a worksheet.
    pub(super) fn backup(self) -> Option<String> {
        self.saved.with(|saved| {
            let backup = saved.before_import.as_ref()?.worksheet.as_ref();
            Some(backup.map_or_else(String::new, |item| item.worksheet.roster_summary()))
        })
    }

    fn next(self, change: Change) -> Result<Worksheet, &'static str> {
        untrack(|| self.with(|sheet| sheet.apply(change))).unwrap_or(Err("There is no worksheet."))
    }

    /// Makes a change that a press on the same place takes back. Returns whether it was made.
    pub(super) fn change(self, change: Change) -> bool {
        let next = self.next(change);
        self.refused.set(next.as_ref().err().copied());
        let Ok(next) = next else { return false };
        self.saved
            .update(|saved| saved.current = Some(Transfer::new(next)));
        true
    }

    /// Makes a change and offers a step back from it.
    pub(super) fn act(
        self,
        message: impl Into<String>,
        change: Change,
        slot: Option<Target>,
    ) -> bool {
        let next = self.next(change);
        self.refused.set(next.as_ref().err().copied());
        let Ok(next) = next else { return false };
        self.put(message.into(), Some(next), slot);
        true
    }

    /// Puts a whole worksheet in the place of this one, with a step back.
    pub(super) fn put(self, message: String, next: Option<Worksheet>, slot: Option<Target>) {
        self.replace(message, slot, |saved| {
            saved.current = next.map(Transfer::new);
        });
    }

    fn replace(self, message: String, slot: Option<Target>, change: impl FnOnce(&mut Saved)) {
        let before = self.saved.get_untracked();
        self.saved.update(change);
        let after = self.saved.get_untracked();
        self.undo.set(Some(Undo {
            message,
            before,
            after,
            slot,
        }));
    }

    /// Opens another worksheet and keeps this one, so that it is never lost.
    pub(super) fn import(self, transfer: Transfer) {
        self.replace("Worksheet imported".into(), None, |saved| {
            saved.replace(Some(transfer));
        });
    }

    pub(super) fn reset(self) {
        self.replace("Worksheet removed".into(), None, |saved| {
            saved.replace(None)
        });
    }

    /// The classes of the worksheet on the page and of the kept copy that an import or a removal
    /// would lose, as the device keeps one.
    pub(super) fn loses(self) -> Option<(String, String)> {
        self.saved.with_untracked(|saved| {
            let current = saved.current.as_ref()?.worksheet.roster_summary();
            Some((current, saved.loses()?.worksheet.roster_summary()))
        })
    }

    /// Exchanges the worksheet and its kept copy.
    pub(super) fn restore_previous(self) {
        self.replace("Previous worksheet restored".into(), None, exchange_backup);
    }

    /// Clears a record that cannot be read.
    pub(super) fn delete(self) {
        self.saved.set(Saved::default());
        self.undo.set(None);
        self.keeper.overwrite();
    }

    /// The message of the action that can be taken back. A later change ends it.
    pub(super) fn undo_message(self) -> Option<String> {
        self.undo.with(|undo| {
            let undo = undo.as_ref()?;
            let stands = self.saved.with(|saved| *saved == undo.after);
            stands.then(|| undo.message.clone())
        })
    }

    /// Takes the last action back, and says which slot it had filled.
    pub(super) fn undo(self) -> Option<Target> {
        let undo = self.undo.try_update(Option::take).flatten()?;
        let mut before = undo.before;
        if let (Some(before), Some(after)) = (&mut before.current, &undo.after.current) {
            before.worksheet.keep_row_keys_from(&after.worksheet);
        }
        self.saved.set(before);
        undo.slot
    }

    pub(super) fn say(self, text: String) {
        self.spoken.set(Some(text));
    }
}

fn on_take(
    take: impl Fn(String) -> Result<(), String> + Send + Sync + 'static,
) -> Callback<String, Result<(), String>> {
    Callback::new(take)
}

fn exchange_backup(saved: &mut Saved) {
    let Some(backup) = saved.before_import.take() else {
        return;
    };
    let replaced = std::mem::replace(&mut saved.current, backup.worksheet);
    saved.before_import = replaced.map(|worksheet| ImportBackup {
        worksheet: Some(worksheet),
    });
}

#[cfg(test)]
mod tests {
    use cast_iron_schema::EntryId;

    use super::*;
    use crate::spellcasting::ClassDraft;

    fn sheet(list: &str) -> Worksheet {
        let mut draft = ClassDraft::new();
        let start = draft.clone();
        draft.choose_list(list.into());
        draft.count(&start, None, 1, 2);
        draft.save(&start, None, None).unwrap()
    }

    #[test]
    fn an_action_can_be_taken_back_until_the_next_change() {
        Owner::new().with(|| {
            let session = Session::new();
            session.put("Created".into(), Some(sheet("Cleric")), None);
            let keys: Vec<u32> = session
                .with(|sheet| sheet.level(1).unwrap().rows.iter().map(|r| r.key).collect())
                .unwrap_or_default();
            assert!(session.act("Removed", Change::Remove(1, keys[0]), None));
            assert_eq!(session.undo_message().unwrap(), "Removed");
            session.undo();
            assert_eq!(
                session.with(|sheet| sheet.level(1).unwrap().rows.len()),
                Some(2)
            );
            assert_eq!(session.undo_message(), None);

            assert!(session.act("Removed", Change::Remove(1, keys[0]), None));
            assert!(session.change(Change::GiveUp(1, keys[1])));
            assert_eq!(session.undo_message(), None);
            // What cannot be done says why and changes nothing.
            assert!(!session.change(Change::GiveUp(1, keys[1])));
            assert!(session.refused.get().is_some());
        });
    }

    #[test]
    fn undo_goes_when_the_record_of_another_tab_comes() {
        Owner::new().with(|| {
            let session = Session::new();
            session.put("Created".into(), Some(sheet("Cleric")), None);
            assert!(session.undo_message().is_some());
            let other = Saved {
                current: Some(Transfer::new(sheet("Druid"))),
                ..Saved::default()
            };
            session.keeper.show(&serde_json::to_string(&other).unwrap());
            assert_eq!(session.undo_message(), None);
            assert_eq!(session.with(Worksheet::roster_summary).unwrap(), "Druid 1");
        });
    }

    #[test]
    fn a_spellbook_says_when_it_is_full() {
        Owner::new().with(|| {
            let session = Session::new();
            let mut full = sheet("Wizard");
            let spell = |at| EntryId::parse(format!("ref/spell/number-{at}")).unwrap();
            full.book = (1..512).map(spell).collect();
            session.put("Created".into(), Some(full), None);
            assert!(session.change(Change::Record(spell(512))));
            assert!(!session.change(Change::Record(spell(513))));
            assert_eq!(
                session.refused.get(),
                Some("A spellbook holds 512 spells at most.")
            );
            assert!(session.act("Removed", Change::Forget(spell(1)), None));
            assert!(session.change(Change::Record(spell(513))));
            assert_eq!(session.refused.get(), None);
        });
    }

    #[test]
    fn the_worksheet_that_leaves_the_page_is_kept() {
        Owner::new().with(|| {
            let session = Session::new();
            session.put("Created".into(), Some(sheet("Cleric")), None);
            session.import(Transfer::new(sheet("Sorcerer")));
            let shown = || session.with(Worksheet::roster_summary);
            assert_eq!(shown().unwrap(), "Sorcerer 1");
            assert_eq!(session.backup().unwrap(), "Cleric 1");
            session.restore_previous();
            assert_eq!(shown().unwrap(), "Cleric 1");
            assert_eq!(session.backup().unwrap(), "Sorcerer 1");
            session.reset();
            assert_eq!(shown(), None);
            assert_eq!(session.backup().unwrap(), "Cleric 1");
            // Nothing is lost while the page is empty, and an import leaves the kept copy there.
            assert_eq!(session.loses(), None);
            session.import(Transfer::new(sheet("Druid")));
            assert_eq!(session.backup().unwrap(), "Cleric 1");
            let lost = session.loses().unwrap();
            assert_eq!((&*lost.0, &*lost.1), ("Druid 1", "Cleric 1"));
            session.undo();
            assert_eq!(shown(), None);
            // An empty page keeps no copy of itself.
            session.restore_previous();
            assert_eq!(shown().unwrap(), "Cleric 1");
            assert_eq!(session.backup(), None);
            session.undo();
            assert_eq!(shown(), None);
        });
    }
}
