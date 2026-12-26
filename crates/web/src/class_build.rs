//! The class with archetypes (#1105). Only typed trades join the two entries. A table cell
//! has no anchors, so match a complete name against a unique heading or leave it alone.

use crate::archetypes::{FeatureTrade, Row, combine};
use crate::page_index::{Note, Row as IndexRow};
use crate::route::Stop;
use cast_iron_schema::headings::{FeatureHead, feature_heads, plain_text};
use cast_iron_schema::{Block, EntryId, RuleEntry, TradeOp};
use std::ops::Range;

/// One placeholder per resolved citation in the matching text. Its superscript and
/// link stay in the renderer, outside the strikeout.
pub const CITATION: char = '\u{fffc}';

#[derive(Clone, Debug, PartialEq)]
pub struct Addition {
    pub head: FeatureHead,
    pub body: Vec<Block>,
    pub key: String,
}

/// A feature owns its subordinate headings up to the next peer or enclosing section.
fn section(body: &[Block], start: usize) -> &[Block] {
    let Block::Heading { level, .. } = &body[start] else {
        unreachable!("section starts at a heading");
    };
    let rest = &body[start + 1..];
    let end = rest
        .iter()
        .position(|b| matches!(b, Block::Heading { level: next, .. } if next <= level))
        .unwrap_or(rest.len());
    &rest[..end]
}

pub fn additions(entry: &RuleEntry) -> Vec<Addition> {
    feature_heads(&entry.body, entry.fields.features())
        .into_iter()
        .filter_map(|head| {
            let at = entry.body.iter().position(|block| {
                matches!(block, Block::Heading { anchor: Some(a), .. } if *a == head.anchor)
            })?;
            let body = section(&entry.body, at)
                .iter()
                .map(crate::graph::demote_headings)
                .collect();
            let key = format!(
                "pick-{}--{}",
                entry.id.as_str().replace('/', "-"),
                head.anchor
            );
            Some(Addition { head, body, key })
        })
        .collect()
}

impl Addition {
    fn row(&self) -> IndexRow {
        let (_, tag) = cast_iron_schema::power::split_ability_tag(&self.head.printed);
        IndexRow {
            name: self.head.name.clone(),
            tag: tag.map(str::to_string),
            note: self.head.level.filter(|l| *l > 0).map(Note::Level),
            stop: Some(Stop::Anchor(self.key.clone())),
            nested: true,
            chosen: true,
        }
    }
}

#[derive(Clone, Default, Debug, PartialEq, Eq)]
pub struct Fit {
    pub out: Vec<usize>,
    pub notes: Vec<String>,
}

pub fn fit(rows: &[Row], picks: &[usize], at: usize) -> Fit {
    let mut fit = Fit::default();
    for &other in picks {
        if other == at {
            continue;
        }
        match combine(&rows[at], &rows[other]) {
            None => fit.out.push(other),
            Some(shared) => {
                if let Some(note) = shared.note() {
                    fit.notes
                        .push(format!("With {}: {note}", rows[other].title));
                }
            }
        }
    }
    fit
}

/// Accept links in order, never swapping out a pick behind the reader's back.
pub fn accepted(rows: &[Row], ids: &[String]) -> Vec<usize> {
    let mut picks = Vec::new();
    for id in ids {
        if let Some(at) = rows
            .iter()
            .position(|r| r.id.as_str() == id && r.is_checked())
            && !picks.contains(&at)
            && fit(rows, &picks, at).out.is_empty()
        {
            picks.push(at);
        }
    }
    picks
}

pub struct Feature {
    pub anchor: String,
    pub name: String,
    pub text: Vec<Block>,
    pub simple: bool,
}

/// Only a run with no subheadings, special layout or footnotes can be removed as one piece.
pub fn features(index: &[IndexRow], body: &[Block]) -> Vec<Feature> {
    let plain = crate::views::footnotes::split(body).notes.is_empty();
    index
        .iter()
        .filter(|row| row.nested)
        .filter_map(|row| {
            let Some(Stop::Anchor(key)) = &row.stop else {
                return None;
            };
            let start = body
                .iter()
                .position(|b| matches!(b, Block::Heading {anchor: Some(a), ..} if a == key))?;
            let text = section(body, start);
            let simple = plain
                && text.iter().all(|b| {
                    matches!(
                        b,
                        Block::Paragraph { .. } | Block::List { .. } | Block::Quote { .. }
                    )
                });
            Some(Feature {
                anchor: key.clone(),
                name: row.name.clone(),
                simple,
                text: if simple { text.to_vec() } else { Vec::new() },
            })
        })
        .collect()
}

