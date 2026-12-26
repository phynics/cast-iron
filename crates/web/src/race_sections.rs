//! The text of a race page in its parts (#1084): each standard racial trait gets a heading of its
//! own, and the page's index names them.
//!
//! The corpus prints the standard traits in one section, either as paragraphs that open with a bold
//! label (`**Darkvision:** …`) or, for a core race, as a list of links to the trait entries. The
//! page draws both in one form. Nothing is taken out: a label becomes the heading of its paragraph.
//!
//! A trait heading has an explicit anchor that starts with [`TRAIT_ANCHOR`], so no heading of the
//! corpus loses its key: `medium` is a class with a favored class option on the same page.

use crate::page_index::{Note, Row};
use crate::race_summary;
use crate::route::Stop;
use cast_iron_schema::headings::{keyed_headings, plain_text, slugify, split_heading_tag};
use cast_iron_schema::{Block, EntryId, FeatureFact, Inline, ParagraphStyle};

const TRAIT_ANCHOR: &str = "trait-";

/// The level of a part of the page, and of a trait in it.
const PART: u8 = 2;

/// A core race's list of links to its traits, with the text of each trait entry. The text is empty
/// when the library cannot read it: the heading then leads to the entry.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Listed {
    /// Where the list stands in the body.
    pub at: usize,
    pub traits: Vec<ListedTrait>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ListedTrait {
    pub id: EntryId,
    pub name: String,
    pub body: Vec<Block>,
}

/// One standard trait as the page prints it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Printed {
    /// The key of its heading.
    pub anchor: String,
    /// The heading without its ability tag.
    pub name: String,
    /// The text below the heading, without markup.
    pub text: String,
    /// The entry that the text comes from, on a core race.
    pub entry: Option<EntryId>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Layout {
    pub body: Vec<Block>,
    pub traits: Vec<Printed>,
}

impl Layout {
    /// The trait headings, for the renderer: they look like the features of a class.
    pub fn features(&self) -> Vec<FeatureFact> {
        self.traits
            .iter()
            .map(|item| FeatureFact {
                anchor: item.anchor.clone(),
                level: None,
            })
            .collect()
    }
}

/// Which of the parts that the page treats in its own way a heading opens.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Part {
    Standard,
    Alternate,
    Favored,
    Subtypes,
}

/// `Dwarf Racial Traits`, `Trox Alternate Racial Traits`, `Favored Class Options`.
fn part_of(heading: &str) -> Option<Part> {
    let heading = heading.trim();
    if heading.ends_with("Alternate Racial Traits") {
        Some(Part::Alternate)
    } else if heading.ends_with("Racial Traits") {
        Some(Part::Standard)
    } else if heading == "Favored Class Options" {
        Some(Part::Favored)
    } else if heading == "Racial Subtypes" {
        Some(Part::Subtypes)
    } else {
        None
    }
}

/// The page's body and the standard traits in it. `listed` is the list of links of a core race.
pub fn lay_out(body: &[Block], listed: Option<&Listed>) -> Layout {
    let mut out = Layout::default();
    let mut standard = false;
    // The start of the section's heading in the new body.
    let mut opened = 0;
    for (at, block) in raised(body).into_iter().enumerate() {
        if let Block::Heading { level, content, .. } = &block {
            if *level <= PART {
                standard = part_of(&plain_text(content)) == Some(Part::Standard);
                opened = out.body.len();
            }
            out.body.push(block);
            continue;
        }
        if let Some(listed) = listed.filter(|listed| listed.at == at) {
            for item in &listed.traits {
                let link = Inline::Link {
                    target: item.id.clone(),
                    anchor: None,
                    c: vec![Inline::text(&item.name)],
                };
                out.push_trait(vec![link], item.body.clone());
                if let Some(printed) = out.traits.last_mut() {
                    printed.entry = Some(item.id.clone());
                }
            }
            continue;
        }
        if !standard {
            out.body.push(block);
            continue;
        }
        match block {
            Block::Paragraph {
                style: ParagraphStyle::Normal,
                content,
            } => match labelled(&content) {
                Some((label, _)) if race_summary::is_scores(&label) => {
                    out.push_trait(
                        vec![Inline::text("Ability Scores")],
                        vec![paragraph(content)],
                    );
                }
                Some((label, rest)) => {
                    out.push_trait(vec![Inline::text(label)], vec![paragraph(rest)]);
                }
                // A monster book prints the look of the creature above its statistics. The corpus
                // has it after the last trait, where it would read as the text of that trait.
                None if out.traits.last().is_some_and(|t| t.name == "Languages") => {
                    out.body.insert(opened, paragraph(content));
                    opened += 1;
                }
                None => out.body.push(paragraph(content)),
            },
            Block::List { ordered, items } => match labelled_items(&items) {
                Some(found) => {
                    for (label, rest) in found {
                        out.push_trait(vec![Inline::text(label)], vec![paragraph(rest)]);
                    }
                }
                None => out.body.push(Block::List { ordered, items }),
            },
            other => out.body.push(other),
        }
    }
    out
}

