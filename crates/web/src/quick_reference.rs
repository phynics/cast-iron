//! Quick reference (`#/quick/reference`): the rules that a table looks up mid-play, by name.
//!
//! This file holds names, entry ids and places inside an entry, and no word of a rule: the text is
//! read from the installed library when a name opens
//! (docs/decisions/2026-12-24-quick-reference-shows-the-text-of-a-rule.md). [`excerpt`] finds the
//! part of an entry that belongs to a name.

use crate::views::footnotes;
use cast_iron_schema::headings::{keyed_headings, plain_text, slugify};
use cast_iron_schema::{Block, EntryId, Inline};

/// The part of its entry that a name shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    Whole,
    /// The section under the heading with this key. The keys come from the heading text until #439
    /// freezes them in the corpus.
    Section(&'static str),
    /// The paragraphs from the one that starts with these bold words to the next that starts bold.
    From(&'static str),
}

/// One name: the words of the page for it, and where its text is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rule {
    pub label: &'static str,
    pub id: &'static str,
    pub part: Part,
    /// The heading where the page of the rule opens.
    pub anchor: Option<&'static str>,
}

impl Rule {
    pub fn entry(&self) -> Option<EntryId> {
        EntryId::parse(self.id).ok()
    }

    /// The rule in an address.
    fn slug(&self) -> String {
        slugify(self.label)
    }

    pub fn dom_id(&self) -> String {
        format!("quick-{}", self.slug())
    }
}

/// A titled run of names.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Group {
    pub heading: &'static str,
    pub rules: &'static [Rule],
}

const fn rule(label: &'static str, id: &'static str) -> Rule {
    Rule {
        label,
        id,
        part: Part::Whole,
        anchor: None,
    }
}

/// A section, where the page of the rule opens too.
const fn rule_at(label: &'static str, id: &'static str, anchor: &'static str) -> Rule {
    Rule {
        label,
        id,
        part: Part::Section(anchor),
        anchor: Some(anchor),
    }
}

/// A section that says enough here. The page of the rule opens at its start, for the rest.
const fn rule_table(label: &'static str, id: &'static str, section: &'static str) -> Rule {
    Rule {
        label,
        id,
        part: Part::Section(section),
        anchor: None,
    }
}

const fn rule_from(label: &'static str, id: &'static str, lead: &'static str) -> Rule {
    Rule {
        label,
        id,
        part: Part::From(lead),
        anchor: None,
    }
}

/// The Core Rulebook condition entries, A to Z by label. Grappled and Pinned share one entry
/// (the corpus holds them together), and so do ability damage and ability drain.
const CONDITIONS: &[Rule] = &[
    rule("Ability damage and drain", "ref/rule/ability-damage-drain"),
    rule("Bleed", "ref/rule/bleed"),
    rule("Blinded", "ref/misc/blinded"),
    rule_from("Broken", "ref/rule/broken-and-fragile", "Broken"),
    rule("Confused", "ref/misc/confused"),
    rule("Cowering", "ref/misc/cowering"),
    rule("Dazed", "ref/misc/dazed"),
    rule("Dazzled", "ref/misc/dazzled"),
    rule("Dead", "ref/misc/dead"),
    rule("Deafened", "ref/misc/deafened"),
    rule("Disabled", "ref/misc/disabled"),
    rule("Dying", "ref/misc/dying"),
    rule("Energy drained", "ref/rule/energy-drained"),
    rule("Entangled", "ref/rule/entangled"),
    rule("Exhausted", "ref/misc/exhausted"),
    rule("Fascinated", "ref/misc/fascinated"),
    rule("Fatigued", "ref/misc/fatigued"),
    rule("Flat-footed", "ref/rule/flat-footed"),
    rule("Frightened", "ref/misc/frightened"),
    rule_from("Grappled", "ref/rule/grapple-conditions", "Grappled"),
    rule("Helpless", "ref/misc/helpless"),
    rule("Incorporeal", "ref/rule/incorporeal"),
    rule("Invisible", "ref/rule/invisible"),
    rule("Nauseated", "ref/misc/nauseated"),
    rule("Panicked", "ref/misc/panicked"),
    rule("Paralyzed", "ref/rule/paralyzed"),
    rule("Petrified", "ref/rule/petrified"),
    rule_from("Pinned", "ref/rule/grapple-conditions", "Pinned"),
    rule("Prone", "ref/rule/prone"),
    rule("Shaken", "ref/misc/shaken"),
    rule("Sickened", "ref/misc/sickened"),
    rule("Stable", "ref/misc/stable"),
    rule("Staggered", "ref/misc/staggered"),
    rule("Stunned", "ref/misc/stunned"),
    rule("Unconscious", "ref/misc/unconscious"),
];

