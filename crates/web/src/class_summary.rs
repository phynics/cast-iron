//! The values of a class page's summary card, read from the entry and its body.
//!
//! The corpus types only three class facts: the class type, the hit die, and (for 44 of the
//! 49 non-prestige classes) the skill ranks. Everything else the card shows exists as printed
//! prose or as the progression table, so this module reads it from there, and only when the
//! value is unambiguous. A fact it cannot read with confidence stays out of the card and stays
//! in the page body, so nothing is lost and nothing is shown twice.
//!
//! | Card row | Source |
//! |---|---|
//! | Hit Die | typed `hit_die`; the printed `Hit Die:` paragraph when the field is missing |
//! | Base attack, Good saves | the progression table: every row must follow one known formula |
//! | Skill ranks | typed `skill_ranks`; the printed `Skill Points …:` paragraph otherwise |
//! | Class skills | the printed `Class Skills (Ability):` paragraphs |
//! | Alignment, Starting wealth | the printed paragraph, when it is a short value |
//! | Spellcasting | the printed `Spell list:`, `Key ability:` and `Casting:` paragraphs, or the sentences of the Spells feature |
//!
//! A printed paragraph that the card replaces is reported in [`Read::consumed`], and the page
//! drops it from the body. A paragraph the card cannot use (a prestige class's paragraph on
//! alignment, say) is left where it is.

use crate::views::progression;
use cast_iron_schema::{Block, Inline, Table, TypedFields, headings::plain_text};
use std::collections::BTreeSet;

/// How fast a class gains base attack bonus. Fractional bonuses saves the names of these, so they stay.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Rate {
    Good,
    Medium,
    Poor,
}

impl Rate {
    pub fn label(self) -> &'static str {
        match self {
            Rate::Good => "Good",
            Rate::Medium => "Medium",
            Rate::Poor => "Poor",
        }
    }

    /// The gain per level that the rate stands for, as the Core Rulebook prints it.
    pub fn per_level(self) -> &'static str {
        match self {
            Rate::Good => "+1 per level",
            Rate::Medium => "+3/4 per level",
            Rate::Poor => "+1/2 per level",
        }
    }

    fn at(self, level: u32) -> u32 {
        match self {
            Rate::Good => level,
            Rate::Medium => 3 * level / 4,
            Rate::Poor => level / 2,
        }
    }
}

/// The class skills of one key ability. `ability` is empty for an unsplit printed line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SkillGroup {
    pub ability: String,
    pub skills: Vec<String>,
}

/// What the printed spellcasting paragraphs say. The link to the class spell list comes from the
/// spell-list index, so it is not here.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Casting {
    /// `Arcane`, `Divine` or `Psychic`.
    pub tradition: Option<&'static str>,
    /// `prepared` or `spontaneous`.
    pub style: Option<&'static str>,
    /// The key ability's name, such as `Intelligence`.
    pub ability: Option<&'static str>,
}

impl Casting {
    pub fn is_empty(&self) -> bool {
        self.tradition.is_none() && self.style.is_none() && self.ability.is_none()
    }

