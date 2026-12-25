//! Casting a spell that is not prepared: the class ability of a cleric or a druid, Preferred Spell
//! and any other replacement, with the slots that each may take.

use super::{CasterClass, Conversion, Row, Style, Worksheet};
use cast_iron_schema::EntryId;
use serde::{Deserialize, Serialize};

/// The feat, as the source of a replacement names it.
pub const PREFERRED: &str = "Preferred Spell";

/// The spells that a class can cast in the place of any spell that it has prepared.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Ability {
    Cure,
    Inflict,
    Summon,
}

impl Ability {
    pub const ALL: [Self; 3] = [Self::Cure, Self::Inflict, Self::Summon];

    pub fn label(self) -> &'static str {
        match self {
            Self::Cure => "Cure",
            Self::Inflict => "Inflict",
            Self::Summon => "Summon",
        }
    }

    /// The spell of this ability at a spell level.
    pub fn spell(self, level: u8) -> Option<EntryId> {
        let slug = match self {
            Self::Summon if (1..=9).contains(&level) => format!("summon-natures-ally-{level}"),
            Self::Summon => return None,
            Self::Cure | Self::Inflict => {
                let wounds = ["light", "moderate", "serious", "critical"];
                let index = usize::from(level.checked_sub(1)?);
                let mass = if index < 4 { "" } else { "-mass" };
                let size = wounds.get(index % 4).filter(|_| index < 8)?;
                format!("{}-{size}-wounds{mass}", self.label().to_lowercase())
            }
        };
        EntryId::parse(format!("ref/spell/{slug}")).ok()
    }

    /// The abilities that a class can have. A class that the rules say nothing about has the choice.
    pub fn of_class(list: &str) -> &'static [Self] {
        match list.trim().to_lowercase().as_str() {
            "cleric" | "warpriest" => &[Self::Cure, Self::Inflict],
            "druid" => &[Self::Summon],
            _ => &Self::ALL,
        }
    }

    /// The ability of a new class. A cleric has a choice, so it starts without one.
    pub fn starts_with(list: &str) -> Option<Self> {
        match Self::of_class(list) {
            [one] => Some(*one),
            _ => None,
        }
    }
}

/// A spell that takes the slot of a prepared one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Replacement {
    /// The key of the saved replacement, or 0 for the class ability.
    pub key: u32,
    pub spell: EntryId,
    /// Why it can be cast: `Spontaneous`, or what the reader wrote.
    pub source: String,
    /// The lowest spell level that it takes.
    pub minimum: u8,
    /// Whether it takes an open slot too.
    pub open: bool,
}

impl Conversion {
    /// The spell that a reader chose with the feat. It takes an open slot too.
    pub fn preferred(class_id: u32, spell: EntryId, minimum: u8) -> Self {
        Self {
            key: 0,
            spell,
            minimum,
            source: PREFERRED.into(),
            conditions: String::new(),
            class_id: Some(class_id),
            open: true,
        }
    }

    pub fn is_preferred(&self) -> bool {
        self.source.trim().eq_ignore_ascii_case(PREFERRED)
    }

    /// Whether a class has this replacement. One of an old worksheet can stand for every class.
    pub fn is_of(&self, class_id: u32) -> bool {
        self.class_id.is_none_or(|id| id == class_id)
    }
}

impl Worksheet {
    /// The classes that the page lists with their replacements: each one that prepares its spells, and
    /// each other one that has some from before, which can only be removed.
    pub fn classes_with_replacements(&self) -> Vec<u32> {
        let prepares = |class: &CasterClass| class.style == Style::Individual;
        let for_all = self.conversions.iter().any(|item| item.class_id.is_none());
        let first = self.classes.first().map(|class| class.id);
        let first = first.filter(|_| for_all && !self.classes.iter().any(prepares));
        let classes = self.classes.iter().filter(|class| {
            let mut own = self.conversions.iter().map(|item| item.class_id);
            prepares(class) || first == Some(class.id) || own.any(|id| id == Some(class.id))
        });
        classes.map(|class| class.id).collect()
    }

