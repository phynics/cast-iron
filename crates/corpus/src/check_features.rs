//! The corpus-check rules for feature facts (corpus format 4, #540).
//!
//! An archetype, class option or base class may list `features = [{ anchor, level }]` and an
//! archetype or class option may name, in `trades[].by`, the features whose printed text states
//! the trade. The rules:
//!
//! 1. every `features` anchor is the explicit `{#anchor}` of a heading of the body, no anchor is
//!    listed twice, and the list follows body order;
//! 2. `level`, when written, agrees with an "At Nth level" or "Starting at Nth level" lead, when
//!    the first paragraph under the feature's heading has one;
//! 3. every `by` names anchors of `features`, in body order, and no listed feature sits inside
//!    another listed feature's section;
//! 4. every section after the opening text of an archetype or class option that prints a trade
//!    sentence is a listed feature, or sits inside one. The opening text (before the first listed
//!    feature) may print trades that no feature prints; those trades have no `by`. So may a
//!    section under a scaffold heading ([`NOT_FEATURE_HEADINGS`]) wherever it sits, also after the
//!    first feature (owner ruling 13, 2026-11-24), unless a listed feature contains it.
//!    Ruling 66 variants keep their sentences as prose. Any other
//!    unlisted heading with a trade sentence is an error.
//!
//! 5. no listed feature has a scaffold heading ([`NOT_FEATURE_HEADINGS`]): those headings
//!    structure a page and are not class features, so they get no head and no search alias.
//!
//! The drift check (`drift.rs`) compares each trade with the trade sentence of its feature.

use crate::check::{Report, line_of};
use crate::check_statistics::statistics_of_heading;
use crate::drift::is_sources_line;
use crate::load::Corpus;
use crate::trade_sentences::{
    TradeSentence, level_lead, name_in_phrase, name_words, names_a_trade, phrase_is_covered,
    prose_mentions, trade_sentences_headed,
};
use cast_iron_schema::headings::{keyed_headings, plain_text};
use cast_iron_schema::{Block, EntryKind, RuleEntry, Trade, TradeOp, class_statistics};

/// Headings that structure an archetype, class option or class page and are never class
/// features (owner ruling, 2026-11-24): a `features` anchor whose heading reads as one of these
/// is an error, so such a heading gets no feature head and no search alias. Compared without
/// case, surrounding space and a trailing colon.
pub const NOT_FEATURE_HEADINGS: &[&str] = &[
    "Size",
    "Speed",
    "Attack",
    "AC",
    "Ability Scores",
    "Companion Type",
    "Prerequisites",
    "Effect",
    "Use",
    "Cost",
    "Action",
    "Bonus Spells",
    "Bonus Feats",
    "Weapon and Armor Proficiency",
    // Owner ruling 19 of 2026-11-24 (#540, batch-1 review): Urban Barbarian, Cad and Sohei print
    // "Skills"; Martial Artist prints "Alignment".
    "Skills",
    "Alignment",
    // Owner ruling 33 of 2026-11-25 (#540, batch 2 and 3 review): the printed variants of the
    // proficiency and skill headings are scaffold too.
    "Weapon and Armor Proficiencies",
    "Weapon Proficiencies",
    "Armor Proficiency",
    "Armor Proficiencies",
    "Skill Ranks per Level",
    "Class Skills",
    // Owner ruling 33 of 2026-11-25, extended 2026-11-26 (#540): Pearl Seeker (Aquatic Adventures,
    // p. 53) prints one heading for both.
    "Armor Proficiency and Class Skills",
];

/// The proficiency scaffold headings whose section may carry an `alters` trade that print does not
/// state as a sentence (owner rulings 23 and 33).
const PROFICIENCY_HEADINGS: [&str; 5] = [
    "Weapon and Armor Proficiency",
    "Weapon and Armor Proficiencies",
    "Weapon Proficiencies",
    "Armor Proficiency",
    "Armor Proficiencies",
];

/// A heading as the scaffold lists compare it: ability tags ("(Ex)"), a trailing colon, case and
/// surrounding space do not matter ("Bonus Feats (Ex)" is "Bonus Feats").
pub(crate) fn scaffold_text(heading: &str) -> String {
    let stripped = crate::trade_sentences::strip_tags(heading);
    stripped
        .trim()
        .trim_end_matches(':')
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// Whether `heading` is one of the [`NOT_FEATURE_HEADINGS`].
fn is_scaffold_heading(heading: &str) -> bool {
    let heading = scaffold_text(heading);
    NOT_FEATURE_HEADINGS
        .iter()
        .any(|scaffold| scaffold.eq_ignore_ascii_case(&heading))
}

/// One feature section of a body: the heading with its key, and the blocks under it up to the
/// next heading of the same or a higher level.
pub(crate) struct Section<'a> {
    pub key: String,
    pub heading: &'a Block,
    pub blocks: &'a [Block],
}

/// The sections of the top-level headings of `blocks`. `body` is the whole body of the entry,
/// which assigns the keys, so the keys agree with the ones the page uses; `blocks` is `body` or a
/// prefix of it. A heading nested in a list or quote has no section.
pub(crate) fn sections<'a>(blocks: &'a [Block], body: &'a [Block]) -> Vec<Section<'a>> {
    let keyed = keyed_headings(body);
    let key_of = |block: &Block| {
        keyed
            .iter()
            .find(|(candidate, _)| std::ptr::eq(*candidate, block))
            .and_then(|(_, key)| key.clone())
    };
    let mut out = Vec::new();
    for (index, block) in blocks.iter().enumerate() {
        let Block::Heading { level, .. } = block else {
            continue;
        };
        let Some(key) = key_of(block) else {
            continue;
        };
        let end = blocks[index + 1..]
            .iter()
            .position(|next| matches!(next, Block::Heading { level: next_level, .. } if next_level <= level))
            .map_or(blocks.len(), |offset| index + 1 + offset);
        out.push(Section {
            key,
            heading: block,
            blocks: &blocks[index + 1..end],
        });
    }
    out
}

