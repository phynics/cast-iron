//! The Spell Table of a class page (#1159). The corpus prints the spells per day as the last columns of
//! the class table, and the spells known, or prepared, as a table under a heading of its own. A reader
//! looks both up by the same class level, so the page has one part for them.

use crate::views::progression;
use cast_iron_schema::headings::{keyed_headings, plain_text};
use cast_iron_schema::{Block, Inline, Table};

/// The numbers of one printed table, in the columns of [`Numbers::columns`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpellSet {
    /// The name on the switch: `Per day`, `Known` or `Prepared`.
    pub name: &'static str,
    /// The name of the table: `Spells per day`.
    pub title: &'static str,
    /// The cells of each class level. `None` is a column that this table does not have.
    pub rows: Vec<Vec<Option<String>>>,
}

impl SpellSet {
    /// The numbers of the class level at `level` for a screen reader: `Per day: 1st 6, 2nd 4`.
    fn spoken(&self, columns: &[String], level: usize) -> String {
        let cells: Vec<String> = columns
            .iter()
            .zip(&self.rows[level])
            .filter_map(|(column, cell)| {
                let cell = cell.as_deref().filter(|cell| !is_dash(cell))?;
                Some(format!("{column} {cell}"))
            })
            .collect();
        match cells.is_empty() {
            true => format!("{}: none", self.name),
            false => format!("{}: {}", self.name, cells.join(", ")),
        }
    }
}

/// The spells of a class by class level and spell level.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Numbers {
    /// The spell levels: `0`, `1st` to `9th`.
    pub columns: Vec<String>,
    /// The class levels: `1st` to `20th`.
    pub levels: Vec<String>,
    /// Spells per day, then the spells known or prepared when the class prints them.
    pub sets: Vec<SpellSet>,
}

impl Numbers {
    /// What a screen reader hears when the reader picks a class level.
    pub fn spoken(&self, level: usize) -> String {
        let sets: Vec<String> = self
            .sets
            .iter()
            .map(|set| set.spoken(&self.columns, level))
            .collect();
        format!("Level {}. {}.", level + 1, sets.join(". "))
    }
}

/// What the part holds.
#[derive(Debug, Clone, PartialEq)]
pub enum Content {
    /// A class that prints numbers by spell level.
    Numbers(Numbers),
    /// A prestige class: the printed columns, as `+1 level of existing class`.
    Printed(Table),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Part {
    /// The index of the block that the part stands before: the one after the class table.
    pub at: usize,
    pub content: Content,
    /// The heading key that the second table had. Its address leads to the part.
    pub old_key: Option<String>,
}

pub fn is_dash(cell: &str) -> bool {
    matches!(cell, "-" | "–" | "—")
}

/// The headings of the second table, with its names.
const SECOND: [(&str, &str, &str); 2] = [
    ("Spells Known", "Known", "Spells known"),
    ("Spells Prepared", "Prepared", "Spells prepared"),
];

/// Takes the spells out of `body`: the spell columns of the class table, and the second table with its
/// heading. `None` leaves a body without spell columns as it is. `prestige` keeps the printed columns.
pub fn take(body: &[Block], prestige: bool) -> Option<(Vec<Block>, Part)> {
    let (core, part) = read(body, prestige)?;
    let mut rest = body.to_vec();
    rest[part.at - 1] = Block::Table(core);
    if matches!(&part.content, Content::Numbers(numbers) if numbers.sets.len() > 1) {
        rest.drain(part.at..part.at + 2);
    }
    Some((rest, part))
}

/// The worksheet reads the same columns as the class page without copying the rest of the entry.
pub(crate) fn read(body: &[Block], prestige: bool) -> Option<(Table, Part)> {
    let (table, split) = body
        .iter()
        .enumerate()
        .find_map(|(index, block)| match block {
            Block::Table(table) => progression::split(table).map(|split| (index, split)),
            _ => None,
        })?;
    let per_day = split.spells?;
    let at = table + 1;
    if prestige {
        let part = Part {
            at,
            content: Content::Printed(per_day),
            old_key: None,
        };
        return Some((split.core, part));
    }
    let second = second_table(body, at);
    let mut printed = vec![("Per day", "Spells per day", grid(&per_day)?)];
    let mut old_key = None;
    if let Some((name, title, key, second)) = second
        && let Some(second) = grid(second).filter(|second| second.levels == printed[0].2.levels)
    {
        printed.push((name, title, second));
        old_key = key;
    }
    let part = Part {
        at,
        content: Content::Numbers(join(printed)),
        old_key,
    };
    Some((split.core, part))
}

type Second<'a> = (&'static str, &'static str, Option<String>, &'a Table);