    /// The replacements that stand in a level of a class: the one of its ability, and those that take
    /// this level at least. One below the lowest level of the class stands in that level.
    pub fn replacements(&self, class_id: u32, number: u8) -> Vec<Replacement> {
        let mut found = Vec::new();
        if !self.class_is_individual(class_id, number) || !self.has_slots(class_id, number) {
            return found;
        }
        let ability = self.class(class_id).and_then(|class| class.spontaneous);
        if let Some(spell) = ability.and_then(|ability| ability.spell(number)) {
            found.push(Replacement {
                key: 0,
                spell,
                source: "Spontaneous".into(),
                minimum: number,
                open: false,
            });
        }
        let below = (1..number).rev().find(|&n| self.has_slots(class_id, n));
        let from = below.map_or(1, |below| below + 1);
        for item in &self.conversions {
            if item.is_of(class_id) && (from..=number).contains(&item.minimum) {
                found.push(Replacement {
                    key: item.key,
                    spell: item.spell.clone(),
                    source: item.source.clone(),
                    minimum: item.minimum,
                    open: item.open,
                });
            }
        }
        found
    }

    fn has_slots(&self, class_id: u32, number: u8) -> bool {
        self.level(number)
            .is_some_and(|level| level.rows.iter().any(|row| row.class_id == class_id))
    }

    /// The slots of a class that a replacement can take, from the lowest level.
    pub fn slots_to_give(&self, class_id: u32, minimum: u8, open: bool) -> Vec<(u8, &Row)> {
        let mut found = Vec::new();
        for number in minimum.max(1)..=9 {
            if !self.class_is_individual(class_id, number) {
                continue;
            }
            let rows = self.level(number).into_iter().flat_map(|level| &level.rows);
            found.extend(
                rows.filter(|row| row.class_id == class_id && row.can_be_given(open))
                    .map(|row| (number, row)),
            );
        }
        found
    }

    /// Brings a worksheet of version 2 to the form of today. The starting lists that the reader added
    /// become the ability of their class, and every other replacement stays as it is.
    pub(super) fn upgrade(&mut self) {
        let cantrips = self.level(0).is_some();
        for class in &mut self.classes {
            class.cantrips = cantrips;
        }
        let prepared: Vec<u32> = (self.classes.iter())
            .filter(|class| class.style == Style::Individual)
            .map(|class| class.id)
            .collect();
        for ability in Ability::ALL {
            // The list went up to the highest spell level of its day. One that the reader changed
            // stays a list of the reader.
            let rows = self.conversions.iter().filter(|item| ability.wrote(item));
            let highest = rows.clone().map(|item| item.minimum).max();
            if highest.is_none_or(|highest| rows.count() != usize::from(highest)) {
                continue;
            }
            // The class that the list was made for, or the only one that prepares its spells.
            let own = self.classes.iter_mut().find(|class| {
                let known = Ability::of_class(&class.list);
                class.spontaneous.is_none()
                    && prepared.contains(&class.id)
                    && known.contains(&ability)
                    && (prepared.len() == 1 || known.len() < Ability::ALL.len())
            });
            if let Some(class) = own {
                class.spontaneous = Some(ability);
                self.conversions.retain(|item| !ability.wrote(item));
            }
        }
        for item in &mut self.conversions {
            item.open = item.is_preferred();
            if let [only] = prepared[..] {
                item.class_id = Some(only);
            }
        }
    }
}

