//! The filter values: which fields a kind offers, the order and the text of their values, and
//! which of them an older library knows. Search, the list pages and the library read them.

use crate::fmt;
use cast_iron_schema::item_slots::OTHER_SLOT;
use cast_iron_schema::price::{PRICE_BANDS, price_band_named};
use cast_iron_schema::rule_lists::ABILITY_TAGS;
use cast_iron_schema::{ChallengeRating, EntryKind};
use cast_iron_search::{PRINTED_CR_FACET, SearchIndex};
use std::collections::BTreeMap;

/// Facet fields and their labels for a kind.
pub fn facet_fields_of(kind: EntryKind) -> &'static [(&'static str, &'static str)] {
    match kind {
        EntryKind::Spell => &[
            ("school", "School"),
            ("class", "Class"),
            ("spell_level", "Spell level"),
        ],
        EntryKind::Feat => &[("feat_type", "Feat type")],
        EntryKind::Creature => &[
            ("creature_type", "Creature type"),
            ("cr", "CR"),
            ("creature_group", "Monster or NPC"),
            ("size", "Size"),
            ("alignment", "Alignment"),
            ("creature_subtype", "Subtype"),
        ],
        EntryKind::Item => &[
            ("item_category", "Category"),
            ("slot", "Slot"),
            ("price_band", "Price"),
        ],
        EntryKind::Class | EntryKind::PrestigeClass => &[("class_type", "Class type")],
        EntryKind::Race => &[("race_group", "Race group")],
        EntryKind::Trait => &[("trait_category", "Trait category")],
        EntryKind::Archetype => &[("archetype_class", "Class")],
        EntryKind::ClassOption => &[("group", "Group")],
        EntryKind::RacialTrait => &[("racial_trait_race", "Race")],
        EntryKind::Affliction => &[("affliction_type", "Type"), ("affliction_save", "Save")],
        EntryKind::Trap => &[("trap_type", "Trap type"), ("cr", "CR")],
        EntryKind::Haunt => &[("cr", "CR")],
        EntryKind::Deity => &[
            ("deity_alignment", "Alignment"),
            ("domain", "Domain"),
            ("pantheon", "Pantheon"),
        ],
        EntryKind::Template => &[
            ("template_type", "Template type"),
            ("template_cr", "CR change"),
        ],
        _ => &[],
    }
}

/// Facet fields to offer for the selected kinds, without repeats.
pub fn facet_fields_for(kinds: &[EntryKind]) -> Vec<(&'static str, &'static str)> {
    let mut out: Vec<(&'static str, &'static str)> = Vec::new();
    for kind in kinds {
        for field in facet_fields_of(*kind) {
            if !out.contains(field) {
                out.push(*field);
            }
        }
    }
    out
}

/// Facet fields that a library compiled before #577, #578, #592, #673, #910, #931, #943 and #1171 does not hold in its index.
pub const NEWER_FACET_FIELDS: [&str; 13] = [
    "template_cr",
    "price_band",
    "affliction_save",
    "trap_type",
    "group",
    "racial_trait_race",
    "affliction_type",
    "creature_group",
    "creature_subtype",
    "deity_alignment",
    "domain",
    "pantheon",
    "template_type",
];

/// The index field that shows whether a library knows the facet `field` of `kinds`, for a facet that
/// an older one lacks. Such a library has `cr`, but not for traps or haunts ([`rated`]).
pub fn newer_facet<'a>(field: &'a str, kinds: &[EntryKind]) -> Option<&'a str> {
    if field == "cr" && matches!(kinds, [EntryKind::Trap] | [EntryKind::Haunt]) {
        return Some(field);
    }
    NEWER_FACET_FIELDS.contains(&field).then_some(field)
}

/// Whether `index` holds a rating for one of `kinds`. Libraries from before #931 index `cr` for
/// creatures alone, and those from before #1077 for creatures and traps.
pub fn rated(kinds: &[EntryKind], index: &SearchIndex) -> bool {
    kinds
        .iter()
        .any(|kind| index.kind_has_facet(kind.slug(), "cr"))
}

/// Drops the facets that `index` has no field for ([`newer_facet`]), as a link made with a newer
/// library may name them and would match nothing. Says whether it dropped any.
pub fn drop_unindexed(
    facets: &mut Vec<(String, String)>,
    kinds: &[EntryKind],
    index: &SearchIndex,
) -> bool {
    if !facets
        .iter()
        .any(|(field, _)| newer_facet(field, kinds).is_some())
    {
        return false;
    }
    let held = index.facet_fields();
    let before = facets.len();
    facets.retain(|(field, _)| match newer_facet(field, kinds) {
        None => true,
        Some("cr") => rated(kinds, index),
        Some(needed) => held.iter().any(|held| held == needed),
    });
    facets.len() != before
}

