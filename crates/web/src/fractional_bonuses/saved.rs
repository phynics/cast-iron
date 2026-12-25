//! The classes of the tool: one versioned record outside the library, so a content update keeps it.
//! What the class table said is saved with a class, so the totals need no read of the library.

use std::num::NonZeroU16;

use cast_iron_schema::EntryId;
use serde::{Deserialize, Serialize};

use super::{ATTACK_RATES, Class, Summary, integer, summarize};
use crate::class_summary::{ProgressionRates, Rate, SAVE_NAMES};

/// A new field needs a new version when an older app must not read the record. Without one it needs
/// a default, and an older app then refuses the record instead of dropping the field.
const VERSION: u8 = 1;

pub(crate) const MAX_LEVELS: u16 = 99;

/// The name of a class that the library does not have, until the reader gives it one.
pub(crate) const OWN_CLASS: &str = "Another class";

/// One of the four progressions of a class.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Field {
    Attack,
    Save(usize),
}

impl Field {
    pub(crate) const ALL: [Self; 4] = [Self::Attack, Self::Save(0), Self::Save(1), Self::Save(2)];

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Attack => "Base attack",
            Self::Save(index) => SAVE_NAMES[index],
        }
    }

    pub(crate) fn options(self) -> &'static [&'static str] {
        match self {
            Self::Attack => &["Full", "Three-quarter", "Half"],
            Self::Save(_) => &["Good", "Poor"],
        }
    }
}

/// How a class advances. What nobody has said is `None`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Advance {
    attack: Option<Rate>,
    good_saves: [Option<bool>; 3],
}

impl From<ProgressionRates> for Advance {
    fn from((attack, good_saves): ProgressionRates) -> Self {
        Self { attack, good_saves }
    }
}

impl Advance {
    /// The place in `Field::options`.
    pub(crate) fn get(&self, field: Field) -> Option<usize> {
        match field {
            Field::Attack => ATTACK_RATES
                .iter()
                .position(|rate| Some(*rate) == self.attack),
            Field::Save(index) => self.good_saves[index].map(|good| usize::from(!good)),
        }
    }

    fn set(&mut self, field: Field, option: usize) {
        match field {
            Field::Attack => self.attack = ATTACK_RATES.get(option).copied(),
            Field::Save(index) => self.good_saves[index] = Some(option == 0),
        }
    }
}

/// One class of the reader.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ClassRow {
    pub(crate) id: u32,
    /// The class in the library, and its title. A class of the reader's own has none.
    entry: Option<EntryId>,
    title: String,
    /// The name that the reader sees and can change.
    pub(crate) name: String,
    levels: NonZeroU16,
    advance: Advance,
    /// What the class table says, once it is read.
    table: Option<Advance>,
}

impl ClassRow {
    pub(crate) fn entry(&self) -> Option<&EntryId> {
        self.entry.as_ref()
    }

    /// What the class is called without a name of the reader's.
    pub(crate) fn title(&self) -> &str {
        match self.title.as_str() {
            "" => OWN_CLASS,
            title => title,
        }
    }

    /// The name, else the title of the class.
    pub(crate) fn shown_name(&self) -> &str {
        match self.name.trim() {
            "" => self.title(),
            name => name,
        }
    }

    pub(crate) fn levels(&self) -> i32 {
        self.levels.get().into()
    }

    pub(crate) fn set_levels(&mut self, levels: i32) {
        let levels = levels.clamp(1, MAX_LEVELS.into());
        self.levels = NonZeroU16::new(levels as u16).unwrap_or(NonZeroU16::MIN);
    }

    pub(crate) fn choice(&self, field: Field) -> Option<usize> {
        self.advance.get(field)
    }

    pub(crate) fn choose(&mut self, field: Field, option: usize) {
        self.advance.set(field, option);
    }

