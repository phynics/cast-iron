//! The values of a race page's card, read from the printed standard traits (#1084).
//!
//! The corpus types no racial fact yet, so this module reads the sentences that the books repeat
//! from race to race, and only those. A wording it does not know gives no value: the card leaves
//! the value out, and the trait stays in the card's list of the other traits. Nothing leaves the
//! text of the page. When the corpus types these facts, [`RaceSummary`] can come from them and the
//! card does not change.
//!
//! | Value | Wording |
//! |---|---|
//! | Ability scores | `+2 Dexterity, -2 Wisdom`, `+2 to One Ability Score` |
//! | Size | `… are Small creatures`, `… are Large and take` |
//! | Speed | `… have a base speed of 30 feet`, `… a fly speed of 60 feet (average)` |
//! | Type | `… are humanoids with the elf subtype`, `… have the dragon type` |
//! | Vision | `… can see in the dark up to 60 feet`, `… twice as far as humans …` |
//! | Languages | `… begin play speaking …`, `… can choose from the following …: …` |

use crate::race_sections::Printed;

/// The six ability scores in the order of a stat block.
pub const ABILITIES: [&str; 6] = ["Str", "Dex", "Con", "Int", "Wis", "Cha"];

const NAMES: [&str; 6] = [
    "Strength",
    "Dexterity",
    "Constitution",
    "Intelligence",
    "Wisdom",
    "Charisma",
];

const SIZES: [&str; 5] = ["Tiny", "Small", "Medium", "Large", "Huge"];

const MOVES: [&str; 4] = ["burrow", "climb", "fly", "swim"];

