//! The form of a class: what the reader says about it, and the slots that come from that.

use super::replace::Ability;
use super::{Change, ClassProgression, LevelTemplate, MAX_COUNT, SlotKind, Style, Worksheet};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ClassDraft {
    /// The class that the form changes, or `None` for a new one.
    pub id: Option<u32>,
    /// The class of the library, which gives the spell list and the class table.
    pub list: String,
    /// The reader's own name. Without one the class has the name of its list.
    pub name: String,
    /// 0 stands for a level that an old worksheet does not name.
    pub level: u8,
    /// 0 stands for a score that the reader has not given.
    pub score: u8,
    pub style: Style,
    pub specialty: Option<SlotKind>,
    pub cantrips: bool,
    pub book: bool,
    pub spontaneous: Option<Ability>,
    /// The slots that the reader counted. Without them the class table counts.
    pub by_hand: Option<Vec<LevelTemplate>>,
    /// Whether the reader chose the style or the spellbook, which the class then leaves alone.
    chose_style: bool,
    chose_book: bool,
    /// The slots that the class has on the worksheet.
    has: Vec<LevelTemplate>,
    /// The slots of each level that hold a spell or are spent, first the standard and then the bonus
    /// ones. They cannot be counted away.
    held: Vec<(u8, u8, u8)>,
}

impl ClassDraft {
    pub fn new() -> Self {
        Self {
            level: 1,
            cantrips: true,
            ..Self::default()
        }
    }

    pub fn of(sheet: &Worksheet, id: u32) -> Option<Self> {
        let class = sheet.class(id)?;
        let own_name = class.name != class.list.trim();
        let (has, held) = sheet.counted_slots(id);
        Some(Self {
            id: Some(id),
            list: class.list.clone(),
            name: if own_name {
                class.name.clone()
            } else {
                String::new()
            },
            level: class.class_level.unwrap_or(0),
            score: class.ability_score.unwrap_or(0),
            style: class.style,
            specialty: class.specialty,
            cantrips: class.cantrips,
            book: class.show_book,
            spontaneous: class.spontaneous,
            by_hand: None,
            chose_style: true,
            chose_book: true,
            has,
            held,
        })
    }

    pub fn shown_name(&self) -> &str {
        match (self.name.trim(), self.list.trim()) {
            ("", "") => "Spellcaster",
            ("", list) => list,
            (name, _) => name,
        }
    }

    /// Takes another class. A new one starts as its text and its table say.
    pub fn choose_list(&mut self, list: String) {
        self.spontaneous = Ability::starts_with(&list);
        self.by_hand = None;
        self.list = list;
    }

    /// Takes what the class table says about a new class, but not over a choice of the reader.
    pub fn take_defaults(&mut self, table: &ClassProgression) {
        if self.id.is_some() {
            return;
        }
        if !self.chose_style {
            self.style = table.style;
        }
        if !self.chose_book {
            self.book = table.show_book;
        }
        self.cantrips = table.has_cantrips;
        self.specialty = table.default_specialty;
        self.special_by_hand();
    }

    pub fn choose_style(&mut self, style: Style) {
        self.style = style;
        self.chose_style = true;
        self.special_by_hand();
    }

    pub fn choose_book(&mut self, book: bool) {
        self.book = book;
        self.chose_book = true;
    }

    /// Only a class with a spell in each slot has a slot of these kinds.
    fn special(&self) -> Option<SlotKind> {
        self.specialty.filter(|_| self.style == Style::Individual)
    }

    pub fn choose_specialty(&mut self, kind: Option<SlotKind>) {
        self.specialty = kind;
        self.special_by_hand();
    }

    /// The slots that the reader counted have the slot of the specialty besides, as the table has.
    fn special_by_hand(&mut self) {
        let kind = self.special();
        for slot in self.by_hand.iter_mut().flatten() {
            slot.specialty = kind.filter(|_| slot.base > 0 || slot.bonus > 0);
        }
    }

    /// Whether the slots stay as the worksheet has them. Another way to cast changes no number.
    fn keeps(&self, start: &Self) -> bool {
        self.by_hand.is_none()
            && self.id.is_some()
            && self.list == start.list
            && self.level == start.level
            && self.score == start.score
            && self.specialty == start.specialty
    }

