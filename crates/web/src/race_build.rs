//! A race with alternate racial traits (#1104): which of them fit together, and what the race is
//! with them. The relations come from the corpus (`race-facts.json`); nothing here reads what an
//! alternate trait replaces from its text.
//!
//! The race starts as its page prints it. A choice takes away what the standard traits that it
//! replaces say, and then gives what it states. So a race without a choice is the printed race, and
//! a sense that a replaced trait gave is gone before a shorter one arrives: a duergar with
//! Daysighted sees 60 feet, not 120. When two of the traits that stay give a sense, the longer
//! range counts.

use crate::race_sections::Printed;
use crate::race_summary::{self, ABILITIES, RaceSummary, Scores};
use cast_iron_schema::EntryId;
use cast_iron_schema::headings::slugify;
use cast_iron_schema::race::{
    ABILITIES as ABILITY_NAMES, ABILITY_SCORES_KEY, RaceAlternate, RaceRecord, RaceValues,
    SPEED_NAMES, Sense,
};

/// An alternate trait of the race.
#[derive(Debug, Clone, PartialEq)]
pub struct Alternate {
    /// What a saved choice and a link hold: the id of the entry, or the slug of the title for a
    /// trait that stands only in the text of the race.
    pub id: String,
    pub entry: Option<EntryId>,
    pub title: String,
    /// The printed traits that the race loses, by their place.
    pub replaces: Vec<usize>,
    /// The printed traits that stay, changed in part.
    pub changes: Vec<usize>,
    pub note: Option<String>,
    requires: Vec<Sense>,
    gives: RaceValues,
    /// Traits of other races that come with it.
    pub brings: Vec<EntryId>,
}

impl Alternate {
    fn touches(&self) -> impl Iterator<Item = usize> + '_ {
        self.replaces.iter().chain(&self.changes).copied()
    }

    /// Where its text stands: at the first trait that it replaces, else at the first that it
    /// changes.
    fn home(&self) -> Option<usize> {
        let first = |places: &[usize]| places.iter().min().copied();
        first(&self.replaces).or_else(|| first(&self.changes))
    }

    /// Whether the corpus states no trait that it takes the place of: only its text can say so.
    pub fn is_unstated(&self) -> bool {
        self.replaces.is_empty() && self.changes.is_empty()
    }

    /// The part of a trait that is all it replaces: `invisibility`.
    fn only_part(&self) -> Option<&str> {
        let note = self.note.as_deref()?;
        Some(note.strip_prefix("Replaces only ")?.trim_end_matches('.'))
    }
}

/// Whether a trait can join the ones that are chosen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Fit {
    Fits,
    /// It fits when these go, by their place in the race's alternate traits.
    InPlaceOf(Vec<usize>),
    /// The race never has this sense for it.
    Needs(String),
}

/// Why a saved choice does not count.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Left {
    /// It cannot stand with this one, which was chosen before it.
    Clash(usize),
    /// The race does not have the sense that it needs.
    Needs(String),
}

/// What the choices do to a printed trait.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Place {
    pub replaced: bool,
    /// The choices that replace or change it.
    pub by: Vec<usize>,
    /// The choices whose text stands here.
    pub here: Vec<usize>,
}

/// A name in the last line of the card.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Named {
    Standard(usize),
    Chosen(usize),
}

/// The race with the choices.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Built {
    pub summary: RaceSummary,
    /// What the ability scores do not say in numbers.
    pub score_notes: Vec<String>,
    pub names: Vec<Named>,
    /// One for each printed trait.
    pub places: Vec<Place>,
    /// The choices that take no stated trait's place. They stand after the last one.
    pub at_end: Vec<usize>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Race {
    pub printed: Vec<Printed>,
    summary: RaceSummary,
    kind: (Option<String>, Vec<String>),
    pub alternates: Vec<Alternate>,
}

/// A title as the traits are compared by it: `Change Shape (Su)` is `change shape`.
fn plain(title: &str) -> String {
    let name = title.split(" (").next().unwrap_or(title);
    name.trim().to_lowercase()
}

/// The printed trait that a fact names.
fn printed_at(
    printed: &[Printed],
    key: &str,
    title: &str,
    entry: Option<&EntryId>,
) -> Option<usize> {
    let by_entry = || {
        let entry = entry?;
        printed
            .iter()
            .position(|item| item.entry.as_ref() == Some(entry))
    };
    let title = plain(title);
    let by_title = || printed.iter().position(|item| plain(&item.name) == title);
    let by_scores = || {
        (key == ABILITY_SCORES_KEY)
            .then(|| {
                printed
                    .iter()
                    .position(|item| item.name == "Ability Scores")
            })
            .flatten()
    };
    by_entry().or_else(by_title).or_else(by_scores)
}