/// Drops facets whose field the selected kinds do not offer.
pub fn prune_facets(facets: &[(String, String)], kinds: &[EntryKind]) -> Vec<(String, String)> {
    let allowed = facet_fields_for(kinds);
    facets
        .iter()
        .filter(|(f, _)| allowed.iter().any(|(name, _)| name == f))
        .cloned()
        .collect()
}

/// The facets a kind's list page applies from its URL: those the kind offers, one value for
/// each field. A list page narrows by one value per field, so a hand-made URL with two values
/// for one field uses the first.
pub fn list_facets(facets: &[(String, String)], kind: EntryKind) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    for (field, value) in prune_facets(facets, &[kind]) {
        if !out.iter().any(|(earlier, _)| *earlier == field) {
            out.push((field, value));
        }
    }
    out
}

/// Orders facet values for display: levels numerically, CR by value, the rest alphabetically.
pub fn sort_facet_values(field: &str, values: &mut [String]) {
    cast_iron_sort::sort_by_cached_key(values, |v| facet_sort_key(field, v));
}

/// The same order for `(value, count)` pairs.
pub fn sort_facet_pairs(field: &str, values: &mut [(String, u32)]) {
    cast_iron_sort::sort_by_cached_key(values, |(v, _)| facet_sort_key(field, v));
}

fn facet_sort_key(field: &str, value: &str) -> (u32, String) {
    match field {
        "spell_level" => (value.parse::<u32>().unwrap_or(u32::MAX), String::new()),
        "cr" => (
            ChallengeRating::parse(value).map_or(u32::MAX, |c| c.twenty_fourths),
            String::new(),
        ),
        "price_band" => (
            price_band_named(value).map_or(u32::MAX, |band| band as u32),
            String::new(),
        ),
        "slot" => (u32::from(value == OTHER_SLOT), value.to_lowercase()),
        "ability_type" => {
            let rank = ABILITY_TAGS.iter().position(|known| *known == value);
            (rank.map_or(u32::MAX, |rank| rank as u32), String::new())
        }
        // The changes from low to high, then `Varies`.
        "template_cr" => (
            value
                .parse::<i32>()
                .map_or(u32::MAX, |change| (change + 100) as u32),
            String::new(),
        ),
        // Fine to Colossal, and lawful good to chaotic evil, not A to Z. A value that the list does
        // not know follows them.
        "size" | "alignment" | "deity_alignment" => {
            let order: &[&str] = if field == "size" {
                &SIZE_ORDER
            } else {
                &ALIGNMENT_ORDER
            };
            let rank = order
                .iter()
                .position(|known| known.eq_ignore_ascii_case(value))
                .map_or(u32::MAX, |rank| rank as u32);
            (rank, value.to_lowercase())
        }
        _ => (0, value.to_lowercase()),
    }
}

/// The creature sizes from smallest to largest, as the index holds them.
const SIZE_ORDER: [&str; 9] = [
    "fine",
    "diminutive",
    "tiny",
    "small",
    "medium",
    "large",
    "huge",
    "gargantuan",
    "colossal",
];

/// The alignments in the order of the printed grid, by row.
const ALIGNMENT_ORDER: [&str; 9] = [
    "lawful good",
    "neutral good",
    "chaotic good",
    "lawful neutral",
    "neutral",
    "chaotic neutral",
    "lawful evil",
    "neutral evil",
    "chaotic evil",
];

/// The text of a facet value on screen. The value itself stays what the index holds, because
/// routes and filters use it. Most values read well as they are; the ones below do not.
pub fn facet_label(field: &str, value: &str) -> String {
    match (field, value) {
        // The stored value stays `0`; the reader sees the word that creature spell lists use.
        ("spell_level", "0") => fmt::spell_level(0),
        ("race_group", "standard_race") => "Core Rulebook races".into(),
        ("race_group", "core_race") => "Core races (Advanced Race Guide)".into(),
        ("race_group", "featured_race") => "Featured races".into(),
        ("race_group", "uncommon_race") => "Uncommon races".into(),
        ("race_group", "monster_race") => "Monster races".into(),
        ("race_group", "other_race") => "Other races".into(),
        ("class_type", "npc") => "NPC".into(),
        ("creature_group", "npc") => "NPCs".into(),
        ("creature_group", "monster") => "Monsters".into(),
        ("slot", OTHER_SLOT) => "Other slots".into(),
        ("ability_type", _) => crate::powers::tag_in_words(&format!("({value})")),
        ("price_band", _) => price_band_named(value)
            .map_or_else(|| value.to_string(), |band| PRICE_BANDS[band].label.into()),
        // The corpus spelled these two as identifiers before phynics/cast-iron-data#287. Drop
        // these two arms with `LEGACY_CREATURE_TYPES` once the pin carries the lower-case
        // words; `capitalize_words` then labels both.
        ("creature_type", "magicalBeast") => "Magical Beast".into(),
        ("creature_type", "monstrousHumanoid") => "Monstrous Humanoid".into(),
        ("creature_type", _)
        | (
            "class_type" | "trait_category" | "school" | "size" | "alignment" | "creature_subtype"
            | "affliction_type" | "trap_type" | "deity_alignment" | "template_type" | "slot",
            _,
        ) => capitalize_words(value),
        // A group's label and a race's title come from the library (see `register_facet_titles`).
        // The fallback is for a screen that has the slug and no library data yet. The words of a
        // class slug are the title of the class (`unchained-summoner`).
        ("group" | "racial_trait_race" | "archetype_class", _) => {
            facet_title(field, value).unwrap_or_else(|| capitalize_words(&value.replace('-', " ")))
        }
        _ => value.to_string(),
    }
}