const ACTIONS: &[Rule] = &[
    rule("Action types", "ref/rule/actions-in-combat"),
    rule("Standard", "ref/rule/standard-actions"),
    rule("Move", "ref/rule/move-actions"),
    rule("Full-round", "ref/rule/full-round-actions"),
    rule(
        "Swift and immediate",
        "ref/rule/swift-and-immediate-actions",
    ),
    rule("Free", "ref/rule/free-actions"),
    rule("Miscellaneous", "ref/rule/miscellaneous-actions"),
];

const COMBAT_MODIFIERS: &[Rule] = &[
    rule_table(
        "Attack roll modifiers",
        "ref/rule/combat-modifiers",
        "sec-table-8-5-attack-roll-modifiers",
    ),
    rule_at(
        "AC modifiers",
        "ref/rule/combat-modifiers",
        "sec-table-8-6-armor-class-modifiers",
    ),
    rule("Cover", "ref/rule/cover"),
    rule("Concealment", "ref/rule/concealment"),
    rule("Flanking", "ref/rule/flanking"),
    rule("Helpless defenders", "ref/rule/helpless-defenders"),
];

const EVERY_SESSION: &[Rule] = &[
    rule("Attacks of opportunity", "ref/rule/attacks-of-opportunity"),
    rule_at(
        "What provokes",
        "ref/rule/attacks-of-opportunity",
        "sec-actions-that-provoke-attacks-of-opportunity",
    ),
    rule("Combat maneuvers", "ref/rule/combat-maneuvers"),
    rule("Grapple", "ref/rule/grapple"),
    rule_at(
        "Two-weapon fighting",
        "ref/rule/two-weapon-fighting",
        "sec-table-8-7-two-weapon-fighting-penalties",
    ),
    rule("Charge", "ref/rule/charge"),
    rule("5-foot step", "ref/rule/take-5-foot-step"),
    rule_table(
        "Concentration",
        "ref/rule/concentration",
        "sec-table-9-1-concentration-check-dcs",
    ),
    rule("Injury and death", "ref/rule/injury-and-death"),
];

/// Every group, in page order. The pages, their tests and the browser spec all read this list.
pub const GROUPS: &[Group] = &[
    Group {
        heading: "Conditions",
        rules: CONDITIONS,
    },
    Group {
        heading: "Actions",
        rules: ACTIONS,
    },
    Group {
        heading: "Combat modifiers",
        rules: COMBAT_MODIFIERS,
    },
    Group {
        heading: "Every session",
        rules: EVERY_SESSION,
    },
];

/// Where the reader is on the page. The address holds it, so Back, Forward, a reload and a shared
/// link open the same text.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Place {
    /// The index in [`GROUPS`].
    pub group: usize,
    /// The index in the rules of the group.
    pub open: Option<usize>,
    /// A long text is shown to its end.
    pub all: bool,
}

impl Place {
    pub fn of_group(group: usize) -> Self {
        Self {
            group,
            ..Self::default()
        }
    }

    pub fn rule(self) -> Option<&'static Rule> {
        GROUPS.get(self.group)?.rules.get(self.open?)
    }

    /// The path after `#/quick/reference`. A rule that this version does not know opens its group:
    /// the link may come from another version.
    pub fn parse(path: &[&str], query: Option<&str>) -> Option<Self> {
        let (group, name) = match path {
            [] => return Some(Self::default()),
            [group] => (group, None),
            [group, name] => (group, Some(name)),
            _ => return None,
        };
        let group = GROUPS.iter().position(|g| slugify(g.heading) == *group)?;
        let open = name.and_then(|name| GROUPS[group].rules.iter().position(|r| r.slug() == *name));
        Some(Self {
            group,
            open,
            all: open.is_some() && query == Some("all=1"),
        })
    }

    pub fn path(self) -> String {
        let group = GROUPS.get(self.group).unwrap_or(&GROUPS[0]);
        let mut path = format!("/{}", slugify(group.heading));
        if let Some(rule) = self.rule() {
            path.push('/');
            path.push_str(&rule.slug());
            if self.all {
                path.push_str("?all=1");
            }
        }
        path
    }
}