fn alternate(fact: &RaceAlternate, places: &[(&str, Option<usize>)]) -> Option<Alternate> {
    let read = |keys: &[String]| -> Option<Vec<usize>> {
        keys.iter()
            .map(|key| places.iter().find(|(known, _)| known == key)?.1)
            .collect()
    };
    let gives = fact.gives.clone().unwrap_or_default();
    Some(Alternate {
        id: match &fact.entry {
            Some(entry) => entry.to_string(),
            None => slugify(&fact.title),
        },
        entry: fact.entry.clone(),
        title: fact.title.clone(),
        replaces: read(&fact.replaces)?,
        changes: read(&fact.changes)?,
        note: fact.note.clone(),
        requires: fact.requires.clone(),
        gives: gives.values,
        brings: gives.traits,
    })
}

fn differ<T: PartialEq>(a: &Option<T>, b: &Option<T>) -> bool {
    matches!((a, b), (Some(a), Some(b)) if a != b)
}

fn differ_lists(a: &[String], b: &[String]) -> bool {
    !a.is_empty() && !b.is_empty() && a != b
}

/// Whether both state a value of which the race can have only one, and not the same one.
fn values_differ(a: &RaceValues, b: &RaceValues) -> bool {
    differ(&a.ability_modifiers, &b.ability_modifiers)
        || differ(&a.ability_choice, &b.ability_choice)
        || differ(&a.size, &b.size)
        || differ(&a.creature_type, &b.creature_type)
        || differ(&a.fly_maneuverability, &b.fly_maneuverability)
        || a.speeds
            .values()
            .iter()
            .zip(&b.speeds.values())
            .any(|(a, b)| differ(a, b))
        || differ_lists(&a.subtypes, &b.subtypes)
        || differ_lists(&a.languages, &b.languages)
        || differ_lists(&a.bonus_languages, &b.bonus_languages)
        || (a.bonus_languages_any && !b.bonus_languages.is_empty())
        || (b.bonus_languages_any && !a.bonus_languages.is_empty())
}

/// `darkvision 60 ft.`, `scent`.
fn sense_text(sense: &Sense) -> String {
    match sense.range {
        Some(range) => format!("{} {range} ft.", sense.sense),
        None => sense.sense.clone(),
    }
}

/// The way back of [`sense_text`].
fn sense_of(text: &str) -> Sense {
    let ranged = text.strip_suffix(" ft.").and_then(|text| {
        let (sense, range) = text.rsplit_once(' ')?;
        Some((sense, range.parse().ok()?))
    });
    match ranged {
        Some((sense, range)) => Sense {
            sense: sense.to_string(),
            range: Some(range),
        },
        None => Sense {
            sense: text.to_string(),
            range: None,
        },
    }
}

/// Adds a sense. Of two with one name the longer range counts, and a sense without a range has the
/// printed one of its rule.
fn see(senses: &mut Vec<Sense>, new: &Sense) {
    match senses.iter_mut().find(|sense| sense.sense == new.sense) {
        Some(known)
            if known.range.is_some() && new.range.is_none_or(|new| Some(new) > known.range) =>
        {
            known.range = new.range;
        }
        Some(_) => {}
        None => senses.push(new.clone()),
    }
}

/// Puts a speed in the place of the one of its kind: `30 ft.`, `fly 40 ft. (poor)`.
fn move_at(speeds: &mut Vec<String>, name: &str, feet: Option<u16>, grade: Option<&str>) {
    let is_kind = |text: &str| match name {
        "land" => text.starts_with(|c: char| c.is_ascii_digit()),
        _ => text.starts_with(name),
    };
    let at = speeds.iter().position(|text| is_kind(text));
    let known = at.map(|at| speeds[at].clone()).unwrap_or_default();
    let feet = match feet {
        Some(feet) => format!("{feet} ft."),
        None => match known.find(" ft.") {
            Some(end) => known[..end + " ft.".len()]
                .trim_start_matches(|c: char| !c.is_ascii_digit())
                .to_string(),
            None => return,
        },
    };
    let grade = match grade {
        Some(grade) => format!(" ({grade})"),
        None => known
            .find(" (")
            .map(|at| known[at..].to_string())
            .unwrap_or_default(),
    };
    let text = match name {
        "land" => feet,
        _ => format!("{name} {feet}{grade}"),
    };
    match (at, name) {
        (Some(at), _) => speeds[at] = text,
        (None, "land") => speeds.insert(0, text),
        (None, _) => speeds.push(text),
    }
}