    /// `Arcane, prepared · Intelligence`, or the parts that exist.
    pub fn line(&self) -> String {
        let kind = match (self.tradition, self.style) {
            (Some(tradition), Some(style)) => Some(format!("{tradition}, {style}")),
            (Some(tradition), None) => Some(tradition.to_string()),
            (None, Some(style)) => {
                let mut chars = style.chars();
                chars
                    .next()
                    .map(|first| first.to_uppercase().chain(chars).collect())
            }
            (None, None) => None,
        };
        [kind, self.ability.map(str::to_string)]
            .into_iter()
            .flatten()
            .collect::<Vec<_>>()
            .join(" · ")
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ClassSummary {
    pub hit_die: Option<String>,
    pub attack: Option<Rate>,
    /// The saves a class is good at, in Fortitude, Reflex, Will order. `None` when the table
    /// does not follow a known formula; an empty list means no save is good.
    pub good_saves: Option<Vec<&'static str>>,
    pub skill_ranks: Option<String>,
    pub skills: Vec<SkillGroup>,
    pub alignment: Option<String>,
    pub wealth: Option<String>,
    pub casting: Casting,
}

impl ClassSummary {
    /// Whether the card has a row to show. Spellcasting counts only with its printed text; the
    /// spell-list link is added by the view.
    pub fn is_empty(&self) -> bool {
        self.hit_die.is_none()
            && self.attack.is_none()
            && self.good_saves.is_none()
            && self.skill_ranks.is_none()
            && self.skills.is_empty()
            && self.alignment.is_none()
            && self.wealth.is_none()
            && self.casting.is_empty()
    }

    /// The count of class skills the card lists.
    pub fn skill_count(&self) -> usize {
        self.skills.iter().map(|group| group.skills.len()).sum()
    }
}

/// The card's values and the body blocks that it replaces.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Read {
    pub summary: ClassSummary,
    /// Indexes into the body of the paragraphs the card shows. Every fact in them is in the card.
    pub consumed: BTreeSet<usize>,
}

/// The body without the blocks the card replaces.
pub fn without(body: &[Block], consumed: &BTreeSet<usize>) -> Vec<Block> {
    body.iter()
        .enumerate()
        .filter(|(i, _)| !consumed.contains(i))
        .map(|(_, block)| block.clone())
        .collect()
}

/// One `**Label:** value` run of a paragraph. A prestige class prints two of them in one
/// paragraph, split by a line break.
struct Segment {
    label: String,
    value: Vec<Inline>,
}

fn segments(content: &[Inline]) -> Option<Vec<Segment>> {
    let mut out = Vec::new();
    let mut current: Option<Segment> = None;
    for item in content {
        match item {
            Inline::Break => out.extend(current.take()),
            Inline::Strong { c } if current.is_none() => {
                let label = plain_text(c);
                current = Some(Segment {
                    label: label.trim().trim_end_matches(':').trim().to_string(),
                    value: Vec::new(),
                });
            }
            other => match current.as_mut() {
                Some(segment) => segment.value.push(other.clone()),
                None if matches!(other, Inline::Text { v } if v.trim().is_empty()) => {}
                None => return None,
            },
        }
    }
    out.extend(current);
    (!out.is_empty()).then_some(out)
}

/// The text of a value, without its closing full stop. `None` when the value holds a link, a
/// bold run or a break, because the card shows plain text and would drop them.
fn plain_value(value: &[Inline]) -> Option<String> {
    fn plain(items: &[Inline]) -> bool {
        items.iter().all(|item| match item {
            Inline::Text { .. } => true,
            Inline::Em { c } | Inline::Sup { c } | Inline::Sub { c } => plain(c),
            Inline::Strong { .. } | Inline::Link { .. } | Inline::Break => false,
        })
    }
    if !plain(value) {
        return None;
    }
    let text = plain_text(value);
    let text = text.trim().trim_end_matches('.').trim();
    (!text.is_empty()).then(|| text.split_whitespace().collect::<Vec<_>>().join(" "))
}

/// `d6`, `d10`; anything else (a die that is not one, a sentence) is not a hit die.
fn hit_die(value: &str) -> Option<String> {
    let value = value.trim().trim_end_matches('.').trim();
    let digits = value.strip_prefix('d')?;
    (!digits.is_empty() && digits.chars().all(|c| c.is_ascii_digit())).then(|| value.to_string())
}

fn skill_ranks(value: &str) -> Option<String> {
    let value = value.trim().trim_end_matches('.').trim();
    (value.len() <= 60 && value.starts_with(|c: char| c.is_ascii_digit()))
        .then(|| value.to_string())
}

const SHORT: usize = 40;

/// A short value such as `Any`, `Lawful good` or `2d6 × 10 gp (average 70 gp)`. A prestige
/// class's alignment is a paragraph of prose; that stays in the body.
fn short(value: &str, limit: usize) -> Option<String> {
    (value.len() <= limit && !value.contains(". ")).then(|| value.to_string())
}

enum Field {
    HitDie(String),
    Alignment(String),
    Wealth(String),
    Ranks(String),
    Skills(SkillGroup),
}

fn skill_list(value: &str) -> Vec<String> {
    let mut out = Vec::new();
    let (mut depth, mut start) = (0usize, 0usize);
    for (i, c) in value.char_indices() {
        match c {
            '(' => depth += 1,
            ')' => depth = depth.saturating_sub(1),
            ',' if depth == 0 => {
                out.push(value[start..i].trim().to_string());
                start = i + 1;
            }
            _ => {}
        }
    }
    out.push(value[start..].trim().to_string());
    out.retain(|skill| !skill.is_empty());
    out
}

fn classify(segment: &Segment) -> Option<Field> {
    let value = plain_value(&segment.value)?;
    let label = segment.label.to_lowercase();
    match label.as_str() {
        "hit die" => hit_die(&value).map(Field::HitDie),
        "alignment" => short(&value, SHORT).map(Field::Alignment),
        "starting wealth" => short(&value, 60).map(Field::Wealth),
        "skill points per level" | "skill points at each level" => {
            skill_ranks(&value).map(Field::Ranks)
        }
        _ => {
            let rest = label.strip_prefix("class skills")?.trim();
            let ability = match rest {
                "" => String::new(),
                _ => {
                    let inner = rest.strip_prefix('(')?.strip_suffix(')')?;
                    // Keep the printed capital: `Dex`, `Int`.
                    let start = segment.label.find('(')? + 1;
                    segment.label[start..start + inner.len()].to_string()
                }
            };
            let skills = skill_list(&value);
            (!skills.is_empty()).then_some(Field::Skills(SkillGroup { ability, skills }))
        }
    }
}

const ABILITIES: [&str; 6] = [
    "Strength",
    "Dexterity",
    "Constitution",
    "Intelligence",
    "Wisdom",
    "Charisma",
];

/// The blocks up to the next heading: a section's own text. A class page's body also holds every
/// archetype, which prints its own `Key ability:` and `Casting:` lines after its own heading.
fn until_heading(blocks: &[Block]) -> &[Block] {
    let end = blocks
        .iter()
        .position(|block| matches!(block, Block::Heading { .. }))
        .unwrap_or(blocks.len());
    &blocks[..end]
}

/// `(label, value text)` of a paragraph that holds exactly one `**Label:**` run.
fn single_label(block: &Block) -> Option<(String, String)> {
    let Block::Paragraph { content, .. } = block else {
        return None;
    };
    let mut found = segments(content)?;
    (found.len() == 1).then(|| {
        let segment = found.remove(0);
        (segment.label.to_lowercase(), plain_text(&segment.value))
    })
}

/// The printed `Spell list:`, `Key ability:` and `Casting:` lines of the Spells section.
fn casting_block(body: &[Block]) -> Option<Casting> {
    let start = body
        .iter()
        .position(|block| single_label(block).is_some_and(|(label, _)| label == "spell list"))?;
    let mut out = Casting::default();
    for (i, block) in until_heading(&body[start..]).iter().take(5).enumerate() {
        let Some((label, value)) = single_label(block) else {
            continue;
        };
        let value = value.trim();
        match (i, label.as_str()) {
            (0, _) => {
                out.tradition = TRADITIONS.into_iter().find(|tradition| {
                    value
                        .strip_prefix(tradition)
                        .is_some_and(|rest| rest.starts_with(" spells from"))
                });
            }
            (_, "key ability") => {
                let first = value.split('.').next().unwrap_or("").trim();
                out.ability = ABILITIES.into_iter().find(|ability| *ability == first);
            }
            (_, "casting") => {
                let first = value.split(':').next().unwrap_or("").trim();
                out.style = match first {
                    "Prepared" => Some("prepared"),
                    "Spontaneous" => Some("spontaneous"),
                    _ => None,
                };
            }
            _ => {}
        }
    }
    Some(out)
}

const TRADITIONS: [&str; 3] = ["Arcane", "Divine", "Psychic"];

/// The text of a class's own spellcasting feature: the blocks under a `Spells` or `Extracts`
/// heading, or an NPC class's `**Spells:**` paragraph and the plain paragraphs after it.
fn feature_text(body: &[Block]) -> Option<String> {
    let heading = body.iter().position(|block| match block {
        Block::Heading { content, .. } => {
            matches!(
                plain_text(content).trim().to_lowercase().as_str(),
                "spells" | "extracts"
            )
        }
        _ => false,
    });
    let scope: &[Block] = match heading {
        Some(i) => until_heading(&body[i + 1..]),
        None => {
            let i = body.iter().position(|block| {
                single_label(block).is_some_and(|(label, _)| label == "spells")
            })?;
            let rest = &body[i + 1..];
            let end = rest
                .iter()
                .position(|block| {
                    matches!(block, Block::Heading { .. }) || single_label(block).is_some()
                })
                .unwrap_or(rest.len());
            &body[i..i + 1 + end]
        }
    };
    text_of(scope)
}

/// The paragraphs of `scope` as one lower-case text.
fn text_of(scope: &[Block]) -> Option<String> {
    let text: Vec<String> = scope
        .iter()
        .filter_map(|block| match block {
            Block::Paragraph { content, .. } => Some(plain_text(content)),
            _ => None,
        })
        .collect();
    (!text.is_empty()).then(|| text.join(" ").to_lowercase())
}

/// The key ability of a spellcasting text, when it names one ability both as a score and as a
/// modifier and no other ability that way.
fn prose_ability(text: &str) -> Option<&'static str> {
    let named: Vec<&'static str> = ABILITIES
        .into_iter()
        .filter(|ability| {
            let name = ability.to_lowercase();
            text.contains(&format!("{name} score")) || text.contains(&format!("{name} modifier"))
        })
        .collect();
    match named.as_slice() {
        [only] => {
            let name = only.to_lowercase();
            (text.contains(&format!("{name} score")) && text.contains(&format!("{name} modifier")))
                .then_some(*only)
        }
        _ => None,
    }
}

/// Spellcasting read from the feature's own sentences, for a class without the printed block.
///
/// Each part must be stated plainly: one tradition (`divine spells drawn from the … list`); the
/// style (see [`style_of`]); and a key ability that the text names twice, as
/// `{Ability} score` and `{Ability} modifier`, with no other ability named that way. One
/// mention is not enough. Before corpus v0.1.25 the Bloodrager's section named `Constitution modifier`
/// once, and the card showed no ability for it; the corrected text names Charisma twice.
fn casting_prose(body: &[Block]) -> Casting {
    let Some(text) = feature_text(body) else {
        return Casting::default();
    };
    // A tradition counts where the text says whose spells the class casts: `divine spells drawn
    // from the paladin spell list`. The word alone is not enough; the Alchemist's section names
    // `divine spells` while it compares extracts to a cleric's.
    let traditions: Vec<&'static str> = TRADITIONS
        .into_iter()
        .filter(|tradition| {
            let phrase = format!("{} spells", tradition.to_lowercase());
            text.match_indices(&phrase).any(|(at, _)| {
                let after = &text[at + phrase.len()..];
                let after = after.chars().take(30).collect::<String>();
                // A sorcerer's spells are `drawn primarily from` the list.
                after.contains("drawn from") || after.contains("drawn primarily from")
            })
        })
        .collect();
    Casting {
        tradition: match traditions.as_slice() {
            [only] => Some(only),
            _ => None,
        },
        style: style_of(&text),
        ability: prose_ability(&text),
    }
}