/// A text of at most this many words is about one screen of a phone, and shows whole.
const WHOLE: usize = 250;
/// A longer one shows its first paragraphs, up to the one that passes this many words.
const START: usize = 85;

/// The blocks of `body` that belong to a name, and whether more of them follow. `None` when the
/// entry has no such part, as a library of another version can.
pub fn excerpt(body: &[Block], part: Part, all: bool) -> Option<(Vec<Block>, bool)> {
    let split = footnotes::split(body);
    let main = &split.main;
    let range = match part {
        Part::Whole => 0..main.len(),
        Part::Section(key) => {
            let keys = keyed_headings(body);
            let is_start = |block: &&Block| {
                keys.iter().any(|(heading, own)| {
                    std::ptr::eq(*heading, *block) && own.as_deref() == Some(key)
                })
            };
            let start = main.iter().position(is_start)?;
            let level = level_of(main[start])?;
            let ends = |block: &&Block| level_of(block).is_some_and(|other| other <= level);
            let end = main[start + 1..].iter().position(ends);
            start + 1..end.map_or(main.len(), |end| start + 1 + end)
        }
        Part::From(words) => {
            let start = main
                .iter()
                .position(|block| lead_of(block).is_some_and(|lead| lead.starts_with(words)))?;
            let end = main[start + 1..]
                .iter()
                .position(|block| lead_of(block).is_some());
            start..end.map_or(main.len(), |end| start + 1 + end)
        }
    };
    // The links to further rules stand on the page of the rule.
    let mut blocks: Vec<&Block> = main[range]
        .iter()
        .copied()
        .filter(|block| !matches!(block, Block::EntryLink { .. }))
        .collect();
    let mut more = false;
    if !all && blocks.iter().map(|block| words(block)).sum::<usize>() > WHOLE {
        let mut count = 0;
        let end = blocks.iter().position(|block| {
            count += words(block);
            count >= START
        });
        let end = end.map_or(blocks.len(), |end| end + 1);
        more = end < blocks.len();
        blocks.truncate(end);
    }
    let mut out: Vec<Block> = blocks.into_iter().cloned().collect();
    if out.is_empty() {
        return None;
    }
    let whole = part == Part::Whole && !more;
    let mut anchors = Vec::new();
    out.iter().for_each(|block| cited(block, &mut anchors));
    for note in &split.notes {
        let is_cited = matches!(note.heading, Block::Heading { anchor: Some(anchor), .. }
            if anchors.contains(anchor));
        if whole || is_cited {
            out.extend([note.heading.clone(), note.text.clone()]);
        }
    }
    Some((out, more))
}

fn level_of(block: &Block) -> Option<u8> {
    match block {
        Block::Heading { level, .. } => Some(*level),
        _ => None,
    }
}

/// The bold words that a paragraph starts with.
fn lead_of(block: &Block) -> Option<String> {
    match block {
        Block::Paragraph { content, .. } => match content.first()? {
            Inline::Strong { c } => Some(plain_text(c)),
            _ => None,
        },
        _ => None,
    }
}

fn words(block: &Block) -> usize {
    let mut count = 0;
    each_text(block, &mut |text| {
        count += plain_text(text).split_whitespace().count();
    });
    count
}

/// The notes of the entry that `block` cites, by their anchors.
fn cited(block: &Block, anchors: &mut Vec<String>) {
    fn links(items: &[Inline], anchors: &mut Vec<String>) {
        for item in items {
            match item {
                Inline::Link {
                    anchor: Some(anchor),
                    ..
                } if anchor.starts_with(footnotes::ANCHOR_PREFIX) => anchors.push(anchor.clone()),
                Inline::Em { c }
                | Inline::Strong { c }
                | Inline::Sup { c }
                | Inline::Sub { c }
                | Inline::Link { c, .. } => links(c, anchors),
                Inline::Text { .. } | Inline::Break => {}
            }
        }
    }
    each_text(block, &mut |text| links(text, anchors));
}