pub struct Class {
    pub id: EntryId,
    pub title: String,
    pub rows: Vec<Row>,
    pub features: Vec<Feature>,
    pub additions: Vec<Vec<Addition>>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Place {
    pub replaced: bool,
    pub notes: Vec<String>,
    /// Which archetype and which of its features are printed here.
    pub here: Vec<(usize, usize)>,
}

impl Class {
    pub fn applies(&self, trade: &FeatureTrade) -> bool {
        trade.feature.class.as_ref().is_none_or(|id| *id == self.id)
    }

    // A multi-class archetype can give different features to the two classes.
    fn belongs(&self, p: usize, add: &Addition) -> bool {
        let mut mentioned = false;
        for trade in &self.rows[p].trades {
            if trade.by.contains(&add.head.anchor) {
                if self.applies(trade) {
                    return true;
                }
                mentioned = true;
            }
        }
        !mentioned
    }

    pub fn places(&self, picks: &[usize]) -> Vec<Place> {
        let mut places = vec![Place::default(); self.features.len()];
        let mut seen = Vec::new();
        for (feature, place) in self.features.iter().zip(&mut places) {
            for &p in picks {
                let row = &self.rows[p];
                for t in row
                    .trades
                    .iter()
                    .filter(|t| self.applies(t) && t.feature.anchor == feature.anchor)
                {
                    let whole = t.op == TradeOp::Replaces
                        && t.feature.levels.is_empty()
                        && t.feature.power.is_none()
                        && feature.simple;
                    let before = place.here.len();
                    for (i, add) in self.additions[p].iter().enumerate() {
                        if t.by.contains(&add.head.anchor) && !seen.contains(&(p, i)) {
                            place.here.push((p, i));
                            seen.push((p, i));
                        }
                    }
                    // Never take the book's text away when the replacement cannot be read.
                    if whole
                        && !t.by.is_empty()
                        && t.by.iter().all(|a| {
                            self.additions[p]
                                .iter()
                                .any(|add| add.head.anchor == *a && !add.body.is_empty())
                        })
                    {
                        place.replaced = true;
                    }
                    if !place.replaced || before == place.here.len() {
                        place
                            .notes
                            .push(format!("{} {} {}", row.title, t.op.slug(), t.printed));
                    }
                }
            }
        }
        // Features with no trade, and those changing a statistic with no heading.
        if let Some(last) = places.last_mut() {
            for &p in picks {
                for (i, add) in self.additions[p].iter().enumerate() {
                    if !seen.contains(&(p, i)) && self.belongs(p, add) {
                        last.here.push((p, i));
                    }
                }
            }
        }
        places
    }

    pub fn index(&self, printed: &[IndexRow], places: &[Place]) -> Vec<IndexRow> {
        let mut out = Vec::new();
        for row in printed {
            let place =
                self.features.iter().zip(places).find(
                    |(f, _)| matches!(&row.stop, Some(Stop::Anchor(key)) if *key == f.anchor),
                );
            if let Some((_, place)) = place {
                if !place.replaced {
                    out.push(row.clone());
                }
                out.extend(place.here.iter().map(|&(p, i)| self.additions[p][i].row()));
            } else {
                out.push(row.clone());
            }
        }
        out
    }