/// The plain text of every paragraph in `blocks`, in order, including those in lists and quotes.
pub(crate) fn paragraph_texts(blocks: &[Block]) -> Vec<String> {
    let mut out = Vec::new();
    for block in blocks {
        match block {
            Block::Paragraph { content, .. } => out.push(plain_text(content)),
            Block::Quote { content } => out.extend(paragraph_texts(content)),
            Block::List { items, .. } => {
                for item in items {
                    out.extend(paragraph_texts(item));
                }
            }
            _ => {}
        }
    }
    out
}

/// The trade sentences of the paragraphs in `blocks`. A bare sentence ("These replace the normal
/// attack roll bonus ...") counts only when it names one of the entry's trades. `head` is the
/// plain text of the heading of the section that `blocks` belong to, when there is one: a sentence
/// whose subject is that name ("Sermonic performance replaces ...") is not bare.
pub(crate) fn sentences_in(
    blocks: &[Block],
    trades: &[cast_iron_schema::Trade],
    head: Option<&str>,
) -> Vec<TradeSentence> {
    let stored: Vec<(cast_iron_schema::TradeOp, String)> = trades
        .iter()
        .map(|trade| (trade.op, trade.printed.clone()))
        .collect();
    paragraph_texts(blocks)
        .iter()
        .flat_map(|paragraph| trade_sentences_headed(paragraph, head))
        .filter(|sentence| {
            !sentence.bare || names_a_trade(sentence, &stored) || says_skills_of_a(trades, sentence)
        })
        .collect()
}

/// The bare trade sentences of `blocks` that name no stored trade of their op (the sentences that
/// [`sentences_in`] drops, see [`crate::check_printed_trades`]).
pub(crate) fn bare_unnamed_sentences_in(
    blocks: &[Block],
    trades: &[cast_iron_schema::Trade],
    head: Option<&str>,
) -> Vec<TradeSentence> {
    let stored: Vec<(cast_iron_schema::TradeOp, String)> = trades
        .iter()
        .map(|trade| (trade.op, trade.printed.clone()))
        .collect();
    paragraph_texts(blocks)
        .iter()
        .flat_map(|paragraph| trade_sentences_headed(paragraph, head))
        .filter(|sentence| {
            sentence.bare
                && !names_a_trade(sentence, &stored)
                && !says_skills_of_a(trades, sentence)
        })
        .collect()
}

fn says_skills_of_a(trades: &[cast_iron_schema::Trade], sentence: &TradeSentence) -> bool {
    trades.iter().any(|trade| says_skills_of(trade, sentence))
}

/// Whether `sentence` says "This alters the rogue's skills." and `trade` is about the class skills
/// or the skill ranks (#940). Print writes that word for either one (Eldritch Scoundrel, Cave
/// Dweller), so the sentence states such a trade, whatever its printed name.
pub(crate) fn says_skills_of(trade: &cast_iron_schema::Trade, sentence: &TradeSentence) -> bool {
    trade.op == sentence.op && is_skill_statistic(trade) && says_only_skills(sentence)
}

fn says_only_skills(sentence: &TradeSentence) -> bool {
    phrase_is_covered(&sentence.phrase, &[name_words("skills")])
}

fn is_skill_statistic(trade: &cast_iron_schema::Trade) -> bool {
    use cast_iron_schema::class_statistics::{CLASS_SKILLS, SKILL_RANKS};
    trade
        .feature
        .as_ref()
        .is_some_and(|feature| matches!(feature.anchor.as_str(), CLASS_SKILLS | SKILL_RANKS))
}

/// The part of the body that an entry with `features` reads: the whole body, cut only at a
/// block that starts another publication's version, a `**Sources:**` paragraph that is not the
/// first block (and the `###` heading directly above it). A `###` that only `source_ids` marks
/// does not cut it, because the feature heads of a multi-publication entry may be `###`.
pub(crate) fn feature_part(entry: &RuleEntry) -> &[Block] {
    let body = &entry.body;
    for (index, block) in body.iter().enumerate() {
        if index > 0 && is_sources_line(block) {
            let at = if matches!(body[index - 1], Block::Heading { level: 3, .. }) {
                index - 1
            } else {
                index
            };
            return &body[..at];
        }
    }
    body
}

/// The opening text of an entry with `features`: the blocks of [`feature_part`] before the
/// heading of the first listed feature. A trade that no feature prints (the book states it before
/// the features begin) is stated here. With no listed feature section in the body, all of it.
pub(crate) fn opening_blocks(entry: &RuleEntry) -> &[Block] {
    let blocks = feature_part(entry);
    let features = entry.fields.features();
    let first = sections(blocks, &entry.body)
        .into_iter()
        .find(|section| features.iter().any(|feature| feature.anchor == section.key))
        .and_then(|section| {
            blocks
                .iter()
                .position(|block| std::ptr::eq(block, section.heading))
        });
    &blocks[..first.unwrap_or(blocks.len())]
}

pub(crate) fn check_features(corpus: &Corpus, report: &mut Report) {
    for stored in corpus.entries.values() {
        let entry = &stored.entry;
        let features = entry.fields.features();
        let trades = entry.fields.trades();
        if features.is_empty() && trades.iter().all(|trade| trade.by.is_empty()) {
            continue;
        }
        let path = stored.path.display();
        let at = |needle: &str| format!("{path}:{}", line_of(&stored.text, needle));
        check_entry(entry, &at, report);
    }
}

