//! The layout of printed statistics: which rows of a body's stat blocks stand together, in what
//! order, and which values stand in the strip that closes a block (#1013, #911, decision
//! `2026-12-24-statistics-as-printed-with-a-strip`).
//!
//! The corpus keeps statistics as labelled rows. This module arranges them and never rewrites
//! them: every word of a row's value is in the layout exactly once, beside the label of its row,
//! and a label that no rule knows becomes a line of its own. [`faults`] checks both for a body,
//! and says what it does not check. `cargo xtask content` runs it on every entry of the library.
//!
//! The client draws a [`Layout`] in the order it holds, so the order here is the order of the
//! screen and of a screen reader.

use crate::headings::plain_text;
use crate::{Block, Inline, StatRow};
use std::collections::{BTreeMap, BTreeSet};

/// One label with its value.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Pair {
    pub label: String,
    /// The label is for a screen reader only: the value reads by itself, as `Large` does.
    pub hidden: bool,
    /// The label is a part of the row's value, such as `3/day` or `Str`.
    pub in_value: bool,
    /// The labels of the rows this pair draws, as the corpus writes them.
    pub rows: Vec<String>,
    pub value: Vec<Inline>,
    /// Small lines under a value of the strip. One without a label is only its value.
    pub under: Vec<Pair>,
    /// A cell of the strip that takes a whole row.
    pub wide: bool,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum LineKind {
    /// `CR 4; XP 1,200`.
    #[default]
    Plain,
    /// `Neutral Large magical beast`: the values run on without a separator.
    Run,
    /// A level or a use of a spell list, one step in.
    Sub,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Line {
    pub kind: LineKind,
    pub pairs: Vec<Pair>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Strip {
    /// The values used in play, up to four beside each other.
    Play,
    /// Armor class, hit points, initiative and the saves of a creature.
    Vitals,
    /// The six ability scores.
    Abilities,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Part {
    /// The name of a printed section that the corpus keeps in one block with the others.
    Section(&'static str),
    Lines(Vec<Line>),
    Strip(Strip, Vec<Pair>),
}

/// How one block draws.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Layout {
    pub title: Option<String>,
    /// The parts stand between the two rules.
    pub framed: bool,
    pub parts: Vec<Part>,
    /// The parts under the lower rule.
    pub below: Vec<Part>,
}

impl Layout {
    /// The block draws nothing: its text moved into another block, or its heading lost its text.
    pub fn draws_nothing(&self) -> bool {
        self.title.is_none() && self.parts.is_empty() && self.below.is_empty()
    }
}

/// The title that the import gave to each spell's block. It says nothing on a spell's page.
const GENERIC_TITLE: &str = "Spell statistics";

// ---- the text of a value ------------------------------------------------------------------

fn flat(items: &[Inline], out: &mut String) {
    for item in items {
        match item {
            Inline::Text { v } => out.push_str(v),
            Inline::Break => out.push('\n'),
            Inline::Em { c }
            | Inline::Strong { c }
            | Inline::Sup { c }
            | Inline::Sub { c }
            | Inline::Link { c, .. } => flat(c, out),
        }
    }
}

/// The part of `items` from byte `from` to byte `to` of its flat text. A link or a marker keeps
/// its node around the part it holds.
fn cut(items: &[Inline], from: usize, to: usize) -> Vec<Inline> {
    fn walk(items: &[Inline], at: &mut usize, from: usize, to: usize) -> Vec<Inline> {
        let mut out = Vec::new();
        for item in items {
            let start = *at;
            let mut inner = |c: &[Inline]| walk(c, at, from, to);
            let kept = match item {
                Inline::Text { v } => {
                    *at += v.len();
                    let (a, b) = (from.max(start), to.min(*at));
                    (a < b).then(|| Inline::text(&v[a - start..b - start]))
                }
                Inline::Break => {
                    *at += 1;
                    (from <= start && start < to).then_some(Inline::Break)
                }
                Inline::Em { c } => Some(Inline::Em { c: inner(c) }),
                Inline::Strong { c } => Some(Inline::Strong { c: inner(c) }),
                Inline::Sup { c } => Some(Inline::Sup { c: inner(c) }),
                Inline::Sub { c } => Some(Inline::Sub { c: inner(c) }),
                Inline::Link { target, anchor, c } => Some(Inline::Link {
                    target: target.clone(),
                    anchor: anchor.clone(),
                    c: inner(c),
                }),
            };
            out.extend(kept.filter(|kept| match kept {
                Inline::Em { c }
                | Inline::Strong { c }
                | Inline::Sup { c }
                | Inline::Sub { c }
                | Inline::Link { c, .. } => !c.is_empty(),
                _ => true,
            }));
        }
        out
    }
    walk(items, &mut 0, from, to)
}

/// A row with its flat text, so a rule can name a part of it by its place.
#[derive(Clone)]
struct Row {
    label: String,
    /// The label that the corpus writes. A row that a rule cut from another keeps the other's.
    source: String,
    key: String,
    value: Vec<Inline>,
    text: String,
    /// The section of a creature's row, as [`sections_of`] finds it among its neighbours.
    section: usize,
}

impl Row {
    fn new(label: &str, value: &[Inline]) -> Self {
        let mut text = String::new();
        flat(value, &mut text);
        let label = label.trim();
        Row {
            label: label.to_string(),
            source: label.to_string(),
            key: label.to_lowercase(),
            value: value.to_vec(),
            text,
            section: TOP,
        }
    }

    /// The value from `from` to `to`, without the spaces at its ends.
    fn part(&self, from: usize, to: usize) -> Vec<Inline> {
        let text = &self.text[from..to];
        let start = from + text.len() - text.trim_start().len();
        cut(&self.value, start, start + text.trim().len())
    }

    fn pair(&self, label: &str, value: Vec<Inline>) -> Pair {
        Pair {
            label: label.to_string(),
            rows: vec![self.source.clone()],
            value,
            ..Pair::default()
        }
    }

    fn whole(&self, label: &str) -> Pair {
        self.pair(label, self.value.clone())
    }

    /// `value`, a part of this row, as a row with the label `label`.
    fn cut_off(&self, label: &str, value: &[Inline]) -> Row {
        Row {
            source: self.source.clone(),
            ..Row::new(label, value)
        }
    }

    /// A small line without a label.
    fn note(&self, from: usize, to: usize) -> Pair {
        self.pair("", self.part(from, to))
    }
}

/// The first letter in upper case, for a label that the import wrote in small letters.
fn capital(text: &str) -> String {
    let mut chars = text.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

/// `items` with the case of its first letter changed, when it starts with plain text.
fn first_letter(items: &[Inline], upper: bool) -> Vec<Inline> {
    let mut items = items.to_vec();
    if let Some(Inline::Text { v }) = items.first_mut() {
        let mut chars = v.chars();
        if let Some(first) = chars.next() {
            let first: String = match upper {
                true => first.to_uppercase().collect(),
                false => first.to_lowercase().collect(),
            };
            *v = first + chars.as_str();
        }
    }
    items
}

/// The byte of the `(` that the `)` at the end of `text` closes.
fn open_of_last(text: &str) -> Option<usize> {
    let mut depth = 0usize;
    for (at, ch) in text.char_indices().rev() {
        match ch {
            ')' => depth += 1,
            '(' => {
                depth = depth.checked_sub(1)?;
                if depth == 0 {
                    return Some(at);
                }
            }
            _ => {}
        }
    }
    None
}

/// The byte of the `)` that closes the `(` at the start of `text`.
fn close_of_first(text: &str) -> Option<usize> {
    let mut depth = 0usize;
    for (at, ch) in text.char_indices() {
        match ch {
            '(' => depth += 1,
            ')' => {
                depth = depth.checked_sub(1)?;
                if depth == 0 {
                    return Some(at);
                }
            }
            _ => {}
        }
    }
    None
}

/// A value of the strip: the words in brackets at its end and a closing `see text` go under it.
/// `(D)` stays, because it is a mark of the duration and not a remark.
fn peeled(row: &Row, label: &str) -> Pair {
    let text = row.text.as_str();
    let mut end = text.trim_end().len();
    let mut under = Vec::new();
    loop {
        let head = &text[..end];
        let cut_at = if head.ends_with(')')
            && let Some(open) = open_of_last(head)
            && head[..open].ends_with(' ')
            && &head[open..] != "(D)"
        {
            under.insert(0, row.note(open + 1, end - 1));
            open
        } else if let Some(at) = head.rfind([';', ','])
            && head[at + 1..]
                .trim_start()
                .to_lowercase()
                .starts_with("see ")
        {
            under.insert(0, row.note(at + 1, end));
            at
        } else {
            break;
        };
        end = text[..cut_at].trim_end_matches([' ', ';', ',']).len();
    }
    if end == 0 {
        return row.whole(label);
    }
    Pair {
        under,
        ..row.pair(label, row.part(0, end))
    }
}

/// Where the first number of a creature's value ends: at the first bracket, comma or semicolon
/// that is not inside a number.
fn number_end(text: &str) -> usize {
    let bytes = text.as_bytes();
    (0..bytes.len())
        .find(|&at| match bytes[at] {
            b'(' | b';' | b'\n' => true,
            b',' => !bytes.get(at + 1).is_some_and(u8::is_ascii_digit),
            _ => false,
        })
        .unwrap_or(text.len())
}

// ---- lines --------------------------------------------------------------------------------

fn line(pairs: Vec<Pair>) -> Line {
    Line {
        kind: LineKind::Plain,
        pairs,
    }
}

/// Labels that the books print on one line, for every block that is no creature's.
const TOGETHER: &[&[&str]] = &[
    &["cr", "xp"],
    &["aura", "cl"],
    &["slot", "price", "weight"],
    &["slot", "cost", "weight"],
    &["price", "weight"],
    &["cost", "weight"],
    &["requirements", "cost"],
    &["requirements", "price"],
    &["alignment", "ego"],
    &["int", "wis", "cha"],
];

/// Rows as printed: each on its own line in the order of the corpus, but the neighbours that the
/// books print on one line stay together.
fn plain_lines(rows: &[Row]) -> Vec<Line> {
    let mut out = Vec::new();
    let mut at = 0;
    while at < rows.len() {
        let run = TOGETHER
            .iter()
            .filter(|group| {
                rows.len() - at >= group.len()
                    && group
                        .iter()
                        .zip(&rows[at..])
                        .all(|(key, row)| *key == row.key)
            })
            .map(|group| group.len())
            .max()
            .unwrap_or(1);
        out.push(line(
            rows[at..at + run]
                .iter()
                .map(|row| row.whole(&capital(&row.label)))
                .collect(),
        ));
        at += run;
    }
    out
}

// ---- strips by label ----------------------------------------------------------------------

fn take(rows: &mut Vec<Row>, key: &str) -> Option<Row> {
    let at = rows.iter().position(|row| row.key == key)?;
    Some(rows.remove(at))
}

/// The row for a cell of a play strip. A value that is only a dash is nothing to play with: its
/// row stays with the others and prints as a line.
fn take_value(rows: &mut Vec<Row>, key: &str) -> Option<Row> {
    let at = rows.iter().position(|row| row.key == key)?;
    (!is_dash(&rows[at].text)).then(|| rows.remove(at))
}

fn is_dash(text: &str) -> bool {
    matches!(text.trim(), "-" | "–" | "—")
}

fn has(rows: &[Row], key: &str) -> bool {
    rows.iter().any(|row| row.key == key)
}

/// A value longer than this takes a whole row of the strip, in the size of the text.
const LONG: usize = 60;

/// Whole rows come after the others, so no hole stays between two values. No cells, no strip.
fn play_strip(mut cells: Vec<Pair>) -> Option<Part> {
    if cells.is_empty() {
        return None;
    }
    for cell in &mut cells {
        cell.wide |= plain_text(&cell.value).chars().count() > LONG;
    }
    let (wide, narrow): (Vec<Pair>, Vec<Pair>) = cells.into_iter().partition(|cell| cell.wide);
    Some(Part::Strip(
        Strip::Play,
        narrow.into_iter().chain(wide).collect(),
    ))
}

/// The cells of a strip for the rows with these labels.
fn cells_of(rows: &mut Vec<Row>, cells: &[(&str, &str)]) -> Vec<Pair> {
    let mut out = Vec::new();
    for (key, label) in cells {
        if let Some(row) = take_value(rows, key) {
            out.push(peeled(&row, label));
        }
    }
    out
}

/// What a spell aims at. Printed under one of these names, and at most two of them.
const AIMS: &[&str] = &[
    "target",
    "targets",
    "area",
    "effect",
    "target or area",
    "target or targets",
    "area or target",
];

fn spell(mut rows: Vec<Row>) -> Vec<Part> {
    let mut lines = Vec::new();
    if let Some(school) = take(&mut rows, "school") {
        let mut pair = school.whole("School");
        for (key, open, close) in [("subschool", " (", ")"), ("descriptors", " [", "]")] {
            if let Some(row) = take(&mut rows, key) {
                pair.rows.push(row.label);
                pair.value.push(Inline::text(open));
                pair.value.extend(row.value);
                pair.value.push(Inline::text(close));
            }
        }
        lines.push(line(vec![pair]));
    }
    for (key, label) in [("level", "Level"), ("components", "Components")] {
        lines.extend(take(&mut rows, key).map(|row| line(vec![row.whole(label)])));
    }
    let mut cells = Vec::new();
    for (key, label) in [
        ("casting time", "Casting time"),
        ("range", "Range"),
        ("duration", "Duration"),
        ("saving throw", "Saving throw"),
    ] {
        cells.extend(take_value(&mut rows, key).map(|row| peeled(&row, label)));
    }
    if let Some(row) = take_value(&mut rows, "spell resistance") {
        match cells.last_mut().filter(|cell| cell.label == "Saving throw") {
            Some(save) => save.under.push(row.whole("Spell resistance")),
            None => cells.push(peeled(&row, "Spell resistance")),
        }
    }
    let (aims, rest): (Vec<Row>, Vec<Row>) = rows
        .into_iter()
        .partition(|row| AIMS.contains(&row.key.as_str()) && !is_dash(&row.text));
    cells.extend(aims.iter().map(|row| Pair {
        wide: true,
        ..row.whole(&row.label)
    }));
    lines.extend(plain_lines(&rest));
    std::iter::once(Part::Lines(lines))
        .chain(play_strip(cells))
        .collect()
}

/// The rows that say what a failed save or a sprung trap does. They stand below the block.
fn effects(rows: &mut Vec<Row>) -> Vec<Part> {
    let (effects, rest): (Vec<Row>, Vec<Row>) = std::mem::take(rows)
        .into_iter()
        .partition(|row| row.key == "effect" || row.key.ends_with(" effect"));
    *rows = rest;
    match effects.is_empty() {
        true => Vec::new(),
        false => vec![Part::Lines(plain_lines(&effects))],
    }
}

/// A block with a strip that its labels decide: a spell, a drug, a trap, a haunt, an affliction
/// or a weapon. `Err` returns the rows of any other block.
fn by_labels(mut rows: Vec<Row>) -> Result<Layout, Vec<Row>> {
    let all = |rows: &[Row], keys: &[&str]| keys.iter().all(|key| has(rows, key));
    let any = |rows: &[Row], keys: &[&str]| keys.iter().any(|key| has(rows, key));
    let mut below = Vec::new();
    let cells = if has(&rows, "casting time") && any(&rows, &["range", "components"]) {
        return Ok(Layout {
            framed: true,
            parts: spell(rows),
            ..Layout::default()
        });
    } else if all(&rows, &["fortitude dc", "addiction"]) {
        below = effects(&mut rows);
        cells_of(
            &mut rows,
            &[
                ("fortitude dc", "Fortitude DC"),
                ("damage", "Damage"),
                ("addiction", "Addiction"),
            ],
        )
    } else if all(&rows, &["notice", "trigger"]) {
        let notice = take_value(&mut rows, "notice").map(|row| Pair {
            wide: true,
            ..row.whole("Notice")
        });
        let mut cells = cells_of(
            &mut rows,
            &[("hp", "hp"), ("trigger", "Trigger"), ("reset", "Reset")],
        );
        cells.extend(notice);
        cells
    } else if has(&rows, "trigger") && any(&rows, &["disable device", "disable device dc"]) {
        below = effects(&mut rows);
        cells_of(
            &mut rows,
            &[
                ("perception", "Perception"),
                ("perception dc", "Perception DC"),
                ("disable device", "Disable Device"),
                ("disable device dc", "Disable Device DC"),
                ("trigger", "Trigger"),
                ("reset", "Reset"),
            ],
        )
    } else if any(&rows, &["save", "save dc"])
        && any(
            &rows,
            &["onset", "frequency", "cure", "effect", "contracted"],
        )
    {
        below = effects(&mut rows);
        cells_of(
            &mut rows,
            &[
                ("save", "Save"),
                ("save dc", "Save DC"),
                ("onset", "Onset"),
                ("frequency", "Frequency"),
                ("cure", "Cure"),
            ],
        )
    } else if all(&rows, &["damage", "critical"]) {
        ["damage", "critical", "range"]
            .into_iter()
            .filter_map(|key| take_value(&mut rows, key))
            .map(|row| row.whole(&row.label))
            .collect()
    } else if all(&rows, &["weapon: dmg (m)", "weapon: critical"]) {
        carried_weapon(&mut rows)
    } else {
        return Err(rows);
    };
    let mut parts = Vec::new();
    if !rows.is_empty() {
        parts.push(Part::Lines(plain_lines(&rows)));
    }
    parts.extend(play_strip(cells));
    Ok(Layout {
        framed: true,
        parts,
        below,
        ..Layout::default()
    })
}

/// A weapon of the older rows, which hold one damage for each size.
fn carried_weapon(rows: &mut Vec<Row>) -> Vec<Pair> {
    let name = |row: &Row| row.label.trim_start_matches("Weapon: ").to_string();
    let mut cells: Vec<Pair> = Vec::new();
    for key in [
        "dmg (m)", "dmg (s)", "dmg (l)", "dmg (t)", "critical", "range",
    ] {
        let Some(row) = take_value(rows, &format!("weapon: {key}")) else {
            continue;
        };
        let pair = row.whole(&name(&row));
        match cells.first_mut().filter(|_| key.starts_with("dmg")) {
            Some(damage) => damage.under.push(pair),
            None => cells.push(pair),
        }
    }
    cells
}

// ---- creatures ----------------------------------------------------------------------------

const TOP: usize = 0;
const DEFENSE: usize = 1;
const OFFENSE: usize = 2;
const STATISTICS: usize = 3;
const ECOLOGY: usize = 4;
const SECTIONS: [&str; 5] = ["", "Defense", "Offense", "Statistics", "Ecology"];

/// Where a row of a creature stands. Rows of one `group` share a line; 0 is a line of its own.
struct Place {
    keys: &'static [&'static str],
    label: &'static str,
    section: usize,
    order: u8,
    group: u8,
}

const fn place(
    keys: &'static [&'static str],
    label: &'static str,
    section: usize,
    order: u8,
    group: u8,
) -> Place {
    Place {
        keys,
        label,
        section,
        order,
        group,
    }
}

/// The run-on lines: race and class, and alignment, size and type.
const RACE: u8 = 2;
const KIND: u8 = 3;
/// The place of an unknown row among the known ones of its section.
const UNKNOWN: u8 = 50;

/// The printed order of a creature's statistics. A label with two keys is one that the monsters
/// and the NPCs of the corpus write in two ways; the label drawn is the printed one. An empty
/// label keeps the label of the row.
const PLACES: &[Place] = &[
    place(&["cr", "challenge rating"], "CR", TOP, 0, 1),
    place(&["xp", "experience points"], "XP", TOP, 1, 1),
    place(&["mr", "mythic rank"], "", TOP, 2, 1),
    place(&["sex"], "", TOP, 3, RACE),
    place(&["race"], "", TOP, 4, RACE),
    place(&["class levels"], "", TOP, 5, RACE),
    place(&["alignment"], "", TOP, 6, KIND),
    place(&["size"], "", TOP, 7, KIND),
    place(&["type"], "", TOP, 8, KIND),
    place(&["subtype"], "", TOP, 9, KIND),
    place(&["init", "initiative"], "Init", TOP, 10, 4),
    place(&["senses"], "", TOP, 11, 4),
    place(
        &[
            "tremorsense",
            "blindsight",
            "blindsense",
            "lifesense",
            "thoughtsense",
            "greensight",
            "keen scent",
            "keenscent",
        ],
        "",
        TOP,
        12,
        4,
    ),
    place(&["perception"], "", TOP, 13, 4),
    place(&["aura"], "", TOP, 14, 0),
    place(&["ac", "armor class"], "AC", DEFENSE, 0, 5),
    place(&["touch"], "", DEFENSE, 1, 5),
    place(&["flat-footed"], "", DEFENSE, 2, 5),
    place(&["ac modifiers"], "", DEFENSE, 3, 0),
    place(&["natural armor"], "", DEFENSE, 3, 0),
    place(&["hp", "hit points"], "hp", DEFENSE, 4, 6),
    place(&["hit dice"], "", DEFENSE, 5, 6),
    place(&["regen", "fh"], "", DEFENSE, 6, 6),
    place(&["fort", "ref", "will"], "", DEFENSE, 7, 7),
    place(
        &["defensive abilities", "defensive ability"],
        "Defensive Abilities",
        DEFENSE,
        8,
        0,
    ),
    place(&["dr"], "DR", DEFENSE, 60, 8),
    place(&["immune"], "", DEFENSE, 61, 8),
    place(&["resist"], "", DEFENSE, 62, 8),
    place(&["sr"], "SR", DEFENSE, 63, 8),
    place(&["weaknesses", "vulner"], "", DEFENSE, 64, 9),
    place(&["speed"], "", OFFENSE, 0, 0),
    place(&["melee"], "", OFFENSE, 1, 0),
    place(&["ranged"], "", OFFENSE, 2, 0),
    place(&["space"], "", OFFENSE, 3, 10),
    place(&["reach"], "", OFFENSE, 4, 10),
    place(&["reach p"], "", OFFENSE, 5, 10),
    place(
        &["special attacks", "spec att"],
        "Special Attacks",
        OFFENSE,
        6,
        0,
    ),
    place(&["breath weapon"], "", OFFENSE, 7, 0),
    place(&["ability scores"], "", STATISTICS, 0, 0),
    place(
        &["base atk", "base attack bonus"],
        "Base Atk",
        STATISTICS,
        1,
        11,
    ),
    place(&["cmb", "combat maneuver bonus"], "CMB", STATISTICS, 2, 11),
    place(
        &["cmd", "combat maneuver defense"],
        "CMD",
        STATISTICS,
        3,
        11,
    ),
    place(&["feats"], "", STATISTICS, 4, 0),
    place(&["skills"], "", STATISTICS, 5, 12),
    place(&["racial modifiers"], "", STATISTICS, 6, 12),
    place(&["languages"], "", STATISTICS, 7, 0),
    place(&["sq", "special qualities"], "SQ", STATISTICS, 8, 0),
    place(&["combat gear"], "Combat Gear", STATISTICS, 9, 0),
    place(&["other gear"], "Other Gear", STATISTICS, 10, 0),
    place(&["gear"], "", STATISTICS, 11, 0),
    place(&["boon"], "", STATISTICS, 12, 0),
    place(&["environment"], "", ECOLOGY, 0, 0),
    place(&["organization"], "", ECOLOGY, 1, 0),
    place(&["treasure"], "", ECOLOGY, 2, 0),
];

/// `(section, order, group, label)` of a row. A section of `None` is a row no rule knows.
fn placed(row: &Row) -> (Option<usize>, u8, u8, String) {
    if let Some(place) = PLACES
        .iter()
        .find(|place| place.keys.contains(&row.key.as_str()))
    {
        let label = match place.label {
            "" => capital(&row.label),
            label => label.to_string(),
        };
        return (Some(place.section), place.order, place.group, label);
    }
    let label = capital(&row.label);
    // `Sorcerer spells known`, `Domain spell-like abilities`: one row for the whole list.
    let list = [
        "spells known",
        "spells prepared",
        "spell-like abilities",
        "spell-like ability",
    ];
    if list.iter().any(|end| row.key.ends_with(end)) {
        return (Some(OFFENSE), UNKNOWN + 1, 0, label);
    }
    (None, UNKNOWN, 0, label)
}

/// Gives each row of the block that opens a creature its section. A row that no rule knows goes
/// with the known row before it: the hardness of a vehicle follows its armor class.
fn sections_of(rows: &mut [Row]) {
    let mut last = TOP;
    for row in rows {
        last = placed(row).0.unwrap_or(last);
        row.section = last;
    }
}

/// The rows of a distance that the import cut to a bare number get the printed unit back.
fn with_feet(row: &Row) -> Vec<Inline> {
    let bare = row.text.starts_with(|ch: char| ch.is_ascii_digit())
        && row
            .text
            .chars()
            .all(|ch| ch.is_ascii_digit() || matches!(ch, '-' | '/'));
    let mut value = row.value.clone();
    if bare {
        value.push(Inline::text(" ft."));
    }
    value
}

fn creature_pair(row: &Row, group: u8, label: String) -> Pair {
    let mut pair = row.whole(&label);
    match row.key.as_str() {
        "alignment" | "size" => pair.value = first_letter(&row.value, true),
        "type" => pair.value = first_letter(&row.value, false),
        "subtype" => pair.value = subtype(row),
        "space" | "reach" | "tremorsense" | "blindsight" | "blindsense" | "lifesense"
        | "thoughtsense" | "greensight" => pair.value = with_feet(row),
        _ => {}
    }
    pair.hidden = matches!(group, RACE | KIND);
    pair
}

/// `Aquatic, Demon` reads `(aquatic, demon)`, as the books print it. A name of several words
/// with capitals, such as `Great Old One`, keeps them.
fn subtype(row: &Row) -> Vec<Inline> {
    let mut out = vec![Inline::text("(")];
    match row.value.as_slice() {
        [Inline::Text { v }] if !v.trim_start().starts_with('(') => {
            let names: Vec<String> = v
                .split(", ")
                .map(|name| match name.chars().skip(1).any(char::is_uppercase) {
                    true => name.to_string(),
                    false => name.to_lowercase(),
                })
                .collect();
            out.push(Inline::text(names.join(", ")));
        }
        [Inline::Text { v }] => return vec![Inline::text(v)],
        value => out.extend_from_slice(value),
    }
    out.push(Inline::text(")"));
    out
}

const ABILITIES: [&str; 6] = ["Str", "Dex", "Con", "Int", "Wis", "Cha"];

/// The strip of six from the one row or the six rows that hold the scores. `None` leaves the
/// rows alone, as for a companion's `Str +2, Con +2`.
fn abilities(rows: &mut Vec<Row>) -> Option<Part> {
    let score = |mut pair: Pair| {
        // A creature without a score prints a dash.
        if plain_text(&pair.value).trim() == "-" {
            pair.value = vec![Inline::text("—")];
        }
        pair
    };
    if let Some(at) = rows.iter().position(|row| row.key == "ability scores") {
        let row = &rows[at];
        let mut cells = Vec::new();
        let mut from = 0;
        for part in row.text.split(',') {
            let start = from + part.len() - part.trim_start().len();
            let name = part.trim_start().get(..3)?;
            if ABILITIES.get(cells.len()) != Some(&name) {
                return None;
            }
            let part_row = Row::new(&row.label, &row.part(start + 3, from + part.len()));
            cells.push(score(Pair {
                in_value: true,
                ..peeled(&part_row, name)
            }));
            from += part.len() + 1;
        }
        if cells.len() != 6 {
            return None;
        }
        rows.remove(at);
        return Some(Part::Strip(Strip::Abilities, cells));
    }
    if !ABILITIES.iter().all(|name| has(rows, &name.to_lowercase())) {
        return None;
    }
    let cells = ABILITIES
        .iter()
        .filter_map(|name| take(rows, &name.to_lowercase()).map(|row| score(peeled(&row, name))))
        .collect();
    Some(Part::Strip(Strip::Abilities, cells))
}

/// The lines of one section, in the printed order. The rows that no rule knows keep the order of
/// the source among each other. They stand after the known rows of the section, but in Defense
/// before the line that starts with damage reduction.
fn section_lines(rows: Vec<Row>) -> Vec<Line> {
    let mut rows: Vec<(u8, u8, String, Row)> = rows
        .into_iter()
        .map(|row| {
            let (_, order, group, label) = placed(&row);
            (order, group, label, row)
        })
        .collect();
    cast_iron_sort::sort_by_key(&mut rows, |row| row.0);
    let mut out: Vec<Line> = Vec::new();
    let mut last = 0;
    for (_, group, label, row) in rows {
        // `Reach P` is the reach of one weapon: `5 ft. (15 ft. with tentacles)`.
        if row.key == "reach p"
            && let Some(reach) = out
                .last_mut()
                .and_then(|line| line.pairs.last_mut())
                .filter(|pair| pair.label == "Reach")
        {
            reach.rows.push(row.label);
            reach.value.push(Inline::text(" ("));
            reach.value.extend(row.value);
            reach.value.push(Inline::text(")"));
            continue;
        }
        let pair = creature_pair(&row, group, label);
        match out.last_mut().filter(|_| group != 0 && group == last) {
            Some(line) => line.pairs.push(pair),
            None => out.push(Line {
                kind: match group {
                    RACE | KIND => LineKind::Run,
                    _ => LineKind::Plain,
                },
                pairs: vec![pair],
            }),
        }
        last = group;
    }
    out
}

/// A list of spells or spell-like abilities: one line for each level or use.
fn spell_list(rows: Vec<Row>) -> Vec<Part> {
    let mut rows: Vec<(u8, Row)> = rows
        .into_iter()
        .map(|row| {
            let order = match row.key.as_str() {
                "caster level" => 0,
                "concentration" => 1,
                "constant" => 2,
                "at will" => 3,
                "per hour" => 4,
                "per day" => 5,
                "per week" => 6,
                "per month" => 7,
                "per year" => 8,
                _ => 9,
            };
            (order, row)
        })
        .collect();
    cast_iron_sort::sort_by_key(&mut rows, |row| row.0);
    let mut out: Vec<Line> = Vec::new();
    for (order, row) in rows {
        let label = capital(&row.label);
        if order == 1
            && let Some(first) = out.first_mut()
        {
            first.pairs.push(row.whole(&label));
            continue;
        }
        if order == 5
            && let Some(uses) = uses(&row)
        {
            out.extend(uses);
            continue;
        }
        let level = row.key.starts_with(|ch: char| ch.is_ascii_digit())
            || row.key == "cantrips"
            || (2..9).contains(&order);
        out.push(Line {
            kind: match level {
                true => LineKind::Sub,
                false => LineKind::Plain,
            },
            pairs: vec![row.whole(&label)],
        });
    }
    vec![Part::Lines(out)]
}

/// `3/day: web` and `1/day: fly`, the lines of one `Per day` row, as a line for each use.
fn uses(row: &Row) -> Option<Vec<Line>> {
    let mut out = Vec::new();
    let mut from = 0;
    for part in row.text.split('\n') {
        let (label, _) = part.split_once(':')?;
        if !label.starts_with(|ch: char| ch.is_ascii_digit())
            || !label.contains("/day")
            || label.len() > 24
        {
            return None;
        }
        out.push(Line {
            kind: LineKind::Sub,
            pairs: vec![Pair {
                in_value: true,
                ..row.pair(label, row.part(from + label.len() + 1, from + part.len()))
            }],
        });
        from += part.len() + 1;
    }
    Some(out)
}

/// The rows of a creature that go into its strip, from every block of its statistics.
fn vitals(blocks: &mut BTreeMap<usize, Vec<Row>>) -> Option<Part> {
    let mut find = |keys: &[&str], left: &mut dyn FnMut(&Row) -> Option<Row>| {
        blocks.values_mut().find_map(|rows| {
            let at = rows
                .iter()
                .position(|row| keys.contains(&row.key.as_str()))?;
            let row = rows.remove(at);
            if let Some(rest) = left(&row) {
                rows.insert(at, rest);
            }
            Some(row)
        })
    };
    let ac = find(&["ac", "armor class"], &mut |row| {
        ac_modifiers(row).map(|rest| rest.1)
    })?;
    let mut cells = vec![armor_class(&ac)];
    for (key, label) in [("touch", "touch"), ("flat-footed", "flat-footed")] {
        if let Some(row) = find(&[key], &mut |_| None) {
            cells[0].under.push(row.whole(label));
        }
    }
    if let Some(row) = find(&["hp", "hit points"], &mut |_| None) {
        cells.push(hit_points(&row));
    }
    // One row holds the senses in the value of the initiative: they stay a line.
    let init = find(&["init", "initiative"], &mut |row| {
        let end = number_end(&row.text);
        let rest = row.text[end..].trim_start_matches([';', ' ']);
        (!rest.is_empty()).then(|| {
            row.cut_off(
                "Init",
                &row.part(row.text.len() - rest.len(), row.text.len()),
            )
        })
    });
    if let Some(row) = init {
        cells.push(row.pair("Init", row.part(0, number_end(&row.text))));
    }
    let mut notes = Vec::new();
    for (key, label) in [("fort", "Fort"), ("ref", "Ref"), ("will", "Will")] {
        let Some(row) = find(&[key], &mut |_| None) else {
            continue;
        };
        let end = number_end(&row.text);
        cells.push(row.pair(label, row.part(0, end)));
        let rest = &row.text[end..];
        // After a semicolon the note speaks of every save; in brackets, of the one it follows.
        if let Some(shared) = rest.strip_prefix(';') {
            notes.push(row.note(row.text.len() - shared.len(), row.text.len()));
        } else if !rest.trim().is_empty() {
            notes.push(row.pair(label, row.part(end, row.text.len())));
        }
    }
    if !notes.is_empty() {
        cells.push(Pair {
            label: "Fort, Ref, Will".to_string(),
            hidden: true,
            wide: true,
            under: notes,
            ..Pair::default()
        });
    }
    Some(Part::Strip(Strip::Vitals, cells))
}

/// Where the armor class with its touch and flat-footed values ends in a row that prints all
/// three, and the row of what follows: `+3 armor, +1 Dex; +4 dodge vs. giants`.
fn ac_modifiers(row: &Row) -> Option<(usize, Row)> {
    let text = &row.text;
    let end = text.find(['(', ';']).unwrap_or(text.len());
    let mut value = match close_of_first(&text[end..]) {
        Some(close) if text[end..].starts_with('(') => {
            let mut value = row.part(end + 1, end + close);
            value.extend(cut(&row.value, end + close + 1, text.len()));
            value
        }
        _ => row.part(end, text.len()),
    };
    if let Some(Inline::Text { v }) = value.first_mut() {
        *v = v.trim_start_matches([';', ' ']).to_string();
    }
    (!plain_text(&value).trim().is_empty()).then(|| (end, row.cut_off("AC modifiers", &value)))
}

fn armor_class(row: &Row) -> Pair {
    let end = row.text.find(['(', ';']).unwrap_or(row.text.len());
    let mut parts = Vec::new();
    let mut from = 0;
    for part in row.text[..end].split(',') {
        parts.push((from, from + part.len()));
        from += part.len() + 1;
    }
    let (first, rest) = parts.split_first().expect("a split has a first part");
    Pair {
        under: rest
            .iter()
            .filter(|(from, to)| !row.text[*from..*to].trim().is_empty())
            .map(|(from, to)| row.note(*from, *to))
            .collect(),
        ..row.pair("AC", row.part(first.0, first.1))
    }
}

/// `45 (5d6+25); fast healing 5`: the number, then the dice and each remark under it.
fn hit_points(row: &Row) -> Pair {
    let end = number_end(&row.text);
    let mut under = Vec::new();
    let mut at = end;
    while at < row.text.len() {
        let rest = &row.text[at..];
        let skipped = rest.len() - rest.trim_start_matches([' ', ';', ',', '\n']).len();
        at += skipped;
        let rest = &row.text[at..];
        if rest.is_empty() {
            break;
        }
        let (from, to, next) = match close_of_first(rest).filter(|_| rest.starts_with('(')) {
            Some(close) => (at + 1, at + close, at + close + 1),
            None => {
                let to = at + rest.find(';').unwrap_or(rest.len());
                (at, to, to)
            }
        };
        under.push(row.note(from, to));
        at = next;
    }
    Pair {
        under,
        ..row.pair("hp", row.part(0, end))
    }
}

/// The block that opens a creature's statistics: it has a rating, or, when no block opened them
/// yet, the armor class and the hit points. A trap and a haunt have a rating too.
fn opens_creature(rows: &[Row], open: bool) -> bool {
    let any = |keys: &[&str]| keys.iter().any(|key| has(rows, key));
    (any(&["cr", "challenge rating"]) && !any(&["trigger", "notice"]))
        || (!open && any(&["ac", "armor class"]) && any(&["hp", "hit points"]))
}

/// The paragraph above an NPC's block: `Elf fighter 5`, then `CN Medium humanoid (elf)`.
fn kind_paragraph(block: &Block) -> Option<Vec<Line>> {
    let Block::Paragraph { content, .. } = block else {
        return None;
    };
    let row = Row::new("", content);
    let last = row.text.trim_end().rsplit('\n').next()?;
    let mut words = last.split_whitespace();
    let alignment = ["LG", "NG", "CG", "LN", "N", "CN", "LE", "NE", "CE"];
    let size = [
        "Fine",
        "Diminutive",
        "Tiny",
        "Small",
        "Medium",
        "Large",
        "Huge",
        "Gargantuan",
        "Colossal",
    ];
    if !alignment.contains(&words.next()?) || !size.contains(&words.next()?) {
        return None;
    }
    let count = row.text.trim_end().split('\n').count();
    let mut from = 0;
    let mut lines = Vec::new();
    for (at, part) in row.text.trim_end().split('\n').enumerate() {
        let label = match at + 1 == count {
            true => "Alignment, size and type",
            false => "Race and class",
        };
        lines.push(Line {
            kind: LineKind::Run,
            pairs: vec![Pair {
                hidden: true,
                rows: Vec::new(),
                ..row.pair(label, row.part(from, from + part.len()))
            }],
        });
        from += part.len() + 1;
    }
    Some(lines)
}

/// The parts of a block that belongs to a creature.
fn creature_parts(mut rows: Vec<Row>, kind: Vec<Line>, strip: Option<Part>) -> Vec<Vec<Part>> {
    let ability = abilities(&mut rows);
    let mut sections: Vec<Vec<Row>> = vec![Vec::new(); SECTIONS.len()];
    for row in rows {
        // A row that the strip left behind, as the armor modifiers, has a rule of its own.
        sections[placed(&row).0.unwrap_or(row.section)].push(row);
    }
    let mut ability = ability;
    let mut out = Vec::new();
    for (at, rows) in sections.into_iter().enumerate() {
        let mut parts = Vec::new();
        let mut lines = section_lines(rows);
        if at == TOP {
            // The rating stands first, then what the creature is.
            let after = lines
                .iter()
                .take_while(|line| {
                    line.pairs
                        .first()
                        .is_some_and(|pair| matches!(pair.label.as_str(), "CR" | "XP"))
                })
                .count();
            lines.splice(after..after, kind.iter().cloned());
        }
        if at == STATISTICS {
            parts.extend(ability.take());
        }
        if !lines.is_empty() {
            parts.push(Part::Lines(lines));
        }
        if at == TOP {
            parts.extend(strip.clone());
        }
        out.push(parts);
    }
    out
}

// ---- a body -------------------------------------------------------------------------------

/// A paragraph that prints one row: `**Save:** Fortitude DC 13`.
fn paragraph_row(block: &Block) -> Option<Row> {
    let Block::Paragraph { content, .. } = block else {
        return None;
    };
    let (Inline::Strong { c }, value) = content.split_first()? else {
        return None;
    };
    let label = plain_text(c);
    let label = label.trim().strip_suffix(':')?;
    let known = [
        "type",
        "save",
        "onset",
        "frequency",
        "effect",
        "initial effect",
        "secondary effect",
        "cure",
    ];
    let whole = Row::new(label, value);
    known.contains(&whole.key.as_str()).then(|| {
        let value = whole.part(0, whole.text.len());
        Row::new(label, &value)
    })
}

/// The layouts of a body, by the index of the block that each one draws. Every top-level stat
/// block has one. A paragraph whose text moved into a block has an empty one: it draws nothing.
/// So has a heading when everything under it moved, as the `Defense` of an NPC whose rows all
/// stand in the strip.
pub fn layouts(body: &[Block]) -> BTreeMap<usize, Layout> {
    let mut out = BTreeMap::new();
    // The rows of each stat block, and the block that opens the creature it belongs to.
    let mut blocks: BTreeMap<usize, Vec<Row>> = BTreeMap::new();
    let mut opener: Option<usize> = None;
    let mut members: BTreeMap<usize, usize> = BTreeMap::new();
    for (index, block) in body.iter().enumerate() {
        match block {
            Block::Heading { level, .. } if *level <= 2 => opener = None,
            Block::StatBlock { rows, .. } => {
                let mut rows: Vec<Row> = rows
                    .iter()
                    .map(|row| Row::new(&row.label, &row.value))
                    .collect();
                if opens_creature(&rows, opener.is_some()) {
                    opener = Some(index);
                    sections_of(&mut rows);
                } else if opener.is_none() {
                    // A poison sold as an item prints its rows as paragraphs after the price.
                    let more: Vec<Row> =
                        body[index + 1..].iter().map_while(paragraph_row).collect();
                    if has(&more, "save") {
                        for at in 0..more.len() {
                            out.insert(index + 1 + at, Layout::default());
                        }
                        rows.extend(more);
                    }
                }
                if let Some(opener) = opener {
                    members.insert(index, opener);
                }
                blocks.insert(index, rows);
            }
            _ => {}
        }
    }
    let mut strips: BTreeMap<usize, Part> = BTreeMap::new();
    let openers: BTreeSet<usize> = cast_iron_sort::set_of(members.values().copied());
    for opener in openers {
        let mut own: BTreeMap<usize, Vec<Row>> = BTreeMap::new();
        for (index, _) in members.iter().filter(|(_, of)| **of == opener) {
            own.extend(blocks.remove(index).map(|rows| (*index, rows)));
        }
        if let Some(strip) = vitals(&mut own) {
            strips.insert(opener, strip);
        }
        blocks.extend(own);
    }
    let mut framed = false;
    for (index, block) in body.iter().enumerate() {
        if matches!(block, Block::Heading { level, .. } if *level <= 2) {
            framed = false;
        }
        let Block::StatBlock {
            title,
            rows: source,
        } = block
        else {
            continue;
        };
        let rows = blocks.remove(&index).unwrap_or_default();
        let title = title.clone().filter(|title| title != GENERIC_TITLE);
        let opener = members.get(&index).copied();
        let mut layout = if opener == Some(index) {
            let kind = index
                .checked_sub(1)
                .filter(|_| !has(&rows, "type"))
                .and_then(|before| kind_paragraph(&body[before]));
            if kind.is_some() {
                out.insert(index - 1, Layout::default());
            }
            let mut sections =
                creature_parts(rows, kind.unwrap_or_default(), strips.remove(&index)).into_iter();
            let parts = sections.next().unwrap_or_default();
            let mut below = Vec::new();
            // A heading of the corpus right above the block already names its section.
            let above = match index.checked_sub(1).map(|before| &body[before]) {
                Some(Block::Heading { content, .. }) => plain_text(content),
                _ => String::new(),
            };
            for (name, section) in SECTIONS[1..].iter().zip(sections) {
                if !section.is_empty() {
                    if above.trim() != *name {
                        below.push(Part::Section(name));
                    }
                    below.extend(section);
                }
            }
            Layout {
                framed: source.len() > 1 && !parts.is_empty(),
                parts,
                below,
                ..Layout::default()
            }
        } else {
            match by_labels(rows) {
                Ok(layout) => layout,
                Err(rows) if opener.is_some() && title.is_some() => Layout {
                    parts: spell_list(rows),
                    ..Layout::default()
                },
                Err(mut rows) if opener.is_some() => {
                    // The block stands under the heading of its section, so the rows stay in it.
                    let ability = abilities(&mut rows);
                    let lines = section_lines(rows);
                    let lines = (!lines.is_empty()).then_some(Part::Lines(lines));
                    Layout {
                        parts: ability.into_iter().chain(lines).collect(),
                        ..Layout::default()
                    }
                }
                Err(rows) => Layout {
                    framed: rows.len() > 1 && !framed,
                    parts: vec![Part::Lines(plain_lines(&rows))],
                    ..Layout::default()
                },
            }
        };
        layout.title = title;
        framed |= layout.framed;
        out.insert(index, layout);
    }
    // From the end, so that a heading over emptied headings goes too.
    if out.values().any(Layout::draws_nothing) {
        for (index, block) in body.iter().enumerate().rev() {
            let Block::Heading { level: own, .. } = block else {
                continue;
            };
            let mut under = (index + 1..body.len())
                .take_while(
                    |at| !matches!(&body[*at], Block::Heading { level, .. } if level <= own),
                )
                .map(|at| out.get(&at).is_some_and(Layout::draws_nothing))
                .peekable();
            // A heading that has nothing under it in the corpus is the corpus's to repair.
            if under.peek().is_some() && under.all(|nothing| nothing) {
                out.insert(index, Layout::default());
            }
        }
    }
    out
}

/// The layout of a stat block that stands inside a list or a quote: its rows as printed.
pub fn plain(rows: &[StatRow]) -> Layout {
    let rows: Vec<Row> = rows
        .iter()
        .map(|row| Row::new(&row.label, &row.value))
        .collect();
    Layout {
        parts: vec![Part::Lines(plain_lines(&rows))],
        ..Layout::default()
    }
}

// ---- the proof ----------------------------------------------------------------------------

/// The labels that are drawn in another form than the corpus writes them. [`faults`] takes no
/// other change of a label than its case, so a new short form needs a line here.
const RENAMED: &[(&str, &str)] = &[
    ("challenge rating", "CR"),
    ("experience points", "XP"),
    ("initiative", "Init"),
    ("armor class", "AC"),
    ("armor class", "AC modifiers"),
    ("ac", "AC modifiers"),
    ("hit points", "hp"),
    ("defensive ability", "Defensive Abilities"),
    ("spec att", "Special Attacks"),
    ("base attack bonus", "Base Atk"),
    ("combat maneuver bonus", "CMB"),
    ("combat maneuver defense", "CMD"),
    ("special qualities", "SQ"),
];

/// Whether the drawn label of `pair` names one of its rows.
fn names_its_row(pair: &Pair) -> bool {
    // The label is a part of the value, so its words are counted with the value.
    if pair.in_value {
        return true;
    }
    let label = pair.label.to_lowercase();
    pair.rows.iter().any(|row| {
        let row = row.to_lowercase();
        label == row
            || row.strip_prefix("weapon: ") == Some(&label)
            || RENAMED.contains(&(row.as_str(), &pair.label))
    })
}

/// The words, links and raised marks of values, counted for each part of the page (between two
/// headings of level 1 or 2, so for each stat set) and each row label.
#[derive(Default)]
struct Tally {
    counts: BTreeMap<(usize, String, String), i64>,
    /// The labels of rows that one pair draws together, as `Reach P` in `Reach`: the first one.
    joined: BTreeMap<String, String>,
}

impl Tally {
    fn add(&mut self, at: usize, row: &str, key: String, by: i64) {
        let row = row.trim().to_lowercase();
        let row = self.joined.get(&row).cloned().unwrap_or(row);
        *self.counts.entry((at, row, key)).or_default() += by;
    }

    fn words(&mut self, at: usize, row: &str, text: &str, by: i64) {
        for word in text.split_whitespace() {
            let word = word
                .trim_matches(['(', ')', '[', ']', ',', ';', ':'])
                .to_lowercase()
                .replace('—', "-");
            if !word.is_empty() {
                self.add(at, row, word, by);
            }
        }
    }

    fn value(&mut self, at: usize, row: &str, items: &[Inline], by: i64) {
        let mut text = String::new();
        flat(items, &mut text);
        self.words(at, row, &text, by);
        self.nodes(at, row, items, by);
    }

    fn nodes(&mut self, at: usize, row: &str, items: &[Inline], by: i64) {
        for item in items {
            match item {
                Inline::Link { target, anchor, c } => {
                    self.add(at, row, format!("link to {target} {anchor:?}"), by);
                    self.nodes(at, row, c, by);
                }
                Inline::Sup { c } => {
                    self.add(at, row, "a raised mark".to_string(), by);
                    self.nodes(at, row, c, by);
                }
                Inline::Em { c } | Inline::Strong { c } | Inline::Sub { c } => {
                    self.nodes(at, row, c, by);
                }
                Inline::Text { .. } | Inline::Break => {}
            }
        }
    }

    /// A pair without a row is a line that the corpus keeps as a paragraph; its row is ``.
    fn pair(&mut self, at: usize, pair: &Pair, labels: &mut BTreeMap<String, i64>) {
        let row = pair.rows.first().map_or("", String::as_str);
        self.value(at, row, &pair.value, 1);
        if pair.in_value {
            self.words(at, row, &pair.label, 1);
        }
        for row in &pair.rows {
            *labels.entry(row.clone()).or_default() += 1;
        }
        for under in &pair.under {
            self.pair(at, under, labels);
        }
    }
}

/// The headings among `blocks` that stand over nothing: the end or a heading of the same or a
/// higher level follows directly.
fn bare(blocks: &[(usize, &Block)]) -> BTreeSet<usize> {
    let mut out = BTreeSet::new();
    for (at, (index, block)) in blocks.iter().enumerate() {
        let Block::Heading { level: own, .. } = block else {
            continue;
        };
        let over = match blocks.get(at + 1) {
            Some((_, Block::Heading { level, .. })) => level > own,
            next => next.is_some(),
        };
        if !over {
            out.insert(*index);
        }
    }
    out
}

/// The titles of the headings that have nothing under them in the corpus itself. No layout made
/// them so, and they are no fault of one.
pub fn bare_headings(body: &[Block]) -> Vec<String> {
    let blocks: Vec<(usize, &Block)> = body.iter().enumerate().collect();
    bare(&blocks)
        .into_iter()
        .map(|at| title_of(&body[at]))
        .collect()
}

fn title_of(block: &Block) -> String {
    match block {
        Block::Heading { content, .. } => plain_text(content),
        _ => String::new(),
    }
}

/// What the layouts of `body` get wrong: empty for a sound one. Each finding is a sentence for a
/// maintainer.
///
/// It compares the rows of the top-level stat blocks, and the paragraphs that moved into them,
/// with the layouts, separately for each part of the page between two headings of level 1 or 2:
///
/// - each word, link and raised mark of a value is drawn as often as the corpus has it, in a
///   pair that belongs to a row of the same label;
/// - the label drawn is the label of that row, in any case, or its form in `RENAMED`;
/// - no heading loses all its text to the strip and stays, and none goes that has text.
///
/// It does not see:
///
/// - the order of rows and words, punctuation, brackets, the case of a letter, and whether a
///   value stands in a line or in the strip;
/// - two rows of one part of the page that share a label and swap their values, and an exchange
///   between rows that one pair draws together (`School` with its descriptors);
/// - the unit `ft.` that a bare distance gets back, beyond its count;
/// - a stat block inside a list or a quote, which draws as printed;
/// - anything the client does: how `rich.rs` draws a layout, its `changed` tags, and a body that
///   the client changes before it draws it.
pub fn faults(body: &[Block]) -> Vec<String> {
    let layouts = layouts(body);
    let mut tally = Tally::default();
    let mut labels: BTreeMap<String, i64> = BTreeMap::new();
    let mut out = Vec::new();
    let mut drawn_pairs: Vec<(usize, &Pair)> = Vec::new();
    let mut parts_of_page = Vec::new();
    let mut at = 0;
    for block in body {
        at += usize::from(matches!(block, Block::Heading { level, .. } if *level <= 2));
        parts_of_page.push(at);
    }
    for (index, layout) in &layouts {
        for part in layout.parts.iter().chain(&layout.below) {
            let pairs: Vec<&Pair> = match part {
                Part::Section(_) => Vec::new(),
                Part::Lines(lines) => lines.iter().flat_map(|line| &line.pairs).collect(),
                Part::Strip(_, cells) => cells.iter().collect(),
            };
            for pair in pairs {
                if pair.label.is_empty() {
                    out.push("a line or a cell of the strip has no label".to_string());
                }
                drawn_pairs.push((parts_of_page[*index], pair));
            }
        }
    }
    for (_, pair) in &drawn_pairs {
        let labelled = pair.under.iter().filter(|under| !under.label.is_empty());
        for pair in std::iter::once(*pair).chain(labelled) {
            if !pair.rows.is_empty() && !names_its_row(pair) {
                out.push(format!(
                    "a row labelled {} is drawn as {}",
                    pair.rows.join(", "),
                    pair.label
                ));
            }
            if pair.rows.is_empty() && !pair.hidden {
                out.push(format!("no row has the value drawn as {}", pair.label));
            }
        }
        for row in pair.rows.iter().skip(1) {
            tally
                .joined
                .insert(row.to_lowercase(), pair.rows[0].to_lowercase());
        }
    }
    // The unit that a creature's bare distance gets back is no printed word of the row.
    let mut units: BTreeMap<(usize, String), i64> = BTreeMap::new();
    for (index, block) in body.iter().enumerate() {
        let at = parts_of_page[index];
        match block {
            Block::StatBlock { rows, .. } => {
                for row in rows {
                    tally.value(at, &row.label, &row.value, -1);
                    *labels.entry(row.label.trim().to_string()).or_default() -= 1;
                    let row = Row::new(&row.label, &row.value);
                    if with_feet(&row).len() > row.value.len() {
                        *units.entry((at, row.key)).or_default() += 1;
                    }
                }
                if !layouts.contains_key(&index) {
                    out.push(format!("block {index} has no layout"));
                }
            }
            Block::Paragraph { content, .. } if layouts.contains_key(&index) => {
                match paragraph_row(block) {
                    Some(row) => {
                        tally.value(at, &row.label, &row.value, -1);
                        *labels.entry(row.label).or_default() -= 1;
                    }
                    None => tally.value(at, "", content, -1),
                }
            }
            _ => {}
        }
    }
    let mut drawn = BTreeMap::new();
    for (at, pair) in &drawn_pairs {
        tally.pair(*at, pair, &mut drawn);
    }
    for ((at, row, word), count) in tally.counts {
        match count {
            0 => {}
            1.. if word == "ft."
                && units
                    .get(&(at, row.clone()))
                    .is_some_and(|units| count <= *units) => {}
            1.. => out.push(format!("drawn {count} times too often in {row}: {word}")),
            _ => out.push(format!("lost {} times in {row}: {word}", -count)),
        }
    }
    for (label, count) in labels {
        if drawn.get(&label).copied().unwrap_or_default() < -count {
            out.push(format!("no line draws a row labelled {label}"));
        }
    }
    let source: Vec<(usize, &Block)> = body.iter().enumerate().collect();
    let gone = |index: &usize| layouts.get(index).is_some_and(Layout::draws_nothing);
    let stays: Vec<(usize, &Block)> = source
        .iter()
        .filter(|(index, _)| !gone(index))
        .copied()
        .collect();
    for index in bare(&stays).difference(&bare(&source)) {
        out.push(format!(
            "the heading {} stands over nothing",
            title_of(&body[*index])
        ));
    }
    for (index, block) in &source {
        let Block::Heading { level: own, .. } = block else {
            continue;
        };
        let next = stays.iter().find(|(at, _)| at > index);
        let over = next
            .is_some_and(|(_, next)| !matches!(next, Block::Heading { level, .. } if level <= own));
        if gone(index) && over {
            out.push(format!(
                "the heading {} is gone, but not its text",
                title_of(block)
            ));
        }
    }
    out
}

#[cfg(test)]
mod tests;