    pub fn special(&self, picks: &[usize], level: u8, text: &str) -> Vec<Item> {
        let mut items = Vec::new();
        let mut used = Vec::new();
        let mut start = 0;
        for printed in text.split(", ") {
            let name = printed.trim_end_matches(CITATION);
            let mut item = Item {
                printed: Some(start..start + printed.len()),
                name_end: start + name.len(),
                ..Default::default()
            };
            start += printed.len() + ", ".len();
            let mut matching = self.features.iter().filter(|f| matches_name(name, &f.name));
            if let Some(feature) = matching.next()
                && matching.next().is_none()
            {
                for &p in picks {
                    for t in &self.rows[p].trades {
                        let target = &t.feature;
                        if !self.applies(t)
                            || target.anchor != feature.anchor
                            || (!target.levels.is_empty() && !target.levels.contains(&level))
                        {
                            continue;
                        }
                        if t.op == TradeOp::Replaces && target.power.is_none() {
                            item.replaced = true;
                        } else {
                            item.changed = true;
                        }
                        for (i, add) in self.additions[p].iter().enumerate() {
                            if add.head.level == Some(level)
                                && t.by.contains(&add.head.anchor)
                                && !used.contains(&(p, i))
                            {
                                item.new.push((p, i));
                                used.push((p, i));
                            }
                        }
                    }
                }
            }
            items.push(item);
        }
        // A gain need not coincide with a cost. Put it beside a matching trade when
        // possible (above), otherwise give it its own slot at the recorded level.
        for &p in picks {
            for (i, add) in self.additions[p].iter().enumerate() {
                if add.head.level == Some(level) && !used.contains(&(p, i)) && self.belongs(p, add)
                {
                    if items.len() == 1
                        && items[0].printed.is_some()
                        && matches!(text, "" | "-" | "—")
                    {
                        items.clear();
                    }
                    items.push(Item {
                        new: vec![(p, i)],
                        ..Default::default()
                    });
                }
            }
        }
        items
    }
}

#[derive(Default, PartialEq, Debug)]
pub struct Item {
    /// Byte range in the matching text. None for a gain with no corresponding cost.
    pub printed: Option<Range<usize>>,
    /// Excludes trailing footnote markers, which keep their links after the name.
    pub name_end: usize,
    pub replaced: bool,
    pub changed: bool,
    pub new: Vec<(usize, usize)>,
}

fn matches_name(text: &str, name: &str) -> bool {
    let bare = text
        .rsplit_once(' ')
        .and_then(|(word, number)| {
            let number = number.strip_prefix('+').unwrap_or(number);
            let mut dice = number.split('d');
            let numeric = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
            (numeric(dice.next()?) && dice.next().is_none_or(numeric) && dice.next().is_none())
                .then_some(word)
        })
        .unwrap_or(text);
    bare.eq_ignore_ascii_case(name)
        || matches!(name, "Rogue Talents" | "Bonus Feats")
            && name
                .strip_suffix('s')
                .is_some_and(|singular| bare.eq_ignore_ascii_case(singular))
}

pub fn level(row: &cast_iron_schema::TableRow) -> Option<u8> {
    let text = plain_text(&row.cells.first()?.content);
    let digits = text.trim_end_matches(|c: char| c.is_ascii_alphabetic());
    matches!(&text[digits.len()..], "st" | "nd" | "rd" | "th").then(|| digits.parse().ok())?
}

#[cfg(test)]
mod tests {
    use super::*;
    use cast_iron_schema::{FeatureRef, Trade, TradeRow};

    fn row(name: &str, anchors: &[&str]) -> Row {
        let id = EntryId::parse(format!("ref/arc-test/{name}")).unwrap();
        let trades = anchors
            .iter()
            .map(|&anchor| Trade {
                printed: anchor.into(),
                op: TradeOp::Replaces,
                feature: (!anchor.is_empty()).then(|| FeatureRef {
                    anchor: anchor.into(),
                    ..Default::default()
                }),
                by: vec!["new".into()],
            })
            .collect();
        Row::new(
            id.clone(),
            name.into(),
            String::new(),
            Some(&TradeRow { id, trades }),
        )
    }

    #[test]
    fn a_swap_takes_only_the_known_conflicts_and_a_link_cannot_force_one() {
        let rows = [
            row("a", &["first"]),
            row("b", &["second"]),
            row("c", &["third"]),
            row("two", &["first", "third"]),
            row("unknown", &["second", ""]),
        ];
        assert_eq!(fit(&rows, &[0, 1, 2], 3).out, [0, 2]);
        let ids = [4, 0, 1, 2, 3, 2].map(|i| rows[i].id.to_string());
        assert_eq!(accepted(&rows, &ids), [0, 1, 2]);
    }

    fn feature(anchor: &str) -> Feature {
        Feature {
            anchor: anchor.into(),
            name: "Trap Sense".into(),
            simple: true,
            text: Vec::new(),
        }
    }