/// How the lower-case text of a spellcasting feature says that the class casts.
///
/// Every spontaneous class of the corpus says that it casts any spell it knows `without preparing
/// it ahead of time`, and most add that it `need not prepare` its spells. Those sentences hold the
/// word `prepare` too, so they are read first (#966).
fn style_of(text: &str) -> Option<&'static str> {
    const SPONTANEOUS: [&str; 6] = [
        "without preparing",
        "need not prepare",
        "do not need to prepare",
        "don't need to prepare",
        "does not need to prepare",
        "doesn't need to prepare",
    ];
    if SPONTANEOUS.iter().any(|phrase| text.contains(phrase)) {
        Some("spontaneous")
    } else if text.contains("prepare") {
        Some("prepared")
    } else {
        None
    }
}

fn casting(body: &[Block], prestige: bool) -> Casting {
    if let Some(printed) = casting_block(body) {
        return printed;
    }
    if !prestige {
        return casting_prose(body);
    }
    // A prestige class's `Spells:` line before the class table is a requirement. The line after
    // the table is a feature, and it describes the class's own casting only when the table has a
    // column per spell level; the other classes advance the casting of an earlier class.
    body.iter()
        .position(|block| matches!(block, Block::Table(table) if has_spell_levels(table)))
        .map_or_else(Casting::default, |table| casting_prose(&body[table + 1..]))
}

fn has_spell_levels(table: &Table) -> bool {
    progression::split(table)
        .and_then(|split| split.spells)
        .is_some_and(|spells| {
            spells.head.iter().any(|head| {
                head.cells
                    .iter()
                    .any(|cell| plain_text(&cell.content).trim() == "1st")
            })
        })
}

/// The card's values and the blocks it replaces.
pub fn read(fields: &TypedFields, body: &[Block]) -> Read {
    let mut summary = ClassSummary::default();
    let (typed_die, typed_ranks) = match fields {
        TypedFields::Class(class) => (
            class.hit_die.as_deref().and_then(hit_die),
            class.skill_ranks.as_deref().and_then(skill_ranks),
        ),
        _ => (None, None),
    };
    summary.hit_die = typed_die.clone();
    summary.skill_ranks = typed_ranks.clone();

    // The printed basics sit before the progression table. Past it the body holds feature text
    // and, for a base class, every archetype's text, which prints the same labels.
    let end = body
        .iter()
        .position(|block| match block {
            Block::Table(_) => true,
            Block::Heading { content, .. } => plain_text(content).starts_with("Class Features"),
            _ => false,
        })
        .unwrap_or(body.len());

    let mut consumed = BTreeSet::new();
    for (index, block) in body[..end].iter().enumerate() {
        let Block::Paragraph { content, .. } = block else {
            continue;
        };
        let Some(found) = segments(content) else {
            continue;
        };
        let fields: Option<Vec<Field>> = found.iter().map(classify).collect();
        let Some(fields) = fields else {
            continue;
        };
        // A printed value that disagrees with the typed one is a corpus problem the card must
        // not hide: the typed value shows and the printed paragraph stays.
        let agrees = fields.iter().all(|field| match field {
            // The summary already holds the typed value, or the first printed one, so a second
            // printed paragraph that differs from either stays in the body.
            Field::HitDie(die) => summary.hit_die.as_ref().is_none_or(|have| have == die),
            Field::Ranks(ranks) => summary
                .skill_ranks
                .as_ref()
                .is_none_or(|have| have == ranks),
            Field::Alignment(_) => summary.alignment.is_none(),
            Field::Wealth(_) => summary.wealth.is_none(),
            Field::Skills(_) => true,
        });
        if !agrees {
            continue;
        }
        for field in fields {
            match field {
                Field::HitDie(die) => summary.hit_die.get_or_insert(die),
                Field::Ranks(ranks) => summary.skill_ranks.get_or_insert(ranks),
                Field::Alignment(value) => summary.alignment.insert(value),
                Field::Wealth(value) => summary.wealth.insert(value),
                Field::Skills(group) => {
                    summary.skills.push(group);
                    continue;
                }
            };
        }
        consumed.insert(index);
    }

    let (attack, saves) = progression_rates(body);
    summary.attack = attack;
    summary.good_saves = saves.iter().all(Option::is_some).then(|| {
        SAVE_NAMES
            .into_iter()
            .zip(saves)
            .filter_map(|(name, good)| (good == Some(true)).then_some(name))
            .collect()
    });
    let prestige = matches!(fields, TypedFields::Class(class) if class.class_type.as_deref() == Some("prestige"));
    summary.casting = casting(body, prestige);
    Read { summary, consumed }
}

/// The rule that holds Table 1–3, and the heading of the table on its page.
pub const BONUS_SPELLS_RULE: &str = "ref/rule/determine-bonuses";
pub const BONUS_SPELLS_ANCHOR: &str =
    "sec-table-1-3-ability-modifiers-and-bonus-spells-per-day-by-spell-level";

/// The index of the class table that prints spells per day by spell level. A prestige class that
/// only adds to another class's spells has one `Spells Per Day` column, and is left out.
pub fn spells_per_day_table(body: &[Block]) -> Option<usize> {
    body.iter().position(|block| match block {
        Block::Table(table) => progression::split(table)
            .and_then(|split| split.spells)
            .is_some_and(|spells| progression::spells_labels(&spells).0 == "Spells per day"),
        _ => false,
    })
}

/// The ability that the line under the spells per day names. The Investigator's extracts are under
/// an `Alchemy (Su)` heading, which the summary card does not read as a spellcasting feature.
pub fn bonus_spells_ability(body: &[Block], casting: &Casting) -> Option<&'static str> {
    casting.ability.or_else(|| {
        let heading = body.iter().position(|block| {
            matches!(block, Block::Heading { content, .. }
                if plain_text(content).trim().starts_with("Alchemy"))
        })?;
        prose_ability(&text_of(until_heading(&body[heading + 1..]))?)
    })
}

/// The line under the spells per day of a class. It names the ability only when the text does.
pub fn bonus_spells_line(ability: Option<&str>) -> String {
    let ability = ability.unwrap_or("ability score");
    format!("Bonus spells for a high {ability}: Table 1–3")
}

pub(crate) const SAVE_NAMES: [&str; 3] = ["Fortitude", "Reflex", "Will"];
pub(crate) type ProgressionRates = (Option<Rate>, [Option<bool>; 3]);

/// Read each unambiguous progression independently, with saves in `SAVE_NAMES` order.
pub(crate) fn progression_rates(body: &[Block]) -> ProgressionRates {
    body.iter()
        .find_map(|block| match block {
            Block::Table(table) => progression::split(table),
            _ => None,
        })
        .map_or((None, [None; 3]), |split| rates(&split.core))
}

/// A level cell such as `1st` or `20th`.
fn level_of(text: &str) -> Option<u32> {
    let digits: String = text
        .trim()
        .chars()
        .take_while(char::is_ascii_digit)
        .collect();
    digits.parse().ok()
}

