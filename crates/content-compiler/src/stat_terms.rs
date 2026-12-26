//! The terms of a creature's stat lines that have a short text (#1155): which names of which line
//! lead to which entry, and `stat-terms.json` with the texts.
//!
//! A name counts only when it stands for exactly one entry. An unknown or ambiguous name gets
//! nothing, and `stat-terms.tsv` in the reports lists it. The matches are no links of the entry,
//! so no page lists the creature under `Mentioned in` for them.

use cast_iron_schema::rule_lists::RuleLists;
use cast_iron_schema::stat_layout::{Layout, Pair, Part, layouts};
use cast_iron_schema::stat_terms::{
    StatLine, StatTerm, StatText, StatTexts, first_sentence, own_name, own_text,
};
use cast_iron_schema::{
    Block, EntryId, EntryKind, Inline, RelationKind, RelationLabel, RuleEntry, SpellLists,
    TypedFields,
};
use std::collections::{BTreeMap, BTreeSet};

/// The written lines that explain a value and not a name (`stat_term` in the corpus), with the name
/// that a note gives them: their entries are whole chapters of the rules.
const VALUES: [(&str, &str); 4] = [
    ("ref/rule/armor-class", "Touch and flat-footed"),
    (
        "ref/rule/big-and-little-creatures-in-combat",
        "Space and reach",
    ),
    ("ref/rule/combat-maneuvers", "CMB and CMD"),
    ("ref/rule/critical-hits", "Critical range"),
];
const ARMOR_CLASS: &str = VALUES[0].0;
const SPACE: &str = VALUES[1].0;
const MANEUVERS: &str = VALUES[2].0;
const CRITICAL: &str = VALUES[3].0;

/// Words that a spell-like ability puts before the name of the spell.
const METAMAGIC: [&str; 9] = [
    "quickened",
    "empowered",
    "maximized",
    "extended",
    "enlarged",
    "heightened",
    "widened",
    "intensified",
    "silent",
];

/// What a compile found.
#[derive(Debug, Default)]
pub struct Taken {
    /// `None` when no line has a term: no file is written.
    pub texts: Option<StatTexts>,
    pub note: Option<String>,
    /// `stat-terms.tsv`: the names without a text, the most common first.
    pub report: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Sort {
    Ability,
    Feat,
    Spell,
}

impl Sort {
    fn slug(self) -> &'static str {
        match self {
            Self::Ability => "ability",
            Self::Feat => "feat",
            Self::Spell => "spell",
        }
    }
}

/// What the terms of a line are.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Holds {
    /// Names between commas.
    Names(Sort),
    /// Attacks: the names of riders stand in the brackets.
    Attacks,
    /// Only the name of the rule itself, as `DR 10/magic`, and the traits of a type.
    Traits,
    Nothing,
}

/// A name as every spelling of it compares: `Dispel Magic, Greater` is `greater dispel magic`.
fn key(name: &str) -> String {
    let name = match name.split_once(", ") {
        Some((first, last)) if !last.contains(',') => format!("{last} {first}"),
        _ => name.to_string(),
    };
    let mut out = String::new();
    for ch in name.chars() {
        match ch {
            '\'' | '’' => {}
            ch if ch.is_alphanumeric() => out.extend(ch.to_lowercase()),
            _ if !out.ends_with(' ') && !out.is_empty() => out.push(' '),
            _ => {}
        }
    }
    out.truncate(out.trim_end().len());
    out
}

/// One name to one entry; `None` for a name that several entries share.
#[derive(Default)]
struct Names(BTreeMap<String, Option<EntryId>>);

impl Names {
    fn add(&mut self, title: &str, id: &EntryId) {
        self.0
            .entry(key(title))
            .and_modify(|held| {
                if held.as_ref() != Some(id) {
                    *held = None;
                }
            })
            .or_insert_with(|| Some(id.clone()));
    }

    fn get(&self, name: &str) -> Option<&EntryId> {
        self.0.get(name)?.as_ref()
    }
}

/// A value as one text, with the links that stand in it. Raised marks are no part of a name.
#[derive(Default)]
struct Value<'a> {
    text: String,
    links: Vec<(usize, &'a EntryId)>,
}

