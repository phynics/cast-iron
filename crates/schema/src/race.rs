//! Race facts (phynics/cast-iron-data#663): the values of a race, its standard traits and what
//! each alternate trait does.
//!
//! The corpus states them in `[fields]` of a race and of an alternate racial trait. The compiler
//! writes none of them into a library entry, whose `fields` stay `none` or `racial_trait`: an
//! installed app refuses an entry with a kind that it does not know. It writes
//! [`RaceFactsIndex`] to `race-facts.json` instead. The file is optional and additive, as
//! `favored-class-options.json` is, so there is no [`SCHEMA_VERSION`](crate::SCHEMA_VERSION)
//! bump.
//!
//! The corpus-only types need the `printed-fields` feature. The client leaves it off and uses the
//! types of the file alone.

use crate::EntryId;
use serde::{Deserialize, Serialize};

/// Name of the race facts, relative to the version directory. Optional: a library of a corpus
/// that states no race fact has no such file.
pub const RACE_FACTS_FILE: &str = "race-facts.json";

/// The ability names, in the order of the abilities of a creature.
pub const ABILITIES: [&str; 6] = [
    "strength",
    "dexterity",
    "constitution",
    "intelligence",
    "wisdom",
    "charisma",
];

/// The names of the speeds of a race.
pub const SPEED_NAMES: [&str; 5] = ["land", "burrow", "climb", "fly", "swim"];

/// The senses that a race can state.
pub const SENSES: [&str; 6] = [
    "darkvision",
    "low-light vision",
    "scent",
    "blindsense",
    "tremorsense",
    "see in darkness",
];

/// The maneuverability classes of a fly speed.
pub const FLY_MANEUVERABILITIES: [&str; 5] = ["clumsy", "poor", "average", "good", "perfect"];

/// Subtype words that have no `ref/subtype` entry. The others come from the ids of those entries
/// (`ref/subtype/dark-folk` is `dark folk`). Add a word here when a race prints a new one.
pub const EXTRA_SUBTYPES: [&str; 5] = ["kuru", "lashunta", "strix", "syrinx", "triaxian"];

/// The key of the trait that states the ability modifiers. A race with text only prints them as
/// the label of a paragraph, so this trait needs no title in the text.
pub const ABILITY_SCORES_KEY: &str = "ability-scores";

/// The title of the [`ABILITY_SCORES_KEY`] trait when the corpus states none.
pub const ABILITY_SCORES_TITLE: &str = "Ability Scores";

/// Ability modifiers. An absent score is not modified.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct AbilityScores {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub strength: Option<i8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dexterity: Option<i8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub constitution: Option<i8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub intelligence: Option<i8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wisdom: Option<i8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub charisma: Option<i8>,
}

impl AbilityScores {
    /// The modifiers in the order of [`ABILITIES`].
    pub fn values(&self) -> [Option<i8>; 6] {
        [
            self.strength,
            self.dexterity,
            self.constitution,
            self.intelligence,
            self.wisdom,
            self.charisma,
        ]
    }

    /// The slot of an ability by its name in [`ABILITIES`].
    pub fn slot(&mut self, name: &str) -> Option<&mut Option<i8>> {
        Some(match name {
            "strength" => &mut self.strength,
            "dexterity" => &mut self.dexterity,
            "constitution" => &mut self.constitution,
            "intelligence" => &mut self.intelligence,
            "wisdom" => &mut self.wisdom,
            "charisma" => &mut self.charisma,
            _ => return None,
        })
    }
}

/// Speeds in feet.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Speeds {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub land: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub burrow: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub climb: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fly: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub swim: Option<u16>,
}

impl Speeds {
    /// The speeds in the order of [`SPEED_NAMES`].
    pub fn values(&self) -> [Option<u16>; 5] {
        [self.land, self.burrow, self.climb, self.fly, self.swim]
    }

    /// The slot of a speed by its name in [`SPEED_NAMES`].
    pub fn slot(&mut self, name: &str) -> Option<&mut Option<u16>> {
        Some(match name {
            "land" => &mut self.land,
            "burrow" => &mut self.burrow,
            "climb" => &mut self.climb,
            "fly" => &mut self.fly,
            "swim" => &mut self.swim,
            _ => return None,
        })
    }

    /// `self` with each speed that it does not state taken from `base`.
    fn over(&self, base: &Speeds) -> Speeds {
        Speeds {
            land: self.land.or(base.land),
            burrow: self.burrow.or(base.burrow),
            climb: self.climb.or(base.climb),
            fly: self.fly.or(base.fly),
            swim: self.swim.or(base.swim),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.values().iter().all(Option::is_none)
    }
}

/// A sense, one of [`SENSES`]. A sense such as scent often prints no range.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Sense {
    pub sense: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub range: Option<u16>,
}

