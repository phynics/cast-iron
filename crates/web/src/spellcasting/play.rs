//! What the page asks of a worksheet at the table: what is left, and which slot comes next.

use crate::ui_language::UiLanguage;
use cast_iron_schema::EntryId;

use super::{CasterClass, ClassProgression, Row, SlotKind, Style, Worksheet};

/// The slots of a class at a spell level.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Slots {
    /// The slots that can still cast a spell. An open one cannot, until it is prepared.
    pub left: usize,
    pub open: usize,
    pub total: usize,
}

impl Worksheet {
    pub fn rows_of(&self, class_id: u32, number: u8) -> impl Iterator<Item = &Row> {
        self.level(number)
            .into_iter()
            .flat_map(|level| &level.rows)
            .filter(move |row| row.class_id == class_id)
    }

    /// Shared slots only count casts. A bonus on a known spell marks a choice outside the
    /// normal allowance, such as a bloodline spell. Keep all choices even after a level change.
    pub fn known_line(
        &self,
        class: &CasterClass,
        number: u8,
        table: Option<&ClassProgression>,
        language: UiLanguage,
    ) -> String {
        if class.style != Style::Known {
            return String::new();
        }
        let limit = class
            .class_level
            .and_then(|level| table?.known.get(usize::from(level - 1))?[usize::from(number)]);
        let (mut ordinary, mut extras) = (0usize, 0usize);
        for row in self.rows_of(class.id, number) {
            if row.notes.kind == SlotKind::Bonus {
                extras += 1;
            } else {
                ordinary += 1;
            }
        }
        let known = language.text("known", "bekannt");
        let of = language.text("of", "von");
        let mut line = match limit {
            None => format!("{ordinary} {known}"),
            Some(limit) => {
                let state = match ordinary.cmp(&usize::from(limit)) {
                    std::cmp::Ordering::Less => "",
                    std::cmp::Ordering::Equal => language.text(" · Full", " · Voll"),
                    std::cmp::Ordering::Greater => {
                        language.text(" · Over limit", " · Limit überschritten")
                    }
                };
                format!("{ordinary} {of} {limit} {known}{state}")
            }
        };
        if extras > 0 {
            let extra = language.text("extra", "zusätzlich");
            line.push_str(&format!(" · {extras} {extra}"));
        }
        line
    }

    /// The slots of a class at a level, or `None` where it has none.
    pub fn slots(&self, class_id: u32, number: u8) -> Option<Slots> {
        let level = self.level(number).filter(|level| level.number > 0)?;
        if let Some(pool) = level.pool(class_id) {
            return Some(Slots {
                left: usize::from(pool.available()),
                open: 0,
                total: usize::from(pool.capacity),
            });
        }
        if !self.class_is_individual(class_id, number) {
            return None;
        }
        let mut slots = Slots::default();
        for row in level.rows.iter().filter(|row| row.class_id == class_id) {
            slots.total += 1;
            if !row.spent {
                *(if row.spell.is_some() {
                    &mut slots.left
                } else {
                    &mut slots.open
                }) += 1;
            }
        }
        (slots.total > 0).then_some(slots)
    }

    /// The spell levels at which a class has something, from the lowest.
    pub fn numbers(&self) -> Vec<u8> {
        let has = |number: &u8| self.classes.iter().any(|class| self.is_at(class, *number));
        (0..=9).filter(has).collect()
    }

    /// Whether a class has something at a level: slots, spells, or cantrips to choose.
    pub fn is_at(&self, class: &CasterClass, number: u8) -> bool {
        number == 0 && class.cantrips
            || self.level(number).is_some_and(|level| {
                level.pool(class.id).is_some()
                    || level.rows.iter().any(|row| row.class_id == class.id)
            })
    }

    /// The level whose slot casts a spell of a class that shares its slots: its own, or the next
    /// higher one with a slot left.
    pub fn level_to_cast(&self, class_id: u32, number: u8) -> Option<u8> {
        self.levels_to_cast(class_id, number).next()
    }

    /// Each level whose slot could cast the spell.
    pub fn levels_to_cast(&self, class_id: u32, number: u8) -> impl Iterator<Item = u8> {
        (number.max(1)..=9).filter(move |&number| {
            let pool = self.level(number).and_then(|level| level.pool(class_id));
            pool.is_some_and(|pool| pool.available() > 0)
        })
    }

    pub fn row(&self, number: u8, key: u32) -> Option<&Row> {
        self.level(number)?.rows.iter().find(|row| row.key == key)
    }

