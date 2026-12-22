//! The labelled rows that a body prints, and the rows a reader refused.
//!
//! The printed text is the only copy of a value
//! (`docs/decisions/2026-12-22-body-owns-printed-values.md`), so the compiler reads typed values
//! from these rows. This module holds what every such reader needs; it knows no entry kind.

use cast_iron_schema::headings::plain_text;
use cast_iron_schema::{Block, EntryId, Inline};

/// One printed row: a stat block row, or a bold label of a paragraph that opens with one
/// (`**Save:** Fortitude DC 14`, `**Type** greater madness; **Save DC** 22`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    /// The label as printed, without the colon.
    pub label: String,
    /// The plain text of the value, one space between words, without end punctuation.
    pub value: String,
}

/// A row that a reader could not parse, so it gave no value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refusal {
    pub id: EntryId,
    pub label: String,
    pub printed: String,
    pub reason: &'static str,
}

/// The rows of the first version of an entry, in body order, in both forms. A heading or a
/// bold title paragraph that follows a row ends them: what follows states other values (a
/// madness prints its original rules below, and a drug the addiction that it causes).
pub fn rows(body: &[Block]) -> Vec<Row> {
    let mut found = Vec::new();
    for block in body {
        match block {
            Block::Heading { .. } if !found.is_empty() => break,
            Block::Paragraph { content, .. } if !found.is_empty() && is_title(content) => break,
            Block::StatBlock { rows, .. } => {
                found.extend(rows.iter().map(|row| Row {
                    label: row.label.trim().to_string(),
                    value: value_text(&row.value),
                }));
            }
            Block::Paragraph { content, .. }
                if matches!(content.first(), Some(Inline::Strong { .. })) =>
            {
                for (start, inline) in content.iter().enumerate() {
                    let Inline::Strong { c } = inline else {
                        continue;
                    };
                    let rest = &content[start + 1..];
                    let end = rest
                        .iter()
                        .position(|i| matches!(i, Inline::Break | Inline::Strong { .. }))
                        .unwrap_or(rest.len());
                    found.push(Row {
                        label: plain_text(c).trim().trim_end_matches(':').to_string(),
                        value: value_text(&rest[..end]),
                    });
                }
            }
            _ => {}
        }
    }
    found
}

/// A paragraph that is one bold text without a colon, such as `**Morgod Addiction**`.
fn is_title(content: &[Inline]) -> bool {
    matches!(content, [Inline::Strong { c }] if !plain_text(c).trim_end().ends_with(':'))
}

pub fn value_text(inlines: &[Inline]) -> String {
    plain_text(inlines)
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .trim_end_matches(['.', ',', ';'])
        .to_string()
}

/// The first row with one of `labels`, ignoring case.
pub fn row<'a>(rows: &'a [Row], labels: &[&str]) -> Option<&'a Row> {
    rows.iter().find(|row| {
        labels
            .iter()
            .any(|label| row.label.eq_ignore_ascii_case(label))
    })
}

/// A printed dash states that there is no value.
pub fn is_dash(value: &str) -> bool {
    matches!(value, "—" | "–" | "-")
}

/// Digits only: `u32::parse` also accepts a leading `+`.
pub fn number(text: &str) -> Option<u32> {
    text.bytes()
        .all(|b| b.is_ascii_digit())
        .then(|| text.parse().ok())
        .flatten()
}

/// An amount: `4`, `1d4` or `2d6+1`.
pub fn is_amount(text: &str) -> bool {
    let (text, bonus) = text.split_once('+').unwrap_or((text, "0"));
    let dice = match text.split_once('d') {
        Some((count, sides)) => number(count).is_some() && number(sides).is_some(),
        None => number(text).is_some(),
    };
    dice && number(bonus).is_some()
}

/// The rows of each stat block of a body.
pub fn stat_blocks(body: &[Block]) -> Vec<Vec<Row>> {
    body.iter()
        .filter_map(|block| match block {
            Block::StatBlock { rows, .. } => Some(
                rows.iter()
                    .map(|row| Row {
                        label: row.label.trim().to_string(),
                        value: value_text(&row.value),
                    })
                    .collect(),
            ),
            _ => None,
        })
        .collect()
}

/// The rows of one entry, or of one of its stat blocks, and the list of refused rows.
pub struct Reader<'a> {
    id: &'a EntryId,
    pub rows: Vec<Row>,
    refused: &'a mut Vec<Refusal>,
}

impl<'a> Reader<'a> {
    /// A reader of `rows`, which are rows of the entry `id`.
    pub fn new(id: &'a EntryId, rows: Vec<Row>, refused: &'a mut Vec<Refusal>) -> Self {
        Reader { id, rows, refused }
    }

