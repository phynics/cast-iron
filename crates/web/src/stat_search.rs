//! A search of the lines the creature page draws. Kept per installed library, independent
//! of which books are active. The list supplies the eligible ids and applies its own facets.

use cast_iron_schema::headings::{keyed_headings, plain_text};
use cast_iron_schema::stat_layout::{self, Pair, Part};
use cast_iron_schema::{Block, EntryId, StatSet};
use cast_iron_search::for_each_word;
use std::collections::HashMap;

#[derive(Default)]
pub struct StatIndex(HashMap<EntryId, Vec<Set>>);

#[derive(Default)]
pub struct Set {
    pub heading: Option<(String, String)>,
    // A leading space on every word makes a substring search a word-prefix search.
    words: String,
    rows: Vec<Row>,
}

struct Row {
    label: String,
    value: String,
    hidden: bool,
}

impl StatIndex {
    pub fn add(&mut self, id: EntryId, body: &[Block], sets: &[StatSet]) {
        let mut found = Vec::new();
        let mut current = Set::default();
        let headings = if sets.is_empty() {
            Vec::new()
        } else {
            keyed_headings(body)
        };
        let mut layouts = stat_layout::layouts(body);
        for (at, block) in body.iter().enumerate() {
            if !sets.is_empty() && matches!(block, Block::Heading { level: 2, .. }) {
                if !current.rows.is_empty() {
                    found.push(std::mem::take(&mut current));
                }
                let key = headings
                    .iter()
                    .find(|(h, _)| std::ptr::eq(*h, block))
                    .and_then(|(_, key)| key.as_deref());
                current.heading = sets
                    .iter()
                    .find(|s| Some(s.anchor.as_str()) == key)
                    .map(|s| (s.title.clone(), s.anchor.clone()));
            }
            if let Some(layout) = layouts.remove(&at) {
                for part in layout.parts.into_iter().chain(layout.below) {
                    match part {
                        Part::Section(_) => {}
                        Part::Lines(lines) => {
                            for pair in lines.into_iter().flat_map(|line| line.pairs) {
                                current.add(pair);
                            }
                        }
                        Part::Strip(_, cells) => {
                            for cell in cells {
                                current.add(cell);
                            }
                        }
                    }
                }
            }
        }
        if !current.rows.is_empty() {
            found.push(current);
        }
        self.0.insert(id, found);
    }

    pub fn matching<'a>(&'a self, id: &EntryId, terms: &'a Terms) -> impl Iterator<Item = &'a Set> {
        self.0
            .get(id)
            .into_iter()
            .flatten()
            .filter(|set| terms.0.iter().all(|term| set.words.contains(term)))
    }
}

pub struct Terms(Vec<String>);

impl Terms {
    pub fn new(normalized: &str) -> Self {
        Self(
            normalized
                .split_whitespace()
                .map(|word| format!(" {word}"))
                .collect(),
        )
    }
}

pub struct Excerpt<'a> {
    pub label: &'a str,
    pub label_marks: Vec<(usize, usize)>,
    pub value: &'a str,
    pub marks: Vec<(usize, usize)>,
    pub before: bool,
    pub after: bool,
}

impl Set {
    fn add(&mut self, pair: Pair) {
        let mut row = Row {
            label: pair.label,
            hidden: pair.hidden,
            value: plain_text(&pair.value),
        };
        // The strip draws dice and remarks below hp, for example. An unlabeled note
        // belongs to the same field. Labeled children (touch AC, etc.) stand alone.
        for note in &pair.under {
            if note.label.is_empty() {
                if !row.value.is_empty() {
                    row.value.push_str(" · ");
                }
                row.value.push_str(&plain_text(&note.value));
            }
        }
        let mut append = |word: &str, _, _| {
            self.words.push(' ');
            self.words.push_str(word);
        };
        if !row.hidden {
            for_each_word(&row.label, &mut append);
        }
        for_each_word(&row.value, append);
        self.rows.push(row);
        for under in pair.under {
            if !under.label.is_empty() {
                self.add(under);
            }
        }
    }

    /// Explain each word once per matching field. Only the rows on screen pay for
    /// word offsets, which are in the original UTF-8 even when normalization changed a word.
    pub fn excerpts(&self, terms: &Terms) -> Vec<Excerpt<'_>> {
        let mut needed = Vec::with_capacity(terms.0.len());
        let mut excerpts = Vec::new();
        for row in &self.rows {
            needed.clear();
            needed.extend(terms.0.iter().map(|term| &term[1..]));
            let mut mark = |text: &str| {
                let mut marks = Vec::new();
                for_each_word(text, |word, start, end| {
                    let n = needed.len();
                    needed.retain(|term| !word.starts_with(term));
                    if n != needed.len() {
                        marks.push((start, end));
                    }
                });
                marks
            };
            let label_marks = if row.hidden {
                Vec::new()
            } else {
                mark(&row.label)
            };
            let mut ranges = mark(&row.value);
            if ranges.is_empty() && label_marks.is_empty() {
                continue;
            }
            let text = &row.value;
            let first = ranges.first().map_or(0, |r| r.0);
            let last = ranges.last().map_or(0, |r| r.1);
            // A byte cut could turn 10d6 into 0d6. Keep whole words on either side.
            let mut start = text.floor_char_boundary(first.saturating_sub(36));
            if start > 0 {
                start = text[start..first]
                    .find(' ')
                    .map_or(first, |at| start + at + 1);
            }
            let mut end = text.ceil_char_boundary((last + 56).min(text.len()));
            if end < text.len() {
                end = text[last..end].rfind(' ').map_or(last, |at| last + at);
            }
            for (a, b) in &mut ranges {
                *a -= start;
                *b -= start;
            }
            excerpts.push(Excerpt {
                label: &row.label,
                label_marks,
                value: &text[start..end],
                marks: ranges,
                before: start > 0,
                after: end < text.len(),
            });
        }
        excerpts
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cast_iron_schema::{Inline, StatRow, stat_sets::derive_stat_sets};
    use cast_iron_search::normalize;

