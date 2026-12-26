//! `favored-class-options.json`: which race entries print a favored class option for a class, and
//! under which heading (#942).

use crate::printed_rows::Refusal;
use cast_iron_schema::headings::{keyed_headings, plain_text, section_end};
use cast_iron_schema::{Block, EntryId, EntryKind, FavoredClassOptions, RuleEntry};
use std::collections::BTreeMap;

/// The heading of a race entry that holds one heading per class.
const SECTION: &str = "favored class options";

/// The options of every class, from the race entries of `entries` (sorted by id). A heading names
/// its class by the class's exact title, case aside; any other heading gives no row and is listed
/// in `refused`.
pub fn read(entries: &[RuleEntry], refused: &mut Vec<Refusal>) -> FavoredClassOptions {
    let classes: BTreeMap<String, &EntryId> = entries
        .iter()
        .filter(|entry| entry.kind == EntryKind::Class)
        .map(|entry| (entry.title.to_lowercase(), &entry.id))
        .collect();
    let mut found: BTreeMap<&EntryId, Vec<(EntryId, String)>> = BTreeMap::new();
    for race in entries.iter().filter(|entry| entry.kind == EntryKind::Race) {
        let keyed = keyed_headings(&race.body);
        for (at, block) in race.body.iter().enumerate() {
            let Block::Heading { content, .. } = block else {
                continue;
            };
            if plain_text(content).trim().to_lowercase() != SECTION {
                continue;
            }
            for inner in &race.body[at + 1..section_end(&race.body, at)] {
                let Block::Heading { content, .. } = inner else {
                    continue;
                };
                let title = plain_text(content).trim().to_string();
                let key = keyed
                    .iter()
                    .find(|(heading, _)| std::ptr::eq(*heading, inner))
                    .and_then(|(_, key)| key.clone());
                match (classes.get(&title.to_lowercase()), key) {
                    (Some(class), Some(key)) => {
                        found.entry(class).or_default().push((race.id.clone(), key));
                    }
                    _ => refused.push(Refusal {
                        id: race.id.clone(),
                        label: "Favored Class Options".to_string(),
                        printed: title,
                        reason: "no class has this title",
                    }),
                }
            }
        }
    }
    FavoredClassOptions {
        classes: found
            .into_iter()
            .map(|(class, rows)| (class.clone(), rows))
            .collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cast_iron_schema::Inline;

    fn entry(id: &str, kind: EntryKind, title: &str, body: Vec<Block>) -> RuleEntry {
        RuleEntry {
            id: EntryId::parse(id).unwrap(),
            kind,
            title: title.into(),
            aon: None,
            source_ids: vec!["book".into()],
            sources: vec![],
            expanded_in: vec![],
            stat_sets: vec![],
            stat_terms: vec![],
            section: vec![],
            parent: None,
            body,
            fields: cast_iron_schema::TypedFields::None,
            tags: vec![],
            race_group: None,
            affliction: None,
            trap: None,
            weapon: None,
            armor: None,
            price_cp: None,
            links: vec![],
            provenance: vec![],
            license_refs: vec![],
            relations: vec![],
        }
    }

    fn heading(level: u8, title: &str, anchor: &str) -> Block {
        Block::Heading {
            level,
            anchor: Some(anchor.into()),
            content: vec![Inline::text(title)],
        }
    }

    fn text(value: &str) -> Block {
        Block::Paragraph {
            style: cast_iron_schema::ParagraphStyle::Normal,
            content: vec![Inline::text(value)],
        }
    }

    #[test]
    fn a_heading_of_the_section_names_its_class_by_title() {
        let entries = [
            entry("ref/class/bard", EntryKind::Class, "Bard", vec![]),
            entry("ref/class/rogue", EntryKind::Class, "Rogue", vec![]),
            entry(
                "ref/class/unchained-rogue",
                EntryKind::Class,
                "Unchained Rogue",
                vec![],
            ),
            entry(
                "ref/race/dwarf",
                EntryKind::Race,
                "Dwarf",
                vec![
                    // A heading of the same name outside the section is not an option.
                    heading(3, "Rogue", "rogue"),
                    heading(2, "Favored Class Options", "favored-class-options"),
                    text("Instead of receiving..."),
                    heading(3, "rogue", "rogue"),
                    text("Sneak attack."),
                    heading(3, "All", "all"),
                    text("A tail."),
                    heading(2, "Racial Subtypes", "racial-subtypes"),
                    heading(3, "Bard", "bard"),
                ],
            ),
            entry(
                "ref/race/elf",
                EntryKind::Race,
                "Elf",
                vec![heading(2, "Description", "description")],
            ),
        ];
        let mut refused = Vec::new();
        let built = read(&entries, &mut refused);
        // The second `rogue` anchor of the body has the suffixed key that the page gives it.
        assert_eq!(
            serde_json::to_string(&built).unwrap(),
            r#"{"classes":[["ref/class/rogue",[["ref/race/dwarf","rogue-2"]]]]}"#
        );
        assert_eq!(
            refused
                .iter()
                .map(|row| (row.id.as_str(), row.printed.as_str(), row.reason))
                .collect::<Vec<_>>(),
            [("ref/race/dwarf", "All", "no class has this title")]
        );
    }
}