fn check_entry(entry: &RuleEntry, at: &dyn Fn(&str) -> String, report: &mut Report) {
    let features = entry.fields.features();
    let blocks = feature_part(entry);
    let body_sections = sections(blocks, &entry.body);
    let mut last_position: Option<usize> = None;
    for (index, feature) in features.iter().enumerate() {
        let place = at(&format!("anchor = \"{}\"", feature.anchor));
        if features[..index]
            .iter()
            .any(|other| other.anchor == feature.anchor)
        {
            report.problems.push(format!(
                "{place}: [fields] the feature `{}` is listed twice",
                feature.anchor
            ));
            continue;
        }
        if let Some(level) = feature.level
            && !(1..=20).contains(&level)
        {
            report.problems.push(format!(
                "{place}: [fields] the feature `{}` has level {level}, outside 1 to 20",
                feature.anchor
            ));
        }
        let Some((position, section)) = body_sections
            .iter()
            .enumerate()
            .find(|(_, section)| section.key == feature.anchor)
        else {
            report.problems.push(format!(
                "{place}: [fields] the feature `{}` is not a heading key of the body; write the heading `## Name {{#{}}}`",
                feature.anchor, feature.anchor
            ));
            continue;
        };
        // A feature anchor becomes a public deep link, so the heading states it: a key that
        // the page derives from the heading text would change with the text.
        let explicit = matches!(
            section.heading,
            Block::Heading { anchor: Some(anchor), .. } if *anchor == feature.anchor
        );
        if !explicit {
            report.problems.push(format!(
                "{place}: [fields] the heading of the feature `{}` needs an explicit `{{#{}}}` anchor; a derived key changes with the heading text",
                feature.anchor, feature.anchor
            ));
        }
        if let Block::Heading { content, .. } = section.heading
            && is_scaffold_heading(&plain_text(content))
        {
            report.problems.push(format!(
                "{place}: [fields] the feature `{}` is the scaffold heading `{}`, which is no class feature; leave it out of `features`",
                feature.anchor,
                plain_text(content).trim()
            ));
        }
        if last_position.is_some_and(|last| position < last) {
            report.problems.push(format!(
                "{place}: [fields] the feature `{}` comes before an earlier one in the body; list `features` in body order",
                feature.anchor
            ));
        }
        last_position = Some(position);
        if let Some(level) = feature.level {
            let first = paragraph_texts(section.blocks).into_iter().next();
            if let Some(stated) = first.as_deref().and_then(level_lead)
                && stated != level
            {
                report.problems.push(format!(
                    "{place}: [fields] the feature `{}` has level {level}, but its first paragraph begins at level {stated}",
                    feature.anchor
                ));
            }
        }
    }
    // Feature heads are siblings: a listed feature whose heading sits inside another listed
    // feature's section would be part of that feature's text and trade sentences.
    for outer in &body_sections {
        if !features.iter().any(|feature| feature.anchor == outer.key) {
            continue;
        }
        for inner in &body_sections {
            let nested = inner.key != outer.key
                && features.iter().any(|feature| feature.anchor == inner.key)
                && outer
                    .blocks
                    .iter()
                    .any(|block| std::ptr::eq(block, inner.heading));
            if nested {
                report.problems.push(format!(
                    "{}: [fields] the feature `{}` sits inside the section of the feature `{}`; feature heads are siblings, so give both the same heading level",
                    at(&format!("anchor = \"{}\"", inner.key)),
                    inner.key,
                    outer.key
                ));
            }
        }
    }
    for trade in entry.fields.trades() {
        let mut previous: Option<usize> = None;
        for by in &trade.by {
            let place = at(&format!("\"{}\"", trade.printed));
            let Some(index) = features.iter().position(|feature| &feature.anchor == by) else {
                let reason = if features.is_empty() {
                    "the entry has no `features`"
                } else {
                    "it is not an anchor of `features`"
                };
                report.problems.push(format!(
                    "{place}: [fields] the {} trade `{}` has `by` = `{by}`, but {reason}",
                    trade.op.slug(),
                    trade.printed
                ));
                continue;
            };
            if previous.is_some_and(|last| index < last) {
                report.problems.push(format!(
                    "{place}: [fields] the `by` list of the {} trade `{}` is not in body order (`{by}` comes before an earlier one)",
                    trade.op.slug(),
                    trade.printed
                ));
            }
            previous = Some(index);
        }
    }
    // Every section that prints a trade sentence must be a listed feature, or sit inside one.
    if features.is_empty() || !matches!(entry.kind, EntryKind::Archetype | EntryKind::ClassOption) {
        return;
    }
    for (block, place) in placements(entry) {
        let Place::Unlisted { home, needle } = place else {
            continue;
        };
        let Some(sentence) = sentences_in(std::slice::from_ref(block), entry.fields.trades(), None)
            .into_iter()
            .next()
        else {
            continue;
        };
        report.problems.push(format!(
            "{}: [fields] a trade sentence ({} {}) stands {home}, which is not listed in `features`; list the feature, or the trade has no feature to name",
            at(&needle),
            sentence.op.slug(),
            sentence.phrase
        ));
    }
}

/// Where a block of the feature part of an entry sits, for the trade sentences it prints.
pub(crate) enum Place {
    /// Before the first listed feature, or under a scaffold heading that no listed feature
    /// contains: a trade stated here has no `by`.
    Unbound,
    /// In a listed feature's section, or inside one.
    Feature,
    /// Ruling 66: a variant changes the parent only when chosen.
    Variant,
    /// Under a heading that is neither listed nor a scaffold heading: no trade may be stated
    /// here. `home` and `needle` describe the place for the error message.
    Unlisted { home: String, needle: String },
}

/// Ruling 66 (#540). The entry can cite several books for different variants.
/// Only a reviewed section key ties a particular heading to its printed source.
type VariantSection = (
    &'static str,
    &'static str,
    &'static str,
    &'static str,
    &'static str,
    &'static str,
    &'static str,
);
const VARIANT_SECTIONS: &[VariantSection] = include!("variant_sections.in");

