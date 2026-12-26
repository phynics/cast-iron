//! The index of a long entry page (#1083): the rows that name its parts and features. The page
//! says what the rows are (`class_sections::index_rows` for a class); `views::page_index` draws
//! them, as the panel of a sticky bar or as a column beside the text.

use crate::route::Stop;

/// The fewest rows that an index has, the top of the page included. A page with less is short.
const MIN_ROWS: usize = 3;

/// What stands at the right of a row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Note {
    /// The level that the feature is gained at.
    Level(u8),
    /// How many items the part lists.
    Count(String),
}

/// One place of the page. The rows are in the order of the text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    /// Where the row leads. `None` is the top of the page.
    pub stop: Option<Stop>,
    pub name: String,
    /// The printed ability tag, such as `(Su)`.
    pub tag: Option<String>,
    pub note: Option<Note>,
    /// Whether the row is a feature of the part before it.
    pub nested: bool,
    /// Whether the reader put it on the page (#1104).
    pub chosen: bool,
}

impl Row {
    pub fn part(stop: Option<Stop>, name: impl Into<String>, note: Option<Note>) -> Self {
        Self {
            stop,
            name: name.into(),
            tag: None,
            note,
            nested: false,
            chosen: false,
        }
    }

    /// The name with its tag, as printed.
    pub fn printed(&self) -> String {
        match &self.tag {
            Some(tag) => format!("{} {tag}", self.name),
            None => self.name.clone(),
        }
    }
}

pub fn worth_an_index(rows: &[Row]) -> bool {
    rows.len() >= MIN_ROWS
}

/// The part and the feature of the row at `at`, for the bar.
pub fn place_name(rows: &[Row], at: usize) -> (String, Option<String>) {
    let Some(row) = rows.get(at) else {
        return Default::default();
    };
    if !row.nested {
        return (row.printed(), None);
    }
    let part = rows[..at].iter().rev().find(|row| !row.nested);
    (
        part.map(Row::printed).unwrap_or_default(),
        Some(row.printed()),
    )
}

/// The row that a stop of the address names. A link from search can name a feature by its printed
/// name in place of its anchor (#540).
pub fn row_of(rows: &[Row], stop: &Stop) -> Option<usize> {
    rows.iter()
        .position(|row| row.stop.as_ref() == Some(stop))
        .or_else(|| match stop {
            Stop::Anchor(name) => rows.iter().position(|row| row.nested && row.name == *name),
            Stop::Section(_) => None,
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::class_sections::Section;

    fn rows() -> Vec<Row> {
        vec![
            Row::part(None, "Cleric", None),
            Row::part(
                Some(Stop::Section(Section::Features)),
                "Class features",
                None,
            ),
            Row {
                stop: Some(Stop::Anchor("channel-energy".into())),
                name: "Channel Energy".into(),
                tag: Some("(Su)".into()),
                note: Some(Note::Level(1)),
                nested: true,
                chosen: false,
            },
            Row::part(Some(Stop::Anchor("sec-domains".into())), "Domains", None),
        ]
    }

    #[test]
    fn the_bar_names_the_part_and_the_feature() {
        let rows = rows();
        assert_eq!(place_name(&rows, 0), ("Cleric".into(), None));
        assert_eq!(
            place_name(&rows, 2),
            (
                "Class features".into(),
                Some("Channel Energy (Su)".to_string())
            )
        );
        assert_eq!(place_name(&rows, 3), ("Domains".into(), None));
        assert_eq!(place_name(&rows, 9), (String::new(), None));
    }

    #[test]
    fn an_address_finds_its_row_by_section_anchor_or_printed_name() {
        let rows = rows();
        assert_eq!(row_of(&rows, &Stop::Section(Section::Features)), Some(1));
        assert_eq!(
            row_of(&rows, &Stop::Anchor("channel-energy".into())),
            Some(2)
        );
        assert_eq!(
            row_of(&rows, &Stop::Anchor("Channel Energy".into())),
            Some(2)
        );
        assert_eq!(row_of(&rows, &Stop::Anchor("Domains".into())), None);
        assert_eq!(row_of(&rows, &Stop::Section(Section::Spells)), None);
    }
}