impl Ability {
    /// Whether `Add a starting list` of version 1.1 wrote this row, and the reader left it so.
    fn wrote(self, item: &Conversion) -> bool {
        let (source, conditions) = match self {
            Self::Cure => ("Cleric cure", "Use a slot eligible for cure conversion."),
            Self::Inflict => (
                "Cleric inflict",
                "Use a slot eligible for inflict conversion.",
            ),
            Self::Summon => (
                "Druid summon",
                "Use a slot eligible for summon nature’s ally.",
            ),
        };
        item.source == source
            && item.conditions == conditions
            && self.spell(item.minimum).as_ref() == Some(&item.spell)
    }
}

impl Row {
    fn can_be_given(&self, open: bool) -> bool {
        !self.spent && !self.notes.nonconvertible && (open || self.spell.is_some())
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Change, ClassDraft, Saved, SlotKind, SlotNotes, Transfer, VERSION};
    use super::*;

    fn spell(name: &str) -> EntryId {
        EntryId::parse(format!("ref/spell/{name}")).unwrap()
    }

    fn cleric() -> Worksheet {
        let mut draft = ClassDraft::new();
        let start = draft.clone();
        draft.choose_list("Cleric".into());
        draft.spontaneous = Some(Ability::Cure);
        for level in [1, 3] {
            draft.count(&start, None, level, 2);
        }
        draft.save(&start, None, None).unwrap()
    }

    #[test]
    fn each_ability_has_its_spell_at_each_level() {
        let slug = |ability: Ability, level| {
            let id = ability.spell(level)?;
            Some(id.as_str().trim_start_matches("ref/spell/").to_owned())
        };
        assert_eq!(slug(Ability::Cure, 1).unwrap(), "cure-light-wounds");
        assert_eq!(slug(Ability::Cure, 4).unwrap(), "cure-critical-wounds");
        assert_eq!(
            slug(Ability::Inflict, 5).unwrap(),
            "inflict-light-wounds-mass"
        );
        assert_eq!(slug(Ability::Cure, 8).unwrap(), "cure-critical-wounds-mass");
        assert_eq!(slug(Ability::Summon, 9).unwrap(), "summon-natures-ally-9");
        for level in [0, 9] {
            assert_eq!(slug(Ability::Cure, level), None);
        }
        assert_eq!(slug(Ability::Summon, 0), None);
        assert_eq!(Ability::starts_with("Druid"), Some(Ability::Summon));
        assert_eq!(Ability::starts_with("Cleric"), None);
        assert_eq!(Ability::starts_with("Wizard"), None);
    }

    #[test]
    fn a_replacement_stands_in_the_level_that_it_takes() {
        let mut sheet = cleric();
        let id = sheet.classes[0].id;
        for (name, minimum) in [("bless", 1), ("aid", 2), ("prayer", 3), ("heal", 6)] {
            let item = Conversion::preferred(id, spell(name), minimum);
            sheet = sheet.apply(Change::Conversion(item)).unwrap();
        }
        let at = |number| {
            let found = sheet.replacements(id, number);
            found
                .iter()
                .map(|item| {
                    item.spell
                        .as_str()
                        .trim_start_matches("ref/spell/")
                        .to_owned()
                })
                .collect::<Vec<_>>()
        };
        assert_eq!(at(1), ["cure-light-wounds", "bless"]);
        // The class has no slot of level 2, so the spell takes one of level 3.
        assert_eq!(at(3), ["cure-serious-wounds", "aid", "prayer"]);
        assert!(at(2).is_empty());
        assert!(at(6).is_empty());
    }

