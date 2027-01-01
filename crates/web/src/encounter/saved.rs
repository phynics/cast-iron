//! The saved encounters: one versioned record outside the library, so a content update keeps it.
//! The rating of a creature is saved with it, so the result needs no read of the library.

use cast_iron_schema::EntryId;
use serde::{Deserialize, Serialize};

use super::{Apl, Budget, Cr, Difficulty, Level, ToGoal, share, to_goal, total_xp};
use crate::fmt::{count, pluralize};
use crate::rating::SCALE;
use crate::ui_language::UiLanguage;

/// A new field needs a new version when an older app must not read the record. Without one it needs
/// a default, and an older app then refuses the record instead of dropping the field.
const VERSION: u8 = 1;

/// How many characters one level can have.
pub(crate) const MAX_CHARACTERS: u16 = 99;
/// How many creatures one row can have.
pub(crate) const MAX_NUMBER: u16 = 999;

/// The characters of one level.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Group {
    pub(crate) level: Level,
    pub(crate) characters: u16,
}

/// A creature as the reader picks it: an entry of the library, and one of its stat sets where it
/// prints several.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Found {
    pub(crate) entry: EntryId,
    pub(crate) name: String,
    /// The place of the stat set in the entry.
    pub(crate) set: Option<String>,
    pub(crate) cr: Option<Cr>,
}

/// Equal creatures of an encounter.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Creature {
    pub(crate) id: u32,
    /// The entry in the library. What the reader adds by its rating has none.
    pub(crate) entry: Option<EntryId>,
    pub(crate) name: String,
    pub(crate) set: Option<String>,
    /// The rating in the library.
    printed: Option<Cr>,
    /// The rating that counts. Without one the creature is not counted.
    pub(crate) cr: Option<Cr>,
    number: u16,
}

impl Creature {
    pub(crate) fn number(&self) -> i32 {
        self.number.into()
    }

    pub(crate) fn set_number(&mut self, number: i32) {
        self.number = number.clamp(1, MAX_NUMBER.into()) as u16;
    }

    /// The name, else the rating.
    pub(crate) fn shown_name(&self) -> String {
        match (self.name.trim(), self.cr) {
            ("", Some(cr)) => format!("CR {}", cr.label()),
            ("", None) => "Creature".into(),
            (name, _) => name.into(),
        }
    }

    /// `4 × 400 XP`
    pub(crate) fn amount(&self) -> String {
        match (self.cr, self.number) {
            (None, _) => String::new(),
            (Some(cr), 1) => xp(cr.xp()),
            (Some(cr), number) => format!("{number} × {}", xp(cr.xp())),
        }
    }

    /// `CR 1 · 4 × 400 XP`
    pub(crate) fn note(&self) -> String {
        match self.cr {
            None => "Not counted: choose a CR".into(),
            Some(_) if self.name.trim().is_empty() => self.amount(),
            Some(cr) => format!("CR {} · {}", cr.label(), self.amount()),
        }
    }

    /// How the name of an encounter without one says these: `2 × Shadow`.
    fn counted_name(&self) -> String {
        match self.number {
            1 => self.shown_name(),
            number => format!("{number} × {}", self.shown_name()),
        }
    }

    /// `4 × Ghoul, CR 1, 1,600 XP`
    fn copy_line(&self) -> String {
        let name = format!("{} × {}", self.number, self.shown_name());
        match self.cr {
            None => format!("{name}, not counted"),
            Some(cr) => {
                let total = xp(total_xp([(self.number.into(), cr)]));
                if self.name.trim().is_empty() {
                    format!("{name}, {total}")
                } else {
                    format!("{name}, CR {}, {total}", cr.label())
                }
            }
        }
    }

    /// What the library prints, when the row counts with another rating.
    pub(crate) fn printed_note(&self) -> String {
        match self.printed {
            Some(printed) if self.cr != self.printed => format!("Printed: {}", printed.label()),
            _ => String::new(),
        }
    }

    /// Takes another stat set of its entry, with the rating that this one prints.
    pub(crate) fn take(&mut self, found: Found) {
        self.name = found.name;
        self.set = found.set;
        self.printed = found.cr;
        self.cr = found.cr;
    }