    #[test]
    fn a_table_needs_a_unique_name_the_right_class_and_the_right_level() {
        let mut class = Class {
            id: EntryId::parse("ref/class/test").unwrap(),
            title: String::new(),
            rows: vec![row("a", &["trap-sense"])],
            features: vec![feature("trap-sense")],
            additions: vec![vec![]],
        };
        assert!(class.special(&[0], 3, "Trap sense +1")[0].replaced);
        let cell = format!("Élan, Trap sense +1{CITATION}, Evasion");
        let items = class.special(&[0], 3, &cell);
        let span = items[1].printed.clone().unwrap();
        assert!(items[1].replaced);
        assert_eq!(&cell[span.start..items[1].name_end], "Trap sense +1");
        assert_eq!(&cell[items[1].name_end..span.end], CITATION.to_string());
        assert_eq!(&cell[items[2].printed.clone().unwrap()], "Evasion");
        assert!(!class.special(&[0], 3, "Improved trap sense +1")[0].replaced);
        assert!(!class.places(&[0])[0].replaced, "no replacement text");
        class.features.push(feature("other"));
        assert!(!class.special(&[0], 3, "trap sense +1")[0].replaced);
        class.features.pop();
        class.rows[0].trades[0].feature.levels = vec![6];
        assert!(!class.special(&[0], 3, "trap sense +1")[0].replaced);
        assert!(class.special(&[0], 6, "trap sense +2")[0].replaced);
        class.rows[0].trades[0].feature.power = Some("one power".into());
        assert!(!class.special(&[0], 6, "trap sense +2")[0].replaced);
        assert!(class.special(&[0], 6, "trap sense +2")[0].changed);
        class.rows[0].trades[0].feature.class = Some(EntryId::parse("ref/class/other").unwrap());
        assert!(!class.special(&[0], 6, "trap sense +2")[0].changed);
    }

    #[test]
    fn the_section_includes_descendants_and_stops_at_a_peer_or_higher_heading() {
        let heading = |level| Block::Heading {
            level,
            anchor: None,
            content: vec![cast_iron_schema::Inline::text("Title")],
        };
        let body = [
            heading(3),
            heading(4),
            heading(5),
            heading(4),
            heading(3),
            heading(2),
        ];
        assert_eq!(section(&body, 0), &body[1..4]);
        assert_eq!(section(&body, 1), &body[2..3]);
        assert!(section(&body, 4).is_empty());
        assert!(section(&body, 5).is_empty());
    }

    #[test]
    fn a_gain_uses_its_own_level_once_even_when_its_cost_falls_elsewhere() {
        let mut class = Class {
            id: EntryId::parse("ref/class/test").unwrap(),
            title: String::new(),
            rows: vec![row("a", &["trap-sense"])],
            features: vec![feature("trap-sense")],
            additions: vec![vec![Addition {
                head: FeatureHead {
                    anchor: "new".into(),
                    level: Some(2),
                    printed: "New".into(),
                    name: "New".into(),
                },
                body: vec![],
                key: "new".into(),
            }]],
        };
        let items = class.special(&[0], 2, "Evasion");
        assert_eq!(items[0].printed, Some(0..7));
        assert!(!items[0].replaced);
        assert_eq!(items[1].new, [(0, 0)]);
        for name in ["", "-", "—"] {
            let empty = class.special(&[0], 2, name);
            assert_eq!(empty.len(), 1);
            assert_eq!(empty[0].new, [(0, 0)]);
        }
        let cost = class.special(&[0], 3, "Trap sense +1");
        assert!(cost[0].replaced && cost[0].new.is_empty());
        class.additions[0][0].head.level = Some(3);
        let together = class.special(&[0], 3, "Trap sense +1");
        assert_eq!(together.len(), 1);
        assert_eq!(together[0].new, [(0, 0)]);
        class.features.push(feature("ambiguous"));
        let unmatched = class.special(&[0], 3, "Trap sense +1");
        assert!(!unmatched[0].replaced);
        assert_eq!(unmatched[1].new, [(0, 0)]);
        class.features.pop();
        class.rows[0].trades[0].feature.class = Some(EntryId::parse("ref/class/other").unwrap());
        let other = class.special(&[0], 3, "Trap sense +1");
        assert_eq!(other.len(), 1);
        assert!(!other[0].replaced && other[0].new.is_empty());
    }
}