/// The first number of a cell such as `+2` or `+11/+6/+1`.
fn bonus_of(text: &str) -> Option<u32> {
    let first = text.split('/').next()?.trim();
    first.strip_prefix('+').unwrap_or(first).parse().ok()
}

/// The good and poor save at a level, for a base class and for a prestige class, which starts
/// a step lower. A table must follow one formula in every row to read as good or poor.
const GOOD_SAVE: [fn(u32) -> u32; 2] = [|l| 2 + l / 2, |l| l.div_ceil(2)];
const POOR_SAVE: [fn(u32) -> u32; 2] = [|l| l / 3, |l| (l + 1) / 3];

fn rates(core: &Table) -> ProgressionRates {
    let Some(head) = core.head.first() else {
        return (None, [None; 3]);
    };
    let names: Vec<String> = head
        .cells
        .iter()
        .map(|cell| plain_text(&cell.content).trim().to_lowercase())
        .collect();
    let column = |wanted: &dyn Fn(&str) -> bool| names.iter().position(|name| wanted(name));
    let cells = |col: usize| -> Option<Vec<(u32, u32)>> {
        let mut out = Vec::new();
        for (i, row) in core.body.iter().enumerate() {
            let level = level_of(&plain_text(&row.cells.first()?.content))?;
            if level as usize != i + 1 {
                return None;
            }
            out.push((level, bonus_of(&plain_text(&row.cells.get(col)?.content))?));
        }
        (!out.is_empty()).then_some(out)
    };

    let attack = column(&|name| name == "base attack bonus")
        .and_then(cells)
        .and_then(|rows| {
            let fits: Vec<Rate> = [Rate::Good, Rate::Medium, Rate::Poor]
                .into_iter()
                .filter(|rate| rows.iter().all(|(level, bonus)| *bonus == rate.at(*level)))
                .collect();
            match fits.as_slice() {
                [only] => Some(*only),
                _ => None,
            }
        });

    let saves = ["fort", "ref", "will"].map(|prefix| {
        let rows = column(&|header| header.starts_with(prefix)).and_then(cells)?;
        let matches = |formulas: &[fn(u32) -> u32; 2]| {
            formulas
                .iter()
                .any(|f| rows.iter().all(|(level, bonus)| *bonus == f(*level)))
        };
        if matches(&GOOD_SAVE) {
            Some(true)
        } else {
            matches(&POOR_SAVE).then_some(false)
        }
    });
    (attack, saves)
}

/// What every class with its own spells per day says about its casting, with the card line that
/// the page must show. The quotations are the deciding sentences of corpus v0.1.81.
#[cfg(test)]
pub(crate) struct CasterText {
    pub title: &'static str,
    /// The heading of the feature.
    pub heading: &'static str,
    pub quotes: &'static [&'static str],
    pub line: &'static str,
}