fn variant_heading(entry: &RuleEntry, heading: &str, anchor: Option<&str>) -> bool {
    let (cast_iron_schema::TypedFields::ClassOption(fields), Some(anchor), Some(parent)) =
        (&entry.fields, anchor, entry.sources.first())
    else {
        return false;
    };
    VARIANT_SECTIONS
        .iter()
        .any(|&(id, group, key, title, book, pages, credit)| {
            id == entry.id.as_str()
                && group == fields.group
                && key == anchor
                && (heading == title || heading == format!("{title} ({credit})"))
                && parent.publication != book
                && entry.sources.iter().any(|source| {
                    source.publication == book && source.page.as_deref() == Some(pages)
                })
        })
}

enum HeadingKind {
    Scaffold,
    Variant,
    Ordinary,
}

/// The non-heading blocks of [`feature_part`] with their [`Place`].
///
/// The opening text (before the first listed feature) may state trades that no feature prints.
/// Owner ruling 13 of 2026-11-24 (#540): so may a section under a scaffold heading
/// ([`NOT_FEATURE_HEADINGS`], such as "Bonus Feats") wherever it sits, also after the first
/// feature, unless a listed feature contains it. The innermost open heading decides: a subsection under
/// a scaffold heading that is not itself a scaffold heading stays an error.
pub(crate) fn placements(entry: &RuleEntry) -> Vec<(&Block, Place)> {
    let blocks = feature_part(entry);
    let features = entry.fields.features();
    let listed = |anchor: &str| features.iter().any(|feature| feature.anchor == anchor);
    let keyed = keyed_headings(&entry.body);
    let key_of = |block: &Block| {
        keyed
            .iter()
            .find(|(candidate, _)| std::ptr::eq(*candidate, block))
            .and_then(|(_, key)| key.clone())
    };
    // Open headings: level, key, role outside listed features.
    let mut stack: Vec<(u8, Option<String>, HeadingKind)> = Vec::new();
    let opening = opening_blocks(entry).len();
    let mut out = Vec::new();
    for (position, block) in blocks.iter().enumerate() {
        if let Block::Heading {
            level,
            content,
            anchor,
        } = block
        {
            while stack.last().is_some_and(|(open, _, _)| open >= level) {
                stack.pop();
            }
            let title = plain_text(content);
            let kind = if is_scaffold_heading(&title) || !statistics_of_heading(&title).is_empty() {
                HeadingKind::Scaffold
            } else if variant_heading(entry, &title, anchor.as_deref()) {
                HeadingKind::Variant
            } else {
                HeadingKind::Ordinary
            };
            stack.push((*level, key_of(block), kind));
            continue;
        }
        let place = if stack
            .iter()
            .any(|(_, key, _)| key.as_deref().is_some_and(listed))
        {
            Place::Feature
        } else if matches!(stack.last(), Some((_, _, HeadingKind::Variant))) {
            Place::Variant
        } else if position < opening || matches!(stack.last(), Some((_, _, HeadingKind::Scaffold)))
        {
            Place::Unbound
        } else {
            let last = stack.last().and_then(|(_, key, _)| key.clone());
            Place::Unlisted {
                home: last.as_ref().map_or_else(
                    || "before the first heading".to_string(),
                    |key| format!("under the heading `{key}`"),
                ),
                needle: last.map_or_else(String::new, |key| format!("{{#{key}}}")),
            }
        };
        out.push((block, place));
    }
    out
}

/// A section outside every listed feature of an entry.
pub(crate) struct OutsideSection<'a> {
    /// The key of the heading; none when its text gives no key.
    pub key: Option<String>,
    /// The plain text of the heading.
    pub title: String,
    /// The blocks up to the next heading of any level: what the heading itself holds.
    pub own: &'a [Block],
    /// The blocks up to the next heading of the same or a higher level.
    pub all: &'a [Block],
}

/// The sections of `blocks` that are no listed feature of `entry` and sit in none. `blocks` is the
/// body of the entry or a prefix of it.
pub(crate) fn outside_sections<'a>(
    entry: &'a RuleEntry,
    blocks: &'a [Block],
) -> Vec<OutsideSection<'a>> {
    let features = entry.fields.features();
    let keyed = keyed_headings(&entry.body);
    let key_of = |block: &Block| {
        keyed
            .iter()
            .find(|(candidate, _)| std::ptr::eq(*candidate, block))
            .and_then(|(_, key)| key.clone())
    };
    // Open headings: level and whether a listed feature has this heading.
    let mut stack: Vec<(u8, bool)> = Vec::new();
    let mut out = Vec::new();
    for (position, block) in blocks.iter().enumerate() {
        let Block::Heading { level, content, .. } = block else {
            continue;
        };
        while stack.last().is_some_and(|(open, _)| open >= level) {
            stack.pop();
        }
        let key = key_of(block);
        let is_feature = key
            .as_ref()
            .is_some_and(|key| features.iter().any(|feature| &feature.anchor == key));
        let inside_feature = stack.iter().any(|(_, listed)| *listed);
        stack.push((*level, is_feature));
        if is_feature || inside_feature {
            continue;
        }
        let rest = &blocks[position + 1..];
        let own = rest
            .iter()
            .position(|next| matches!(next, Block::Heading { .. }))
            .unwrap_or(rest.len());
        let all = rest
            .iter()
            .position(|next| matches!(next, Block::Heading { level: next_level, .. } if next_level <= level))
            .unwrap_or(rest.len());
        out.push(OutsideSection {
            key,
            title: plain_text(content),
            own: &rest[..own],
            all: &rest[..all],
        });
    }
    out
}

/// Whether `heading` is one of the [`PROFICIENCY_HEADINGS`].
fn is_proficiency_heading(heading: &str) -> bool {
    let heading = scaffold_text(heading);
    PROFICIENCY_HEADINGS
        .iter()
        .any(|name| name.eq_ignore_ascii_case(&heading))
}

