//! The bold labels of a race body, and the values that a rule can read from a printed sentence
//! of a race (phynics/cast-iron-data#663).
//!
//! The reader is narrow on purpose: it reads only the sentence shapes that the race pages of the
//! corpus use, and reads nothing when a sentence has another shape. `corpus-check` compares a
//! stated value with what is read here; it lists the values that nothing reads.

use crate::check::{CREATURE_TYPES, SIZE_CATEGORIES};
use cast_iron_schema::headings::plain_text;
use cast_iron_schema::race::{ABILITIES, AbilityScores};
use cast_iron_schema::{Block, Inline};
use std::collections::{BTreeMap, BTreeSet};

/// A paragraph or list item of a race body that starts with a bold label.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Labelled {
    /// The position of the top-level block.
    pub block: u32,
    /// The position of the list item, when the block is a list.
    pub item: Option<u32>,
    /// The bold text, as printed.
    pub label: String,
    /// The plain text of the whole paragraph, the label included.
    pub text: String,
}

/// A title or a label as the two are compared: lower case, without a final `(Ex)`, `(Su)` or
/// `(Sp)`, and without a final colon or period.
pub fn label_key(label: &str) -> String {
    let mut text = label.split_whitespace().collect::<Vec<_>>().join(" ");
    text = text.trim_end_matches([':', '.', ' ']).to_lowercase();
    for tag in ["(ex)", "(su)", "(sp)"] {
        if let Some(rest) = text.strip_suffix(tag) {
            text = rest.trim_end_matches([':', '.', ' ']).to_string();
            break;
        }
    }
    text
}

fn bold_start(content: &[Inline]) -> Option<String> {
    let first = content
        .iter()
        .find(|inline| !matches!(inline, Inline::Text { v } if v.trim().is_empty()))?;
    match first {
        Inline::Strong { c } => Some(plain_text(c)),
        Inline::Em { c } => bold_start(c),
        _ => None,
    }
}

fn labelled_block(block: &Block, at: u32, item: Option<u32>) -> Option<Labelled> {
    let Block::Paragraph { content, .. } = block else {
        return None;
    };
    Some(Labelled {
        block: at,
        item,
        label: bold_start(content)?.trim().to_string(),
        text: plain_text(content)
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" "),
    })
}

/// Every paragraph and list item of `body` that starts with a bold label, in body order.
pub fn labelled(body: &[Block]) -> Vec<Labelled> {
    let mut out = Vec::new();
    for (at, block) in body.iter().enumerate() {
        let at = at as u32;
        if let Block::List { items, .. } = block {
            for (index, item) in items.iter().enumerate() {
                if let Some(first) = item.first() {
                    out.extend(labelled_block(first, at, Some(index as u32)));
                }
            }
        } else {
            out.extend(labelled_block(block, at, None));
        }
    }
    out
}

/// One sentence source: the label (or the title of a trait entry) and the text.
pub(crate) struct Source {
    pub label: String,
    pub text: String,
}

/// What the sentences of a race state. A set value is absent when no sentence has a shape that is
/// read, or when two sentences differ.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Read {
    pub abilities: Option<AbilityScores>,
    pub ability_choice: Option<u8>,
    pub size: Option<String>,
    pub speeds: BTreeMap<&'static str, u16>,
    pub creature_type: Option<String>,
    pub subtypes: Option<BTreeSet<String>>,
    /// Each sense with a label of its own, and its range when the sentence prints one.
    pub senses: BTreeMap<&'static str, Option<u16>>,
    pub languages: Option<BTreeSet<String>>,
    pub bonus_languages: Option<BTreeSet<String>>,
}

/// The value that every reading agrees on.
fn agreed<T: PartialEq>(values: Vec<T>) -> Option<T> {
    let mut values = values.into_iter();
    let first = values.next()?;
    values.all(|value| value == first).then_some(first)
}