/// Calls `read` with each run of text in a block.
fn each_text(block: &Block, read: &mut dyn FnMut(&[Inline])) {
    match block {
        Block::Heading { content, .. } | Block::Paragraph { content, .. } => read(content),
        Block::List { items, .. } => {
            for block in items.iter().flatten() {
                each_text(block, read);
            }
        }
        Block::Quote { content } => {
            for block in content {
                each_text(block, read);
            }
        }
        Block::Table(table) => {
            read(&table.caption);
            for row in table.head.iter().chain(&table.body).chain(&table.foot) {
                for cell in &row.cells {
                    read(&cell.content);
                }
            }
        }
        Block::StatBlock { rows, .. } => {
            for row in rows {
                read(&row.value);
            }
        }
        Block::EntryLink { .. } => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cast_iron_schema::{Table, TableCell, TableRow};
    use std::collections::HashSet;

    fn all() -> impl Iterator<Item = &'static Rule> {
        GROUPS.iter().flat_map(|group| group.rules.iter())
    }

    #[test]
    fn groups_come_in_the_designed_order() {
        let headings: Vec<_> = GROUPS.iter().map(|g| g.heading).collect();
        assert_eq!(
            headings,
            ["Conditions", "Actions", "Combat modifiers", "Every session"]
        );
        assert_eq!(GROUPS[0].rules.len(), 35);
        assert_eq!(GROUPS[1].rules.len(), 7);
        assert_eq!(GROUPS[2].rules.len(), 6);
        assert_eq!(GROUPS[3].rules.len(), 9);
        let labels =
            |group: usize| -> Vec<&str> { GROUPS[group].rules.iter().map(|c| c.label).collect() };
        assert_eq!(
            labels(1),
            [
                "Action types",
                "Standard",
                "Move",
                "Full-round",
                "Swift and immediate",
                "Free",
                "Miscellaneous"
            ]
        );
        assert_eq!(
            labels(2),
            [
                "Attack roll modifiers",
                "AC modifiers",
                "Cover",
                "Concealment",
                "Flanking",
                "Helpless defenders"
            ]
        );
        assert_eq!(
            labels(3),
            [
                "Attacks of opportunity",
                "What provokes",
                "Combat maneuvers",
                "Grapple",
                "Two-weapon fighting",
                "Charge",
                "5-foot step",
                "Concentration",
                "Injury and death"
            ]
        );
    }

    #[test]
    fn conditions_run_a_to_z() {
        let labels: Vec<String> = GROUPS[0]
            .rules
            .iter()
            .map(|c| c.label.to_lowercase())
            .collect();
        let mut sorted = labels.clone();
        sorted.sort();
        assert_eq!(labels, sorted);
    }

    #[test]
    fn labels_are_unique() {
        let mut seen = HashSet::new();
        for rule in all() {
            assert!(seen.insert(rule.label), "duplicate label {}", rule.label);
        }
    }

    #[test]
    fn each_target_appears_once() {
        let mut first_seen: Vec<(&Rule, &str)> = Vec::new();
        for rule in all() {
            let first = first_seen
                .iter()
                .find(|(c, _)| c.id == rule.id && c.part == rule.part);
            assert_eq!(first, None, "{} repeats a target", rule.label);
            first_seen.push((rule, rule.label));
        }
    }

    #[test]
    fn every_rule_is_a_canonical_id_and_an_anchor_is_a_derived_section() {
        for rule in all() {
            assert!(rule.id.starts_with("ref/"), "{} is not a ref id", rule.id);
            assert!(rule.entry().is_some(), "{}", rule.id);
            let section = match rule.part {
                Part::Section(key) => Some(key),
                _ => None,
            };
            for key in rule.anchor.into_iter().chain(section) {
                assert!(key.starts_with("sec-"), "{} has anchor {key}", rule.label);
            }
        }
    }

    #[test]
    fn a_place_survives_its_address() {
        let read = |path: &str| {
            let (path, query) = match path.split_once('?') {
                Some((path, query)) => (path, Some(query)),
                None => (path, None),
            };
            let parts: Vec<&str> = path.split('/').skip(1).collect();
            Place::parse(&parts, query)
        };
        for (group, of) in GROUPS.iter().enumerate() {
            let place = Place::of_group(group);
            assert_eq!(read(&place.path()), Some(place));
            for open in 0..of.rules.len() {
                for all in [false, true] {
                    let place = Place {
                        group,
                        open: Some(open),
                        all,
                    };
                    assert_eq!(read(&place.path()), Some(place), "{}", place.path());
                }
            }
        }
        assert_eq!(Place::parse(&[], None), Some(Place::default()));
        assert_eq!(read("/actions/no-such-rule"), Some(Place::of_group(1)));
        assert_eq!(read("/no-such-group"), None);
        assert_eq!(read("/actions/standard/more"), None);
    }

    fn text(words: &str) -> Inline {
        Inline::text(words)
    }

    fn para(content: Vec<Inline>) -> Block {
        Block::Paragraph {
            style: Default::default(),
            content,
        }
    }

    fn bold(lead: &str, rest: &str) -> Block {
        para(vec![
            Inline::Strong {
                c: vec![text(lead)],
            },
            text(rest),
        ])
    }

    fn heading(level: u8, anchor: &str) -> Block {
        Block::Heading {
            level,
            anchor: Some(anchor.into()),
            content: vec![text(anchor)],
        }
    }

    fn marker(note: &str) -> Inline {
        Inline::Sup {
            c: vec![Inline::Link {
                target: EntryId::parse("ref/rule/a").unwrap(),
                anchor: Some(note.into()),
                c: vec![text("1")],
            }],
        }
    }

    fn table(cell: Vec<Inline>) -> Block {
        Block::Table(Table {
            body: vec![TableRow {
                cells: vec![TableCell {
                    content: cell,
                    ..TableCell::default()
                }],
            }],
            ..Table::default()
        })
    }

    fn link() -> Block {
        Block::EntryLink {
            target: EntryId::parse("ref/rule/b").unwrap(),
            title: "B".into(),
        }
    }

    #[test]
    fn a_section_has_its_own_text_and_only_the_notes_that_it_cites() {
        let first = table(vec![text("-1"), marker("footnote-1")]);
        let second = table(vec![text("-2"), marker("footnote-2")]);
        let note = |n: &str| [heading(6, &format!("footnote-{n}")), para(vec![text(n)])];
        let mut body = vec![
            para(vec![text("Intro")]),
            heading(3, "sec-a"),
            first.clone(),
        ];
        body.extend([heading(4, "sec-inner"), para(vec![text("Inner")])]);
        body.extend([heading(3, "sec-b"), second.clone()]);
        body.extend(note("1"));
        body.extend(note("2"));
        body.push(link());
        let part = |key| excerpt(&body, Part::Section(key), false).map(|(blocks, _)| blocks);
        let inner = [heading(4, "sec-inner"), para(vec![text("Inner")])];
        let want = [vec![first], inner.to_vec(), note("1").to_vec()].concat();
        assert_eq!(part("sec-a"), Some(want));
        assert_eq!(
            part("sec-b"),
            Some([vec![second], note("2").to_vec()].concat())
        );
        assert_eq!(part("sec-c"), None);
        // The whole entry keeps every note, and leaves its links to its page.
        let (whole, more) = excerpt(&body, Part::Whole, false).unwrap();
        assert_eq!((whole.len(), more), (body.len() - 1, false));
    }

    #[test]
    fn a_name_has_its_own_half_of_a_shared_entry() {
        let after = para(vec![text("More on it")]);
        let body = [
            bold("Grappled:", " one"),
            after.clone(),
            bold("Pinned:", " two"),
        ];
        let part = |lead| excerpt(&body, Part::From(lead), false).map(|(blocks, _)| blocks);
        assert_eq!(part("Grappled"), Some(vec![body[0].clone(), after]));
        assert_eq!(part("Pinned"), Some(vec![body[2].clone()]));
        assert_eq!(part("Prone"), None);
    }

    #[test]
    fn a_long_text_shows_its_start_in_whole_paragraphs() {
        let long = |words: usize| para(vec![text(&"word ".repeat(words))]);
        let at_most = vec![long(100), long(150)];
        assert_eq!(
            excerpt(&at_most, Part::Whole, false),
            Some((at_most, false))
        );
        let body = vec![long(40), long(60), long(151)];
        let start = excerpt(&body, Part::Whole, false);
        assert_eq!(start, Some((body[..2].to_vec(), true)));
        assert_eq!(excerpt(&body, Part::Whole, true), Some((body, false)));
        // One long paragraph has nothing after it.
        let one = vec![long(400)];
        assert_eq!(excerpt(&one, Part::Whole, false), Some((one, false)));
    }
}
