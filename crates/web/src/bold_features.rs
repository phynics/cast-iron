//! The features of a prestige class (#1122). The corpus prints each one as a paragraph that starts
//! with a bold name, `**Hail of Arrows (Su):** …`, and not under a heading as a base class does. The
//! paragraph gets the anchor that a heading would have, so the index of the page can lead to it. The
//! text and its look stay.
//!
//! Not every bold name is a feature. The options that a feature lists look the same, and the class
//! table tells them apart: it holds no option.

use crate::page_index::{Note, Row};
use crate::route::Stop;
use crate::views::progression;
use cast_iron_schema::headings::{RESERVED_ANCHOR_KEYS, heading_keys, plain_text, slugify};
use cast_iron_schema::power::split_ability_tag;
use cast_iron_schema::{Block, Inline, ParagraphStyle};

/// One paragraph that the index names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Named {
    /// The index of the paragraph in the body.
    pub at: usize,
    /// The anchor in the address. It comes from the name alone, so new text elsewhere on the page
    /// does not change it.
    pub key: String,
    name: String,
    tag: Option<String>,
    level: Option<u8>,
    /// Whether the class table holds the name.
    in_table: bool,
}

impl Named {
    /// A paragraph that only needs an address: no index lists it.
    pub fn place(at: usize, key: String) -> Self {
        Self {
            at,
            key,
            name: String::new(),
            tag: None,
            level: None,
            in_table: false,
        }
    }

    pub fn row(&self) -> Row {
        let mut row = Row::part(
            Some(Stop::Anchor(self.key.clone())),
            &self.name,
            self.level.map(Note::Level),
        );
        row.tag.clone_from(&self.tag);
        // What an `Ex-Envoy` loses is no feature. Other classes print it under a heading of its own.
        row.nested = !self.name.starts_with("Ex-");
        row
    }
}

/// The name of a paragraph that starts with one, `**Name:** text`, without its colon.
///
/// A paragraph with more than one such name is a list of choices (`**Lawful:** … **Chaotic:** …`).
fn label(block: &Block) -> Option<String> {
    let Block::Paragraph {
        style: ParagraphStyle::Normal,
        content,
    } = block
    else {
        return None;
    };
    let named = |inline: &Inline| match inline {
        Inline::Strong { c } => plain_text(c)
            .trim_end()
            .strip_suffix(':')
            .map(|name| name.trim().to_string()),
        _ => None,
    };
    let (first, rest) = content.split_first()?;
    let name = named(first)?;
    (!name.is_empty() && !rest.iter().any(|inline| named(inline).is_some())).then_some(name)
}

/// A name as the text and the class table both write it: `Hail of arrows (1/day)` is `hail of arrows`.
fn plain_name(printed: &str) -> String {
    printed
        .split('(')
        .next()
        .unwrap_or_default()
        .trim()
        .replace('\u{2019}', "'")
        .to_lowercase()
}

/// Whether an item of the Special column names the feature `name`: `+2d6 sneak attack`, `2nd favored
/// port` and `Bonus feats` do for `sneak attack`, `favored port` and `bonus feat`.
fn names(item: &str, name: &str) -> bool {
    let is_number = |word: &str| word.starts_with(|c: char| c == '+' || c.is_ascii_digit());
    let item = match item.split_once(' ') {
        Some((first, rest)) if is_number(first) => rest,
        _ => item,
    };
    let singular = |text: &str| text.strip_suffix('s').unwrap_or(text).to_string();
    // `Sneak attack +1d6`: the amount follows the name.
    let words: Vec<&str> = item.split(' ').collect();
    let end = (1..words.len())
        .find(|&at| is_number(words[at]))
        .unwrap_or(words.len());
    singular(&words[..end].join(" ")) == singular(name)
}