impl Layout {
    fn push_trait(&mut self, heading: Vec<Inline>, blocks: Vec<Block>) {
        let (name, _) = split_heading_tag(&heading);
        let name = plain_text(&name).trim().to_string();
        let base = format!("{TRAIT_ANCHOR}{}", slugify(&name));
        let mut anchor = base.clone();
        let mut number = 2;
        while self.traits.iter().any(|item| item.anchor == anchor) {
            anchor = format!("{base}-{number}");
            number += 1;
        }
        self.body.push(Block::Heading {
            level: PART + 1,
            anchor: Some(anchor.clone()),
            content: heading,
        });
        self.traits.push(Printed {
            anchor,
            name,
            text: text_of(&blocks),
            entry: None,
        });
        self.body.extend(blocks);
    }
}

fn paragraph(content: Vec<Inline>) -> Block {
    Block::Paragraph {
        style: ParagraphStyle::Normal,
        content,
    }
}

fn text_of(blocks: &[Block]) -> String {
    blocks
        .iter()
        .filter_map(|block| match block {
            Block::Paragraph { content, .. } => Some(plain_text(content)),
            _ => None,
        })
        .collect::<Vec<_>>()
        .join(" ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// Most races print the headings before `Favored Class Options` one level below it. They are parts
/// of the page like it, so they move up. A keyed heading keeps its key: a key has no level.
fn raised(body: &[Block]) -> Vec<Block> {
    let mut body = body.to_vec();
    let end = body
        .iter()
        .position(|block| matches!(block, Block::Heading { level, .. } if *level <= PART))
        .unwrap_or(body.len());
    for block in &mut body[..end] {
        if let Block::Heading { level, .. } = block {
            *level -= 1;
        }
    }
    body
}

/// `**Darkvision:** Trox can see …`: the label without its colon, and the text after it.
fn labelled(content: &[Inline]) -> Option<(String, Vec<Inline>)> {
    let [Inline::Strong { c }, rest @ ..] = content else {
        return None;
    };
    let label = plain_text(c);
    let label = label.trim().trim_end_matches([':', '.']).trim_end();
    if label.is_empty() || plain_text(rest).trim().is_empty() {
        return None;
    }
    let mut rest = rest.to_vec();
    if let Some(Inline::Text { v }) = rest.first_mut() {
        *v = v.trim_start_matches([':', ' ']).to_string();
    }
    Some((label.to_string(), rest))
}

/// The traits of a race that prints them as the items of a list.
fn labelled_items(items: &[Vec<Block>]) -> Option<Vec<(String, Vec<Inline>)>> {
    items
        .iter()
        .map(|item| match item.as_slice() {
            [Block::Paragraph { content, .. }] => labelled(content),
            _ => None,
        })
        .collect()
}

/// The rows of the page's index, in the order of the text. `alternates` is the number of traits in
/// the panel below the text, and the anchor of the panel.
pub fn index_rows(title: &str, body: &[Block], alternates: Option<(usize, &str)>) -> Vec<Row> {
    let count = |n: usize| Note::Count(crate::fmt::count(n));
    let mut rows = vec![Row::part(None, title, None)];
    let mut favored = false;
    for (block, key) in keyed_headings(body) {
        let Block::Heading { level, content, .. } = block else {
            continue;
        };
        let Some(key) = key else { continue };
        let printed = plain_text(content).trim().to_string();
        if *level <= PART {
            let part = part_of(&printed);
            favored = part == Some(Part::Favored);
            let after = || {
                let at = body.iter().position(|found| std::ptr::eq(found, block));
                section_after(body, at.map_or(body.len(), |at| at + 1))
            };
            let (name, note) = match part {
                Some(Part::Standard) => ("Racial traits".to_string(), None),
                Some(Part::Alternate) => (
                    "Alternate traits".to_string(),
                    Some(bold_names(after())).filter(|n| *n > 0).map(count),
                ),
                Some(Part::Favored) => (
                    "Favored class options".to_string(),
                    Some(subheadings(after())).filter(|n| *n > 0).map(count),
                ),
                Some(Part::Subtypes) => (
                    "Racial subtypes".to_string(),
                    Some(subheadings(after())).filter(|n| *n > 0).map(count),
                ),
                None => (printed, None),
            };
            rows.push(Row::part(Some(Stop::Anchor(key)), name, note));
        } else if *level == PART + 1 && !favored {
            let (name, tag) = split_heading_tag(content);
            rows.push(Row {
                stop: Some(Stop::Anchor(key)),
                name: plain_text(&name).trim().to_string(),
                tag,
                note: None,
                nested: true,
                chosen: false,
            });
        }
    }
    if let Some((n, anchor)) = alternates {
        let stop = Some(Stop::Anchor(anchor.to_string()));
        rows.push(Row::part(stop, "Alternate traits", Some(count(n))));
    }
    rows
}

/// The rows of the page's index with the alternate traits that are chosen (#1104). `shown` says what
/// stands for each printed trait: its own row or none, with the number of its alternates, and the
/// rows of the choices that stand there.
pub fn rows_with_choices(rows: Vec<Row>, shown: &[ShownTrait]) -> Vec<Row> {
    let mut out = Vec::with_capacity(rows.len());
    for mut row in rows {
        let place = match &row.stop {
            Some(Stop::Anchor(anchor)) => shown.iter().find(|item| item.anchor == *anchor),
            _ => None,
        };
        let Some(place) = place else {
            out.push(row);
            continue;
        };
        if !place.replaced {
            row.note =
                (place.alternates > 0).then(|| Note::Count(crate::fmt::count(place.alternates)));
            out.push(row);
        }
        out.extend(place.chosen.iter().map(|(anchor, name)| Row {
            stop: Some(Stop::Anchor(anchor.clone())),
            name: name.clone(),
            tag: None,
            note: None,
            nested: true,
            chosen: true,
        }));
    }
    out
}

/// What the index shows at a printed trait.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ShownTrait {
    pub anchor: String,
    pub replaced: bool,
    pub alternates: usize,
    /// The heading key and the name of each choice.
    pub chosen: Vec<(String, String)>,
}

/// The standard traits taken out of a body, for a page that draws them again when the reader picks
/// an alternate trait.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Parted {
    /// The body without the traits.
    pub body: Vec<Block>,
    /// Where traits stood in the body, and which ones.
    pub runs: Vec<(usize, std::ops::Range<usize>)>,
    /// The heading and the text of each trait.
    pub traits: Vec<(Vec<Inline>, Vec<Block>)>,
}