/// The table of spells known or prepared, when its heading is the block at `at`.
fn second_table(body: &[Block], at: usize) -> Option<Second<'_>> {
    let heading = body.get(at)?;
    let (Block::Heading { content, .. }, Block::Table(table)) = (heading, body.get(at + 1)?) else {
        return None;
    };
    let printed = plain_text(content);
    let (_, name, title) = SECOND
        .into_iter()
        .find(|(heading, ..)| printed.trim().eq_ignore_ascii_case(heading))?;
    let key = keyed_headings(body)
        .into_iter()
        .find(|(found, _)| std::ptr::eq(*found, heading))
        .and_then(|(_, key)| key);
    Some((name, title, key, table))
}

struct Grid {
    columns: Vec<String>,
    levels: Vec<String>,
    rows: Vec<Vec<String>>,
}

/// The text of a table with one header row that starts with `Level`. `None` for a cell with more than
/// text, such as a link or a footnote: the page then draws the printed table.
fn grid(table: &Table) -> Option<Grid> {
    let [head] = table.head.as_slice() else {
        return None;
    };
    if !table.foot.is_empty() || !table.caption.is_empty() {
        return None;
    }
    let texts = |row: &cast_iron_schema::TableRow| -> Option<Vec<String>> {
        row.cells
            .iter()
            .map(|cell| match cell.content.as_slice() {
                [] => Some(String::new()),
                [Inline::Text { v }] if cell.colspan == 1 && cell.rowspan == 1 => {
                    Some(v.trim().to_string())
                }
                _ => None,
            })
            .collect()
    };
    let mut columns = texts(head)?;
    if columns.is_empty() || columns.remove(0) != "Level" {
        return None;
    }
    let (mut levels, mut rows) = (Vec::new(), Vec::new());
    for row in &table.body {
        let mut cells = texts(row)?;
        if cells.len() != columns.len() + 1 {
            return None;
        }
        levels.push(cells.remove(0));
        rows.push(cells);
    }
    let known = columns
        .iter()
        .all(|name| progression::is_spell_header(name));
    (known && !levels.is_empty()).then_some(Grid {
        columns,
        levels,
        rows,
    })
}

