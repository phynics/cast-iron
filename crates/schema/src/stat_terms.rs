//! The short texts of the terms on a creature's stat lines (#1155).
//!
//! The compiler matches the names and writes them beside the body: [`StatLine`] in the entry, and
//! the texts once for the library in [`STAT_TERMS_FILE`]. They are no links of the entry, so they
//! add nothing to [`crate::RuleEntry::links`] or to the reverse links. The key and the file are
//! optional and additive.

use crate::headings::plain_text;
use crate::power::split_ability_tag;
use crate::{Block, EntryId, Inline, ParagraphStyle};
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::fmt;

pub const STAT_TERMS_FILE: &str = "stat-terms.json";

/// The longest sentence a note shows, in characters.
pub const SENTENCE_LIMIT: usize = 200;

/// The terms of one line, in the order of the line. `[block, label, terms]` in JSON.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StatLine(
    /// The index in the body of the block that draws the line.
    pub u32,
    /// The label as [`crate::stat_layout`] draws it.
    pub String,
    pub Vec<StatTerm>,
);

/// An id or a number in JSON.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum StatTerm {
    Entry(EntryId),
    /// The creature's own ability: the index of the block in the body that starts with its name.
    Own(u32),
}

impl Serialize for StatTerm {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            Self::Entry(id) => id.serialize(serializer),
            Self::Own(block) => serializer.serialize_u32(*block),
        }
    }
}

impl<'de> Deserialize<'de> for StatTerm {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Visitor;
        impl serde::de::Visitor<'_> for Visitor {
            type Value = StatTerm;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("an entry id or a block index")
            }
            fn visit_str<E: serde::de::Error>(self, id: &str) -> Result<StatTerm, E> {
                EntryId::parse(id).map(StatTerm::Entry).map_err(E::custom)
            }
            fn visit_u64<E: serde::de::Error>(self, block: u64) -> Result<StatTerm, E> {
                u32::try_from(block).map(StatTerm::Own).map_err(E::custom)
            }
        }
        deserializer.deserialize_any(Visitor)
    }
}

/// `stat-terms.json`: every entry that a line names, sorted by id.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct StatTexts {
    pub terms: Vec<StatText>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StatText {
    pub id: EntryId,
    /// What the note calls the term, when it is not the title of the entry.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
    /// Empty when no short text fits. The note then shows the name alone.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub text: String,
    /// `[publication, page]` for each book that prints the entry on a known page.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pages: Vec<(String, String)>,
}

/// The first sentence of `text`, when it is a complete one within [`SENTENCE_LIMIT`].
pub fn first_sentence(text: &str) -> Option<String> {
    let mut sentence = String::new();
    let mut length = 0;
    for (index, word) in text.split_whitespace().enumerate() {
        if index == 0 && matches!(word.to_ascii_lowercase().as_str(), "see" | "also" | "refer") {
            return None;
        }
        length += word.chars().count() + usize::from(index > 0);
        if length > SENTENCE_LIMIT {
            return None;
        }
        if index > 0 {
            sentence.push(' ');
        }
        sentence.push_str(word);
        let end = word.trim_end_matches(['"', '”', '’']);
        if end.ends_with("...") || end.ends_with('…') {
            return None;
        }
        if end.ends_with(['.', '!', '?']) && !abbreviation(end) {
            return (index >= 3).then_some(sentence);
        }
    }
    None
}

fn abbreviation(word: &str) -> bool {
    let Some(stem) = word.strip_suffix('.') else {
        return false;
    };
    let stem = stem
        .trim_start_matches(['(', '"', '“'])
        .rsplit('-')
        .next()
        .unwrap_or(stem);
    stem.len() == 1
        || matches!(
            stem,
            "e.g" | "i.e" | "ft" | "in" | "lb" | "lbs" | "p" | "pp" | "vs" | "etc"
        )
}

/// The name that the block at `at` starts with, without its colon and its ability tag: a paragraph
/// `**Snow Vision (Ex)** An akhlut …` or a heading of that form.
pub fn own_name(body: &[Block], at: usize) -> Option<String> {
    let printed = match body.get(at)? {
        Block::Heading { content, .. } => plain_text(content),
        Block::Paragraph {
            style: ParagraphStyle::Normal,
            content,
        } => match content.first()? {
            Inline::Strong { c } => plain_text(c),
            _ => return None,
        },
        _ => return None,
    };
    let name = split_ability_tag(printed.trim().trim_end_matches([':', '.'])).0;
    (!name.is_empty()).then(|| name.to_string())
}

/// The first sentence of the creature's own ability that starts at the block `at`.
pub fn own_text(body: &[Block], at: usize) -> Option<String> {
    let text = match body.get(at)? {
        Block::Heading { .. } => match body[at + 1..]
            .iter()
            .find(|block| !matches!(block, Block::StatBlock { .. }))?
        {
            Block::Paragraph { content, .. } => plain_text(content),
            _ => return None,
        },
        Block::Paragraph { content, .. } => plain_text(content.get(1..)?),
        _ => return None,
    };
    first_sentence(text.trim_start_matches([':', '.', ' ']))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_is_a_short_list_and_reads_back() {
        let line = StatLine(
            3,
            "Senses".into(),
            vec![
                StatTerm::Entry(EntryId::parse("ref/umr/scent").unwrap()),
                StatTerm::Own(12),
            ],
        );
        let json = serde_json::to_string(&line).unwrap();
        assert_eq!(json, r#"[3,"Senses",["ref/umr/scent",12]]"#);
        assert_eq!(serde_json::from_str::<StatLine>(&json).unwrap(), line);
    }

    #[test]
    fn a_sentence_is_whole_or_absent() {
        assert_eq!(
            first_sentence("Moves up to 30 ft. in a round. Then it stops.").as_deref(),
            Some("Moves up to 30 ft. in a round.")
        );
        assert_eq!(first_sentence("See the text of the spell."), None);
        assert_eq!(first_sentence(&"word ".repeat(60)), None);
        assert_eq!(first_sentence("No full stop at the end"), None);
    }

    #[test]
    fn an_own_ability_has_the_name_and_the_first_sentence_of_its_paragraph() {
        let body = vec![Block::Paragraph {
            style: ParagraphStyle::Normal,
            content: vec![
                Inline::Strong {
                    c: vec![Inline::text("Snow Vision (Ex):")],
                },
                Inline::text(" An akhlut sees well in snow. It takes no penalties."),
            ],
        }];
        assert_eq!(own_name(&body, 0).as_deref(), Some("Snow Vision"));
        assert_eq!(
            own_text(&body, 0).as_deref(),
            Some("An akhlut sees well in snow.")
        );
        assert_eq!(own_name(&body, 1), None);
    }
}