/// Whether `blocks` print no trade sentence of `op`.
fn prints_no(entry: &RuleEntry, blocks: &[Block], op: TradeOp) -> bool {
    sentences_in(blocks, entry.fields.trades(), None)
        .iter()
        .all(|sentence| sentence.op != op)
}

/// True when the body has a "Weapon and Armor Proficiency" section outside every listed feature
/// that prints no trade sentence of `op`. Owner ruling 23 of 2026-11-24 (#540): a trade with no
/// `by` may then rest on that section, like a trade on a feature that only describes the changed
/// ability; the caller allows it for `alters` only. The section is the heading with everything
/// under it up to the next heading of the same or a higher level.
pub(crate) fn proficiency_section_prints_no(entry: &RuleEntry, op: TradeOp) -> bool {
    outside_sections(entry, feature_part(entry))
        .iter()
        .any(|section| is_proficiency_heading(&section.title) && prints_no(entry, section.all, op))
}

/// True when a place of `blocks` outside the listed features names `trade`, so the trade needs no
/// trade sentence (the wider form of ruling 23, #940). Print often describes a change and never
/// says "This alters X": Swordmaster (rogue) has a Class Skills section that adds and removes
/// skills, and the Bonus Spells section of the Purifier (oracle) is only a list. `blocks` is the
/// part of the body that the drift check compares. The places are:
///
/// - a section under a scaffold heading ([`NOT_FEATURE_HEADINGS`]) or the heading of a class
///   statistic. The heading names the trade ("Bonus Spells"), or a sentence under it that is no
///   trade sentence does ("replaces the normal monk bonus feats with the following"). A
///   proficiency section never carries a `replaces` trade (ruling 23);
/// - for an `alters` trade, the opening text before the first heading of the body. A body
///   without a heading has no opening text: all of it is the rule, and naming an ability there
///   proves nothing.
///
/// A place that prints a trade sentence of the same op states its trades itself, so it carries no
/// other one. One exception: a class statistic may rest on a statistic section all the same. The
/// section "Skill Ranks per Level" of the Herald Caller (cleric) gives the ranks and then prints
/// "This alters the cleric's class skills."
///
/// A section that prints the other verb about the same thing contradicts the trade: under "This
/// alters the alchemist's class skills." a `replaces` trade on them is drift.
pub(crate) fn place_names_trade(entry: &RuleEntry, blocks: &[Block], trade: &Trade) -> bool {
    let name = name_words(&trade.printed);
    let prose_names = |place: &[Block]| {
        paragraph_texts(place)
            .iter()
            .any(|text| prose_mentions(text, &name))
    };
    if trade.op == TradeOp::Alters
        && let Some(first) = entry
            .body
            .iter()
            .position(|block| matches!(block, Block::Heading { .. }))
    {
        let opening = &blocks[..first.min(blocks.len())];
        if prints_no(entry, opening, trade.op) && prose_names(opening) {
            return true;
        }
    }
    let names_statistic = trade
        .feature
        .as_ref()
        .is_some_and(|feature| class_statistics::is_statistic(&feature.anchor));
    outside_sections(entry, blocks).iter().any(|section| {
        let statistic_heading = !statistics_of_heading(&section.title).is_empty();
        if !statistic_heading && !is_scaffold_heading(&section.title) {
            return false;
        }
        if trade.op == TradeOp::Replaces && is_proficiency_heading(&section.title) {
            return false;
        }
        if !(statistic_heading && names_statistic) && !prints_no(entry, section.own, trade.op) {
            return false;
        }
        let other_verb = bare_unnamed_sentences_in(section.own, entry.fields.trades(), None)
            .iter()
            .any(|sentence| {
                sentence.op != trade.op
                    && (name_in_phrase(&name, &sentence.phrase)
                        || (is_skill_statistic(trade) && says_only_skills(sentence)))
            });
        !other_verb && (name_in_phrase(&name, &section.title) || prose_names(section.own))
    })
}