    /// Whether another one of `found` belongs to this row. A creature with a rating of the reader's
    /// own is another one than the printed creature.
    fn is(&self, found: &Found) -> bool {
        self.entry.as_ref() == Some(&found.entry)
            && self.set == found.set
            && (self.cr == found.cr || found.cr.is_none())
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Encounter {
    id: u32,
    /// The name that the reader gives it.
    name: String,
    /// One group for each level, the lowest first.
    party: Vec<Group>,
    pub(crate) goal: Option<Budget>,
    creatures: Vec<Creature>,
}

/// The creatures that stand in the name of an encounter without one.
const IN_NAME: usize = 2;

impl Encounter {
    pub(crate) fn id(&self) -> u32 {
        self.id
    }

    /// The name that the reader gave it, as typed.
    pub(crate) fn name(&self) -> &str {
        &self.name
    }

    pub(crate) fn set_name(&mut self, name: String) {
        self.name = name;
    }

    pub(crate) fn has_name(&self) -> bool {
        !self.name.trim().is_empty()
    }

    /// The name, else the strongest creatures: `Spectre, 2 × Shadow, 3 more`.
    pub(crate) fn shown_name(&self) -> String {
        if self.has_name() {
            return self.name.trim().into();
        }
        let rows = self.ordered();
        let mut names: Vec<_> = (rows.iter().take(IN_NAME))
            .map(|row| row.counted_name())
            .collect();
        match rows.len() {
            0 => return "Empty encounter".into(),
            all if all > IN_NAME => names.push(format!("{} more", all - IN_NAME)),
            _ => {}
        }
        names.join(", ")
    }

    /// Whether there is nothing in it but a party.
    pub(crate) fn is_blank(&self) -> bool {
        !self.has_name() && self.creatures.is_empty() && self.goal.is_none()
    }

    /// The encounter for the notes of the reader: its name, what it comes to, the party, and a line
    /// for each row of creatures.
    pub(crate) fn copy_text(&self) -> String {
        let result = self.result();
        let mut lines = Vec::new();
        if self.has_name() {
            lines.push(self.shown_name());
        }
        let mut total = Vec::new();
        if result.cr().is_some() {
            total.extend([result.word().to_string(), result.cr_text()]);
        }
        total.push(match (result.each(), result.cr()) {
            (Some(each), Some(_)) => format!("{} ({} each)", xp(result.total), count(each)),
            _ => xp(result.total),
        });
        if result.uncounted > 0 {
            total.push(format!("{} not counted", result.uncounted));
        }
        lines.push(total.join(", "));
        let apl = result.apl.map(|apl| format!(", APL {}", apl.get()));
        lines.push(self.party_text() + &apl.unwrap_or_default());
        lines.extend(self.ordered().iter().map(|row| row.copy_line()));
        lines.join("\n")
    }

    pub(crate) fn party(&self) -> &[Group] {
        &self.party
    }

    /// The one group of a party that has the same level.
    pub(crate) fn even(&self) -> Option<Group> {
        match self.party[..] {
            [group] => Some(group),
            _ => None,
        }
    }

    /// Changes the level of a party that has the same level.
    pub(crate) fn set_level(&mut self, level: i32) {
        let level = Level::new(level.clamp(1, Level::HIGHEST.into()) as u8);
        if let ([group], Some(level)) = (&mut self.party[..], level) {
            group.level = level;
        }
    }

    pub(crate) fn characters(&self, level: Level) -> i32 {
        let group = self.party.iter().find(|group| group.level == level);
        group.map_or(0, |group| group.characters.into())
    }

    /// Sets how many characters have a level. A level without characters stays until
    /// [`Self::tidy`], so that no row moves under the finger.
    pub(crate) fn set_characters(&mut self, level: Level, characters: i32) {
        let characters = characters.clamp(0, MAX_CHARACTERS.into()) as u16;
        match self.party.iter_mut().find(|group| group.level == level) {
            Some(group) => group.characters = characters,
            None => {
                let at = (self.party.iter())
                    .position(|group| group.level > level)
                    .unwrap_or(self.party.len());
                self.party.insert(at, Group { level, characters });
            }
        }
    }

    /// Everybody gains a level. The characters of level 20 keep theirs.
    pub(crate) fn level_up(&mut self) {
        for group in std::mem::take(&mut self.party) {
            let level = Level::new(group.level.get() + 1).unwrap_or(group.level);
            let there = self.characters(level);
            self.set_characters(level, there + i32::from(group.characters));
        }
    }

    pub(crate) fn is_tidy(&self) -> bool {
        self.party.iter().all(|group| group.characters > 0)
    }

    /// Drops the levels without characters. A party has at least one character.
    pub(crate) fn tidy(&mut self) {
        let first = self.party[0].level;
        self.party.retain(|group| group.characters > 0);
        if self.party.is_empty() {
            self.set_characters(first, 1);
        }
    }

    /// `2 at level 4, 4 at level 5`
    pub(crate) fn party_text(&self) -> String {
        let groups = self.party.iter().filter(|group| group.characters > 0);
        let groups: Vec<_> = groups
            .map(|group| format!("{} at level {}", group.characters, group.level.get()))
            .collect();
        groups.join(", ")
    }

    pub(crate) fn creatures(&self) -> &[Creature] {
        &self.creatures
    }

    pub(crate) fn creature(&self, id: u32) -> Option<&Creature> {
        self.creatures.iter().find(|creature| creature.id == id)
    }

    pub(crate) fn creature_mut(&mut self, id: u32) -> Option<&mut Creature> {
        self.creatures.iter_mut().find(|creature| creature.id == id)
    }

    pub(crate) fn remove(&mut self, id: u32) {
        self.creatures.retain(|creature| creature.id != id);
    }

    /// The creatures on screen, the highest rating first and those without one last. Equal ratings
    /// keep the order in which the reader added them.
    fn ordered(&self) -> Vec<&Creature> {
        let mut creatures: Vec<_> = self.creatures.iter().collect();
        cast_iron_sort::sort_by(&mut creatures, |a, b| b.cr.cmp(&a.cr));
        creatures
    }

    pub(crate) fn order(&self) -> Vec<u32> {
        self.ordered().iter().map(|creature| creature.id).collect()
    }

    /// How many of `found` there are.
    pub(crate) fn number_of(&self, found: &Found) -> i32 {
        let row = self.creatures.iter().find(|creature| creature.is(found));
        row.map_or(0, Creature::number)
    }

    /// How many creatures of an entry there are, of every stat set.
    pub(crate) fn number_of_entry(&self, entry: &EntryId) -> i32 {
        let rows = (self.creatures.iter()).filter(|row| row.entry.as_ref() == Some(entry));
        rows.map(Creature::number).sum()
    }

    pub(crate) fn result(&self) -> Outcome {
        let mut party = Vec::new();
        for group in &self.party {
            party.resize(party.len() + usize::from(group.characters), group.level);
        }
        let counted = (self.creatures.iter())
            .filter_map(|creature| Some((u32::from(creature.number), creature.cr?)));
        let rest = self.creatures.iter().filter(|row| row.cr.is_none());
        Outcome {
            characters: party.len(),
            apl: Apl::of(&party),
            goal: self.goal,
            total: total_xp(counted),
            uncounted: rest.map(|creature| u32::from(creature.number)).sum(),
        }
    }

    /// How the result comes about: the total, the party, and what follows from both. Each line has
    /// a name and a value.
    pub(crate) fn breakdown(&self) -> [Vec<(String, String)>; 3] {
        let result = self.result();
        let mut total: Vec<_> = (self.ordered().into_iter())
            .map(|creature| {
                let value = match creature.cr {
                    Some(cr) => format!("{} × {}", creature.number, count(cr.xp())),
                    None => "Not counted".into(),
                };
                (creature.shown_name(), value)
            })
            .collect();
        total.push(("Total".into(), xp(result.total)));

        let mut party = Vec::new();
        let mut last = Vec::new();
        if let Some(apl) = result.apl {
            let size = result.characters;
            let by_size = match size {
                1..=3 => -1,
                4..=5 => 0,
                _ => 1,
            };
            let levels: usize = (self.party.iter())
                .map(|group| usize::from(group.level.get()) * usize::from(group.characters))
                .sum();
            let mean = i32::from(apl.get()) - by_size;
            let mean = match levels % size {
                0 => mean.to_string(),
                _ => format!("{levels} ÷ {size}, rounded: {mean}"),
            };
            party.push(("Average level".into(), mean));
            match by_size {
                1 => party.push(("Six or more characters".into(), "+1".into())),
                -1 => party.push(("Three or fewer characters".into(), "−1".into())),
                _ => {}
            }
            party.push(("APL".into(), apl.get().to_string()));
        }
        if let Some(cr) = result.cr() {
            let from = count(cr.xp());
            let range = if cr == Cr::HIGHEST {
                format!("{from} XP or more")
            } else {
                format!("{from} to {}", xp(Cr::at(cr.place() + 1).xp() - 1))
            };
            last.push((format!("CR {}", cr.label()), range));
            if let Some(steps) = result.apl.and_then(|apl| apl.steps_to(result.total)) {
                let value = match steps {
                    0 => "APL".into(),
                    1.. => format!("APL +{steps}"),
                    _ => format!("APL −{}", -steps),
                };
                last.push((result.word().into(), value));
            }
        }
        if let (Some(each), Some(_)) = (result.each(), result.cr()) {
            let characters = pluralize(result.characters, "character", "characters");
            last.push((characters, format!("{} each", xp(each))));
        }
        [total, party, last]
    }
}

/// What an encounter comes to.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Outcome {
    characters: usize,
    pub(crate) apl: Option<Apl>,
    pub(crate) goal: Option<Budget>,
    total: u64,
    /// The creatures without a rating.
    uncounted: u32,
}

impl Outcome {
    pub(crate) fn cr(&self) -> Option<Cr> {
        Cr::of_xp(self.total)
    }