/// The Special column of the class table: each level with its items.
fn specials(body: &[Block]) -> Vec<(u8, Vec<String>)> {
    let Some(table) = body.iter().find_map(|block| match block {
        Block::Table(table) => progression::split(table).map(|split| split.core),
        _ => None,
    }) else {
        return Vec::new();
    };
    let Some(column) = table.head.first().and_then(|head| {
        head.cells
            .iter()
            .position(|cell| plain_text(&cell.content).trim() == "Special")
    }) else {
        return Vec::new();
    };
    table
        .body
        .iter()
        .filter_map(|row| {
            let level = plain_text(&row.cells.first()?.content);
            let level = level.trim().trim_end_matches(char::is_alphabetic);
            let items = plain_text(&row.cells.get(column)?.content);
            Some((
                level.parse().ok()?,
                items.split([',', ';']).map(plain_name).collect(),
            ))
        })
        .collect()
}

/// The features in the `Class Features` part of `body`, in the order of the text. `body` must be the
/// slice that the page renders.
///
/// Two or more names in a row that the class table lacks, after one that it holds, are the options of
/// that feature: the endowments of an Envoy of Balance. One such name alone is a feature that the
/// table spells in another way.
pub fn read(body: &[Block]) -> Vec<Named> {
    let level_of = |block: &Block| match block {
        Block::Heading { level, .. } => Some(*level),
        _ => None,
    };
    let Some(top) = body.iter().filter_map(level_of).min() else {
        return Vec::new();
    };
    let is_start = |block: &Block| {
        matches!(block, Block::Heading { level, content, .. } if *level == top
            && plain_text(content).trim().to_lowercase().starts_with("class features"))
    };
    let Some(start) = body.iter().position(is_start) else {
        return Vec::new();
    };
    let specials = specials(body);
    let part = body[start + 1..]
        .iter()
        .take_while(|block| level_of(block) != Some(top));
    let mut found: Vec<Named> = Vec::new();
    for (at, block) in part.enumerate() {
        let Some(printed) = label(block) else {
            continue;
        };
        let (name, tag) = split_ability_tag(&printed);
        let wanted = plain_name(name);
        let level = specials
            .iter()
            .find(|(_, items)| items.iter().any(|item| names(item, &wanted)))
            .map(|(level, _)| *level);
        found.push(Named {
            at: start + 1 + at,
            key: slugify(name),
            name: name.to_string(),
            tag: tag.map(str::to_string),
            level,
            in_table: level.is_some(),
        });
    }
    let mut kept = without_options(found);
    let mut used: Vec<String> = heading_keys(body).into_iter().flatten().collect();
    used.extend(RESERVED_ANCHOR_KEYS.iter().map(|key| (*key).to_string()));
    for named in &mut kept {
        let base = named.key.clone();
        let mut number = 2;
        while used.contains(&named.key) {
            named.key = format!("{base}-{number}");
            number += 1;
        }
        used.push(named.key.clone());
    }
    kept
}

fn without_options(found: Vec<Named>) -> Vec<Named> {
    let mut kept: Vec<Named> = Vec::new();
    // How many of the last ones the table lacks, and whether it holds the one before them.
    let mut run = 0;
    for named in found {
        let ends_run = named.in_table || named.name.starts_with("Ex-");
        if ends_run {
            drop_run(&mut kept, run);
            run = 0;
        } else {
            run += 1;
        }
        kept.push(named);
    }
    drop_run(&mut kept, run);
    kept
}