#[cfg(test)]
pub(crate) const CASTERS: &[CasterText] = &[
    // Core classes.
    CasterText {
        title: "Bard",
        heading: "Spells",
        quotes: &[
            "A bard casts arcane spells drawn from the bard spell list presented in Chapter 10. He can cast any spell he knows without preparing it ahead of time.",
            "A bard must have a Charisma score equal to at least 10 + the spell level. The Difficulty Class is 10 + the spell level + the bard's Charisma modifier.",
            "A bard need not prepare his spells in advance.",
        ],
        line: "Arcane, spontaneous · Charisma",
    },
    CasterText {
        title: "Cleric",
        heading: "Spells",
        quotes: &[
            "A cleric casts divine spells which are drawn from the cleric spell list presented in Chapter 10.",
            "A cleric must choose and prepare her spells in advance.",
            "A cleric must have a Wisdom score equal to at least 10 + the spell level. The Difficulty Class is 10 + the spell level + the cleric's Wisdom modifier.",
        ],
        line: "Divine, prepared · Wisdom",
    },
    CasterText {
        title: "Druid",
        heading: "Spells",
        quotes: &[
            "A druid casts divine spells which are drawn from the druid spell list presented in Chapter 10.",
            "A druid must choose and prepare her spells in advance.",
            "The druid must have a Wisdom score equal to at least 10 + the spell level. The Difficulty Class is 10 + the spell level + the druid's Wisdom modifier.",
        ],
        line: "Divine, prepared · Wisdom",
    },
    CasterText {
        title: "Paladin",
        heading: "Spells",
        quotes: &[
            "A paladin gains the ability to cast a small number of divine spells which are drawn from the paladin spell list presented in Chapter 10.",
            "A paladin must choose and prepare her spells in advance.",
            "A paladin must have a Charisma score equal to at least 10 + the spell level. The Difficulty Class is 10 + the spell level + the paladin's Charisma modifier.",
        ],
        line: "Divine, prepared · Charisma",
    },
    CasterText {
        title: "Ranger",
        heading: "Spells",
        quotes: &[
            "A ranger gains the ability to cast a small number of divine spells, which are drawn from the ranger spell list presented in Chapter 10.",
            "A ranger must choose and prepare his spells in advance.",
            "A ranger must have a Wisdom score equal to at least 10 + the spell level. The Difficulty Class is 10 + the spell level + the ranger's Wisdom modifier.",
        ],
        line: "Divine, prepared · Wisdom",
    },
    CasterText {
        title: "Sorcerer",
        heading: "Spells",
        quotes: &[
            "A sorcerer casts arcane spells drawn primarily from the sorcerer/wizard spell list presented in Chapter 10. She can cast any spell she knows without preparing it ahead of time.",
            "A sorcerer must have a Charisma score equal to at least 10 + the spell level. The Difficulty Class is 10 + the spell level + the sorcerer's Charisma modifier.",
            "Unlike a wizard or a cleric, a sorcerer need not prepare her spells in advance.",
        ],
        line: "Arcane, spontaneous · Charisma",
    },
    CasterText {
        title: "Wizard",
        heading: "Spells",
        quotes: &[
            "A wizard casts arcane spells drawn from the sorcerer/wizard spell list presented in Chapter 10.",
            "A wizard must choose and prepare his spells ahead of time.",
            "The wizard must have an Intelligence score equal to at least 10 + the spell level. The Difficulty Class is 10 + the spell level + the wizard's Intelligence modifier.",
        ],
        line: "Arcane, prepared · Intelligence",
    },
    // Base and alternate classes.
    CasterText {
        title: "Alchemist",
        heading: "Extracts",
        quotes: &[
            "An alchemist can prepare an extract of any formula he knows.",
            "An alchemist must have an Intelligence score equal to at least 10 + the extract's level. The Difficulty Class is 10 + the extract level + the alchemist's Intelligence modifier.",
        ],
        line: "Prepared · Intelligence",
    },
    CasterText {
        title: "Antipaladin",
        heading: "Spells",
        quotes: &[
            "An antipaladin gains the ability to cast a small number of divine spells which are drawn from the antipaladin spell list presented in Chapter 5.",
            "An antipaladin must choose and prepare his spells in advance.",
            "An antipaladin must have a Charisma score equal to at least 10 + the spell level. The Difficulty Class is 10 + the spell level + the antipaladin's Charisma modifier.",
        ],
        line: "Divine, prepared · Charisma",
    },
    CasterText {
        title: "Inquisitor",
        heading: "Spells",
        quotes: &[
            "An inquisitor casts divine spells drawn from the inquisitor spell list (see page 42). She can cast any spell she knows at any time without preparing it ahead of time.",
            "An inquisitor must have a Wisdom score equal to at least 10 + the spell level. The Difficulty Class is 10 + the spell level + the inquisitor's Wisdom modifier.",
        ],
        line: "Divine, spontaneous · Wisdom",
    },
    CasterText {
        title: "Magus",
        heading: "Spells",
        quotes: &[
            "A magus casts arcane spells drawn from the magus spell list presented on page 13.",
            "A magus must choose and prepare his spells ahead of time.",
            "The magus must have an Intelligence score equal to at least 10 + the spell level. The Difficulty Class is 10 + the spell level + the magus's Intelligence modifier.",
        ],
        line: "Arcane, prepared · Intelligence",
    },
    CasterText {
        title: "Oracle",
        heading: "Spells",
        quotes: &[
            "An oracle casts divine spells drawn from the cleric spell lists. She can cast any spell she knows without preparing it ahead of time.",
            "An oracle must have a Charisma score equal to at least 10 + the spell level. The Difficulty Class is 10 + the spell's level + the oracle's Charisma modifier.",
            "Unlike a cleric, an oracle need not prepare her spells in advance.",
        ],
        line: "Divine, spontaneous · Charisma",
    },
    CasterText {
        title: "Summoner",
        heading: "Spells",
        quotes: &[
            "A summoner casts arcane spells drawn from the summoner spell list (see page 64). He can cast any spell he knows without preparing it ahead of time.",
            "A summoner must have a Charisma score equal to at least 10 + the spell level. The Difficulty Class is 10 + the spell level + the summoner's Charisma modifier.",
        ],
        line: "Arcane, spontaneous · Charisma",
    },
    CasterText {
        title: "Witch",
        heading: "Spells",
        quotes: &[
            "A witch casts arcane spells drawn from the witch spell list (see pages 70–71).",
            "A witch must choose and prepare her spells ahead of time.",
            "A witch must have an Intelligence score equal to at least 10 + the spell level. The Difficulty Class is 10 + the spell level + the witch's Intelligence modifier.",
        ],
        line: "Arcane, prepared · Intelligence",
    },
    // Hybrid classes. The arcanist prepares, then casts from slots; the worksheet has a style
    // of its own for it.
    CasterText {
        title: "Arcanist",
        heading: "Spells",
        quotes: &[
            "An arcanist casts arcane spells drawn from the sorcerer/wizard spell list. An arcanist must prepare her spells ahead of time, but unlike a wizard, her spells are not expended when they're cast.",
            "The arcanist must have an Intelligence score equal to at least 10 + the spell's level. The saving throw DC is 10 + the spell's level + the arcanist's Intelligence modifier.",
        ],
        line: "Arcane, prepared · Intelligence",
    },
    CasterText {
        title: "Bloodrager",
        heading: "Spells",
        quotes: &[
            "A bloodrager gains the ability to cast a small number of arcane spells drawn from the bloodrager spell list (see page 22). He can cast spells he knows without preparing them ahead of time.",
            "A bloodrager must have a Charisma score equal to at least 10 + the spell level. The saving throw DC is 10 + the spell level + the bloodrager's Charisma modifier.",
            "The bloodrager does not need to prepare these spells in advance.",
        ],
        line: "Arcane, spontaneous · Charisma",
    },
    CasterText {
        title: "Hunter",
        heading: "Spells",
        quotes: &[
            "A hunter casts divine spells drawn from the druid and ranger spell lists. The hunter can cast any spell she knows without preparing it ahead of time.",
            "A hunter must have a Wisdom score equal to at least 10 + the spell's level. The Difficulty Class is 10 + the spell's level + the hunter's Wisdom modifier.",
            "Unlike a druid or ranger, a hunter need not prepare her spells in advance.",
        ],
        line: "Divine, spontaneous · Wisdom",
    },
    // The rules sit in the Alchemy feature, which names no spells, so the card shows the list
    // link alone. The class prepares: `must reprepare his extracts every day`.
    CasterText {
        title: "Investigator",
        heading: "Alchemy (Su)",
        quotes: &["An investigator can prepare an extract of any formula he knows."],
        line: "",
    },
    CasterText {
        title: "Shaman",
        heading: "Spells",
        quotes: &[
            "A shaman casts divine spells drawn from the shaman spell list (see page 48).",
            "A shaman must choose and prepare her spells in advance.",
            "A shaman must have a Wisdom score equal to at least 10 + the spell's level. The saving throw DC is 10 + the spell's level + the shaman's Wisdom modifier.",
        ],
        line: "Divine, prepared · Wisdom",
    },
    CasterText {
        title: "Skald",
        heading: "Spells",
        quotes: &[
            "A skald casts arcane spells drawn from the bard spell list. He can cast any spell he knows without preparing it ahead of time.",
            "A skald must have a Charisma score equal to at least 10 + the spell's level. The saving throw DC is 10 + the spell's level + the skald's Charisma modifier.",
            "A skald need not prepare his spells in advance.",
        ],
        line: "Arcane, spontaneous · Charisma",
    },
    CasterText {
        title: "Warpriest",
        heading: "Spells",
        quotes: &[
            "A warpriest casts divine spells drawn from the cleric spell list.",
            "A warpriest must choose and prepare his spells in advance.",
            "A warpriest must have a Wisdom score equal to at least 10 + the spell's level. The saving throw DC is 10 + the spell's level + the warpriest's Wisdom modifier.",
        ],
        line: "Divine, prepared · Wisdom",
    },
    // Occult classes.
    CasterText {
        title: "Medium",
        heading: "Spells",
        quotes: &[
            "A medium can cast a small number of psychic spells drawn from the medium spell list (see page 37). He can cast any spell he knows without preparing it ahead of time.",
            "A medium must have a Charisma score equal to at least 10 + the spell's level. The saving throw DC is equal to 10 + the spell level + the medium's Charisma modifier.",
        ],
        line: "Psychic, spontaneous · Charisma",
    },
    CasterText {
        title: "Mesmerist",
        heading: "Spells",
        quotes: &[
            "A mesmerist casts psychic spells drawn from the mesmerist spell list (see page 44). He can cast any spell he knows without preparing it ahead of time.",
            "A mesmerist must have a Charisma score equal to at least 10 + the spell's level. The saving throw DC is 10 + the spell's level + the mesmerist's Charisma modifier.",
            "A mesmerist need not prepare his spells in advance.",
        ],
        line: "Psychic, spontaneous · Charisma",
    },
    CasterText {
        title: "Occultist",
        heading: "Spells",
        quotes: &[
            "An occultist casts psychic spells drawn from the occultist spell list presented on page 58. He can cast any spell he knows without preparing it ahead of time.",
            "An occultist must have an Intelligence score equal to at least 10 + the spell level. The Difficulty Class equals 10 + the spell level + the occultist's Intelligence modifier.",
            "An occultist need not prepare his spells in advance.",
        ],
        line: "Psychic, spontaneous · Intelligence",
    },
    CasterText {
        title: "Psychic",
        heading: "Spells",
        quotes: &[
            "A psychic casts psychic spells drawn from the psychic class's spell list (see page 69). She can cast any spell she knows without preparing it ahead of time.",
            "A psychic must have an Intelligence score equal to at least 10 + the spell level. The Difficulty Class is equal to 10 + the spell's level + the psychic's Intelligence modifier.",
            "A psychic need not prepare her spells in advance.",
        ],
        line: "Psychic, spontaneous · Intelligence",
    },
    CasterText {
        title: "Spiritualist",
        heading: "Spells",
        quotes: &[
            "A spiritualist casts psychic spells drawn from the spiritualist spell list (see page 76). She can cast any spell she knows without preparing it ahead of time.",
            "A spiritualist must have a Wisdom score equal to at least 10 + the spell level. The Difficulty Class equals 10 + the spell level + the spiritualist's Wisdom modifier.",
        ],
        line: "Psychic, spontaneous · Wisdom",
    },
    // Unchained and NPC classes.
    CasterText {
        title: "Unchained Summoner",
        heading: "Spells",
        quotes: &[
            "A summoner casts arcane spells drawn from the summoner spell list. He can cast any spell he knows without preparing it ahead of time.",
            "A summoner must have a Charisma score equal to at least 10 + the spell level. The Difficulty Class is 10 + the spell level + the summoner's Charisma modifier.",
            "A summoner doesn't need to prepare his spells in advance.",
        ],
        line: "Arcane, spontaneous · Charisma",
    },
    CasterText {
        title: "Adept",
        heading: "Spells",
        quotes: &[
            "An adept casts divine spells, which are drawn from the adept spell list. Like a cleric, an adept must choose and prepare her spells in advance. Unlike a cleric, an adept cannot spontaneously cast cure or inflict spells.",
            "An adept must have a Wisdom score equal to at least 10 + the spell level. The DC is 10 + the spell level + the adept's Wisdom modifier.",
        ],
        line: "Divine, prepared · Wisdom",
    },
];