    #[test]
    fn a_replacement_takes_a_prepared_slot_and_preferred_spell_an_open_one_too() {
        let mut sheet = cleric();
        let id = sheet.classes[0].id;
        let keys: Vec<u32> = (sheet.levels.iter())
            .flat_map(|level| level.rows.iter().map(|row| row.key))
            .collect();
        for change in [
            Change::Assign(1, keys[0], spell("bless")),
            Change::Assign(3, keys[2], spell("prayer")),
        ] {
            sheet = sheet.apply(change).unwrap();
        }
        let given = |sheet: &Worksheet, minimum, open| {
            let slots = sheet.slots_to_give(id, minimum, open);
            slots.iter().map(|slot| slot.1.key).collect::<Vec<_>>()
        };
        assert_eq!(given(&sheet, 1, false), [keys[0], keys[2]]);
        assert_eq!(given(&sheet, 1, true), keys);
        assert_eq!(given(&sheet, 2, false), [keys[2]]);
        let notes = SlotNotes {
            nonconvertible: true,
            ..Default::default()
        };
        let kept = sheet
            .apply(Change::Notes {
                number: 1,
                key: keys[0],
                notes,
                class_id: None,
            })
            .unwrap();
        assert_eq!(given(&kept, 1, false), [keys[2]]);
        let used = sheet.apply(Change::GiveUp(1, keys[1])).unwrap();
        assert_eq!(given(&used, 1, true), [keys[0], keys[2], keys[3]]);
        let text = serde_json::to_string(&Transfer::new(used.clone())).unwrap();
        assert_eq!(Transfer::parse(&text).unwrap().worksheet, used);
    }

    /// The record of a cleric and wizard that version 1.1.0 wrote, with its backup.
    const OLD: &str = include_str!("version-1.1.0.json");

    #[test]
    fn a_record_of_version_1_1_opens_with_nothing_lost() {
        let saved = Saved::parse(Some(OLD)).unwrap();
        let sheet = saved.current.clone().unwrap().worksheet;
        // Without the fields that are new, the text is that of the old record, but for the starting
        // list of the cleric, which is now a choice of the class.
        let mut value = serde_json::to_value(&saved).unwrap();
        let mut old: serde_json::Value = serde_json::from_str(OLD).unwrap();
        for part in ["/current", "/before_import/worksheet"] {
            let new = value.pointer_mut(part).unwrap();
            assert_eq!(new["version"], VERSION);
            new["version"] = 2.into();
            for class in new["worksheet"]["classes"].as_array_mut().unwrap() {
                let class = class.as_object_mut().unwrap();
                class.remove("spontaneous").unwrap();
                class.remove("cantrips").unwrap();
            }
            for item in new["worksheet"]["conversions"].as_array_mut().unwrap() {
                let item = item.as_object_mut().unwrap();
                item.remove("class_id").unwrap();
                item.remove("open").unwrap();
            }
            let items = old.pointer_mut(part).unwrap()["worksheet"]["conversions"]
                .as_array_mut()
                .unwrap();
            items.retain(|item| item["source"] != "Cleric cure");
        }
        assert_eq!(value, old);
        assert_eq!(sheet.classes[0].spontaneous, Some(Ability::Cure));
        assert_eq!(sheet.classes[1].spontaneous, None);
        assert!(sheet.classes.iter().all(|class| class.cantrips));
        let [preferred] = &sheet.conversions[..] else {
            panic!("one replacement stays");
        };
        assert!(preferred.open && preferred.class_id.is_none());
        // Read again in its new form, it is the same.
        let text = serde_json::to_string(&saved).unwrap();
        assert_eq!(Saved::parse(Some(&text)), Ok(saved));
    }