    /// The slots of each level. `start` is the form as it opened.
    pub fn slots(&self, start: &Self, table: Option<&ClassProgression>) -> Vec<LevelTemplate> {
        if let Some(slots) = &self.by_hand {
            return (slots.iter())
                .filter(|slot| slot.total() > 0)
                .cloned()
                .collect();
        }
        match table {
            _ if self.keeps(start) => self.has.clone(),
            Some(table) if self.level > 0 => {
                let score = Some(self.score).filter(|score| *score > 0);
                table.templates(self.level, score, self.special())
            }
            _ => self.has.clone(),
        }
    }

    /// Changes the number of slots of a level by hand, without the domain, school or spirit slot.
    /// The other levels keep what they show, and the bonus slots go last.
    pub fn count(&mut self, start: &Self, table: Option<&ClassProgression>, level: u8, total: u8) {
        let mut slots = self.slots(start, table);
        let kind = self.special();
        let at = slots.iter().position(|slot| slot.level >= level);
        let at = at.unwrap_or(slots.len());
        if slots.get(at).is_none_or(|slot| slot.level != level) {
            slots.insert(
                at,
                LevelTemplate {
                    level,
                    base: 0,
                    bonus: 0,
                    specialty: None,
                },
            );
        }
        let slot = &mut slots[at];
        let total = total.min(MAX_COUNT).max(self.least(level));
        slot.bonus = slot.bonus.min(total - self.held_of(level).0);
        slot.base = total - slot.bonus;
        slot.specialty = kind.filter(|_| total > 0);
        self.by_hand = Some(slots);
    }

    /// Takes the slots of the class table in the place of those that the class has.
    pub fn follow_table(&mut self, table: &ClassProgression) {
        let score = Some(self.score).filter(|score| *score > 0);
        self.by_hand = Some(table.templates(self.level.max(1), score, self.special()));
    }

    fn held_of(&self, level: u8) -> (u8, u8) {
        let held = self.held.iter().find(|held| held.0 == level);
        held.map_or((0, 0), |held| (held.1, held.2))
    }

    /// The least number that `count` can set, as a slot with a spell or a spent slot stays.
    pub fn least(&self, level: u8) -> u8 {
        let (base, bonus) = self.held_of(level);
        base.saturating_add(bonus)
    }

    /// The worksheet with this class, or why there is none.
    pub fn save(
        &self,
        start: &Self,
        sheet: Option<&Worksheet>,
        table: Option<&ClassProgression>,
    ) -> Result<Worksheet, &'static str> {
        let name = self.shown_name().to_owned();
        let slots = self.slots(start, table);
        let score = Some(self.score).filter(|score| *score > 0);
        let level = Some(self.level).filter(|level| *level > 0);
        if self.id.is_none() && slots.is_empty() {
            return Err("Give the class at least one spell slot.");
        }
        let missing = "Class is missing.";
        let mut next = match (sheet, self.id) {
            (None, _) => Worksheet::new(
                name,
                self.style,
                self.list.clone(),
                self.book,
                level,
                score,
                self.special(),
                slots,
                self.cantrips,
            )?,
            (Some(sheet), None) => sheet.apply(Change::AddClass {
                name,
                style: self.style,
                list: self.list.clone(),
                show_book: self.book,
                class_level: level,
                ability_score: score,
                specialty: self.special(),
                templates: slots,
                cantrips: self.cantrips,
            })?,
            (Some(sheet), Some(class_id)) => {
                sheet.class(class_id).ok_or(missing)?;
                let next = sheet.apply(Change::UpdateClass {
                    class_id,
                    name,
                    style: self.style,
                    list: self.list.clone(),
                    show_book: self.book,
                })?;
                if self.keeps(start) || (self.by_hand.is_none() && table.is_none()) {
                    next
                } else {
                    next.apply(Change::FillClass {
                        class_id,
                        class_level: level,
                        ability_score: score,
                        specialty: self.special(),
                        templates: slots,
                        cantrips: false,
                    })?
                }
            }
        };
        let id = self.id.or(next.classes.last().map(|class| class.id));
        let id = id.ok_or(missing)?;
        let class = next.class_mut(id)?;
        class.spontaneous = self
            .spontaneous
            .filter(|_| class.style == Style::Individual);
        class.class_level = level;
        class.ability_score = score;
        next.set_cantrips(id, self.cantrips)?;
        if !next.levels.iter().any(|level| level.number > 0) {
            return Err("Keep at least one spell slot on the worksheet.");
        }
        next.group_by_class();
        next.validate()?;
        Ok(next)
    }
}