#[cfg(test)]
mod tests {
    use super::*;
    use cast_iron_schema::{ClassFields, TableCell, TableRow};

    fn text(value: &str) -> Inline {
        Inline::text(value)
    }

    fn labelled(label: &str, value: &str) -> Block {
        Block::Paragraph {
            style: Default::default(),
            content: vec![
                Inline::Strong {
                    c: vec![text(&format!("{label}:"))],
                },
                text(&format!(" {value}")),
            ],
        }
    }

    fn cell(value: &str) -> TableCell {
        TableCell {
            header: false,
            colspan: 1,
            rowspan: 1,
            content: vec![text(value)],
        }
    }

    fn table(bab: impl Fn(u32) -> u32, saves: [fn(u32) -> u32; 3], levels: u32) -> Block {
        let row = |cells: Vec<String>| TableRow {
            cells: cells.iter().map(|c| cell(c)).collect(),
        };
        let head = row([
            "Level",
            "Base Attack Bonus",
            "Fort Save",
            "Ref Save",
            "Will Save",
            "Special",
        ]
        .map(String::from)
        .to_vec());
        let body = (1..=levels)
            .map(|l| {
                row(vec![
                    format!("{l}th"),
                    format!("+{}", bab(l)),
                    format!("+{}", saves[0](l)),
                    format!("+{}", saves[1](l)),
                    format!("+{}", saves[2](l)),
                    "-".to_string(),
                ])
            })
            .collect();
        Block::Table(Table {
            caption: vec![],
            head: vec![head],
            body,
            foot: vec![],
        })
    }

    fn class(die: Option<&str>, ranks: Option<&str>) -> TypedFields {
        TypedFields::Class(ClassFields {
            features: Default::default(),
            class_type: Some("core".into()),
            hit_die: die.map(String::from),
            skill_ranks: ranks.map(String::from),
            class_skills: None,
        })
    }

    #[test]
    fn the_typed_values_win_and_the_printed_paragraph_goes() {
        let body = vec![
            labelled("Hit Die", "d6"),
            labelled("Skill Points per Level", "2 + Int modifier"),
        ];
        let read = read(&class(Some("d6"), Some("2 + Int modifier")), &body);
        assert_eq!(read.summary.hit_die.as_deref(), Some("d6"));
        assert_eq!(
            read.summary.skill_ranks.as_deref(),
            Some("2 + Int modifier")
        );
        assert_eq!(read.consumed, BTreeSet::from([0, 1]));
    }

    #[test]
    fn a_printed_value_that_disagrees_with_the_typed_one_stays_in_the_body() {
        let body = vec![labelled("Hit Die", "d8")];
        let read = read(&class(Some("d6"), None), &body);
        assert_eq!(read.summary.hit_die.as_deref(), Some("d6"));
        assert!(read.consumed.is_empty());
    }

    #[test]
    fn a_printed_value_loses_its_full_stop_and_so_does_a_typed_die() {
        let body = vec![labelled("Skill Points at each Level", "4 + Int modifier.")];
        let read = read(&class(Some("d10."), None), &body);
        assert_eq!(
            read.summary.skill_ranks.as_deref(),
            Some("4 + Int modifier")
        );
        // The corpus types a prestige class's die with the printed full stop (`d10.`).
        assert_eq!(read.summary.hit_die.as_deref(), Some("d10"));
    }

    #[test]
    fn two_labels_in_one_paragraph_are_both_read() {
        let body = vec![Block::Paragraph {
            style: Default::default(),
            content: vec![
                Inline::Strong {
                    c: vec![text("Skill Points at each Level:")],
                },
                text(" 2 + Int modifier."),
                Inline::Break,
                Inline::Strong {
                    c: vec![text("Hit Die:")],
                },
                text(" d10."),
            ],
        }];
        let read = read(&class(None, None), &body);
        assert_eq!(read.summary.hit_die.as_deref(), Some("d10"));
        assert_eq!(
            read.summary.skill_ranks.as_deref(),
            Some("2 + Int modifier")
        );
        assert_eq!(read.consumed, BTreeSet::from([0]));
    }

    #[test]
    fn a_paragraph_with_one_unusable_label_stays_whole() {
        let body = vec![Block::Paragraph {
            style: Default::default(),
            content: vec![
                Inline::Strong {
                    c: vec![text("Hit Die:")],
                },
                text(" d10."),
                Inline::Break,
                Inline::Strong {
                    c: vec![text("Alignment:")],
                },
                text(" The road to becoming one is varied. Many favor law."),
            ],
        }];
        let read = read(&class(Some("d10."), None), &body);
        assert!(read.consumed.is_empty());
        assert_eq!(read.summary.alignment, None);
    }

    #[test]
    fn a_long_alignment_paragraph_is_not_a_card_row() {
        let long = "The road to becoming an eldritch knight is as varied as the paths leading to apprenticeship.";
        let body = vec![labelled("Alignment", long), labelled("Alignment", "Any")];
        let read = read(&class(None, None), &body);
        // The first is prose and stays; the card takes the short one.
        assert_eq!(read.summary.alignment.as_deref(), Some("Any"));
        assert_eq!(read.consumed, BTreeSet::from([1]));
    }

    #[test]
    fn class_skills_group_by_ability_and_split_outside_parentheses() {
        let body = vec![
            labelled("Class Skills (Dex)", "Fly"),
            labelled(
                "Class Skills (Int)",
                "Appraise, Craft (any), Knowledge (arcana), Knowledge (history)",
            ),
        ];
        let read = read(&class(None, None), &body);
        assert_eq!(read.summary.skills.len(), 2);
        assert_eq!(read.summary.skills[0].ability, "Dex");
        assert_eq!(
            read.summary.skills[1].skills,
            [
                "Appraise",
                "Craft (any)",
                "Knowledge (arcana)",
                "Knowledge (history)"
            ]
        );
        assert_eq!(read.summary.skill_count(), 5);
        assert_eq!(read.consumed, BTreeSet::from([0, 1]));
    }