/// The creature types that the races have, as the sentence has them and as one creature has them.
const TYPES: [(&str, &str); 9] = [
    ("native outsiders", "native outsider"),
    ("monstrous humanoids", "monstrous humanoid"),
    ("humanoids", "humanoid"),
    ("outsiders", "outsider"),
    ("aberrations", "aberration"),
    ("constructs", "construct"),
    ("dragons", "dragon"),
    ("plants", "plant"),
    ("fey", "fey"),
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Scores {
    /// The modifier of each ability, in the order of [`ABILITIES`]. 0 is no change.
    Fixed([i8; 6]),
    /// A choice, in the printed words.
    Choice(String),
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RaceSummary {
    pub scores: Option<Scores>,
    pub size: Option<String>,
    /// The speed on land first: `30 ft.`, `swim 50 ft.`.
    pub speed: Vec<String>,
    pub kind: Option<String>,
    pub vision: Vec<String>,
    pub languages: Option<String>,
    pub bonus_languages: Option<String>,
    /// The traits that say more than the values above, by their place in the printed order.
    pub others: Vec<usize>,
}

impl RaceSummary {
    /// Whether the card would have nothing to show that the index does not.
    pub fn is_empty(&self) -> bool {
        self.scores.is_none()
            && self.size.is_none()
            && self.speed.is_empty()
            && self.kind.is_none()
            && self.vision.is_empty()
            && self.languages.is_none()
    }
}

pub fn read(traits: &[Printed]) -> RaceSummary {
    let mut out = RaceSummary::default();
    let mut moves: Vec<(usize, Speed)> = Vec::new();
    for (at, item) in traits.iter().enumerate() {
        let mut said = false;
        if out.scores.is_none()
            && let Some(scores) = scores(item)
        {
            // `Males are muscular (+2 Strength)`: the scores differ between the members.
            let varies = traits.iter().enumerate().any(|(other, item)| {
                other != at
                    && item
                        .text
                        .match_indices('(')
                        .any(|(open, _)| modifier_at(&item.text[open + 1..]))
            });
            if !varies {
                out.scores = Some(scores);
                said = true;
            }
        }
        if out.size.is_none()
            && let Some(size) = size(item)
        {
            out.size = Some(size.to_string());
            said = true;
        }
        let speeds = speeds(item);
        if let [speed] = speeds.as_slice() {
            said |= speed.whole;
        }
        moves.extend(speeds.into_iter().map(|speed| (at, speed)));
        if out.kind.is_none()
            && let Some((kind, whole)) = kind(&item.text)
        {
            out.kind = Some(kind);
            said |= whole;
        }
        let (seen, whole) = vision(item);
        for sense in seen {
            if !out.vision.contains(&sense) {
                out.vision.push(sense);
            }
        }
        said |= whole;
        if item.name == "Languages"
            && let Some((spoken, bonus)) = languages(&item.text)
        {
            out.languages = Some(spoken);
            out.bonus_languages = bonus;
            said = true;
        }
        if !said {
            out.others.push(at);
        }
    }
    // A speed in water or air alone would read as the race's speed.
    match moves.iter().position(|(_, speed)| speed.on_land) {
        Some(land) => {
            let land = moves.remove(land).1;
            out.speed.push(land.text);
            out.speed
                .extend(moves.into_iter().map(|(_, speed)| speed.text));
        }
        None => {
            out.others.extend(moves.into_iter().map(|(at, _)| at));
            cast_iron_sort::sort_by_key(&mut out.others, |at| *at);
            out.others.dedup();
        }
    }
    out
}

/// Whether a printed label is a list of ability modifiers and not the name of a trait.
pub fn is_scores(label: &str) -> bool {
    modifier_at(label.trim_start())
}

/// The senses that a trait gives, as the card prints them.
pub fn senses(item: &Printed) -> Vec<String> {
    vision(item).0
}

/// Whether a trait states the race's speed on land.
pub fn moves_on_land(item: &Printed) -> bool {
    speeds(item).iter().any(|speed| speed.on_land)
}

/// `+2` and the place after it.
fn signed(text: &str) -> Option<(i8, &str)> {
    let mut chars = text.chars();
    let sign = match chars.next()? {
        '+' => 1,
        '-' | '−' | '–' => -1,
        _ => return None,
    };
    let rest = chars.as_str();
    let end = rest
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(rest.len());
    let value: i8 = rest[..end].parse().ok()?;
    Some((sign * value, &rest[end..]))
}

fn ability(word: &str) -> Option<usize> {
    let find = |names: &[&str; 6]| names.iter().position(|name| *name == word);
    find(&NAMES).or_else(|| find(&ABILITIES))
}

/// Whether the text starts with a modifier of an ability score: `+2 Strength`, not
/// `+2 Strength-based`.
fn modifier_at(text: &str) -> bool {
    signed(text).is_some_and(|(_, rest)| {
        let word = rest.trim_start();
        let end = word
            .find(|c: char| !c.is_ascii_alphabetic() && c != '-')
            .unwrap_or(word.len());
        ability(&word[..end]).is_some()
    })
}

fn scores(item: &Printed) -> Option<Scores> {
    let text = item.text.trim();
    let lead = text
        .split_once(':')
        .map(|(lead, _)| lead)
        .filter(|lead| is_scores(lead))
        .or_else(|| text.split(". ").next())?
        .trim_end_matches('.');
    let (_, rest) = signed(lead)?;
    // `+2 to One Ability Score`, `+2 to Strength, Dexterity, or Constitution`.
    if let Some(choice) = rest.strip_prefix(" to ") {
        let named = matches!(
            item.name.as_str(),
            "Attributes" | "Ability Score" | "Ability Scores"
        );
        return named.then(|| match choice {
            "One Ability Score" => Scores::Choice(lead.replace(choice, "one ability score")),
            _ => Scores::Choice(lead.to_string()),
        });
    }
    let mut found = [0; 6];
    for part in lead.split(',') {
        let (value, word) = signed(part.trim())?;
        let slot = &mut found[ability(word.trim())?];
        if *slot != 0 {
            return None;
        }
        *slot = value;
    }
    Some(Scores::Fixed(found))
}

fn size(item: &Printed) -> Option<&'static str> {
    let word = match item.name.as_str() {
        "Size" => item.text.split([',', '.', ' ']).next()?,
        name if SIZES.contains(&name) => {
            let (_, rest) = item.text.split_once(" are ")?;
            rest.split([',', '.', ' ']).next()?
        }
        _ => return None,
    };
    SIZES.into_iter().find(|size| *size == word)
}

struct Speed {
    text: String,
    on_land: bool,
    /// Whether the speed is all that the trait says.
    whole: bool,
}

/// The speeds that a member of the race always has. A sentence with a condition gives none.
fn speeds(item: &Printed) -> Vec<Speed> {
    let feet = |text: &str| -> Option<(String, String)> {
        let end = text.find(|c: char| !c.is_ascii_digit())?;
        let rest = text[end..].strip_prefix(" feet")?;
        (end > 0).then(|| (text[..end].to_string(), rest.to_string()))
    };
    if item.name == "Speed" {
        return match feet(&item.text) {
            Some((n, rest)) => vec![Speed {
                text: format!("{n} ft."),
                on_land: true,
                whole: rest == ".",
            }],
            None => Vec::new(),
        };
    }
    let mut found = Vec::new();
    for sentence in item.text.split(". ") {
        let mut from = 0;
        while let Some(at) = sentence[from..].find(" speed ").map(|at| from + at) {
            let after = &sentence[at + " speed ".len()..];
            from = at + " speed".len();
            let before = &sentence[..at];
            let conditional = [
                "While ", "When ", "If ", " while ", " when ", " if ", " gain",
            ]
            .iter()
            .any(|word| before.contains(word));
            let Some((n, rest)) = after
                .strip_prefix("of ")
                .or_else(|| after.strip_prefix("is "))
                .map(|text| text.strip_prefix("only ").unwrap_or(text))
                .and_then(feet)
                .filter(|_| !conditional)
            else {
                continue;
            };
            let kind = before.rsplit(' ').next().unwrap_or_default();
            let on_land = matches!(kind, "base" | "land");
            if !on_land && !MOVES.contains(&kind) {
                continue;
            }
            let flight = (kind == "fly").then(|| maneuverability(&rest)).flatten();
            let tail = match flight {
                Some((_, tail)) => tail,
                None => rest.as_str(),
            };
            let whole = matches!(tail, "" | "." | " on land." | " on land")
                && item.text.trim_end_matches('.').len() == sentence.trim_end_matches('.').len()
                && (before.ends_with(" have a base")
                    || before.ends_with(" have a land")
                    || before.ends_with(&format!(" have a {kind}"))
                    || before.ends_with(&format!(" has a {kind}")));
            let mut text = match on_land {
                true => format!("{n} ft."),
                false => format!("{kind} {n} ft."),
            };
            if let Some((grade, _)) = flight {
                text.push_str(&format!(" ({grade})"));
            }
            found.push(Speed {
                text,
                on_land,
                whole,
            });
        }
    }
    found
}

/// ` (poor maneuverability).`, ` (average).`, ` with clumsy maneuverability.`: the grade, and the
/// text after it.
fn maneuverability(rest: &str) -> Option<(&'static str, &str)> {
    const GRADES: [&str; 5] = ["perfect", "good", "average", "poor", "clumsy"];
    let (text, bracket) = match rest.strip_prefix(" (") {
        Some(text) => (text, true),
        None => (rest.strip_prefix(" with ")?, false),
    };
    let grade = GRADES.into_iter().find(|grade| text.starts_with(grade))?;
    let tail = &text[grade.len()..];
    let tail = tail.strip_prefix(" maneuverability").unwrap_or(tail);
    match bracket {
        true => Some((grade, tail.strip_prefix(')')?)),
        false => Some((grade, tail)),
    }
}

/// `humanoid (elf)`, and whether the trait says no more.
fn kind(text: &str) -> Option<(String, bool)> {
    // `Wyvarans have the dragon type.`
    if let Some((_, rest)) = text.split_once(" have the ")
        && let Some((name, tail)) = rest.split_once(" type")
        && let Some((_, one)) = TYPES.into_iter().find(|(_, one)| *one == name)
    {
        return Some((one.to_string(), tail == "."));
    }
    let (_, rest) = text.split_once(" are ")?;
    let (plural, one) = TYPES
        .into_iter()
        .find(|(plural, _)| rest.starts_with(plural))?;
    let rest = &rest[plural.len()..];
    if rest == "." {
        return Some((one.to_string(), true));
    }
    let subtypes = rest.strip_prefix(" with the ")?;
    let (names, tail) = subtypes
        .split_once(" subtypes")
        .or_else(|| subtypes.split_once(" subtype"))?;
    // A name is one word: `kitsune and shapechanger`.
    let names: Vec<&str> = names.split(" and ").collect();
    if names.iter().any(|name| name.contains(' ')) {
        return None;
    }
    Some((format!("{one} ({})", names.join(", ")), tail == "."))
}

/// The senses that a trait gives, and whether it says no more.
fn vision(item: &Printed) -> (Vec<String>, bool) {
    let text = item.text.as_str();
    let feet = |rest: &str| -> Option<(String, bool)> {
        let end = rest.find(|c: char| !c.is_ascii_digit())?;
        let tail = rest[end..].strip_prefix(" feet")?;
        (end > 0).then(|| (format!("darkvision {} ft.", &rest[..end]), tail == "."))
    };
    if let Some((_, rest)) = text.split_once(" can see in the dark up to ") {
        return match feet(rest) {
            Some((sense, whole)) => (vec![sense], whole),
            None => (Vec::new(), false),
        };
    }
    if text.contains(" can see twice as far as humans in conditions of dim light") {
        return (
            vec!["low-light vision".to_string()],
            text.ends_with("dim light."),
        );
    }
    if text.contains(" can see perfectly in darkness of any kind") {
        return (vec!["see in darkness".to_string()], false);
    }
    // `Androids have darkvision to a range of 60 feet and low-light vision.`
    let mut found = Vec::new();
    if let Some((_, rest)) = text.split_once(" have darkvision to a range of ")
        && let Some((sense, _)) = feet(rest)
    {
        found.push(sense);
        if rest.contains(" feet and low-light vision") {
            found.push("low-light vision".to_string());
        }
    } else if text.contains(" have low-light vision") {
        found.push("low-light vision".to_string());
    }
    (found, false)
}

/// The languages that the race speaks, and the ones that a member can choose.
fn languages(text: &str) -> Option<(String, Option<String>)> {
    let after = |lead: &str| text.split_once(lead).map(|(_, rest)| rest);
    let spoken = after(" begin play speaking ")
        .or_else(|| after(" speak "))
        .unwrap_or(text);
    let spoken = spoken.split(". ").next()?.trim_end_matches('.');
    // Without the usual sentence only a plain list is sure to be the spoken languages.
    let spoken = match (listed(spoken), text.contains(" begin play speaking ")) {
        (Some(list), _) => list,
        (None, true) => spoken.to_string(),
        (None, false) => return None,
    };
    let chosen = |lead: &str| {
        text.split_once(lead).map(|(_, rest)| {
            rest.split(". ")
                .next()
                .unwrap_or(rest)
                .trim_end_matches('.')
        })
    };
    let bonus = chosen(" can choose from the following bonus languages: ")
        .or_else(|| chosen(" can choose from the following languages: "))
        .or_else(|| chosen(" can choose from the following: "))
        .map(|names| {
            names
                .split(", ")
                .map(|name| {
                    ["and or ", "and ", "or "]
                        .iter()
                        .find_map(|lead| name.strip_prefix(lead))
                        .unwrap_or(name)
                })
                .collect::<Vec<_>>()
                .join(", ")
        })
        .or_else(|| {
            chosen(" choose any languages ")
                .map(|rest| format!("any {}", rest.strip_prefix("they want ").unwrap_or(rest)))
        });
    Some((spoken, bonus))
}

/// `Common, Dwarven, and Undercommon` as a plain list; `None` when a part is not one name.
fn listed(text: &str) -> Option<String> {
    let mut names = Vec::new();
    for part in text.split(", ") {
        for name in part.strip_prefix("and ").unwrap_or(part).split(" and ") {
            let mut chars = name.chars();
            let plain = chars.next().is_some_and(char::is_uppercase)
                && chars.all(|c| c.is_alphabetic() || c == '\'');
            if !plain {
                return None;
            }
            names.push(name);
        }
    }
    (!names.is_empty()).then(|| names.join(", "))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    fn printed(name: &str, text: &str) -> Printed {
        Printed {
            anchor: name.to_string(),
            name: name.to_string(),
            text: text.to_string(),
            entry: None,
        }
    }

    fn one(name: &str, text: &str) -> RaceSummary {
        read(&[printed(name, text)])
    }

    #[test]
    fn ability_scores_come_from_a_plain_list_only() {
        let fixed = |text: &str| one("Ability Scores", text).scores;
        assert_eq!(
            fixed("+2 Dexterity, -2 Constitution, +2 Wisdom: Agile."),
            Some(Scores::Fixed([0, 2, -2, 0, 2, 0]))
        );
        assert_eq!(
            fixed("-2 Str, +4 Dex, +2 Con, +2 Int, +2 Wis, +2 Cha: Descended."),
            Some(Scores::Fixed([-2, 4, 2, 2, 2, 2]))
        );
        assert_eq!(
            fixed("+2 Constitution, +2 Charisma, -2 Strength. Gnomes are weak."),
            Some(Scores::Fixed([-2, 0, 2, 0, 0, 2]))
        );
        assert_eq!(
            fixed("+2 Wisdom, -2 Intelligence (+2 to one physical ability score): Wild."),
            None
        );
        assert_eq!(
            one(
                "Attributes",
                "+2 to One Ability Score. Humans get a +2 bonus."
            )
            .scores,
            Some(Scores::Choice("+2 to one ability score".into()))
        );
        // The scores differ between the members of the race.
        let summary = read(&[
            printed("Ability Scores", "+2 Intelligence: Clever."),
            printed("Dimorphism", "Males are muscular (+2 Strength)."),
        ]);
        assert_eq!(summary.scores, None);
        assert_eq!(summary.others, [0, 1]);
        let summary = read(&[
            printed("Ability Scores", "+2 Intelligence: Clever."),
            printed(
                "Final Change",
                "The new body has +6 Strength and (+2 Strength-based) rolls.",
            ),
        ]);
        assert!(summary.scores.is_some());
    }

    #[test]
    fn the_speed_on_land_comes_first_and_a_condition_gives_none() {
        let summary = read(&[
            printed("Flight", "Strix have a fly speed of 60 feet (average)."),
            printed(
                "Normal Speed",
                "Strix have a base speed of 30 feet on land.",
            ),
        ]);
        assert_eq!(summary.speed, ["30 ft.", "fly 60 ft. (average)"]);
        assert_eq!(summary.others, Vec::<usize>::new());
        let merfolk = one(
            "Aquatic",
            "Merfolk are aquatic. Their land speed is 5 feet, but their swim speed is 50 feet. They walk.",
        );
        assert_eq!(merfolk.speed, ["5 ft.", "swim 50 ft."]);
        assert_eq!(merfolk.others, [0]);
        let slow = one(
            "Slow and Steady",
            "Dwarves have a base speed of 20 feet, but their speed is never modified by armor.",
        );
        assert_eq!(slow.speed, ["20 ft."]);
        assert_eq!(slow.others, [0]);
        // No speed on land: the page says the other one in its text.
        assert!(
            one("Swim", "They have a swim speed of 30 feet.")
                .speed
                .is_empty()
        );
        assert!(
            one("Change", "While changed they have a base speed of 40 feet.")
                .speed
                .is_empty()
        );
    }

    #[test]
    fn type_size_and_vision_take_the_words_of_the_books() {
        let kitsune = one(
            "Humanoid",
            "Kitsune are humanoids with the kitsune and shapechanger subtypes.",
        );
        assert_eq!(
            kitsune.kind.as_deref(),
            Some("humanoid (kitsune, shapechanger)")
        );
        assert!(kitsune.others.is_empty());
        let leshy = one(
            "Leshy",
            "They are plants with the leshy subtype but lack more.",
        );
        assert_eq!(leshy.kind.as_deref(), Some("plant (leshy)"));
        assert_eq!(leshy.others, [0]);
        let dragon = one("Dragon", "Wyvarans have the dragon type.");
        assert_eq!(dragon.kind.as_deref(), Some("dragon"));
        assert!(dragon.others.is_empty());
        assert_eq!(
            one("Large", "Trox are Large and take a -1 size penalty.")
                .size
                .as_deref(),
            Some("Large")
        );
        let android = one(
            "Exceptional Senses",
            "Androids have darkvision to a range of 60 feet and low-light vision. They also gain.",
        );
        assert_eq!(android.vision, ["darkvision 60 ft.", "low-light vision"]);
        assert_eq!(android.others, [0]);
        assert!(
            one(
                "Senses",
                "They sense the area within 60 feet, as per darkvision."
            )
            .vision
            .is_empty()
        );
    }

    #[test]
    fn languages_are_a_list_or_the_printed_words() {
        let read = |text: &str| languages(text).unwrap();
        assert_eq!(
            read(
                "Duergar begin play speaking Common, Dwarven, and Undercommon. Duergar with high Intelligence scores can choose from the following bonus languages: Aklo, Orc, and or Terran."
            ),
            (
                "Common, Dwarven, Undercommon".into(),
                Some("Aklo, Orc, Terran".into())
            )
        );
        assert_eq!(
            read(
                "Suli begin play speaking Common and either Abyssal or Infernal. They can choose any languages they want (except secret languages, such as Druidic)."
            ),
            (
                "Common and either Abyssal or Infernal".into(),
                Some("any (except secret languages, such as Druidic)".into())
            )
        );
        assert_eq!(
            read(
                "Merfolk speak Common and Aquan. Merfolk with high Intelligence scores can choose from the following languages: Aboleth, Aklo, and Sylvan."
            ),
            ("Common, Aquan".into(), Some("Aboleth, Aklo, Sylvan".into()))
        );
        for unclear in [
            "They cannot speak. They can choose from the following: Aklo.",
            "Kuru speak a tongue of their own.",
        ] {
            assert_eq!(languages(unclear), None);
        }
    }

    /// The entries of the compiled library, when this checkout has one.
    pub(crate) fn library(prefix: &str) -> Vec<cast_iron_schema::RuleEntry> {
        let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../../generated/content");
        let versions = std::fs::read_dir(root).into_iter().flatten().flatten();
        let mut found = Vec::new();
        for version in versions {
            let shards = std::fs::read_dir(version.path().join("entries"));
            for shard in shards.into_iter().flatten().flatten() {
                let name = shard.file_name().to_string_lossy().into_owned();
                if name.starts_with(prefix) && name.ends_with(".json") {
                    let bytes = std::fs::read(shard.path()).unwrap();
                    found.extend(
                        serde_json::from_slice::<Vec<cast_iron_schema::RuleEntry>>(&bytes).unwrap(),
                    );
                }
            }
        }
        found
    }

    /// Every race page keeps its headings and its words, and the card finds the values that the
    /// books print in their usual sentences. `--nocapture` prints the card of each race.
    #[test]
    fn every_race_of_the_library() {
        use crate::race_sections::{Listed, ListedTrait, lay_out};
        use crate::views::race_traits::listed_traits;
        use cast_iron_schema::headings::keyed_headings;

        let races = library("race-");
        if races.is_empty() {
            return;
        }
        let traits = library("racial_trait-");
        let mut has = [0usize; 6];
        for race in &races {
            let found = listed_traits(&race.body, |id| {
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
            assert!(layout.traits.len() > 2, "{}", race.id);
            let after: Vec<_> = keyed_headings(&layout.body)
                .into_iter()
                .filter_map(|(_, key)| key)
                .collect();
            for (_, key) in keyed_headings(&race.body) {
                assert!(key.is_none_or(|key| after.contains(&key)), "{}", race.id);
            }
            let card = read(&layout.traits);
            let values = [
                card.scores.is_some(),
                card.size.is_some(),
                !card.speed.is_empty(),
                card.kind.is_some(),
                !card.vision.is_empty(),
                card.languages.is_some(),
            ];
            for (n, value) in has.iter_mut().zip(values) {
                *n += usize::from(value);
            }
            let others: Vec<_> = card
                .others
                .iter()
                .map(|at| &layout.traits[*at].name)
                .collect();
            println!("{} {card:?} {others:?}", race.title);
        }
        println!(
            "{} races: scores, size, speed, type, vision, languages {has:?}",
            races.len()
        );
        let least = [70, 60, 60, 40, 60, 65];
        assert!(races.len() < 76 || has.iter().zip(least).all(|(n, least)| *n >= least));
    }
}