impl<'a> Value<'a> {
    fn of(items: &'a [Inline]) -> Self {
        let mut value = Self::default();
        value.push(items);
        value
    }

    fn push(&mut self, items: &'a [Inline]) {
        for item in items {
            match item {
                Inline::Text { v } => self.text.push_str(v),
                Inline::Break => self.text.push('\n'),
                Inline::Sup { .. } => {}
                Inline::Em { c } | Inline::Strong { c } | Inline::Sub { c } => self.push(c),
                Inline::Link { target, c, .. } => {
                    self.links.push((self.text.len(), target));
                    self.push(c);
                }
            }
        }
    }

    /// The parts between the separators that stand outside brackets.
    fn items(&self) -> Vec<(usize, usize)> {
        let mut out = Vec::new();
        let (mut depth, mut from) = (0usize, 0);
        for (at, ch) in self.text.char_indices() {
            match ch {
                '(' | '[' => depth += 1,
                ')' | ']' => depth = depth.saturating_sub(1),
                ',' | ';' | '\n' if depth == 0 => {
                    out.push((from, at));
                    from = at + 1;
                }
                _ => {}
            }
        }
        out.push((from, self.text.len()));
        out
    }

    fn links_in(&self, from: usize, to: usize) -> impl Iterator<Item = (usize, &'a EntryId)> {
        self.links
            .iter()
            .copied()
            .filter(move |(at, _)| (from..to).contains(at))
    }
}

/// The name at the start of an item: `fast healing 5 (cold iron)` is `fast healing`, and `3/day:
/// fly` is `fly`.
fn head(item: &str) -> String {
    let item = item.split(['(', '[']).next().unwrap_or_default();
    let item = match item.split_once(':') {
        Some((_, rest)) => rest,
        None => item,
    };
    let words: Vec<&str> = item
        .split_whitespace()
        .take_while(|word| !word.starts_with(|ch: char| ch.is_ascii_digit() || "+-–—".contains(ch)))
        .collect();
    key(&words.join(" "))
}

/// The keys of a line label whose row is named after the rule that it states.
fn rule_of_label(label: &str) -> String {
    let label = key(label);
    match label.as_str() {
        "dr" => "damage reduction".into(),
        "sr" => "spell resistance".into(),
        "immune" => "immunity".into(),
        "resist" => "resistance".into(),
        "regen" => "regeneration".into(),
        "fh" => "fast healing".into(),
        "vulner" => "vulnerabilities".into(),
        _ => label,
    }
}

fn holds(label: &str, title: Option<&str>) -> Holds {
    let label = label.trim().to_lowercase();
    let is = |labels: &[&str]| labels.contains(&label.as_str());
    let magic = title.is_some_and(|title| {
        let title = title.to_lowercase();
        title.contains("spell") || title.contains("magic") || title.contains("psychic")
    });
    let list = [
        "spells",
        "spells known",
        "spells prepared",
        "spell-like abilities",
        "spell-like ability",
        "psychoactive powers",
        "psychic magic",
    ]
    .iter()
    .any(|end| label.ends_with(end));
    if is(&[
        "senses",
        "aura",
        "hp",
        "defensive abilities",
        "weaknesses",
        "special attacks",
        "breath weapon",
        "sq",
        "languages",
    ]) {
        Holds::Names(Sort::Ability)
    } else if label == "feats" {
        Holds::Names(Sort::Feat)
    } else if is(&["melee", "ranged"]) {
        Holds::Attacks
    } else if is(&["immune", "dr", "resist", "sr"]) {
        Holds::Traits
    } else if is(&[
        "caster level",
        "concentration",
        "opposition schools",
        "prohibited schools",
    ]) {
        Holds::Nothing
    } else if magic
        || list
        || is(&["at will", "constant", "cantrips"])
        || label.contains("/day")
        || label.starts_with("per ")
        || label.starts_with(|ch: char| ch.is_ascii_digit())
    {
        Holds::Names(Sort::Spell)
    } else {
        Holds::Nothing
    }
}