pub fn part(layout: &Layout) -> Parted {
    let mut out = Parted::default();
    let mut inside = false;
    for block in &layout.body {
        if let Block::Heading {
            anchor, content, ..
        } = block
        {
            inside = layout
                .traits
                .iter()
                .any(|item| anchor.as_ref() == Some(&item.anchor));
            if inside {
                let (at, n) = (out.body.len(), out.traits.len());
                out.traits.push((content.clone(), Vec::new()));
                match out.runs.last_mut() {
                    Some((known, range)) if *known == at => range.end = n + 1,
                    _ => out.runs.push((at, n..n + 1)),
                }
                continue;
            }
        }
        match out.traits.last_mut() {
            Some((_, text)) if inside => text.push(block.clone()),
            _ => out.body.push(block.clone()),
        }
    }
    out
}

/// The printed section of alternate traits, when a list of `titles` can stand for all of it: the
/// body without the section, and the key of its heading.
pub fn take_alternates(body: &[Block], titles: &[&str]) -> Option<(Vec<Block>, String)> {
    let (at, key) = keyed_headings(body).into_iter().find_map(|(block, key)| {
        let Block::Heading { level, content, .. } = block else {
            return None;
        };
        let is_part = *level <= PART && part_of(&plain_text(content)) == Some(Part::Alternate);
        let at = body.iter().position(|found| std::ptr::eq(found, block))?;
        is_part.then_some((at, key?))
    })?;
    let section = section_after(body, at + 1);
    let mut named = false;
    for block in section {
        match (block, opening_name(block)) {
            (Block::Heading { .. }, _) => named = false,
            (_, Some(name)) if titles.contains(&name.as_str()) => named = true,
            // More text of the trait before it.
            (_, None) if named => {}
            _ => return None,
        }
    }
    let mut rest = body.to_vec();
    rest.drain(at..at + 1 + section.len());
    Some((rest, key))
}