    #[test]
    fn a_slot_that_becomes_a_domain_slot_cannot_be_given_up() {
        let mut sheet = cleric();
        let id = sheet.classes[0].id;
        let key = sheet.level(1).unwrap().rows[0].key;
        sheet = sheet.apply(Change::Assign(1, key, spell("bless"))).unwrap();
        let keys = |sheet: &Worksheet| {
            let slots = sheet.slots_to_give(id, 1, true).into_iter();
            slots.map(|slot| slot.1.key).collect::<Vec<_>>()
        };
        assert!(keys(&sheet).contains(&key));
        let mut notes = SlotNotes::default();
        notes.set_kind(SlotKind::Domain);
        assert!(notes.nonconvertible);
        let with = |notes: &SlotNotes| {
            sheet.apply(Change::Notes {
                number: 1,
                key,
                notes: notes.clone(),
                class_id: None,
            })
        };
        assert!(!keys(&with(&notes).unwrap()).contains(&key));
        // The reader can say otherwise.
        notes.nonconvertible = false;
        assert!(keys(&with(&notes).unwrap()).contains(&key));
        // A slot that is a domain slot no more is like any other.
        notes.set_kind(SlotKind::Standard);
        notes.set_kind(SlotKind::Domain);
        assert!(notes.nonconvertible);
        notes.set_kind(SlotKind::School);
        assert!(keys(&with(&notes).unwrap()).contains(&key));
        // A lock that the reader set stays while the kind is another one.
        notes.nonconvertible = true;
        notes.set_kind(SlotKind::Standard);
        assert!(notes.nonconvertible);
    }

    #[test]
    fn each_replacement_has_a_class_that_lists_it() {
        let mut sheet = cleric();
        let first = sheet.classes[0].id;
        let mut draft = ClassDraft::new();
        let start = draft.clone();
        draft.choose_list("Oracle".into());
        draft.choose_style(Style::Known);
        draft.count(&start, None, 1, 2);
        sheet = draft.save(&start, Some(&sheet), None).unwrap();
        let second = sheet.classes[1].id;
        assert_eq!(sheet.classes_with_replacements(), [first]);
        let item = Conversion::preferred(second, spell("bless"), 1);
        sheet = sheet.apply(Change::Conversion(item)).unwrap();
        assert_eq!(sheet.classes_with_replacements(), [first, second]);

        // Both share their slots now, and an old replacement stands for every class.
        let mut draft = ClassDraft::of(&sheet, first).unwrap();
        let start = draft.clone();
        draft.choose_style(Style::Known);
        sheet = draft.save(&start, Some(&sheet), None).unwrap();
        assert_eq!(sheet.classes_with_replacements(), [second]);
        sheet.conversions[0].class_id = None;
        assert_eq!(sheet.classes_with_replacements(), [first]);
        let key = sheet.conversions[0].key;
        sheet = sheet.apply(Change::RemoveConversion(key)).unwrap();
        assert!(sheet.classes_with_replacements().is_empty());
    }

    #[test]
    fn a_changed_starting_list_stays_as_the_reader_wrote_it() {
        let mut value: serde_json::Value = serde_json::from_str(OLD).unwrap();
        let path = "/current/worksheet/conversions";
        let items = value.pointer_mut(path).unwrap().as_array_mut().unwrap();
        items.remove(0);
        let count = items.len();
        let saved = Saved::parse(Some(&value.to_string())).unwrap();
        let sheet = saved.current.unwrap().worksheet;
        assert_eq!(sheet.classes[0].spontaneous, None);
        assert_eq!(sheet.conversions.len(), count);
    }

    #[test]
    fn a_class_takes_its_replacements_and_cantrips_with_it() {
        let sheet = cleric();
        let first = sheet.classes[0].id;
        let mut draft = ClassDraft::new();
        let start = draft.clone();
        draft.choose_list("Druid".into());
        draft.count(&start, None, 1, 1);
        let mut sheet = draft.save(&start, Some(&sheet), None).unwrap();
        let second = sheet.classes[1].id;
        assert_eq!(sheet.classes[1].spontaneous, Some(Ability::Summon));
        for id in [first, second] {
            let item = Conversion::preferred(id, spell("bless"), 1);
            sheet = sheet.apply(Change::Conversion(item)).unwrap();
        }
        assert_eq!(sheet.conversions.len(), 2);
        let one = sheet.apply(Change::RemoveClass(first)).unwrap();
        assert_eq!(one.conversions.len(), 1);
        assert!(one.level(0).is_some());
        let mut off = one.clone();
        off.set_cantrips(second, false).unwrap();
        assert!(off.level(0).is_none());
    }
}