    pub(crate) fn difficulty(&self) -> Option<Difficulty> {
        self.apl?.difficulty(self.total)
    }

    fn each(&self) -> Option<u64> {
        share(self.total, self.characters)
    }

    /// `Challenging`
    pub(crate) fn word(&self) -> &'static str {
        self.difficulty().map_or("—", Difficulty::label)
    }

    /// `CR 8`
    pub(crate) fn cr_text(&self) -> String {
        format!("CR {}", self.cr().map_or("—", Cr::label))
    }

    /// `Challenging · CR 8`
    pub(crate) fn headline(&self) -> String {
        match self.cr() {
            Some(_) => format!("{} · {}", self.word(), self.cr_text()),
            None => "—".into(),
        }
    }

    /// `4,800 XP · 960 each`. While a creature is not counted the share is not final, so the number
    /// of those creatures takes its place: `4,800 XP · 1 not counted`.
    pub(crate) fn xp_text(&self) -> String {
        let total = xp(self.total);
        match (self.each(), self.cr()) {
            _ if self.uncounted > 0 => format!("{total} · {} not counted", self.uncounted),
            (Some(each), Some(_)) => format!("{total} · {} each", count(each)),
            _ => total,
        }
    }

    /// The XP to the goal, or without one to the next difficulty: `1,600 to Hard`.
    pub(crate) fn toward(&self) -> String {
        let Some((goal, progress)) = self.goal_progress() else {
            return String::new();
        };
        let name = goal.label();
        match progress {
            ToGoal::Left(0) => format!("Exactly {name}"),
            ToGoal::Left(left) => format!("{} to {name}", count(left)),
            ToGoal::Over(over) => format!("{} over {name}", count(over)),
        }
    }

    fn goal_progress(&self) -> Option<(Budget, ToGoal)> {
        let apl = self.apl?;
        let next = || {
            let above = |budget: &Budget| apl.budget(*budget).xp() > self.total;
            Budget::ALL.into_iter().find(above)
        };
        let goal = self.goal.or_else(|| self.cr().and_then(|_| next()))?;
        Some((goal, to_goal(self.total, apl.budget(goal))))
    }

    pub(crate) fn xp_amounts(&self) -> (u64, u32, Option<u64>) {
        (
            self.total,
            self.uncounted,
            self.cr().and_then(|_| self.each()),
        )
    }

