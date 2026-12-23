//! Other names that a query may mean, looked up in titles only (#975).
//!
//! Every query word must match, so a reader who types more than the name (`weapon focus
//! (longsword)`, `+1 flaming burst`, `prone condition`), or another form of it (`wolves`,
//! `grappled`), loses the entry with that name. A lookup is a second, short set of words that
//! runs through the same postings and keeps only the documents that carry that name. It runs at
//! query time, so the serialized index does not change, and a query with none of these forms
//! pays only for this parse.

use crate::normalize;
use crate::store::DocMeta;
use crate::text::tokenize;

/// The conditions that have a rule entry of their own.
const CONDITIONS: [&str; 34] = [
    "bleed",
    "blinded",
    "broken",
    "confused",
    "cowering",
    "dazed",
    "dazzled",
    "dead",
    "deafened",
    "disabled",
    "dying",
    "energy drained",
    "entangled",
    "exhausted",
    "fascinated",
    "fatigued",
    "flat footed",
    "frightened",
    "grappled",
    "helpless",
    "incorporeal",
    "invisible",
    "nauseated",
    "panicked",
    "paralyzed",
    "petrified",
    "pinned",
    "prone",
    "shaken",
    "sickened",
    "stable",
    "staggered",
    "stunned",
    "unconscious",
];

/// The conditions that the rules print under another heading.
const CONDITIONS_ELSEWHERE: [(&str, &str); 2] = [
    ("grappled", "grapple conditions"),
    ("pinned", "grapple conditions"),
];

/// Plurals that no suffix rule turns into the name of a creature, a race, a class or an item.
const IRREGULAR_PLURALS: [(&str, &str); 8] = [
    ("dwarves", "dwarf"),
    ("elves", "elf"),
    ("knives", "knife"),
    ("mice", "mouse"),
    ("staves", "staff"),
    ("thieves", "thief"),
    ("werewolves", "werewolf"),
    ("wolves", "wolf"),
];

/// Which titles a lookup accepts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Fit {
    /// The title is exactly the words.
    Whole,
    /// The title is exactly the words, and the entry is a rule: a paladin mercy carries the name
    /// of the condition that it ends.
    WholeRule,
    /// The title holds every word.
    Holds,
}

/// One more name to look for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TitleLookup {
    /// Normalized words, at least one.
    pub(crate) words: Vec<String>,
    fit: Fit,
}

impl TitleLookup {
    fn new(words: &[String], fit: Fit) -> Self {
        Self {
            words: words.to_vec(),
            fit,
        }
    }

    pub(crate) fn fits(&self, doc: &DocMeta) -> bool {
        let title = normalize(&doc.title);
        match self.fit {
            Fit::Whole => title == self.words.join(" "),
            Fit::WholeRule => doc.kind.as_ref() == "rule" && title == self.words.join(" "),
            Fit::Holds => self
                .words
                .iter()
                .all(|word| title.split(' ').any(|held| held == word)),
        }
    }
}

/// Whether `name` (normalized) is a condition.
pub(crate) fn is_condition(name: &str) -> bool {
    CONDITIONS.contains(&name)
}

/// The other names that `text` may mean. Quotes ask for the exact words, so they add none.
pub(crate) fn title_lookups(text: &str) -> Vec<TitleLookup> {
    let mut lookups = Vec::new();
    if text.contains('"') {
        return lookups;
    }
    let words = tokenize(text);

    // `prone condition` names Prone; `grappled` names the section that prints it.
    let named: &[String] = match words.split_last() {
        Some((last, rest))
            if (last == "condition" || last == "conditions") && is_condition(&rest.join(" ")) =>
        {
            lookups.push(TitleLookup::new(rest, Fit::WholeRule));
            rest
        }
        _ => &words,
    };
    let named = named.join(" ");
    if let Some((_, heading)) = CONDITIONS_ELSEWHERE.iter().find(|(name, _)| *name == named) {
        lookups.push(TitleLookup::new(&tokenize(heading), Fit::WholeRule));
    }

    // `weapon focus (longsword)` names Weapon Focus, and `+1 flaming burst` names Flaming Burst.
    let (enhanced, name) = match without_enhancement(text) {
        Some(rest) => (true, rest),
        None => (false, text),
    };
    let before = name.rfind('(').map(|open| &name[..open]);
    if enhanced || before.is_some() {
        let name = tokenize(before.unwrap_or(name));
        if !name.is_empty() {
            lookups.push(TitleLookup::new(&name, Fit::Whole));
        }
        // `+1 flaming burst longsword`: the last word is the weapon.
        if enhanced && name.len() > 1 {
            lookups.push(TitleLookup::new(&name[..name.len() - 1], Fit::Whole));
        }
    }

    // `dire wolves` names Dire Wolf.
    let singular: Vec<String> = words
        .iter()
        .map(|word| {
            IRREGULAR_PLURALS
                .iter()
                .find(|(plural, _)| plural == word)
                .map_or_else(|| word.clone(), |(_, singular)| (*singular).to_owned())
        })
        .collect();
    if singular != words {
        lookups.push(TitleLookup::new(&singular, Fit::Holds));
    }
    lookups
}

/// The text after a leading enhancement bonus such as `+1`.
fn without_enhancement(text: &str) -> Option<&str> {
    let after = text.trim_start().strip_prefix('+')?;
    let rest = after.trim_start_matches(|c: char| c.is_ascii_digit());
    (rest.len() < after.len() && rest.starts_with(char::is_whitespace)).then_some(rest)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(text: &str) -> Vec<String> {
        title_lookups(text)
            .into_iter()
            .map(|lookup| lookup.words.join(" "))
            .collect()
    }

    #[test]
    fn an_ordinary_query_has_no_other_name() {
        for text in [
            "",
            "fire",
            "weapon focus",
            "cure light wounds",
            "stunned",
            "condition",
            "grapple condition",
            "+1",
            "1 minute",
            "\"weapon focus (longsword)\"",
            "(ex)",
        ] {
            assert!(names(text).is_empty(), "{text}: {:?}", names(text));
        }
    }

    #[test]
    fn a_choice_in_brackets_and_an_enhancement_bonus_are_left_out() {
        assert_eq!(names("weapon focus (longsword)"), ["weapon focus"]);
        assert_eq!(names("Weapon Focus (long"), ["weapon focus"]);
        assert_eq!(names("+1 flaming"), ["flaming"]);
        assert_eq!(names("+1 flaming burst"), ["flaming burst", "flaming"]);
        assert_eq!(
            names("+2 flaming burst longsword"),
            ["flaming burst longsword", "flaming burst"]
        );
    }

    #[test]
    fn a_condition_and_an_irregular_plural_name_their_entry() {
        assert_eq!(names("Prone condition"), ["prone"]);
        assert_eq!(names("flat-footed condition"), ["flat footed"]);
        assert_eq!(names("grappled"), ["grapple conditions"]);
        assert_eq!(names("pinned condition"), ["pinned", "grapple conditions"]);
        assert_eq!(names("dire wolves"), ["dire wolf"]);
        assert_eq!(names("Elves"), ["elf"]);
    }

    #[test]
    fn the_condition_table_is_normalized_and_covers_the_moved_names() {
        for name in CONDITIONS {
            assert_eq!(normalize(name), name);
        }
        for (name, heading) in CONDITIONS_ELSEWHERE {
            assert!(is_condition(name));
            assert_eq!(normalize(heading), heading);
        }
    }
}
