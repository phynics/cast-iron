//! Which race rows the Favored Class Bonuses section of a class page shows (#942). The index names
//! a heading of each race entry; the printed text is read from that entry. The view is in
//! [`crate::views::favored_options`].

use cast_iron_schema::headings::{keyed_headings, section_end};
use cast_iron_schema::{Block, EntryId, FavoredClassOptions};

/// The races of one class: those that the active books keep, and how many they leave out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Listed {
    /// Each race with the heading keys of its options for the class, by race id.
    pub races: Vec<(EntryId, Vec<String>)>,
    pub hidden: usize,
}

/// `None` when the index names no race for `class`.
pub fn listed(
    index: &FavoredClassOptions,
    class: &EntryId,
    eligible: impl Fn(&EntryId) -> bool,
) -> Option<Listed> {
    let rows = index.of(class);
    if rows.is_empty() {
        return None;
    }
    let mut listed = Listed {
        races: Vec::new(),
        hidden: 0,
    };
    for run in rows.chunk_by(|a, b| a.0 == b.0) {
        let race = &run[0].0;
        if eligible(race) {
            let keys = run.iter().map(|row| row.1.clone()).collect();
            listed.races.push((race.clone(), keys));
        } else {
            listed.hidden += 1;
        }
    }
    Some(listed)
}

/// Where the heading with `key` sits among the top-level blocks of `body`.
pub fn heading_at(body: &[Block], key: &str) -> Option<usize> {
    let (heading, _) = keyed_headings(body)
        .into_iter()
        .find(|(_, found)| found.as_deref() == Some(key))?;
    body.iter().position(|block| std::ptr::eq(block, heading))
}

/// The blocks under the heading with `key`, without the heading. Empty for a key the body lacks.
pub fn option_blocks<'a>(body: &'a [Block], key: &str) -> &'a [Block] {
    heading_at(body, key).map_or(&[], |at| &body[at + 1..section_end(body, at)])
}

/// The index of the first block after the section of the heading with `key`: where the race list
/// goes. The end of the body when `key` is `None`.
pub fn list_position(body: &[Block], key: Option<&str>) -> usize {
    key.and_then(|key| heading_at(body, key))
        .map_or(body.len(), |at| section_end(body, at))
}

#[cfg(test)]
mod tests {
    use super::*;
    use cast_iron_schema::{Inline, ParagraphStyle};

    fn id(value: &str) -> EntryId {
        EntryId::parse(value).unwrap()
    }

    fn h(level: u8, title: &str, anchor: &str) -> Block {
        Block::Heading {
            level,
            anchor: Some(anchor.into()),
            content: vec![Inline::text(title)],
        }
    }

    fn p(text: &str) -> Block {
        Block::Paragraph {
            style: ParagraphStyle::Normal,
            content: vec![Inline::text(text)],
        }
    }

    #[test]
    fn a_race_is_one_row_and_an_inactive_one_is_counted() {
        let row = |race: &str, key: &str| (id(race), key.to_string());
        let index = FavoredClassOptions {
            classes: vec![(
                id("ref/class/rogue"),
                vec![
                    row("ref/race/dwarf", "rogue"),
                    row("ref/race/dwarf", "rogue-2"),
                    row("ref/race/elf", "rogue"),
                    row("ref/race/orc", "rogue"),
                ],
            )],
        };
        let found = listed(&index, &id("ref/class/rogue"), |race| {
            race.as_str() != "ref/race/elf"
        })
        .unwrap();
        assert_eq!(found.hidden, 1);
        assert_eq!(
            found.races,
            [
                (
                    id("ref/race/dwarf"),
                    vec!["rogue".to_string(), "rogue-2".to_string()]
                ),
                (id("ref/race/orc"), vec!["rogue".to_string()]),
            ]
        );
        // All hidden is still a list: the page says how many it left out.
        let none = listed(&index, &id("ref/class/rogue"), |_| false).unwrap();
        assert_eq!((none.races.len(), none.hidden), (0, 3));
        assert!(listed(&index, &id("ref/class/unchained-rogue"), |_| true).is_none());
    }

    #[test]
    fn an_option_ends_at_the_next_heading_of_its_level_or_above() {
        let body = vec![
            h(2, "Favored Class Options", "favored-class-options"),
            h(3, "Rogue", "rogue"),
            p("First."),
            h(4, "Note", "note"),
            p("Second."),
            h(3, "Wizard", "wizard"),
            p("Third."),
            h(2, "Racial Subtypes", "racial-subtypes"),
        ];
        assert_eq!(option_blocks(&body, "rogue"), &body[2..5]);
        assert_eq!(option_blocks(&body, "wizard"), &body[6..7]);
        assert!(option_blocks(&body, "bard").is_empty());
        assert_eq!(list_position(&body, Some("favored-class-options")), 7);
        assert_eq!(list_position(&body, Some("wizard")), 7);
        assert_eq!(list_position(&body, None), body.len());
    }
}
