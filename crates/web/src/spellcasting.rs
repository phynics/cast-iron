//! The worksheet records choices and expenditures without deciding casting legality.

use crate::class_summary;
use crate::views::progression;
use cast_iron_schema::{Block, EntryId, RuleEntry, headings::plain_text};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

mod draft;
mod play;
mod replace;
pub use draft::ClassDraft;
pub use play::Slots;
pub use replace::{Ability, PREFERRED, Replacement};

pub const MAX_COUNT: u8 = 99;
pub const MAX_CLASSES: usize = 8;
pub const MAX_REFERENCES: usize = 512;
// The limit accommodates a worksheet filled to the row and text limits, including
// JSON escaping and multi-byte labels.
pub const MAX_TRANSFER_BYTES: usize = 4 * 1024 * 1024;
/// Version 3 (2026-12): a class has its own cantrips and spontaneous casting, a replacement names its
/// class and whether it takes an open slot, and an open slot can be spent. A worksheet of version 1
/// or 2 opens as one of version 3, and the record on the device changes with the next change to it.
pub const VERSION: u8 = 3;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Style {
    #[default]
    Individual,
    Known,
    Hybrid,
}

impl Style {
    pub const ALL: [Self; 3] = [Self::Individual, Self::Known, Self::Hybrid];

