//! Presentation of the companion option group's printed stat sheets.

use crate::route::Route;
use cast_iron_schema::headings::{plain_text, slugify};
use cast_iron_schema::{
    Block, EntryId, EntryKind, Inline, ParagraphStyle, RuleEntry, StatRow, TypedFields,
};

pub const GROUP: &str = "animal-companion";
pub const LABEL: &str = "Animal companions";
pub const OVERVIEW: &str = "ref/sidekick/animal-companion";

pub fn list_route() -> Route {
    Route::browse_kind_facets(
        EntryKind::ClassOption,
        vec![("group".to_string(), GROUP.to_string())],
    )
}

pub fn overview_id() -> EntryId {
    EntryId::parse(OVERVIEW).expect("valid companion overview id")
}

pub fn is_list(kind: EntryKind, facets: &[(String, String)]) -> bool {
    kind == EntryKind::ClassOption
        && facets
            .iter()
            .any(|(field, value)| field == "group" && value == GROUP)
}

pub fn is_companion(entry: &RuleEntry) -> bool {
    matches!(&entry.fields, TypedFields::ClassOption(fields) if fields.group == GROUP)
}

fn paragraph(block: &Block) -> Option<&[Inline]> {
    match block {
        Block::Paragraph {
            style: ParagraphStyle::Normal,
            content,
        } => Some(content),
        _ => None,
    }
}

fn bold_text(inline: &Inline) -> Option<&str> {
    match inline {
        Inline::Strong { c } => match c.as_slice() {
            [Inline::Text { v }] => Some(v),
            _ => None,
        },
        _ => None,
    }
}

/// The corpus writes a companion row as a standalone bold label followed by a paragraph with
/// the literal bold field marker `Details:`. Values can hold rule links and other inline markup.
fn row(blocks: &[Block]) -> Option<(&str, &[Inline])> {
    let [label, detail, ..] = blocks else {
        return None;
    };
    let [label] = paragraph(label)? else {
        return None;
    };
    let (marker, value) = paragraph(detail)?.split_first()?;
    if bold_text(marker)? != "Details:" || value.is_empty() {
        return None;
    }
    Some((bold_text(label)?, value))
}

/// Put consecutive fields in a stat block. Headings, their anchors, and blocks outside each
/// run keep their source order. An entry with a different layout still renders its whole body.
pub fn stat_sheet(mut blocks: &[Block]) -> Vec<Block> {
    let mut body = Vec::new();
    while let Some((block, rest)) = blocks.split_first() {
        let mut rows = Vec::new();
        while let Some((label, value)) = row(blocks) {
            rows.push(StatRow {
                label: label.to_string(),
                value: crate::powers::trimmed(value),
            });
            blocks = &blocks[2..];
        }
        if rows.is_empty() {
            body.push(block.clone());
            blocks = rest;
        } else {
            body.push(Block::StatBlock { title: None, rows });
        }
    }
    body
}

/// Read size and speed from Starting Statistics and show the printed advancement heading.
pub fn summary(entry: &RuleEntry) -> Vec<String> {
    if !is_companion(entry) {
        return Vec::new();
    }
    let mut starting = false;
    let (mut size, mut speed, mut advancement) = (None, None, None);
    let mut read_stat = |label: &str, value: &[Inline]| {
        let fact = match label {
            "Size" => &mut size,
            "Speed" => &mut speed,
            _ => return,
        };
        let text = plain_text(value);
        if fact.is_none() && !text.trim().is_empty() {
            *fact = Some(text.trim().to_string());
        }
    };
    let mut body = entry.body.as_slice();
    while let Some((block, rest)) = body.split_first() {
        match block {
            Block::Heading { content, .. } => {
                let title = plain_text(content);
                let key = slugify(&title);
                starting = key == "starting-statistics";
                if advancement.is_none() && key.ends_with("-level-advancement") {
                    advancement = Some(title);
                }
            }
            Block::StatBlock { rows, .. } if starting => {
                for stat in rows {
                    read_stat(&stat.label, &stat.value);
                }
            }
            _ if starting => {
                if let Some((label, value)) = row(body) {
                    read_stat(label, value);
                }
            }
            _ => {}
        }
        body = rest;
    }
    [size, speed, advancement].into_iter().flatten().collect()
}