/// Drops the last `run` names when they are options.
fn drop_run(kept: &mut Vec<Named>, run: usize) {
    let start = kept.len() - run;
    if run > 1
        && start
            .checked_sub(1)
            .is_some_and(|before| kept[before].in_table)
    {
        kept.truncate(start);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cast_iron_schema::{Table, TableCell, TableRow};

    fn h(level: u8, title: &str, anchor: Option<&str>) -> Block {
        Block::Heading {
            level,
            anchor: anchor.map(String::from),
            content: vec![Inline::text(title)],
        }
    }

    fn strong(text: &str) -> Inline {
        Inline::Strong {
            c: vec![Inline::text(text)],
        }
    }

    fn p(content: Vec<Inline>) -> Block {
        Block::Paragraph {
            style: ParagraphStyle::Normal,
            content,
        }
    }

    fn named(name: &str) -> Block {
        p(vec![strong(name), Inline::text(" At 1st level …")])
    }

    fn class_table(special: &[&str]) -> Block {
        let row = |cells: [&str; 3], header| TableRow {
            cells: cells
                .into_iter()
                .map(|text| TableCell {
                    header,
                    colspan: 1,
                    rowspan: 1,
                    content: vec![Inline::text(text)],
                })
                .collect(),
        };
        let body = special.iter().zip(1..);
        Block::Table(Table {
            caption: vec![],
            head: vec![row(["Level", "Base Attack Bonus", "Special"], true)],
            body: body
                .map(|(special, level)| row([&format!("{level}th"), "+0", special], false))
                .collect(),
            foot: vec![],
        })
    }

    fn page(special: &[&str], features: Vec<Block>) -> Vec<Block> {
        let mut body = vec![
            h(3, "Requirements", None),
            named("Base Attack Bonus:"),
            h(3, "Class Features", None),
            class_table(special),
            p(vec![Inline::text(
                "All of the following are class features.",
            )]),
        ];
        body.extend(features);
        body.push(h(3, "Ex-Templars", None));
        body.push(named("Atonement:"));
        body
    }

    /// Each row as text: an indent for a feature, the name with its tag, the level and the anchor.
    fn told(body: &[Block]) -> Vec<String> {
        read(body)
            .iter()
            .map(|named| {
                let row = named.row();
                let level = match row.note {
                    Some(Note::Level(level)) => format!(" @{level}"),
                    _ => String::new(),
                };
                let indent = if row.nested { "  " } else { "" };
                format!("{indent}{}{level} #{}", row.printed(), named.key)
            })
            .collect()
    }

    #[test]
    fn the_bold_names_of_the_features_part_are_rows_with_their_level() {
        let body = page(
            &[
                "Enhance arrows (magic)",
                "2nd favored port, +1d6 sneak attack",
                "Hail of Arrows",
                "Bonus feat, death\u{2019}s shroud +1",
            ],
            vec![
                named("Weapon and Armor Proficiency:"),
                named("Enhance Arrows (Su):"),
                p(vec![Inline::text("In addition, …")]),
                named("Favored Port (Ex):"),
                named("Sneak Attack:"),
                named("Hail of Arrows (Ex, Sp, or Su):"),
                named("Bonus Feats:"),
                named("Death's Shroud (Su):"),
                named("Ex-Archers:"),
            ],
        );
        assert_eq!(
            told(&body),
            [
                "  Weapon and Armor Proficiency #weapon-and-armor-proficiency",
                "  Enhance Arrows (Su) @1 #enhance-arrows",
                "  Favored Port (Ex) @2 #favored-port",
                "  Sneak Attack @2 #sneak-attack",
                "  Hail of Arrows (Ex, Sp, or Su) @3 #hail-of-arrows",
                "  Bonus Feats @4 #bonus-feats",
                "  Death's Shroud (Su) @4 #death-s-shroud",
                "Ex-Archers #ex-archers",
            ]
        );
        assert_eq!(read(&body)[0].at, 5);
    }

    #[test]
    fn a_name_is_not_half_of_another() {
        assert!(names("aura of law", "aura of law"));
        assert!(!names("aura of law", "aura"));
        assert!(!names("improved uncanny dodge", "uncanny dodge"));
        assert!(names(
            "+2 save bonus against poison",
            "save bonus against poison"
        ));
        assert!(names("damage reduction 3/-", "damage reduction"));
    }

    #[test]
    fn the_options_of_a_feature_are_no_rows() {
        let body = page(
            &["Endowment", "Twin Judgment"],
            vec![
                named("Endowment:"),
                named("Aligned Counter:"),
                named("Planar Parity:"),
                named("Twin Judgment:"),
                // One name that the table lacks is a feature that it spells in another way.
                named("Scales of Mortality:"),
            ],
        );
        let names: Vec<String> = read(&body).into_iter().map(|named| named.name).collect();
        assert_eq!(names, ["Endowment", "Twin Judgment", "Scales of Mortality"]);
        // Without a class table nothing tells them apart, and every name stays.
        let mut body = body;
        body.remove(3);
        assert_eq!(read(&body).len(), 5);
    }

    #[test]
    fn a_paragraph_with_several_names_and_other_bold_text_are_no_rows() {
        let body = page(
            &["Aligned strike"],
            vec![
                named("Aligned Strike (Su):"),
                p(vec![
                    strong("Lawful:"),
                    Inline::text(" axiomatic."),
                    Inline::Break,
                    strong("Chaotic:"),
                    Inline::text(" anarchic."),
                ]),
                p(vec![strong("Note"), Inline::text(" on the table")]),
                p(vec![Inline::text("See "), strong("Smite:")]),
                Block::Quote {
                    content: vec![named("Taunt:")],
                },
            ],
        );
        assert_eq!(told(&body), ["  Aligned Strike (Su) @1 #aligned-strike"]);
    }

    #[test]
    fn an_anchor_is_never_that_of_a_heading_or_of_another_name() {
        let mut body = page(&[], vec![named("Bond:"), named("Smite:"), named("Smite:")]);
        body.push(h(4, "Bond", Some("bond")));
        let keys: Vec<String> = read(&body).into_iter().map(|named| named.key).collect();
        assert_eq!(keys, ["bond-2", "smite", "smite-2"]);
    }

    /// The bold names that are no features, in every prestige class of the library: the options that
    /// a feature lists. When a new class fails here, read its text, then add its line or the rule
    /// that it needs. `--nocapture` prints every row.
    #[test]
    fn every_prestige_class_of_the_library() {
        const OPTIONS: &[(&str, &[&str])] = &[
            ("bloatmage", &["Aberrant"]),
            (
                "dawnflower-anchorite",
                &[
                    "Dervish Dance",
                    "Divine Light (Su)",
                    "Extra Invocations (Ex)",
                    "Focused Class Feature",
                    "Shining Servants",
                    "Solar Defense (Su)",
                    "Solar Weapons (Su)",
                    "Sun Blade (Su)",
                    "Sun's Mercy (Su)",
                ],
            ),
            (
                "envoy-of-balance",
                &[
                    "Aligned Annulment",
                    "Aligned Counter",
                    "Planar Parity",
                    "Spiritual Equilibrium",
                    "Twinned Channeling",
                    "Utterly Inscrutable",
                ],
            ),
            ("living-monolith", &["Ib Stone (Su)", "Ka Stone (Su)"]),
            (
                "rose-warden",
                &["Everbloom's Wrath (Sp)", "Holy Thorns (Su)", "Rogue Talent"],
            ),
            ("sentinel", &["Lawful"]),
            (
                "student-of-war",
                &["Defensive Stance", "Martial Stance", "Tactical Stance"],
            ),
        ];
        let classes = crate::race_summary::tests::library("prestige_class-");
        let mut rows = 0;
        for class in &classes {
            let found = read(&class.body);
            let slug = class.id.as_str().rsplit('/').next().unwrap();
            println!("{slug}\n{}", told(&class.body).join("\n"));
            assert!(found.len() > 1, "{slug} has no features");
            rows += found.len();
            // Every bold name of the part, a list of choices included.
            let start = class.body.iter().position(|block| {
                matches!(block, Block::Heading { content, .. }
                    if plain_text(content).starts_with("Class Features"))
            });
            let dropped: Vec<String> = class.body[start.unwrap()..]
                .iter()
                .enumerate()
                .skip(1)
                .take_while(|(_, block)| !matches!(block, Block::Heading { level: 3, .. }))
                .filter(|(at, _)| found.iter().all(|named| named.at != start.unwrap() + at))
                .filter_map(|(_, block)| match block {
                    Block::Paragraph { content, .. } => match content.first() {
                        Some(Inline::Strong { c }) => {
                            Some(plain_text(c).trim().trim_end_matches(':').to_string())
                        }
                        _ => None,
                    },
                    _ => None,
                })
                .collect();
            let expected = OPTIONS.iter().find(|(id, _)| *id == slug);
            assert_eq!(
                dropped,
                expected.map_or(&[][..], |(_, names)| names),
                "{slug}"
            );
        }
        assert!(classes.is_empty() || rows > 1000, "{rows} rows");
    }
}