/// Whether an attack prints a range or a multiplier of its own: `1d8+4/19-20` or `1d12/×3`.
fn has_critical(text: &str) -> bool {
    text.match_indices('/').any(|(at, _)| {
        let rest = &text[at + 1..];
        rest.starts_with('×')
            || rest
                .strip_prefix('x')
                .is_some_and(|rest| rest.starts_with(|ch: char| ch.is_ascii_digit()))
            || rest.get(2..5) == Some("-20")
            || rest.get(2..).is_some_and(|rest| rest.starts_with("–20"))
    })
}

struct Counts {
    found: BTreeMap<Sort, usize>,
    missed: BTreeMap<(Sort, String), usize>,
}

struct Matcher {
    rules: Names,
    abilities: Names,
    feats: Names,
    spells: Names,
    /// Every entry that can have a row in the file.
    known: BTreeSet<EntryId>,
    values: BTreeSet<&'static str>,
}

/// The creature's own abilities by name: the blocks that start with it.
type Own = BTreeMap<String, Vec<u32>>;

impl Matcher {
    /// The rule of a name. `Burn` of a kineticist costs hit points; only the attack has dice.
    fn rule(&self, name: &str, item: &str) -> Option<&EntryId> {
        let name = match name {
            "vulnerable" | "vulnerable to" | "vulnerability" => "vulnerabilities",
            name if name.starts_with("vulnerable to ") || name.starts_with("vulnerability to ") => {
                "vulnerabilities"
            }
            "fear aura" | "fear cone" | "fear ray" => "fear",
            "tremor sense" => "tremorsense",
            "low light" => "low light vision",
            name => name,
        };
        if name == "burn" && !item.contains(|ch: char| ch.is_ascii_digit()) {
            return None;
        }
        if name == "burn" && item.contains("point") {
            return None;
        }
        self.rules.get(name)
    }

    fn spell(&self, mut name: &str) -> Option<&EntryId> {
        loop {
            if let Some(id) = self.spells.get(name) {
                return Some(id);
            }
            match name.split_once(' ') {
                Some((first, rest)) if METAMAGIC.contains(&first) => name = rest,
                _ => return None,
            }
        }
    }

    fn named(&self, sort: Sort, label: &str, name: &str, item: &str) -> Option<&EntryId> {
        let find = |name: &str| match sort {
            Sort::Ability => self
                .rule(name, item)
                .or_else(|| self.abilities.get(name))
                // A constant spell stands among the senses: `see invisibility`.
                .or_else(|| {
                    matches!(label, "Senses" | "Aura")
                        .then(|| self.spell(name))
                        .flatten()
                }),
            Sort::Feat => self.feats.get(name),
            Sort::Spell => self.spell(name).or_else(|| self.rule(name, item)),
        };
        // A raised mark that the source lost: `DodgeB`, `IdentifyD`.
        let marked = || match sort {
            Sort::Feat => name.strip_suffix(['b', 'm']).and_then(find),
            Sort::Spell => name.strip_suffix(['d', 'm']).and_then(find),
            Sort::Ability => None,
        };
        find(name).or_else(marked)
    }