/// Puts the tables on the same columns, from the lowest spell level to the highest.
fn join(printed: Vec<(&'static str, &'static str, Grid)>) -> Numbers {
    let mut columns: Vec<String> = Vec::new();
    for (.., grid) in &printed {
        for name in &grid.columns {
            if !columns.contains(name) {
                columns.push(name.clone());
            }
        }
    }
    // One digit leads each name.
    cast_iron_sort::sort(&mut columns);
    let levels = printed[0].2.levels.clone();
    let sets = printed
        .into_iter()
        .map(|(name, title, grid)| {
            let places: Vec<Option<usize>> = columns
                .iter()
                .map(|column| grid.columns.iter().position(|own| own == column))
                .collect();
            let rows = grid
                .rows
                .iter()
                .map(|row| {
                    places
                        .iter()
                        .map(|place| place.map(|place| row[place].clone()))
                        .collect()
                })
                .collect();
            SpellSet { name, title, rows }
        })
        .collect();
    Numbers {
        columns,
        levels,
        sets,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cast_iron_schema::{TableCell, TableRow};

    fn table(rows: &[&[&str]]) -> Table {
        let row = |cells: &&[&str], header| TableRow {
            cells: cells
                .iter()
                .map(|text| TableCell {
                    header,
                    colspan: 1,
                    rowspan: 1,
                    content: vec![Inline::text(*text)],
                })
                .collect(),
        };
        Table {
            caption: vec![],
            head: vec![row(&rows[0], true)],
            body: rows[1..].iter().map(|cells| row(cells, false)).collect(),
            foot: vec![],
        }
    }

    fn h(title: &str) -> Block {
        Block::Heading {
            level: 3,
            anchor: None,
            content: vec![Inline::text(title)],
        }
    }

    fn sorcerer(second: &str, known: &[&[&str]]) -> Vec<Block> {
        vec![
            h("Class Features and Spells Per Day"),
            Block::Table(table(&[
                &["Level", "Base Attack Bonus", "Special", "1st", "2nd"],
                &["1st", "+0", "Bloodline power", "3", "-"],
                &["2nd", "+1", "", "4", "1"],
            ])),
            h(second),
            Block::Table(table(known)),
            h("Class Features"),
        ]
    }

    const KNOWN: &[&[&str]] = &[
        &["Level", "0", "1st", "2nd"],
        &["1st", "4", "2", "-"],
        &["2nd", "5", "2", "1"],
    ];

    fn numbers(part: &Part) -> &Numbers {
        match &part.content {
            Content::Numbers(numbers) => numbers,
            Content::Printed(_) => panic!("the printed table"),
        }
    }

    #[test]
    fn both_tables_become_one_part_on_the_same_columns() {
        let (rest, part) = take(&sorcerer("Spells Known", KNOWN), false).unwrap();
        assert_eq!(part.at, 2);
        assert_eq!(part.old_key.as_deref(), Some("sec-spells-known"));
        assert_eq!(rest.len(), 3);
        assert_eq!(rest[2], h("Class Features"));
        // The class table keeps its other columns.
        let Block::Table(core) = &rest[1] else {
            panic!("the class table is gone");
        };
        let split = progression::split(core).expect("still a class table");
        assert_eq!((split.core.head[0].cells.len(), split.spells), (3, None));

        let numbers = numbers(&part);
        assert_eq!(numbers.columns, ["0", "1st", "2nd"]);
        assert_eq!(numbers.levels, ["1st", "2nd"]);
        let cell = |text: &str| Some(text.to_string());
        assert_eq!(numbers.sets[0].name, "Per day");
        assert_eq!(numbers.sets[0].rows[1], [None, cell("4"), cell("1")]);
        assert_eq!(numbers.sets[1].title, "Spells known");
        assert_eq!(numbers.sets[1].rows[1], [cell("5"), cell("2"), cell("1")]);
        assert_eq!(
            numbers.spoken(0),
            "Level 1. Per day: 1st 3. Known: 0 4, 1st 2."
        );
    }

    #[test]
    fn a_second_table_that_does_not_fit_stays_in_the_text() {
        let short = &KNOWN[..2];
        let (rest, part) = take(&sorcerer("Spells Known", short), false).unwrap();
        assert_eq!(
            (numbers(&part).sets.len(), part.old_key, rest.len()),
            (1, None, 5)
        );
        let (_, part) = take(&sorcerer("Spell Points", KNOWN), false).unwrap();
        assert_eq!(numbers(&part).sets.len(), 1);
    }

    #[test]
    fn a_prestige_class_keeps_the_printed_columns() {
        let body = [Block::Table(table(&[
            &["Level", "Base Attack Bonus", "Special", "Spells per Day"],
            &["1st", "+0", "", "+1 level of existing class"],
        ]))];
        let (_, part) = take(&body, true).unwrap();
        let Content::Printed(table) = part.content else {
            panic!("no printed table");
        };
        assert_eq!(table.head[0].cells.len(), 2);
        assert_eq!(part.at, 1);
    }

    #[test]
    fn a_class_without_spells_has_no_part() {
        let body = [Block::Table(table(&[
            &["Level", "Base Attack Bonus", "Special"],
            &["1st", "+1", "Bonus feat"],
        ]))];
        assert_eq!(take(&body, false), None);
        assert_eq!(take(&[h("Class Features")], false), None);
    }

    /// Every class of the library with spell columns gets its numbers, and no number is lost.
    #[test]
    fn every_class_of_the_library() {
        let classes = crate::race_summary::tests::library("class-");
        let mut second = Vec::new();
        let mut count = 0;
        for class in &classes {
            let spells = |block: &&Block| matches!(block, Block::Table(table) if progression::split(table).is_some_and(|split| split.spells.is_some()));
            let Some((rest, part)) = take(&class.body, false) else {
                assert!(
                    !class.body.iter().any(|block| spells(&block)),
                    "{}",
                    class.id
                );
                continue;
            };
            count += 1;
            let numbers = numbers(&part);
            assert_eq!(numbers.levels.len(), 20, "{}", class.id);
            assert_eq!(numbers.columns[numbers.columns.len() - 1].len(), 3);
            if let Some(set) = numbers.sets.get(1) {
                second.push(format!("{} {}", class.title, set.name));
            }
            let left = rest.iter().any(|block| match block {
                Block::Heading { content, .. } => {
                    let text = plain_text(content);
                    SECOND.iter().any(|(heading, ..)| text.trim() == *heading)
                }
                block => spells(&block),
            });
            assert!(!left, "{} keeps a spell table in its text", class.id);
        }
        if classes.is_empty() {
            return;
        }
        cast_iron_sort::sort(&mut second);
        assert_eq!(count, 28);
        assert_eq!(
            second,
            [
                "Arcanist Prepared",
                "Bard Known",
                "Bloodrager Known",
                "Hunter Known",
                "Inquisitor Known",
                "Medium Known",
                "Mesmerist Known",
                "Oracle Known",
                "Psychic Known",
                "Skald Known",
                "Sorcerer Known",
                "Spiritualist Known",
                "Summoner Known",
                "Unchained Summoner Known",
            ]
        );
    }
}