    /// The class for the totals, when it says how it advances in all four.
    pub(crate) fn counted(&self) -> Option<Class> {
        let [fortitude, reflex, will] = self.advance.good_saves;
        Some(Class {
            levels: self.levels,
            attack: self.advance.attack?,
            good_saves: [fortitude?, reflex?, will?],
        })
    }

    /// What the class table says, when the choice is another one.
    pub(crate) fn table_says(&self, field: Field) -> Option<&'static str> {
        let printed = self.table?.get(field)?;
        (self.choice(field)? != printed).then(|| field.options()[printed])
    }

    pub(crate) fn differs_from_table(&self) -> bool {
        Field::ALL
            .iter()
            .any(|field| self.table_says(*field).is_some())
    }

    /// Takes every progression that the class table gives.
    pub(crate) fn follow_table(&mut self) {
        let table = self.table.unwrap_or_default();
        for field in Field::ALL {
            if let Some(option) = table.get(field) {
                self.choose(field, option);
            }
        }
    }

    /// Whether the class table has yet to be read.
    pub(crate) fn wants_table(&self) -> bool {
        self.entry.is_some() && self.table.is_none()
    }

    /// Takes the class table. A choice that the reader has made stays.
    fn take_table(&mut self, table: Advance) {
        let chosen = self.advance;
        self.table = Some(table);
        self.follow_table();
        for field in Field::ALL {
            if let Some(option) = chosen.get(field) {
                self.choose(field, option);
            }
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Classes {
    version: u8,
    /// The last id given out, so that a removed class gives its id to no other.
    last_id: u32,
    #[serde(rename = "classes")]
    pub(crate) rows: Vec<ClassRow>,
}

impl Default for Classes {
    fn default() -> Self {
        Self {
            version: VERSION,
            last_id: 0,
            rows: Vec::new(),
        }
    }
}

impl Classes {
    /// Reads the record. The caller keeps a text that it cannot read until the reader decides.
    pub(crate) fn parse(raw: &str) -> Result<Self, String> {
        let saved: Self = serde_json::from_slice(raw.as_bytes())
            .map_err(|error| format!("The saved classes are invalid. {error}"))?;
        if saved.version != VERSION {
            return Err("The saved classes are invalid. Unsupported version.".into());
        }
        let mut seen: Vec<u32> = Vec::new();
        for row in &saved.rows {
            if row.id > saved.last_id || seen.contains(&row.id) {
                return Err("The saved classes are invalid. Identities conflict.".into());
            }
            seen.push(row.id);
        }
        Ok(saved)
    }

    pub(crate) fn text(&self) -> String {
        serde_json::to_string(self).unwrap_or_default()
    }

    /// `2 classes`, for the list of a restore. Nothing without a class.
    pub(crate) fn summary(&self) -> Option<String> {
        (!self.rows.is_empty()).then(|| crate::fmt::pluralize(self.rows.len(), "class", "classes"))
    }

    /// Adds a class with one level and returns its id: one of the library, or one of the reader's own.
    pub(crate) fn add(&mut self, class: Option<(EntryId, String)>) -> u32 {
        self.last_id += 1;
        let (entry, title) = class.map_or((None, String::new()), |(id, title)| (Some(id), title));
        self.rows.push(ClassRow {
            id: self.last_id,
            entry,
            name: title.clone(),
            title,
            levels: NonZeroU16::MIN,
            advance: Advance::default(),
            table: None,
        });
        self.last_id
    }

    pub(crate) fn row(&self, id: u32) -> Option<&ClassRow> {
        self.rows.iter().find(|row| row.id == id)
    }

    pub(crate) fn row_mut(&mut self, id: u32) -> Option<&mut ClassRow> {
        self.rows.iter_mut().find(|row| row.id == id)
    }

    /// Gives the class table to the class that asked for it.
    pub(crate) fn take_table(&mut self, id: u32, entry: &EntryId, table: Advance) {
        let asked = self
            .row_mut(id)
            .filter(|row| row.entry.as_ref() == Some(entry));
        if let Some(row) = asked {
            row.take_table(table);
        }
    }

    /// The total of the classes that say how they advance. `None` when there is none.
    pub(crate) fn total(&self) -> Option<Summary> {
        let counted: Vec<Class> = self.rows.iter().filter_map(ClassRow::counted).collect();
        (!counted.is_empty()).then(|| summarize(counted))
    }

    /// `BAB +6`, for the Tools page.
    pub(crate) fn short(&self) -> String {
        self.total()
            .map(|total| format!("BAB +{}", integer(total.bonuses[0])))
            .unwrap_or_default()
    }

    /// The totals for a screen reader.
    pub(crate) fn spoken(&self) -> Option<String> {
        let total = self.total()?;
        let [bab, fortitude, reflex, will] = total.bonuses.map(integer);
        let level = total.total_levels;
        let mut text = format!(
            "Level {level}. Base attack +{bab}, Fortitude +{fortitude}, Reflex +{reflex}, Will +{will}."
        );
        match self.rows.len() - self.rows.iter().filter_map(ClassRow::counted).count() {
            0 => {}
            1 => text.push_str(" 1 class is not counted."),
            count => text.push_str(&format!(" {count} classes are not counted.")),
        }
        Some(text)
    }
}

/// One step back from an action that removes.
#[derive(Clone, Debug)]
pub(crate) struct Undo {
    pub(crate) message: String,
    pub(crate) before: Classes,
    pub(crate) after: Classes,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(id: &str) -> EntryId {
        EntryId::parse(id).unwrap()
    }

    fn table(attack: Rate, good_saves: [bool; 3]) -> Advance {
        (Some(attack), good_saves.map(Some)).into()
    }

    fn add(classes: &mut Classes, id: &str, title: &str, levels: i32, advance: Advance) -> u32 {
        let entry = entry(id);
        let row = classes.add(Some((entry.clone(), title.into())));
        classes.take_table(row, &entry, advance);
        classes.row_mut(row).unwrap().set_levels(levels);
        row
    }

    fn wizard_and_rogue() -> Classes {
        let mut classes = Classes::default();
        let wizard = table(Rate::Poor, [false, false, true]);
        let rogue = table(Rate::Medium, [false, true, false]);
        add(&mut classes, "ref/class/wizard", "Wizard", 5, wizard);
        add(&mut classes, "ref/class/rogue", "Rogue", 3, rogue);
        classes
    }

    #[test]
    fn the_record_reads_back_and_keeps_its_form() {
        let mut classes = wizard_and_rogue();
        let own = classes.add(None);
        classes.row_mut(own).unwrap().choose(Field::Save(1), 1);
        assert_eq!(Classes::parse(&classes.text()), Ok(classes));

        // A record of version 1 as the first release writes it. It must stay readable.
        let first = r#"{"version":1,"last_id":2,"classes":[{"id":2,"entry":"ref/class/rogue","title":"Rogue","name":"Scout","levels":3,"advance":{"attack":"Medium","good_saves":[true,true,false]},"table":{"attack":"Medium","good_saves":[false,true,false]}}]}"#;
        let read = Classes::parse(first).unwrap();
        assert_eq!(read.text(), first);
        assert_eq!(read.short(), "BAB +2");
        assert_eq!(read.rows[0].table_says(Field::Save(0)), Some("Poor"));
    }

    #[test]
    fn a_damaged_or_newer_record_is_refused() {
        let good = wizard_and_rogue().text();
        for (from, to) in [
            ("{\"version\":1", "{\"version\":2"),
            ("\"levels\":5", "\"levels\":0"),
            ("\"last_id\":2", "\"last_id\":1"),
            ("\"id\":2", "\"id\":1"),
            ("\"title\":\"Rogue\"", "\"title\":\"Rogue\",\"color\":1"),
            ("ref/class/rogue", "no id"),
        ] {
            assert!(good.contains(from), "{from}");
            assert!(Classes::parse(&good.replacen(from, to, 1)).is_err(), "{to}");
        }
        assert!(Classes::parse(&good[..good.len() - 1]).is_err());
    }

    #[test]
    fn a_choice_that_differs_from_the_class_table_says_so_until_it_is_put_back() {
        let mut classes = wizard_and_rogue();
        let rogue = &mut classes.rows[1];
        assert!(!rogue.differs_from_table());
        rogue.choose(Field::Save(0), 0);
        rogue.choose(Field::Attack, 0);
        assert_eq!(rogue.table_says(Field::Save(0)), Some("Poor"));
        assert_eq!(rogue.table_says(Field::Attack), Some("Three-quarter"));
        assert_eq!(rogue.table_says(Field::Save(1)), None);
        rogue.follow_table();
        assert_eq!(rogue, &wizard_and_rogue().rows[1]);
    }

    #[test]
    fn the_class_table_fills_only_what_the_reader_left_open() {
        let mut classes = Classes::default();
        let wizard = entry("ref/class/wizard");
        let id = classes.add(Some((wizard.clone(), "Wizard".into())));
        assert!(classes.rows[0].wants_table());
        classes.rows[0].choose(Field::Attack, 1);
        // The answer to another class, such as one that a second tab put here.
        classes.take_table(id, &entry("ref/class/rogue"), table(Rate::Good, [true; 3]));
        assert!(classes.rows[0].wants_table());

        // The table does not say how Reflex advances, so the class does not count yet.
        let unclear = Advance::from((Some(Rate::Poor), [Some(false), None, Some(true)]));
        classes.take_table(id, &wizard, unclear);
        let row = &mut classes.rows[0];
        assert!(!row.wants_table());
        assert_eq!(row.choice(Field::Attack), Some(1));
        assert_eq!(row.choice(Field::Save(1)), None);
        assert!(row.counted().is_none());
        row.choose(Field::Save(1), 1);
        assert_eq!(row.table_says(Field::Save(1)), None);
        assert_eq!(classes.short(), "BAB +0");
    }

    #[test]
    fn totals_leave_out_a_class_until_it_says_how_it_advances() {
        let mut classes = Classes::default();
        assert_eq!(classes.spoken(), None);
        assert_eq!(classes.short(), "");
        classes.add(None);
        assert_eq!(classes.total(), None);

        let mut classes = wizard_and_rogue();
        let knight = table(Rate::Good, [true, false, false]);
        add(
            &mut classes,
            "ref/pclass/eldritch-knight",
            "Eldritch Knight",
            2,
            knight,
        );
        assert_eq!(
            classes.spoken().unwrap(),
            "Level 10. Base attack +6, Fortitude +5, Reflex +5, Will +6."
        );
        assert_eq!(classes.total().unwrap().bonuses, [81, 68, 70, 74]);
        classes.add(None);
        assert_eq!(classes.short(), "BAB +6");
        assert!(
            classes
                .spoken()
                .unwrap()
                .ends_with(" 1 class is not counted.")
        );
    }

    #[test]
    fn a_class_has_a_name_and_a_level_in_range() {
        let mut classes = wizard_and_rogue();
        let own = classes.add(None);
        assert_eq!(classes.row(own).unwrap().shown_name(), OWN_CLASS);
        let rogue = &mut classes.rows[1];
        rogue.name = "  Scout ".into();
        assert_eq!(rogue.shown_name(), "Scout");
        rogue.name = " ".into();
        assert_eq!(rogue.shown_name(), "Rogue");
        for (typed, levels) in [(0, 1), (-4, 1), (20, 20), (400, 99)] {
            rogue.set_levels(typed);
            assert_eq!(rogue.levels(), levels);
        }
        // The id of a removed class is not used again.
        classes.rows.clear();
        assert_eq!(classes.add(None), own + 1);
    }
}