/// `+2 Dexterity, +2 Intelligence, -2 Constitution`, ended by `.`, `:` or the end.
fn ability_list(text: &str) -> Option<AbilityScores> {
    let end = text.find(['.', ':']).unwrap_or(text.len());
    let list = text[..end]
        .replace([',', ';'], " ")
        .replace(['–', '−'], "-");
    let mut words = list.split_whitespace().filter(|word| *word != "and");
    let mut scores = AbilityScores::default();
    let mut any = false;
    while let Some(amount) = words.next() {
        if !amount.starts_with(['+', '-']) {
            return None;
        }
        let amount: i8 = amount.parse().ok()?;
        let name = words.next()?.to_lowercase();
        if !ABILITIES.contains(&name.as_str()) {
            return None;
        }
        *scores.slot(&name)? = Some(amount);
        any = true;
    }
    any.then_some(scores)
}

/// `+2 to One Ability Score`.
fn choice(text: &str) -> Option<u8> {
    let (amount, rest) = text.strip_prefix('+')?.split_once(' ')?;
    rest.to_lowercase()
        .starts_with("to one ability score")
        .then(|| amount.parse().ok())
        .flatten()
}

/// The number in `... <before> N feet ...`.
fn feet_after(text: &str, before: &str) -> Option<u16> {
    let rest = &text[text.find(before)? + before.len()..];
    let (number, rest) = rest.split_once(' ')?;
    rest.starts_with("feet")
        .then(|| number.parse().ok())
        .flatten()
}

/// `Common and Elven`, `Celestial, Draconic, and Orc`: names of one to three capitalised words.
fn names(list: &str) -> Option<BTreeSet<String>> {
    let mut out = BTreeSet::new();
    for part in list.split(',') {
        let part = part.trim();
        let part = part.strip_prefix("and ").unwrap_or(part);
        for name in part.split(" and ") {
            let words: Vec<&str> = name.split_whitespace().collect();
            if words.is_empty()
                || words.len() > 3
                || !words
                    .iter()
                    .all(|word| word.chars().next().is_some_and(char::is_uppercase))
            {
                return None;
            }
            out.insert(words.join(" "));
        }
    }
    Some(out)
}

/// The list after `before`, up to the end of its sentence.
fn names_after(text: &str, before: &str) -> Option<BTreeSet<String>> {
    let rest = &text[text.find(before)? + before.len()..];
    names(&rest[..rest.find('.').unwrap_or(rest.len())])
}

/// `with the kitsune and shapechanger subtypes`. `native outsiders with the water subtype` names
/// the native subtype before the others.
fn subtypes(text: &str) -> Option<BTreeSet<String>> {
    let (before, rest) = text.split_once("with the ")?;
    let words = &rest[..rest.find(" subtype")?];
    let mut words: BTreeSet<String> = words.split(" and ").map(str::to_lowercase).collect();
    if before.contains("native outsider") {
        words.insert("native".to_string());
    }
    words
        .iter()
        .all(|word| word.split(' ').count() == 1)
        .then_some(words)
}