    /// The highest rating of which the goal has room for one more. `None` without a goal, and when
    /// it has no room.
    pub(crate) fn room(&self) -> Option<Cr> {
        match to_goal(self.total, self.apl?.budget(self.goal?)) {
            ToGoal::Left(left) => Cr::of_xp(left),
            ToGoal::Over(_) => None,
        }
    }

    /// The goal progress line for the encounter and creature rating filter.
    pub(crate) fn toward_in(&self, language: UiLanguage) -> String {
        if language == UiLanguage::English {
            return self.toward();
        }
        let Some((goal, progress)) = self.goal_progress() else {
            return String::new();
        };
        let name = goal.german_label();
        match progress {
            ToGoal::Left(0) => format!("Genau „{name}“"),
            ToGoal::Left(left) => format!("{} EP bis „{name}“", count(left)),
            ToGoal::Over(over) => format!("{} EP über „{name}“", count(over)),
        }
    }

    /// The XP of a rating, and what the goal has room for: `400 XP · fits 4×`, or by how much one
    /// more is over it: `4,800 XP · 1,600 over`.
    pub(crate) fn fit(&self, cr: Cr) -> String {
        let one = xp(cr.xp());
        let (Some(apl), Some(goal)) = (self.apl, self.goal) else {
            return one;
        };
        match to_goal(self.total.saturating_add(cr.xp()), apl.budget(goal)) {
            ToGoal::Left(left) => format!("{one} · fits {}×", count(left / cr.xp() + 1)),
            ToGoal::Over(over) => format!("{one} · {} over", count(over)),
        }
    }

    /// `CR 8 · 4,800 XP`. Nothing without a creature that counts.
    pub(crate) fn list_text(&self) -> String {
        match self.cr() {
            Some(_) => format!("{} · {}", self.cr_text(), xp(self.total)),
            None => String::new(),
        }
    }

    /// `4,800 XP · 1,600 to Hard`
    pub(crate) fn short_text(&self) -> String {
        match self.toward() {
            toward if toward.is_empty() => xp(self.total),
            toward => format!("{} · {toward}", xp(self.total)),
        }
    }

    /// The result in words. `None` for an encounter without creatures.
    pub(crate) fn spoken(&self) -> Option<String> {
        let mut parts = Vec::new();
        if self.cr().is_some() {
            parts.push(format!("{}, {}.", self.word(), self.cr_text()));
            let each = self.each().map(|each| format!(", {} each", count(each)));
            parts.push(format!("{}{}.", xp(self.total), each.unwrap_or_default()));
            let toward = self.toward();
            if !toward.is_empty() {
                parts.push(format!("{toward}."));
            }
        }
        if self.uncounted > 0 {
            let creatures = pluralize(self.uncounted, "creature is", "creatures are");
            parts.push(format!("{creatures} not counted."));
        }
        (!parts.is_empty()).then(|| parts.join(" "))
    }
}

fn xp(xp: u64) -> String {
    format!("{} XP", count(xp))
}

