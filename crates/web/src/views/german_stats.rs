//! Independent display vocabulary for printed stat rows. Match complete values
//! or known field grammars so prose, references and mechanics stay intact.
use cast_iron_schema::{Inline, stat_layout::Pair};

pub(super) fn localize(pair: &Pair, label: &str) -> Option<Vec<Inline>> {
    // A reference, marker or other rich inline belongs to the original renderer.
    let mut lines = vec![String::new()];
    for inline in &pair.value {
        match inline {
            Inline::Text { v } => lines.last_mut()?.push_str(v),
            Inline::Break if label == "Level" => lines.push(String::new()),
            _ => return None,
        }
    }
    let mut result = Vec::new();
    let mut changed = false;
    for line in lines {
        let translated = value(label, &line)?;
        changed |= translated != line;
        if !result.is_empty() {
            result.push(Inline::Break);
        }
        result.push(Inline::text(translated));
    }
    changed.then_some(result)
}

fn value(label: &str, english: &str) -> Option<String> {
    let term = match (label, english) {
        ("School", _) => return school(english),
        ("Level", _) => return levels(english),
        ("Casting time", "1 standard action") => "1 Standardaktion",
        ("Casting time", "1 full-round action") => "1 Volle Aktion",
        ("Casting time", "1 swift action") => "1 Schnelle Aktion",
        ("Casting time", "1 immediate action") => "1 Augenblickliche Aktion",
        ("Casting time", "1 move action") => "1 Bewegungsaktion",
        ("Range", "personal") => "Persönlich",
        ("Range", "touch") => "Berührung",
        ("Range", "close") => "Nah",
        ("Range", "medium") => "Mittel",
        ("Range", "long") => "Weit",
        ("Range", "unlimited") => "Unbegrenzt",
        ("Duration", "instantaneous") => "Augenblicklich",
        ("Duration", "permanent") => "Permanent",
        ("Duration", "concentration") => "Konzentration",
        ("Saving throw", "none") => "Keiner",
        ("Spell resistance", "none") => "Keine",
        ("Spell resistance", "yes") => "Ja",
        ("Spell resistance", "no") => "Nein",
        ("Saving throw", "Reflex half") => "Reflex, halbiert",
        ("Saving throw", "Reflex negates") => "Reflex, keine Wirkung",
        ("Saving throw", "Fortitude negates") => "Zähigkeit, keine Wirkung",
        ("Saving throw", "Will negates") => "Wille, keine Wirkung",
        ("Area", "cone-shaped burst") => "Kegelförmiger Ausbruch",
        ("Area", _) => {
            let feet = number(english.strip_suffix("-ft.-radius spread")?)?;
            return Some(format!("Ausbreitung mit {feet} Fuß Radius"));
        }
        ("Range" | "Speed", _) => return distance(english),
        ("Casting time" | "Duration", _) => return time(english),
        _ => return None,
    };
    Some(term.into())
}

fn school(english: &str) -> Option<String> {
    let (head, descriptor) = english
        .split_once(" [")
        .map_or((english, None), |(head, tail)| (head, Some(tail)));
    let (name, subschool) = head
        .split_once(" (")
        .map_or((head, None), |(head, tail)| (head, Some(tail)));
    let mut german = match name {
        "abjuration" => "Bannmagie",
        "conjuration" => "Beschwörung",
        "divination" => "Erkenntnismagie",
        "enchantment" => "Verzauberung",
        "evocation" => "Hervorrufung",
        "illusion" => "Illusion",
        "necromancy" => "Nekromantie",
        "transmutation" => "Verwandlung",
        "universal" => "Allgemein",
        _ => return None,
    }
    .to_owned();
    if let Some(subschool) = subschool {
        let term = match subschool.strip_suffix(')')? {
            "calling" => "Herbeirufung",
            "charm" => "Bezauberung",
            "compulsion" => "Zwang",
            "creation" => "Erschaffung",
            "figment" => "Einbildung",
            "glamer" => "Fehlgefühl",
            "healing" => "Heilung",
            "pattern" => "Täuschung",
            "phantasm" => "Phantom",
            "polymorph" => "Gestaltwandel",
            "scrying" => "Ausspähung",
            "shadow" => "Schatten",
            "summoning" => "Herbeizauberung",
            "teleportation" => "Teleportation",
            _ => return None,
        };
        german.push_str(&format!(" ({term})"));
    }
    if let Some(descriptors) = descriptor {
        let descriptors = descriptors.strip_suffix(']')?;
        let mut terms = Vec::new();
        for descriptor in descriptors.split(", ") {
            terms.push(match descriptor {
                "acid" => "Säure",
                "air" => "Luft",
                "chaotic" => "Chaotisch",
                "cold" => "Kälte",
                "darkness" => "Dunkelheit",
                "death" => "Tod",
                "earth" => "Erde",
                "electricity" => "Elektrizität",
                "evil" => "Böse",
                "fear" => "Furcht",
                "fire" => "Feuer",
                "force" => "Energie",
                "good" => "Gut",
                "language-dependent" => "Sprachabhängig",
                "lawful" => "Rechtschaffen",
                "light" => "Licht",
                "mind-affecting" => "Geistesbeeinflussend",
                "poison" => "Gift",
                "sonic" => "Schall",
                "water" => "Wasser",
                _ => return None,
            });
        }
        german.push_str(&format!(" [{}]", terms.join(", ")));
    }
    Some(german)
}