/// `Strength, Dexterity, or Wisdom`.
fn one_of(names: &[String]) -> String {
    let mut names: Vec<String> = names
        .iter()
        .map(|name| {
            let mut chars = name.chars();
            let first = chars.next().map(|c| c.to_ascii_uppercase());
            first.into_iter().chain(chars).collect()
        })
        .collect();
    if names.len() == ABILITY_NAMES.len() || names.is_empty() {
        return "one ability score".to_string();
    }
    if let (true, Some(last)) = (names.len() > 1, names.last_mut()) {
        *last = format!("or {last}");
    }
    names.join(if names.len() > 2 { ", " } else { " " })
}

impl Race {
    /// The race of a page, with the traits as the page prints them. `None` when it has nothing to
    /// choose, when nobody has checked its relations against the books, or when a relation names a
    /// trait that the page does not print: such a race keeps its page without a cart.
    pub fn read(record: &RaceRecord, printed: &[Printed]) -> Option<Self> {
        if !record.relations_checked || record.alternates.is_empty() {
            return None;
        }
        let places: Vec<(&str, Option<usize>)> = record
            .traits
            .iter()
            .map(|fact| {
                let at = printed_at(printed, &fact.key, &fact.title, fact.entry.as_ref());
                (fact.key.as_str(), at)
            })
            .collect();
        Some(Self {
            printed: printed.to_vec(),
            summary: race_summary::read(printed),
            kind: (
                record.values.creature_type.clone(),
                record.values.subtypes.clone(),
            ),
            alternates: record
                .alternates
                .iter()
                .map(|fact| alternate(fact, &places))
                .collect::<Option<_>>()?,
        })
    }

    pub fn find(&self, id: &str) -> Option<usize> {
        self.alternates.iter().position(|item| item.id == id)
    }