    #[test]
    fn paragraphs_after_the_progression_table_are_left_alone() {
        let body = vec![
            table(|l| l * 3 / 4, [|l| 2 + l / 2, |l| l / 3, |l| l / 3], 20),
            labelled("Alignment", "Lawful good"),
        ];
        let read = read(&class(None, None), &body);
        assert_eq!(read.summary.alignment, None);
        assert!(read.consumed.is_empty());
    }

    #[test]
    fn base_attack_and_saves_read_from_the_whole_table() {
        for (rate, bab) in [
            (Rate::Good, (|l| l) as fn(u32) -> u32),
            (Rate::Medium, |l| 3 * l / 4),
            (Rate::Poor, |l| l / 2),
        ] {
            let body = vec![table(bab, [|l| 2 + l / 2, |l| l / 3, |l| 2 + l / 2], 20)];
            let read = read(&class(None, None), &body);
            assert_eq!(read.summary.attack, Some(rate));
            assert_eq!(read.summary.good_saves, Some(vec!["Fortitude", "Will"]));
        }
    }

    #[test]
    fn a_prestige_class_starts_its_saves_a_step_lower() {
        let body = vec![table(
            |l| l,
            [|l| l.div_ceil(2), |l| (l + 1) / 3, |l| (l + 1) / 3],
            10,
        )];
        let read = read(&class(None, None), &body);
        assert_eq!(read.summary.attack, Some(Rate::Good));
        assert_eq!(read.summary.good_saves, Some(vec!["Fortitude"]));
    }

    #[test]
    fn a_table_that_follows_no_formula_gives_no_row() {
        // One row off the base attack formula, one save that is neither good nor poor.
        let body = vec![table(
            |l| if l == 7 { 9 } else { l },
            [|l| 2 + l / 2, |l| l / 3 + 1, |l| l / 3],
            10,
        )];
        let read = read(&class(None, None), &body);
        assert_eq!(read.summary.attack, None);
        assert_eq!(read.summary.good_saves, None);
    }

    #[test]
    fn the_worksheet_keeps_known_rates_when_one_save_is_ambiguous() {
        let body = vec![table(|l| l, [|l| 2 + l / 2, |_| 9, |l| l / 3], 10)];
        assert_eq!(
            progression_rates(&body),
            (Some(Rate::Good), [Some(true), None, Some(false)])
        );
        assert_eq!(read(&class(None, None), &body).summary.good_saves, None);
    }

    #[test]
    fn a_short_table_that_fits_two_rates_gives_no_attack_row() {
        // At level 1 medium and poor are both +0.
        let body = vec![table(|_| 0, [|l| 2 + l / 2, |l| l / 3, |l| l / 3], 1)];
        let read = read(&class(None, None), &body);
        assert_eq!(read.summary.attack, None);
        assert_eq!(read.summary.good_saves, Some(vec!["Fortitude"]));
    }

    #[test]
    fn spellcasting_reads_the_printed_block() {
        let body = vec![
            labelled(
                "Spell list",
                "Arcane spells from the wizard list, from 1st level",
            ),
            labelled(
                "Key ability",
                "Intelligence. Minimum score 10 + spell level; save DC 10 + spell level.",
            ),
            labelled("Casting", "Prepared: choose and prepare spells in advance."),
        ];
        let casting = read(&class(None, None), &body).summary.casting;
        assert_eq!(casting.line(), "Arcane, prepared · Intelligence");
    }

    #[test]
    fn a_caster_without_the_printed_block_has_no_casting_text() {
        let body = vec![labelled(
            "Ability",
            "You cast arcane spells drawn from the list.",
        )];
        let read = read(&class(None, None), &body);
        assert!(read.summary.casting.is_empty());
        assert!(read.summary.is_empty());
    }

    #[test]
    fn the_spells_block_stays_in_the_body() {
        let body = vec![labelled(
            "Spell list",
            "Divine spells from the cleric list, from 1st level",
        )];
        assert!(read(&class(None, None), &body).consumed.is_empty());
    }

    #[test]
    fn without_drops_only_the_consumed_blocks() {
        let body = vec![labelled("Hit Die", "d6"), labelled("Role", "Support")];
        let kept = without(&body, &BTreeSet::from([0]));
        assert_eq!(kept, vec![labelled("Role", "Support")]);
    }

    fn heading(title: &str) -> Block {
        Block::Heading {
            level: 4,
            anchor: None,
            content: vec![text(title)],
        }
    }

    fn para(value: &str) -> Block {
        Block::Paragraph {
            style: Default::default(),
            content: vec![text(value)],
        }
    }

    #[test]
    fn two_differing_printed_hit_dice_without_a_typed_one_keep_the_second() {
        let body = vec![labelled("Hit Die", "d6"), labelled("Hit Die", "d8")];
        let read = read(&class(None, None), &body);
        assert_eq!(read.summary.hit_die.as_deref(), Some("d6"));
        assert_eq!(read.consumed, BTreeSet::from([0]));
        let body = vec![
            labelled("Skill Points per Level", "2 + Int modifier"),
            labelled("Skill Points per Level", "4 + Int modifier"),
        ];
        let read = read_without_typed(&body);
        assert_eq!(
            read.summary.skill_ranks.as_deref(),
            Some("2 + Int modifier")
        );
        assert_eq!(read.consumed, BTreeSet::from([0]));
    }

    fn read_without_typed(body: &[Block]) -> Read {
        read(&class(None, None), body)
    }

    #[test]
    fn the_printed_block_stops_at_the_next_heading() {
        let body = vec![
            labelled(
                "Spell list",
                "Arcane spells from the wizard list, from 1st level",
            ),
            labelled("Key ability", "Intelligence. Minimum score 10."),
            heading("Archetype"),
            labelled("Casting", "Spontaneous: cast any spell known."),
        ];
        let casting = read_without_typed(&body).summary.casting;
        assert_eq!(casting.line(), "Arcane · Intelligence");
    }

    #[test]
    fn a_spells_feature_names_tradition_style_and_a_twice_stated_ability() {
        let body = vec![
            heading("Spells"),
            labelled(
                "Ability",
                "You gain the ability to cast a small number of divine spells drawn from the \
                 paladin spell list. The DC is 10 + the spell level + your Charisma modifier. \
                 You must choose and prepare your spells in advance. You receive bonus spells \
                 per day if you have a high Charisma score.",
            ),
        ];
        let casting = read_without_typed(&body).summary.casting;
        assert_eq!(casting.line(), "Divine, prepared · Charisma");
    }

    #[test]
    fn an_ability_named_once_is_not_shown() {
        let body = vec![
            heading("Spells"),
            labelled(
                "Ability",
                "You cast arcane spells drawn from its list. You do not need to prepare these spells in advance. \
                 The DC is 10 + the spell level + your Constitution modifier.",
            ),
        ];
        let casting = read_without_typed(&body).summary.casting;
        assert_eq!(casting.line(), "Arcane, spontaneous");
    }

    #[test]
    fn third_person_negation_means_spontaneous_casting() {
        let body = vec![
            heading("Spells"),
            labelled(
                "Spells",
                "A bloodrager casts arcane spells drawn from the bloodrager spell list. The bloodrager does not need to prepare these spells in advance. The DC is 10 + the spell level + the bloodrager's Charisma modifier. A bloodrager receives bonus spells per day if she has a high Charisma score.",
            ),
        ];
        let casting = read_without_typed(&body).summary.casting;
        assert_eq!(casting.line(), "Arcane, spontaneous · Charisma");
    }

