//! Candidate spell fields for the format 5 audit (#134). Format 4 still reads `[fields]`.
//! Work on the original inlines: a break separates levels and final punctuation is data.

use crate::drift::split_on_break;
use crate::printed_rows::Refusal;
use crate::rule_lists::SCHOOLS;
use cast_iron_schema::headings::plain_text;
use cast_iron_schema::{Block, EntryId, Inline, SpellFields, SpellLevel};
use std::collections::{BTreeMap, BTreeSet};

// The order of the class lists in format 4, independent of the printed level groups.
// Bloodrager precedes Bard in every spell on both lists.
const CLASSES: &[&str] = &[
    "Adept",
    "Alchemist",
    "Antipaladin",
    "Arcanist",
    "Bloodrager",
    "Bard",
    "Cleric",
    "Druid",
    "Elementalist Wizard",
    "Hunter",
    "Inquisitor",
    "Investigator",
    "Magus",
    "Medium",
    "Mesmerist",
    "Occultist",
    "Oracle",
    "Paladin",
    "Psychic",
    "Ranger",
    "Red Mantis Assassin",
    "Sahirafiyun",
    "Shaman",
    "Skald",
    "Sorcerer",
    "Spiritualist",
    "Summoner",
    "Unchained Summoner",
    "Warpriest",
    "Witch",
    "Wizard",
];
const SUBSCHOOLS: &[&str] = &[
    "calling",
    "charm",
    "compulsion",
    "creation",
    "figment",
    "glamer",
    "healing",
    "pattern",
    "phantasm",
    "polymorph",
    "scrying",
    "shadow",
    "summoning",
    "teleportation",
];
const DESCRIPTORS: &[&str] = &[
    "acid",
    "air",
    "chaotic",
    "cold",
    "curse",
    "darkness",
    "death",
    "disease",
    "draconic",
    "earth",
    "electricity",
    "emotion",
    "evil",
    "fear",
    "fire",
    "force",
    "good",
    "haunted",
    "language-dependent",
    "lawful",
    "light",
    "meditative",
    "mind-affecting",
    "pain",
    "poison",
    "ruse",
    "shadow",
    "sonic",
    "water",
];

/// Map a printed label to the field it supplies. A school can also carry a subschool
/// and descriptors. Unrecognized labels are never silently accepted as effects.
pub fn field(label: &str) -> Option<&'static str> {
    Some(match label.to_ascii_lowercase().as_str() {
        "school" => "school",
        "subschool" => "subschools",
        "descriptors" => "descriptors",
        "level" => "levels",
        "casting time" => "casting_time",
        "components" => "components",
        "range" => "range",
        "duration" => "duration",
        "saving throw" => "saving_throw",
        "spell resistance" => "spell_resistance",
        "target" | "targets" | "area" | "effect" | "target or area" | "area or target"
        | "target or targets" => "effects",
        _ => return None,
    })
}

// The format 4 drift check historically compares all other rows as effects.
pub(crate) fn is_effect_or_unknown(label: &str) -> bool {
    matches!(field(label), Some("effects") | None)
}

fn levels(value: &[Inline]) -> Option<Vec<SpellLevel>> {
    let mut found = BTreeMap::new();
    for line in split_on_break(value) {
        let text = plain_text(line);
        let (level, classes) = text.split_once(':')?;
        let [digit @ b'0'..=b'9'] = level.trim().as_bytes() else {
            return None;
        };
        for class in classes.split(',').map(str::trim) {
            let position = CLASSES.iter().position(|&name| name == class)?;
            if found
                .insert(
                    position,
                    SpellLevel {
                        class: class.into(),
                        level: digit - b'0',
                    },
                )
                .is_some()
            {
                return None;
            }
        }
    }
    Some(found.into_values().collect())
}

fn names(text: &str, known: &[&str]) -> Option<Vec<String>> {
    let mut found = Vec::new();
    for part in text.split(',') {
        let word = part.trim().to_ascii_lowercase();
        if !known.contains(&word.as_str()) || found.contains(&word) {
            return None;
        }
        found.push(word);
    }
    Some(found)
}