    fn heading(name: &str) -> Block {
        Block::Heading {
            level: 2,
            anchor: None,
            content: vec![Inline::text(name)],
        }
    }

    fn block(label: &str, value: &str) -> Block {
        Block::StatBlock {
            title: None,
            rows: vec![
                StatRow {
                    label: "Challenge rating".into(),
                    value: vec![Inline::text("6")],
                },
                StatRow {
                    label: label.into(),
                    value: vec![Inline::Link {
                        target: EntryId::parse("ref/feat/invisible-target").unwrap(),
                        anchor: Some("secret".into()),
                        c: vec![Inline::text(value)],
                    }],
                },
            ],
        }
    }

    #[test]
    fn stat_search_explains_visible_word_prefixes_in_one_set_only() {
        let id = EntryId::parse("ref/npc/rider").unwrap();
        let body = [
            heading("Rider"),
            block("Feats", "Charge, Trample"),
            Block::Paragraph {
                style: Default::default(),
                content: vec![Inline::text("Narrative")],
            },
            heading("Steed"),
            block("Special Attacks", "trample (2d8), gore"),
        ];
        let mut index = StatIndex::default();
        index.add(id.clone(), &body, &derive_stat_sets(&body));
        let count = |q| index.matching(&id, &Terms::new(&normalize(q))).count();
        assert_eq!(count("TRample"), 2);
        assert_eq!(count("tra speC"), 1);
        for absent in [
            "ample",
            "secret",
            "invisible",
            "Narrative",
            "Steed",
            "charge gore",
        ] {
            assert_eq!(count(absent), 0, "{absent}");
        }
        let terms = Terms::new("fea tram");
        let rider = index.matching(&id, &terms).next().unwrap();
        assert_eq!(rider.heading.as_ref().unwrap().1, "sec-rider");
        let line = &rider.excerpts(&terms)[0];
        assert_eq!(line.label, "Feats");
        assert_eq!(line.label_marks, [(0, 5)]);
        assert_eq!(line.marks, [(8, 15)]);
    }

    #[test]
    fn stat_search_reports_every_field_once_and_keeps_notes_with_their_field() {
        let mut set = Set::default();
        let field = |label: &str, value: &str| Pair {
            label: label.into(),
            value: vec![Inline::text(value)],
            ..Default::default()
        };
        set.add(field("Special Attacks", "trample (see trample)"));
        set.add(field("Feats", "Cleave, Trample"));
        set.add(Pair {
            under: vec![field("", "11d8+44"), field("", "fast healing 15")],
            ..field("hp", "93")
        });
        set.add(Pair {
            under: vec![field("touch", "14")],
            ..field("AC", "25")
        });
        let evidence = set.excerpts(&Terms::new("tramp"));
        assert_eq!(evidence.len(), 2);
        assert_eq!(evidence[0].label, "Special Attacks");
        assert_eq!(evidence[0].marks, [(0, 7)]);
        assert_eq!(evidence[1].label, "Feats");
        assert_eq!(evidence[1].marks, [(8, 15)]);
        for query in ["11d8", "fast healing 15", "hp healing"] {
            let hp = set.excerpts(&Terms::new(query));
            assert_eq!(hp.len(), 1);
            assert_eq!(hp[0].label, "hp");
            assert!(hp[0].value.contains("11d8+44"));
            assert!(hp[0].value.contains("fast healing 15"));
        }
        assert_eq!(set.excerpts(&Terms::new("14"))[0].label, "touch");
    }

    #[test]
    fn stat_search_keeps_utf8_offsets_and_context_for_a_long_line() {
        let mut set = Set::default();
        set.add(Pair {
            label: "Hidden".into(),
            hidden: true,
            value: vec![Inline::text(format!(
                "{} Élan {}",
                "猫".repeat(80),
                "猫".repeat(80)
            ))],
            ..Default::default()
        });
        let terms = Terms::new("elan");
        let line = &set.excerpts(&terms)[0];
        assert!(line.before && line.after);
        let (a, b) = line.marks[0];
        assert_eq!(&line.value[a..b], "Élan");
        assert_eq!(line.value, "Élan");
        assert!(!set.words.contains(" hidden"));
    }
}