/// The trade sentences that no feature prints: those of the opening text and of the sections under
/// a scaffold heading that no listed feature contains (see [`placements`]). The trades that state
/// them have no `by`.
pub(crate) fn unbound_sentences(entry: &RuleEntry) -> Vec<TradeSentence> {
    placements(entry)
        .into_iter()
        .filter(|(_, place)| matches!(place, Place::Unbound))
        .flat_map(|(block, _)| {
            sentences_in(std::slice::from_ref(block), entry.fields.trades(), None)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testkit::{corpus_in_format, heading, paragraph, rule};
    use cast_iron_schema::{
        ArchetypeFields, ClassFields, EntryKind, FeatureFact, Inline, Trade, TradeOp, TypedFields,
    };

    fn text(text: &str) -> Block {
        paragraph(vec![Inline::text(text)])
    }

    fn archetype(
        body: Vec<Block>,
        features: Vec<(&str, Option<u8>)>,
        trades: Vec<Trade>,
    ) -> cast_iron_schema::RuleEntry {
        let mut entry = rule("ref/archetype/two-handed-fighter", body);
        entry.kind = EntryKind::Archetype;
        entry.fields = TypedFields::Archetype(ArchetypeFields {
            features: features
                .into_iter()
                .map(|(anchor, level)| FeatureFact {
                    anchor: anchor.into(),
                    level,
                })
                .collect(),
            trades,
            ..Default::default()
        });
        entry
    }

    fn by(op: TradeOp, printed: &str, by: &[&str]) -> Trade {
        Trade {
            by: by.iter().map(|anchor| anchor.to_string()).collect(),
            ..Trade::unresolved(op, printed)
        }
    }

    fn problems(entry: cast_iron_schema::RuleEntry) -> Vec<String> {
        let corpus = corpus_in_format(4, vec![entry]);
        let mut report = Report::default();
        check_features(&corpus, &mut report);
        report.problems
    }

    #[test]
    fn a_statistic_section_after_the_features_may_print_a_trade() {
        let body = |title: &str| {
            vec![
                heading(Some("shattering-strike"), "Shattering Strike (Ex)"),
                text("This ability replaces bravery."),
                heading(Some("other"), title),
                text("This alters the fighter's saving throws."),
            ]
        };
        let entry = |title: &str| {
            let trades = vec![
                by(TradeOp::Replaces, "Bravery", &["shattering-strike"]),
                Trade::unresolved(TradeOp::Alters, "Saving throws"),
            ];
            archetype(body(title), vec![("shattering-strike", None)], trades)
        };
        assert_eq!(problems(entry("Saving Throws")), Vec::<String>::new());
        assert_eq!(problems(entry("Iron Will")).len(), 1);
    }

    fn body() -> Vec<Block> {
        vec![
            heading(Some("shattering-strike"), "Shattering Strike (Ex)"),
            text(
                "At 2nd level, a two-handed fighter gains a bonus. This ability replaces bravery.",
            ),
        ]
    }

    #[test]
    fn a_consistent_entry_has_no_problem() {
        assert!(
            problems(archetype(
                body(),
                vec![("shattering-strike", Some(2))],
                vec![by(TradeOp::Replaces, "Bravery", &["shattering-strike"])]
            ))
            .is_empty()
        );
    }

    #[test]
    fn a_feature_anchor_must_be_a_heading_key() {
        let found = problems(archetype(body(), vec![("shatter", Some(2))], vec![]));
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(found[0].contains("not a heading key"), "{found:?}");
    }

    #[test]
    fn a_scaffold_heading_is_never_a_feature() {
        for name in [
            "Size",
            "weapon and armor proficiency",
            "Bonus Spells:",
            "AC",
            // Owner ruling 19 of 2026-11-24 (#540): Urban Barbarian, Cad, Sohei; Martial Artist.
            "Skills",
            "alignment",
            // Owner ruling 33 of 2026-11-25 (#540): the printed variants.
            "Weapon and Armor Proficiencies",
            "Weapon Proficiencies",
            "Armor Proficiency",
            "Armor Proficiencies:",
            "Skill Ranks per Level",
            "class skills",
            // Pearl Seeker (Aquatic Adventures p. 53), with an ability tag and a colon.
            "Armor Proficiency and Class Skills",
            "armor proficiency and class skills (Ex):",
            // An ability tag does not make a scaffold heading a feature (Disenchanter).
            "Bonus Feats (Ex)",
            "Weapon and Armor Proficiency (Ex)",
        ] {
            let scaffold = vec![
                heading(Some("scaffold"), name),
                text("The fighter gains a bonus."),
            ];
            let found = problems(archetype(scaffold, vec![("scaffold", None)], vec![]));
            assert_eq!(found.len(), 1, "{name}: {found:?}");
            assert!(found[0].contains("scaffold heading"), "{found:?}");
        }
        // The same heading, left out of `features`, is only a heading.
        let plain = vec![heading(Some("size"), "Size"), text("Medium.")];
        assert!(problems(archetype(plain, vec![], vec![])).is_empty());
        // A feature whose name only contains a stop word is a feature.
        let named = vec![
            heading(Some("speed-boost"), "Speed Boost (Ex)"),
            text("Faster."),
        ];
        assert!(problems(archetype(named, vec![("speed-boost", None)], vec![])).is_empty());
    }

    #[test]
    fn a_feature_is_listed_once() {
        let found = problems(archetype(
            body(),
            vec![
                ("shattering-strike", Some(2)),
                ("shattering-strike", Some(2)),
            ],
            vec![],
        ));
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(found[0].contains("listed twice"), "{found:?}");
    }

    #[test]
    fn a_feature_heading_states_its_anchor() {
        // The key `sec-shattering-strike` is derived from the text, so it is no deep link.
        let derived = vec![
            heading(None, "Shattering Strike"),
            text("At 2nd level, the fighter gains a bonus."),
        ];
        let found = problems(archetype(
            derived,
            vec![("sec-shattering-strike", Some(2))],
            vec![],
        ));
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(
            found[0].contains("explicit `{#sec-shattering-strike}`"),
            "{found:?}"
        );
    }

    #[test]
    fn the_level_must_agree_with_the_lead_when_it_is_written() {
        let found = problems(archetype(
            body(),
            vec![("shattering-strike", Some(3))],
            vec![],
        ));
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(found[0].contains("begins at level 2"), "{found:?}");
        // No level written: nothing to compare.
        assert!(problems(archetype(body(), vec![("shattering-strike", None)], vec![])).is_empty());
        // A paragraph without a lead states no level, so any level agrees.
        let quiet = vec![
            heading(Some("shattering-strike"), "Shattering Strike"),
            text("The fighter gains a bonus."),
        ];
        assert!(
            problems(archetype(
                quiet,
                vec![("shattering-strike", Some(5))],
                vec![]
            ))
            .is_empty()
        );
        let starting = vec![
            heading(Some("shattering-strike"), "Shattering Strike"),
            text("Starting at 4th level, the fighter gains a bonus."),
        ];
        assert!(
            problems(archetype(
                starting,
                vec![("shattering-strike", Some(4))],
                vec![]
            ))
            .is_empty()
        );
    }

    #[test]
    fn features_may_mix_leveled_and_unleveled_and_must_follow_body_order() {
        let body = vec![
            heading(Some("a"), "A"),
            text("At 1st level, a."),
            heading(Some("b"), "B"),
            text("Choose one."),
        ];
        assert!(
            problems(archetype(
                body.clone(),
                vec![("a", Some(1)), ("b", None)],
                vec![]
            ))
            .is_empty()
        );
        let found = problems(archetype(body, vec![("b", None), ("a", Some(1))], vec![]));
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(found[0].contains("body order"), "{found:?}");
    }

    #[test]
    fn by_must_name_listed_features_in_body_order() {
        let found = problems(archetype(
            body(),
            vec![("shattering-strike", Some(2))],
            vec![by(TradeOp::Replaces, "Bravery", &["other"])],
        ));
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(
            found[0].contains("not an anchor of `features`"),
            "{found:?}"
        );
        let none = problems(archetype(
            body(),
            vec![],
            vec![by(TradeOp::Replaces, "Bravery", &["shattering-strike"])],
        ));
        assert_eq!(none.len(), 1, "{none:?}");
        assert!(none[0].contains("no `features`"), "{none:?}");
        let two = vec![
            heading(Some("a"), "A"),
            text("At 1st level, a. This ability replaces bravery."),
            heading(Some("b"), "B"),
            text("At 2nd level, b. This ability replaces bravery."),
        ];
        let features = vec![("a", Some(1)), ("b", Some(2))];
        assert!(
            problems(archetype(
                two.clone(),
                features.clone(),
                vec![by(TradeOp::Replaces, "Bravery", &["a", "b"])]
            ))
            .is_empty()
        );
        let found = problems(archetype(
            two,
            features,
            vec![by(TradeOp::Replaces, "Bravery", &["b", "a"])],
        ));
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(found[0].contains("not in body order"), "{found:?}");
    }

    #[test]
    fn a_section_with_a_trade_sentence_must_be_a_listed_feature() {
        let body = vec![
            heading(Some("a"), "A"),
            text("At 1st level, a. This ability replaces bravery."),
            heading(Some("b"), "B"),
            text("At 2nd level, b. This ability alters armor training."),
        ];
        let found = problems(archetype(
            body.clone(),
            vec![("a", Some(1))],
            vec![by(TradeOp::Replaces, "Bravery", &["a"])],
        ));
        // The opening text, before the first listed feature, may state trades with no `by`.
        let mut opened = body.clone();
        opened.insert(0, text("This ability replaces trap sense."));
        let opened_found = problems(archetype(
            opened,
            vec![("a", Some(1)), ("b", Some(2))],
            vec![
                by(TradeOp::Replaces, "Trap sense", &[]),
                by(TradeOp::Replaces, "Bravery", &["a"]),
                by(TradeOp::Alters, "Armor training", &["b"]),
            ],
        ));
        assert!(opened_found.is_empty(), "{opened_found:?}");
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(found[0].contains("not listed in `features`"), "{found:?}");
        assert!(found[0].contains("`b`"), "{found:?}");
        // A subsection of a listed feature belongs to it.
        let nested = vec![
            heading(Some("a"), "A"),
            text("At 1st level, a."),
            Block::Heading {
                level: 3,
                anchor: Some("inner".into()),
                content: vec![Inline::text("Inner")],
            },
            text("This ability replaces bravery."),
        ];
        assert!(problems(archetype(nested, vec![("a", Some(1))], vec![])).is_empty());
    }

    #[test]
    fn variant_sentences_are_prose_only_under_their_own_headings() {
        use cast_iron_schema::{Citation, ClassOptionFields};
        let option = |group: &str, title: &str, key: &str, sentence: &str| {
            let mut entry = rule(
                if group == "sorcerer-bloodline" {
                    "ref/sorcbloodline/abyssal"
                } else {
                    "ref/domain/charm"
                },
                vec![
                    heading(Some("power"), "Power"),
                    text("Granted power."),
                    heading(Some(key), title),
                    text(sentence),
                    // Unlike the pinned sentences, this already parses as a trade.
                    text("This ability replaces bravery."),
                ],
            );
            entry.kind = EntryKind::ClassOption;
            entry.fields = TypedFields::ClassOption(ClassOptionFields {
                group: group.into(),
                features: vec![FeatureFact {
                    anchor: "power".into(),
                    level: None,
                }],
                ..Default::default()
            });
            entry.sources = if group == "sorcerer-bloodline" {
                [("core-rulebook", "72"), ("ultimate-magic", "70")]
            } else {
                [("core-rulebook", "42"), ("advanced-players-guide", "93")]
            }
            .map(|(book, page)| Citation {
                publication: book.into(),
                page: Some(page.into()),
            })
            .into();
            entry
        };
        let love =
            "The following granted power replaces the dazing touch power of the Charm domain.";
        let brutal = "This bloodline power replaces strength of the abyss.";
        for entry in [
            option(
                "cleric-domain",
                "Love Subdomain",
                "sec-love-subdomain",
                love,
            ),
            option(
                "cleric-domain",
                "Love Subdomain (Advanced Player's Guide page 93)",
                "sec-love-subdomain",
                love,
            ),
            option(
                "sorcerer-bloodline",
                "Brutal",
                "sec-brutal-wildblooded-mutation",
                brutal,
            ),
            option(
                "sorcerer-bloodline",
                "Brutal (Ultimate Magic page 70)",
                "sec-brutal-wildblooded-mutation",
                brutal,
            ),
        ] {
            assert!(unbound_sentences(&entry).is_empty());
            let found = problems(entry);
            assert!(found.is_empty(), "{found:?}");
        }
        let mut single = option(
            "cleric-domain",
            "Love Subdomain",
            "sec-love-subdomain",
            love,
        );
        single.sources.pop();
        let mut unrelated = single.clone();
        unrelated.sources.push(Citation {
            publication: "ultimate-magic".into(),
            page: Some("93".into()),
        });
        let mut same_book = option(
            "cleric-domain",
            "Love Subdomain",
            "sec-love-subdomain",
            love,
        );
        same_book.sources[0].publication = "advanced-players-guide".into();
        for entry in [
            single,
            unrelated,
            same_book,
            option(
                "cleric-domain",
                "Love Subdomain (Core Rulebook page 42)",
                "sec-love-subdomain",
                love,
            ),
            option(
                "cleric-domain",
                "Love Subdomain (Invented Book page 93)",
                "sec-love-subdomain",
                love,
            ),
            option(
                "cleric-domain",
                "Love Subdomain (Advanced Player's Guide page 91)",
                "sec-love-subdomain",
                love,
            ),
            option(
                "cleric-domain",
                "Bonus Subdomain",
                "sec-bonus-subdomain",
                love,
            ),
            option("cleric-domain", "Power (Book page 91)", "power-two", love),
            option(
                "cleric-domain",
                "Love Subdomain (Book page x)",
                "sec-love-subdomain",
                love,
            ),
            option(
                "sorcerer-bloodline",
                "Power (Book page 70)",
                "power-two",
                brutal,
            ),
            option(
                "bloodrager-bloodline",
                "Brutal",
                "sec-brutal-wildblooded-mutation",
                brutal,
            ),
        ] {
            let found = problems(entry);
            assert!(found.iter().any(|error| error.contains("replaces bravery") && error.contains("not listed")), "{found:?}");
        }
    }

    #[test]
    fn a_scaffold_heading_after_the_first_feature_may_print_trades() {
        // Owner ruling 13 of 2026-11-24 (#540): "Bonus Feats" after a listed feature.
        let after = |name: &str| {
            let mut body = body();
            body.push(heading(Some("after"), name));
            body.push(text("This ability replaces the monk's bonus feats."));
            body
        };
        let features = || vec![("shattering-strike", Some(2))];
        let trades = || vec![by(TradeOp::Replaces, "Bravery", &["shattering-strike"])];
        for name in [
            "Bonus Feats",
            "weapon and armor proficiency",
            "Bonus Spells:",
            "Skills",
            "Alignment",
            "Weapon and Armor Proficiencies",
            "Armor Proficiency",
            "Class Skills",
            "Armor Proficiency and Class Skills",
            "Bonus Feats (Ex)",
        ] {
            let found = problems(archetype(after(name), features(), trades()));
            assert!(found.is_empty(), "{name}: {found:?}");
        }
        // Any other unlisted heading still fails.
        let found = problems(archetype(after("Monk Training"), features(), trades()));
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(found[0].contains("not listed in `features`"), "{found:?}");
        // The innermost heading decides: a plain `###` inside `## Bonus Feats` still fails.
        let mut deep = after("Bonus Feats");
        deep.push(Block::Heading {
            level: 3,
            anchor: Some("deep".into()),
            content: vec![Inline::text("Monk Training")],
        });
        deep.push(text("This ability replaces the monk's bonus feats."));
        let found = problems(archetype(deep, features(), trades()));
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(found[0].contains("not listed in `features`"), "{found:?}");
        // A scaffold heading inside a listed feature belongs to the feature, as before.
        let mut nested = body();
        nested.push(Block::Heading {
            level: 3,
            anchor: Some("inner".into()),
            content: vec![Inline::text("Bonus Feats")],
        });
        nested.push(text("This ability replaces the monk's bonus feats."));
        assert!(problems(archetype(nested, features(), trades())).is_empty());
    }

    #[test]
    fn a_feature_after_a_heading_that_only_source_ids_marks_is_still_read() {
        // Two publications: the old normal part would stop at the first `###`.
        let body = vec![
            Block::Heading {
                level: 3,
                anchor: Some("a".into()),
                content: vec![Inline::text("A")],
            },
            text("At 1st level, a."),
            Block::Heading {
                level: 3,
                anchor: Some("b".into()),
                content: vec![Inline::text("B")],
            },
            text("At 2nd level, b."),
        ];
        let mut entry = archetype(body, vec![("a", Some(1)), ("b", Some(2))], vec![]);
        entry.source_ids = vec!["core-rulebook".into(), "other-book".into()];
        assert!(problems(entry).is_empty());
    }

    #[test]
    fn a_listed_feature_may_not_sit_inside_another_listed_feature() {
        let body = vec![
            heading(Some("outer"), "Outer"),
            text("At 1st level, outer."),
            Block::Heading {
                level: 3,
                anchor: Some("inner".into()),
                content: vec![Inline::text("Inner")],
            },
            text("At 2nd level, inner."),
        ];
        let found = problems(archetype(
            body.clone(),
            vec![("outer", Some(1)), ("inner", Some(2))],
            vec![],
        ));
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(found[0].contains("sits inside the section"), "{found:?}");
        // The subsection of a listed feature that is not itself listed is fine.
        assert!(problems(archetype(body, vec![("outer", Some(1))], vec![])).is_empty());
    }

    #[test]
    fn a_feature_section_ends_at_the_next_heading_of_its_level() {
        let blocks = vec![
            heading(Some("a"), "A"),
            text("one"),
            Block::Heading {
                level: 3,
                anchor: Some("inner".into()),
                content: vec![Inline::text("Inner")],
            },
            text("two"),
            heading(Some("b"), "B"),
            text("three"),
        ];
        let found = sections(&blocks, &blocks);
        let keys: Vec<(&str, usize)> = found
            .iter()
            .map(|section| (section.key.as_str(), section.blocks.len()))
            .collect();
        assert_eq!(keys, [("a", 3), ("inner", 1), ("b", 1)]);
    }

    #[test]
    fn a_base_class_may_carry_features() {
        let mut class = rule(
            "ref/class/fighter",
            vec![
                heading(Some("bravery"), "Bravery (Ex)"),
                text("Starting at 2nd level, a fighter gains a bonus."),
            ],
        );
        class.kind = EntryKind::Class;
        class.fields = TypedFields::Class(ClassFields {
            features: vec![FeatureFact {
                anchor: "bravery".into(),
                level: Some(3),
            }],
            ..Default::default()
        });
        let found = problems(class);
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(found[0].contains("begins at level 2"), "{found:?}");
    }
}