// Brackets may qualify the school without stating a descriptor. An alternative
// names every possible descriptor, as in Fire Shield's "[fire or cold]".
fn bracket(text: &str) -> Option<Vec<String>> {
    if matches!(
        text,
        "variable"
            | "see text"
            | "see text for lesser planar ally"
            | "see text for lesser planar binding"
    ) {
        return Some(vec![]);
    }
    let text = text.strip_suffix(", see text").unwrap_or(text);
    if let Some((before, last)) = text.split_once(" or ") {
        let before = before.strip_suffix(',').unwrap_or(before);
        // Only alternatives are alphabetical in the library. Ordinary lists
        // keep their printed order (Gate has "creation, calling").
        let mut choices = names(&format!("{before}, {last}"), DESCRIPTORS)?;
        choices.sort();
        return Some(choices);
    }
    names(text, DESCRIPTORS)
}

fn school(text: &str) -> Option<SpellFields> {
    let mut fields = SpellFields::default();
    let mut base = text;
    if let Some((name, rest)) = base.split_once(" [") {
        fields.descriptors = bracket(rest.strip_suffix(']')?)?;
        base = name;
    }
    if base != "multiple (see text)" {
        if let Some((name, rest)) = base.split_once(" (") {
            fields.subschools = names(rest.strip_suffix(')')?, SUBSCHOOLS)?;
            base = name;
        }
        if !SCHOOLS.contains(&base) {
            return None;
        }
    }
    fields.school = base.into();
    Some(fields)
}

/// Derive the printed fields only. The summary belongs to the corpus. A caller
/// must reject a candidate with refusals, even if the other fields agree.
pub fn read(id: &EntryId, body: &[Block], refused: &mut Vec<Refusal>) -> SpellFields {
    let mut refuse = |label: &str, printed: &str, reason| {
        refused.push(Refusal {
            id: id.clone(),
            label: label.into(),
            printed: printed.into(),
            reason,
        });
    };
    let mut blocks = body.iter().filter_map(|block| match block {
        Block::StatBlock { rows, .. } => Some(rows),
        _ => None,
    });
    let (Some(rows), None) = (blocks.next(), blocks.next()) else {
        refuse("stat block", "", "expected one spell stat block");
        return SpellFields::default();
    };
    let mut fields = SpellFields::default();
    let mut seen = BTreeSet::new();
    // Read School first so a second source for a list is refused in either row order.
    for row in rows
        .iter()
        .filter(|r| r.label.eq_ignore_ascii_case("School"))
        .chain(
            rows.iter()
                .filter(|r| !r.label.eq_ignore_ascii_case("School")),
        )
    {
        let label = &row.label;
        let text = plain_text(&row.value);
        let Some(key) = field(label) else {
            refuse(label, &text, "unknown spell row");
            continue;
        };
        if !seen.insert(label.to_ascii_lowercase()) {
            refuse(label, &text, "duplicate spell row");
            continue;
        }
        if text.trim().is_empty() {
            refuse(label, &text, "empty spell row");
            continue;
        }
        match key {
            "school" => match school(&text) {
                Some(parsed) => fields = parsed,
                None => refuse(
                    label,
                    &text,
                    "unknown school, subschool, descriptor or note",
                ),
            },
            "levels" => match levels(&row.value) {
                Some(list) => fields.levels = list,
                None => refuse(
                    label,
                    &text,
                    "expected levels 0–9 and known, distinct classes",
                ),
            },
            "subschools" | "descriptors" => {
                let (list, known) = if key == "subschools" {
                    (&mut fields.subschools, SUBSCHOOLS)
                } else {
                    (&mut fields.descriptors, DESCRIPTORS)
                };
                if !list.is_empty() {
                    refuse(label, &text, "also stated in School");
                } else if let Some(values) = names(&text, known) {
                    *list = values;
                } else {
                    refuse(label, &text, "unknown or repeated value");
                }
            }
            "effects" => fields.effects.push((label.clone(), text)),
            "casting_time" => fields.casting_time = Some(text),
            "components" => fields.components = Some(text),
            "range" => fields.range = Some(text),
            "duration" => fields.duration = Some(text),
            "saving_throw" => fields.saving_throw = Some(text),
            "spell_resistance" => fields.spell_resistance = Some(text),
            _ => unreachable!(),
        }
    }
    for label in ["School", "Level"] {
        if !seen.contains(&label.to_ascii_lowercase()) {
            refuse(label, "", "missing required spell row");
        }
    }
    fields
}

#[cfg(test)]
mod tests {
    use super::*;
    use cast_iron_schema::StatRow;

    fn row(label: &str, text: &str) -> StatRow {
        StatRow {
            label: label.into(),
            value: vec![Inline::text(text)],
        }
    }