    pub fn label(self) -> &'static str {
        match self {
            Self::Individual => "Prepared",
            Self::Known => "Spontaneous",
            Self::Hybrid => "Hybrid",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SlotKind {
    #[default]
    Standard,
    Bonus,
    Domain,
    School,
    /// The slot for each spell level that a shaman's spirit magic gives.
    Spirit,
}

impl SlotKind {
    pub const ALL: [Self; 5] = [
        Self::Standard,
        Self::Bonus,
        Self::Domain,
        Self::School,
        Self::Spirit,
    ];
    /// The kinds that add one slot for each spell level, from a class choice.
    pub const SPECIALTIES: [Self; 3] = [Self::Domain, Self::School, Self::Spirit];

    pub fn is_specialty(self) -> bool {
        Self::SPECIALTIES.contains(&self)
    }

    /// The key of this kind in a menu, which `from_key` reads.
    pub fn key(self) -> String {
        self.label().to_lowercase()
    }

    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.key() == key)
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Standard => "Standard",
            Self::Bonus => "Bonus",
            Self::Domain => "Domain",
            Self::School => "School",
            Self::Spirit => "Spirit",
        }
    }

    pub fn badge(self) -> Option<&'static str> {
        (self != Self::Standard).then(|| self.label())
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SlotNotes {
    #[serde(default)]
    pub kind: SlotKind,
    pub label: String,
    pub nonconvertible: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CasterClass {
    pub id: u32,
    pub name: String,
    pub style: Style,
    pub list: String,
    pub show_book: bool,
    #[serde(default)]
    pub class_level: Option<u8>,
    #[serde(default)]
    pub ability_score: Option<u8>,
    #[serde(default)]
    pub specialty: Option<SlotKind>,
    /// The spells that the class casts in the place of a prepared one.
    #[serde(default)]
    pub spontaneous: Option<Ability>,
    #[serde(default)]
    pub cantrips: bool,
}

impl CasterClass {
    pub fn summary_label(&self) -> String {
        match self.class_level {
            Some(level) => format!("{} {level}", self.name),
            None => self.name.clone(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Pool {
    pub class_id: u32,
    pub capacity: u8,
    pub used: u8,
    #[serde(default)]
    pub bonus: u8,
}

impl Pool {
    pub fn available(&self) -> u8 {
        self.capacity.saturating_sub(self.used)
    }

    pub fn balance(&self) -> String {
        if self.bonus > 0 {
            format!(
                "{} of {} slots available ({} includes {} bonus)",
                self.available(),
                self.capacity,
                self.capacity,
                self.bonus
            )
        } else {
            format!("{} of {} slots available", self.available(), self.capacity)
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Row {
    pub key: u32,
    pub class_id: u32,
    pub spell: Option<EntryId>,
    pub spent: bool,
    pub notes: SlotNotes,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Level {
    pub number: u8,
    pub pools: Vec<Pool>,
    pub rows: Vec<Row>,
}

impl Level {
    pub fn pool(&self, class_id: u32) -> Option<&Pool> {
        self.pools.iter().find(|pool| pool.class_id == class_id)
    }

    pub fn spent(&self) -> usize {
        self.pools
            .iter()
            .map(|pool| usize::from(pool.used))
            .sum::<usize>()
            + self.rows.iter().filter(|row| row.spent).count()
    }

    /// Moves the slots of a class into one pool. A spell in several slots stays once, because one
    /// row of a shared pool can be cast again and again.
    fn slots_to_pool(&mut self, class_id: u32) {
        let (mut capacity, mut used, mut bonus) = (0usize, 0usize, 0usize);
        let mut kept: Vec<Row> = Vec::with_capacity(self.rows.len());
        for mut row in std::mem::take(&mut self.rows) {
            if row.class_id != class_id {
                kept.push(row);
                continue;
            }
            capacity += 1;
            used += usize::from(row.spent);
            bonus += usize::from(row.notes.kind == SlotKind::Bonus);
            if row.spell.is_none() {
                continue;
            }
            if let Some(first) = kept
                .iter_mut()
                .find(|first| first.class_id == class_id && first.spell == row.spell)
            {
                if first.notes.label.is_empty() {
                    first.notes.label = row.notes.label;
                }
                continue;
            }
            row.spent = false;
            row.notes.kind = SlotKind::Standard;
            row.notes.nonconvertible = false;
            kept.push(row);
        }
        self.rows = kept;
        if capacity > 0 {
            let count = |n: usize| n.min(usize::from(MAX_COUNT)) as u8;
            self.pools.push(Pool {
                class_id,
                capacity: count(capacity),
                used: count(used),
                bonus: count(bonus),
            });
        }
    }

    /// The slots of one class at this level. `short` leaves out what is zero, for a line that
    /// names several classes.
    fn class_balance(&self, class: &CasterClass, short: bool) -> Option<String> {
        if class.style != Style::Individual {
            let pool = self.pool(class.id)?;
            return Some(if short {
                format!("{} of {} pooled", pool.available(), pool.capacity)
            } else {
                pool.balance()
            });
        }
        let rows = || self.rows.iter().filter(|row| row.class_id == class.id);
        let total = rows().count();
        if total == 0 {
            return None;
        }
        let open = (rows())
            .filter(|row| row.spell.is_none() && !row.spent)
            .count();
        let spent = rows().filter(|row| row.spent).count();
        let ready = total.saturating_sub(open + spent);
        let mut parts = Vec::new();
        for (count, state) in [(ready, "ready"), (open, "open"), (spent, "spent")] {
            if count > 0 || !short {
                parts.push(format!("{count} {state}"));
            }
        }
        Some(parts.join(", "))
    }

    /// `3 ready, 1 open, 0 spent`, or a part for each class when several have slots here.
    pub fn balance(&self, worksheet: &Worksheet) -> String {
        if self.number == 0 {
            return "Reusable".into();
        }
        let mut parts = Vec::new();
        for class in &worksheet.classes {
            if let Some(balance) = self.class_balance(class, true) {
                parts.push((class, balance));
            }
        }
        match parts.as_slice() {
            [] => "0 slots".into(),
            [(class, _)] => self.class_balance(class, false).unwrap_or_default(),
            _ => parts
                .iter()
                .map(|(class, balance)| format!("{}: {balance}", class.name))
                .collect::<Vec<_>>()
                .join(" · "),
        }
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
    /// The class that has it. One of an old worksheet can stand for every class.
    #[serde(default)]
    pub class_id: Option<u32>,
    /// Whether it takes an open slot too, as Preferred Spell does.
    #[serde(default)]
    pub open: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Worksheet {
    pub classes: Vec<CasterClass>,
    pub levels: Vec<Level>,
    pub book: Vec<EntryId>,
    pub conversions: Vec<Conversion>,
    next_key: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LevelTemplate {
    pub level: u8,
    pub base: u8,
    pub bonus: u8,
    pub specialty: Option<SlotKind>,
}

impl LevelTemplate {
    pub fn total(&self) -> u8 {
        self.base
            .saturating_add(self.bonus)
            .saturating_add(u8::from(self.specialty.is_some()))
            .min(MAX_COUNT)
    }
}

/// PF1e Core Rulebook Table 1–3: bonus spells per day from a high casting ability score.
pub fn bonus_slots(ability_score: u8, spell_level: u8) -> u8 {
    if spell_level == 0 || ability_score < 10u8.saturating_add(spell_level) {
        return 0;
    }
    let modifier = (i16::from(ability_score) - 10).div_euclid(2);
    if modifier < i16::from(spell_level) {
        return 0;
    }
    ((modifier - i16::from(spell_level)) / 4 + 1).min(i16::from(MAX_COUNT)) as u8
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TableSlot {
    pub base: u8,
    pub table_specialty: u8,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ClassProgression {
    pub style: Style,
    pub ability: Option<&'static str>,
    pub default_specialty: Option<SlotKind>,
    pub show_book: bool,
    pub has_cantrips: bool,
    /// Index 0 = class level 1 .. index 19 = class level 20.
    pub levels: Vec<Vec<(u8, TableSlot)>>,
}

impl ClassProgression {
    /// Why the class table gives no slots at a class level for which `templates` is empty.
    pub fn no_slots(&self, class_level: u8) -> String {
        let index = usize::from(class_level.saturating_sub(1));
        let Some(row) = self.levels.get(index) else {
            return format!("This class table ends at level {}.", self.levels.len());
        };
        if let Some(&(spell_level, _)) = row.first() {
            // A bonus slot of spell level N needs an ability modifier of N.
            return format!(
                "At class level {class_level}, only an ability score of {} or higher gives spell slots.",
                10 + 2 * spell_level
            );
        }
        match self.levels.iter().position(|row| !row.is_empty()) {
            Some(first) => format!("This class has no spell slots before level {}.", first + 1),
            None => "This class has no spell slots.".into(),
        }
    }

    pub fn templates(
        &self,
        class_level: u8,
        ability_score: Option<u8>,
        specialty: Option<SlotKind>,
    ) -> Vec<LevelTemplate> {
        let index = usize::from(class_level.saturating_sub(1));
        let Some(row) = self.levels.get(index) else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for &(spell_level, slot) in row {
            let bonus = ability_score.map_or(0, |score| bonus_slots(score, spell_level));
            let spec = if specialty.is_some() { specialty } else { None };
            // A "0" base slot (e.g., Paladin/Ranger) only yields slots when bonus or specialty > 0.
            let total = slot
                .base
                .saturating_add(bonus)
                .saturating_add(u8::from(spec.is_some()));
            if total > 0 {
                out.push(LevelTemplate {
                    level: spell_level,
                    base: slot.base,
                    bonus,
                    specialty: spec,
                });
            }
        }
        out
    }
}

fn parse_spell_col_level(header: &str) -> Option<u8> {
    let header = header.trim().to_lowercase();
    let digits = header.trim_end_matches(|c: char| c.is_ascii_alphabetic());
    let suffix = &header[digits.len()..];
    if digits.is_empty() || !digits.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let level: u8 = digits.parse().ok()?;
    if level > 9 {
        return None;
    }
    match suffix {
        "" | "st" | "nd" | "rd" | "th" => Some(level),
        _ => None,
    }
}

fn parse_slot_cell(text: &str) -> Option<TableSlot> {
    let trimmed = text.trim();
    if trimmed.is_empty() || matches!(trimmed, "-" | "—" | "–") {
        return None;
    }
    let mut parts = trimmed.split('+');
    let first = parts.next()?.trim();
    let base_digits: String = first.chars().take_while(char::is_ascii_digit).collect();
    if base_digits.is_empty() {
        return None;
    }
    let base: u8 = base_digits.parse().ok()?;
    let table_specialty = match parts.next() {
        Some(rest) => {
            let digits: String = rest
                .trim()
                .chars()
                .take_while(char::is_ascii_digit)
                .collect();
            digits.parse().unwrap_or(0)
        }
        None => 0,
    };
    Some(TableSlot {
        base,
        table_specialty,
    })
}

/// Reads a class entry's spells-per-day progression table and casting defaults.
pub fn parse_class_progression(entry: &RuleEntry) -> Option<ClassProgression> {
    parse_class_progression_parts(&entry.title, &entry.fields, &entry.body)
}

fn parse_class_progression_parts(
    title: &str,
    fields: &cast_iron_schema::TypedFields,
    body: &[Block],
) -> Option<ClassProgression> {
    let summary = class_summary::read(fields, body).summary;
    let spells_table = body.iter().find_map(|block| match block {
        Block::Table(table) => progression::split(table)?.spells,
        _ => None,
    })?;
    let head = spells_table.head.first()?;
    let mut cols: Vec<(usize, u8)> = Vec::new();
    for (idx, cell) in head.cells.iter().enumerate().skip(1) {
        if let Some(level) = parse_spell_col_level(&plain_text(&cell.content)) {
            cols.push((idx, level));
        }
    }
    if cols.is_empty() || !cols.iter().any(|(_, level)| *level > 0) {
        return None;
    }

    // The spells-per-day table of a spontaneous class has no 0-level column, so the class's
    // features also say whether it has cantrips.
    let mut has_cantrips = fields
        .features()
        .iter()
        .any(|feature| matches!(feature.anchor.as_str(), "cantrips" | "orisons" | "knacks"));
    let mut has_table_specialty = false;
    let mut levels = Vec::with_capacity(spells_table.body.len());
    for row in &spells_table.body {
        let mut row_slots = Vec::new();
        for &(col_idx, spell_level) in &cols {
            let Some(cell) = row.cells.get(col_idx) else {
                continue;
            };
            let text = plain_text(&cell.content);
            if spell_level == 0 {
                if parse_slot_cell(&text).is_some() {
                    has_cantrips = true;
                }
                continue;
            }
            if let Some(slot) = parse_slot_cell(&text) {
                if slot.table_specialty > 0 {
                    has_table_specialty = true;
                }
                row_slots.push((spell_level, slot));
            }
        }
        levels.push(row_slots);
    }
    if levels.is_empty() {
        return None;
    }

    let title = title.trim();
    let style = if title.eq_ignore_ascii_case("arcanist") {
        Style::Hybrid
    } else if summary.casting.style == Some("spontaneous") {
        Style::Known
    } else {
        Style::Individual
    };
    let show_book = matches!(
        title.to_lowercase().as_str(),
        "wizard" | "alchemist" | "magus" | "arcanist" | "witch" | "investigator"
    );
    let default_specialty = if title.eq_ignore_ascii_case("wizard") {
        Some(SlotKind::School)
    } else if title.eq_ignore_ascii_case("shaman") {
        Some(SlotKind::Spirit)
    } else if has_table_specialty {
        Some(SlotKind::Domain)
    } else {
        None
    };

    Some(ClassProgression {
        style,
        ability: summary.casting.ability,
        default_specialty,
        show_book,
        has_cantrips,
        levels,
    })
}

// --- v1 migration types ---

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SlotNotesV1 {
    label: String,
    nonconvertible: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RowV1 {
    key: u32,
    spell: Option<EntryId>,
    spent: bool,
    notes: SlotNotesV1,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct LevelV1 {
    number: u8,
    capacity: u8,
    used: u8,
    rows: Vec<RowV1>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct WorksheetV1 {
    style: Style,
    list: String,
    show_book: bool,
    levels: Vec<LevelV1>,
    book: Vec<EntryId>,
    conversions: Vec<Conversion>,
    next_key: u32,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct TransferV1 {
    version: u8,
    worksheet: WorksheetV1,
}

#[derive(Deserialize)]
struct VersionOnly {
    version: u8,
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
        let head: VersionOnly =
            serde_json::from_slice(text.as_bytes()).map_err(|_| "Invalid worksheet data.")?;
        let transfer = match head.version {
            1 => {
                let v1: TransferV1 = serde_json::from_slice(text.as_bytes())
                    .map_err(|_| "Invalid worksheet data.")?;
                Self::from_v1(v1.worksheet)?
            }
            2 | VERSION => serde_json::from_slice::<Self>(text.as_bytes())
                .map_err(|_| "Invalid worksheet data.")?
                .upgraded(),
            _ => return Err("Unsupported worksheet version."),
        };
        transfer.validate()?;
        Ok(transfer)
    }

    /// A worksheet of version 2 has the form of today, so only what it means changes.
    fn upgraded(mut self) -> Self {
        if self.version == 2 {
            self.version = VERSION;
            self.worksheet.upgrade();
        }
        self
    }

    fn from_v1(v1: WorksheetV1) -> Result<Self, &'static str> {
        check(v1.next_key > 0, "Invalid worksheet limits.")?;
        let class_id = v1.next_key;
        let next_key = class_id
            .checked_add(1)
            .ok_or("Worksheet has run out of row keys.")?;
        let name = if v1.list.trim().is_empty() {
            "Spellcaster".to_owned()
        } else {
            v1.list.trim().chars().take(60).collect()
        };
        let class = CasterClass {
            id: class_id,
            name,
            style: v1.style,
            list: v1.list,
            show_book: v1.show_book,
            class_level: None,
            ability_score: None,
            specialty: None,
            spontaneous: None,
            cantrips: false,
        };
        let mut levels = Vec::with_capacity(v1.levels.len());
        for level in v1.levels {
            let shared = level.number > 0 && v1.style != Style::Individual;
            check(
                shared || level.capacity == 0,
                "Invalid or duplicate spell level.",
            )?;
            let pools = if shared {
                vec![Pool {
                    class_id,
                    capacity: level.capacity,
                    used: level.used,
                    bonus: 0,
                }]
            } else {
                Vec::new()
            };
            let rows = level
                .rows
                .into_iter()
                .map(|row| Row {
                    key: row.key,
                    class_id,
                    spell: row.spell,
                    spent: row.spent,
                    notes: SlotNotes {
                        kind: SlotKind::Standard,
                        label: row.notes.label,
                        nonconvertible: row.notes.nonconvertible,
                    },
                })
                .collect();
            levels.push(Level {
                number: level.number,
                pools,
                rows,
            });
        }
        let mut worksheet = Worksheet {
            classes: vec![class],
            levels,
            book: v1.book,
            conversions: v1.conversions,
            next_key,
        };
        worksheet.upgrade();
        Ok(Self::new(worksheet))
    }

    pub fn validate(&self) -> Result<(), &'static str> {
        check(self.version == VERSION, "Unsupported worksheet version.")?;
        self.worksheet.validate()
    }

    pub fn canonicalize_spells(
        &mut self,
        mut resolve: impl FnMut(&EntryId) -> Result<EntryId, &'static str>,
    ) -> Result<(), &'static str> {
        let sheet = &mut self.worksheet;
        for spell in sheet.spell_ids_mut() {
            *spell = resolve(spell)?;
        }
        let mut seen = BTreeSet::new();
        sheet.book.retain(|spell| seen.insert(spell.clone()));
        for level in &mut sheet.levels {
            let mut seen = BTreeSet::new();
            level.rows.retain(|row| {
                row.spell.as_ref().is_none_or(|spell| {
                    (level.number > 0
                        && sheet.classes.iter().any(|class| {
                            class.id == row.class_id && class.style == Style::Individual
                        }))
                        || seen.insert((row.class_id, spell.clone()))
                })
            });
        }
        let mut seen = BTreeSet::new();
        sheet.conversions.retain(|item| {
            seen.insert((
                item.spell.clone(),
                item.minimum,
                item.source.clone(),
                item.conditions.clone(),
                item.class_id,
            ))
        });
        self.validate()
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

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SavedV1 {
    current: Option<TransferV1>,
    before_import: Option<ImportBackupV1>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ImportBackupV1 {
    worksheet: Option<TransferV1>,
}

#[derive(Deserialize)]
struct SavedVersionOnly {
    current: Option<VersionOnly>,
    before_import: Option<ImportBackupVersionOnly>,
}

#[derive(Deserialize)]
struct ImportBackupVersionOnly {
    worksheet: Option<VersionOnly>,
}

impl Saved {
    pub fn parse(raw: Option<&str>) -> Result<Self, String> {
        let Some(raw) = raw else {
            return Ok(Self::default());
        };
        if let Ok(mut saved) = serde_json::from_slice::<Self>(raw.as_bytes()) {
            saved.current = saved.current.map(Transfer::upgraded);
            if let Some(backup) = &mut saved.before_import {
                backup.worksheet = backup.worksheet.take().map(Transfer::upgraded);
            }
            saved
                .validate()
                .map_err(|error| format!("The saved worksheet is invalid. {error}"))?;
            return Ok(saved);
        }
        if let Ok(v1) = serde_json::from_slice::<SavedV1>(raw.as_bytes()) {
            let convert = |t: TransferV1| -> Result<Transfer, String> {
                if t.version != 1 {
                    return Err(
                        "The saved worksheet is invalid. Unsupported worksheet version.".to_owned(),
                    );
                }
                Transfer::from_v1(t.worksheet)
                    .map_err(|e| format!("The saved worksheet is invalid. {e}"))
            };
            let current = match v1.current {
                Some(t) => Some(convert(t)?),
                None => None,
            };
            let before_import = match v1.before_import {
                Some(b) => Some(ImportBackup {
                    worksheet: match b.worksheet {
                        Some(t) => Some(convert(t)?),
                        None => None,
                    },
                }),
                None => None,
            };
            let saved = Self {
                current,
                before_import,
            };
            saved
                .validate()
                .map_err(|error| format!("The saved worksheet is invalid. {error}"))?;
            return Ok(saved);
        }
        if let Ok(versions) = serde_json::from_slice::<SavedVersionOnly>(raw.as_bytes()) {
            for v in [
                versions.current.map(|v| v.version),
                versions
                    .before_import
                    .and_then(|b| b.worksheet.map(|v| v.version)),
            ]
            .into_iter()
            .flatten()
            {
                if !(1..=VERSION).contains(&v) {
                    return Err(
                        "The saved worksheet is invalid. Unsupported worksheet version.".to_owned(),
                    );
                }
            }
        }
        Err("The saved worksheet is invalid.".to_owned())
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
    UpdateClass {
        class_id: u32,
        name: String,
        style: Style,
        list: String,
        show_book: bool,
    },
    AddClass {
        name: String,
        style: Style,
        list: String,
        show_book: bool,
        class_level: Option<u8>,
        ability_score: Option<u8>,
        specialty: Option<SlotKind>,
        templates: Vec<LevelTemplate>,
        cantrips: bool,
    },
    FillClass {
        class_id: u32,
        class_level: Option<u8>,
        ability_score: Option<u8>,
        specialty: Option<SlotKind>,
        templates: Vec<LevelTemplate>,
        cantrips: bool,
    },
    RemoveClass(u32),
    /// Whether a class has cantrips. Without them its cantrips leave the worksheet.
    Cantrips {
        class_id: u32,
        on: bool,
    },
    /// The spells that a class casts in the place of a prepared one.
    Spontaneous {
        class_id: u32,
        ability: Option<Ability>,
    },
    AddLevel {
        class_id: u32,
        number: u8,
        capacity: u8,
        bonus: u8,
        specialty: Option<SlotKind>,
    },
    RemoveLevel(u8),
    AddRow {
        class_id: u32,
        number: u8,
        spell: Option<EntryId>,
        kind: SlotKind,
    },
    Assign(u8, u32, EntryId),
    LeaveOpen(u8, u32),
    Notes {
        number: u8,
        key: u32,
        notes: SlotNotes,
        /// The class of a cantrip. Every other row keeps its class.
        class_id: Option<u32>,
    },
    Remove(u8, u32),
    Capacity {
        class_id: u32,
        number: u8,
        total: u8,
        bonus: u8,
    },
    Expend(u8, u32),
    /// Spends a prepared or an open slot for a spell that takes its place.
    GiveUp(u8, u32),
    ExpendPool {
        class_id: u32,
        number: u8,
    },
    Restore {
        class_id: Option<u32>,
        number: u8,
        key: u32,
    },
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
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        name: String,
        style: Style,
        list: String,
        show_book: bool,
        class_level: Option<u8>,
        ability_score: Option<u8>,
        specialty: Option<SlotKind>,
        templates: Vec<LevelTemplate>,
        cantrips: bool,
    ) -> Result<Self, &'static str> {
        let mut worksheet = Self {
            classes: Vec::new(),
            levels: Vec::new(),
            book: Vec::new(),
            conversions: Vec::new(),
            next_key: 1,
        };
        let class_id = worksheet.push_class(
            name,
            style,
            list,
            show_book,
            class_level,
            ability_score,
            specialty,
        )?;
        worksheet.apply_templates(class_id, &templates, cantrips)?;
        worksheet.validate()?;
        Ok(worksheet)
    }

    pub fn new_simple(
        style: Style,
        list: String,
        show_book: bool,
        level: u8,
        capacity: u8,
        cantrips: bool,
    ) -> Result<Self, &'static str> {
        let name = if list.trim().is_empty() {
            "Spellcaster".into()
        } else {
            list.trim().to_owned()
        };
        Self::new(
            name,
            style,
            list,
            show_book,
            None,
            None,
            None,
            vec![LevelTemplate {
                level,
                base: capacity,
                bonus: 0,
                specialty: None,
            }],
            cantrips,
        )
    }

    pub fn primary_class(&self) -> &CasterClass {
        &self.classes[0]
    }

    pub fn class(&self, id: u32) -> Option<&CasterClass> {
        self.classes.iter().find(|class| class.id == id)
    }

    fn class_mut(&mut self, id: u32) -> Result<&mut CasterClass, &'static str> {
        self.classes
            .iter_mut()
            .find(|class| class.id == id)
            .ok_or("Class is missing.")
    }

    pub fn is_multiclass(&self) -> bool {
        self.classes.len() > 1
    }

    pub fn show_book(&self) -> bool {
        self.classes.iter().any(|class| class.show_book)
    }

    pub fn class_is_individual(&self, class_id: u32, level: u8) -> bool {
        level > 0
            && self
                .class(class_id)
                .is_some_and(|class| class.style == Style::Individual)
    }

    /// The classes in few words, for the Tools page: `Cleric 3 / Wizard 4`, or `3 classes`.
    pub fn short_roster(&self) -> String {
        match self.classes.len() {
            0..=2 => self.roster_summary().replace(" · ", " / "),
            many => format!("{many} classes"),
        }
    }

    pub fn roster_summary(&self) -> String {
        self.classes
            .iter()
            .map(CasterClass::summary_label)
            .collect::<Vec<_>>()
            .join(" · ")
    }

    fn validate(&self) -> Result<(), &'static str> {
        check(
            (1..=MAX_CLASSES).contains(&self.classes.len())
                && (1..=10).contains(&self.levels.len())
                && self.levels.iter().any(|level| level.number > 0)
                && self.next_key > 0
                && self.book.len() <= MAX_REFERENCES
                && self.conversions.len() <= MAX_REFERENCES,
            "Invalid worksheet limits.",
        )?;
        let mut keys = BTreeSet::new();
        for class in &self.classes {
            check(
                class.id > 0
                    && class.id < self.next_key
                    && keys.insert(class.id)
                    && !class.name.trim().is_empty()
                    && class.name.chars().count() <= 60
                    && class.list.chars().count() <= 100
                    && !class.list.starts_with('#')
                    && class.class_level.is_none_or(|l| (1..=20).contains(&l))
                    && class.ability_score.is_none_or(|s| (1..=99).contains(&s))
                    && class.specialty.is_none_or(SlotKind::is_specialty),
                "Invalid class configuration.",
            )?;
        }
        let mut levels = BTreeSet::new();
        let mut book = BTreeSet::new();
        for id in &self.book {
            check(
                valid_id(id) && book.insert(id),
                "Invalid or duplicate spellbook entry.",
            )?;
        }
        for level in &self.levels {
            check(
                level.number <= 9
                    && levels.insert(level.number)
                    && level.rows.len() <= usize::from(MAX_COUNT) * self.classes.len(),
                "Invalid or duplicate spell level.",
            )?;
            let mut pool_classes = BTreeSet::new();
            for pool in &level.pools {
                let class = self
                    .class(pool.class_id)
                    .ok_or("Invalid or duplicate spell level.")?;
                check(
                    level.number > 0
                        && class.style != Style::Individual
                        && pool_classes.insert(pool.class_id)
                        && pool.capacity <= MAX_COUNT
                        && pool.used <= pool.capacity
                        && pool.bonus <= pool.capacity,
                    "Invalid or duplicate spell level.",
                )?;
            }
            let mut spells = BTreeSet::new();
            for row in &level.rows {
                let class = self
                    .class(row.class_id)
                    .ok_or("Invalid or duplicate spell row.")?;
                let individual = level.number > 0 && class.style == Style::Individual;
                check(
                    row.key > 0
                        && row.key < self.next_key
                        && keys.insert(row.key)
                        && row.notes.label.chars().count() <= 100
                        && (!row.spent || individual)
                        && (individual || row.spell.is_some() && !row.notes.nonconvertible)
                        && row.spell.as_ref().is_none_or(|id| {
                            valid_id(id) && (individual || spells.insert((row.class_id, id)))
                        }),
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
                    && reference.conditions.chars().count() <= 500
                    && reference.class_id.is_none_or(|id| self.class(id).is_some()),
                "Invalid conversion reference.",
            )?;
        }
        Ok(())
    }

    fn spell_ids_mut(&mut self) -> impl Iterator<Item = &mut EntryId> {
        self.levels
            .iter_mut()
            .flat_map(|level| level.rows.iter_mut().filter_map(|row| row.spell.as_mut()))
            .chain(&mut self.book)
            .chain(
                self.conversions
                    .iter_mut()
                    .map(|reference| &mut reference.spell),
            )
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

    fn ensure_level(&mut self, number: u8) -> Result<&mut Level, &'static str> {
        check(number <= 9, "Invalid spell level.")?;
        if self.level(number).is_none() {
            self.levels.push(Level {
                number,
                pools: Vec::new(),
                rows: Vec::new(),
            });
        }
        self.level_mut(number)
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

    #[allow(clippy::too_many_arguments)]
    fn push_class(
        &mut self,
        name: String,
        style: Style,
        list: String,
        show_book: bool,
        class_level: Option<u8>,
        ability_score: Option<u8>,
        specialty: Option<SlotKind>,
    ) -> Result<u32, &'static str> {
        check(
            self.classes.len() < MAX_CLASSES,
            "Maximum number of classes reached.",
        )?;
        let id = self.key()?;
        let trimmed = name.trim().to_owned();
        let name = if trimmed.is_empty() {
            if list.trim().is_empty() {
                "Spellcaster".to_owned()
            } else {
                list.trim().to_owned()
            }
        } else {
            trimmed
        };
        self.classes.push(CasterClass {
            id,
            name,
            style,
            list,
            show_book,
            class_level,
            ability_score,
            specialty: specialty.filter(|_| style == Style::Individual),
            spontaneous: None,
            cantrips: false,
        });
        Ok(id)
    }

    fn add_row(
        &mut self,
        class_id: u32,
        number: u8,
        spell: Option<EntryId>,
        kind: SlotKind,
    ) -> Result<(), &'static str> {
        let individual = self.class_is_individual(class_id, number);
        let key = self.key()?;
        let notes = SlotNotes {
            kind: if individual { kind } else { SlotKind::Standard },
            label: String::new(),
            nonconvertible: individual && kind == SlotKind::Domain,
        };
        self.level_mut(number)?.rows.push(Row {
            key,
            class_id,
            spell,
            spent: false,
            notes,
        });
        Ok(())
    }

    fn reconcile_kind_rows(
        &mut self,
        class_id: u32,
        number: u8,
        kind: SlotKind,
        target: usize,
    ) -> Result<(), &'static str> {
        let current = self.level(number).map_or(0, |lvl| {
            lvl.rows
                .iter()
                .filter(|r| r.class_id == class_id && r.notes.kind == kind)
                .count()
        });
        if current < target {
            for _ in 0..(target - current) {
                self.add_row(class_id, number, None, kind)?;
            }
        } else if current > target {
            let mut to_remove = current - target;
            if let Ok(lvl) = self.level_mut(number) {
                for index in (0..lvl.rows.len()).rev() {
                    if to_remove == 0 {
                        break;
                    }
                    let row = &lvl.rows[index];
                    if row.class_id == class_id
                        && row.notes.kind == kind
                        && row.spell.is_none()
                        && !row.spent
                    {
                        lvl.rows.remove(index);
                        to_remove -= 1;
                    }
                }
            }
        }
        Ok(())
    }

    fn apply_templates(
        &mut self,
        class_id: u32,
        templates: &[LevelTemplate],
        cantrips: bool,
    ) -> Result<(), &'static str> {
        let style = self.class(class_id).ok_or("Class is missing.")?.style;
        let mut templates = templates.to_vec();
        if style != Style::Individual {
            // Only a caster who prepares a spell in each slot has a slot of these kinds.
            for template in &mut templates {
                template.specialty = None;
            }
        }
        let templates = templates.as_slice();
        for template in templates {
            check((1..=9).contains(&template.level), "Invalid spell level.")?;
            let total = template.total();
            if total == 0 {
                continue;
            }
            self.ensure_level(template.level)?;
            if style == Style::Individual {
                self.reconcile_kind_rows(
                    class_id,
                    template.level,
                    SlotKind::Standard,
                    usize::from(template.base),
                )?;
                self.reconcile_kind_rows(
                    class_id,
                    template.level,
                    SlotKind::Bonus,
                    usize::from(template.bonus),
                )?;
                for spec in SlotKind::SPECIALTIES {
                    let count = usize::from(template.specialty == Some(spec));
                    self.reconcile_kind_rows(class_id, template.level, spec, count)?;
                }
            } else {
                let lvl = self.level_mut(template.level)?;
                if let Some(pool) = lvl.pools.iter_mut().find(|p| p.class_id == class_id) {
                    pool.capacity = total.max(pool.used);
                    pool.bonus = template.bonus.min(pool.capacity);
                } else {
                    lvl.pools.push(Pool {
                        class_id,
                        capacity: total,
                        used: 0,
                        bonus: template.bonus.min(total),
                    });
                }
            }
        }
        self.clear_levels_without_template(class_id, templates)?;
        if cantrips {
            self.set_cantrips(class_id, true)?;
        }
        Ok(())
    }

    fn set_cantrips(&mut self, class_id: u32, on: bool) -> Result<(), &'static str> {
        self.class_mut(class_id)?.cantrips = on;
        if on {
            self.ensure_level(0)?;
        } else {
            for level in self.levels.iter_mut().filter(|level| level.number == 0) {
                level.rows.retain(|row| row.class_id != class_id);
            }
            if !self.classes.iter().any(|class| class.cantrips) {
                self.levels.retain(|level| level.number > 0);
            }
        }
        Ok(())
    }

    /// Takes away the open slots of the spell levels that the class table no longer gives, as
    /// after a correction to a lower class level. Prepared, known and spent spells stay.
    fn clear_levels_without_template(
        &mut self,
        class_id: u32,
        templates: &[LevelTemplate],
    ) -> Result<(), &'static str> {
        for number in 1..=9 {
            let has_slots = self.level(number).is_some_and(|level| {
                level.pool(class_id).is_some()
                    || level.rows.iter().any(|row| row.class_id == class_id)
            });
            let has_template = templates
                .iter()
                .any(|template| template.level == number && template.total() > 0);
            if has_template || !has_slots {
                continue;
            }
            for kind in SlotKind::ALL {
                self.reconcile_kind_rows(class_id, number, kind, 0)?;
            }
            let level = self.level_mut(number)?;
            level
                .pools
                .retain(|pool| pool.class_id != class_id || pool.used > 0);
            for pool in &mut level.pools {
                if pool.class_id == class_id {
                    pool.capacity = pool.used;
                    pool.bonus = 0;
                }
            }
            if level.pools.is_empty() && level.rows.is_empty() {
                self.levels.retain(|level| level.number != number);
            }
        }
        Ok(())
    }

    /// Changes how a class spends its slots, and keeps its spells, slot counts and spent slots.
    ///
    /// Prepared slots become one pool of the same size, and their spells become the spells that
    /// draw on it. The other way, each spell takes a slot of its own and open slots fill the rest
    /// of the pool's size.
    fn set_style(&mut self, class_id: u32, style: Style) -> Result<(), &'static str> {
        let class = self.class_mut(class_id)?;
        let before = class.style;
        class.style = style;
        if (before == Style::Individual) == (style == Style::Individual) {
            return Ok(());
        }
        if style != Style::Individual {
            // The pool's size already holds the domain or school slots.
            class.specialty = None;
        }
        for index in 0..self.levels.len() {
            if self.levels[index].number == 0 {
                continue;
            }
            if style == Style::Individual {
                self.pool_to_slots(class_id, index)?;
            } else {
                self.levels[index].slots_to_pool(class_id);
            }
        }
        Ok(())
    }

    fn pool_to_slots(&mut self, class_id: u32, index: usize) -> Result<(), &'static str> {
        let level = &mut self.levels[index];
        let Some(at) = level
            .pools
            .iter()
            .position(|pool| pool.class_id == class_id)
        else {
            return Ok(());
        };
        let pool = level.pools.remove(at);
        let mut used = usize::from(pool.used);
        let mut filled = 0;
        for row in level.rows.iter_mut().filter(|row| row.class_id == class_id) {
            filled += 1;
            if used > 0 {
                row.spent = true;
                used -= 1;
            }
        }
        check(
            used == 0,
            "Restore the spent slots of this class before changing how it spends slots.",
        )?;
        let number = level.number;
        let open = usize::from(pool.capacity).saturating_sub(filled);
        let bonus = open.min(usize::from(pool.bonus));
        for slot in 0..open {
            let kind = if slot < open - bonus {
                SlotKind::Standard
            } else {
                SlotKind::Bonus
            };
            self.add_row(class_id, number, None, kind)?;
        }
        Ok(())
    }

    /// Lists the slots of each level by class, in the order of the worksheet's classes. The order
    /// within a class stays.
    fn group_by_class(&mut self) {
        let classes = &self.classes;
        let rank = |class_id: u32| classes.iter().position(|class| class.id == class_id);
        for level in &mut self.levels {
            cast_iron_sort::sort_by_key(&mut level.rows, |row| rank(row.class_id));
            cast_iron_sort::sort_by_key(&mut level.pools, |pool| rank(pool.class_id));
        }
    }

    /// Undo can restore removed rows, but keys allocated during this visit are never reused.
    pub fn keep_row_keys_from(&mut self, other: &Self) {
        self.next_key = self.next_key.max(other.next_key);
    }

    pub fn spent(&self) -> usize {
        self.levels.iter().map(Level::spent).sum()
    }

    pub fn class_spent(&self, class_id: u32) -> usize {
        self.levels
            .iter()
            .map(|lvl| {
                lvl.pools
                    .iter()
                    .filter(|p| p.class_id == class_id)
                    .map(|p| usize::from(p.used))
                    .sum::<usize>()
                    + lvl
                        .rows
                        .iter()
                        .filter(|r| r.class_id == class_id && r.spent)
                        .count()
            })
            .sum()
    }

    pub fn apply(&self, change: Change) -> Result<Self, &'static str> {
        let mut next = self.clone();
        // Only a change that adds slots sorts them, so that spending a slot never moves a row.
        let adds_slots = matches!(
            change,
            Change::UpdateClass { .. }
                | Change::AddClass { .. }
                | Change::FillClass { .. }
                | Change::AddLevel { .. }
                | Change::AddRow { .. }
                | Change::Notes { .. }
        );
        match change {
            Change::UpdateClass {
                class_id,
                name,
                style,
                list,
                show_book,
            } => {
                next.set_style(class_id, style)?;
                let class = next.class_mut(class_id)?;
                class.name = name.trim().to_owned();
                class.list = list;
                class.show_book = show_book;
            }
            Change::AddClass {
                name,
                style,
                list,
                show_book,
                class_level,
                ability_score,
                specialty,
                templates,
                cantrips,
            } => {
                let class_id = next.push_class(
                    name,
                    style,
                    list,
                    show_book,
                    class_level,
                    ability_score,
                    specialty,
                )?;
                next.apply_templates(class_id, &templates, cantrips)?;
            }
            Change::FillClass {
                class_id,
                class_level,
                ability_score,
                specialty,
                templates,
                cantrips,
            } => {
                let class = next.class_mut(class_id)?;
                class.class_level = class_level;
                class.ability_score = ability_score;
                class.specialty = specialty.filter(|_| class.style == Style::Individual);
                next.apply_templates(class_id, &templates, cantrips)?;
            }
            Change::RemoveClass(class_id) => {
                check(next.classes.len() > 1, "Keep at least one casting class.")?;
                check(
                    next.class_spent(class_id) == 0,
                    "Restore all slots for this class before removing it.",
                )?;
                next.classes.retain(|c| c.id != class_id);
                for level in &mut next.levels {
                    level.pools.retain(|p| p.class_id != class_id);
                    level.rows.retain(|r| r.class_id != class_id);
                }
                next.conversions.retain(|c| c.class_id != Some(class_id));
                let cantrips = next.classes.iter().any(|class| class.cantrips);
                next.levels.retain(|lvl| {
                    lvl.number == 0 && cantrips || !lvl.pools.is_empty() || !lvl.rows.is_empty()
                });
            }
            Change::Cantrips { class_id, on } => next.set_cantrips(class_id, on)?,
            Change::Spontaneous { class_id, ability } => {
                next.class_mut(class_id)?.spontaneous = ability;
            }
            Change::AddLevel {
                class_id,
                number,
                capacity,
                bonus,
                specialty,
            } => {
                check(number <= 9 && capacity <= MAX_COUNT, "Invalid spell level.")?;
                if number == 0 {
                    check(
                        next.level(0).is_none(),
                        "Cantrips are already on the worksheet.",
                    )?;
                    next.ensure_level(0)?;
                } else {
                    let style = next.class(class_id).ok_or("Class is missing.")?.style;
                    next.ensure_level(number)?;
                    if style == Style::Individual {
                        for _ in 0..capacity {
                            next.add_row(class_id, number, None, SlotKind::Standard)?;
                        }
                        for _ in 0..bonus {
                            next.add_row(class_id, number, None, SlotKind::Bonus)?;
                        }
                        if let Some(spec) = specialty {
                            next.add_row(class_id, number, None, spec)?;
                        }
                    } else {
                        let lvl = next.level_mut(number)?;
                        check(
                            lvl.pool(class_id).is_none(),
                            "This class already has a pool at this level.",
                        )?;
                        let total = capacity
                            .saturating_add(bonus)
                            .saturating_add(u8::from(specialty.is_some()))
                            .min(MAX_COUNT);
                        lvl.pools.push(Pool {
                            class_id,
                            capacity: total,
                            used: 0,
                            bonus: bonus.min(total),
                        });
                    }
                }
            }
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
            Change::AddRow {
                class_id,
                number,
                spell,
                kind,
            } => next.add_row(class_id, number, spell, kind)?,
            Change::Assign(number, key, id) => next.row_mut(number, key)?.spell = Some(id),
            Change::LeaveOpen(number, key) => {
                let class_id = next.row_mut(number, key)?.class_id;
                check(
                    next.class_is_individual(class_id, number),
                    "Only individual slots can be left open.",
                )?;
                let row = next.row_mut(number, key)?;
                check(!row.spent, "Restore the slot before leaving it open.")?;
                row.spell = None;
            }
            Change::Notes {
                number,
                key,
                notes,
                class_id: moved,
            } => {
                if let Some(to) = moved.filter(|_| number == 0) {
                    let spell = next.row_mut(number, key)?.spell.clone();
                    check(
                        !next
                            .level_mut(number)?
                            .rows
                            .iter()
                            .any(|row| row.key != key && row.class_id == to && row.spell == spell),
                        "This class already has this cantrip.",
                    )?;
                    next.row_mut(number, key)?.class_id = to;
                }
                let class_id = next.row_mut(number, key)?.class_id;
                let individual = next.class_is_individual(class_id, number);
                let row = next.row_mut(number, key)?;
                row.notes = SlotNotes {
                    kind: if individual {
                        notes.kind
                    } else {
                        SlotKind::Standard
                    },
                    label: notes.label,
                    nonconvertible: individual && notes.nonconvertible,
                };
            }
            Change::Remove(number, key) => {
                check(
                    !next.row_mut(number, key)?.spent,
                    "Restore the slot before removing it.",
                )?;
                next.level_mut(number)?.rows.retain(|row| row.key != key);
            }
            Change::Capacity {
                class_id,
                number,
                total,
                bonus,
            } => {
                check(
                    number > 0 && !next.class_is_individual(class_id, number),
                    "Choose a shared slot pool.",
                )?;
                let pool = next
                    .level_mut(number)?
                    .pools
                    .iter_mut()
                    .find(|p| p.class_id == class_id)
                    .ok_or("Pool is missing.")?;
                pool.capacity = total;
                pool.bonus = bonus.min(total);
            }
            Change::Expend(number, key) => {
                check(number > 0, "Reusable cantrips do not spend slots.")?;
                let class_id = next.row_mut(number, key)?.class_id;
                let individual = next.class_is_individual(class_id, number);
                let row = next.row_mut(number, key)?;
                check(
                    row.spell.is_some() && !row.spent,
                    "This slot cannot be expended.",
                )?;
                if individual {
                    row.spent = true;
                } else {
                    next.expend_shared(class_id, number)?;
                }
            }
            Change::GiveUp(number, key) => {
                let class_id = next.row_mut(number, key)?.class_id;
                let individual = next.class_is_individual(class_id, number);
                let row = next.row_mut(number, key)?;
                check(individual && !row.spent, "This slot cannot be expended.")?;
                row.spent = true;
            }
            Change::ExpendPool { class_id, number } => {
                check(number > 0, "Reusable cantrips do not spend slots.")?;
                check(
                    !next.class_is_individual(class_id, number),
                    "Choose a shared slot pool.",
                )?;
                next.expend_shared(class_id, number)?;
            }
            Change::Restore {
                class_id,
                number,
                key,
            } => {
                check(number > 0, "Reusable cantrips have no slots to restore.")?;
                if let Some(cid) = class_id {
                    let pool = next
                        .level_mut(number)?
                        .pools
                        .iter_mut()
                        .find(|p| p.class_id == cid)
                        .ok_or("Pool is missing.")?;
                    pool.used = pool.used.saturating_sub(1);
                } else {
                    next.row_mut(number, key)?.spent = false;
                }
            }
            Change::RestoreAll => {
                for level in &mut next.levels {
                    for pool in &mut level.pools {
                        pool.used = 0;
                    }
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
        if adds_slots {
            next.group_by_class();
        }
        next.validate()?;
        Ok(next)
    }

    fn expend_shared(&mut self, class_id: u32, number: u8) -> Result<(), &'static str> {
        let pool = self
            .level_mut(number)?
            .pools
            .iter_mut()
            .find(|p| p.class_id == class_id)
            .ok_or("Pool is missing.")?;
        check(pool.used < pool.capacity, "No shared slots are available.")?;
        pool.used += 1;
        Ok(())
    }

    fn add_conversion(&mut self, mut reference: Conversion) -> Result<(), &'static str> {
        if !self.conversions.iter().any(|current| {
            current.spell == reference.spell
                && current.minimum == reference.minimum
                && current.source == reference.source
                && current.conditions == reference.conditions
                && current.class_id == reference.class_id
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
    use cast_iron_schema::{Inline, Table, TableCell, TableRow, TypedFields};

    fn spell(name: &str) -> EntryId {
        EntryId::parse(format!("ref/spell/{name}")).unwrap()
    }

    fn new(style: Style) -> Worksheet {
        Worksheet::new_simple(style, "Cleric".into(), true, 1, 2, true).unwrap()
    }

    #[test]
    fn ability_score_bonus_slots_match_pf1e_table() {
        assert_eq!(bonus_slots(10, 1), 0);
        assert_eq!(bonus_slots(11, 1), 0);
        assert_eq!(bonus_slots(12, 0), 0);
        assert_eq!(bonus_slots(12, 1), 1);
        assert_eq!(bonus_slots(12, 2), 0);
        assert_eq!(bonus_slots(18, 1), 1);
        assert_eq!(bonus_slots(18, 4), 1);
        assert_eq!(bonus_slots(18, 5), 0);
        assert_eq!(bonus_slots(20, 1), 2);
        assert_eq!(bonus_slots(20, 2), 1);
        assert_eq!(bonus_slots(20, 5), 1);
        assert_eq!(bonus_slots(28, 1), 3);
        assert_eq!(bonus_slots(28, 5), 2);
        assert_eq!(bonus_slots(28, 9), 1);
    }

    #[test]
    fn parse_class_progression_reads_cleric_domain_and_paladin_zero_slots() {
        fn cell(text: &str, header: bool) -> TableCell {
            TableCell {
                header,
                colspan: 1,
                rowspan: 1,
                content: vec![Inline::text(text)],
            }
        }
        fn row(texts: &[&str], header: bool) -> TableRow {
            TableRow {
                cells: texts.iter().map(|t| cell(t, header)).collect(),
            }
        }
        let table = Table {
            caption: vec![],
            head: vec![row(
                &[
                    "Level",
                    "Base Attack Bonus",
                    "Fort Save",
                    "Ref Save",
                    "Will Save",
                    "Special",
                    "0",
                    "1st",
                    "2nd",
                ],
                true,
            )],
            body: vec![
                row(
                    &["1st", "+0", "+2", "+0", "+2", "Aura", "3", "1+1", "-"],
                    false,
                ),
                row(&["2nd", "+1", "+3", "+0", "+3", "", "4", "2+1", "-"], false),
                row(
                    &["3rd", "+2", "+3", "+1", "+3", "", "4", "2+1", "1+1"],
                    false,
                ),
            ],
            foot: vec![],
        };
        let prog =
            parse_class_progression_parts("Cleric", &TypedFields::None, &[Block::Table(table)])
                .unwrap();
        assert_eq!(prog.style, Style::Individual);
        assert_eq!(prog.default_specialty, Some(SlotKind::Domain));
        assert!(prog.has_cantrips);
        let templates = prog.templates(3, Some(18), Some(SlotKind::Domain));
        assert_eq!(
            templates,
            vec![
                LevelTemplate {
                    level: 1,
                    base: 2,
                    bonus: 1,
                    specialty: Some(SlotKind::Domain),
                },
                LevelTemplate {
                    level: 2,
                    base: 1,
                    bonus: 1,
                    specialty: Some(SlotKind::Domain),
                },
            ]
        );
    }

    #[test]
    fn a_class_level_without_slots_says_why() {
        let slot = |base| TableSlot {
            base,
            table_specialty: 0,
        };
        // The first rows of the paladin's table: none before level 4, then a bonus slot only.
        let paladin = ClassProgression {
            style: Style::Individual,
            ability: Some("Charisma"),
            default_specialty: None,
            show_book: false,
            has_cantrips: false,
            levels: vec![
                vec![],
                vec![],
                vec![],
                vec![(1, slot(0))],
                vec![(1, slot(1))],
            ],
        };
        for (level, score, reason) in [
            (1, Some(18), "This class has no spell slots before level 4."),
            (3, None, "This class has no spell slots before level 4."),
            (
                4,
                None,
                "At class level 4, only an ability score of 12 or higher gives spell slots.",
            ),
            (
                4,
                Some(11),
                "At class level 4, only an ability score of 12 or higher gives spell slots.",
            ),
            (6, Some(18), "This class table ends at level 5."),
        ] {
            assert!(paladin.templates(level, score, None).is_empty());
            assert_eq!(paladin.no_slots(level), reason);
        }
        assert_eq!(paladin.templates(4, Some(12), None)[0].total(), 1);
        assert_eq!(paladin.templates(5, None, None)[0].total(), 1);
    }

    #[test]
    fn a_shared_pool_holds_no_domain_school_or_spirit_slot() {
        for kind in SlotKind::SPECIALTIES {
            let templates = vec![LevelTemplate {
                level: 1,
                base: 3,
                bonus: 1,
                specialty: Some(kind),
            }];
            let sheet = |style| {
                Worksheet::new(
                    "Cleric".into(),
                    style,
                    "Cleric".into(),
                    false,
                    Some(5),
                    Some(18),
                    Some(kind),
                    templates.clone(),
                    false,
                )
                .unwrap()
            };
            let prepared = sheet(Style::Individual);
            assert_eq!(prepared.classes[0].specialty, Some(kind));
            assert_eq!(prepared.level(1).unwrap().rows.len(), 5);
            for style in [Style::Known, Style::Hybrid] {
                let mut pooled = sheet(style);
                let class = pooled.classes[0].clone();
                assert_eq!(class.specialty, None);
                assert_eq!(pooled.level(1).unwrap().pools[0].capacity, 4);
                pooled = pooled
                    .apply(Change::FillClass {
                        class_id: class.id,
                        class_level: Some(5),
                        ability_score: Some(18),
                        specialty: Some(kind),
                        templates: templates.clone(),
                        cantrips: false,
                    })
                    .unwrap();
                assert_eq!(pooled.classes[0].specialty, None);
                assert_eq!(pooled.level(1).unwrap().pools[0].capacity, 4);
            }
        }
    }

    #[test]
    fn a_class_starts_with_the_extra_slot_that_its_features_give() {
        for (title, kind) in [
            ("Wizard", Some(SlotKind::School)),
            ("Shaman", Some(SlotKind::Spirit)),
            ("Witch", None),
        ] {
            let progression =
                parse_class_progression_parts(title, &TypedFields::None, &[slot_table(true)])
                    .unwrap();
            assert_eq!(progression.default_specialty, kind, "{title}");
        }
        for kind in SlotKind::ALL {
            assert_eq!(SlotKind::from_key(&kind.key()), Some(kind));
            let json = serde_json::to_string(&kind).unwrap();
            assert_eq!(serde_json::from_str::<SlotKind>(&json).unwrap(), kind);
        }
        assert_eq!(SlotKind::from_key("none"), None);
    }

    /// A two-level class table with one spell column, and a cantrip column when asked.
    fn slot_table(cantrips: bool) -> Block {
        let row = |cells: Vec<&str>, header: bool| TableRow {
            cells: cells
                .into_iter()
                .map(|text| TableCell {
                    header,
                    colspan: 1,
                    rowspan: 1,
                    content: vec![Inline::text(text)],
                })
                .collect(),
        };
        let with_cantrips = |mut cells: Vec<&'static str>, count: &'static str| {
            if cantrips {
                cells.insert(3, count);
            }
            cells
        };
        Block::Table(Table {
            caption: vec![],
            head: vec![row(
                with_cantrips(vec!["Level", "Base Attack Bonus", "Special", "1st"], "0"),
                true,
            )],
            body: vec![
                row(with_cantrips(vec!["1st", "+0", "-", "3"], "4"), false),
                row(with_cantrips(vec!["2nd", "+1", "-", "4"], "5"), false),
            ],
            foot: vec![],
        })
    }

    #[test]
    fn every_casting_class_starts_with_the_style_that_its_text_states() {
        for caster in crate::class_summary::CASTERS {
            let mut body = vec![
                slot_table(false),
                Block::Heading {
                    level: 4,
                    anchor: None,
                    content: vec![Inline::text(caster.heading)],
                },
            ];
            body.extend(caster.quotes.iter().map(|quote| Block::Paragraph {
                style: Default::default(),
                content: vec![Inline::text(*quote)],
            }));
            let style = parse_class_progression_parts(caster.title, &TypedFields::None, &body)
                .unwrap()
                .style;
            let wanted = match caster.title {
                "Arcanist" => Style::Hybrid,
                _ if caster.line.contains("spontaneous") => Style::Known,
                _ => Style::Individual,
            };
            assert_eq!(style, wanted, "{}", caster.title);
        }
    }

    #[test]
    fn cantrips_come_from_the_table_or_from_the_class_features() {
        let fields = |anchor: &str| {
            TypedFields::Class(cast_iron_schema::ClassFields {
                features: vec![cast_iron_schema::FeatureFact {
                    anchor: anchor.into(),
                    level: Some(1),
                }],
                ..Default::default()
            })
        };
        let has_cantrips = |fields: &TypedFields, column: bool| {
            parse_class_progression_parts("Class", fields, &[slot_table(column)])
                .unwrap()
                .has_cantrips
        };
        for anchor in ["cantrips", "orisons", "knacks"] {
            assert!(has_cantrips(&fields(anchor), false), "{anchor}");
        }
        assert!(has_cantrips(&TypedFields::None, true));
        assert!(!has_cantrips(&fields("divine-grace"), false));
    }

    fn template(level: u8, base: u8) -> LevelTemplate {
        LevelTemplate {
            level,
            base,
            bonus: 0,
            specialty: None,
        }
    }

    fn class_of(name: &str, style: Style, templates: Vec<LevelTemplate>) -> Change {
        Change::AddClass {
            name: name.into(),
            style,
            list: name.into(),
            show_book: false,
            class_level: None,
            ability_score: None,
            specialty: None,
            templates,
            cantrips: false,
        }
    }

    fn fill(class_id: u32, templates: Vec<LevelTemplate>) -> Change {
        Change::FillClass {
            class_id,
            class_level: Some(1),
            ability_score: None,
            specialty: None,
            templates,
            cantrips: false,
        }
    }

    fn restyle(class: &CasterClass, style: Style) -> Change {
        Change::UpdateClass {
            class_id: class.id,
            name: class.name.clone(),
            style,
            list: class.list.clone(),
            show_book: class.show_book,
        }
    }

    #[test]
    fn a_lower_class_level_takes_the_open_slots_of_the_higher_spell_levels_away() {
        let sheet = Worksheet::new(
            "Cleric".into(),
            Style::Individual,
            "Cleric".into(),
            false,
            Some(7),
            None,
            None,
            vec![
                template(1, 4),
                template(2, 3),
                template(3, 2),
                template(4, 1),
            ],
            false,
        )
        .unwrap()
        .apply(class_of(
            "Sorcerer",
            Style::Known,
            vec![template(1, 3), template(2, 3), template(3, 3)],
        ))
        .unwrap();
        let (cleric, sorcerer) = (sheet.classes[0].id, sheet.classes[1].id);
        let kept = sheet.level(3).unwrap().rows[0].key;
        let sheet = sheet
            .apply(Change::Assign(3, kept, spell("dispel-magic")))
            .unwrap()
            .apply(Change::ExpendPool {
                class_id: sorcerer,
                number: 3,
            })
            .unwrap()
            .apply(fill(cleric, vec![template(1, 2)]))
            .unwrap();
        // The 4th level is gone, the 3rd keeps the prepared spell, and the sorcerer keeps all.
        assert!(sheet.level(4).is_none());
        assert_eq!(sheet.level(2).unwrap().rows.len(), 0);
        assert_eq!(sheet.level(2).unwrap().pool(sorcerer).unwrap().capacity, 3);
        let third = sheet.level(3).unwrap();
        assert_eq!(third.rows.len(), 1);
        assert_eq!(third.rows[0].key, kept);

        // A pool keeps only the slots that are spent.
        let sheet = sheet.apply(fill(sorcerer, vec![template(1, 3)])).unwrap();
        assert!(sheet.level(2).is_none());
        let pool = sheet.level(3).unwrap().pool(sorcerer).unwrap();
        assert_eq!((pool.capacity, pool.used), (1, 1));
        assert_eq!(sheet.level(1).unwrap().pool(sorcerer).unwrap().capacity, 3);
    }

    #[test]
    fn slots_gained_later_stay_with_their_class_and_the_level_counts_each_class() {
        let sheet = Worksheet::new(
            "Cleric".into(),
            Style::Individual,
            "Cleric".into(),
            false,
            None,
            None,
            None,
            vec![template(1, 2)],
            false,
        )
        .unwrap()
        .apply(class_of("Wizard", Style::Individual, vec![template(1, 1)]))
        .unwrap();
        let (cleric, wizard) = (sheet.classes[0].id, sheet.classes[1].id);
        let first = sheet.level(1).unwrap().rows[0].key;
        let sheet = sheet
            .apply(Change::Assign(1, first, spell("bless")))
            .unwrap()
            .apply(fill(cleric, vec![template(1, 3)]))
            .unwrap();
        let level = sheet.level(1).unwrap();
        assert_eq!(
            level
                .rows
                .iter()
                .map(|row| row.class_id)
                .collect::<Vec<_>>(),
            [cleric, cleric, cleric, wizard]
        );
        assert_eq!(level.rows[0].key, first);
        assert_eq!(
            level.balance(&sheet),
            "Cleric: 1 ready, 2 open · Wizard: 1 open"
        );
        let single = sheet.apply(Change::RemoveClass(wizard)).unwrap();
        assert_eq!(
            single.level(1).unwrap().balance(&single),
            "1 ready, 2 open, 0 spent"
        );
    }

    #[test]
    fn a_worksheet_saved_with_the_wrong_style_is_corrected_without_losing_spells() {
        // The release before #966 set up a sorcerer as a prepared caster.
        let raw = r#"{"current":{"version":2,"worksheet":{"classes":[{"id":1,"name":"Sorcerer","style":"individual","list":"Sorcerer","show_book":false,"class_level":3,"ability_score":18,"specialty":null}],"levels":[{"number":0,"pools":[],"rows":[{"key":2,"class_id":1,"spell":"ref/spell/light","spent":false,"notes":{"kind":"standard","label":"","nonconvertible":false}}]},{"number":1,"pools":[],"rows":[{"key":3,"class_id":1,"spell":"ref/spell/grease","spent":true,"notes":{"kind":"standard","label":"","nonconvertible":false}},{"key":4,"class_id":1,"spell":"ref/spell/grease","spent":false,"notes":{"kind":"standard","label":"Rod","nonconvertible":true}},{"key":5,"class_id":1,"spell":"ref/spell/sleep","spent":false,"notes":{"kind":"bonus","label":"","nonconvertible":false}},{"key":6,"class_id":1,"spell":null,"spent":false,"notes":{"kind":"standard","label":"","nonconvertible":false}}]}],"book":[],"conversions":[],"next_key":7}},"before_import":null}"#;
        let sheet = Saved::parse(Some(raw)).unwrap().current.unwrap().worksheet;
        let id = sheet.classes[0].id;
        let fixed = sheet
            .apply(restyle(&sheet.classes[0], Style::Known))
            .unwrap();
        assert_eq!(fixed.classes[0].style, Style::Known);
        assert_eq!(fixed.classes[0].class_level, Some(3));
        assert_eq!(fixed.level(0), sheet.level(0));
        let level = fixed.level(1).unwrap();
        assert_eq!(
            level.pool(id),
            Some(&Pool {
                class_id: id,
                capacity: 4,
                used: 1,
                bonus: 1,
            })
        );
        assert_eq!(
            level
                .rows
                .iter()
                .map(|row| (
                    row.key,
                    row.spell.clone().unwrap(),
                    row.notes.label.as_str()
                ))
                .collect::<Vec<_>>(),
            [(3, spell("grease"), "Rod"), (5, spell("sleep"), "")]
        );

        // Hybrid shares the pools, and the way back gives each spell a slot of its own.
        let hybrid = fixed
            .apply(restyle(&fixed.classes[0], Style::Hybrid))
            .unwrap();
        assert_eq!(hybrid.level(1), fixed.level(1));
        let back = hybrid
            .apply(restyle(&hybrid.classes[0], Style::Individual))
            .unwrap();
        let level = back.level(1).unwrap();
        assert!(level.pools.is_empty());
        assert_eq!(level.rows.len(), 4);
        assert_eq!(level.spent(), 1);
        assert_eq!(
            level.rows.iter().filter(|row| row.spell.is_none()).count(),
            2
        );
    }

    #[test]
    fn spent_slots_without_a_spell_block_the_change_to_prepared() {
        let sheet = new(Style::Known);
        let id = sheet.classes[0].id;
        let spent = sheet
            .apply(Change::ExpendPool {
                class_id: id,
                number: 1,
            })
            .unwrap();
        assert!(
            spent
                .apply(restyle(&spent.classes[0], Style::Individual))
                .is_err()
        );
        let restored = spent.apply(Change::RestoreAll).unwrap();
        let prepared = restored
            .apply(restyle(&restored.classes[0], Style::Individual))
            .unwrap();
        assert_eq!(prepared.level(1).unwrap().rows.len(), 2);
    }

    #[test]
    fn a_cantrip_moves_to_the_class_that_it_belongs_to() {
        let sheet = new(Style::Individual)
            .apply(class_of("Wizard", Style::Individual, vec![template(1, 1)]))
            .unwrap();
        let (cleric, wizard) = (sheet.classes[0].id, sheet.classes[1].id);
        let add = |sheet: &Worksheet, class_id, name: &str| {
            sheet
                .apply(Change::AddRow {
                    class_id,
                    number: 0,
                    spell: Some(spell(name)),
                    kind: SlotKind::Standard,
                })
                .unwrap()
        };
        let sheet = add(&add(&sheet, cleric, "ray-of-frost"), cleric, "light");
        let move_to = |sheet: &Worksheet, key| {
            sheet.apply(Change::Notes {
                number: 0,
                key,
                notes: SlotNotes::default(),
                class_id: Some(wizard),
            })
        };
        let frost = sheet.level(0).unwrap().rows[0].key;
        let moved = move_to(&sheet, frost).unwrap();
        let rows = &moved.level(0).unwrap().rows;
        assert_eq!(
            rows.iter().map(|row| row.class_id).collect::<Vec<_>>(),
            [cleric, wizard]
        );
        assert_eq!(rows[1].key, frost);
        let twice = add(&moved, cleric, "ray-of-frost");
        let second = twice.level(0).unwrap().rows[1].key;
        assert_eq!(
            move_to(&twice, second),
            Err("This class already has this cantrip.")
        );
    }

    #[test]
    fn a_pool_says_that_its_size_includes_the_bonus() {
        let pool = Pool {
            class_id: 1,
            capacity: 4,
            used: 4,
            bonus: 1,
        };
        assert_eq!(
            pool.balance(),
            "0 of 4 slots available (4 includes 1 bonus)"
        );
    }

    #[test]
    fn multiclass_combines_individual_and_shared_pools_and_preserves_preparations_on_level_up() {
        let cleric = Worksheet::new(
            "Cleric".into(),
            Style::Individual,
            "Cleric".into(),
            false,
            Some(1),
            Some(16),
            Some(SlotKind::Domain),
            vec![LevelTemplate {
                level: 1,
                base: 1,
                bonus: 1,
                specialty: Some(SlotKind::Domain),
            }],
            true,
        )
        .unwrap();
        let cleric_id = cleric.classes[0].id;
        let l1 = cleric.level(1).unwrap();
        assert_eq!(l1.rows.len(), 3);
        assert_eq!(l1.rows[0].notes.kind, SlotKind::Standard);
        assert_eq!(l1.rows[1].notes.kind, SlotKind::Bonus);
        assert_eq!(l1.rows[2].notes.kind, SlotKind::Domain);
        assert!(l1.rows[2].notes.nonconvertible);

        let prepared = cleric
            .apply(Change::Assign(1, l1.rows[0].key, spell("bless")))
            .unwrap();
        let multiclass = prepared
            .apply(Change::AddClass {
                name: "Sorcerer".into(),
                style: Style::Known,
                list: "Sorcerer".into(),
                show_book: false,
                class_level: Some(1),
                ability_score: Some(18),
                specialty: None,
                templates: vec![LevelTemplate {
                    level: 1,
                    base: 3,
                    bonus: 1,
                    specialty: None,
                }],
                cantrips: true,
            })
            .unwrap();
        assert!(multiclass.is_multiclass());
        let sorc_id = multiclass.classes[1].id;
        assert_eq!(
            multiclass.level(1).unwrap().pool(sorc_id).unwrap().capacity,
            4
        );
        assert_eq!(multiclass.level(1).unwrap().pool(sorc_id).unwrap().bonus, 1);

        // Level up Cleric to 3: prepared Bless stays intact, 2nd level appears.
        let leveled = multiclass
            .apply(Change::FillClass {
                class_id: cleric_id,
                class_level: Some(3),
                ability_score: Some(16),
                specialty: Some(SlotKind::Domain),
                templates: vec![
                    LevelTemplate {
                        level: 1,
                        base: 2,
                        bonus: 1,
                        specialty: Some(SlotKind::Domain),
                    },
                    LevelTemplate {
                        level: 2,
                        base: 1,
                        bonus: 1,
                        specialty: Some(SlotKind::Domain),
                    },
                ],
                cantrips: true,
            })
            .unwrap();
        assert_eq!(leveled.level(1).unwrap().rows.len(), 4);
        assert_eq!(
            leveled.level(1).unwrap().rows[0].spell,
            Some(spell("bless"))
        );
        assert_eq!(leveled.level(2).unwrap().rows.len(), 3);

        let spent = leveled
            .apply(Change::Expend(1, l1.rows[0].key))
            .unwrap()
            .apply(Change::ExpendPool {
                class_id: sorc_id,
                number: 1,
            })
            .unwrap();
        let transfer = Transfer::new(spent);
        let raw = serde_json::to_string(&transfer).unwrap();
        let restored = Transfer::parse(&raw).unwrap();
        assert_eq!(restored, transfer);
        let mixed = restored.worksheet.level(1).unwrap();
        assert!(mixed.rows[0].spent);
        assert_eq!(mixed.pool(sorc_id).unwrap().used, 1);
        assert_eq!(mixed.pool(sorc_id).unwrap().bonus, 1);
    }

    #[test]
    fn v1_transfer_migrates_cleanly() {
        let v1_json = r#"{"version":1,"worksheet":{"style":"individual","list":"Cleric","show_book":true,"levels":[{"number":1,"capacity":0,"used":0,"rows":[{"key":1,"spell":"ref/spell/bless","spent":false,"notes":{"label":"Domain","nonconvertible":true}}]}],"book":[],"conversions":[],"next_key":2}}"#;
        let parsed = Transfer::parse(v1_json).unwrap();
        assert_eq!(parsed.version, VERSION);
        assert_eq!(parsed.worksheet.classes.len(), 1);
        assert_eq!(parsed.worksheet.classes[0].name, "Cleric");
        assert_eq!(
            parsed.worksheet.level(1).unwrap().rows[0].spell,
            Some(spell("bless"))
        );
        assert!(
            parsed.worksheet.level(1).unwrap().rows[0]
                .notes
                .nonconvertible
        );
        let saved = Saved::parse(Some(&format!(
            r#"{{"current":{v1_json},"before_import":{{"worksheet":{v1_json}}}}}"#
        )))
        .unwrap();
        assert_eq!(saved.current.as_ref(), Some(&parsed));
        assert_eq!(saved.before_import.unwrap().worksheet, Some(parsed));
    }

    #[test]
    fn transfer_alias_collisions_keep_prepared_rows_and_shared_pools() {
        let mut sheet = new(Style::Individual);
        let prepared = sheet.primary_class().id;
        let first = sheet.level(1).unwrap().rows[0].key;
        let second = sheet.level(1).unwrap().rows[1].key;
        let canonical = spell("bless");
        let alias = spell("old-bless");
        let missing = spell("missing");
        for change in [
            Change::Assign(1, first, canonical.clone()),
            Change::Assign(1, second, alias.clone()),
            Change::Expend(1, second),
            Change::AddClass {
                name: "Oracle".into(),
                style: Style::Known,
                list: "Oracle".into(),
                show_book: false,
                class_level: None,
                ability_score: None,
                specialty: None,
                templates: vec![LevelTemplate {
                    level: 1,
                    base: 2,
                    bonus: 0,
                    specialty: None,
                }],
                cantrips: true,
            },
            Change::Record(alias.clone()),
            Change::Record(canonical.clone()),
            Change::Record(missing.clone()),
        ] {
            sheet = sheet.apply(change).unwrap();
        }
        let shared = sheet.classes[1].id;
        let light = spell("light");
        let old_light = spell("old-light");
        for (class_id, number, spell) in [
            (prepared, 0, old_light.clone()),
            (prepared, 0, light.clone()),
            (shared, 0, light.clone()),
            (shared, 1, alias.clone()),
            (shared, 1, canonical.clone()),
        ] {
            sheet = sheet
                .apply(Change::AddRow {
                    class_id,
                    number,
                    spell: Some(spell),
                    kind: SlotKind::Standard,
                })
                .unwrap();
        }
        sheet = sheet
            .apply(Change::ExpendPool {
                class_id: shared,
                number: 1,
            })
            .unwrap();
        for (spell, conditions) in [
            (alias.clone(), "A"),
            (canonical.clone(), "A"),
            (canonical.clone(), "B"),
        ] {
            sheet = sheet
                .apply(Change::Conversion(Conversion {
                    key: 0,
                    spell,
                    minimum: 1,
                    source: "Rule".into(),
                    conditions: conditions.into(),
                    class_id: None,
                    open: false,
                }))
                .unwrap();
        }
        let next_key = sheet.next_key;
        let first_shared = sheet.level(1).unwrap().rows[2].key;
        let mut transfer = Transfer::new(sheet);
        transfer
            .canonicalize_spells(|id| {
                Ok(if *id == alias {
                    canonical.clone()
                } else if *id == old_light {
                    light.clone()
                } else {
                    id.clone()
                })
            })
            .unwrap();
        let sheet = transfer.worksheet;
        assert_eq!(sheet.book, vec![canonical.clone(), missing]);
        let l1 = sheet.level(1).unwrap();
        assert_eq!(
            l1.rows.iter().map(|row| row.key).collect::<Vec<_>>(),
            [first, second, first_shared]
        );
        assert!(
            l1.rows
                .iter()
                .all(|row| row.spell.as_ref() == Some(&canonical))
        );
        assert!(l1.rows[1].spent);
        assert_eq!(l1.pool(shared).unwrap().used, 1);
        assert_eq!(
            sheet
                .level(0)
                .unwrap()
                .rows
                .iter()
                .map(|row| row.class_id)
                .collect::<Vec<_>>(),
            [prepared, shared]
        );
        assert_eq!(
            sheet
                .conversions
                .iter()
                .map(|item| item.conditions.as_str())
                .collect::<Vec<_>>(),
            ["A", "B"]
        );
        assert_eq!(sheet.next_key, next_key);
    }

    #[test]
    fn duplicate_preparations_keep_independent_spending_and_notes_through_swaps() {
        let notes = SlotNotes {
            kind: SlotKind::Domain,
            label: "Sun".into(),
            nonconvertible: true,
        };
        let mut worksheet = new(Style::Individual);
        let k1 = worksheet.level(1).unwrap().rows[0].key;
        let k2 = worksheet.level(1).unwrap().rows[1].key;
        for change in [
            Change::Assign(1, k1, spell("bless")),
            Change::Assign(1, k2, spell("bless")),
            Change::Notes {
                number: 1,
                key: k2,
                notes: notes.clone(),
                class_id: None,
            },
            Change::Expend(1, k2),
            Change::Assign(1, k2, spell("sanctuary")),
        ] {
            worksheet = worksheet.apply(change).unwrap();
        }
        let rows = &worksheet.level(1).unwrap().rows;
        assert_eq!(rows[0].spell, Some(spell("bless")));
        assert!(!rows[0].spent);
        assert_eq!(rows[1].key, k2);
        assert_eq!(rows[1].notes, notes);
        assert!(rows[1].spent);
        assert!(worksheet.apply(Change::LeaveOpen(1, k2)).is_err());
        assert!(worksheet.apply(Change::Remove(1, k2)).is_err());
        let restored = worksheet.apply(Change::RestoreAll).unwrap();
        let open = restored.apply(Change::LeaveOpen(1, k2)).unwrap();
        assert_eq!(open.level(1).unwrap().rows.len(), 2);
        assert_eq!(open.level(1).unwrap().rows[1].notes, notes);
        assert_eq!(open.level(1).unwrap().rows[1].spell, None);
        let removed = open.apply(Change::Remove(1, k2)).unwrap();
        assert_eq!(removed.level(1).unwrap().rows.len(), 1);
    }

    #[test]
    fn shared_pools_cannot_overspend_and_repertoire_changes_keep_spending() {
        for style in [Style::Known, Style::Hybrid] {
            let base = new(style);
            let cid = base.classes[0].id;
            let worksheet = base
                .apply(Change::AddRow {
                    class_id: cid,
                    number: 1,
                    spell: Some(spell("bless")),
                    kind: SlotKind::Standard,
                })
                .unwrap();
            let key = worksheet.level(1).unwrap().rows[0].key;
            let worksheet = worksheet
                .apply(Change::Expend(1, key))
                .unwrap()
                .apply(Change::Expend(1, key))
                .unwrap();
            assert!(worksheet.apply(Change::Expend(1, key)).is_err());
            assert!(
                worksheet
                    .apply(Change::Capacity {
                        class_id: cid,
                        number: 1,
                        total: 1,
                        bonus: 0,
                    })
                    .is_err()
            );
            let changed = worksheet
                .apply(Change::Assign(1, key, spell("sanctuary")))
                .unwrap()
                .apply(Change::Remove(1, key))
                .unwrap()
                .apply(Change::AddRow {
                    class_id: cid,
                    number: 0,
                    spell: Some(spell("light")),
                    kind: SlotKind::Standard,
                })
                .unwrap();
            assert_eq!(changed.spent(), 2);
            assert!(
                changed
                    .apply(Change::Expend(0, changed.level(0).unwrap().rows[0].key))
                    .is_err()
            );
            let restored = changed
                .apply(Change::Restore {
                    class_id: Some(cid),
                    number: 1,
                    key: 0,
                })
                .unwrap();
            assert_eq!(restored.spent(), 1);
            assert_eq!(restored.level(0), changed.level(0));
        }
    }

    #[test]
    fn transfer_checks_versions_limits_keys_and_resource_invariants() {
        let document = Transfer::new(new(Style::Individual));
        let text = serde_json::to_string(&document).unwrap();
        assert_eq!(Transfer::parse(&text), Ok(document.clone()));
        assert!(Transfer::parse(&text.replace("\"version\":3", "\"version\":4")).is_err());
        assert!(Transfer::parse(&text.replace("\"key\":3", "\"key\":2")).is_err());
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
    fn saved_parse_handles_blank_corrupt_and_unsupported_records() {
        assert_eq!(Saved::parse(None), Ok(Saved::default()));
        assert!(Saved::parse(Some("{not json")).is_err());
        let saved = Saved {
            current: Some(Transfer::new(new(Style::Individual))),
            before_import: None,
        };
        let raw = serde_json::to_string(&saved).unwrap();
        assert_eq!(Saved::parse(Some(&raw)), Ok(saved));
        let future = raw.replace("\"version\":3", "\"version\":9");
        assert!(
            Saved::parse(Some(&future))
                .unwrap_err()
                .contains("Unsupported worksheet version.")
        );
    }
}