    fn terms(
        &self,
        pair: &Pair,
        title: Option<&str>,
        own: &Own,
        block: u32,
        counts: &mut Counts,
    ) -> Vec<StatTerm> {
        // The ability that stands under this block, or else the first of its name.
        let own_of = |name: &str| {
            own.get(name).map(|blocks| {
                StatTerm::Own(*blocks.iter().find(|at| **at > block).unwrap_or(&blocks[0]))
            })
        };
        let mut out: Vec<StatTerm> = Vec::new();
        let mut add = |term: StatTerm| {
            if !out.contains(&term) {
                out.push(term);
            }
        };
        let value_term = |id: &str| {
            self.values
                .contains(id)
                .then(|| EntryId::parse(id).ok().map(StatTerm::Entry))
                .flatten()
        };
        match pair.label.as_str() {
            "AC" => value_term(ARMOR_CLASS),
            "CMB" => value_term(MANEUVERS),
            "Space" => value_term(SPACE),
            _ => None,
        }
        .into_iter()
        .for_each(&mut add);
        let holds = holds(&pair.label, title);
        let names_rule = rule_of_label(&pair.label);
        if holds != Holds::Names(Sort::Spell)
            && let Some(term) = own_of(&names_rule)
                .or_else(|| self.rules.get(&names_rule).cloned().map(StatTerm::Entry))
        {
            add(term);
        }
        if holds == Holds::Nothing {
            return out;
        }
        let values =
            std::iter::once(&pair.value).chain(pair.under.iter().map(|under| &under.value));
        for value in values.map(|value| Value::of(value)) {
            if holds == Holds::Attacks && has_critical(&value.text) {
                value_term(CRITICAL).into_iter().for_each(&mut add);
            }
            for (from, to) in value.items() {
                let item = &value.text[from..to];
                let name = head(item);
                let links: Vec<(usize, &EntryId)> = value
                    .links_in(from, to)
                    .filter(|(_, id)| self.known.contains(*id))
                    .collect();
                let bracket = from + item.find('(').unwrap_or(item.len());
                match holds {
                    Holds::Names(sort) => {
                        let linked = links.iter().find(|(at, _)| *at < bracket);
                        let term = own_of(&name).or_else(|| {
                            linked
                                .map(|(_, id)| *id)
                                .or_else(|| self.named(sort, &pair.label, &name, item))
                                .cloned()
                                .map(StatTerm::Entry)
                        });
                        if !name.is_empty()
                            && name != "perception"
                            && !matches!(pair.label.as_str(), "hp" | "Languages")
                        {
                            match term {
                                Some(_) => *counts.found.entry(sort).or_default() += 1,
                                None => *counts.missed.entry((sort, name)).or_default() += 1,
                            }
                        }
                        term.into_iter().for_each(&mut add);
                    }
                    Holds::Attacks => {
                        // `bite +5 (1d6+3 plus poison and grab)`, and `web (+5 ranged)`.
                        let inner = &value.text[bracket..to];
                        let parts = inner
                            .split(" plus ")
                            .flat_map(|part| part.split(" and "))
                            .flat_map(|part| part.split([',', ';', '(', ')']));
                        for part in std::iter::once(&value.text[from..bracket]).chain(parts) {
                            let name = head(part);
                            let term = own_of(&name)
                                .or_else(|| self.rule(&name, part).cloned().map(StatTerm::Entry));
                            term.into_iter().for_each(&mut add);
                        }
                    }
                    Holds::Traits if name.ends_with(" traits") => {
                        self.rules
                            .get(&name)
                            .cloned()
                            .map(StatTerm::Entry)
                            .into_iter()
                            .for_each(&mut add);
                    }
                    _ => {}
                }
                // A link inside brackets, as in `change shape (wolf, beast shape I)`.
                for (_, id) in links.iter().filter(|(at, _)| *at >= bracket) {
                    if holds != Holds::Attacks
                        || self.rules.0.values().flatten().any(|rule| rule == *id)
                    {
                        add(StatTerm::Entry((*id).clone()));
                    }
                }
            }
        }
        out
    }
}

fn drawn(layout: &Layout) -> impl Iterator<Item = &Pair> {
    layout
        .parts
        .iter()
        .chain(&layout.below)
        .flat_map(|part| match part {
            Part::Section(_) => Vec::new(),
            Part::Lines(lines) => lines.iter().flat_map(|line| &line.pairs).collect(),
            Part::Strip(_, cells) => cells.iter().collect(),
        })
        .filter(|pair| !pair.hidden)
}

fn own_abilities(body: &[Block]) -> Own {
    let mut own = Own::new();
    for at in 0..body.len() {
        if let Some(name) = own_name(body, at) {
            let name = name.split('(').next().unwrap_or_default();
            own.entry(key(name)).or_default().push(at as u32);
        }
    }
    own.remove("");
    own
}