/// `CR 1 · 400 XP`, or that the library prints no rating.
pub(crate) fn rating_text(cr: Option<Cr>) -> String {
    match cr {
        Some(cr) => format!("CR {} · {}", cr.label(), xp(cr.xp())),
        None => "No CR".into(),
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Encounters {
    version: u8,
    /// The last id given out to an encounter or a creature, so that a removed one gives its id to
    /// no other.
    last_id: u32,
    /// The encounter on screen.
    open: u32,
    encounters: Vec<Encounter>,
}

impl Default for Encounters {
    /// One encounter for four characters of 1st level.
    fn default() -> Self {
        let group = Group {
            level: Level(1),
            characters: 4,
        };
        Self {
            version: VERSION,
            last_id: 1,
            open: 1,
            encounters: vec![Encounter {
                id: 1,
                name: String::new(),
                party: vec![group],
                goal: None,
                creatures: Vec::new(),
            }],
        }
    }
}

impl Encounters {
    /// Reads the record. The caller keeps a text that it cannot read until the reader decides.
    pub(crate) fn parse(raw: &str) -> Result<Self, String> {
        let invalid = |why: &str| Err(format!("The saved encounters are invalid. {why}"));
        let saved: Self = match serde_json::from_slice(raw.as_bytes()) {
            Ok(saved) => saved,
            Err(error) => return invalid(&error.to_string()),
        };
        if saved.version != VERSION {
            return invalid("Unsupported version.");
        }
        let mut seen: Vec<u32> = Vec::new();
        for encounter in &saved.encounters {
            let creatures = encounter.creatures.iter().map(|creature| creature.id);
            for id in std::iter::once(encounter.id).chain(creatures) {
                if id > saved.last_id || seen.contains(&id) {
                    return invalid("Identities conflict.");
                }
                seen.push(id);
            }
            let party = &encounter.party;
            let is_ordered = party.windows(2).all(|pair| pair[0].level < pair[1].level);
            let has_room = (party.iter()).all(|group| group.characters <= MAX_CHARACTERS);
            if party.is_empty() || !is_ordered || !has_room {
                return invalid("Unknown party.");
            }
            let numbers = encounter.creatures.iter().map(|creature| creature.number);
            if !numbers.into_iter().all(|n| (1..=MAX_NUMBER).contains(&n)) {
                return invalid("Unknown number.");
            }
        }
        if !(saved.encounters.iter()).any(|encounter| encounter.id == saved.open) {
            return invalid("No encounter is open.");
        }
        Ok(saved)
    }

    pub(crate) fn text(&self) -> String {
        serde_json::to_string(self).unwrap_or_default()
    }

    /// `2 encounters`, for the list of a restore. Nothing without an input of the reader's.
    pub(crate) fn summary(&self) -> Option<String> {
        let untouched = &Self::default().encounters[0];
        let has_work = |one: &&Encounter| {
            Encounter {
                id: 1,
                ..(*one).clone()
            } != *untouched
        };
        let count = self.encounters.iter().filter(has_work).count();
        (count > 0).then(|| pluralize(count, "encounter", "encounters"))
    }

    /// Every encounter in the order in which the reader made them.
    pub(crate) fn ids(&self) -> Vec<u32> {
        self.encounters.iter().map(Encounter::id).collect()
    }

    pub(crate) fn get(&self, id: u32) -> Option<&Encounter> {
        self.encounters.iter().find(|encounter| encounter.id == id)
    }

    pub(crate) fn choose(&mut self, id: u32) {
        if self.get(id).is_some() {
            self.open = id;
        }
    }

    /// Opens a new encounter for the party of the last one.
    pub(crate) fn add(&mut self) {
        let party = self.open().party.clone();
        self.push_encounter(Encounter {
            id: 0,
            name: String::new(),
            party,
            goal: None,
            creatures: Vec::new(),
        });
    }

    /// Opens a copy of the encounter on screen.
    pub(crate) fn duplicate(&mut self) {
        let mut copy = self.open().clone();
        if copy.has_name() {
            copy.name = format!("{} copy", copy.name.trim());
        }
        self.push_encounter(copy);
    }

    /// Adds an encounter with ids of its own, and opens it.
    fn push_encounter(&mut self, mut encounter: Encounter) {
        let creatures = encounter
            .creatures
            .iter_mut()
            .map(|creature| &mut creature.id);
        for id in std::iter::once(&mut encounter.id).chain(creatures) {
            self.last_id += 1;
            *id = self.last_id;
        }
        self.open = encounter.id;
        self.encounters.push(encounter);
    }

    /// Removes the encounter on screen and opens the next one. After the last one there is a new one
    /// for the same party.
    pub(crate) fn remove_open(&mut self) {
        let gone = self.open;
        if self.encounters.len() == 1 {
            self.add();
        }
        let at = self.encounters.iter().position(|one| one.id == gone);
        let at = at.unwrap_or_default();
        self.encounters.remove(at);
        self.open = self.encounters[at.min(self.encounters.len() - 1)].id;
    }

    /// The encounter on screen. There always is one: [`Self::parse`] refuses a record without it.
    pub(crate) fn open(&self) -> &Encounter {
        let open = (self.encounters.iter()).find(|encounter| encounter.id == self.open);
        open.unwrap_or(&self.encounters[0])
    }

    pub(crate) fn open_mut(&mut self) -> &mut Encounter {
        let open = self.open;
        let at = (self.encounters.iter()).position(|encounter| encounter.id == open);
        &mut self.encounters[at.unwrap_or(0)]
    }

    fn push(&mut self, creature: Creature) {
        self.last_id += 1;
        let id = self.last_id;
        (self.open_mut().creatures).push(Creature { id, ..creature });
    }

    /// Sets how many of `found` the open encounter has. The first one makes a row, and none takes
    /// it away.
    pub(crate) fn set_number_of(&mut self, found: &Found, number: i32) {
        let encounter = self.open_mut();
        let row = (encounter.creatures.iter_mut()).find(|creature| creature.is(found));
        match row {
            Some(row) if number > 0 => row.set_number(number),
            Some(row) => {
                let id = row.id;
                encounter.remove(id);
            }
            None if number > 0 => self.push(Creature {
                id: 0,
                entry: Some(found.entry.clone()),
                name: found.name.clone(),
                set: found.set.clone(),
                printed: found.cr,
                cr: found.cr,
                number: number.min(MAX_NUMBER.into()) as u16,
            }),
            None => {}
        }
    }

    /// Adds what the library does not have.
    pub(crate) fn add_by_cr(&mut self, name: &str, cr: Cr, number: i32) {
        self.push(Creature {
            id: 0,
            entry: None,
            name: name.trim().into(),
            set: None,
            printed: None,
            cr: Some(cr),
            number: number.clamp(1, MAX_NUMBER.into()) as u16,
        });
    }

    /// `CR 8`, for the Tools page. Nothing without a creature that counts.
    pub(crate) fn short(&self) -> String {
        let result = self.open().result();
        match result.cr() {
            Some(_) => result.cr_text(),
            None => String::new(),
        }
    }
}

/// Why a creature of the encounter is not in the lists of the reader, for its row. It stays, and it
/// counts with the rating that was saved.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Away {
    /// No entry of the library has its id, nor an id that this one went to.
    Gone,
    /// The book, or the first one of several, is off.
    Off(String),
}

impl Away {
    pub(crate) fn text(&self) -> String {
        match self {
            Self::Gone => "Not in the library".into(),
            Self::Off(book) => format!("{book} is turned off"),
        }
    }
}

/// `CR 7`, or `CR 1 to 11` for a creature that prints several ratings.
pub(crate) fn range_text(ratings: &[Cr]) -> String {
    match (ratings.iter().min(), ratings.iter().max()) {
        (Some(low), Some(high)) if low == high => format!("CR {}", low.label()),
        (Some(low), Some(high)) => format!("CR {} to {}", low.label(), high.label()),
        _ => String::new(),
    }
}

/// Every rating with its place on the scale, the lowest first.
pub(crate) fn ratings() -> impl Iterator<Item = (Cr, &'static str)> {
    (0..SCALE.len()).map(|place| (Cr::at(place), SCALE[place]))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(id: &str, cr: Option<&str>) -> Found {
        Found {
            entry: EntryId::parse(format!("ref/monster/{id}")).unwrap(),
            name: id.into(),
            set: None,
            cr: cr.map(|cr| Cr::parse(cr).unwrap()),
        }
    }

    fn level(level: u8) -> Level {
        Level::new(level).unwrap()
    }

    /// The printed example: six characters of 8th level meet a stone giant and four gargoyles.
    fn example() -> Encounters {
        let mut saved = Encounters::default();
        saved.set_number_of(&found("gargoyle", Some("4")), 4);
        saved.set_number_of(&found("stone-giant", Some("8")), 1);
        saved.open_mut().set_level(8);
        saved.open_mut().set_characters(level(8), 6);
        saved
    }

    fn names(encounter: &Encounter) -> Vec<String> {
        let rows = encounter.ordered();
        rows.iter().map(|row| row.shown_name()).collect()
    }

    #[test]
    fn the_printed_example_with_its_sum() {
        let mut saved = example();
        let encounter = saved.open_mut();
        assert_eq!(names(encounter), ["stone-giant", "gargoyle"]);
        let result = encounter.result();
        assert_eq!(result.apl.unwrap().get(), 9);
        assert_eq!(result.headline(), "Challenging · CR 10");
        assert_eq!(result.xp_text(), "9,600 XP · 1,600 each");
        assert_eq!(result.toward(), "3,200 to Hard");
        assert_eq!(
            result.spoken().unwrap(),
            "Challenging, CR 10. 9,600 XP, 1,600 each. 3,200 to Hard."
        );
        encounter.goal = Some(Budget::Challenging);
        assert_eq!(encounter.result().toward(), "Exactly Challenging");
        encounter.goal = Some(Budget::Easy);
        assert_eq!(encounter.result().toward(), "4,800 over Easy");
        assert_eq!(
            encounter.result().short_text(),
            "9,600 XP · 4,800 over Easy"
        );

        let lines = encounter.breakdown().map(|lines| {
            let lines: Vec<_> = lines.iter().map(|(a, b)| format!("{a}: {b}")).collect();
            lines.join("; ")
        });
        assert_eq!(
            lines,
            [
                "stone-giant: 1 × 4,800; gargoyle: 4 × 1,200; Total: 9,600 XP",
                "Average level: 8; Six or more characters: +1; APL: 9",
                "CR 10: 9,600 to 12,799 XP; Challenging: APL +1; 6 characters: 1,600 XP each",
            ]
        );
        assert_eq!(saved.short(), "CR 10");
        assert_eq!(saved.summary().unwrap(), "1 encounter");
        assert_eq!(Encounters::default().summary(), None);
    }

    #[test]
    fn a_creature_without_a_rating_is_named_and_not_counted() {
        let mut saved = Encounters::default();
        let mount = found("warhorse", None);
        saved.set_number_of(&mount, 2);
        let result = saved.open().result();
        assert_eq!((result.headline(), result.word()), ("—".into(), "—"));
        assert_eq!(result.xp_text(), "0 XP · 2 not counted");
        assert_eq!(result.spoken().unwrap(), "2 creatures are not counted.");
        assert_eq!(saved.short(), "");
        let row = &saved.open().creatures[0];
        assert_eq!(row.note(), "Not counted: choose a CR");
        assert_eq!(saved.open().breakdown()[0][0].1, "Not counted");

        // A rating of the reader's counts, and another one of the same creature joins it.
        let id = row.id;
        saved.open_mut().creature_mut(id).unwrap().cr = Cr::parse("2");
        saved.set_number_of(&mount, saved.open().number_of(&mount) + 1);
        assert_eq!(saved.open().creatures.len(), 1);
        assert_eq!(saved.open().creatures[0].note(), "CR 2 · 3 × 600 XP");
        assert_eq!(saved.open().creatures[0].printed_note(), "");
        assert_eq!(saved.open().result().uncounted, 0);
    }

    #[test]
    fn rows_stand_by_rating_and_an_own_rating_makes_another_row() {
        let mut saved = Encounters::default();
        let ogre = found("ogre", Some("3"));
        saved.set_number_of(&found("bat", None), 1);
        saved.set_number_of(&ogre, 1);
        saved.add_by_cr(" Falling stairs ", Cr::parse("1/2").unwrap(), 1);
        saved.add_by_cr("", Cr::parse("3").unwrap(), 2);
        assert_eq!(
            names(saved.open()),
            ["ogre", "CR 3", "Falling stairs", "bat"]
        );
        assert_eq!(saved.open().creatures[3].note(), "2 × 800 XP");

        let id = saved.open().creatures[1].id;
        saved.open_mut().creature_mut(id).unwrap().cr = Cr::parse("4");
        assert_eq!(saved.open().creatures[1].printed_note(), "Printed: 3");
        assert_eq!(saved.open().number_of(&ogre), 0);
        saved.set_number_of(&ogre, 1);
        assert_eq!(saved.open().creatures.len(), 5);
        assert_eq!(saved.open().number_of_entry(&ogre.entry), 2);

        // None takes the row away, and its id goes to no other.
        let last = saved.last_id;
        saved.set_number_of(&ogre, 0);
        assert_eq!(saved.open().number_of(&ogre), 0);
        saved.set_number_of(&ogre, 5_000);
        assert_eq!(saved.open().number_of(&ogre), 999);
        assert_eq!(saved.last_id, last + 1);
    }

    #[test]
    fn another_stat_set_brings_its_name_and_rating() {
        let mut saved = Encounters::default();
        let of = |name: &str, cr| Found {
            set: Some(format!("sec-{name}")),
            name: name.into(),
            ..found("air-elemental", Some(cr))
        };
        saved.set_number_of(&of("Large", "5"), 2);
        saved.set_number_of(&of("Huge", "7"), 1);
        assert_eq!(names(saved.open()), ["Huge", "Large"]);
        let id = saved.open().creatures[0].id;
        let row = saved.open_mut().creature_mut(id).unwrap();
        row.cr = Cr::parse("6");
        row.take(of("Elder", "11"));
        assert_eq!(row.note(), "CR 11 · 2 × 12,800 XP");
        assert_eq!(row.printed_note(), "");
        assert_eq!(names(saved.open()), ["Elder", "Huge"]);
    }

    #[test]
    fn a_party_with_several_levels() {
        let mut saved = Encounters::default();
        let encounter = saved.open_mut();
        assert_eq!(encounter.party_text(), "4 at level 1");
        encounter.set_level(5);
        encounter.set_characters(level(4), 2);
        assert_eq!(encounter.party_text(), "2 at level 4, 4 at level 5");
        assert_eq!(encounter.even(), None);
        assert_eq!(encounter.result().apl.unwrap().get(), 6);
        assert_eq!(encounter.breakdown()[1][0].1, "28 ÷ 6, rounded: 5");
        encounter.set_characters(level(20), 1);
        encounter.set_characters(level(19), 98);
        encounter.level_up();
        assert_eq!(
            encounter.party_text(),
            "2 at level 5, 4 at level 6, 99 at level 20"
        );

        // A level without characters keeps its row until the sheet closes.
        encounter.set_characters(level(20), 0);
        encounter.set_characters(level(5), 0);
        assert_eq!(encounter.party().len(), 3);
        assert!(!encounter.is_tidy());
        assert_eq!(encounter.party_text(), "4 at level 6");
        encounter.tidy();
        assert_eq!(encounter.even().unwrap().level.get(), 6);
        encounter.set_characters(level(6), 0);
        let result = encounter.result();
        assert_eq!((result.apl, result.each()), (None, None));
        assert_eq!((result.word(), result.toward()), ("—", String::new()));
        encounter.tidy();
        assert_eq!(encounter.party_text(), "1 at level 6");
    }

    #[test]
    fn a_goal_says_its_distance_before_the_first_creature() {
        let mut saved = Encounters::default();
        assert_eq!(saved.open().result().toward(), "");
        assert_eq!(saved.open().result().spoken(), None);
        saved.open_mut().goal = Some(Budget::Hard);
        assert_eq!(saved.open().result().toward(), "800 to Hard");
        assert_eq!(saved.open().result().short_text(), "0 XP · 800 to Hard");
        // Above every difficulty there is no next one.
        saved.open_mut().goal = None;
        saved.add_by_cr("", Cr::HIGHEST, 1);
        assert_eq!(saved.open().result().toward(), "");
        assert_eq!(saved.open().result().word(), "Beyond epic");
        assert_eq!(saved.open().breakdown()[2][0].1, "9,830,400 XP or more");
    }

    #[test]
    fn a_record_comes_back_as_it_was() {
        let mut saved = example();
        saved.open_mut().goal = Some(Budget::Hard);
        saved.add_by_cr("Pit", Cr::parse("1/3").unwrap(), 1);
        saved.set_number_of(&found("bat", None), 1);
        let text = saved.text();
        assert!(text.contains(r#""goal":"hard""#) && text.contains(r#""cr":"1/3""#));
        assert_eq!(Encounters::parse(&text), Ok(saved.clone()));

        // The format holds several encounters from the start.
        let mut other = saved.open().clone();
        other.id = 90;
        other.creatures.clear();
        saved.encounters.push(other);
        (saved.last_id, saved.open) = (90, 90);
        let two = Encounters::parse(&saved.text()).unwrap();
        assert_eq!(two.encounters.len(), 2);
        assert!(two.open().creatures().is_empty());
    }

    #[test]
    fn a_record_that_the_app_cannot_read_is_refused() {
        let good = example().text();
        assert!(Encounters::parse(&good).is_ok());
        for (from, to) in [
            (r#""version":1"#, r#""version":2"#),
            (r#""open":1"#, r#""open":7"#),
            (r#""last_id":3"#, r#""last_id":2"#),
            (r#""id":3"#, r#""id":2"#),
            (r#""level":8"#, r#""level":21"#),
            (r#""characters":6"#, r#""characters":100"#),
            (r#""number":4"#, r#""number":0"#),
            (r#""cr":"8""#, r#""cr":"31""#),
            (r#""goal":null"#, r#""goal":"deadly""#),
            (r#""name":"""#, r#""name":"","notes":"""#),
        ] {
            assert!(good.contains(from), "{from}");
            let bad = good.replacen(from, to, 1);
            assert!(Encounters::parse(&bad).is_err(), "{to}");
        }
        assert!(Encounters::parse("").is_err());
        let empty = r#"{"version":1,"last_id":0,"open":0,"encounters":[]}"#;
        assert!(Encounters::parse(empty).is_err());
    }

    #[test]
    fn a_creature_with_several_ratings_says_their_range() {
        let ratings = ["11", "1", "3"].map(|cr| Cr::parse(cr).unwrap());
        assert_eq!(range_text(&ratings), "CR 1 to 11");
        assert_eq!(
            range_text(&ratings[..1]),
            format!("CR {}", ratings[0].label())
        );
        assert_eq!(range_text(&[]), "");
    }

    #[test]
    fn several_encounters_have_their_own_creatures_and_the_last_party() {
        let mut saved = example();
        saved.open_mut().goal = Some(Budget::Hard);
        assert_eq!(saved.open().shown_name(), "stone-giant, 4 × gargoyle");
        saved.open_mut().set_name(" Quarry ".into());
        saved.add();
        assert!(saved.open().is_blank());
        assert_eq!(saved.open().shown_name(), "Empty encounter");
        assert_eq!(saved.open().party_text(), "6 at level 8");
        saved.set_number_of(&found("ghoul", Some("1")), 1);
        saved.set_number_of(&found("shadow", Some("3")), 2);
        saved.set_number_of(&found("ogre", Some("3")), 1);
        saved.set_number_of(&found("bat", None), 1);
        assert_eq!(saved.open().shown_name(), "2 × shadow, ogre, 2 more");
        let [first, second] = saved.ids()[..] else {
            panic!("two encounters");
        };
        assert_eq!(saved.get(first).unwrap().creatures().len(), 2);
        saved.choose(first);
        saved.choose(99);
        assert_eq!(saved.open().shown_name(), "Quarry");
        assert_eq!(saved.open().result().list_text(), "CR 10 · 9,600 XP");
        assert_eq!(
            saved.get(second).unwrap().result().list_text(),
            "CR 6 · 2,800 XP"
        );
        assert_eq!(saved.summary().unwrap(), "2 encounters");
        assert_eq!(Encounters::parse(&saved.text()), Ok(saved));
    }

    #[test]
    fn a_copy_changes_nothing_of_its_original() {
        let mut saved = example();
        let first = saved.open().clone();
        saved.duplicate();
        assert_eq!(saved.open().shown_name(), first.shown_name());
        let id = saved.open().order()[0];
        assert!(first.creature(id).is_none());
        saved.open_mut().remove(id);
        saved.open_mut().set_name("Quarry".into());
        saved.duplicate();
        assert_eq!(saved.open().name(), "Quarry copy");
        assert_eq!(saved.get(first.id()), Some(&first));
        assert_eq!(saved.ids().len(), 3);
        assert_eq!(Encounters::parse(&saved.text()), Ok(saved));
    }

    #[test]
    fn a_removed_encounter_opens_its_neighbor_and_the_last_one_leaves_its_party() {
        let mut saved = example();
        saved.add();
        saved.add();
        let ids = saved.ids();
        saved.choose(ids[1]);
        saved.remove_open();
        assert_eq!(saved.open().id(), ids[2]);
        saved.remove_open();
        assert_eq!(saved.open().id(), ids[0]);
        saved.remove_open();
        assert_eq!(saved.ids().len(), 1);
        assert!(!ids.contains(&saved.open().id()));
        assert!(saved.open().is_blank());
        assert_eq!(saved.open().party_text(), "6 at level 8");
        assert_eq!(Encounters::parse(&saved.text()), Ok(saved));
    }

    #[test]
    fn an_encounter_as_text() {
        let mut saved = example();
        assert_eq!(
            saved.open().copy_text(),
            "Challenging, CR 10, 9,600 XP (1,600 each)\n6 at level 8, APL 9\n\
             1 × stone-giant, CR 8, 4,800 XP\n4 × gargoyle, CR 4, 4,800 XP"
        );
        saved.open_mut().set_name("Quarry".into());
        saved.add_by_cr("", Cr::parse("1/2").unwrap(), 2);
        saved.set_number_of(&found("bat", None), 3);
        let text = saved.open().copy_text();
        let lines: Vec<_> = text.lines().collect();
        assert_eq!(
            lines[..2],
            [
                "Quarry",
                "Challenging, CR 10, 10,000 XP (1,666 each), 3 not counted"
            ]
        );
        assert_eq!(lines[5..], ["2 × CR 1/2, 400 XP", "3 × bat, not counted"]);
        let mut saved = Encounters::default();
        saved.set_number_of(&found("bat", None), 1);
        assert_eq!(
            saved.open().copy_text(),
            "0 XP, 1 not counted\n4 at level 1, APL 1\n1 × bat, not counted"
        );
    }

    #[test]
    fn a_goal_says_how_many_of_a_rating_fit() {
        let mut saved = Encounters::default();
        let cr = |text| Cr::parse(text).unwrap();
        saved.open_mut().set_level(7);
        assert_eq!(saved.open().result().room(), None);
        assert_eq!(saved.open().result().fit(cr("7")), "3,200 XP");
        saved.open_mut().goal = Some(Budget::Hard);
        assert_eq!(saved.open().result().room(), Some(cr("9")));
        assert_eq!(saved.open().result().fit(cr("9")), "6,400 XP · fits 1×");
        saved.set_number_of(&found("spectre", Some("7")), 1);
        saved.set_number_of(&found("ghoul", Some("1")), 4);
        let result = saved.open().result();
        assert_eq!(result.room(), Some(cr("5")));
        assert_eq!(result.fit(cr("1")), "400 XP · fits 4×");
        assert_eq!(result.fit(cr("5")), "1,600 XP · fits 1×");
        assert_eq!(result.fit(cr("7")), "3,200 XP · 1,600 over");
        saved.set_number_of(&found("spectre", Some("7")), 3);
        let result = saved.open().result();
        assert_eq!(result.room(), None);
        assert_eq!(result.fit(cr("1")), "400 XP · 5,200 over");
    }
}