    /// The next slot of a class to prepare, after the slot `key`. `around` goes on from the first one.
    pub fn next_open(&self, class_id: u32, number: u8, key: u32, around: bool) -> Option<u32> {
        let rows = &self.level(number)?.rows;
        let after = rows.iter().position(|row| row.key == key);
        let (before, after) = rows.split_at(after.map_or(0, |at| at + 1));
        let before = before.iter().filter(|_| around);
        (after.iter().chain(before))
            .find(|row| row.class_id == class_id && row.key != key && row.is_open())
            .map(|row| row.key)
    }

    /// The spells that have a row on the page.
    pub fn spells_in_play(&self) -> Vec<EntryId> {
        let rows = self.levels.iter().flat_map(|level| &level.rows);
        let mut spells: Vec<EntryId> = rows.filter_map(|row| row.spell.clone()).collect();
        for class in &self.classes {
            for number in 1..=9 {
                let swaps = self.replacements(class.id, number).into_iter();
                spells.extend(swaps.map(|item| item.spell));
            }
        }
        spells
    }

    /// `Slot 3`, or `Domain slot`. The number counts the slots of the class at this level that are no
    /// domain, school or spirit slot.
    pub fn slot_name(&self, number: u8, key: u32, language: UiLanguage) -> String {
        let slot = language.text("Slot", "Zauberplatz");
        let Some(row) = self.row(number, key) else {
            return slot.into();
        };
        match row.notes.kind {
            SlotKind::Domain => return language.text("Domain slot", "Domänenplatz").into(),
            SlotKind::School => return language.text("School slot", "Schulzauberplatz").into(),
            SlotKind::Spirit => return language.text("Spirit slot", "Geisterzauberplatz").into(),
            SlotKind::Standard | SlotKind::Bonus => (),
        }

        let rows = self.level(number).into_iter().flat_map(|level| &level.rows);
        let of_class =
            rows.filter(|other| other.class_id == row.class_id && !other.notes.kind.is_specialty());
        let before = of_class.take_while(|other| other.key != key).count();
        format!("{slot} {}", before + 1)
    }
}

impl Row {
    pub fn is_open(&self) -> bool {
        self.spell.is_none() && !self.spent
    }

    pub fn is_extra(&self, sheet: &Worksheet) -> bool {
        self.notes.kind == SlotKind::Bonus
            && sheet
                .class(self.class_id)
                .is_some_and(|class| class.style == Style::Known)
    }