thread_local! {
    /// Display titles of facet values that the index holds as slugs: the class-option groups'
    /// plural labels (`rage-power` is `Rage powers`) and the race titles of the racial-trait
    /// facet (`half-elf` is `Half-Elf`). The library fills it when it reads the data, so a pill
    /// built from a route names the value the way the menu does.
    static FACET_TITLES: std::cell::RefCell<BTreeMap<(String, String), String>> =
        const { std::cell::RefCell::new(BTreeMap::new()) };
}

/// Remembers the titles of `field`'s values.
pub fn register_facet_titles(
    field: &'static str,
    titles: impl IntoIterator<Item = (String, String)>,
) {
    FACET_TITLES.with(|all| {
        let mut all = all.borrow_mut();
        for (value, title) in titles {
            all.insert((field.to_string(), value), title);
        }
    });
}

fn facet_title(field: &str, value: &str) -> Option<String> {
    FACET_TITLES.with(|all| {
        all.borrow()
            .get(&(field.to_string(), value.to_string()))
            .cloned()
    })
}

/// Connective words that stay lowercase inside a facet label, except as the first word.
const SHORT_CONNECTIVES: [&str; 4] = ["or", "and", "of", "the"];

fn capitalize_words(text: &str) -> String {
    text.split(' ')
        .enumerate()
        .map(|(i, word)| {
            if i > 0 {
                let lower = word.to_lowercase();
                if SHORT_CONNECTIVES.contains(&lower.as_str()) {
                    return lower;
                }
            }
            let mut chars = word.chars();
            match chars.next() {
                Some(first) => first.to_uppercase().chain(chars).collect::<String>(),
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// A facet value as a result row names it. A spell level stands there without the name of its
/// menu, so it says that it is a level, and so does a challenge rating.
fn row_tag(field: &str, value: &str) -> String {
    match (field, value) {
        ("spell_level", "0") => "Cantrip".into(),
        ("spell_level", _) => format!("Level {value}"),
        ("cr", _) => format!("CR {value}"),
        (PRINTED_CR_FACET, _) => template_cr_text(value),
        // Says less than no tag.
        ("slot", OTHER_SLOT) => String::new(),
        ("affliction_save", _) => format!("{value} save"),
        _ => facet_label(field, value),
    }
}

/// What a template prints for the CR, as a row says it: `CR +1 or +2`, `CR varies`.
pub(crate) fn template_cr_text(printed: &str) -> String {
    match printed {
        "Varies" => "CR varies".into(),
        _ => format!("CR {printed}"),
    }
}

/// Picks 1–2 concise facet metadata tags for a search result row (#794).
pub(crate) fn row_facet_tags(
    kind: &str,
    facets: &[(std::sync::Arc<str>, std::sync::Arc<str>)],
) -> Vec<String> {
    let preferred: &[&str] = match kind {
        "spell" => &["school", "spell_level"],
        "creature" => &["cr", "creature_type"],
        "feat" => &["feat_type"],
        "trap" => &["cr", "trap_type"],
        "haunt" => &["cr"],
        "template" => &["template_type", PRINTED_CR_FACET],
        "affliction" => &["affliction_type", "affliction_save"],
        _ => &[],
    };
    let mut tags = Vec::new();
    for &field in preferred {
        if let Some((_, value)) = facets.iter().find(|(f, _)| f.as_ref() == field) {
            let label = row_tag(field, value);
            if !label.is_empty() && !tags.contains(&label) {
                tags.push(label);
            }
        }
        if tags.len() >= 2 {
            break;
        }
    }
    if tags.is_empty() {
        // An item's prices are no tag: the exact one is a bare number.
        for (field, value) in facets
            .iter()
            .filter(|(field, _)| !field.starts_with("price_"))
            .take(2)
        {
            let label = row_tag(field, value);
            if !label.is_empty() && !tags.contains(&label) {
                tags.push(label);
            }
        }
    }
    tags
}