/// The values of a race, and what an alternate trait gives. Every value is optional: a book can
/// print none.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct RaceValues {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ability_modifiers: Option<AbilityScores>,
    /// The bonus that the player gives to one ability score of their choice: `2` for a human.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ability_choice: Option<u8>,
    /// The abilities that the choice is limited to.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ability_choice_from: Vec<String>,
    /// A printed condition of the modifiers, such as a difference by sex.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ability_note: Option<String>,
    /// One of the lower-case size categories.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<String>,
    #[serde(default, skip_serializing_if = "Speeds::is_empty")]
    pub speeds: Speeds,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fly_maneuverability: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub creature_type: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub subtypes: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub senses: Vec<Sense>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub languages: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub bonus_languages: Vec<String>,
    /// Any language can be a bonus language.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub bonus_languages_any: bool,
}

fn or_list<T: Clone>(own: &[T], base: &[T]) -> Vec<T> {
    if own.is_empty() {
        base.to_vec()
    } else {
        own.to_vec()
    }
}

impl RaceValues {
    /// `self` with every value that it does not state taken from `base`. Speeds are taken one by
    /// one; every other value is taken whole.
    pub fn over(&self, base: &RaceValues) -> RaceValues {
        RaceValues {
            ability_modifiers: self
                .ability_modifiers
                .clone()
                .or_else(|| base.ability_modifiers.clone()),
            ability_choice: self.ability_choice.or(base.ability_choice),
            ability_choice_from: or_list(&self.ability_choice_from, &base.ability_choice_from),
            ability_note: self
                .ability_note
                .clone()
                .or_else(|| base.ability_note.clone()),
            size: self.size.clone().or_else(|| base.size.clone()),
            speeds: self.speeds.over(&base.speeds),
            fly_maneuverability: self
                .fly_maneuverability
                .clone()
                .or_else(|| base.fly_maneuverability.clone()),
            creature_type: self
                .creature_type
                .clone()
                .or_else(|| base.creature_type.clone()),
            subtypes: or_list(&self.subtypes, &base.subtypes),
            senses: or_list(&self.senses, &base.senses),
            languages: or_list(&self.languages, &base.languages),
            bonus_languages: or_list(&self.bonus_languages, &base.bonus_languages),
            bonus_languages_any: self.bonus_languages_any || base.bonus_languages_any,
        }
    }
}

/// What an alternate trait gives. In [`RaceGives::values`] the ability modifiers, languages,
/// bonus languages, subtypes and each speed are the whole new value and take the place of the
/// race's; the senses are added to the race's, and the longer range counts.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct RaceGives {
    #[serde(default)]
    pub values: RaceValues,
    /// Racial traits that the alternate trait brings with it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub traits: Vec<EntryId>,
}

/// Where the text of a trait without an entry starts in a race body.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TextAnchor {
    /// The race whose body holds the text, when it is not the race of the record: a trait that
    /// comes from `base_race`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub race: Option<EntryId>,
    /// The position of the top-level body block.
    pub block: u32,
    /// The position of the list item, when the block is a list.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub item: Option<u32>,
}

/// A standard trait of a race. It has an entry, or an anchor in the text of the race.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RaceTraitFact {
    /// What `replaces` and `changes` of an alternate name.
    pub key: String,
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub entry: Option<EntryId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub anchor: Option<TextAnchor>,
}

/// An alternate trait as one race takes it.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct RaceAlternate {
    pub title: String,
    /// The entry of the trait; absent for a trait that stands in the text of the race.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub entry: Option<EntryId>,
    /// Keys of standard traits that the race loses.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub replaces: Vec<String>,
    /// Keys of standard traits that stay, changed in part.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub changes: Vec<String>,
    /// A printed condition that the lists cannot say.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    /// Senses that the race needs to take the trait.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub requires: Vec<Sense>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gives: Option<RaceGives>,
}

/// One race of `race-facts.json`. The values and traits of `base_race` are filled in.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct RaceRecord {
    pub id: Option<EntryId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base_race: Option<EntryId>,
    #[serde(default)]
    pub values: RaceValues,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub traits: Vec<RaceTraitFact>,
    /// Sorted by title, ignoring case, then by entry id.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub alternates: Vec<RaceAlternate>,
    /// A reader has compared every relation of the race with the text.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub relations_checked: bool,
}