impl Worksheet {
    /// The slots of a class as a class table gives them, and those that cannot be counted away.
    fn counted_slots(&self, id: u32) -> (Vec<LevelTemplate>, Vec<(u8, u8, u8)>) {
        let (mut has, mut held) = (Vec::new(), Vec::new());
        for number in 1..=9 {
            let Some(level) = self.level(number) else {
                continue;
            };
            let (base, bonus, specialty, held_here);
            if let Some(pool) = level.pool(id) {
                bonus = pool.bonus;
                base = pool.capacity - pool.bonus.min(pool.capacity);
                specialty = None;
                held_here = (number, pool.used.saturating_sub(bonus), 0);
            } else {
                let rows = || level.rows.iter().filter(|row| row.class_id == id);
                let count = |kind, all: bool| {
                    let of_kind = rows().filter(|row| row.notes.kind == kind);
                    let count = of_kind.filter(|row| all || row.spent || row.spell.is_some());
                    count.count().min(usize::from(MAX_COUNT)) as u8
                };
                if !self.class_is_individual(id, number) || rows().next().is_none() {
                    continue;
                }
                base = count(SlotKind::Standard, true);
                bonus = count(SlotKind::Bonus, true);
                specialty = (rows().map(|row| row.notes.kind)).find(|kind| kind.is_specialty());
                held_here = (
                    number,
                    count(SlotKind::Standard, false),
                    count(SlotKind::Bonus, false),
                );
            }
            has.push(LevelTemplate {
                level: number,
                base,
                bonus,
                specialty,
            });
            held.push(held_here);
        }
        (has, held)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn slot(base: u8) -> super::super::TableSlot {
        super::super::TableSlot {
            base,
            table_specialty: 0,
        }
    }

    /// A table that gives `level` slots of level 1, and from class level 3 one of level 2.
    fn table(style: Style) -> ClassProgression {
        ClassProgression {
            style,
            ability: Some("Wisdom"),
            default_specialty: (style == Style::Individual).then_some(SlotKind::Domain),
            show_book: false,
            has_cantrips: true,
            known: vec![],
            levels: (1..=20)
                .map(|level: u8| {
                    let mut row = vec![(1, slot(level.min(4)))];
                    if level > 2 {
                        row.push((2, slot(1)));
                    }
                    row
                })
                .collect(),
        }
    }

    #[test]
    fn a_late_school_slot_only_applies_to_levels_still_counted_by_hand() {
        let start = ClassDraft::new();
        let mut draft = start.clone();
        draft.choose_list("Wizard".into());
        draft.count(&start, None, 1, 5);
        draft.count(&start, None, 2, 1);
        draft.count(&start, None, 2, 0);
        let mut wizard = table(Style::Individual);
        wizard.default_specialty = Some(SlotKind::School);
        draft.take_defaults(&wizard);
        let slots = draft.slots(&start, Some(&wizard));
        assert_eq!(slots.len(), 1);
        assert_eq!(slots[0].level, 1);
        assert_eq!(slots[0].base, 5);
        assert_eq!(slots[0].specialty, Some(SlotKind::School));
    }

    fn new_class(list: &str, style: Style, level: u8) -> Worksheet {
        let mut draft = ClassDraft::new();
        let start = draft.clone();
        draft.choose_list(list.into());
        draft.take_defaults(&table(style));
        draft.level = level;
        draft.score = 14;
        draft.save(&start, None, Some(&table(style))).unwrap()
    }

    fn counts(sheet: &Worksheet, id: u32) -> Vec<(u8, usize)> {
        (1..=9)
            .filter_map(|number| Some((number, sheet.slots(id, number)?.total)))
            .collect()
    }

    #[test]
    fn a_new_class_takes_its_slots_from_the_class_table() {
        let sheet = new_class("Cleric", Style::Individual, 3);
        let class = &sheet.classes[0];
        assert_eq!(
            (class.name.as_str(), class.class_level),
            ("Cleric", Some(3))
        );
        assert_eq!(class.specialty, Some(SlotKind::Domain));
        assert!(class.cantrips && sheet.level(0).is_some());
        // Three and one of the table, one bonus slot each, and the domain slots.
        assert_eq!(counts(&sheet, class.id), [(1, 5), (2, 3)]);
    }

    #[test]
    fn a_form_that_changes_nothing_leaves_the_worksheet_alone() {
        for style in Style::ALL {
            let mut sheet = new_class("Cleric", style, 3);
            let id = sheet.classes[0].id;
            // The reader changed the slots by hand, so the class table does not say them.
            if style == Style::Individual {
                sheet = sheet
                    .apply(Change::AddRow {
                        class_id: id,
                        number: 1,
                        spell: None,
                        kind: SlotKind::Standard,
                    })
                    .unwrap();
            }
            let draft = ClassDraft::of(&sheet, id).unwrap();
            for table in [None, Some(&table(style))] {
                assert_eq!(draft.save(&draft, Some(&sheet), table).unwrap(), sheet);
            }
            let mut renamed = draft.clone();
            renamed.name = "Mirel".into();
            let next = renamed.save(&draft, Some(&sheet), Some(&table(style)));
            let next = next.unwrap();
            assert_eq!(counts(&next, id), counts(&sheet, id));
            assert_eq!(next.classes[0].name, "Mirel");
        }
    }

    #[test]
    fn a_higher_level_adds_slots_and_keeps_the_spells() {
        let sheet = new_class("Cleric", Style::Individual, 2);
        let id = sheet.classes[0].id;
        let key = sheet.level(1).unwrap().rows[0].key;
        let bless = cast_iron_schema::EntryId::parse("ref/spell/bless").unwrap();
        let sheet = sheet.apply(Change::Assign(1, key, bless.clone())).unwrap();
        let start = ClassDraft::of(&sheet, id).unwrap();
        let mut draft = start.clone();
        draft.level = 3;
        let table = table(Style::Individual);
        let next = draft.save(&start, Some(&sheet), Some(&table)).unwrap();
        assert_eq!(counts(&next, id), [(1, 5), (2, 3)]);
        assert_eq!(next.row(1, key).unwrap().spell, Some(bless));
    }

    #[test]
    fn slots_counted_by_hand_win_over_the_class_table() {
        let sheet = new_class("Cleric", Style::Individual, 3);
        let id = sheet.classes[0].id;
        let start = ClassDraft::of(&sheet, id).unwrap();
        let table = table(Style::Individual);
        let mut draft = start.clone();
        draft.count(&start, Some(&table), 2, 0);
        draft.count(&start, Some(&table), 4, 2);
        let next = draft.save(&start, Some(&sheet), Some(&table)).unwrap();
        assert_eq!(counts(&next, id), [(1, 5), (4, 3)]);
        // The class table takes over again.
        draft.follow_table(&table);
        let next = draft.save(&start, Some(&sheet), Some(&table)).unwrap();
        assert_eq!(counts(&next, id), counts(&sheet, id));

        // A slot with a spell cannot be counted away, and the bonus slot goes last.
        let keys: Vec<u32> = (sheet.level(1).unwrap().rows.iter())
            .map(|row| row.key)
            .collect();
        let used = sheet.apply(Change::GiveUp(1, keys[0])).unwrap();
        let start = ClassDraft::of(&used, id).unwrap();
        let mut draft = start.clone();
        assert_eq!((draft.least(1), draft.least(2)), (1, 0));
        draft.count(&start, None, 1, 0);
        let next = draft.save(&start, Some(&used), None).unwrap();
        assert_eq!(counts(&next, id), [(1, 2), (2, 3)]);
    }

    #[test]
    fn a_class_without_slots_is_not_saved() {
        let mut draft = ClassDraft::new();
        let start = draft.clone();
        assert!(draft.save(&start, None, None).is_err());
        draft.count(&start, None, 1, 1);
        let sheet = draft.save(&start, None, None).unwrap();
        assert_eq!(sheet.classes[0].name, "Spellcaster");
        let start = ClassDraft::of(&sheet, sheet.classes[0].id).unwrap();
        let mut none = start.clone();
        none.count(&start, None, 1, 0);
        assert!(none.save(&start, Some(&sheet), None).is_err());
    }

    #[test]
    fn another_way_to_cast_keeps_the_number_of_slots() {
        let sheet = new_class("Cleric", Style::Individual, 3);
        let id = sheet.classes[0].id;
        let start = ClassDraft::of(&sheet, id).unwrap();
        let mut draft = start.clone();
        draft.choose_style(Style::Known);
        let table = table(Style::Individual);
        let next = draft.save(&start, Some(&sheet), Some(&table)).unwrap();
        assert_eq!(counts(&next, id), counts(&sheet, id));
        assert_eq!(next.classes[0].specialty, None);
    }
}