    /// The first row with one of `labels`; a printed dash states that there is no value.
    pub fn row(&self, labels: &[&str]) -> Option<Row> {
        row(&self.rows, labels)
            .filter(|row| !is_dash(&row.value))
            .cloned()
    }

    pub fn refuse(&mut self, row: &Row, reason: &'static str) {
        self.refused.push(Refusal {
            id: self.id.clone(),
            label: row.label.clone(),
            printed: row.value.clone(),
            reason,
        });
    }

    /// The value that `parse` reads from `row`, or a refusal.
    pub fn parse<T>(
        &mut self,
        row: &Row,
        parse: impl FnOnce(&str) -> Option<T>,
        reason: &'static str,
    ) -> Option<T> {
        let value = parse(&row.value);
        if value.is_none() {
            self.refuse(row, reason);
        }
        value
    }

    /// [`Self::parse`] of the first row with one of `labels`, if the body prints one.
    pub fn value<T>(
        &mut self,
        labels: &[&str],
        parse: impl FnOnce(&str) -> Option<T>,
        reason: &'static str,
    ) -> Option<T> {
        let row = self.row(labels)?;
        self.parse(&row, parse, reason)
    }

    /// A value kept as printed, when `accepts` holds.
    pub fn text(
        &mut self,
        labels: &[&str],
        accepts: impl FnOnce(&str) -> bool,
        reason: &'static str,
    ) -> Option<String> {
        self.value(
            labels,
            |value| accepts(value).then(|| value.to_string()),
            reason,
        )
    }
}

/// The refused rows as a tab-separated file, ordered by entry id; the rows of one entry keep
/// the order in which the reader asked for them.
pub fn refusals_tsv(refused: &[Refusal]) -> String {
    let mut sorted: Vec<&Refusal> = refused.iter().collect();
    sorted.sort_by(|a, b| a.id.cmp(&b.id));
    let mut out = String::from("entry\trow\tprinted\treason\n");
    for refusal in sorted {
        let printed = refusal.printed.replace(['\t', '\n'], " ");
        out.push_str(&format!(
            "{}\t{}\t{printed}\t{}\n",
            refusal.id, refusal.label, refusal.reason
        ));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use cast_iron_schema::{ParagraphStyle, StatRow};

    fn strong(text: &str) -> Inline {
        Inline::Strong {
            c: vec![Inline::text(text)],
        }
    }

    fn paragraph(content: Vec<Inline>) -> Block {
        Block::Paragraph {
            style: ParagraphStyle::Normal,
            content,
        }
    }

    fn found(body: &[Block]) -> Vec<(String, String)> {
        rows(body)
            .into_iter()
            .map(|row| (row.label, row.value))
            .collect()
    }

    fn pair(label: &str, value: &str) -> (String, String) {
        (label.into(), value.into())
    }

    #[test]
    fn both_forms_give_rows() {
        let block = Block::StatBlock {
            title: None,
            rows: vec![StatRow {
                label: "Save".into(),
                value: vec![Inline::text("Fortitude DC 14,")],
            }],
        };
        assert_eq!(found(&[block]), [pair("Save", "Fortitude DC 14")]);
        let line = paragraph(vec![
            strong("Type"),
            Inline::text(" greater madness; "),
            strong("Save DC"),
            Inline::text(" 22"),
            Inline::Break,
            strong("Onset:"),
            Inline::text(" 1\nday"),
        ]);
        assert_eq!(
            found(&[line]),
            [
                pair("Type", "greater madness"),
                pair("Save DC", "22"),
                pair("Onset", "1 day"),
            ]
        );
    }

    #[test]
    fn a_bold_title_after_a_row_ends_the_first_version() {
        let body = [
            paragraph(vec![strong("Type:"), Inline::text(" ingested")]),
            paragraph(vec![strong("Morgod Addiction")]),
            paragraph(vec![strong("Onset:"), Inline::text(" 1 day")]),
        ];
        assert_eq!(found(&body), [pair("Type", "ingested")]);
    }

    #[test]
    fn a_heading_after_a_row_ends_the_first_version() {
        let body = [
            Block::Heading {
                level: 2,
                anchor: None,
                content: vec![Inline::text("Before")],
            },
            paragraph(vec![strong("Type:"), Inline::text(" poison")]),
            paragraph(vec![Inline::text("Prose with a "), strong("bold")]),
            Block::Heading {
                level: 3,
                anchor: None,
                content: vec![Inline::text("Original rules")],
            },
            paragraph(vec![strong("Onset:"), Inline::text(" 1 day")]),
        ];
        assert_eq!(found(&body), [pair("Type", "poison")]);
    }
}