/// `race-facts.json`: one record for each race that has facts, sorted by id.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct RaceFactsIndex {
    pub races: Vec<RaceRecord>,
}

impl RaceFactsIndex {
    /// The record of a race. The records are sorted by id.
    pub fn of(&self, id: &EntryId) -> Option<&RaceRecord> {
        self.races
            .binary_search_by(|row| row.id.as_ref().cmp(&Some(id)))
            .ok()
            .map(|index| &self.races[index])
    }
}

/// A standard trait as the corpus states it. `title` is absent only for
/// [`ABILITY_SCORES_KEY`].
#[cfg(feature = "printed-fields")]
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct RaceTrait {
    pub key: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub entry: Option<EntryId>,
}

/// An alternate trait that stands in the text of a race.
#[cfg(feature = "printed-fields")]
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct TextAlternate {
    pub title: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub replaces: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub changes: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub requires: Vec<Sense>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gives: Option<RaceGives>,
}

/// `[fields]` of a race with facts (`kind = "race"`).
#[cfg(feature = "printed-fields")]
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct RaceFields {
    /// The race that states every value and trait that this one does not.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base_race: Option<EntryId>,
    #[serde(default)]
    pub values: RaceValues,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub traits: Vec<RaceTrait>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub alternates: Vec<TextAlternate>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub relations_checked: bool,
}

/// What an alternate trait does for one race.
#[cfg(feature = "printed-fields")]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AlternateFor {
    pub race: EntryId,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub replaces: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub changes: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    /// What the trait gives this race beyond its own `gives`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gives: Option<RaceGives>,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id(value: &str) -> EntryId {
        EntryId::parse(value).unwrap()
    }

    #[test]
    fn the_file_round_trips_and_finds_a_race() {
        let values = RaceValues {
            ability_modifiers: Some(AbilityScores {
                dexterity: Some(2),
                constitution: Some(-2),
                ..Default::default()
            }),
            ability_choice: Some(2),
            ability_choice_from: vec!["strength".into()],
            ability_note: Some("A condition".into()),
            size: Some("medium".into()),
            speeds: Speeds {
                land: Some(30),
                fly: Some(40),
                ..Default::default()
            },
            fly_maneuverability: Some("poor".into()),
            creature_type: Some("humanoid".into()),
            subtypes: vec!["elf".into()],
            senses: vec![
                Sense {
                    sense: "scent".into(),
                    range: None,
                },
                Sense {
                    sense: "darkvision".into(),
                    range: Some(60),
                },
            ],
            languages: vec!["Common".into()],
            bonus_languages: vec!["Orc".into()],
            bonus_languages_any: true,
        };
        let index = RaceFactsIndex {
            races: vec![RaceRecord {
                id: Some(id("ref/race/elf")),
                base_race: Some(id("ref/race/drow")),
                values: values.clone(),
                traits: vec![RaceTraitFact {
                    key: "burrow".into(),
                    title: "Burrow".into(),
                    entry: None,
                    anchor: Some(TextAnchor {
                        race: Some(id("ref/race/drow")),
                        block: 3,
                        item: Some(1),
                    }),
                }],
                alternates: vec![RaceAlternate {
                    title: "Tremorsense".into(),
                    entry: Some(id("ref/racial-trait/elf/a")),
                    replaces: vec!["burrow".into()],
                    changes: vec!["x".into()],
                    note: Some("Only at first level".into()),
                    requires: values.senses.clone(),
                    gives: Some(RaceGives {
                        values,
                        traits: vec![id("ref/racial-trait/elf/b")],
                    }),
                }],
                relations_checked: true,
            }],
        };
        let json = serde_json::to_string(&index).unwrap();
        let read: RaceFactsIndex = serde_json::from_str(&json).unwrap();
        assert_eq!(read, index);
        assert_eq!(read.of(&id("ref/race/elf")), Some(&index.races[0]));
        assert_eq!(read.of(&id("ref/race/orc")), None);
    }

    #[test]
    fn a_stated_value_wins_over_the_base_race() {
        let base = RaceValues {
            size: Some("medium".into()),
            speeds: Speeds {
                land: Some(30),
                swim: Some(20),
                ..Default::default()
            },
            languages: vec!["Common".into()],
            ..Default::default()
        };
        let own = RaceValues {
            speeds: Speeds {
                land: Some(20),
                ..Default::default()
            },
            ..Default::default()
        };
        let both = own.over(&base);
        assert_eq!(both.speeds.values(), [Some(20), None, None, None, Some(20)]);
        assert_eq!(both.size.as_deref(), Some("medium"));
        assert_eq!(both.languages, ["Common"]);
    }
}