/// Fills `stat_terms` of the creatures in `entries` (sorted by id). `spells` holds the summary line
/// of each spell and `rules` the written lines.
pub fn take(entries: &mut [RuleEntry], spells: &SpellLists, rules: Option<&RuleLists>) -> Taken {
    let Some(rules) = rules else {
        return Taken::default();
    };
    // The short text of each entry that can be a term.
    let mut lines: BTreeMap<EntryId, String> = BTreeMap::new();
    let mut matcher = Matcher {
        rules: Names::default(),
        abilities: Names::default(),
        feats: Names::default(),
        spells: Names::default(),
        known: BTreeSet::new(),
        values: rules
            .stat_terms
            .iter()
            .filter_map(|row| VALUES.iter().find(|value| value.0 == row.id.as_str()))
            .map(|value| value.0)
            .collect(),
    };
    for row in &rules.universal_monster_rules {
        lines.insert(row.id.clone(), row.summary.clone());
    }
    for row in &rules.stat_terms {
        // A named ability is shared by classes. Match it only on ability lines, never as
        // a spell, a row label or a rider on a weapon attack.
        if !matcher.values.contains(row.id.as_str())
            && let Ok(at) = entries.binary_search_by(|entry| entry.id.cmp(&row.id))
        {
            let title = &entries[at].title;
            matcher.abilities.add(title, &row.id);
            if row.id.as_str() == "ref/ability/channel-energy" {
                matcher.abilities.add("Channel positive energy", &row.id);
                matcher.abilities.add("Channel negative energy", &row.id);
            }
        }
        lines.insert(row.id.clone(), row.summary.clone());
    }
    for (spell, detail) in spells.spells.iter().zip(&spells.details) {
        lines.insert(spell.0.clone(), detail.gist.clone());
    }
    let mut revisions: BTreeMap<EntryId, Vec<EntryId>> = BTreeMap::new();
    for entry in entries.iter() {
        // An add-on or a revision prints the name of its base. It is not what a stat block means.
        // `Mythic Dodge` in a stat block is the mythic version, whose title can be `Dodge`.
        let mut attached = false;
        let mut mythic = false;
        for relation in &entry.relations {
            attached |= matches!(relation.kind, RelationKind::Addon | RelationKind::Revision);
            mythic |= relation.label == Some(RelationLabel::Mythic);
            if relation.kind == RelationKind::Revision {
                revisions
                    .entry(relation.target.clone())
                    .or_default()
                    .push(entry.id.clone());
            }
        }
        let names = match entry.kind {
            EntryKind::Feat => {
                if let TypedFields::Feat(fields) = &entry.fields {
                    let benefit = fields.benefit.as_deref().and_then(first_sentence);
                    lines.insert(entry.id.clone(), benefit.unwrap_or_default());
                }
                &mut matcher.feats
            }
            EntryKind::Spell => &mut matcher.spells,
            _ if rules
                .universal_monster_rules
                .iter()
                .any(|row| row.id == entry.id) =>
            {
                // The page `Trample and Stampede` is the rule `trample`, and its id says so.
                if let Some(name) = entry.id.as_str().rsplit('/').next() {
                    matcher.rules.add(name, &entry.id);
                }
                &mut matcher.rules
            }
            _ => continue,
        };
        if !attached {
            names.add(&entry.title, &entry.id);
        } else if mythic && entry.kind == EntryKind::Feat {
            let base = entry.title.split(['(', ',']).next().unwrap_or_default();
            names.add(
                &format!("Mythic {}", base.trim_start_matches("Mythic ")),
                &entry.id,
            );
        }
    }
    matcher.known = lines.keys().cloned().collect();

    let mut counts = Counts {
        found: BTreeMap::new(),
        missed: BTreeMap::new(),
    };
    let mut used: BTreeSet<EntryId> = BTreeSet::new();
    let (mut creatures, mut marked, mut own_terms, mut twice) = (0usize, 0usize, 0usize, 0usize);
    for entry in entries.iter_mut() {
        if entry.kind != EntryKind::Creature {
            continue;
        }
        let own = own_abilities(&entry.body);
        let mut found: Vec<StatLine> = Vec::new();
        let mut seen: BTreeSet<(u32, String)> = BTreeSet::new();
        for (block, layout) in layouts(&entry.body) {
            let block = block as u32;
            for pair in drawn(&layout) {
                let terms = matcher.terms(pair, layout.title.as_deref(), &own, block, &mut counts);
                let texts = terms.iter().any(|term| match term {
                    StatTerm::Entry(id) => lines.get(id).is_some_and(|line| !line.is_empty()),
                    StatTerm::Own(at) => own_text(&entry.body, *at as usize).is_some(),
                });
                if !texts {
                    continue;
                }
                if !seen.insert((block, pair.label.clone())) {
                    // Two lines of one name in one block cannot be told apart by the reader.
                    twice += 1;
                    found.retain(|line| (line.0, &line.1) != (block, &pair.label));
                    continue;
                }
                found.push(StatLine(block, pair.label.clone(), terms));
            }
        }
        creatures += usize::from(!found.is_empty());
        marked += found.len();
        for term in found.iter().flat_map(|line| &line.2) {
            match term {
                StatTerm::Entry(id) => {
                    used.insert(id.clone());
                }
                StatTerm::Own(_) => own_terms += 1,
            }
        }
        entry.stat_terms = found;
    }
    if used.is_empty() && own_terms == 0 {
        return Taken::default();
    }
    // A revision can take the place of its base, so its text comes along.
    let revised: Vec<EntryId> = used
        .iter()
        .filter_map(|id| revisions.get(id))
        .flatten()
        .cloned()
        .collect();
    used.extend(revised);
    let texts: Vec<StatText> = entries
        .iter()
        .filter(|entry| used.contains(&entry.id))
        .map(|entry| StatText {
            id: entry.id.clone(),
            name: VALUES
                .iter()
                .find(|value| value.0 == entry.id.as_str())
                .map(|value| value.1.to_string())
                .unwrap_or_default(),
            text: match lines.get(&entry.id) {
                Some(line)
                    if !line.is_empty() && !line.ends_with(['.', '!', '?', '…', '"', '”']) =>
                {
                    format!("{line}.")
                }
                Some(line) => line.clone(),
                None => String::new(),
            },
            pages: entry
                .sources
                .iter()
                .filter_map(|source| Some((source.publication.clone(), source.page.clone()?)))
                .collect(),
        })
        .collect();

    let mut note = format!(
        "stat terms: {marked} lines of {creatures} creatures; {} entries, {} without a text; {own_terms} own abilities; {twice} lines left out because their label repeats",
        texts.len(),
        texts.iter().filter(|row| row.text.is_empty()).count(),
    );
    for sort in [Sort::Ability, Sort::Feat, Sort::Spell] {
        let found = counts.found.get(&sort).copied().unwrap_or_default();
        let missed: usize = counts
            .missed
            .iter()
            .filter(|((of, _), _)| *of == sort)
            .map(|(_, count)| count)
            .sum();
        note.push_str(&format!(
            "; {} names: {found} of {}",
            sort.slug(),
            found + missed
        ));
    }
    let mut missed: Vec<(usize, Sort, String)> = counts
        .missed
        .into_iter()
        .map(|((sort, name), count)| (count, sort, name))
        .collect();
    cast_iron_sort::sort_by_cached_key(&mut missed, |(count, sort, name)| {
        (usize::MAX - count, *sort, name.clone())
    });
    let mut report = String::from("count\tkind\tname without a text\n");
    for (count, sort, name) in missed {
        report.push_str(&format!("{count}\t{}\t{name}\n", sort.slug()));
    }
    Taken {
        texts: Some(StatTexts { terms: texts }),
        note: Some(note),
        report,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cast_iron_schema::rule_lists::{MonsterRuleRow, StatTermRow};
    use cast_iron_schema::{SpellListDetail, SpellListSpell};
    use serde_json::json;

    fn id(id: &str) -> EntryId {
        EntryId::parse(id).unwrap()
    }

    fn entry(id: &str, kind: &str, title: &str, body: serde_json::Value) -> RuleEntry {
        serde_json::from_value(json!({
            "id": id, "kind": kind, "title": title, "source_ids": ["b"],
            "sources": [{"publication": "b", "page": "7"}],
            "body": body, "fields": {"kind": "none"}, "provenance": [], "license_refs": [],
        }))
        .unwrap()
    }

    fn creature(rows: &[(&str, serde_json::Value)], own: &[&str]) -> RuleEntry {
        let rows: Vec<_> = [("Challenge rating", json!([{"t": "text", "v": "3"}]))]
            .iter()
            .chain(rows)
            .map(|(label, value)| json!({"label": label, "value": value}))
            .collect();
        let mut body = vec![json!({"t": "stat_block", "rows": rows})];
        for name in own {
            body.push(json!({"t": "paragraph", "content": [
                {"t": "strong", "c": [{"t": "text", "v": name}]},
                {"t": "text", "v": " It does this and that. More words."},
            ]}));
        }
        entry("ref/monster/x", "creature", "X", json!(body))
    }

    fn text(value: &str) -> serde_json::Value {
        json!([{"t": "text", "v": value}])
    }

    /// The lines of the creature, each as `label: terms`.
    fn compiled(creature: RuleEntry) -> (Vec<String>, Taken) {
        let rule = |slug: &str| MonsterRuleRow {
            id: id(&format!("ref/umr/{slug}")),
            ability_types: Vec::new(),
            summary: format!("Text of {slug}"),
        };
        let slugs = [
            "burn",
            "grab",
            "immunity",
            "scent",
            "undead-traits",
            "vulnerabilities",
        ];
        let rules = RuleLists {
            universal_monster_rules: slugs.iter().map(|slug| rule(slug)).collect(),
            stat_terms: VALUES
                .iter()
                .map(|value| StatTermRow {
                    id: id(value.0),
                    summary: "A value".into(),
                })
                .collect(),
            ..RuleLists::default()
        };
        let mut entries = vec![creature];
        for slug in slugs {
            let title = slug.replace('-', " ");
            entries.push(entry(&format!("ref/umr/{slug}"), "rule", &title, json!([])));
        }
        for value in VALUES {
            entries.push(entry(value.0, "rule", "A Chapter", json!([])));
        }
        let mut feat = |slug: &str, title: &str, benefit: &str| {
            let mut feat = entry(&format!("ref/feat/{slug}"), "feat", title, json!([]));
            feat.fields =
                serde_json::from_value(json!({"kind": "feat", "benefit": benefit})).unwrap();
            entries.push(feat);
        };
        feat(
            "dodge",
            "Dodge",
            "You gain a +1 dodge bonus to your AC. And more.",
        );
        feat("run", "Run", "No sentence that ends");
        feat("twin-a", "Twin", "This is the first of two.");
        feat("twin-b", "Twin", "This is the second of two.");
        for slug in ["fly", "greater-x"] {
            let title = if slug == "fly" { "Fly" } else { "X, Greater" };
            entries.push(entry(
                &format!("ref/spell/{slug}"),
                "spell",
                title,
                json!([]),
            ));
        }
        entries.sort_by(|a, b| a.id.cmp(&b.id));
        let spells = SpellLists {
            spells: vec![
                SpellListSpell(id("ref/spell/fly"), "Fly".into()),
                SpellListSpell(id("ref/spell/greater-x"), "X, Greater".into()),
            ],
            details: vec![
                SpellListDetail {
                    gist: "Subject flies".into(),
                    ..Default::default()
                };
                2
            ],
            ..SpellLists::default()
        };
        let taken = take(&mut entries, &spells, Some(&rules));
        let creature = entries.iter().find(|entry| entry.id == id("ref/monster/x"));
        let lines = creature
            .unwrap()
            .stat_terms
            .iter()
            .map(|line| {
                let terms: Vec<String> = line
                    .2
                    .iter()
                    .map(|term| match term {
                        StatTerm::Entry(id) => id.as_str().rsplit('/').next().unwrap().into(),
                        StatTerm::Own(at) => format!("@{at}"),
                    })
                    .collect();
                format!("{}: {}", line.1, terms.join(" "))
            })
            .collect();
        (lines, taken)
    }

    #[test]
    fn the_names_of_a_line_lead_to_the_rules_and_to_the_creatures_own_abilities() {
        let (lines, taken) = compiled(creature(
            &[
                ("Senses", text("Scent 30 ft., Snow vision, Odd sense")),
                ("Immune", text("fire, scent, undead traits")),
                ("Weaknesses", text("vulnerable to cold")),
                (
                    "Melee",
                    text("bite +5 (1d6+3/19-20 plus Grab), slam +2 (1d4)"),
                ),
                ("Speed", text("30 ft.")),
                ("Combat maneuver bonus", text("+8")),
            ],
            &["Snow Vision (Ex)"],
        ));
        assert_eq!(
            lines,
            [
                "Senses: scent @1",
                "Immune: immunity undead-traits",
                "Weaknesses: vulnerabilities",
                "Melee: critical-hits grab",
                "CMB: combat-maneuvers",
            ]
        );
        assert!(taken.report.contains("1\tability\todd sense\n"));
        let texts = taken.texts.unwrap().terms;
        let hits = &texts
            .iter()
            .find(|row| row.name == "Critical range")
            .unwrap();
        assert_eq!(hits.text, "A value.");
        assert_eq!(hits.pages, [("b".to_string(), "7".to_string())]);
    }

    #[test]
    fn an_ambiguous_name_and_a_line_without_a_text_get_nothing() {
        let (lines, _) = compiled(creature(&[("Feats", text("Run, Twin"))], &[]));
        assert!(lines.is_empty());
        let (lines, taken) = compiled(creature(
            &[
                ("Feats", text("Dodge (bite), Run, Twin")),
                ("At will", text("quickened fly, greater x (DC 12)")),
                ("Special attacks", text("burn (1 point/round, max 4)")),
            ],
            &[],
        ));
        assert_eq!(lines, ["Feats: dodge run", "At will: fly greater-x"]);
        let texts = taken.texts.unwrap().terms;
        let of = |slug: &str| {
            let row = texts.iter().find(|row| row.id.as_str().ends_with(slug));
            row.map(|row| row.text.as_str())
        };
        assert_eq!(of("/dodge"), Some("You gain a +1 dodge bonus to your AC."));
        assert_eq!(of("/run"), Some(""));
        assert_eq!(of("/fly"), Some("Subject flies."));
        assert_eq!(of("/twin-a"), None);
    }

    #[test]
    fn a_named_stat_term_explains_abilities_only_and_the_local_rule_wins() {
        let mut entries = vec![
            entry(
                "ref/ability/channel-energy",
                "rule",
                "Channel Energy",
                json!([]),
            ),
            entry("ref/ability/evasion", "rule", "Evasion", json!([])),
            entry("ref/ability/trap-sense", "rule", "Trap Sense", json!([])),
            creature(
                &[
                    ("Defensive abilities", text("evasion, trap sense +2")),
                    (
                        "Special attacks",
                        text("channel negative energy 3/day (2d6)"),
                    ),
                    ("At will", text("trap sense")),
                    ("Melee", text("claw +4 (1d4 plus trap sense)")),
                ],
                &["Evasion (Ex)"],
            ),
        ];
        let rules = RuleLists {
            stat_terms: entries[..3]
                .iter()
                .map(|entry| StatTermRow {
                    id: entry.id.clone(),
                    summary: format!("Text of {}", entry.title),
                })
                .collect(),
            ..RuleLists::default()
        };
        let taken = take(&mut entries, &SpellLists::default(), Some(&rules));
        let lines = &entries[3].stat_terms;
        assert_eq!(lines.len(), 2);
        assert_eq!(
            lines[0].2,
            [
                StatTerm::Own(1),
                StatTerm::Entry(id("ref/ability/trap-sense"))
            ]
        );
        assert_eq!(
            lines[1].2,
            [StatTerm::Entry(id("ref/ability/channel-energy"))]
        );
        assert_eq!(taken.texts.unwrap().terms[1].text, "Text of Trap Sense.");
        assert!(taken.report.contains("1\tspell\ttrap sense\n"));
    }

    #[test]
    fn schools_in_a_spell_list_are_not_spells() {
        for label in ["Opposition Schools", "Prohibited Schools"] {
            assert_eq!(holds(label, Some("Wizard spells prepared")), Holds::Nothing);
        }
    }

    #[test]
    fn a_match_is_no_link_of_the_entry() {
        let mut entries = vec![creature(&[("Senses", text("Scent"))], &[])];
        entries.push(entry("ref/umr/scent", "rule", "Scent", json!([])));
        let rules = RuleLists {
            universal_monster_rules: vec![MonsterRuleRow {
                id: id("ref/umr/scent"),
                ability_types: Vec::new(),
                summary: "Smells foes".into(),
            }],
            ..RuleLists::default()
        };
        take(&mut entries, &SpellLists::default(), Some(&rules));
        assert_eq!(entries[0].stat_terms.len(), 1);
        assert_eq!(crate::backlinks::build(&entries).index.links, 0);
    }
}