/// The bold name that opens a paragraph of an alternate trait. `**Sources:**` is no name.
fn opening_name(block: &Block) -> Option<String> {
    let Block::Paragraph { content, .. } = block else {
        return None;
    };
    let [Inline::Strong { c }, ..] = content.as_slice() else {
        return None;
    };
    let name = plain_text(c).trim().to_string();
    (!name.ends_with(':')).then_some(name)
}

/// The text of an alternate trait that stands only in the text of its race: under a heading with
/// its title, or in a paragraph that opens with it.
pub fn alternate_text(body: &[Block], title: &str) -> Vec<Block> {
    let heading = |block: &Block| match block {
        Block::Heading { level, content, .. } => {
            Some((*level, plain_text(content).trim() == title))
        }
        _ => None,
    };
    let headed = body.iter().enumerate().find_map(|(at, block)| {
        let (level, named) = heading(block)?;
        named.then_some((at, level))
    });
    if let Some((at, level)) = headed {
        let ends = |block: &&Block| heading(block).is_none_or(|(next, _)| next > level);
        return body[at + 1..].iter().take_while(ends).cloned().collect();
    }
    let Some(at) = body
        .iter()
        .position(|block| opening_name(block).as_deref() == Some(title))
    else {
        return Vec::new();
    };
    let mut out = Vec::new();
    if let Block::Paragraph { style, content } = &body[at] {
        let rest = content[1..].iter();
        out.push(Block::Paragraph {
            style: *style,
            content: rest.skip_while(|c| **c == Inline::Break).cloned().collect(),
        });
    }
    let more = |block: &&Block| heading(block).is_none() && opening_name(block).is_none();
    out.extend(body[at + 1..].iter().take_while(more).cloned());
    out
}

/// The blocks from `start` to the next part.
fn section_after(body: &[Block], start: usize) -> &[Block] {
    let rest = &body[start..];
    let end = rest
        .iter()
        .position(|block| matches!(block, Block::Heading { level, .. } if *level <= PART))
        .unwrap_or(rest.len());
    &rest[..end]
}

fn subheadings(section: &[Block]) -> usize {
    section
        .iter()
        .filter(|block| matches!(block, Block::Heading { level, .. } if *level == PART + 1))
        .count()
}