    /// The alternate traits that replace or change a printed trait.
    pub fn alternates_of(&self, at: usize) -> impl Iterator<Item = usize> + '_ {
        (0..self.alternates.len())
            .filter(move |&n| self.alternates[n].touches().any(|place| place == at))
    }

    /// Whether the two cannot stand together. A standard trait can be traded once, so two that
    /// replace or change the same one clash, unless each names another part of it.
    fn clash(&self, a: usize, b: usize) -> bool {
        let (a, b) = (&self.alternates[a], &self.alternates[b]);
        let share = a
            .touches()
            .any(|place| b.touches().any(|other| other == place));
        let apart = differ(&a.only_part(), &b.only_part());
        (share && !apart) || values_differ(&a.gives, &b.gives)
    }

    /// The senses of the race with these choices. `but` gives nothing: a trait cannot meet its own
    /// condition.
    fn senses(&self, picks: &[usize], but: Option<usize>) -> Vec<Sense> {
        let mut senses = Vec::new();
        for (at, item) in self.printed.iter().enumerate() {
            if !self.is_replaced(picks, at) {
                for sense in race_summary::senses(item) {
                    see(&mut senses, &sense_of(&sense));
                }
            }
        }
        for &pick in picks.iter().filter(|&&pick| Some(pick) != but) {
            for sense in &self.alternates[pick].gives.senses {
                see(&mut senses, sense);
            }
        }
        senses
    }

    fn is_replaced(&self, picks: &[usize], at: usize) -> bool {
        picks
            .iter()
            .any(|&pick| self.alternates[pick].replaces.contains(&at))
    }

    /// The first sense that a choice needs and the race with these choices lacks.
    fn lacks(&self, picks: &[usize], pick: usize) -> Option<String> {
        let requires = &self.alternates[pick].requires;
        if requires.is_empty() {
            return None;
        }
        let has = self.senses(picks, Some(pick));
        let met = |need: &Sense| {
            has.iter().any(|sense| {
                sense.sense == need.sense && (need.range.is_none() || sense.range >= need.range)
            })
        };
        let missing = requires.iter().find(|need| !met(need))?;
        Some(sense_text(missing))
    }

    /// The saved choices that count, in their order, and the ones that do not with the reason. A
    /// library that changed what fits can make a saved set clash; the first choice then stands.
    pub fn settle(&self, saved: &[usize]) -> (Vec<usize>, Vec<(usize, Left)>) {
        let mut picks: Vec<usize> = Vec::new();
        let mut left = Vec::new();
        for &pick in saved {
            if picks.contains(&pick) {
                continue;
            }
            match picks.iter().find(|&&other| self.clash(pick, other)) {
                Some(&other) => left.push((pick, Left::Clash(other))),
                None => picks.push(pick),
            }
        }
        while let Some((at, need)) = self.first_unmet(&picks) {
            left.push((picks.remove(at), Left::Needs(need)));
        }
        (picks, left)
    }

    fn first_unmet(&self, picks: &[usize]) -> Option<(usize, String)> {
        let unmet = |at: usize| Some((at, self.lacks(picks, picks[at])?));
        (0..picks.len()).find_map(unmet)
    }

    /// Whether `new` can join `picks`, which fit together.
    pub fn fit(&self, new: usize, picks: &[usize]) -> Fit {
        let mut out: Vec<usize> = Vec::new();
        let mut stay = Vec::new();
        for &pick in picks {
            match self.clash(new, pick) {
                true => out.push(pick),
                false => stay.push(pick),
            }
        }
        let with = |stay: &[usize]| {
            let mut all = stay.to_vec();
            all.push(new);
            all
        };
        // The choices that took away what it needs go too.
        if self.lacks(&with(&stay), new).is_some() {
            if let Some(need) = self.lacks(&[new], new) {
                return Fit::Needs(need);
            }
            let blocks = |pick: usize| self.lacks(&[pick, new], new).is_some();
            out.extend(stay.iter().copied().filter(|&pick| blocks(pick)));
            stay.retain(|&pick| !blocks(pick));
        }
        // And the ones that would lose what they need.
        while let Some((at, _)) = self.first_unmet(&with(&stay)) {
            if at == stay.len() {
                return Fit::Needs(self.lacks(&with(&stay), new).unwrap_or_default());
            }
            out.push(stay.remove(at));
        }
        if out.is_empty() {
            return Fit::Fits;
        }
        let order = |pick: &usize| picks.iter().position(|known| known == pick);
        cast_iron_sort::sort_by_key(&mut out, order);
        Fit::InPlaceOf(out)
    }

    /// The race with these choices, which fit together.
    pub fn build(&self, picks: &[usize]) -> Built {
        let places: Vec<Place> = (0..self.printed.len())
            .map(|at| {
                let holds = |list: &[usize]| list.contains(&at);
                let of = |test: &dyn Fn(&Alternate) -> bool| {
                    let chosen = picks.iter().copied();
                    chosen
                        .filter(|&pick| test(&self.alternates[pick]))
                        .collect()
                };
                Place {
                    replaced: self.is_replaced(picks, at),
                    by: of(&|item| holds(&item.replaces) || holds(&item.changes)),
                    here: of(&|item| item.home() == Some(at)),
                }
            })
            .collect();
        let at_end: Vec<usize> = picks
            .iter()
            .copied()
            .filter(|&pick| self.alternates[pick].is_unstated())
            .collect();
        let mut names = Vec::new();
        for (at, place) in places.iter().enumerate() {
            if !place.replaced && self.summary.others.contains(&at) {
                names.push(Named::Standard(at));
            }
            names.extend(place.here.iter().copied().map(Named::Chosen));
        }
        names.extend(at_end.iter().copied().map(Named::Chosen));
        let mut built = Built {
            summary: self.summary.clone(),
            score_notes: Vec::new(),
            names,
            places,
            at_end,
        };
        if !picks.is_empty() {
            self.revalue(picks, &mut built);
        }
        built
    }

    fn revalue(&self, picks: &[usize], built: &mut Built) {
        let summary = &mut built.summary;
        let chosen = || picks.iter().map(|&pick| &self.alternates[pick]);
        summary.vision = self.senses(picks, None).iter().map(sense_text).collect();
        self.revalue_speeds(picks, summary);
        for item in chosen() {
            let gives = &item.gives;
            if let Some(size) = &gives.size {
                let mut chars = size.chars();
                let first = chars.next().map(|c| c.to_ascii_uppercase());
                summary.size = Some(first.into_iter().chain(chars).collect());
            }
            if gives.creature_type.is_some() || !gives.subtypes.is_empty() {
                let kind = gives.creature_type.as_ref().or(self.kind.0.as_ref());
                let subtypes = match gives.subtypes.is_empty() {
                    true => &self.kind.1,
                    false => &gives.subtypes,
                };
                summary.kind = kind.map(|kind| match subtypes.is_empty() {
                    true => kind.clone(),
                    false => format!("{kind} ({})", subtypes.join(", ")),
                });
            }
        }
        // The languages. A new list of the spoken ones alone keeps the printed bonus languages when
        // the trait stays, and the race has none when the trait is replaced.
        let is_languages = |item: &Printed| item.name == "Languages";
        let gone = self
            .printed
            .iter()
            .position(is_languages)
            .is_some_and(|at| self.is_replaced(picks, at));
        let spoken = chosen().find(|item| !item.gives.languages.is_empty());
        if gone {
            match spoken {
                Some(_) => summary.bonus_languages = None,
                None => summary.languages = Some("none".to_string()),
            }
        }
        if let Some(item) = spoken {
            summary.languages = Some(item.gives.languages.join(", "));
        }
        for item in chosen() {
            if !item.gives.bonus_languages.is_empty() {
                summary.bonus_languages = Some(item.gives.bonus_languages.join(", "));
            } else if item.gives.bonus_languages_any {
                summary.bonus_languages = Some("any".to_string());
            }
        }
        self.revalue_scores(picks, built);
    }

    fn revalue_speeds(&self, picks: &[usize], summary: &mut RaceSummary) {
        // A race keeps its speed on land until a choice states another one.
        let kept: Vec<Printed> = self
            .printed
            .iter()
            .enumerate()
            .filter(|(at, item)| !self.is_replaced(picks, *at) || race_summary::moves_on_land(item))
            .map(|(_, item)| item.clone())
            .collect();
        summary.speed = race_summary::read(&kept).speed;
        for &pick in picks {
            let gives = &self.alternates[pick].gives;
            let grade = gives.fly_maneuverability.as_deref();
            for (name, feet) in SPEED_NAMES.into_iter().zip(gives.speeds.values()) {
                let grade = grade.filter(|_| name == "fly");
                if feet.is_some() || grade.is_some() {
                    move_at(&mut summary.speed, name, feet, grade);
                }
            }
        }
    }

    fn revalue_scores(&self, picks: &[usize], built: &mut Built) {
        let scores_at = self.printed.iter().position(|item| {
            race_summary::read(std::slice::from_ref(item))
                .scores
                .is_some()
        });
        for &pick in picks {
            let item = &self.alternates[pick];
            let gives = &item.gives;
            let touches = scores_at.is_some_and(|at| item.touches().any(|place| place == at));
            let choice = gives
                .ability_choice
                .map(|value| format!("+{value} to {}", one_of(&gives.ability_choice_from)));
            let mut notes: Vec<String> = Vec::new();
            match (&gives.ability_modifiers, touches) {
                (Some(scores), _) => {
                    let mut values = [0; ABILITIES.len()];
                    for (value, given) in values.iter_mut().zip(scores.values()) {
                        *value = given.unwrap_or(0);
                    }
                    built.summary.scores = Some(Scores::Fixed(values));
                    notes.extend(choice);
                    notes.extend(gives.ability_note.clone());
                    notes.extend(item.note.clone().filter(|_| touches));
                }
                (None, true) => {
                    let words = choice
                        .or_else(|| item.note.clone())
                        .unwrap_or_else(|| format!("See {}", item.title));
                    built.summary.scores = Some(Scores::Choice(words));
                }
                (None, false) => {}
            }
            built.score_notes.extend(notes);
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::race_sections::{Layout, Listed, ListedTrait, lay_out};
    use crate::race_summary::tests::library;
    use cast_iron_schema::race::{
        RACE_FACTS_FILE, RaceFactsIndex, RaceGives, RaceTraitFact, Speeds,
    };

    fn printed(name: &str, text: &str) -> Printed {
        Printed {
            anchor: format!("trait-{}", slugify(name)),
            name: name.to_string(),
            text: text.to_string(),
            entry: None,
        }
    }

    fn sense(name: &str, range: Option<u16>) -> Sense {
        Sense {
            sense: name.to_string(),
            range,
        }
    }

    fn gives(values: RaceValues) -> Option<RaceGives> {
        Some(RaceGives {
            values,
            traits: Vec::new(),
        })
    }

    fn keys(names: &[&str]) -> Vec<String> {
        names.iter().map(ToString::to_string).collect()
    }

    /// An elf with the traits that the rules turn on.
    fn elf() -> RaceRecord {
        let see = |name: &str, range| RaceValues {
            senses: vec![sense(name, range)],
            ..Default::default()
        };
        let of = |title: &str, replaces: &[&str], given: Option<RaceGives>| RaceAlternate {
            title: title.to_string(),
            replaces: keys(replaces),
            gives: given,
            ..Default::default()
        };
        RaceRecord {
            relations_checked: true,
            values: RaceValues {
                creature_type: Some("humanoid".to_string()),
                subtypes: keys(&["elf"]),
                ..Default::default()
            },
            traits: [
                "Ability Scores",
                "Normal Speed",
                "Low-Light Vision",
                "Keen Senses",
                "Weapon Familiarity",
                "Languages",
            ]
            .iter()
            .map(|title| RaceTraitFact {
                key: slugify(title),
                title: title.to_string(),
                entry: None,
                anchor: None,
            })
            .collect(),
            alternates: vec![
                RaceAlternate {
                    requires: vec![sense("low-light vision", None)],
                    ..of(
                        "Blended View",
                        &["keen-senses"],
                        gives(see("darkvision", Some(60))),
                    )
                },
                of(
                    "Darkvision",
                    &["low-light-vision"],
                    gives(see("darkvision", Some(60))),
                ),
                of(
                    "Long-Limbed",
                    &["weapon-familiarity"],
                    gives(RaceValues {
                        speeds: Speeds {
                            land: Some(35),
                            ..Default::default()
                        },
                        ..Default::default()
                    }),
                ),
                of("Arcane Focus", &["weapon-familiarity"], None),
                RaceAlternate {
                    note: Some("The book names no trait that it replaces.".to_string()),
                    ..of("Dragon Magic", &[], None)
                },
                of("Human-Raised", &["keen-senses", "weapon-familiarity"], None),
                of(
                    "Tongue of the Sea",
                    &["languages"],
                    gives(RaceValues {
                        languages: keys(&["Azlanti", "Elven"]),
                        ..Default::default()
                    }),
                ),
            ],
            ..Default::default()
        }
    }

    fn elf_traits() -> Vec<Printed> {
        vec![
            printed(
                "Ability Scores",
                "+2 Dexterity, -2 Constitution: Elves are nimble.",
            ),
            printed("Normal Speed", "Elves have a base speed of 30 feet."),
            printed(
                "Low-Light Vision",
                "Elves can see twice as far as humans in conditions of dim light.",
            ),
            printed(
                "Keen Senses",
                "Elves receive a +2 racial bonus on Perception checks.",
            ),
            printed("Weapon Familiarity", "Elves are proficient with longbows."),
            printed(
                "Languages",
                "Elves begin play speaking Common and Elven. Elves with high Intelligence scores can choose from the following: Celestial, and Orc.",
            ),
        ]
    }

    const VIEW: usize = 0;
    const DARK: usize = 1;
    const LONG: usize = 2;
    const FOCUS: usize = 3;
    const MAGIC: usize = 4;
    const RAISED: usize = 5;
    const TONGUE: usize = 6;

    #[test]
    fn a_race_without_a_choice_is_the_printed_race() {
        let race = Race::read(&elf(), &elf_traits()).unwrap();
        let built = race.build(&[]);
        assert_eq!(built.summary, race_summary::read(&elf_traits()));
        assert_eq!(built.names, [Named::Standard(3), Named::Standard(4)]);
        assert!(built.places.iter().all(|place| *place == Place::default()));
    }

    #[test]
    fn a_choice_changes_what_it_replaces_and_nothing_else() {
        let race = Race::read(&elf(), &elf_traits()).unwrap();
        let built = race.build(&[DARK, LONG]);
        assert_eq!(built.summary.vision, ["darkvision 60 ft."]);
        assert_eq!(built.summary.speed, ["35 ft."]);
        assert_eq!(built.summary.languages.as_deref(), Some("Common, Elven"));
        assert_eq!(
            built.names,
            [Named::Chosen(DARK), Named::Standard(3), Named::Chosen(LONG)]
        );
        assert!(built.places[2].replaced && built.places[2].here == [DARK]);
        // A trait of two stands at the first and is named at the other.
        let built = race.build(&[RAISED]);
        assert_eq!(
            (&built.places[3].here, &built.places[4].here),
            (&vec![RAISED], &vec![])
        );
        assert_eq!(built.places[4].by, [RAISED]);
        // A race that trades its languages has no bonus languages left unless the trait names some.
        let built = race.build(&[TONGUE]);
        assert_eq!(built.summary.languages.as_deref(), Some("Azlanti, Elven"));
        assert_eq!(built.summary.bonus_languages, None);
    }

    #[test]
    fn a_trait_takes_the_place_of_those_it_cannot_stand_with() {
        let race = Race::read(&elf(), &elf_traits()).unwrap();
        assert_eq!(race.fit(LONG, &[DARK]), Fit::Fits);
        assert_eq!(race.fit(LONG, &[DARK, FOCUS]), Fit::InPlaceOf(vec![FOCUS]));
        assert_eq!(
            race.fit(RAISED, &[FOCUS, VIEW]),
            Fit::InPlaceOf(vec![FOCUS, VIEW])
        );
        // The text alone says what it replaces: it goes with everything.
        assert_eq!(race.fit(MAGIC, &[DARK, FOCUS]), Fit::Fits);
        assert_eq!(race.build(&[MAGIC]).at_end, [MAGIC]);
    }

    #[test]
    fn a_needed_sense_counts_in_both_directions() {
        let race = Race::read(&elf(), &elf_traits()).unwrap();
        assert_eq!(race.fit(VIEW, &[]), Fit::Fits);
        assert_eq!(race.fit(VIEW, &[DARK]), Fit::InPlaceOf(vec![DARK]));
        assert_eq!(race.fit(DARK, &[FOCUS, VIEW]), Fit::InPlaceOf(vec![VIEW]));
        let mut blind = elf_traits();
        blind[2].text = "Elves see.".to_string();
        let race = Race::read(&elf(), &blind).unwrap();
        assert_eq!(
            race.fit(VIEW, &[]),
            Fit::Needs("low-light vision".to_string())
        );
    }

    #[test]
    fn a_saved_set_that_stopped_fitting_keeps_its_first_choice() {
        let race = Race::read(&elf(), &elf_traits()).unwrap();
        assert_eq!(
            race.settle(&[LONG, FOCUS, VIEW, DARK]),
            (
                vec![LONG, DARK],
                vec![
                    (FOCUS, Left::Clash(LONG)),
                    (VIEW, Left::Needs("low-light vision".to_string()))
                ]
            )
        );
    }

    #[test]
    fn a_replaced_sense_goes_before_the_longer_range_counts() {
        let mut record = elf();
        record.alternates[LONG].gives = gives(RaceValues {
            senses: vec![sense("darkvision", Some(60))],
            ..Default::default()
        });
        let mut traits = elf_traits();
        traits[2].text = "Duergar can see in the dark up to 120 feet.".to_string();
        let race = Race::read(&record, &traits).unwrap();
        assert_eq!(race.build(&[DARK]).summary.vision, ["darkvision 60 ft."]);
        // The trait that gives 120 feet stays, so 120 counts.
        assert_eq!(race.build(&[LONG]).summary.vision, ["darkvision 120 ft."]);
    }

    #[test]
    fn a_race_that_is_not_all_stated_has_no_cart() {
        let mut record = elf();
        record.relations_checked = false;
        assert!(Race::read(&record, &elf_traits()).is_none());
        assert!(Race::read(&elf(), &elf_traits()[..4]).is_none());
        let bare = RaceRecord {
            alternates: Vec::new(),
            ..elf()
        };
        assert!(Race::read(&bare, &elf_traits()).is_none());
    }

    /// The facts of the compiled library, when this checkout has one.
    fn facts() -> Option<RaceFactsIndex> {
        let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../../generated/content");
        let versions = std::fs::read_dir(root).into_iter().flatten().flatten();
        let bytes = versions
            .filter_map(|version| std::fs::read(version.path().join(RACE_FACTS_FILE)).ok())
            .next()?;
        Some(serde_json::from_slice(&bytes).unwrap())
    }

    /// The page of each race of the library.
    pub(crate) fn pages() -> Vec<(cast_iron_schema::RuleEntry, Layout)> {
        let traits = library("racial_trait-");
        library("race-")
            .into_iter()
            .map(|race| {
                let found = crate::views::race_traits::listed_traits(&race.body, |id| {
                    id.as_str().starts_with("ref/racial-trait/")
                });
                let listed = found.map(|(at, links)| Listed {
                    at,
                    traits: links
                        .into_iter()
                        .map(|(id, name)| ListedTrait {
                            body: traits
                                .iter()
                                .find(|entry| entry.id == id)
                                .map(|entry| entry.body.clone())
                                .unwrap_or_default(),
                            id,
                            name,
                        })
                        .collect(),
                });
                let layout = lay_out(&race.body, listed.as_ref());
                (race, layout)
            })
            .collect()
    }

    /// Nothing in the built race contradicts another part of it.
    fn check(race: &Race, picks: &[usize], what: &str) {
        let (kept, left) = race.settle(picks);
        assert!(kept == picks && left.is_empty(), "{what}: {left:?}");
        let built = race.build(picks);
        for (at, place) in built.places.iter().enumerate() {
            // A standard trait is traded once, or in parts that have a name.
            let parts: Vec<_> = place
                .by
                .iter()
                .map(|&pick| race.alternates[pick].only_part())
                .collect();
            assert!(
                place.by.len() < 2 || parts.iter().all(Option::is_some),
                "{what}: {}",
                race.printed[at].name
            );
            // It is named or its replacement is, not both.
            assert!(
                !place.replaced || !built.names.contains(&Named::Standard(at)),
                "{what}"
            );
        }
        for &pick in picks {
            let item = &race.alternates[pick];
            assert_eq!(
                built
                    .names
                    .iter()
                    .filter(|name| **name == Named::Chosen(pick))
                    .count(),
                1,
                "{what}: {}",
                item.title
            );
            let stands = built.places.iter().flat_map(|place| &place.here);
            let stands = stands.chain(&built.at_end).filter(|at| **at == pick);
            assert_eq!(stands.count(), 1, "{what}: {}", item.title);
            // What it gives is what the race has.
            for (name, feet) in SPEED_NAMES.into_iter().zip(item.gives.speeds.values()) {
                let Some(feet) = feet else { continue };
                let text = match name {
                    "land" => format!("{feet} ft."),
                    _ => format!("{name} {feet} ft."),
                };
                let speeds = &built.summary.speed;
                assert!(
                    speeds.iter().any(|speed| speed.starts_with(&text)),
                    "{what}: {speeds:?}"
                );
            }
            for given in &item.gives.senses {
                let has = race.senses(picks, None);
                assert!(
                    has.iter()
                        .any(|sense| sense.sense == given.sense && sense.range >= given.range),
                    "{what}: {has:?}"
                );
            }
        }
        // One value of each kind.
        let once = |list: &[String]| {
            let kinds: Vec<_> = list
                .iter()
                .map(|text| {
                    text.trim_end_matches(|c: char| c != ' ')
                        .split(char::is_numeric)
                        .next()
                        .map(str::trim)
                        .map(str::to_string)
                })
                .collect();
            kinds
                .iter()
                .enumerate()
                .all(|(at, kind)| !kinds[..at].contains(kind))
        };
        assert!(
            once(&built.summary.speed),
            "{what}: {:?}",
            built.summary.speed
        );
        assert!(
            once(&built.summary.vision),
            "{what}: {:?}",
            built.summary.vision
        );
        // A sense that only replaced traits state is gone.
        for sense in race.senses(picks, None) {
            let kept = race.printed.iter().enumerate().any(|(at, item)| {
                !built.places[at].replaced
                    && race_summary::senses(item)
                        .iter()
                        .any(|text| *text == sense_text(&sense))
            });
            let given = picks
                .iter()
                .any(|&pick| race.alternates[pick].gives.senses.contains(&sense));
            assert!(kept || given, "{what}: {sense:?}");
        }
        assert!(
            !built.summary.speed.is_empty() || race.summary.speed.is_empty(),
            "{what}"
        );
        assert_eq!(built.summary.size, race.summary.size, "{what}");
    }

    /// Every race with every one of its alternate traits, alone, in each pair, and in a chain that
    /// adds each to what the ones before it left. `--nocapture` prints the races without a cart and
    /// the card of each choice.
    #[test]
    fn every_race_and_alternate_trait_of_the_library() {
        let Some(facts) = facts() else {
            return;
        };
        let (mut carts, mut alternates) = (0, 0);
        for (entry, layout) in pages() {
            let record = facts
                .of(&entry.id)
                .unwrap_or_else(|| panic!("{}", entry.id));
            let Some(race) = Race::read(record, &layout.traits) else {
                println!(
                    "no cart: {}, {} alternates",
                    entry.id,
                    record.alternates.len()
                );
                assert!(record.alternates.is_empty(), "{}", entry.id);
                continue;
            };
            carts += 1;
            alternates += race.alternates.len();
            let printed = race_summary::read(&layout.traits);
            let plain = race.build(&[]);
            assert_eq!(plain.summary, printed, "{}", entry.id);
            let standard: Vec<_> = printed
                .others
                .iter()
                .copied()
                .map(Named::Standard)
                .collect();
            assert_eq!(plain.names, standard, "{}", entry.id);
            assert!(plain.score_notes.is_empty() && plain.at_end.is_empty());
            let mut chain = Vec::new();
            for (at, item) in race.alternates.iter().enumerate() {
                let what = format!("{} with {}", entry.id, item.title);
                assert_eq!(
                    race.find(&item.id),
                    Some(at),
                    "{what}: two traits have one id"
                );
                assert_eq!(race.fit(at, &[]), Fit::Fits, "{what}");
                check(&race, &[at], &what);
                let card = race.build(&[at]);
                let summary = RaceSummary {
                    others: printed.others.clone(),
                    ..card.summary.clone()
                };
                if summary != printed || !card.score_notes.is_empty() {
                    println!("{what}: {:?} {:?}", card.summary, card.score_notes);
                }
                let add = |picks: &[usize]| {
                    let picks = match race.fit(at, picks) {
                        Fit::Fits => picks.to_vec(),
                        Fit::InPlaceOf(out) => picks
                            .iter()
                            .copied()
                            .filter(|pick| !out.contains(pick))
                            .collect(),
                        Fit::Needs(need) => panic!("{what} needs {need}"),
                    };
                    let picks: Vec<_> = picks.into_iter().chain([at]).collect();
                    check(&race, &picks, &what);
                    picks
                };
                for other in 0..race.alternates.len() {
                    if other != at {
                        add(&[other]);
                    }
                }
                chain = add(&chain);
            }
        }
        println!("{carts} races with a cart, {alternates} alternate traits");
        assert!(carts > 50 && alternates > 700);
    }
}