    fn read_rows(rows: Vec<StatRow>) -> (SpellFields, Vec<Refusal>) {
        let mut refused = vec![];
        let id = EntryId::parse("ref/spell/example").unwrap();
        let fields = read(&id, &[Block::StatBlock { title: None, rows }], &mut refused);
        (fields, refused)
    }

    #[test]
    fn levels_cross_breaks_in_class_order_and_effects_keep_links_text_and_order() {
        let mut level = row("Level", "0: Bard, Wizard");
        level.value.extend([
            Inline::Break,
            Inline::text("2: Bloodrager, Unchained Summoner"),
        ]);
        let mut target = row("Target or Area", "one ");
        target.value.push(Inline::Link {
            target: EntryId::parse("ref/rule/example").unwrap(),
            c: vec![Inline::text("object.")],
            anchor: None,
        });
        let (fields, refused) = read_rows(vec![
            row("School", "conjuration [see text]"),
            level,
            row("Subschool", "creation, calling"),
            row("Descriptors", "water, cold"),
            row("Casting Time", "1 round"),
            row("Components", "V, S"),
            row("Duration", "1 min."),
            row("Saving Throw", "none"),
            row("Spell Resistance", "no"),
            target,
            row("Effect", "two rays"),
        ]);
        assert!(refused.is_empty(), "{refused:?}");
        assert_eq!(
            fields,
            SpellFields {
                school: "conjuration".into(),
                subschools: vec!["creation".into(), "calling".into()],
                descriptors: vec!["water".into(), "cold".into()],
                levels: [
                    ("Bloodrager", 2),
                    ("Bard", 0),
                    ("Unchained Summoner", 2),
                    ("Wizard", 0)
                ]
                .map(|(class, level)| SpellLevel {
                    class: class.into(),
                    level
                })
                .into(),
                casting_time: Some("1 round".into()),
                components: Some("V, S".into()),
                range: None,
                duration: Some("1 min.".into()),
                saving_throw: Some("none".into()),
                spell_resistance: Some("no".into()),
                summary: None,
                effects: vec![
                    ("Target or Area".into(), "one object.".into()),
                    ("Effect".into(), "two rays".into())
                ],
            }
        );
    }

    #[test]
    fn school_can_hold_both_lists_or_a_note() {
        let drench = school("conjuration (Creation) [water]").unwrap();
        assert_eq!(drench.subschools, ["creation"]);
        assert_eq!(drench.descriptors, ["water"]);
        assert_eq!(
            school("evocation [fire or cold]").unwrap().descriptors,
            ["cold", "fire"]
        );
        assert_eq!(
            school("evocation [acid, cold, electricity, or fire]")
                .unwrap()
                .descriptors,
            ["acid", "cold", "electricity", "fire"]
        );
        assert_eq!(
            school("transmutation [curse, see text]")
                .unwrap()
                .descriptors,
            ["curse"]
        );
        assert!(
            school("transmutation [variable]")
                .unwrap()
                .descriptors
                .is_empty()
        );
        assert_eq!(
            school("multiple (see text)").unwrap().school,
            "multiple (see text)"
        );
        for bad in [
            "evocaton",
            "conjuration (creates)",
            "evocation [flame]",
            "evocation [fire",
            "illusion [fire, fire]",
        ] {
            assert!(school(bad).is_none(), "{bad}");
        }
    }

    #[test]
    fn a_bad_level_line_refuses_the_entire_list() {
        for bad in [
            "Wizard 2",
            "10: Bard",
            "+1: Bard",
            "3: Wzard",
            "2: Bard,",
            "2: Wizard",
        ] {
            let mut level = row("Level", "1: Wizard");
            level.value.extend([Inline::Break, Inline::text(bad)]);
            let (fields, refused) = read_rows(vec![row("School", "illusion"), level]);
            assert!(fields.levels.is_empty(), "{bad}");
            assert_eq!(refused.len(), 1);
            assert_eq!(refused[0].label, "Level");
            assert!(refused[0].printed.contains(bad));
        }
    }

    #[test]
    fn reports_every_conflict_blank_and_unknown_without_inventing_effects() {
        let (fields, refused) = read_rows(vec![
            row("Descriptors", "fire"),
            row("School", "evocation [cold]"),
            row("Range", " "),
            row("range", "touch"),
            row("Targt", "you"),
        ]);
        assert_eq!(
            refused.iter().map(|r| r.label.as_str()).collect::<Vec<_>>(),
            ["Descriptors", "Range", "range", "Targt", "Level"]
        );
        assert!(fields.effects.is_empty());
        assert_eq!(fields.range, None);
    }
}