pub(crate) fn read(sources: &[Source]) -> Read {
    let mut abilities = Vec::new();
    let mut choices = Vec::new();
    let mut sizes = Vec::new();
    let mut speeds: BTreeMap<&'static str, Vec<u16>> = BTreeMap::new();
    let mut types = Vec::new();
    let mut subtype_sets = Vec::new();
    let mut senses: BTreeMap<&'static str, Option<u16>> = BTreeMap::new();
    let mut languages = Vec::new();
    let mut bonus = Vec::new();
    for source in sources {
        let label = label_key(&source.label);
        let text = source.text.as_str();
        // The label of a text-only race is the list itself; the trait entry of a core race
        // starts with it.
        let list = ability_list(&source.label).or_else(|| ability_list(text));
        abilities.extend(list);
        choices.extend(choice(&source.label).or_else(|| choice(text)));
        if let Some(size) = SIZE_CATEGORIES.iter().find(|size| **size == label) {
            sizes.push((*size).to_string());
        }
        let moves = [
            "speed",
            "flight",
            "swim",
            "climb",
            "burrow",
            "slow and steady",
        ];
        if moves.iter().any(|word| label.contains(word)) {
            for (name, before) in [
                ("land", "base speed of "),
                ("land", "base land speed of "),
                ("burrow", "burrow speed of "),
                ("climb", "climb speed of "),
                ("fly", "fly speed of "),
                ("swim", "swim speed of "),
            ] {
                if let Some(feet) = feet_after(text, before) {
                    speeds.entry(name).or_default().push(feet);
                }
            }
        }
        let kind = label.strip_prefix("native ").unwrap_or(&label);
        if CREATURE_TYPES.contains(&kind) {
            types.push(kind.to_string());
            subtype_sets.extend(subtypes(text));
        }
        for sense in ["darkvision", "low-light vision", "scent"] {
            if label == sense {
                let range = (sense == "darkvision")
                    .then(|| feet_after(text, "up to ").or_else(|| feet_after(text, "range of ")))
                    .flatten();
                senses.insert(sense, range);
            }
        }
        if label == "languages" {
            languages.extend(names_after(text, "begin play speaking "));
            bonus.extend(names_after(text, "choose from the following: "));
        }
    }
    Read {
        abilities: agreed(abilities),
        ability_choice: agreed(choices),
        size: agreed(sizes),
        speeds: cast_iron_sort::map_of(
            speeds
                .into_iter()
                .filter_map(|(name, values)| Some((name, agreed(values)?))),
        ),
        creature_type: agreed(types),
        subtypes: agreed(subtype_sets),
        senses,
        languages: agreed(languages),
        bonus_languages: agreed(bonus),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn source(label: &str, text: &str) -> Source {
        Source {
            label: label.into(),
            text: text.into(),
        }
    }

    #[test]
    fn a_label_is_compared_without_its_tag_and_its_colon() {
        assert_eq!(label_key("Poison  Use (Ex):"), "poison use");
        assert_eq!(label_key("Keen Senses."), "keen senses");
        assert_eq!(label_key("Flight (Su)"), "flight");
    }

    #[test]
    fn the_sentence_shapes_of_a_race_are_read() {
        let read = read(&[
            source(
                "+2 Dexterity, +2 Wisdom, -2 Constitution:",
                "+2 Dexterity, +2 Wisdom, -2 Constitution: Text.",
            ),
            source("Medium", "Medium: Adlets are Medium creatures."),
            source(
                "Slow Speed",
                "Slow Speed: Adlets have a base speed of 20 feet.",
            ),
            source("Swim Speed", "They have a swim speed of 50 feet."),
            source(
                "Native Outsider:",
                "Native Outsider: They are outsiders with the native subtype.",
            ),
            source(
                "Darkvision",
                "Darkvision: They see in the dark up to 60 feet.",
            ),
            source(
                "Languages",
                "Languages: Adlets begin play speaking Common and Elven. They can choose from the following: Giant, Orc, and Sylvan.",
            ),
        ]);
        assert_eq!(
            read.abilities.unwrap().values(),
            [None, Some(2), Some(-2), None, Some(2), None]
        );
        assert_eq!(read.size.as_deref(), Some("medium"));
        assert_eq!(read.speeds, BTreeMap::from([("land", 20), ("swim", 50)]));
        assert_eq!(read.creature_type.as_deref(), Some("outsider"));
        assert_eq!(read.subtypes.unwrap(), ["native".to_string()].into());
        assert_eq!(read.senses, BTreeMap::from([("darkvision", Some(60))]));
        assert_eq!(read.languages.unwrap().len(), 2);
        assert_eq!(read.bonus_languages.unwrap().len(), 3);
    }

    #[test]
    fn native_outsiders_have_the_native_subtype_too() {
        assert_eq!(
            subtypes("Outsider: Tritons are native outsiders with the water subtype."),
            Some(["native".to_string(), "water".to_string()].into())
        );
        assert_eq!(
            subtypes("They are humanoids with the elf subtype."),
            Some(["elf".to_string()].into())
        );
    }

    #[test]
    fn a_sentence_of_another_shape_or_two_that_differ_give_no_value() {
        let read = read(&[
            source("+2 Strength:", "+2 Strength: Male."),
            source("+2 Charisma:", "+2 Charisma: Female."),
            source(
                "Languages",
                "They begin play speaking Common and their ethnic language.",
            ),
        ]);
        assert_eq!(read, Read::default());
        assert_eq!(choice("+2 to One Ability Score. Text."), Some(2));
    }
}