/// The traits that a section prints as `**Name** …` paragraphs.
fn bold_names(section: &[Block]) -> usize {
    section
        .iter()
        .filter(|block| {
            matches!(block, Block::Paragraph { content, .. }
                if matches!(content.first(), Some(Inline::Strong { .. })))
        })
        .count()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_traits_leave_the_body_and_know_their_place() {
        let layout = lay_out(&trox(), None);
        let parted = part(&layout);
        let at = parted.runs[0].0;
        assert_eq!(parted.runs, [(at, 0..3)]);
        assert_eq!(parted.traits.len(), layout.traits.len());
        assert_eq!(plain_text(&parted.traits[1].0), "Change Shape (Su)");
        let mut whole = parted.body.clone();
        for (n, (content, text)) in parted.traits.into_iter().enumerate().rev() {
            let anchor = Some(layout.traits[n].anchor.clone());
            let head = Block::Heading {
                level: 3,
                anchor,
                content,
            };
            whole.splice(at..at, [vec![head], text].concat());
        }
        assert_eq!(whole, layout.body);
    }

    #[test]
    fn a_list_takes_the_place_of_the_printed_section() {
        let layout = lay_out(&trox(), None);
        let (rest, key) = take_alternates(&layout.body, &["Tremorsense"]).unwrap();
        assert_eq!(key, "sec-trox-alternate-racial-traits");
        assert_eq!(rest.len(), layout.body.len() - 3);
        // A paragraph that the list does not have keeps the section.
        assert!(take_alternates(&layout.body, &["Other"]).is_none());
        assert_eq!(
            alternate_text(&trox(), "Tremorsense"),
            [plain(" Some trox feel.")]
        );
        assert_eq!(alternate_text(&trox(), "Medium"), [plain("Add 1.")]);
        assert!(alternate_text(&trox(), "Other").is_empty());
    }

    #[test]
    fn the_index_shows_the_choices_in_place_of_the_traits() {
        let layout = lay_out(&trox(), None);
        let rows = index_rows("Trox", &layout.body, None);
        let shown = [
            ShownTrait {
                anchor: "trait-change-shape".into(),
                alternates: 4,
                ..Default::default()
            },
            ShownTrait {
                anchor: "trait-languages".into(),
                replaced: true,
                alternates: 1,
                chosen: vec![("pick-feral".into(), "Feral".into())],
            },
        ];
        let next = rows_with_choices(rows.clone(), &shown);
        assert_eq!(next.len(), rows.len());
        let find = |name: &str| next.iter().find(|row| row.name == name);
        assert_eq!(
            find("Change Shape").unwrap().note,
            Some(Note::Count("4".into()))
        );
        assert!(find("Languages").is_none());
        assert!(find("Feral").unwrap().chosen);
        assert_eq!(rows_with_choices(rows.clone(), &[]), rows);
    }

    fn heading(level: u8, anchor: Option<&str>, text: &str) -> Block {
        Block::Heading {
            level,
            anchor: anchor.map(str::to_string),
            content: vec![Inline::text(text)],
        }
    }

    fn labelled_paragraph(label: &str, text: &str) -> Block {
        paragraph(vec![
            Inline::Strong {
                c: vec![Inline::text(label)],
            },
            Inline::text(text),
        ])
    }

    fn plain(text: &str) -> Block {
        paragraph(vec![Inline::text(text)])
    }

    fn trox() -> Vec<Block> {
        vec![
            plain("Trox were burrowers."),
            heading(3, None, "Trox Racial Traits"),
            plain("They have these traits."),
            labelled_paragraph("+6 Strength, -2 Wisdom:", " Trox are strong."),
            labelled_paragraph("Change Shape (Su):", " A trox can change."),
            labelled_paragraph("Languages:", " Trox begin play speaking Terran."),
            plain("This juggernaut has two arms."),
            heading(3, None, "Trox Alternate Racial Traits"),
            heading(4, None, "Replaces Burrow"),
            labelled_paragraph("Tremorsense", " Some trox feel."),
            heading(2, Some("favored-class-options"), "Favored Class Options"),
            heading(3, Some("medium"), "Medium"),
            plain("Add 1."),
            heading(2, Some("racial-subtypes"), "Racial Subtypes"),
            heading(3, Some("deep"), "Deep Trox"),
        ]
    }

    #[test]
    fn each_label_becomes_the_heading_of_its_paragraph() {
        let layout = lay_out(&trox(), None);
        let names: Vec<_> = layout
            .traits
            .iter()
            .map(|t| (t.anchor.as_str(), t.name.as_str(), t.text.as_str()))
            .collect();
        assert_eq!(
            names,
            [
                (
                    "trait-ability-scores",
                    "Ability Scores",
                    "+6 Strength, -2 Wisdom: Trox are strong."
                ),
                ("trait-change-shape", "Change Shape", "A trox can change."),
                (
                    "trait-languages",
                    "Languages",
                    "Trox begin play speaking Terran."
                ),
            ]
        );
        // The look of the creature stands before the section, not in the last trait.
        assert_eq!(layout.body[1], plain("This juggernaut has two arms."));
        assert_eq!(layout.body[2], heading(2, None, "Trox Racial Traits"));
        assert!(layout.body.contains(&Block::Heading {
            level: 3,
            anchor: Some("trait-change-shape".into()),
            content: vec![Inline::text("Change Shape (Su)")],
        }));
    }

    #[test]
    fn a_core_race_prints_the_text_of_each_linked_trait() {
        let id = EntryId::parse("ref/racial-trait/elf/keen-senses").unwrap();
        let listed = Listed {
            at: 1,
            traits: vec![ListedTrait {
                id: id.clone(),
                name: "Keen Senses".into(),
                body: vec![plain("Elves see well.")],
            }],
        };
        let list = Block::List {
            ordered: false,
            items: Vec::new(),
        };
        let layout = lay_out(
            &[
                heading(3, Some("elf-racial-traits"), "Elf Racial Traits"),
                list,
            ],
            Some(&listed),
        );
        assert_eq!(layout.body.len(), 3);
        assert_eq!(layout.body[2], plain("Elves see well."));
        assert_eq!(layout.traits[0].anchor, "trait-keen-senses");
        assert_eq!(
            layout.body[1],
            Block::Heading {
                level: 3,
                anchor: Some("trait-keen-senses".into()),
                content: vec![Inline::Link {
                    target: id,
                    anchor: None,
                    c: vec![Inline::text("Keen Senses")]
                }],
            }
        );
    }

    #[test]
    fn traits_in_a_list_get_headings_and_other_lists_stay() {
        let item = |label: &str, text: &str| vec![labelled_paragraph(label, text)];
        let list = |items| Block::List {
            ordered: false,
            items,
        };
        let layout = lay_out(
            &[
                heading(2, None, "Racial Traits"),
                list(vec![item("Speed", " 30 feet."), item("Size", " Medium.")]),
                list(vec![vec![plain("no label")]]),
            ],
            None,
        );
        assert_eq!(layout.traits[0].name, "Speed");
        assert_eq!(layout.traits[0].text, "30 feet.");
        assert_eq!(
            layout.body.last(),
            Some(&list(vec![vec![plain("no label")]]))
        );
    }

    #[test]
    fn no_heading_of_the_corpus_loses_its_key() {
        let body = trox();
        let layout = lay_out(&body, None);
        let keys = |body: &[Block]| -> Vec<String> {
            keyed_headings(body)
                .into_iter()
                .filter_map(|(_, key)| key)
                .filter(|key| !key.starts_with(TRAIT_ANCHOR))
                .collect()
        };
        assert_eq!(keys(&layout.body), keys(&body));
        assert!(keys(&body).contains(&"medium".to_string()));
    }

    #[test]
    fn the_index_names_parts_and_traits_and_counts_the_class_options() {
        let layout = lay_out(&trox(), None);
        let rows = index_rows("Trox", &layout.body, Some((1234, "rel-traits")));
        let lines: Vec<_> = rows
            .iter()
            .map(|row| {
                let note = match &row.note {
                    Some(Note::Count(n)) => format!(" {n}"),
                    _ => String::new(),
                };
                let step = if row.nested { "- " } else { "" };
                format!("{step}{}{note}", row.printed())
            })
            .collect();
        assert_eq!(
            lines,
            [
                "Trox",
                "Racial traits",
                "- Ability Scores",
                "- Change Shape (Su)",
                "- Languages",
                "Alternate traits 1",
                "- Replaces Burrow",
                "Favored class options 1",
                "Racial subtypes 1",
                "- Deep Trox",
                "Alternate traits 1,234",
            ]
        );
        assert_eq!(
            rows[2].stop,
            Some(Stop::Anchor("trait-ability-scores".into()))
        );
        assert_eq!(rows[10].stop, Some(Stop::Anchor("rel-traits".into())));
    }
}