fn levels(english: &str) -> Option<String> {
    let (level, classes) = english.split_once(": ")?;
    level.parse::<u8>().ok().filter(|level| *level <= 9)?;
    let classes = classes
        .split(", ")
        .map(|class| match class {
            "Adept" => "Adept",
            "Arcanist" => "Arkanist",
            "Bard" => "Barde",
            "Bloodrager" => "Blutwüter",
            "Cleric" => "Kleriker",
            "Druid" => "Druide",
            "Magus" => "Kampfmagus",
            "Occultist" => "Okkultist",
            "Paladin" => "Paladin",
            "Ranger" => "Waldläufer",
            "Shaman" => "Schamane",
            "Sorcerer" => "Hexenmeister",
            "Witch" => "Hexe",
            "Wizard" => "Magier",
            // Expanded classes can appear beside Core Rulebook classes.
            _ => class,
        })
        .collect::<Vec<_>>();
    Some(format!("{level}: {}", classes.join(", ")))
}

fn number(text: &str) -> Option<&str> {
    (!text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit())).then_some(text)
}

fn distance(english: &str) -> Option<String> {
    let (feet, rest) = english.split_once(" ft.")?;
    let feet = number(feet)?;
    let german = match rest {
        "" => format!("{feet} Fuß"),
        "/level" => format!("{feet} Fuß pro Zauberstufe"),
        _ => {
            let increment = rest.strip_prefix(" + ")?.strip_suffix(" ft./level")?;
            format!("{feet} Fuß + {} Fuß pro Zauberstufe", number(increment)?)
        }
    };
    Some(german)
}

fn time(english: &str) -> Option<String> {
    let (amount, unit) = english.split_once(' ')?;
    let amount = number(amount)?;
    let (unit, per_level) = unit
        .strip_suffix("/level")
        .map_or((unit, ""), |unit| (unit, " pro Zauberstufe"));
    let unit = match unit {
        "round" => "Runde",
        "rounds" => "Runden",
        "minute" => "Minute",
        "minutes" => "Minuten",
        "hour" => "Stunde",
        "hours" => "Stunden",
        "day" => "Tag",
        "days" => "Tage",
        _ => return None,
    };
    Some(format!("{amount} {unit}{per_level}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use cast_iron_schema::headings::plain_text;

    #[test]
    fn spell_rows_keep_their_quantities_level_groups_and_qualifiers() {
        let school = Pair {
            value: vec![
                Inline::text("conjuration"),
                Inline::text(" (healing) [good, light]"),
            ],
            ..Pair::default()
        };
        assert_eq!(
            plain_text(&localize(&school, "School").unwrap()),
            "Beschwörung (Heilung) [Gut, Licht]"
        );

        let levels = Pair {
            value: vec![
                Inline::text("2: Bard"),
                Inline::Break,
                Inline::text("4: Cleric, Wizard"),
            ],
            ..Pair::default()
        };
        assert_eq!(
            localize(&levels, "Level").unwrap(),
            vec![
                Inline::text("2: Barde"),
                Inline::Break,
                Inline::text("4: Kleriker, Magier")
            ]
        );

        assert_eq!(
            value("Range", "40 ft. + 5 ft./level").as_deref(),
            Some("40 Fuß + 5 Fuß pro Zauberstufe")
        );
        assert_eq!(
            value("Duration", "2 rounds/level").as_deref(),
            Some("2 Runden pro Zauberstufe")
        );
    }

    #[test]
    fn illusion_subschools_have_distinct_german_terms() {
        for (english, german) in [
            ("illusion (figment)", "Illusion (Einbildung)"),
            ("illusion (glamer)", "Illusion (Fehlgefühl)"),
            ("illusion (pattern)", "Illusion (Täuschung)"),
        ] {
            let pair = Pair {
                value: vec![Inline::text(english)],
                ..Pair::default()
            };
            assert_eq!(plain_text(&localize(&pair, "School").unwrap()), german);
        }
    }

    #[test]
    fn unknown_values_and_rich_content_keep_the_original_rendering() {
        assert_eq!(value("Range", "15 ft. from the tallest gate"), None);
        assert_eq!(value("Effect", "40 ft."), None);
        assert_eq!(value("School", "illusion [see text]"), None);
        let marked = Pair {
            value: vec![Inline::Strong {
                c: vec![Inline::text("touch")],
            }],
            ..Pair::default()
        };
        assert_eq!(localize(&marked, "Range"), None);
    }
}
