//! The worksheet records choices and expenditures without deciding casting legality.

use cast_iron_schema::EntryId;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

pub const MAX_COUNT: u8 = 99;
pub const MAX_REFERENCES: usize = 512;
// The limit accommodates a worksheet filled to the row and text limits, including
// JSON escaping and multi-byte labels.
pub const MAX_TRANSFER_BYTES: usize = 4 * 1024 * 1024;
pub const VERSION: u8 = 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Style {
    Individual,
    Known,
    Hybrid,
}

impl Style {
    pub const ALL: [Self; 3] = [Self::Individual, Self::Known, Self::Hybrid];

    pub fn label(self) -> &'static str {
        match self {
            Self::Individual => "Individual slots",
            Self::Known => "Known spells",
            Self::Hybrid => "Prepared spells with shared slots",
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SlotNotes {
    pub label: String,
    pub nonconvertible: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Row {
    pub key: u32,
    pub spell: Option<EntryId>,
    pub spent: bool,
    pub notes: SlotNotes,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Level {
    pub number: u8,
    pub capacity: u8,
    pub used: u8,
    pub rows: Vec<Row>,
}

impl Level {
    pub fn spent(&self) -> usize {
        usize::from(self.used) + self.rows.iter().filter(|row| row.spent).count()
    }

    pub fn balance(&self, style: Style) -> String {
        if self.number == 0 {
            return "Reusable".into();
        }
        if style != Style::Individual {
            return format!(
                "{} of {} slots available",
                self.capacity - self.used,
                self.capacity
            );
        }
        let open = self.rows.iter().filter(|row| row.spell.is_none()).count();
        let spent = self.spent();
        format!(
            "{} ready, {open} open, {spent} spent",
            self.rows.len() - open - spent
        )
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Conversion {
    pub key: u32,
    pub spell: EntryId,
    pub minimum: u8,
    pub source: String,
    pub conditions: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Worksheet {
    pub style: Style,
    pub list: String,
    pub show_book: bool,
    pub levels: Vec<Level>,
    pub book: Vec<EntryId>,
    pub conversions: Vec<Conversion>,
    next_key: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Transfer {
    version: u8,
    pub worksheet: Worksheet,
}

impl Transfer {
    pub fn new(worksheet: Worksheet) -> Self {
        Self {
            version: VERSION,
            worksheet,
        }
    }

    pub fn parse(text: &str) -> Result<Self, &'static str> {
        check(
            text.len() <= MAX_TRANSFER_BYTES,
            "Worksheet data is too large.",
        )?;
        let transfer: Self = serde_json::from_str(text).map_err(|_| "Invalid worksheet data.")?;
        transfer.validate()?;
        Ok(transfer)
    }

    pub fn validate(&self) -> Result<(), &'static str> {
        check(self.version == VERSION, "Unsupported worksheet version.")?;
        self.worksheet.validate()
    }
}

/// One record commits the replacement and its recovery copy together.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Saved {
    pub current: Option<Transfer>,
    pub before_import: Option<ImportBackup>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ImportBackup {
    pub worksheet: Option<Transfer>,
}

impl Saved {
    pub fn parse(raw: Option<&str>) -> Result<Self, String> {
        let Some(raw) = raw else {
            return Ok(Self::default());
        };
        let saved: Self =
            serde_json::from_str(raw).map_err(|_| "The saved worksheet is invalid.".to_owned())?;
        saved
            .validate()
            .map_err(|error| format!("The saved worksheet is invalid. {error}"))?;
        Ok(saved)
    }

    pub fn validate(&self) -> Result<(), &'static str> {
        for transfer in [
            self.current.as_ref(),
            self.before_import
                .as_ref()
                .and_then(|backup| backup.worksheet.as_ref()),
        ]
        .into_iter()
        .flatten()
        {
            transfer.validate()?;
        }
        Ok(())
    }
}

#[derive(Clone)]
pub enum Change {
    Settings { list: String, show_book: bool },
    AddLevel(u8, u8),
    RemoveLevel(u8),
    AddRow(u8, Option<EntryId>),
    Assign(u8, u32, EntryId),
    LeaveOpen(u8, u32),
    Notes(u8, u32, SlotNotes),
    Remove(u8, u32),
    Capacity(u8, u8),
    Expend(u8, u32),
    ExpendPool(u8),
    Restore(u8, u32),
    RestoreAll,
    Record(EntryId),
    Forget(EntryId),
    Conversion(Conversion),
    AddConversions(Vec<Conversion>),
    RemoveConversion(u32),
}

fn check(ok: bool, message: &'static str) -> Result<(), &'static str> {
    ok.then_some(()).ok_or(message)
}

fn valid_id(id: &EntryId) -> bool {
    id.as_str().len() <= 200
        && EntryId::parse(id.as_str()).is_ok()
        && (!id.as_str().starts_with("ref/")
            || id.as_str().starts_with("ref/spell/")
            || id.as_str().starts_with("ref/carried/"))
}

impl Worksheet {
    pub fn new(
        style: Style,
        list: String,
        show_book: bool,
        level: u8,
        capacity: u8,
        cantrips: bool,
    ) -> Result<Self, &'static str> {
        let mut worksheet = Self {
            style,
            list,
            show_book,
            levels: Vec::new(),
            book: Vec::new(),
            conversions: Vec::new(),
            next_key: 1,
        };
        worksheet.add_level(level, capacity)?;
        if cantrips {
            worksheet.add_level(0, 0)?;
        }
        worksheet.validate()?;
        Ok(worksheet)
    }

    fn validate(&self) -> Result<(), &'static str> {
        check(
            (1..=10).contains(&self.levels.len())
                && self.levels.iter().any(|level| level.number > 0)
                && self.list.chars().count() <= 100
                && !self.list.starts_with('#')
                && self.next_key > 0
                && self.book.len() <= MAX_REFERENCES
                && self.conversions.len() <= MAX_REFERENCES,
            "Invalid worksheet limits.",
        )?;
        let mut levels = BTreeSet::new();
        let mut keys = BTreeSet::new();
        let mut book = BTreeSet::new();
        for id in &self.book {
            check(
                valid_id(id) && book.insert(id),
                "Invalid or duplicate spellbook entry.",
            )?;
        }
        for level in &self.levels {
            let individual = self.individual(level.number);
            let shared = level.number > 0 && !individual;
            check(
                level.number <= 9
                    && levels.insert(level.number)
                    && level.rows.len() <= usize::from(MAX_COUNT)
                    && level.capacity <= MAX_COUNT
                    && level.used <= level.capacity
                    && (shared || level.capacity == 0),
                "Invalid or duplicate spell level.",
            )?;
            let mut spells = BTreeSet::new();
            for row in &level.rows {
                check(
                    row.key > 0
                        && row.key < self.next_key
                        && keys.insert(row.key)
                        && row.notes.label.chars().count() <= 100
                        && (!row.spent || individual && row.spell.is_some())
                        && (individual || row.spell.is_some() && !row.notes.nonconvertible)
                        && row
                            .spell
                            .as_ref()
                            .is_none_or(|id| valid_id(id) && (individual || spells.insert(id))),
                    "Invalid or duplicate spell row.",
                )?;
            }
        }
        for reference in &self.conversions {
            check(
                reference.key > 0
                    && reference.key < self.next_key
                    && keys.insert(reference.key)
                    && valid_id(&reference.spell)
                    && (1..=9).contains(&reference.minimum)
                    && !reference.source.trim().is_empty()
                    && reference.source.chars().count() <= 100
                    && reference.conditions.chars().count() <= 500,
                "Invalid conversion reference.",
            )?;
        }
        Ok(())
    }

    pub fn spell_ids(&self) -> impl Iterator<Item = &EntryId> {
        self.levels
            .iter()
            .flat_map(|level| level.rows.iter().filter_map(|row| row.spell.as_ref()))
            .chain(self.book.iter())
            .chain(self.conversions.iter().map(|reference| &reference.spell))
    }

    pub fn individual(&self, level: u8) -> bool {
        level > 0 && self.style == Style::Individual
    }

    pub fn level(&self, number: u8) -> Option<&Level> {
        self.levels.iter().find(|level| level.number == number)
    }

    fn level_mut(&mut self, number: u8) -> Result<&mut Level, &'static str> {
        self.levels
            .iter_mut()
            .find(|level| level.number == number)
            .ok_or("Level is missing.")
    }

    fn row_mut(&mut self, number: u8, key: u32) -> Result<&mut Row, &'static str> {
        self.level_mut(number)?
            .rows
            .iter_mut()
            .find(|row| row.key == key)
            .ok_or("Row is missing.")
    }

    fn key(&mut self) -> Result<u32, &'static str> {
        let key = self.next_key;
        self.next_key = key
            .checked_add(1)
            .ok_or("Worksheet has run out of row keys.")?;
        Ok(key)
    }

    fn add_level(&mut self, number: u8, capacity: u8) -> Result<(), &'static str> {
        check(
            self.level(number).is_none() && number <= 9 && capacity <= MAX_COUNT,
            "Invalid spell level.",
        )?;
        let individual = self.individual(number);
        self.levels.push(Level {
            number,
            capacity: if individual || number == 0 {
                0
            } else {
                capacity
            },
            used: 0,
            rows: Vec::new(),
        });
        if individual {
            for _ in 0..capacity {
                self.add_row(number, None)?;
            }
        }
        Ok(())
    }