    #[test]
    fn an_npc_spells_paragraph_and_its_plain_followers_are_read() {
        let body = vec![
            labelled(
                "Spells",
                "An adept casts divine spells, which are drawn from the adept list. An adept must choose and prepare her spells.",
            ),
            para("An adept must have a Wisdom score of at least 10 + the spell level."),
            para("The DC is 10 + the spell level + the adept's Wisdom modifier."),
            labelled("Weapon and Armor Proficiency", "Arcane spells and armor."),
        ];
        let casting = read_without_typed(&body).summary.casting;
        assert_eq!(casting.line(), "Divine, prepared · Wisdom");
    }

    #[test]
    fn extracts_give_a_style_and_an_ability_but_no_tradition() {
        let body = vec![
            heading("Extracts"),
            labelled(
                "Ability",
                "You can prepare an extract of any formula you know. You must have an \
                 Intelligence score of 10 + the level. The DC is 10 + the level + your \
                 Intelligence modifier.",
            ),
        ];
        let casting = read_without_typed(&body).summary.casting;
        assert_eq!(casting.line(), "Prepared · Intelligence");
    }

    #[test]
    fn every_casting_class_reads_the_style_that_its_text_states() {
        for caster in CASTERS {
            let mut body = vec![heading(caster.heading)];
            body.extend(caster.quotes.iter().map(|quote| para(quote)));
            let casting = read_without_typed(&body).summary.casting;
            assert_eq!(casting.line(), caster.line, "{}", caster.title);
        }
    }

    #[test]
    fn a_prestige_class_with_its_own_spell_levels_reads_the_feature_after_the_table() {
        let prestige = TypedFields::Class(ClassFields {
            class_type: Some("prestige".into()),
            ..Default::default()
        });
        let spells = |header: &str| {
            let mut table = match table(|l| l / 2, [|l| l / 3, |l| l / 3, |l| l / 3], 2) {
                Block::Table(table) => table,
                _ => unreachable!(),
            };
            table.head[0].cells.push(cell(header));
            for row in &mut table.body {
                row.cells.push(cell("1"));
            }
            Block::Table(table)
        };
        let requirement = labelled("Spells", "Able to prepare 3rd-level divine spells.");
        let mantis = labelled(
            "Spells",
            "A Red Mantis assassin casts illusion and transmutation arcane spells drawn from the \
             sorcerer and wizard spell lists and compiled here. She can cast any spell she knows \
             without preparing it ahead of time. To cast a spell, she must have a Charisma score \
             of at least 10 + the spell's level. Saving throws have a DC of 10 + the spell's level \
             + the caster's Charisma modifier (if any).",
        );
        let body = vec![requirement.clone(), spells("1st"), mantis];
        assert_eq!(
            read(&prestige, &body).summary.casting.line(),
            "Arcane, spontaneous · Charisma"
        );
        // A class that advances an earlier class has one column and no casting of its own.
        let advance = labelled(
            "Spells",
            "She gains new spells per day, and she can prepare them.",
        );
        let body = vec![requirement, spells("Spells per Day"), advance];
        assert!(read(&prestige, &body).summary.casting.is_empty());
    }

    #[test]
    fn a_prestige_class_requirement_is_not_spellcasting() {
        let body = vec![labelled(
            "Spells",
            "Able to cast 3rd-level arcane spells. You prepare them.",
        )];
        let fields = TypedFields::Class(ClassFields {
            class_type: Some("prestige".into()),
            ..Default::default()
        });
        assert!(read(&fields, &body).summary.casting.is_empty());
    }

    #[test]
    fn a_spells_feature_stops_at_the_next_heading() {
        let body = vec![
            heading("Spells"),
            labelled(
                "Ability",
                "You cast arcane spells drawn from its list. You must prepare them.",
            ),
            heading("Familiar"),
            labelled(
                "Ability",
                "Your divine spells use your Wisdom modifier and Wisdom score.",
            ),
        ];
        let casting = read_without_typed(&body).summary.casting;
        assert_eq!(casting.line(), "Arcane, prepared");
    }

    #[test]
    fn a_tradition_named_in_passing_is_not_the_class_tradition() {
        let body = vec![
            heading("Extracts"),
            labelled(
                "Ability",
                "You can prepare an extract. A cleric casts divine spells, and so on. You must \
                 have an Intelligence score of 10 and add your Intelligence modifier.",
            ),
        ];
        let casting = read_without_typed(&body).summary.casting;
        assert_eq!(casting.line(), "Prepared · Intelligence");
    }

    /// The classes of the compiled library with spells per day, and the ability that the line under
    /// their table names (#1160). The list is checked when this checkout has a library.
    #[test]
    fn every_class_with_spells_per_day_names_its_ability() {
        let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../../generated/content");
        let mut classes = Vec::new();
        let mut rule = None;
        for version in std::fs::read_dir(root).into_iter().flatten().flatten() {
            let shards = std::fs::read_dir(version.path().join("entries"));
            for shard in shards.into_iter().flatten().flatten() {
                let name = shard.file_name().to_string_lossy().into_owned();
                let wanted = name.starts_with("class-")
                    || name.starts_with("prestige_class-")
                    || name.starts_with("rule-");
                if !wanted || !name.ends_with(".json") {
                    continue;
                }
                let bytes = std::fs::read(shard.path()).unwrap();
                let entries: Vec<cast_iron_schema::RuleEntry> =
                    serde_json::from_slice(&bytes).unwrap();
                for entry in entries {
                    if entry.id.as_str() == BONUS_SPELLS_RULE {
                        rule = Some(entry);
                    } else if !name.starts_with("rule-")
                        && spells_per_day_table(&entry.body).is_some()
                    {
                        let casting = read(&entry.fields, &entry.body).summary.casting;
                        let ability = bonus_spells_ability(&entry.body, &casting);
                        classes.push((entry.title, ability.unwrap_or("?")));
                    }
                }
            }
        }
        let Some(rule) = rule else {
            return;
        };
        let keys = cast_iron_schema::headings::heading_keys(&rule.body);
        assert!(keys.contains(&Some(BONUS_SPELLS_ANCHOR.to_string())));
        cast_iron_sort::sort(&mut classes);
        let shown: Vec<String> = (classes.iter())
            .map(|(title, ability)| format!("{title}: {ability}"))
            .collect();
        assert_eq!(shown, EXPECTED_ABILITIES);
    }

    const EXPECTED_ABILITIES: &[&str] = &[
        "Adept: Wisdom",
        "Alchemist: Intelligence",
        "Antipaladin: Charisma",
        "Arcanist: Intelligence",
        "Bard: Charisma",
        "Bloodrager: Charisma",
        "Cleric: Wisdom",
        "Druid: Wisdom",
        "Hunter: Wisdom",
        "Inquisitor: Wisdom",
        "Investigator: Intelligence",
        "Magus: Intelligence",
        "Medium: Charisma",
        "Mesmerist: Charisma",
        "Occultist: Intelligence",
        "Oracle: Charisma",
        "Paladin: Charisma",
        "Prophet of Kalistrade: Charisma",
        "Psychic: Intelligence",
        "Ranger: Wisdom",
        "Red Mantis Assassin: Charisma",
        "Shaman: Wisdom",
        "Skald: Charisma",
        "Sorcerer: Charisma",
        "Spiritualist: Wisdom",
        "Summoner: Charisma",
        "Unchained Summoner: Charisma",
        "Warpriest: Wisdom",
        "Witch: Intelligence",
        "Wizard: Intelligence",
    ];
}