    /// The word that sets this slot apart, or the reader's own note.
    pub fn badge(&self) -> Option<&'static str> {
        self.notes
            .kind
            .badge()
            .filter(|_| self.notes.kind != SlotKind::Bonus)
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Change, ClassDraft, LevelTemplate, Style};
    use super::*;

    fn spell(name: &str) -> EntryId {
        EntryId::parse(format!("ref/spell/{name}")).unwrap()
    }

    fn sheet(style: Style, list: &str, counts: &[(u8, u8)]) -> Worksheet {
        let mut draft = ClassDraft::new();
        let start = draft.clone();
        draft.choose_list(list.into());
        draft.choose_style(style);
        for &(level, count) in counts {
            draft.count(&start, None, level, count);
        }
        draft.save(&start, None, None).unwrap()
    }

    #[test]
    fn a_manual_caster_can_mark_extras_without_a_class_table_or_a_slot_change() {
        let mut caster = sheet(Style::Known, "", &[(1, 2)]);
        let class_id = caster.classes[0].id;
        for name in ["sleep", "shield", "grease"] {
            caster = caster
                .apply(Change::AddRow {
                    class_id,
                    number: 1,
                    spell: Some(spell(name)),
                    kind: SlotKind::Standard,
                })
                .unwrap();
        }
        let line =
            |sheet: &Worksheet| sheet.known_line(&sheet.classes[0], 1, None, UiLanguage::English);
        assert_eq!(line(&caster), "3 known");
        let key = caster.rows_of(class_id, 1).next().unwrap().key;
        let extra = caster
            .apply(Change::Notes {
                number: 1,
                key,
                class_id: None,
                notes: super::super::SlotNotes {
                    kind: SlotKind::Bonus,
                    ..Default::default()
                },
            })
            .unwrap();
        assert_eq!(line(&extra), "2 known · 1 extra");
        assert_eq!(extra.slots(class_id, 1), caster.slots(class_id, 1));
        let prepared = extra
            .apply(Change::UpdateClass {
                class_id,
                name: "Custom".into(),
                list: String::new(),
                style: Style::Individual,
                show_book: false,
            })
            .unwrap();
        assert_eq!(line(&prepared), "");
        assert_eq!(prepared.row(1, key).unwrap().notes.kind, SlotKind::Standard);
    }

    #[test]
    fn an_open_slot_does_not_count_as_a_slot_left() {
        let mut sheet = sheet(Style::Individual, "Cleric", &[(1, 3)]);
        let id = sheet.classes[0].id;
        let keys: Vec<u32> = (sheet.level(1).unwrap().rows.iter())
            .map(|row| row.key)
            .collect();
        for change in [
            Change::Assign(1, keys[0], spell("bless")),
            Change::Assign(1, keys[1], spell("bane")),
            Change::Expend(1, keys[0]),
        ] {
            sheet = sheet.apply(change).unwrap();
        }
        let slots = |left, open, total| Some(Slots { left, open, total });
        assert_eq!(sheet.slots(id, 1), slots(1, 1, 3));
        // An open slot that a spell uses up is spent, and comes back open.
        let given = sheet.apply(Change::GiveUp(1, keys[2])).unwrap();
        assert_eq!(given.slots(id, 1), slots(1, 0, 3));
        assert_eq!(given.spent(), 2);
        assert!(given.apply(Change::GiveUp(1, keys[2])).is_err());
        let restored = given.apply(Change::RestoreAll).unwrap();
        assert_eq!(restored.slots(id, 1), slots(2, 1, 3));
        assert_eq!(sheet.slots(id, 2), None);
        assert_eq!(sheet.slots(id, 0), None);
    }

    #[test]
    fn a_spell_takes_the_next_higher_slot_when_its_own_level_is_empty() {
        let mut sheet = sheet(Style::Known, "Sorcerer", &[(1, 1), (2, 0), (3, 2)]);
        let class_id = sheet.classes[0].id;
        assert_eq!(sheet.level_to_cast(class_id, 1), Some(1));
        assert_eq!(
            sheet.levels_to_cast(class_id, 1).collect::<Vec<_>>(),
            [1, 3]
        );
        for number in [1, 3, 3] {
            assert_eq!(sheet.level_to_cast(class_id, 1), Some(number));
            sheet = sheet
                .apply(Change::ExpendPool { class_id, number })
                .unwrap();
        }
        assert_eq!(sheet.level_to_cast(class_id, 1), None);
    }

    #[test]
    fn preparing_goes_on_to_the_next_open_slot_of_the_class() {
        let first = sheet(Style::Individual, "Cleric", &[(1, 3)]);
        let sheet = first
            .apply(Change::AddClass {
                name: "Wizard".into(),
                style: Style::Individual,
                list: "Wizard".into(),
                show_book: true,
                class_level: None,
                ability_score: None,
                specialty: Some(SlotKind::School),
                templates: vec![LevelTemplate {
                    level: 1,
                    base: 1,
                    bonus: 0,
                    specialty: Some(SlotKind::School),
                }],
                cantrips: false,
            })
            .unwrap();
        let (cleric, wizard) = (sheet.classes[0].id, sheet.classes[1].id);
        let keys: Vec<u32> = (sheet.level(1).unwrap().rows.iter())
            .map(|row| row.key)
            .collect();
        assert_eq!(sheet.next_open(cleric, 1, keys[0], true), Some(keys[1]));
        assert_eq!(sheet.next_open(cleric, 1, keys[2], true), Some(keys[0]));
        assert_eq!(sheet.next_open(wizard, 1, keys[4], true), Some(keys[3]));
        assert_eq!(sheet.next_open(cleric, 1, keys[2], false), None);
        let names: Vec<String> = keys
            .iter()
            .map(|&key| sheet.slot_name(1, key, UiLanguage::English))
            .collect();
        assert_eq!(
            names,
            ["Slot 1", "Slot 2", "Slot 3", "Slot 1", "School slot"]
        );
        let names: Vec<_> = keys
            .iter()
            .map(|&key| sheet.slot_name(1, key, UiLanguage::German))
            .collect();
        assert_eq!(
            names,
            [
                "Zauberplatz 1",
                "Zauberplatz 2",
                "Zauberplatz 3",
                "Zauberplatz 1",
                "Schulzauberplatz"
            ]
        );
        let filled = sheet
            .apply(Change::Assign(1, keys[1], spell("bless")))
            .unwrap();
        assert_eq!(filled.next_open(cleric, 1, keys[0], true), Some(keys[2]));
        let used = filled.apply(Change::GiveUp(1, keys[2])).unwrap();
        assert_eq!(used.next_open(cleric, 1, keys[0], true), None);
    }
}