    fn add_row(&mut self, number: u8, spell: Option<EntryId>) -> Result<(), &'static str> {
        let key = self.key()?;
        self.level_mut(number)?.rows.push(Row {
            key,
            spell,
            spent: false,
            notes: SlotNotes::default(),
        });
        Ok(())
    }

    /// Undo can restore removed rows, but keys allocated during this visit are never reused.
    pub fn keep_row_keys_from(&mut self, other: &Self) {
        self.next_key = self.next_key.max(other.next_key);
    }

    pub fn spent(&self) -> usize {
        self.levels.iter().map(Level::spent).sum()
    }

    pub fn apply(&self, change: Change) -> Result<Self, &'static str> {
        let mut next = self.clone();
        match change {
            Change::Settings { list, show_book } => {
                next.list = list;
                next.show_book = show_book;
            }
            Change::AddLevel(number, capacity) => next.add_level(number, capacity)?,
            Change::RemoveLevel(number) => {
                let index = next
                    .levels
                    .iter()
                    .position(|level| level.number == number)
                    .ok_or("Level is missing.")?;
                check(
                    next.levels[index].spent() == 0,
                    "Restore all slots in this level before removing it.",
                )?;
                check(
                    number == 0
                        || next
                            .levels
                            .iter()
                            .any(|level| level.number > 0 && level.number != number),
                    "Keep at least one leveled spell slot.",
                )?;
                next.levels.remove(index);
            }
            Change::AddRow(number, id) => next.add_row(number, id)?,
            Change::Assign(number, key, id) => next.row_mut(number, key)?.spell = Some(id),
            Change::LeaveOpen(number, key) => {
                check(
                    next.individual(number),
                    "Only individual slots can be left open.",
                )?;
                let row = next.row_mut(number, key)?;
                check(!row.spent, "Restore the slot before leaving it open.")?;
                row.spell = None;
            }
            Change::Notes(number, key, notes) => next.row_mut(number, key)?.notes = notes,
            Change::Remove(number, key) => {
                check(
                    !next.row_mut(number, key)?.spent,
                    "Restore the slot before removing it.",
                )?;
                next.level_mut(number)?.rows.retain(|row| row.key != key);
            }
            Change::Capacity(number, total) => {
                check(
                    number > 0 && !next.individual(number),
                    "Choose a shared slot pool.",
                )?;
                next.level_mut(number)?.capacity = total;
            }
            Change::Expend(number, key) => {
                check(number > 0, "Reusable cantrips do not spend slots.")?;
                let individual = next.individual(number);
                let row = next.row_mut(number, key)?;
                check(
                    row.spell.is_some() && !row.spent,
                    "This slot cannot be expended.",
                )?;
                if individual {
                    row.spent = true;
                } else {
                    next.expend_shared(number)?;
                }
            }
            Change::ExpendPool(number) => {
                check(number > 0, "Reusable cantrips do not spend slots.")?;
                check(!next.individual(number), "Choose a shared slot pool.")?;
                next.expend_shared(number)?;
            }
            Change::Restore(number, key) => {
                check(number > 0, "Reusable cantrips have no slots to restore.")?;
                if next.individual(number) {
                    next.row_mut(number, key)?.spent = false;
                } else {
                    let level = next.level_mut(number)?;
                    level.used = level.used.saturating_sub(1);
                }
            }
            Change::RestoreAll => {
                for level in &mut next.levels {
                    level.used = 0;
                    for row in &mut level.rows {
                        row.spent = false;
                    }
                }
            }
            Change::Record(id) => next.book.push(id),
            Change::Forget(id) => next.book.retain(|spell| *spell != id),
            Change::Conversion(reference) if reference.key != 0 => {
                let existing = next
                    .conversions
                    .iter_mut()
                    .find(|item| item.key == reference.key)
                    .ok_or("Conversion is missing.")?;
                *existing = reference;
            }
            Change::Conversion(reference) => next.add_conversion(reference)?,
            Change::AddConversions(references) => {
                for reference in references {
                    next.add_conversion(reference)?;
                }
            }
            Change::RemoveConversion(key) => next.conversions.retain(|item| item.key != key),
        }
        next.validate()?;
        Ok(next)
    }

    fn expend_shared(&mut self, number: u8) -> Result<(), &'static str> {
        let level = self.level_mut(number)?;
        check(
            level.used < level.capacity,
            "No shared slots are available.",
        )?;
        level.used += 1;
        Ok(())
    }

    fn add_conversion(&mut self, mut reference: Conversion) -> Result<(), &'static str> {
        if !self.conversions.iter().any(|current| {
            current.spell == reference.spell
                && current.minimum == reference.minimum
                && current.source == reference.source
                && current.conditions == reference.conditions
        }) {
            reference.key = self.key()?;
            self.conversions.push(reference);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spell(name: &str) -> EntryId {
        EntryId::parse(format!("ref/spell/{name}")).unwrap()
    }

    fn new(style: Style) -> Worksheet {
        Worksheet::new(style, "Cleric".into(), true, 1, 2, true).unwrap()
    }

    #[test]
    fn duplicate_preparations_keep_independent_spending_and_notes_through_swaps() {
        let notes = SlotNotes {
            label: "Domain".into(),
            nonconvertible: true,
        };
        let mut worksheet = new(Style::Individual);
        for change in [
            Change::Assign(1, 1, spell("bless")),
            Change::Assign(1, 2, spell("bless")),
            Change::Notes(1, 2, notes.clone()),
            Change::Expend(1, 2),
            Change::Assign(1, 2, spell("sanctuary")),
        ] {
            worksheet = worksheet.apply(change).unwrap();
        }
        let rows = &worksheet.level(1).unwrap().rows;
        assert_eq!(rows[0].spell, Some(spell("bless")));
        assert!(!rows[0].spent);
        assert_eq!(rows[1].key, 2);
        assert_eq!(rows[1].notes, notes);
        assert!(rows[1].spent);
        assert!(worksheet.apply(Change::LeaveOpen(1, 2)).is_err());
        assert!(worksheet.apply(Change::Remove(1, 2)).is_err());
        let restored = worksheet.apply(Change::RestoreAll).unwrap();
        let open = restored.apply(Change::LeaveOpen(1, 2)).unwrap();
        assert_eq!(open.level(1).unwrap().rows.len(), 2);
        assert_eq!(open.level(1).unwrap().rows[1].notes, notes);
        assert_eq!(open.level(1).unwrap().rows[1].spell, None);
        let removed = open.apply(Change::Remove(1, 2)).unwrap();
        assert_eq!(removed.level(1).unwrap().rows.len(), 1);
    }

    #[test]
    fn shared_pools_cannot_overspend_and_repertoire_changes_keep_spending() {
        for style in [Style::Known, Style::Hybrid] {
            let worksheet = new(style)
                .apply(Change::AddRow(1, Some(spell("bless"))))
                .unwrap();
            let key = worksheet.level(1).unwrap().rows[0].key;
            let worksheet = worksheet
                .apply(Change::Expend(1, key))
                .unwrap()
                .apply(Change::Expend(1, key))
                .unwrap();
            assert!(worksheet.apply(Change::Expend(1, key)).is_err());
            assert!(worksheet.apply(Change::Capacity(1, 1)).is_err());
            let changed = worksheet
                .apply(Change::Assign(1, key, spell("sanctuary")))
                .unwrap()
                .apply(Change::Remove(1, key))
                .unwrap()
                .apply(Change::AddRow(0, Some(spell("light"))))
                .unwrap();
            assert_eq!(changed.spent(), 2);
            assert!(
                changed
                    .apply(Change::Expend(0, changed.level(0).unwrap().rows[0].key))
                    .is_err()
            );
            let restored = changed.apply(Change::Restore(1, 0)).unwrap();
            assert_eq!(restored.spent(), 1);
            assert_eq!(restored.level(0), changed.level(0));
        }
    }

    #[test]
    fn conversions_are_references_with_source_specific_conditions() {
        let worksheet = new(Style::Individual)
            .apply(Change::Assign(1, 1, spell("bless")))
            .unwrap();
        let original = Conversion {
            key: 0,
            spell: spell("sanctuary"),
            minimum: 1,
            source: "Preferred Spell".into(),
            conditions: "Special condition".into(),
        };
        let alternate = Conversion {
            source: "Archetype".into(),
            conditions: String::new(),
            ..original.clone()
        };
        let updated = worksheet
            .apply(Change::AddConversions(vec![
                original.clone(),
                alternate,
                original,
            ]))
            .unwrap();
        assert_eq!(updated.levels, worksheet.levels);
        assert_eq!(updated.conversions.len(), 2);
        assert_ne!(updated.conversions[0].key, updated.conversions[1].key);
        assert!(updated.conversions[1].conditions.is_empty());
    }

    #[test]
    fn transfer_checks_versions_limits_keys_and_resource_invariants() {
        let document = Transfer::new(new(Style::Individual));
        let text = serde_json::to_string(&document).unwrap();
        assert_eq!(Transfer::parse(&text), Ok(document.clone()));
        assert!(Transfer::parse(&text.replace("\"version\":1", "\"version\":2")).is_err());
        assert!(Transfer::parse(&text.replace("\"key\":2", "\"key\":1")).is_err());
        assert!(Transfer::parse(&text.replacen("\"spent\":false", "\"spent\":true", 1)).is_err());
        assert!(Transfer::parse(&text.replace("\"capacity\":0", "\"capacity\":100")).is_err());
        assert!(
            Transfer::parse(&text.replace("\"spell\":null", "\"spell\":\"ref/feat/unknown\""))
                .is_err()
        );
        assert!(
            Transfer::parse(&text.replace("\"spell\":null", "\"spell\":\"ref/spell/unknown\""))
                .is_ok()
        );
        assert!(Transfer::parse(&" ".repeat(MAX_TRANSFER_BYTES + 1)).is_err());
    }

    #[test]
    fn import_recovery_distinguishes_a_previous_blank_worksheet() {
        let saved = Saved {
            current: Some(Transfer::new(new(Style::Individual))),
            before_import: Some(ImportBackup { worksheet: None }),
        };
        let raw = serde_json::to_string(&saved).unwrap();
        assert_eq!(serde_json::from_str::<Saved>(&raw).unwrap(), saved);
    }

    #[test]
    fn remove_level_requires_unspent_slots_and_another_leveled_slot() {
        let worksheet = new(Style::Individual)
            .apply(Change::AddLevel(2, 1))
            .unwrap()
            .apply(Change::Assign(2, 3, spell("aid")))
            .unwrap()
            .apply(Change::Expend(2, 3))
            .unwrap();
        assert!(worksheet.apply(Change::RemoveLevel(2)).is_err());
        let restored = worksheet.apply(Change::Restore(2, 3)).unwrap();
        let removed_two = restored.apply(Change::RemoveLevel(2)).unwrap();
        assert!(removed_two.level(2).is_none());
        assert!(removed_two.apply(Change::RemoveLevel(1)).is_err());
        let without_cantrips = removed_two.apply(Change::RemoveLevel(0)).unwrap();
        assert!(without_cantrips.level(0).is_none());
        assert!(without_cantrips.apply(Change::RemoveLevel(1)).is_err());
        assert!(without_cantrips.apply(Change::RemoveLevel(9)).is_err());
    }

    #[test]
    fn expend_pool_spends_shared_slots_without_rows_and_checks_limits() {
        for style in [Style::Known, Style::Hybrid] {
            let worksheet = new(style).apply(Change::AddLevel(2, 2)).unwrap();
            assert_eq!(worksheet.level(2).unwrap().rows.len(), 0);
            let once = worksheet.apply(Change::ExpendPool(2)).unwrap();
            let twice = once.apply(Change::ExpendPool(2)).unwrap();
            assert_eq!(twice.level(2).unwrap().used, 2);
            assert!(twice.apply(Change::ExpendPool(2)).is_err());
            assert!(twice.apply(Change::ExpendPool(0)).is_err());
        }
        assert!(new(Style::Individual).apply(Change::ExpendPool(1)).is_err());
    }

    #[test]
    fn saved_parse_handles_blank_corrupt_and_unsupported_records() {
        assert_eq!(Saved::parse(None), Ok(Saved::default()));
        assert!(Saved::parse(Some("{not json")).is_err());
        let saved = Saved {
            current: Some(Transfer::new(new(Style::Individual))),
            before_import: None,
        };
        let raw = serde_json::to_string(&saved).unwrap();
        assert_eq!(Saved::parse(Some(&raw)), Ok(saved));
        let future = raw.replace("\"version\":1", "\"version\":2");
        assert!(
            Saved::parse(Some(&future))
                .unwrap_err()
                .contains("Unsupported worksheet version.")
        );
    }

    #[test]
    fn conversion_validation_rejects_blank_source() {
        let worksheet = new(Style::Individual);
        assert!(
            worksheet
                .apply(Change::Conversion(Conversion {
                    key: 0,
                    spell: spell("bless"),
                    minimum: 1,
                    source: "   ".into(),
                    conditions: String::new(),
                }))
                .is_err()
        );
    }

    #[test]
    fn preparing_a_slot_changes_only_the_selected_slot_across_levels() {
        let before = Worksheet::new(Style::Individual, "Wizard".into(), true, 1, 2, false)
            .unwrap()
            .apply(Change::AddLevel(2, 2))
            .unwrap()
            .apply(Change::AddLevel(3, 1))
            .unwrap()
            .apply(Change::Assign(2, 3, spell("invisibility")))
            .unwrap()
            .apply(Change::Assign(3, 5, spell("fireball")))
            .unwrap();
        let after = before
            .apply(Change::Assign(1, 1, spell("magic-missile")))
            .unwrap();
        assert_eq!(
            after.level(1).unwrap().rows[0].spell,
            Some(spell("magic-missile"))
        );
        assert_eq!(
            after.level(1).unwrap().rows[1],
            before.level(1).unwrap().rows[1]
        );
        assert_eq!(after.level(2), before.level(2));
        assert_eq!(after.level(3), before.level(3));
    }
}
