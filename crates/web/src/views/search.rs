//! Search: query box, live ranked results, kind/source/facet filters. The route holds the whole
//! state, so a search is deep-linkable and back works. Typing replaces the history entry after
//! a short pause; toggling a filter or leaving Home with a query pushes one.

use crate::fmt;
use crate::focus_guard::{FocusTicket, Verdict};
use crate::js;
use crate::library::use_library;
use crate::linked::{self, Limit, Linked, NoLimit};
use crate::route::{self, Route, navigate, replace, use_route};
use crate::views::book_series::adventure_sections;
use crate::views::book_tier::Tier;
use crate::views::categories as menus;
use crate::views::filter_menu::{
    FilterMenuButton, MenuSpec, MenuState, MultiFilterMenuPanel, MultiOption, multi_trigger_text,
};
use crate::views::icons;
use crate::views::quick_search::{QuickSearch, STARTERS, focus_results_field};
use crate::views::scope::{FilterPill, Scope, ScopePill};
use crate::views::util::{
    addon_name, kind_and_book, kind_name, local_resource, scroll_nearest, set_title, typing_pause,
};
use cast_iron_schema::item_slots::OTHER_SLOT;
use cast_iron_schema::price::{PRICE_BANDS, price_band_named};
use cast_iron_schema::rule_lists::ABILITY_TAGS;
use cast_iron_schema::{ChallengeRating, EntryId, EntryKind, RelationLabel, SourceInfo};
use cast_iron_search::PRINTED_CR_FACET;
use cast_iron_search::{
    BOOK_SECTION_KIND, FilterCounts, Filters, Hit, HitSummary, Query, SearchIndex, Snippet,
    normalize,
};
use leptos::prelude::*;
use leptos::task::spawn_local;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;
use wasm_bindgen::JsCast;

const PAGE: usize = 50;
/// How long after a choice of a publication its results can still move its box.
const TICK_SETTLES_MS: f64 = 3000.0;
/// How long after the last key a search starts, unless searches are fast or the text is one letter.
const DEBOUNCE_MS: u32 = 80;
/// The pause while searches are fast. A held key repeats faster than this, so it runs one search,
/// and writes one address: Safari refuses more than 100 in 30 seconds.
const FAST_DEBOUNCE_MS: u32 = 40;
/// The pause after a text of one letter. Its search is the slowest, because the letter starts words of
/// most entries, and the next letter usually follows.
pub const ONE_LETTER_MS: u32 = 250;
/// How long the rows stand before the rules among them are read. A search before that reads none.
const RULE_NOTES_MS: u32 = 250;
/// Publications shown before the reader asks for the rest.
const PUBLICATION_TOP: usize = 12;

// ---- pure helpers -----------------------------------------------------------------------

/// Splits `text` into `(start, end, highlighted)` pieces from byte ranges. Ranges that are out
/// of bounds or not on character boundaries are ignored; overlapping ranges merge.
pub fn highlight_segments(text: &str, ranges: &[(usize, usize)]) -> Vec<(usize, usize, bool)> {
    let mut valid: Vec<(usize, usize)> = ranges
        .iter()
        .copied()
        .filter(|&(a, b)| {
            a < b && b <= text.len() && text.is_char_boundary(a) && text.is_char_boundary(b)
        })
        .collect();
    cast_iron_sort::sort(&mut valid);
    let mut merged: Vec<(usize, usize)> = Vec::new();
    for (a, b) in valid {
        match merged.last_mut() {
            Some(last) if a <= last.1 => last.1 = last.1.max(b),
            _ => merged.push((a, b)),
        }
    }
    let mut out = Vec::new();
    let mut at = 0;
    for (a, b) in merged {
        if a > at {
            out.push((at, a, false));
        }
        out.push((a, b, true));
        at = b;
    }
    if at < text.len() {
        out.push((at, text.len(), false));
    }
    out
}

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

pub fn toggled<T: PartialEq + Clone>(list: &[T], item: &T) -> Vec<T> {
    if list.contains(item) {
        list.iter().filter(|x| *x != item).cloned().collect()
    } else {
        let mut next = list.to_vec();
        next.push(item.clone());
        next
    }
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

/// The count a chip shows: the latest result's, or `total` until the first result arrives.
fn chip_count(
    counts: RwSignal<Option<FilterCounts>>,
    total: usize,
    pick: impl Fn(&FilterCounts) -> u32,
) -> usize {
    counts.with(|c| c.as_ref().map_or(total, |c| pick(c) as usize))
}

/// A facet group with at most this many values stays a row of Filter pills; a larger one is a
/// multi-select filter menu (DESIGN.md, "Filter menu"). Four short values fit one row at 320 px.
const PILL_LIMIT: usize = 4;

fn as_pills(values: usize) -> bool {
    values <= PILL_LIMIT
}

/// The menu of a facet field and the noun its row counts name: `CR 10, 4 creatures`. The specs of
/// the list pages are reused, so the words match; a field that no list page filters has its own.
/// A list page shows one kind, so its button can say `Type`; the search panel can show several
/// kinds at once, so here such a button names its kind (`Creature type: All types`).
fn facet_menu_spec(field: &str) -> Option<(MenuSpec, (&'static str, &'static str))> {
    const SPELLS: (&str, &str) = ("spell", "spells");
    const CREATURES: (&str, &str) = ("creature", "creatures");
    const ITEMS: (&str, &str) = ("item", "items");
    const DEITIES: (&str, &str) = ("deity", "deities");
    let own = |field, group, all_label, find_label, list_label, singular, plural| MenuSpec {
        field,
        group,
        all_label,
        find_label,
        list_label,
        singular,
        plural,
    };
    // The list label of a list-page menu is its kind-scoped name: `Creature type`.
    let scoped = |spec: MenuSpec| MenuSpec {
        group: spec.list_label,
        ..spec
    };
    Some(match field {
        "school" => (menus::SCHOOL_MENU, SPELLS),
        "class" => (
            own(
                "class",
                "Spell class",
                "All classes",
                "Find a class",
                "Spell class",
                "class",
                "classes",
            ),
            SPELLS,
        ),
        "spell_level" => (
            own(
                "spell_level",
                "Spell level",
                "All levels",
                "Find a level",
                "Spell level",
                "level",
                "levels",
            ),
            SPELLS,
        ),
        "feat_type" => (scoped(menus::FEAT_TYPE_MENU), ("feat", "feats")),
        "creature_type" => (scoped(menus::CREATURE_TYPE_MENU), CREATURES),
        "cr" => (menus::CR_MENU, CREATURES),
        "creature_group" => (scoped(menus::CREATURE_GROUP_MENU), CREATURES),
        "size" => (menus::CREATURE_SIZE_MENU, CREATURES),
        "alignment" => (menus::CREATURE_ALIGNMENT_MENU, CREATURES),
        "creature_subtype" => (menus::CREATURE_SUBTYPE_MENU, CREATURES),
        "item_category" => (scoped(menus::ITEM_CATEGORY_MENU), ITEMS),
        "slot" => (menus::ITEM_SLOT_MENU, ITEMS),
        "class_type" => (
            own(
                "class_type",
                "Class type",
                "All class types",
                "Find a class type",
                "Class type",
                "class type",
                "class types",
            ),
            ("class", "classes"),
        ),
        "trait_category" => (scoped(menus::TRAIT_CATEGORY_MENU), ("trait", "traits")),
        "archetype_class" => (
            scoped(menus::ARCHETYPE_CLASS_MENU),
            ("archetype", "archetypes"),
        ),
        "group" => (
            menus::CLASS_OPTION_GROUP_MENU,
            ("class option", "class options"),
        ),
        "racial_trait_race" => (
            menus::RACIAL_TRAIT_RACE_MENU,
            ("racial trait", "racial traits"),
        ),
        "affliction_type" => (
            scoped(menus::AFFLICTION_TYPE_MENU),
            ("affliction", "afflictions"),
        ),
        "price_band" => (menus::ITEM_PRICE_MENU, ITEMS),
        "affliction_save" => (menus::AFFLICTION_SAVE_MENU, ("affliction", "afflictions")),
        "trap_type" => (scoped(menus::TRAP_TYPE_MENU), ("trap", "traps")),
        "deity_alignment" => (scoped(menus::DEITY_ALIGNMENT_MENU), DEITIES),
        "domain" => (scoped(menus::DEITY_DOMAIN_MENU), DEITIES),
        "pantheon" => (menus::PANTHEON_MENU, DEITIES),
        "template_type" => (scoped(menus::TEMPLATE_TYPE_MENU), ("template", "templates")),
        "template_cr" => (scoped(menus::TEMPLATE_CR_MENU), ("template", "templates")),
        _ => return None,
    })
}

/// `facets` with the values of `field` replaced by `values`, in the order given. The other
/// fields keep their place; the field's values go last.
fn set_field_values(
    facets: &[(String, String)],
    field: &str,
    values: &[String],
) -> Vec<(String, String)> {
    let mut next: Vec<(String, String)> = facets
        .iter()
        .filter(|(name, _)| name != field)
        .cloned()
        .collect();
    next.extend(
        values
            .iter()
            .map(|value| (field.to_string(), value.clone())),
    );
    next
}

/// The accessible name of a chip with its count.
fn chip_name(label: &str, count: usize) -> String {
    format!("{label}, {}", fmt::pluralize(count, "entry", "entries"))
}

/// The publications a reader can see, grouped by product-line tier, and the counts for the
/// controls around them.
///
/// A publication with no match is absent unless it is already selected, so it can be cleared.
/// Groups follow [`Tier::ALL`]: Rulebooks first. A tier with no result and no selection is
/// absent; every other tier is present, even when none of its chips fit the budget, so its
/// heading can say how many publications it holds.
///
/// The first page spends a budget of [`PUBLICATION_TOP`] chips in group order. Selected
/// publications are always listed and spend the budget first; the rest are listed group by
/// group, so a Rulebook is never hidden while a lower-tier publication that nobody chose shows.
/// A tier that is collapsed by default (Adventures) takes no budget: its chips would sit in a
/// closed disclosure. Every tier but Rulebooks is a disclosure. A reader who opens one, or asks
/// for all publications, or types in the name box, gets all of that tier's publications; those
/// do not spend the budget. A group's count is the publications with results that it holds.
/// Inside a group the order is selected first, then results by count, then title.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
struct PublicationPage {
    groups: Vec<PublicationGroup>,
    /// Publications with at least one match for the current query and filters.
    with_results: usize,
    /// Listed publications with at least one match inside a group that is open. A chip in a
    /// closed disclosure is not visible, so it is not counted.
    shown_with_results: usize,
    /// Publications with results that are not visible, while the reader has not asked for all.
    more: usize,
    /// Publications with results whose title matches the name box.
    matches: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct PublicationGroup {
    tier: Tier,
    /// The chips to mount, in tab order.
    ids: Vec<String>,
    /// Publications in this tier with at least one match: the count the heading shows.
    with_results: usize,
    /// How many of those are in [`PublicationGroup::ids`].
    listed_with_results: usize,
    /// The group holds a selected publication, so it must be open.
    holds_selected: bool,
    /// Whether the chips are visible: always for Rulebooks, otherwise the disclosure's state.
    open: bool,
    /// The Adventures group splits its chips by series line (#159). Empty for every other
    /// tier, which lists one flat group.
    series: Vec<PublicationSeriesGroup>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct PublicationSeriesGroup {
    label: String,
    ids: Vec<String>,
}

impl PublicationGroup {
    /// Publications with results that a reader can see in this group right now.
    fn shown_with_results(&self) -> usize {
        if self.open {
            self.listed_with_results
        } else {
            0
        }
    }

    /// The heading: the tier and how many publications with results it holds. An open group
    /// that lists only some of them says so, so the number never claims chips that are absent.
    fn heading(&self) -> String {
        let label = self.tier.label();
        if self.open && self.listed_with_results < self.with_results {
            format!(
                "{label} ({} of {})",
                self.listed_with_results, self.with_results
            )
        } else {
            format!("{label} ({})", self.with_results)
        }
    }
}

impl PublicationPage {
    /// Every mounted publication id in the order a reader tabs through them.
    #[cfg(test)]
    fn ids(&self) -> Vec<&str> {
        self.groups
            .iter()
            .flat_map(|group| group.ids.iter().map(String::as_str))
            .collect()
    }

    fn group(&self, tier: Tier) -> Option<&PublicationGroup> {
        self.groups.iter().find(|group| group.tier == tier)
    }
}

/// What a disclosure's toggle event does with the reader's answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ToggleAction {
    /// The tier is forced open by a selection or the name box: reopen it, record nothing.
    ForceOpen,
    /// Store the reader's answer.
    Record(bool),
    /// The event agrees with the page already; nothing to store.
    Ignore,
}

/// A selection or a non-empty name box forces its tier open, so a close click on such a tier is
/// not the reader's choice: it is answered by reopening the tier and recording nothing. This
/// keeps the answer the reader gave before the force, which clearing the box restores.
fn publication_toggle_action(
    holds_selected: bool,
    name_box: bool,
    open_now: bool,
    open_after_click: bool,
) -> ToggleAction {
    if (holds_selected || name_box) && !open_after_click {
        ToggleAction::ForceOpen
    } else if open_after_click != open_now {
        ToggleAction::Record(open_after_click)
    } else {
        ToggleAction::Ignore
    }
}

/// Splits listed Adventures chips the way the Books tier does: Adventure Paths by name,
/// Modules in one group, Society by season, and the publications with no series last. Only the
/// ids already listed for the tier appear, and every one of them appears once.
fn publication_series_groups(
    sources: &[SourceInfo],
    ids: &[String],
) -> Vec<PublicationSeriesGroup> {
    let books: Vec<&SourceInfo> = ids
        .iter()
        .filter_map(|id| sources.iter().find(|source| &source.id == id))
        .collect();
    let sections = adventure_sections(&books);
    let selected = |indices: &[usize]| -> Vec<String> {
        indices
            .iter()
            .map(|&index| books[index].id.clone())
            .collect()
    };
    let mut groups = Vec::new();
    for group in &sections.paths {
        groups.push(PublicationSeriesGroup {
            label: group.name.clone(),
            ids: selected(&group.books),
        });
    }
    if !sections.modules.is_empty() {
        groups.push(PublicationSeriesGroup {
            label: "Modules".to_string(),
            ids: selected(&sections.modules),
        });
    }
    for group in &sections.seasons {
        groups.push(PublicationSeriesGroup {
            label: format!("Season {}", group.season),
            ids: selected(&group.books),
        });
    }
    if !sections.other.is_empty() {
        groups.push(PublicationSeriesGroup {
            label: "Other".to_string(),
            ids: selected(&sections.other),
        });
    }
    groups
}

/// `choices` holds the reader's own open (`true`) or closed (`false`) answer per tier. A
/// selected publication forces its tier open, so a chosen filter is never hidden, and so does a
/// non-empty name box, so its matches are seen. Otherwise the reader's answer applies, then the
/// default: open when the tier has chips and is not collapsed by default. "Show all" opens a
/// collapsed-by-default tier too, because it lists everything. A page whose only results are in
/// one collapsed tier opens that tier and spends the budget on it, because a page of closed
/// headings looks empty (#142). Adventures and third-party books are the collapsed tiers.
fn publication_page(
    sources: &[SourceInfo],
    selected: &[String],
    count_of: impl Fn(&str) -> usize,
    filter: &str,
    show_all: bool,
    choices: &BTreeMap<Tier, bool>,
) -> PublicationPage {
    let filter = normalize(filter);
    let selected_set: BTreeSet<&str> = cast_iron_sort::set_of(selected.iter().map(String::as_str));
    let name_matches =
        |source: &SourceInfo| filter.is_empty() || normalize(&source.title).contains(&filter);
    let with_results = sources.iter().filter(|s| count_of(&s.id) > 0).count();
    let tiers_with_results: BTreeSet<Tier> =
        cast_iron_sort::set_of(sources.iter().filter(|s| count_of(&s.id) > 0).map(Tier::of));
    let only_tier = if tiers_with_results.len() == 1 {
        tiers_with_results.iter().next().copied()
    } else {
        None
    };
    let matches = sources
        .iter()
        .filter(|s| count_of(&s.id) > 0 && name_matches(s))
        .count();
    let name_box = !filter.is_empty();
    // A name box is an explicit request to see every match. So is "Show all publications".
    let unlimited = show_all || name_box;
    // A tier lists every publication when asked: by the reader opening its disclosure, or by
    // one of the page-wide requests above. Rulebooks have no disclosure.
    let expanded = |tier: Tier| {
        unlimited || (tier.is_disclosure() && choices.get(&tier).copied() == Some(true))
    };
    // A single collapsed tier with results opens and spends the budget, unless the reader
    // closed it.
    let one_tier_default = only_tier
        .filter(|tier| tier.collapsed_by_default())
        .filter(|tier| choices.get(tier).copied() != Some(false));
    let takes_budget = |tier: Tier| !tier.collapsed_by_default() || Some(tier) == one_tier_default;

    // Candidates by tier: pinned selections, plus every publication with results that the name
    // box matches. Selected first, then count, then title.
    let mut candidates: Vec<(Tier, &SourceInfo, usize, bool)> = sources
        .iter()
        .filter_map(|source| {
            let count = count_of(&source.id);
            let pinned = selected_set.contains(source.id.as_str());
            (pinned || (count > 0 && name_matches(source))).then(|| {
                let tier = Tier::of(source);
                (tier, source, count, pinned)
            })
        })
        .collect();
    cast_iron_sort::sort_by(&mut candidates, |a, b| {
        a.0.cmp(&b.0)
            .then_with(|| b.3.cmp(&a.3))
            .then_with(|| b.2.cmp(&a.2))
            .then_with(|| a.1.title.to_lowercase().cmp(&b.1.title.to_lowercase()))
            .then_with(|| a.1.id.cmp(&b.1.id))
    });

    // Selected publications with results spend the budget first, unless their tier lists
    // everything anyway. Then the rest are taken in group order, which is what keeps a Rulebook
    // ahead of every lower tier.
    let mut budget = PUBLICATION_TOP.saturating_sub(
        candidates
            .iter()
            .filter(|(tier, _, count, pinned)| *pinned && *count > 0 && !expanded(*tier))
            .count(),
    );
    let mut groups: Vec<PublicationGroup> = Vec::new();
    for (tier, source, count, pinned) in candidates {
        if groups.last().is_none_or(|group| group.tier != tier) {
            groups.push(PublicationGroup {
                tier,
                ids: Vec::new(),
                with_results: 0,
                listed_with_results: 0,
                holds_selected: false,
                open: false,
                series: Vec::new(),
            });
        }
        let group = groups.last_mut().expect("a group was just pushed");
        let counted = count > 0 && name_matches(source);
        let listed = if pinned || expanded(tier) {
            true
        } else if takes_budget(tier) && budget > 0 {
            budget -= 1;
            true
        } else {
            false
        };
        group.with_results += usize::from(counted);
        group.holds_selected |= pinned;
        if listed {
            group.ids.push(source.id.clone());
            group.listed_with_results += usize::from(counted);
        }
    }
    for group in &mut groups {
        let tier = group.tier;
        group.open = !tier.is_disclosure()
            || group.holds_selected
            || name_box
            || choices
                .get(&tier)
                .copied()
                .unwrap_or(!group.ids.is_empty() && (show_all || takes_budget(tier)));
        if tier == Tier::Adventures {
            group.series = publication_series_groups(sources, &group.ids);
        }
    }
    let shown_with_results = groups
        .iter()
        .map(PublicationGroup::shown_with_results)
        .sum();
    let more = if !name_box && !show_all {
        with_results.saturating_sub(shown_with_results)
    } else {
        0
    };
    PublicationPage {
        groups,
        with_results,
        shown_with_results,
        more,
        matches,
    }
}

/// The line above the publication chips. A pinned publication that the name box does not match
/// is not counted, so the numbers never read like "1 of 0". A chip inside a closed disclosure
/// is not counted as shown either, so the line never claims a chip the reader cannot see.
/// While matches in inactive books are hidden, a miss says which results it looked at (#974).
fn publication_summary_line(
    page: &PublicationPage,
    filter: &str,
    show_all: bool,
    hidden: bool,
) -> String {
    let filter = filter.trim();
    if !filter.is_empty() {
        return match page.matches {
            0 if hidden => format!("No publication in your active results matches “{filter}”."),
            0 => format!("No publication matches “{filter}”."),
            1 => "Showing the one matching publication with results.".to_string(),
            n => format!(
                "Showing all {} matching publications with results.",
                fmt::count(n)
            ),
        };
    }
    if show_all && page.shown_with_results == page.with_results {
        format!(
            "Showing all {} with results.",
            fmt::pluralize(page.with_results, "publication", "publications")
        )
    } else {
        format!(
            "Showing {} of {} with results.",
            fmt::count(page.shown_with_results),
            fmt::pluralize(page.with_results, "publication", "publications")
        )
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
struct SearchState {
    q: String,
    kinds: Vec<EntryKind>,
    sources: Vec<String>,
    facets: Vec<(String, String)>,
    /// The entry whose references limit the search (#1012).
    linked: Option<Linked>,
}

impl SearchState {
    fn from_route(route: &Route) -> Self {
        match route {
            Route::Search {
                q,
                kinds,
                sources,
                facets,
                linked,
                ..
            } => Self {
                q: q.clone(),
                kinds: kinds.clone(),
                sources: sources.clone(),
                facets: facets.clone(),
                linked: linked.clone(),
            },
            _ => Self::default(),
        }
    }

    /// The results route. It never carries the open Book sections row, so a new query or a
    /// filter change folds the row again.
    fn route(&self) -> Route {
        Route::Search {
            q: self.q.clone(),
            kinds: self.kinds.clone(),
            sources: self.sources.clone(),
            facets: self.facets.clone(),
            linked: self.linked.clone(),
            sections: false,
        }
    }

    fn query(&self, limit: usize) -> Query {
        Query {
            text: self.q.clone(),
            filters: Filters {
                kinds: self.kinds.iter().map(|k| k.slug().to_string()).collect(),
                sources: self.sources.clone(),
                facets: self.facets.clone(),
            },
            limit,
        }
    }

    fn filter_count(&self) -> usize {
        self.kinds.len()
            + self.sources.len()
            + self.facets.len()
            + usize::from(self.linked.is_some())
    }

    /// The hint in the field. A limited search looks through the entries that the page lists.
    fn placeholder(&self) -> String {
        match (&self.linked, self.kinds.as_slice()) {
            (None, _) => "Search spells, feats, rules…".to_string(),
            (Some(_), [kind]) => format!("Search these {}", kind.label().to_lowercase()),
            (Some(_), _) => "Search these entries".to_string(),
        }
    }
}

/// The scope of a results page, with the book's name.
fn search_scope(library: &crate::library::Library, state: &SearchState) -> Option<Scope> {
    Scope::of_search(&state.kinds, &state.facets, &state.sources).map(|scope| {
        let title = scope
            .source
            .as_deref()
            .and_then(|id| library.source(id))
            .map(|source| source.title.clone());
        scope.with_source_title(title)
    })
}

/// The id and the title of each chosen publication, when the page has no scope that names it. A
/// book that the library does not hold has its own hint.
fn books_outside_scope(
    library: &crate::library::Library,
    state: &SearchState,
) -> Vec<(String, String)> {
    if Scope::of_search(&state.kinds, &state.facets, &state.sources).is_some() {
        return Vec::new();
    }
    state
        .sources
        .iter()
        .filter_map(|id| Some((id.clone(), library.source(id)?.title.clone())))
        .collect()
}

/// "Did you mean magic missile?": one link that runs the corrected text. It keeps the kinds,
/// books and facets of the search it corrects, so the scope survives the tap.
fn did_you_mean(state: &SearchState, fixed: &str) -> impl IntoView + use<> {
    let mut next = state.clone();
    next.q = fixed.to_owned();
    let href = next.route().href();
    view! {
        <p class="did-you-mean" data-testid="did-you-mean">
            "Did you mean "
            <a class="count-action" href=href>{fixed.to_owned()}</a>
            "?"
        </p>
    }
}

/// The filter that every entry passes, for a limited search without a filter of its own.
fn every_kind() -> Vec<String> {
    EntryKind::ALL
        .iter()
        .map(|kind| kind.slug().to_string())
        .collect()
}

/// What folds results into one row: the kind and the title. The reference panels of an entry count
/// with the same key, so that their number is the number of rows here.
pub(crate) fn fold_key(kind: &str, title: &str) -> (String, String) {
    (
        kind.to_string(),
        crate::views::source_variants::normalized_title(title),
    )
}

/// Keep the best ranked record as the group position, retaining every publication choice.
pub(crate) fn grouped_hits(hits: Vec<HitSummary>) -> Vec<SearchHit> {
    let mut positions = std::collections::BTreeMap::<(String, String), usize>::new();
    let mut groups: Vec<SearchHit> = Vec::new();
    for summary in hits {
        let key = fold_key(&summary.kind, &summary.title);
        if let Some(&position) = positions.get(&key) {
            groups[position].variants.push(summary.into_hit());
        } else {
            positions.insert(key, groups.len());
            groups.push(SearchHit {
                hit: summary.into_hit(),
                variants: Vec::new(),
                tags: Vec::new(),
                heading: None,
            });
        }
    }
    groups
}

/// The kinds whose class features are search aliases with a deep link (#540).
pub fn feature_alias_kind(kind: &str) -> bool {
    [
        EntryKind::Archetype,
        EntryKind::ClassOption,
        EntryKind::Class,
    ]
    .iter()
    .any(|candidate| candidate.slug() == kind)
}

#[derive(Clone)]
enum Phase {
    Idle,
    LoadingIndex,
    Done {
        hits: Vec<SearchHit>,
        active_shown: usize,
        groups: usize,
        sections: Vec<SectionHit>,
        section_total: usize,
        /// A corrected spelling of the query, when it found little and a near name exists.
        correction: Option<String>,
        /// When the chosen kind has no match: the other kinds that hold an entry of the typed
        /// name, with their number of matches.
        named_kinds: Vec<(EntryKind, u32)>,
    },
    /// The address limits the search to the references of an entry, and there are none to list.
    NoLimit(String),
    Failed(String),
}

#[derive(Clone)]
pub(crate) struct SearchHit {
    hit: Hit,
    variants: Vec<Hit>,
    tags: Vec<String>,
    /// For a folded group whose title does not match: the heading that does, with its marks.
    heading: Option<Snippet>,
}

/// What a row learns from the text of its rule, which is in a file of the library: the heading that
/// the link opens, and an excerpt with the match when the text in the index ends before it.
#[derive(Clone, PartialEq)]
struct RuleNote {
    anchor: Option<String>,
    excerpt: Option<Snippet>,
}

/// The notes on the rules of a list, which are few, by entry id.
type RuleNotes = Vec<(EntryId, RuleNote)>;

fn note_on<'a>(notes: &'a RuleNotes, id: &str) -> Option<&'a RuleNote> {
    let (_, note) = notes.iter().find(|(noted, _)| noted.as_str() == id)?;
    Some(note)
}

/// One book-section row. The target comes from the document metadata, not from an entry id.
#[derive(Clone)]
struct SectionHit {
    hit: Hit,
    chapter: String,
    anchor: String,
}

/// Kinds offered when the chosen kind has no match.
const RECOVERY_KINDS: usize = 4;

/// How many book sections the results page lists before the entry results.
const SECTION_LIMIT: usize = 8;

/// Matches the query found in inactive books: how many results they are, the book that holds the
/// most, and how many other books hold the rest.
#[derive(Debug, Clone, PartialEq, Eq)]
struct InactiveMatches {
    count: usize,
    title: String,
    others: usize,
}

impl InactiveMatches {
    /// `729 matches in inactive books (Inner Sea Gods and 20 others).` One name alone would say
    /// that every match is in that book.
    fn line(&self) -> String {
        let others = match self.others {
            0 => String::new(),
            n => format!(" and {}", fmt::pluralize(n, "other", "others")),
        };
        format!(
            "{} in inactive books ({}{others}).",
            fmt::pluralize(self.count, "match", "matches"),
            self.title
        )
    }
}

/// The book to name for the hidden matches, and how many other books hold some: the one with the
/// most hidden matches, then the higher-priority `Tier`, then the source id ascending, so a tie
/// is deterministic. `None` when nothing is hidden.
fn inactive_matches(
    hits: &[HitSummary],
    source_of: impl Fn(&HitSummary) -> String,
    tier_of: impl Fn(&str) -> Tier,
) -> Option<(String, usize)> {
    let mut counts = BTreeMap::<String, usize>::new();
    for hit in hits {
        *counts.entry(source_of(hit)).or_default() += 1;
    }
    let (source, _) = counts.iter().max_by(|a, b| {
        a.1.cmp(b.1)
            .then_with(|| tier_of(b.0).cmp(&tier_of(a.0)))
            .then_with(|| b.0.cmp(a.0))
    })?;
    Some((source.clone(), counts.len() - 1))
}

/// What to try when nothing matches. A correction already says to check the spelling, and hidden
/// matches show that the words are spelled right. A filter is named only while one is on.
fn empty_advice(corrected: bool, hidden: bool, filtered: bool) -> &'static str {
    match (hidden, corrected, filtered) {
        (true, _, true) => "Show the inactive matches, use fewer words, or clear a filter.",
        (true, _, false) => "Show the inactive matches, or use fewer words.",
        (false, true, true) => "Use fewer words, or clear a filter.",
        (false, true, false) => "Use fewer words.",
        (false, false, true) => "Check the spelling, use fewer words, or clear a filter.",
        (false, false, false) => "Check the spelling, or use fewer words.",
    }
}

/// The kinds to offer when the chosen kind has no match, each with its number of matches: first
/// every kind that has an entry of exactly the typed name, then those with the most matches.
fn recovery_kinds(
    named: &[(EntryKind, u32)],
    mut others: Vec<(EntryKind, u32)>,
) -> Vec<(EntryKind, u32)> {
    others.retain(|(kind, _)| !named.iter().any(|(known, _)| known == kind));
    cast_iron_sort::sort_by(&mut others, |a, b| b.1.cmp(&a.1));
    let rest = RECOVERY_KINDS.saturating_sub(named.len());
    named
        .iter()
        .copied()
        .chain(others.into_iter().take(rest))
        .collect()
}

#[derive(Clone, PartialEq)]
struct FacetGroup {
    field: &'static str,
    label: &'static str,
    values: Vec<String>,
}

fn now() -> f64 {
    web_sys::window()
        .and_then(|w| w.performance())
        .map_or_else(js::now_ms, |p| p.now())
}

fn pointer_is_fine() -> bool {
    web_sys::window()
        .and_then(|w| w.match_media("(pointer: fine)").ok().flatten())
        .is_some_and(|m| m.matches())
}

/// Focuses the search field for typing at the end of its text.
fn focus_at_end(input: &web_sys::HtmlInputElement, prevent_scroll: bool) {
    let options = web_sys::FocusOptions::new();
    options.set_prevent_scroll(prevent_scroll);
    let _ = input.focus_with_options(&options);
    // WebKit puts the caret at the start of a value that was set before the focus, such as the
    // text that Quick search handed over.
    let end = u32::try_from(input.value().encode_utf16().count()).unwrap_or(0);
    let _ = input.set_selection_range(end, end);
}

/// True when the event target is a text field or sits inside a contenteditable region, where
/// `/` is a character rather than a shortcut.
fn is_text_entry(target: &web_sys::EventTarget) -> bool {
    let Some(node) = target.dyn_ref::<web_sys::Node>() else {
        return false;
    };
    let mut current = Some(node.clone());
    while let Some(node) = current {
        if let Some(element) = node.dyn_ref::<web_sys::HtmlElement>()
            && (matches!(element.tag_name().as_str(), "INPUT" | "TEXTAREA" | "SELECT")
                || element.is_content_editable())
        {
            return true;
        }
        current = node.parent_node();
    }
    false
}

/// Slash, Ctrl+F and Command+F focus the results field on Search and open Quick search elsewhere.
pub fn install_slash_shortcut(quick: QuickSearch) {
    let handle = window_event_listener(leptos::ev::keydown, move |ev| {
        if ev.is_composing() {
            return;
        }
        // Exactly one modifier: Control+Command+F belongs to macOS.
        let is_find = ev.ctrl_key() != ev.meta_key()
            && !ev.alt_key()
            && !ev.shift_key()
            && ev.key().eq_ignore_ascii_case("f");
        if is_find {
            ev.prevent_default();
            if quick.is_open() {
                quick.focus_input();
            } else if !focus_results_field() {
                quick.open();
            }
            return;
        }
        // Match the produced character, not Shift: some layouts (German, French) need Shift for `/`.
        if ev.key() != "/" || ev.ctrl_key() || ev.meta_key() || ev.alt_key() {
            return;
        }
        if quick.is_open() || ev.target().is_some_and(|target| is_text_entry(&target)) {
            return;
        }
        ev.prevent_default();
        if !focus_results_field() {
            quick.open();
        }
    });
    on_cleanup(move || handle.remove());
}

// ---- view -------------------------------------------------------------------------------

/// Text with `<mark>` around the given byte ranges.
pub fn marked(text: &str, ranges: &[(usize, usize)]) -> Vec<AnyView> {
    highlight_segments(text, ranges)
        .into_iter()
        .map(|(a, b, on)| {
            let piece = text[a..b].to_string();
            if on {
                view! { <mark>{piece}</mark> }.into_any()
            } else {
                piece.into_any()
            }
        })
        .collect()
}

/// The discovery snapshot for one selection revision. Search asks for it from the search
/// effect, both chip-total memos, and the idle panel; rebuilding it each time rescanned the
/// whole catalog once per caller.
pub(crate) fn discovery_for(
    library: &crate::library::Library,
    cache: StoredValue<Option<(u64, Rc<crate::discovery::Discovery>)>, LocalStorage>,
    revision: u64,
) -> Rc<crate::discovery::Discovery> {
    if let Some((cached, discovery)) = cache.get_value()
        && cached == revision
    {
        return discovery;
    }
    let discovery = Rc::new(library.discovery());
    cache.set_value(Some((revision, discovery.clone())));
    discovery
}

/// The hint under the result count when the address names a book that the library does not hold.
pub const MISSING_BOOK_LINE: &str =
    "A book in this link isn't in your library, so it can't match anything.";

#[derive(Clone)]
struct CachedPageResults {
    seq: u64,
    index: Rc<SearchIndex>,
    query: Query,
    grouped: Vec<SearchHit>,
    active_groups: usize,
}

impl CachedPageResults {
    /// Whether the reader typed something. A list by filters alone has no match to show, so its
    /// rules need no notes.
    fn has_words(&self) -> bool {
        self.query.text.contains(char::is_alphanumeric)
    }
}

/// Take one slice per set so active groups never use up the inactive page allowance.
fn next_hits(
    grouped: &[SearchHit],
    active_groups: usize,
    active: usize,
    inactive: usize,
    limit: usize,
) -> (Vec<SearchHit>, usize) {
    let (first, second) = grouped.split_at(active_groups);
    let mut next = first[active..limit.min(first.len())].to_vec();
    let added_active = next.len();
    next.extend_from_slice(&second[inactive..limit.min(second.len())]);
    (next, added_active)
}

fn append_blocks_text(blocks: &[cast_iron_schema::Block], out: &mut String) {
    use cast_iron_schema::Block;
    use cast_iron_schema::headings::plain_text;
    for block in blocks {
        match block {
            Block::Heading { content, .. } | Block::Paragraph { content, .. } => {
                let s = plain_text(content);
                if !s.is_empty() {
                    if !out.is_empty() {
                        out.push(' ');
                    }
                    out.push_str(&s);
                }
            }
            Block::List { items, .. } => {
                for item in items {
                    append_blocks_text(item, out);
                }
            }
            Block::Table(table) => {
                for row in table
                    .head
                    .iter()
                    .chain(table.body.iter())
                    .chain(table.foot.iter())
                {
                    // One row per line and a bar between the cells, as the compiler writes the
                    // stored text, so an excerpt shows the row that matched (#974).
                    out.push('\n');
                    for (i, cell) in row.cells.iter().enumerate() {
                        if i > 0 {
                            out.push_str(" | ");
                        }
                        out.push_str(&plain_text(&cell.content));
                    }
                }
                out.push('\n');
            }
            Block::Quote { content } => append_blocks_text(content, out),
            Block::StatBlock { title, rows } => {
                if let Some(title) = title
                    && !title.is_empty()
                {
                    if !out.is_empty() {
                        out.push(' ');
                    }
                    out.push_str(title);
                }
                for row in rows {
                    if !out.is_empty() {
                        out.push(' ');
                    }
                    out.push_str(&row.label);
                    out.push(' ');
                    out.push_str(&plain_text(&row.value));
                }
            }
            Block::EntryLink { title, .. } => {
                if !title.is_empty() {
                    if !out.is_empty() {
                        out.push(' ');
                    }
                    out.push_str(title);
                }
            }
        }
    }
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
pub(super) fn template_cr_text(printed: &str) -> String {
    match printed {
        "Varies" => "CR varies".into(),
        _ => format!("CR {printed}"),
    }
}

/// Picks 1–2 concise facet metadata tags for a search result row (#794).
fn row_facet_tags(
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

/// Fills the highlights, the excerpts and the facet tags of the rows that go on screen (#790, #794).
/// Everything comes from the index: a list never waits for a file.
fn materialize_search_hits(idx: &SearchIndex, query: &Query, hits: &mut [SearchHit]) {
    let highlighter = idx.highlighter(query);
    for result in hits.iter_mut() {
        idx.materialize_hit(&highlighter, &mut result.hit);
        if let Some(doc) = idx.doc(result.hit.ord) {
            result.tags = row_facet_tags(doc.kind, doc.facets);
        }
        for hit in &mut result.variants {
            idx.materialize_hit(&highlighter, hit);
        }
        if !result.variants.is_empty() {
            result.heading = std::iter::once(&result.hit)
                .chain(&result.variants)
                .find_map(|hit| hit.alias.as_deref())
                .map(|alias| idx.snippet_for(&highlighter, alias));
        }
    }
}

/// Whether a row shows no match at all, because the text of its rule in the index ends before it.
/// Its note brings the excerpt.
fn awaits_excerpt(hit: &Hit) -> bool {
    hit.kind == EntryKind::Rule.slug()
        && hit.snippet.matches.is_empty()
        && hit.title_matches.is_empty()
        && hit.alias.is_none()
}

/// The rules among the rows, each with whether it [awaits its excerpt](awaits_excerpt).
fn listed_rules(hits: &[SearchHit]) -> Vec<(EntryId, bool)> {
    hits.iter()
        .flat_map(|result| std::iter::once(&result.hit).chain(&result.variants))
        .filter(|hit| hit.kind == EntryKind::Rule.slug())
        .filter_map(|hit| Some((EntryId::parse(hit.id.clone()).ok()?, awaits_excerpt(hit))))
        .collect()
}

/// Reads the rules that a list shows and writes a note on each. The rows are on screen by then. A
/// file of rules takes longer to decode than the search, so the reading starts after a pause, goes
/// file by file, and stops when `newest` says that another search or another reading has started.
async fn note_rules(
    library: crate::library::Library,
    newest: StoredValue<u64>,
    of: u64,
    idx: Rc<SearchIndex>,
    query: Query,
    mut rules: Vec<(EntryId, bool)>,
    notes: RwSignal<RuleNotes>,
) {
    js::sleep(RULE_NOTES_MS).await;
    let highlighter = idx.highlighter(&query);
    let file = |id: &EntryId| library.stub(id).map(|stub| stub.shard.as_str());
    while let Some(path) = rules.first().map(|(id, _)| file(id)) {
        let (now, later): (Vec<_>, Vec<_>) =
            rules.into_iter().partition(|(id, _)| file(id) == path);
        rules = later;
        if newest.try_get_value() != Some(of) {
            return;
        }
        let Ok(shard) = library.shard_once(path.unwrap_or_default()).await else {
            continue;
        };
        if newest.try_get_value() != Some(of) {
            return;
        }
        let mut read = RuleNotes::new();
        for entry in shard.iter() {
            let Some((_, unmarked)) = now.iter().find(|(id, _)| *id == entry.id) else {
                continue;
            };
            let excerpt = unmarked.then(|| {
                let mut text = String::new();
                append_blocks_text(&entry.body, &mut text);
                idx.snippet_for(&highlighter, &text)
            });
            let note = RuleNote {
                anchor: crate::views::entry_contents::matching_heading(&entry.body, &query.text),
                excerpt: excerpt.filter(|excerpt| !excerpt.matches.is_empty()),
            };
            read.push((entry.id.clone(), note));
        }
        drop(shard);
        notes.update(|notes| notes.extend(read));
        // The browser answers a key press or a tap before the next file.
        js::sleep(0).await;
    }
}

#[component]
pub fn Search() -> impl IntoView {
    let library = use_library();
    let route = use_route();
    set_title("Search");

    let state = Memo::new(move |_| SearchState::from_route(&route.get()));
    let text = RwSignal::new(state.get_untracked().q);
    // The last text that this screen wrote to the route. A route change with another text came
    // from outside (back or forward) and replaces the box.
    let written = StoredValue::new(text.get_untracked());
    let typing_gen = RwSignal::new(0u64);
    // How many pages of results the history entry showed, so Back finds the rows it left (#956).
    let left_pages = || route::kept_shown().map_or(1, |pages| pages.max(1) as usize);
    let pages = RwSignal::new(left_pages());
    // Whether the folded Book sections row is open. The flag is part of the URL, so Back from a
    // section returns with the row open; a toggle replaces the entry instead of adding one. A
    // memo of its own keeps a toggle from re-running the search. Typing or a filter writes a
    // route without the flag, which folds the row.
    let sections_open =
        Memo::new(move |_| matches!(route.get(), Route::Search { sections: true, .. }));
    let phase = RwSignal::new(Phase::Idle);
    let search_ms = RwSignal::new(None::<f64>);
    // How long the last search kept the page busy, which decides the pause before the next one.
    let run_ms = StoredValue::new(0.0);
    let rule_notes = RwSignal::new(RuleNotes::new());
    // Numbers the readings of the rules, so that a new search or a longer list stops the last one.
    let reading = StoredValue::new(0u64);
    let index_ms = RwSignal::new(None::<f64>);
    let index = RwSignal::new_local(None::<Rc<SearchIndex>>);
    let eligible_facets = RwSignal::new(Vec::<(String, Vec<String>)>::new());
    // Facet values do not depend on the query or the active filters: only on the library and
    // the active-book selection. Cache them per revision so typing and toggling chips do not
    // rescan every indexed document for every field on every search.
    let facet_values_cache = StoredValue::new(None::<((u64, bool), BTreeMap<String, Vec<String>>)>);
    let discovery_cache = StoredValue::new_local(None::<(u64, Rc<crate::discovery::Discovery>)>);
    // The entries that the last limit named. What an entry refers to can change with the active
    // books, so the selection is part of the key.
    let limit_cache = StoredValue::new_local(None::<((u64, Linked), Rc<Limit>)>);
    // The title in the label of the limit, once the page knows it. `None` inside: no such entry.
    let limit_title = RwSignal::new(None::<(Linked, Option<String>)>);
    // One effective revision state per active-book set. The chip totals, the facet values and
    // every count predicate read it, so the revision graph is not rebuilt per keystroke.
    let revisions = {
        let library = library.clone();
        let revision = library.selection_revision();
        local_resource(async move {
            let _ = revision.get();
            library.revisions().await.ok().flatten()
        })
    };
    // The add-on labels of result rows. The whole graph, so a mythic row keeps its label while
    // its base's book is inactive; a hit is only shown when its own book is active.
    let addon_labels = {
        let library = library.clone();
        local_resource(async move { library.relations().await.ok().flatten() })
    };
    // A class-option row names its group's singular label, which lives in `option-groups.json`.
    let option_groups = {
        let library = library.clone();
        local_resource(async move { library.option_groups().await.ok().flatten() })
    };
    // Counts for the chips. They change only when a result arrives, so a debounced or running
    // search keeps showing the previous numbers. `None` until the first result: chips then show
    // the totals for the active books, which is what an empty search counts anyway.
    let counts = RwSignal::new(None::<FilterCounts>);
    // Matches that the active-book filter removed, with the book to name. `None` while every
    // book is active or nothing is hidden.
    let reveal = RwSignal::new(false);
    let inactive = RwSignal::new(None::<InactiveMatches>);
    let seq = StoredValue::new(0u64);
    let cached_pages = StoredValue::new_local(None::<CachedPageResults>);
    let filters_open = RwSignal::new(false);
    let publication_filter = RwSignal::new(String::new());
    let publications_open = RwSignal::new(false);
    let input_ref = NodeRef::<leptos::html::Input>::new();

    crate::views::util::effect(move || {
        let q = state.with(|s| s.q.clone());
        if q != written.get_value() && q != text.get_untracked() {
            written.set_value(q.clone());
            text.set(q);
        }
    });

    // Back to an offset further down waits with the focus until the rows are there: WebKit keeps a
    // focused field in view while the page grows, also after a focus that must not scroll (#949).
    let late_focus = StoredValue::new_local(None::<FocusTicket>);
    crate::views::util::effect(move || {
        if let Some(input) = input_ref.get()
            && pointer_is_fine()
        {
            if route::restores_offset() {
                late_focus.set_value(Some(FocusTicket::take()));
            } else {
                focus_at_end(&input, false);
            }
        }
    });
    let focus_late = move || {
        if let Some(ticket) = late_focus.try_update_value(Option::take).flatten()
            && let Some(input) = input_ref.get_untracked()
        {
            // The frame that finishes the restore, after its scroll.
            request_animation_frame(move || {
                if ticket.verdict() == Verdict::Proceed {
                    focus_at_end(&input, true);
                }
            });
        }
    };

    // The search itself. Stale answers are dropped by sequence number.
    {
        let library = library.clone();
        Effect::new(move |previous: Option<SearchState>| {
            let revision = library.selection_revision().get();
            let discovery = discovery_for(&library, discovery_cache, revision);
            let revision_state = revisions.get().flatten();
            let counts_state = revision_state.clone();
            let counts_row =
                move |id: &str| counts_state.as_ref().is_none_or(|state| !state.hides(id));
            let current = state.get();
            let previous_value = current.clone();
            let retyped = previous.as_ref().is_some_and(|old| old.q != current.q);
            if retyped {
                reveal.set(false);
            }
            let include = reveal.get();
            if previous.as_ref() != Some(&current) {
                pages.update_untracked(|p| *p = left_pages());
            }
            let page_limit = pages.get_untracked() * PAGE;
            let id = seq.get_value() + 1;
            seq.set_value(id);
            reading.update_value(|n| *n += 1);
            let library = library.clone();
            let query = current.query(usize::MAX);
            // The requested page is sliced only after eligible hits have been ranked and counted.
            let has_revisions = u64::from(revision_state.is_some());
            let runs = !current.q.trim().is_empty() || current.filter_count() > 0;
            // The hits on screen belong to the previous query until this run ends. The region
            // must not name the new query and a finished time together before that (#927).
            search_ms.set(None);
            let part = route::late_part();
            spawn_local(async move {
                // A search that outlives the screen must not read its signals: the owner is
                // disposed when the reader leaves, and reading a disposed value panics. Finish
                // the run only while it is still the current one.
                let alive = || {
                    seq.try_get_value() == Some(id)
                        && library.selection_revision().get_untracked() == revision
                };
                if !runs {
                    cached_pages.update_value(|slot| *slot = None);
                    phase.set(Phase::Idle);
                    inactive.set(None);
                    focus_late();
                    // Warm the index so the first keystroke does not wait for it.
                    ensure_index(&library, index, index_ms, phase, false, &alive).await;
                    if let Ok(fresh) = discovery
                        .filter_counts_counted_cached(
                            "",
                            &Filters::default(),
                            has_revisions,
                            counts_row,
                        )
                        .await
                        && alive()
                    {
                        counts.set(Some(fresh));
                    }
                    return;
                }
                let search_began = now();
                let loaded = ensure_index(&library, index, index_ms, phase, true, &alive).await;
                if !alive() {
                    return;
                }
                let Some(idx) = loaded else { return };
                // A limited search runs over the references that the library holds. Without them it
                // must say so: a search over everything would answer another question.
                let limit = match current.linked.clone() {
                    None => None,
                    Some(wanted) => {
                        let key = (revision, wanted.clone());
                        let known = limit_cache.with_value(|slot| {
                            slot.as_ref()
                                .filter(|(cached, _)| *cached == key)
                                .map(|(_, limit)| Rc::clone(limit))
                        });
                        let found = match known {
                            Some(limit) => Ok(limit),
                            None => linked::limit(&library, &wanted).await,
                        };
                        if !alive() {
                            return;
                        }
                        let title = match &found {
                            Ok(limit) => Some(limit.title.clone()),
                            Err(none) => none.title().map(str::to_owned),
                        };
                        let way = wanted.way;
                        limit_title.set(Some((wanted, title)));
                        match found {
                            Ok(limit) => {
                                limit_cache.set_value(Some((key, Rc::clone(&limit))));
                                Some(limit)
                            }
                            Err(none) => {
                                cached_pages.set_value(None);
                                inactive.set(None);
                                counts.set(Some(FilterCounts::default()));
                                phase.set(match none {
                                    NoLimit::Failed(message) => Phase::Failed(message.to_string()),
                                    none => Phase::NoLimit(none.message(way)),
                                });
                                focus_late();
                                return;
                            }
                        }
                    }
                };
                // The index lists nothing for a query without words and filters. The limit is a
                // choice too, so it stands as the choice of every kind.
                let mut query = query;
                if limit.is_some() && query.filters.is_empty() {
                    query.filters.kinds = every_kind();
                }
                let discovery = discovery.within(limit);
                let counted = |id: &str| discovery.counts(revision_state.as_deref(), id);
                // An address from a newer library names a facet this index lacks: show the
                // search without it.
                let mut without = current.clone();
                if drop_unindexed(&mut without.facets, &current.kinds, &idx) {
                    replace(&without.route());
                    return;
                }
                let started = now();
                let index_wait_ms = started - search_began;
                let all_hits = match discovery.search_summaries(&query).await {
                    Ok(hits) => hits,
                    Err(error) => {
                        if alive() {
                            inactive.set(None);
                            phase.set(Phase::Failed(error.to_string()));
                        }
                        return;
                    }
                };
                // A revision is a second indexed document with the same title. Rewrite it to
                // the original id and keep one row, so a search never shows the pair.
                let all_hits = match revision_state.as_ref() {
                    Some(revisions) => {
                        crate::revisions::effective_hits(all_hits, revisions.view(), |id| {
                            discovery.is_eligible(id)
                        })
                    }
                    None => all_hits,
                };
                let section_hits = match discovery.section_summaries(&query).await {
                    Ok(hits) => hits,
                    Err(error) => {
                        if alive() {
                            phase.set(Phase::Failed(error.to_string()));
                        }
                        return;
                    }
                };
                if !alive() {
                    return;
                }
                let mut extra = if library.has_inactive_books() {
                    discovery.inactive_summaries(&idx, &query)
                } else {
                    Vec::new()
                };
                extra.retain(|hit| counts_row(&hit.id));
                let book = inactive_matches(
                    &extra,
                    |hit| {
                        EntryId::parse(hit.id.clone())
                            .ok()
                            .and_then(|id| {
                                // A topic page is in no book. Turning on the book of its first
                                // topic shows the page, so the hint names that book.
                                let stub = library.stub(&id)?;
                                let listed = || stub.listed_books.first().map(String::as_str);
                                library.row_book(stub).or_else(listed).map(str::to_owned)
                            })
                            .unwrap_or_else(|| hit.source.clone())
                    },
                    |id| library.source(id).map_or(Tier::Other, Tier::of),
                );
                let total = all_hits.len() + if include { extra.len() } else { 0 };
                // Fold printings within each set so inactive rows never displace active ones. The
                // hint counts the folded rows, which is what Show adds to the count above it.
                let hidden = grouped_hits(extra);
                let message = book.map(|(source, others)| InactiveMatches {
                    count: hidden.len(),
                    title: library
                        .source(&source)
                        .map_or_else(|| source.clone(), |s| s.title.clone()),
                    others,
                });
                let correction = discovery
                    .suggest_correction(
                        &current.q,
                        &query.filters,
                        true,
                        total + section_hits.len(),
                    )
                    .await
                    .ok()
                    .flatten()
                    .map(|correction| correction.text);
                // The chosen kind has nothing: find the kinds that hold an entry of this name.
                let named_kinds = if total == 0 && !current.kinds.is_empty() {
                    let mut named = discovery
                        .named_kinds(&query, counted)
                        .await
                        .unwrap_or_default();
                    named.retain(|(kind, _)| !current.kinds.contains(kind));
                    named
                } else {
                    Vec::new()
                };
                if !alive() {
                    return;
                }
                let mut grouped = grouped_hits(all_hits);
                let active_groups = grouped.len();
                if include {
                    grouped.extend(hidden);
                }
                let groups = grouped.len();
                let (mut hits, active_shown) = next_hits(&grouped, active_groups, 0, 0, page_limit);
                // Only the rendered rows scan their document text for highlights.
                let highlighter = idx.highlighter(&query);
                let section_total = section_hits.len();
                let mut sections = section_hits
                    .into_iter()
                    .take(SECTION_LIMIT)
                    .filter_map(|summary| {
                        let hit = summary.into_hit();
                        let doc = idx.doc(hit.ord)?;
                        let (chapter, anchor) = (doc.chapter.to_string(), doc.anchor.to_string());
                        Some(SectionHit {
                            hit,
                            chapter,
                            anchor,
                        })
                    })
                    .collect::<Vec<_>>();
                for section in &mut sections {
                    idx.materialize_hit(&highlighter, &mut section.hit);
                }
                let engine_ms = now() - started;
                let fresh_counts = if include {
                    let mask = idx.eligible_mask(|doc| {
                        doc.kind != BOOK_SECTION_KIND
                            && discovery.in_limit(doc.id)
                            && counted(doc.id)
                    });
                    Some(idx.filter_counts_masked(&current.q, &query.filters, &mask))
                } else {
                    discovery
                        .filter_counts_counted_cached(
                            &current.q,
                            &query.filters,
                            has_revisions,
                            counted,
                        )
                        .await
                        .ok()
                };
                let mut facet_data = Vec::new();
                for (field, _) in facet_fields_for(&current.kinds) {
                    if !alive() {
                        return;
                    }
                    // The values are of every kind, so an older library would offer the
                    // creature ratings for traps or haunts that it has none for.
                    if field == "cr" && !rated(&current.kinds, &idx) {
                        continue;
                    }
                    let facet_key = (revision, include);
                    let cached = facet_values_cache.with_value(|slot| match slot {
                        Some((cached, values)) if *cached == facet_key => {
                            values.get(field).cloned()
                        }
                        _ => None,
                    });
                    let values = match cached {
                        Some(values) => values,
                        None => {
                            let pairs = idx.facet_values_eligible(field, |id| {
                                (include || discovery.is_eligible(id)) && counts_row(id)
                            });
                            let mut values = pairs.into_iter().map(|(v, _)| v).collect::<Vec<_>>();
                            sort_facet_values(field, &mut values);
                            let for_cache = values.clone();
                            facet_values_cache.update_value(|slot| {
                                let fresh =
                                    !matches!(slot, Some((cached, _)) if *cached == facet_key);
                                if fresh {
                                    *slot = Some((facet_key, BTreeMap::new()));
                                }
                                if let Some((_, values)) = slot {
                                    values.insert(field.to_owned(), for_cache);
                                }
                            });
                            values
                        }
                    };
                    facet_data.push((field.to_owned(), values));
                }
                let found_ms = now() - started;
                run_ms.set_value(found_ms);
                // Keys that came during the search go first. The search for the text that they leave
                // takes the place of this one before the rows are drawn, which costs more than finding
                // them. The longest pause before that search fits in the waits.
                for pause in [0, DEBOUNCE_MS, DEBOUNCE_MS, DEBOUNCE_MS, DEBOUNCE_MS] {
                    if !retyped {
                        break;
                    }
                    js::sleep(pause).await;
                    if !alive() {
                        return;
                    }
                    if text.with_untracked(|text| *text == current.q) {
                        break;
                    }
                }
                let drawing = now();
                materialize_search_hits(&idx, &query, &mut hits);
                cached_pages.set_value(Some(CachedPageResults {
                    seq: id,
                    index: idx,
                    query,
                    grouped,
                    active_groups,
                }));
                if inactive.get_untracked() != message {
                    inactive.set(message);
                }
                eligible_facets.set(facet_data);
                if let Some(fresh) = fresh_counts {
                    counts.set(Some(fresh));
                }
                search_ms.set(Some(engine_ms));
                // Recorded two frames after the results are shown, if no newer run replaced this one.
                crate::diagnostics::record_search_painted(
                    crate::diagnostics::SearchKind::Results,
                    crate::diagnostics::SearchSample {
                        query_chars: u32::try_from(current.q.chars().count()).unwrap_or(u32::MAX),
                        hits: u32::try_from(total).unwrap_or(u32::MAX),
                        index_wait_ms,
                        engine_ms,
                        ..Default::default()
                    },
                    search_began,
                    move || seq.try_get_value() == Some(id),
                );
                rule_notes.set(RuleNotes::new());
                phase.set(Phase::Done {
                    hits,
                    active_shown,
                    groups,
                    sections,
                    section_total,
                    correction,
                    named_kinds,
                });
                // The page was one line high when Back restored its offset. The focus goes in the
                // same frame, after the scroll.
                drop(part);
                focus_late();
                // The rows are drawn before this timer runs, so the time includes them.
                js::sleep(0).await;
                run_ms.try_set_value(found_ms + now() - drawing);
            });
            previous_value
        });
    }

    // The rows are on screen: read the rules among them that have no note yet.
    {
        let library = library.clone();
        crate::views::util::effect(move || {
            let mut rules = phase.with(|phase| match phase {
                Phase::Done { hits, .. } => listed_rules(hits),
                _ => Vec::new(),
            });
            rule_notes.with_untracked(|notes| {
                rules.retain(|(id, _)| note_on(notes, id.as_str()).is_none());
            });
            let searched = cached_pages.with_value(|slot| {
                let cached = slot.as_ref().filter(|cached| cached.has_words())?;
                Some((Rc::clone(&cached.index), cached.query.clone()))
            });
            if let Some((idx, query)) = searched
                && !rules.is_empty()
            {
                let library = library.clone();
                let of = reading.get_value() + 1;
                reading.set_value(of);
                spawn_local(note_rules(
                    library, reading, of, idx, query, rules, rule_notes,
                ));
            }
        });
    }

    // "Show more results" materializes only the newly revealed slice from the cached grouped
    // results instead of re-running the search (#790).
    crate::views::util::effect(move || {
        let limit = pages.get() * PAGE;
        let current_len = phase.with_untracked(|p| match p {
            Phase::Done {
                hits, active_shown, ..
            } => Some((*active_shown, hits.len() - active_shown)),
            _ => None,
        });
        let Some((active, inactive)) = current_len else {
            return;
        };
        if limit <= active.max(inactive) {
            return;
        }
        let next_slice = cached_pages.with_value(|slot| {
            let cached = slot.as_ref()?;
            if seq.try_get_value() != Some(cached.seq) {
                return None;
            }
            let (mut next, added_active) = next_hits(
                &cached.grouped,
                cached.active_groups,
                active,
                inactive,
                limit,
            );
            materialize_search_hits(&cached.index, &cached.query, &mut next);
            Some((next, added_active))
        });
        let Some((mut extra, added_active)) = next_slice else {
            return;
        };
        phase.update(|p| {
            if let Phase::Done {
                hits, active_shown, ..
            } = p
            {
                // Append each page to its own set, keeping all active rows first.
                let new_inactive = extra.split_off(added_active);
                let old_inactive = hits.split_off(active);
                hits.extend(extra);
                *active_shown = hits.len();
                hits.extend(old_inactive);
                hits.extend(new_inactive);
            }
        });
    });

    let write = move |next: SearchState, push: bool| {
        written.set_value(next.q.clone());
        let route = next.route();
        if push {
            navigate(&route);
        } else {
            // Another search in the same history entry starts at its first page.
            route::keep_shown(1);
            replace(&route);
        }
    };
    let flush = move || {
        // A debounce can outlive the screen: the column is gone after the reader leaves Search.
        let Some(mut next) = state.try_get_untracked() else {
            return;
        };
        let Some(typed) = text.try_get_untracked() else {
            return;
        };
        if next.q != typed {
            next.q = typed;
            write(next, false);
        }
    };
    let schedule = move || {
        route::forget_restore();
        let id = typing_gen.get_untracked() + 1;
        typing_gen.set(id);
        let pause = match text.with_untracked(|text| text.chars().count()) {
            1 => ONE_LETTER_MS,
            _ => typing_pause(run_ms.get_value(), FAST_DEBOUNCE_MS, DEBOUNCE_MS),
        };
        spawn_local(async move {
            js::sleep(pause).await;
            if typing_gen.try_get_untracked() == Some(id) {
                flush();
            }
        });
    };
    // A filter changed while the reader is further down starts the new results at their top (#976).
    // The scroll waits for the new history entry, so Back still finds the place on the old one.
    let refiltered = StoredValue::new(false);
    crate::views::util::effect(move || {
        state.track();
        if refiltered.try_update_value(std::mem::take) == Some(true) {
            request_animation_frame(results_to_start);
        }
    });
    let change_filters = move |edit: &dyn Fn(&mut SearchState)| {
        typing_gen.update_untracked(|g| *g += 1);
        let mut next = state.get_untracked();
        next.q = text.get_untracked();
        edit(&mut next);
        next.facets = prune_facets(&next.facets, &next.kinds);
        // A choice that changes nothing brings no new results, and must not move a later page.
        refiltered.set_value(next != state.get_untracked());
        write(next, true);
    };

    let facet_library = library.clone();
    let facet_groups = Memo::new(move |_: Option<&Vec<FacetGroup>>| {
        let _revision = facet_library.selection_revision().get();
        let kinds = state.with(|s| s.kinds.clone());
        let groups: Vec<FacetGroup> = eligible_facets.with(|facets| {
            facet_fields_for(&kinds)
                .into_iter()
                .map(|(field, label)| {
                    let values = facets
                        .iter()
                        .find(|(name, _)| name == field)
                        .map(|(_, values)| values.clone())
                        .unwrap_or_default();
                    FacetGroup {
                        field,
                        label,
                        values,
                    }
                })
                .filter(|g| !g.values.is_empty())
                .collect()
        });
        groups
    });

    let count_library = library.clone();
    let kind_counts = Memo::new(move |_: Option<&Vec<(EntryKind, usize)>>| {
        let revision = count_library.selection_revision().get();
        let state = revisions.get().flatten();
        discovery_for(&count_library, discovery_cache, revision)
            .kind_counts_counted(|id| state.as_ref().is_none_or(|state| !state.hides(id)))
    });
    let kind_counts = kind_counts.get();
    // One pass over the eligible entries for every publication chip. Computing this inside
    // each chip's count closure rebuilt the whole discovery set once per source, which is
    // seconds of work on a library with hundreds of publications.
    let source_totals_library = library.clone();
    let source_totals = Memo::new(move |_| {
        let revision = source_totals_library.selection_revision().get();
        let state = revisions.get().flatten();
        // An entry counts once under every member book, like the index chips do.
        crate::membership::count_by_book(
            discovery_for(&source_totals_library, discovery_cache, revision)
                .entries()
                .filter(|stub| {
                    state
                        .as_ref()
                        .is_none_or(|state| !state.hides(stub.id.as_str()))
                }),
        )
    });
    // The Kind group is one menu, like a large facet group: a tick goes through `change_filters`,
    // so the facets tied to a dropped kind go with it and the history keeps a step per change.
    // The counts are the active books' totals until the first result arrives.
    let kind_menu = {
        let spec = MenuSpec {
            field: "kind",
            group: "Kind",
            all_label: "All kinds",
            find_label: "Find a kind",
            list_label: "Kind",
            singular: "kind",
            plural: "kinds",
        };
        let menu = MenuState::new();
        let totals: Vec<(&'static str, usize)> = kind_counts
            .iter()
            .map(|(kind, total)| (kind.slug(), *total))
            .collect();
        // A kind may exist only in inactive books. Its count updates on reveal.
        let held = library.kind_counts();
        let options: Vec<MultiOption> = EntryKind::ALL
            .into_iter()
            .filter(|kind| {
                held.iter().any(|(held, _)| held == kind)
                    || state.with_untracked(|s| s.kinds.contains(kind))
            })
            .map(|kind| MultiOption {
                value: kind.slug().to_string(),
                label: kind.label().to_string(),
                count: 0,
            })
            .collect();
        let chosen = Signal::derive(move || {
            state.with(|s| {
                s.kinds
                    .iter()
                    .map(|kind| kind.slug().to_string())
                    .collect::<Vec<_>>()
            })
        });
        let button_text = Signal::derive(move || {
            let names: Vec<String> = state.with(|s| {
                s.kinds
                    .iter()
                    .map(|kind| kind.label().to_string())
                    .collect()
            });
            Some(multi_trigger_text(&spec, &names))
        });
        let narrowed = Signal::derive(move || state.with(|s| !s.kinds.is_empty()));
        // `All kinds` keeps the typed text and the other filters, and drops the facets of the
        // kinds it clears.
        let all_href = Signal::derive(move || {
            let mut next = state.get();
            next.q = text.get();
            next.kinds.clear();
            next.facets = prune_facets(&next.facets, &next.kinds);
            next.route().href()
        });
        let on_change = Callback::new(move |slugs: Vec<String>| {
            change_filters(&|s| {
                s.kinds = slugs
                    .iter()
                    .filter_map(|slug| EntryKind::from_slug(slug))
                    .collect();
            });
        });
        let count_of = Callback::new(move |slug: String| {
            let total = totals
                .iter()
                .find(|(known, _)| *known == slug)
                .map_or(0, |(_, total)| *total);
            Some(chip_count(counts, total, |c| c.kind(&slug)))
        });
        view! {
            <div class="filter-group filter-menu-group">
                <div class="filter-menu">
                    <FilterMenuButton spec state=menu text=button_text narrowed focus=false />
                </div>
                <MultiFilterMenuPanel spec state=menu options chosen all_href
                    count_noun=("entry", "entries") on_change count_of />
            </div>
        }
    };
    let quick_scopes = [
        ("All entries", None),
        ("Rules text", Some(EntryKind::Rule)),
        ("Spells", Some(EntryKind::Spell)),
        ("Feats", Some(EntryKind::Feat)),
    ]
    .into_iter()
    .map(|(label, kind)| {
        let selected = move || {
            state.with(|s| match kind {
                Some(kind) => s.kinds.as_slice() == [kind],
                None => s.kinds.is_empty(),
            })
        };
        view! {
            <button class="scope-choice" type="button" aria-pressed=move || selected().to_string()
                id=kind.is_none().then_some("scope-all")
                on:click=move |_| change_filters(&|s| s.kinds = kind.into_iter().collect())>
                {label}
            </button>
        }
    })
    .collect_view();
    // Every publication chip is kept out of the DOM until its publication matches. The list is
    // rendered in the same order a reader sees, so keyboard focus follows the page.
    let publication_sources = library.sources().to_vec();
    let publication_titles: BTreeMap<String, String> = cast_iron_sort::map_of(
        publication_sources
            .iter()
            .map(|source| (source.id.clone(), source.title.clone())),
    );
    // The reader's open or closed answer per tier. It lives outside the keyed group list, so it
    // survives a result refresh, and a group that drops out and returns keeps it.
    let group_choice = RwSignal::new(BTreeMap::<Tier, bool>::new());
    let publication_view = Memo::new(move |_| {
        let selected = state.with(|s| s.sources.clone());
        let filter = publication_filter.get();
        let show_all = publications_open.get();
        group_choice.with(|choices| {
            counts.with(|counts| {
                source_totals.with(|totals| {
                    publication_page(
                        &publication_sources,
                        &selected,
                        |id| {
                            counts.as_ref().map_or_else(
                                || totals.get(id).copied().unwrap_or(0),
                                |counts| counts.source(id) as usize,
                            )
                        },
                        &filter,
                        show_all,
                        choices,
                    )
                })
            })
        })
    });
    // A chosen publication moves to the head of its group, and a box that moves in the page loses the
    // focus. It gets the focus back after each move that the choice causes (#976).
    let ticked = StoredValue::new_local(None::<(web_sys::HtmlElement, f64)>);
    crate::views::util::effect(move || {
        publication_view.track();
        if let Some((input, at)) = ticked.get_value()
            && now() - at < TICK_SETTLES_MS
        {
            request_animation_frame(move || keep_focus(&input));
        }
    });
    let publication_chips = {
        let titles = publication_titles;
        let library = library.clone();
        let revision = library.selection_revision();
        move |id: String| {
            let title = titles.get(&id).cloned().unwrap_or_else(|| id.clone());
            // An entry of an active book counts for every book that prints it, so a book that is
            // off is listed too. The chip says so (#974).
            let off = {
                let (library, id) = (library.clone(), id.clone());
                Memo::new(move |_| {
                    let _ = revision.get();
                    !library.book_active(&id)
                })
            };
            let count_id = id.clone();
            let count_id2 = id.clone();
            let change_id = id.clone();
            // The active-book total is the chip count before any search; the search's own
            // counts replace it when a result arrives.
            let total = Signal::derive(move || {
                source_totals.with(|totals| totals.get(&count_id).copied().unwrap_or(0))
            });
            let n =
                Signal::derive(move || chip_count(counts, total.get(), |c| c.source(&count_id2)));
            let checked = Signal::derive(move || state.with(|s| s.sources.contains(&id)));
            let name_title = title.clone();
            view! {
                <label class="chip" class:chip-empty=move || n.get() == 0 && !checked.get()>
                    <input
                        type="checkbox"
                        prop:checked=checked
                        aria-label=move || {
                            let off = if off.get() { ", inactive" } else { "" };
                            chip_name(&format!("{name_title}{off}"), n.get())
                        }
                        on:change=move |ev| {
                            ticked.set_value(focused_target(&ev).map(|input| (input, now())));
                            change_filters(&|s| s.sources = toggled(&s.sources, &change_id));
                        }
                    />
                    <span aria-hidden="true">{title}{move || off.get().then_some(" · Inactive")}<small class="chip-count">{move || fmt::count(n.get())}</small></span>
                </label>
            }
        }
    };
    // One product-line group. The keyed lists keep every chip and group mounted while counts
    // refresh, so focus and an open group survive a new result. Every tier but Rulebooks is a
    // native disclosure whose open state and chip list come from `publication_page`, which reads
    // signals that outlive the group.
    let group_open = move |tier: Tier| {
        publication_view.with(|page| page.group(tier).is_some_and(|group| group.open))
    };
    let group_heading = move |tier: Tier| {
        publication_view.with(|page| {
            page.group(tier)
                .map_or_else(|| tier.label().to_string(), PublicationGroup::heading)
        })
    };
    let group_ids = move |tier: Tier| {
        publication_view.with(|page| page.group(tier).map(|g| g.ids.clone()).unwrap_or_default())
    };
    let group_series = move |tier: Tier| {
        publication_view.with(|page| {
            page.group(tier)
                .map(|group| group.series.clone())
                .unwrap_or_default()
        })
    };
    let publication_group = move |tier: Tier| {
        let label = tier.label();
        let title_id = format!(
            "publication-group-{}",
            label.to_lowercase().replace(' ', "-")
        );
        let flat_chips = view! {
            <For each=move || group_ids(tier) key=|id| id.clone() children=publication_chips.clone() />
        };
        let chips = if tier == Tier::Adventures {
            let series_chips = publication_chips.clone();
            view! {
                <For each=move || group_series(tier) key=|group| group.label.clone()
                    children=move |group| {
                        let count = group.ids.len();
                        let ids = group.ids;
                        let series_label = group.label;
                        let title = format!(
                            "publication-series-{}",
                            series_label.to_lowercase().replace(' ', "-")
                        );
                        let label_id = format!("{title}-label");
                        let label_text = format!("{series_label} ({count})");
                        let chips = view! {
                            <For each=move || ids.clone() key=|id| id.clone()
                                children=series_chips.clone() />
                        };
                        view! {
                            <div class="publication-series" role="group"
                                aria-labelledby=label_id.clone() data-series=series_label>
                                <p class="publication-series-title" id=label_id.clone()>{label_text}</p>
                                <div class="chips">{chips}</div>
                            </div>
                        }
                    } />
            }
            .into_any()
        } else {
            flat_chips.into_any()
        };
        if !tier.is_disclosure() {
            return view! {
                <div class="publication-group" role="group" aria-labelledby=title_id.clone() data-tier=label>
                    <p class="publication-group-title" id=title_id.clone()>{move || group_heading(tier)}</p>
                    <div class="chips">{chips}</div>
                </div>
            }
            .into_any();
        }
        let on_toggle = move |ev: web_sys::Event| {
            let details = event_target::<web_sys::HtmlDetailsElement>(&ev);
            let (holds_selected, open_now) = publication_view.with_untracked(|page| {
                page.group(tier)
                    .map_or((false, false), |group| (group.holds_selected, group.open))
            });
            let name_box = publication_filter.with_untracked(|filter| !filter.trim().is_empty());
            match publication_toggle_action(holds_selected, name_box, open_now, details.open()) {
                ToggleAction::ForceOpen => details.set_open(true),
                ToggleAction::Record(open) => {
                    group_choice.update(|choices| {
                        choices.insert(tier, open);
                    });
                }
                ToggleAction::Ignore => {}
            }
        };
        view! {
            <details class="publication-group publication-details" data-tier=label
                prop:open=move || group_open(tier) on:toggle=on_toggle>
                <summary class="publication-group-summary">
                    {icons::chevron_right("disclosure-chevron")}
                    <span class="publication-group-title" id=title_id.clone()>
                        {move || group_heading(tier)}
                    </span>
                </summary>
                <div class="chips" role="group" aria-labelledby=title_id>{chips}</div>
            </details>
        }
        .into_any()
    };
    let publication_summary = move || {
        let page = publication_view.get();
        let filter = publication_filter.with(|filter| filter.clone());
        let hidden = !reveal.get() && inactive.with(Option::is_some);
        publication_summary_line(&page, &filter, publications_open.get(), hidden)
    };
    let publication_tools = view! {
        <label class="publication-filter">
            <span class="sr-only">"Filter publications by name"</span>
            <input
                type="search"
                placeholder="Find a publication"
                autocomplete="off"
                spellcheck="false"
                prop:value=move || publication_filter.get()
                aria-controls="publication-chips"
                aria-describedby="publication-summary"
                on:input=move |ev| publication_filter.set(event_target_value(&ev))
            />
        </label>
        <p class="publication-summary" id="publication-summary">{publication_summary}</p>
        <div id="publication-chips" class="publication-groups">
            <For
                each=move || publication_view.with(|page| page.groups.iter().map(|group| group.tier).collect::<Vec<_>>())
                key=|tier| *tier
                children=move |tier: Tier| publication_group(tier)
            />
        </div>
        <Show when=move || {
            publication_view.with(|page| page.more > 0)
                || (publications_open.get() && publication_filter.with(|filter| filter.trim().is_empty()))
        }>
            <button
                class="btn publication-more"
                type="button"
                aria-expanded=move || publications_open.get().to_string()
                aria-controls="publication-chips"
                on:click=move |_| publications_open.update(|open| *open = !*open)
            >
                {move || {
                    if publications_open.get() {
                        "Show fewer publications".to_string()
                    } else {
                        format!("Show all publications ({} more)", publication_view.with(|page| page.more))
                    }
                }}
            </button>
        </Show>
    };

    // One menu for a large facet group. Values of one field combine with OR, as the engine does.
    // The route stays the state: a tick replaces the field's values in the address and the page
    // reads them back without rebuilding, so the panel stays open and the tick keeps focus.
    // Every read of `state` and `counts` is inside a closure below, never in the builder itself.
    let facet_menu = move |group: FacetGroup,
                           spec: MenuSpec,
                           noun: (&'static str, &'static str)| {
        let field = group.field;
        let menu = MenuState::new();
        let options: Vec<MultiOption> = group
            .values
            .into_iter()
            .map(|value| MultiOption {
                label: facet_label(field, &value),
                value,
                count: 0,
            })
            .collect();
        let labelled: Vec<(String, String)> = options
            .iter()
            .map(|option| (option.value.clone(), option.label.clone()))
            .collect();
        let chosen = Signal::derive(move || {
            state.with(|s| {
                s.facets
                    .iter()
                    .filter(|(name, _)| name == field)
                    .map(|(_, value)| value.clone())
                    .collect::<Vec<_>>()
            })
        });
        let button_text = Signal::derive(move || {
            let names: Vec<String> = chosen.with(|values| {
                values
                    .iter()
                    .map(|value| {
                        labelled
                            .iter()
                            .find(|(known, _)| known.eq_ignore_ascii_case(value))
                            .map_or_else(|| facet_label(field, value), |(_, label)| label.clone())
                    })
                    .collect()
            });
            Some(multi_trigger_text(&spec, &names))
        });
        let narrowed = Signal::derive(move || chosen.with(|values| !values.is_empty()));
        // `All` keeps the typed text and every other field's choices.
        let all_href = Signal::derive(move || {
            let mut next = state.get();
            next.q = text.get();
            next.facets = set_field_values(&next.facets, field, &[]);
            next.route().href()
        });
        let on_change = Callback::new(move |values: Vec<String>| {
            change_filters(&|s| s.facets = set_field_values(&s.facets, field, &values));
        });
        // Without a result yet there is no count to show.
        let count_of = Callback::new(move |value: String| {
            counts.with(|c| c.as_ref().map(|c| c.facet(field, &value) as usize))
        });
        view! {
            <div class="filter-group filter-menu-group">
                <div class="filter-menu">
                    <FilterMenuButton spec state=menu text=button_text narrowed focus=false />
                </div>
                <MultiFilterMenuPanel spec state=menu options chosen all_href count_noun=noun
                    on_change count_of />
            </div>
        }
        .into_any()
    };
    let facet_view = move || {
        option_groups.track();
        let groups = facet_groups.get();
        if groups.is_empty() {
            // Read inside the view, so a kind chosen or cleared later shows or hides the hint
            // without rebuilding the groups.
            return view! {
                <Show when=move || state.with(|s| s.kinds.is_empty())>
                    <p class="hint">"Choose a kind to filter by school, level, CR, and more."</p>
                </Show>
            }
            .into_any();
        }
        groups
            .into_iter()
            .map(|group| {
                if !as_pills(group.values.len())
                    && let Some((spec, mut noun)) = facet_menu_spec(group.field)
                {
                    // Traps and haunts have ratings too, so a rating does not count creatures
                    // alone.
                    let kinds = state.with_untracked(|s| s.kinds.clone());
                    if group.field == "cr"
                        && kinds
                            .iter()
                            .any(|kind| matches!(kind, EntryKind::Trap | EntryKind::Haunt))
                    {
                        noun = match kinds[..] {
                            [kind] => menus::count_noun(kind),
                            _ => ("entry", "entries"),
                        };
                    }
                    return facet_menu(group, spec, noun);
                }
                let field = group.field;
                view! {
                    <fieldset class="filter-group">
                        <legend>{group.label}</legend>
                        <div class="chips">
                            {group.values.into_iter().map(|value| {
                                let label = facet_label(field, &value);
                                let pair = (field.to_string(), value.clone());
                                let pair2 = pair.clone();
                                let checked = Signal::derive(move || state.with(|s| s.facets.contains(&pair)));
                                let name_label = label.clone();
                                let value_for_count = value.clone();
                                // Without a result yet there is no count to show.
                                let n = Signal::derive(move || counts.with(|c| c.as_ref().map(|c| c.facet(field, &value_for_count))));
                                view! {
                                    <label class="chip" class:chip-empty=move || n.get() == Some(0) && !checked.get()>
                                        <input
                                            type="checkbox"
                                            prop:checked=checked
                                            aria-label=move || match n.get() {
                                                Some(n) => chip_name(&name_label, n as usize),
                                                None => name_label.clone(),
                                            }
                                            on:change=move |_| change_filters(&|s| s.facets = toggled(&s.facets, &pair2))
                                        />
                                        <span aria-hidden="true">{label}<small class="chip-count">{move || n.get().map(fmt::count)}</small></span>
                                    </label>
                                }
                                .into_any()
                            }).collect_view()}
                        </div>
                    </fieldset>
                }
                .into_any()
            })
            .collect_view()
            .into_any()
    };

    let lib_for_hits = library.clone();
    let results = move || match phase.get() {
        Phase::Idle => {
            let revision = lib_for_hits.selection_revision().get();
            let state = revisions.get().flatten();
            let total = discovery_for(&lib_for_hits, discovery_cache, revision)
                .entries()
                .filter(|stub| {
                    state
                        .as_ref()
                        .is_none_or(|state| !state.hides(stub.id.as_str()))
                })
                .count();
            view! {
                <div class="empty">
                    <p>{format!("Search {} by name or by any word in the text.", fmt::pluralize(total, "entry", "entries"))}</p>
                    <p class="muted">"Try one of these:"</p>
                    <p class="examples">
                        {STARTERS.into_iter().map(|q| {
                            view! { <a class="jump" href=Route::search(q).href()>{q}</a> }
                        }).collect_view()}
                    </p>
                </div>
            }
            .into_any()
        }
        Phase::LoadingIndex => view! { <p class="empty">"Loading search index…"</p> }.into_any(),
        Phase::Failed(message) => view! {
            <p class="error" role="alert">{message}</p>
            <p><a href=Route::Settings.href()>"Open Settings"</a></p>
        }
        .into_any(),
        Phase::NoLimit(message) => {
            let mut whole = state.get_untracked();
            whole.linked = None;
            view! {
                <div class="empty" data-testid="no-limit">
                    <p>{message}</p>
                    <p><a class="count-action" href=whole.route().href()>"Search without this limit"</a></p>
                </div>
            }
            .into_any()
        }
        Phase::Done {
            hits,
            sections,
            correction,
            named_kinds,
            ..
        } if hits.is_empty() && sections.is_empty() => {
            // Both were set before the phase, by the run that ended with it.
            let hidden = !reveal.get_untracked() && inactive.with_untracked(Option::is_some);
            let current_state = state.get_untracked();
            let filtered = current_state.filter_count() > 0;
            let advice = empty_advice(correction.is_some(), hidden, filtered);
            let did_you_mean = correction.map(|fixed| did_you_mean(&current_state, &fixed));
            let recovery = filtered.then(|| {
                let mut kind_links: Vec<(String, String)> = Vec::new();
                if let Some(c) = counts.get() {
                    let candidates: Vec<(EntryKind, u32)> = EntryKind::ALL
                        .into_iter()
                        .filter(|k| !current_state.kinds.contains(k))
                        .filter_map(|k| {
                            let n = c.kind(k.slug());
                            (n > 0).then_some((k, n))
                        })
                        .collect();
                    for (k, n) in recovery_kinds(&named_kinds, candidates) {
                        let mut next = current_state.clone();
                        next.kinds = vec![k];
                        next.facets = prune_facets(&next.facets, &next.kinds);
                        let label = format!("{} {}", fmt::count(n), kind_name(k));
                        kind_links.push((label, next.route().href()));
                    }
                }
                let mut all_next = current_state.clone();
                all_next.kinds.clear();
                all_next.facets.clear();
                all_next.sources.clear();
                all_next.linked = None;
                let all_href = all_next.route().href();
                view! {
                    <div class="empty-recovery" data-testid="empty-recovery">
                        {kind_links.into_iter().map(|(label, href)| view! {
                            <a class="chip recovery-chip" href=href>{label}</a>
                        }).collect_view()}
                        <a class="chip recovery-chip" href=all_href>"All entries"</a>
                    </div>
                }
            });
            view! {
                <div class="empty">
                    <p>"No entries match."</p>
                    {did_you_mean}
                    {recovery}
                    <p class="muted">{advice}</p>
                </div>
            }
            .into_any()
        }
        Phase::Done {
            hits,
            groups,
            sections,
            section_total,
            correction,
            ..
        } => {
            let did_you_mean = correction.map(|fixed| did_you_mean(&state.get_untracked(), &fixed));
            let full = hits.len() < groups;
            let all_relations = addon_labels.with(|state| state.clone().flatten());
            let all_groups = option_groups.with(|state| state.clone().flatten());
            let addon_of = |hit: &Hit| -> Option<RelationLabel> {
                let id = EntryId::parse(hit.id.clone()).ok()?;
                all_relations.as_ref()?.addon_label(&id)
            };
            let group_of = |hit: &Hit| -> Option<String> {
                let id = EntryId::parse(hit.id.clone()).ok()?;
                crate::class_options::group_of(all_groups.as_ref()?, &id)
                    .map(|group| group.singular.clone())
            };
            let chosen = state.get_untracked().sources;
            let searched = cached_pages
                .with_value(|slot| slot.as_ref().is_some_and(CachedPageResults::has_words));
            let rule_notes = searched.then_some(rule_notes);
            let items = hits
                .iter()
                .map(|result| {
                    if result.variants.is_empty() {
                        let addon = addon_of(&result.hit);
                        let group = group_of(&result.hit);
                        return hit_view(&lib_for_hits, &result.hit, rule_notes, addon, group.as_deref(), &chosen, &result.tags).into_any();
                    }
                    let inactive = inactive_hit(&lib_for_hits, &result.hit);
                    let title = marked(&result.hit.title, &result.hit.title_matches);
                    let count = result.variants.len() + 1;
                    let variants = std::iter::once(&result.hit).chain(&result.variants)
                        .map(|hit| {
                            let addon = addon_of(hit);
                            let group = group_of(hit);
                            hit_view(&lib_for_hits, hit, rule_notes, addon, group.as_deref(), &chosen, &[])
                        }).collect_view();
                    let summary_kind = group_of(&result.hit).unwrap_or_else(|| {
                        EntryKind::from_slug(&result.hit.kind).map_or("", kind_name).to_string()
                    });
                    // `Rule — Cure`: why a title without the typed word is here (#975).
                    let heading = result.heading.as_ref().map(|heading| {
                        let marked = marked(&heading.text, &heading.matches);
                        view! { " — "{marked} }
                    });
                    view! { <li class="hit hit-group" class:inactive-hit=inactive><details class="source-variants">
                        <summary>
                            <span class="hit-text">
                                <span class="hit-title">{title}</span>
                                <span class="hit-meta">{summary_kind}{heading}" · "{fmt::pluralize(count, "publication entry", "publication entries")}{inactive.then_some(" · Inactive")}</span>
                            </span>
                            {icons::chevron_right("disclosure-chevron")}
                        </summary>
                        <ul>{variants}</ul>
                    </details></li> }.into_any()
                })
                .collect_view();
            let section_rows = sections
                .iter()
                .map(|section| {
                    section_hit_view(
                        &lib_for_hits,
                        &section.hit,
                        &section.chapter,
                        &section.anchor,
                    )
                })
                .collect_view();
            let section_shown = sections.len();
            let sections_only = hits.is_empty();
            let list_caption = (section_total > section_shown).then(|| {
                view! {
                    <p class="muted section-results-note">
                        {format!("Top {} of {} book sections. Refine the search to see the rest.", fmt::count(section_shown), fmt::count(section_total))}
                    </p>
                }
            });
            // Entries come first, so the sections fold into one row that names their count. A
            // query that matches only sections has nothing below the row to protect: show them.
            let section_block = (!sections.is_empty()).then(|| {
                if sections_only {
                    return view! {
                        <section class="book-sections" aria-labelledby="book-sections-head" data-testid="book-sections">
                            <h2 id="book-sections-head" class="section-heading">
                                "Book sections · "
                                <span class="section-fold-count">{fmt::pluralize(section_total, "match", "matches")}</span>
                            </h2>
                            {list_caption}
                            <ol class="section-results">{section_rows}</ol>
                        </section>
                    }
                    .into_any();
                }
                let on_toggle = move |event: leptos::ev::Event| {
                    let open = event_target::<web_sys::HtmlDetailsElement>(&event).open();
                    // The route sets the attribute too; only the reader's own toggle changes it.
                    if open != sections_open.get_untracked() {
                        let mut next = state.get_untracked().route();
                        if let Route::Search { sections, .. } = &mut next {
                            *sections = open;
                        }
                        replace(&next);
                    }
                };
                view! {
                    <section class="book-sections" aria-label="Book sections" data-testid="book-sections">
                        <details class="section-fold" prop:open=move || sections_open.get() on:toggle=on_toggle>
                            <summary class="section-fold-summary">
                                <span class="section-fold-text">
                                    <span class="section-fold-label">"Book sections"</span>
                                    " · "
                                    <span class="section-fold-count">{fmt::pluralize(section_total, "match", "matches")}</span>
                                </span>
                                {icons::chevron_right("disclosure-chevron")}
                            </summary>
                            {list_caption}
                            <ol class="section-results">{section_rows}</ol>
                        </details>
                    </section>
                }
                .into_any()
            });
            let on_results_keydown = move |ev: leptos::ev::KeyboardEvent| {
                let key = ev.key();
                if key != "ArrowDown" && key != "ArrowUp" {
                    return;
                }
                let Some(doc) = web_sys::window().and_then(|w| w.document()) else {
                    return;
                };
                let Ok(links) = doc.query_selector_all(".results .hit-link") else {
                    return;
                };
                let len = links.length();
                if len == 0 {
                    return;
                }
                let active = doc.active_element();
                let mut current = None;
                for i in 0..len {
                    if let Some(node) = links.item(i)
                        && active
                            .as_ref()
                            .is_some_and(|a| node.is_same_node(Some(a.as_ref())))
                    {
                        current = Some(i);
                        break;
                    }
                }
                let next_idx = match (key.as_str(), current) {
                    ("ArrowDown", None) => Some(0),
                    ("ArrowDown", Some(i)) if i + 1 < len => Some(i + 1),
                    ("ArrowUp", Some(0)) => {
                        ev.prevent_default();
                        if let Some(input) = input_ref.get_untracked() {
                            let _ = input.focus();
                        }
                        return;
                    }
                    ("ArrowUp", Some(i)) => Some(i - 1),
                    _ => None,
                };
                if let Some(idx) = next_idx
                    && let Some(node) = links.item(idx)
                    && let Ok(el) = node.dyn_into::<web_sys::HtmlElement>()
                {
                    ev.prevent_default();
                    let _ = el.focus();
                }
            };
            view! {
                {did_you_mean}
                {section_block}
                <ol class="results" on:keydown=on_results_keydown>{items}</ol>
                {full.then(|| view! {
                    <p><button class="btn" type="button" on:click=move |_| {
                        pages.update(|p| *p += 1);
                        route::keep_shown(pages.get_untracked() as u32);
                    }>
                        "Show more results"
                    </button></p>
                })}
            }
            .into_any()
        }
    };

    // The scope the results are limited to, if exactly one kind is: the count line names it.
    let page_scope = {
        let library = library.clone();
        Memo::new(move |_| {
            // A group's label comes from `option-groups.json`; the scope names it once it has
            // loaded.
            option_groups.track();
            state.with(|s| search_scope(&library, s))
        })
    };
    // The chosen publications that no scope names. They stay on after a new query and after "All
    // entries", so the page names them outside the closed Filters panel too (#974).
    let chosen_books = {
        let library = library.clone();
        Memo::new(move |_| state.with(|s| books_outside_scope(&library, s)))
    };
    // The label of the limit. The title of an entry under its own id is known at once; a legacy id
    // waits for the search to resolve it.
    let limit_label = {
        let library = library.clone();
        Memo::new(move |_| {
            let wanted = state.with(|s| s.linked.clone())?;
            let known = EntryId::parse(wanted.id.clone())
                .ok()
                .and_then(|id| library.stub(&id).map(|stub| stub.title.clone()));
            let title = known.map(Some).or_else(|| {
                limit_title.with(|found| {
                    let (linked, title) = found.as_ref()?;
                    (*linked == wanted).then(|| title.clone())
                })
            })?;
            Some(
                wanted
                    .way
                    .label(title.as_deref().unwrap_or("a missing entry")),
            )
        })
    };
    let count_text = move || match phase.get() {
        Phase::LoadingIndex => "Loading search index…".to_string(),
        Phase::NoLimit(_) => "No results".to_string(),
        Phase::Done {
            hits,
            active_shown,
            groups,
            section_total,
            ..
        } => {
            let n = groups;
            let limit = hits.len();
            let text = match (n, n > limit) {
                (0, _) if section_total > 0 => "No entry results".to_string(),
                (0, _) => "No results".to_string(),
                (1, _) => "1 result".to_string(),
                (_, true) => {
                    let label = if active_shown > 0 && active_shown < limit {
                        "Showing"
                    } else {
                        "Top"
                    };
                    format!("{label} {} of {} results", fmt::count(limit), fmt::count(n))
                }
                _ => format!("{} results", fmt::count(n)),
            };
            let text = match page_scope.get() {
                Some(scope) => scope.results_line(&text),
                None => match chosen_books.get().as_slice() {
                    [] => text,
                    [(_, title)] => format!("{text} in {title}"),
                    books => format!("{text} in {} publications", fmt::count(books.len())),
                },
            };
            if n > limit {
                format!("{text} · more below")
            } else {
                text
            }
        }
        _ => String::new(),
    };
    // A facet narrows the scope below its kind: `Show all feats` widens it back to the kind and
    // keeps the text. A scope of the kind alone has nothing to widen; "All entries" does that.
    let show_all = move || {
        page_scope
            .get()
            .filter(|scope| !scope.facets.is_empty())
            .map(|scope| {
                view! {
                    <span aria-hidden="true">" · "</span>
                    <button type="button" class="count-action"
                        on:click=move |_| {
                            change_filters(&|s| {
                                s.facets.clear();
                                s.sources.clear();
                            });
                            // The action goes away with the filter (#983).
                            focus_search_element(".result-count");
                        }>
                        {scope.show_all_label()}
                    </button>
                }
            })
    };

    // A link that names a book the library does not hold (an old or mistyped `source=`) matches
    // nothing. Say so in plain words, and give the one action that fixes it: drop the book.
    let missing_library = library.clone();
    let missing_book_hint = move || {
        let known = missing_library.clone();
        let missing = state.with(|s| s.sources.iter().any(|id| known.source(id).is_none()));
        missing.then(move || {
            view! {
                <p class="inactive-books-hint" role="status" data-testid="missing-book-hint">
                    <span>{MISSING_BOOK_LINE}</span>
                    <button class="count-action" type="button"
                        aria-label="Remove the missing book from this search"
                        on:click=move |_| {
                            change_filters(&|s| {
                                s.sources.retain(|id| known.source(id).is_some());
                            });
                            // The hint goes away with the book (#983).
                            focus_search_element(".result-count");
                        }>
                        "Remove it"
                    </button>
                </p>
            }
        })
    };

    let inactive_hint = move || {
        let hidden = inactive.get();
        (hidden.is_some() || reveal.get()).then(|| {
            let hint = hidden.map_or_else(
                || "No matches in inactive books.".to_owned(),
                |hidden| hidden.line(),
            );
            view! {
                <p class="inactive-books-hint" role="status">
                    <span>{hint}</span>
                    <button class="count-action" type="button"
                        aria-expanded=move || reveal.get().to_string()
                        aria-label=move || if reveal.get() { "Hide inactive matches" } else { "Show inactive matches" }
                        on:click=move |_| reveal.update(|show| *show = !*show)>
                        {move || if reveal.get() { "Hide" } else { "Show" }}
                    </button>
                    <button class="count-action" type="button"
                        hidden=move || !phase.with(|p| matches!(p,
                            Phase::Done { hits, active_shown, .. } if *active_shown > 0 && *active_shown < hits.len()
                        ))
                        on:click=move |_| focus_search_element(".results .inactive-hit :is(a,summary)")>
                        "Jump to inactive matches"
                    </button>
                </p>
            }
        })
    };

    // Removing the scope searches everything again. Focus moves to "All entries", which now
    // reads as pressed; the field is left alone so a phone's keyboard does not rise.
    let remove_scope = move |()| {
        change_filters(&|s| {
            s.kinds.clear();
            s.facets.clear();
            s.sources.clear();
        });
        focus_search_element("#scope-all");
    };
    let clear_filters = move |_| {
        change_filters(&|s| {
            s.linked = None;
            s.kinds.clear();
            s.sources.clear();
            s.facets.clear();
        });
        // The button goes away with the filters (#983).
        focus_search_element("#filters-panel");
    };

    // Below 56rem the filter panel opens in the page flow under the scope row. Opening moves
    // focus into it; Escape closes it and returns focus to the button. From 56rem the panel is
    // the sidebar and the button is hidden, so neither runs there.
    // The scope row scrolls sideways. A kind chosen elsewhere (a link, the panel, Back) can sit
    // out of sight, so the pressed choice is brought into view after each change of kinds.
    crate::views::util::effect(move || {
        state.with(|s| s.kinds.clone());
        spawn_local(async move {
            js::sleep(0).await;
            // A screen that was left meanwhile has disposed its signals: touch no page node.
            if filters_open.try_get_untracked().is_some() {
                reveal_pressed_scope();
            }
        });
    });
    let submit_library = library.clone();
    let scope_library = library.clone();
    let filters_button = NodeRef::<leptos::html::Button>::new();
    let filters_panel = NodeRef::<leptos::html::Div>::new();
    let toggle_filters = move |_| {
        let opening = !filters_open.get_untracked();
        filters_open.set(opening);
        if opening {
            spawn_local(async move {
                // The panel is displayed after the class change; focus needs a shown element.
                js::sleep(0).await;
                // Skip when the reader left the screen before the frame (the owner is disposed).
                if filters_open.try_get_untracked() == Some(true)
                    && let Some(panel) = filters_panel.get_untracked()
                {
                    let _ = panel.focus();
                }
            });
        }
    };
    let close_filters_on_escape = move |ev: web_sys::KeyboardEvent| {
        // A filter menu inside the panel takes the first Escape: it closes itself and marks the
        // event handled. The next one closes the panel.
        if ev.default_prevented() {
            return;
        }
        if ev.key() == "Escape" && filters_open.get_untracked() {
            ev.prevent_default();
            filters_open.set(false);
            // After a resize to 56rem or wider the button is hidden and the panel is the
            // sidebar: the state closes either way, but focus stays where it is, because a
            // hidden button cannot take it (it would fall to <body>).
            if let Some(button) = filters_button.get_untracked()
                && button.offset_parent().is_some()
            {
                let _ = button.focus();
            }
        }
    };

    view! {
        <div class="search-page">
            <h1 class="sr-only">"Search"</h1>
            <form class="search-form" role="search" on:submit=move |ev| {
                ev.prevent_default();
                typing_gen.update_untracked(|g| *g += 1);
                flush();
                let submitted = text.get_untracked();
                // A search in a scope is remembered with it: the same words mean another list. A
                // search among the references of an entry is left out, because a scope cannot hold
                // it and a later library may lack the entry.
                if state.with_untracked(|s| s.linked.is_none()) {
                    let scope = state.with_untracked(|s| search_scope(&submit_library, s));
                    spawn_local(async move {
                        crate::views::recent_searches::record(&submitted, scope).await;
                    });
                }
                if !pointer_is_fine() {
                    if let Some(input) = input_ref.get() {
                        let _ = input.blur();
                    }
                } else {
                    // Enter ends the typing: the filters sit before the results in the page, so
                    // the next Tab would cross every filter control. Put the focus on the count
                    // instead; the first result is the next Tab stop. Typing never moves focus.
                    focus_search_element(".result-count");
                }
            }>
                <label class="sr-only" for="search-input">"Search the rules"</label>
                <div class="search-field">
                    {icons::search_field()}
                    <input
                        id="search-input"
                        node_ref=input_ref
                        type="search"
                        placeholder=move || state.with(SearchState::placeholder)
                        autocomplete="off"
                        autocapitalize="off"
                        spellcheck="false"
                        enterkeyhint="search"
                        prop:value=move || text.get()
                        on:input=move |ev| { text.set(event_target_value(&ev)); schedule(); }
                        on:keydown=move |ev| {
                            // A browser clears a search field on Escape, and with it the results
                            // and the address. "Clear search" does that on request (#974).
                            if ev.key() == "Escape" && !ev.is_composing() {
                                ev.prevent_default();
                            }
                            if ev.key() == "ArrowDown"
                                && let Some(doc) = web_sys::window().and_then(|w| w.document())
                                && let Ok(Some(first)) = doc.query_selector(".results .hit-link")
                                && let Ok(el) = first.dyn_into::<web_sys::HtmlElement>()
                            {
                                ev.prevent_default();
                                let _ = el.focus();
                            }
                        }
                    />
                    <Show when=move || text.with(|text| !text.is_empty())>
                        <button class="search-clear" type="button" aria-label="Clear search"
                            on:click=move |_| {
                                text.set(String::new());
                                typing_gen.update_untracked(|g| *g += 1);
                                flush();
                                if let Some(input) = input_ref.get() {
                                    let _ = input.focus();
                                }
                            }>
                            {icons::close()}
                        </button>
                    </Show>
                </div>
            </form>
            // What the search is limited to, one pill for each limit, and one tap removes it: the entry
            // whose references are listed, then the scope that Quick search applied or that a kind
            // choice made, or each chosen publication that no scope names.
            {move || {
                option_groups.track();
                let linked = limit_label.get();
                let scope = state.with(|s| search_scope(&scope_library, s));
                let books = chosen_books.get();
                if linked.is_none() && scope.is_none() && books.is_empty() {
                    return None;
                }
                // The label of the entry's limit says itself what the page lists.
                let lead = linked.is_none().then(|| view! {
                    <span class="quick-search-scope-label">"Searching in"</span>
                });
                Some(view! {
                    <div class="search-scope" role="group" aria-label="Search scope">
                        {lead}
                        {linked.map(|label| {
                            let name = format!("Remove limit: {label}");
                            view! {
                                <FilterPill label name on_remove=Callback::new(move |()| {
                                    change_filters(&|s| s.linked = None);
                                    focus_search_element("#scope-all");
                                }) />
                            }
                        })}
                        {scope.map(|scope| view! {
                            <ScopePill scope on_remove=Callback::new(remove_scope) />
                        })}
                        {books.into_iter().map(|(id, title)| {
                            let name = format!("Remove filter: {title}");
                            view! {
                                <FilterPill label=title name on_remove=Callback::new(move |()| {
                                    change_filters(&|s| s.sources.retain(|chosen| *chosen != id));
                                    focus_search_element("#scope-all");
                                }) />
                            }
                        }).collect_view()}
                    </div>
                })
            }}
            // One compact row: the quick kinds scroll sideways, the Filters button stays at the end.
            // From 56rem the sidebar is always open and the button is hidden.
            <div class="search-controls">
                <div
                    class="search-scopes"
                    role="group"
                    aria-label="Quick search categories"
                    on:focusin=reveal_focused_scope
                >
                    {quick_scopes}
                </div>
                <button
                    class="filters-toggle"
                    type="button"
                    node_ref=filters_button
                    class:filters-active=move || state.with(|s| s.filter_count() > 0)
                    aria-expanded=move || filters_open.get().to_string()
                    aria-controls="filters-panel"
                    on:click=toggle_filters
                    on:keydown=close_filters_on_escape
                >
                    {move || {
                        let n = state.with(|s| s.filter_count());
                        if n == 0 { "Filters".to_string() } else { format!("Filters · {}", fmt::count(n)) }
                    }}
                    {icons::chevron_down("filters-toggle-icon")}
                </button>
            </div>
            <div class="search-layout">
                <aside class="filters" aria-label="Filters">
                    <div id="filters-panel" class="filters-panel" class:open=move || filters_open.get()
                        node_ref=filters_panel role="group" aria-label="Filter results" tabindex="-1"
                        on:keydown=close_filters_on_escape>
                        {kind_menu}
                        <fieldset class="filter-group">
                            <legend>"Publication"</legend>
                            {publication_tools}
                        </fieldset>
                        {facet_view}
                        <Show when=move || state.with(|s| s.filter_count() > 0)>
                            <button class="btn" type="button" on:click=clear_filters>"Clear filters"</button>
                        </Show>
                    </div>
                </aside>
                <section
                    class="results-region"
                    aria-label="Results"
                    data-search-ms=move || search_ms.get().map(|ms| format!("{ms:.2}"))
                    data-index-ms=move || index_ms.get().map(|ms| format!("{ms:.1}"))
                    data-query=move || state.with(|s| s.q.clone())
                >
                    <div class="results-status">
                        <p class="result-count" role="status" aria-live="polite" tabindex="-1">
                            <span>{count_text}</span>
                            {show_all}
                        </p>
                        {missing_book_hint}
                        {inactive_hint}
                    </div>
                    {results}
                </section>
            </div>
        </div>
    }
}

/// Loads the index once. With `show`, flags the loading state while waiting. `alive` is checked
/// after each wait, so a task whose screen was disposed stops before it touches a signal.
async fn ensure_index(
    library: &crate::library::Library,
    index: RwSignal<Option<Rc<SearchIndex>>, LocalStorage>,
    index_ms: RwSignal<Option<f64>>,
    phase: RwSignal<Phase>,
    show: bool,
    alive: impl Fn() -> bool,
) -> Option<Rc<SearchIndex>> {
    // A run that starts after the reader left the screen finds the signal disposed. Reading a
    // disposed signal panics, and a panic in a task that an effect started can stop the page
    // from following the address bar (#468).
    match index.try_get_untracked() {
        None => return None,
        Some(Some(idx)) => return Some(idx),
        Some(None) => {}
    }
    if show {
        phase.set(Phase::LoadingIndex);
        // Let the browser paint the message before the index decodes on this thread.
        js::sleep(0).await;
        if !alive() {
            return None;
        }
    }
    let started = now();
    let loaded = library.search_index().await;
    if !alive() {
        return None;
    }
    match loaded {
        Ok(idx) => {
            if index_ms.get_untracked().is_none() {
                index_ms.set(Some(now() - started));
            }
            index.set(Some(idx.clone()));
            Some(idx)
        }
        Err(error) => {
            if show {
                phase.set(Phase::Failed(error.to_string()));
            }
            None
        }
    }
}

/// Brings the pressed choice of the scope row into view. It scrolls the row itself, because
/// `scrollIntoView` also moves the page when the row is out of view (#949).
fn reveal_pressed_scope() {
    let Some(choice) = web_sys::window()
        .and_then(|window| window.document())
        .and_then(|document| {
            document
                .query_selector(".search-scopes .scope-choice[aria-pressed=\"true\"]")
                .ok()
                .flatten()
        })
        .and_then(|element| element.dyn_into::<web_sys::HtmlElement>().ok())
    else {
        return;
    };
    let Some(row) = choice
        .parent_element()
        .and_then(|element| element.dyn_into::<web_sys::HtmlElement>().ok())
    else {
        return;
    };
    // Room for the focus ring, as the padding of the row.
    let left = choice.offset_left() - row.offset_left() - 3;
    let past = left + choice.offset_width() + 6 - row.client_width();
    row.set_scroll_left(row.scroll_left().max(past).min(left));
}

/// A pill reached by keyboard can sit under the Filters button or past the row's edge, where only
/// its focus ring's edge shows. Scroll the row the least that shows all of it (#12).
fn reveal_focused_scope(event: web_sys::FocusEvent) {
    if let Some(element) = event
        .target()
        .and_then(|target| target.dyn_into::<web_sys::Element>().ok())
    {
        let options = web_sys::ScrollIntoViewOptions::new();
        options.set_block(web_sys::ScrollLogicalPosition::Nearest);
        options.set_inline(web_sys::ScrollLogicalPosition::Nearest);
        element.scroll_into_view_with_scroll_into_view_options(&options);
    }
}

/// Scrolls the page back to the start of the results when it is above the view. A start that is in
/// view, or below it as on a phone with the filters open, stays where it is.
fn results_to_start() {
    let Some(window) = web_sys::window() else {
        return;
    };
    let height = window.inner_height().ok().and_then(|h| h.as_f64());
    let Some(status) = window
        .document()
        .and_then(|document| document.query_selector(".results-status").ok().flatten())
    else {
        return;
    };
    if status.get_bounding_client_rect().top() < height.unwrap_or(0.0) / 2.0 {
        scroll_nearest(&status);
    }
}

/// The control that an event came from, when it has the focus.
fn focused_target(event: &web_sys::Event) -> Option<web_sys::HtmlElement> {
    let target = event_target::<web_sys::HtmlElement>(event);
    let active = web_sys::window()?.document()?.active_element()?;
    let same = active.is_same_node(Some(target.as_ref()));
    same.then_some(target)
}

/// Gives the focus back to `input` when nothing else has taken it. The place of a keyboard reader
/// stays in view; a mouse reader's list does not move.
fn keep_focus(input: &web_sys::HtmlElement) {
    let lost = web_sys::window()
        .and_then(|window| window.document())
        .and_then(|document| document.active_element())
        .is_none_or(|active| active.tag_name() == "BODY");
    if !lost || !input.is_connected() {
        return;
    }
    let options = web_sys::FocusOptions::new();
    options.set_prevent_scroll(true);
    let _ = input.focus_with_options(&options);
    if input.matches(":focus-visible").unwrap_or(false) {
        scroll_nearest(input);
    }
}

fn focus_search_element(selector: &str) {
    if let Some(target) = web_sys::window()
        .and_then(|window| window.document())
        .and_then(|document| document.query_selector(selector).ok().flatten())
        .and_then(|element| element.dyn_into::<web_sys::HtmlElement>().ok())
    {
        let _ = target.focus();
    }
}

/// One book-section row: its title, the book, and the chapter page at the row's anchor.
fn section_hit_view(
    library: &crate::library::Library,
    hit: &Hit,
    chapter: &str,
    anchor: &str,
) -> impl IntoView + use<> {
    let href = Route::BookChapter {
        source: hit.source.clone(),
        chapter: chapter.to_string(),
        anchor: (!anchor.is_empty()).then(|| anchor.to_string()),
    }
    .href();
    let book = library
        .source(&hit.source)
        .map_or_else(|| hit.source.clone(), |source| source.title.clone());
    let title = marked(&hit.title, &hit.title_matches);
    view! {
        <li class="hit hit-section">
            <a class="section-hit-link" href=href>
                <span class="hit-title">{title}</span>
                <span class="hit-meta">"Book section · "{book}</span>
            </a>
        </li>
    }
}

/// The entry that an affliction or a racial trait belongs to. Many carry one title, such as
/// `Poison (Ex)`, and only their creature tells them apart (#975).
pub fn row_parent(library: &crate::library::Library, id: &EntryId) -> Option<String> {
    let stub = library.stub(id)?;
    if !matches!(stub.kind, EntryKind::Affliction | EntryKind::RacialTrait) {
        return None;
    }
    let parent = library.stub(stub.parent.as_ref()?)?;
    Some(parent.title.clone())
}

fn inactive_hit(library: &crate::library::Library, hit: &Hit) -> bool {
    EntryId::parse(hit.id.clone()).is_ok_and(|id| !library.is_entry_active(&id))
}

fn hit_view(
    library: &crate::library::Library,
    hit: &Hit,
    rule_notes: Option<RwSignal<RuleNotes>>,
    addon: Option<RelationLabel>,
    group: Option<&str>,
    chosen: &[String],
    tags: &[String],
) -> impl IntoView + use<> {
    let entry_id = EntryId::parse(hit.id.clone()).ok();
    // A result that the query matched through a class feature (#540) or a rule heading carries that
    // name in the anchor of its link: the entry page resolves it from the entry it loads. The note on
    // a rule then names the heading that fits the query best.
    let is_rule = hit.kind == EntryKind::Rule.slug();
    let link = {
        let id = entry_id.clone();
        let alias = hit
            .alias
            .clone()
            .filter(|_| is_rule || feature_alias_kind(&hit.kind));
        move |note: Option<&RuleNote>| match &id {
            Some(id) => Route::Entry {
                id: id.clone(),
                anchor: note
                    .and_then(|note| note.anchor.clone())
                    .or_else(|| alias.clone()),
                book: None,
                section: None,
                arch: Default::default(),
            }
            .href(),
            None => Route::Home.href(),
        }
    };
    let rule_notes = rule_notes.filter(|_| is_rule);
    let note_id = hit.id.clone();
    let href = move || match rule_notes {
        Some(notes) => notes.with(|notes| link(note_on(notes, &note_id))),
        None => link(None),
    };
    let kind = EntryKind::from_slug(&hit.kind).map_or("", kind_name);
    // An add-on row names its label where the kind would stand: `Mythic · Mythic Adventures`.
    // A class option names its group: `Arcane discovery · Ultimate Magic`. An affliction names its
    // creature after the kind: `Affliction · Pit Fiend · Pathfinder Unchained`.
    let parent = entry_id.as_ref().and_then(|id| row_parent(library, id));
    let row_kind = match (addon, group) {
        (Some(label), _) => addon_name(label).to_string(),
        (None, Some(group)) => group.to_string(),
        (None, None) => match parent {
            Some(parent) => format!("{kind} · {parent}"),
            None => kind.to_string(),
        },
    };
    // The row names the book that revised it, else the book the reader filtered by, else one
    // member book: the first while it is active, else the best active one (`Library::row_book`).
    // The entry header applies the same rule to the full `source_ids`.
    let source_id = match entry_id.as_ref().and_then(|id| library.stub(id)) {
        Some(stub) => crate::membership::listed_book(
            crate::membership::revision_source(stub, &hit.source),
            stub,
            chosen,
            || library.row_book(stub),
        ),
        None => Some(hit.source.as_str()),
    };
    let book = source_id.map(|id| {
        library
            .source(id)
            .map_or(id, |source| source.title.as_str())
    });
    let meta = kind_and_book(&row_kind, book);
    let title = marked(&hit.title, &hit.title_matches);
    let stored = hit.snippet.clone();
    let note_id = hit.id.clone();
    let snippet = move || {
        let noted = rule_notes.and_then(|notes| {
            notes.with(|notes| note_on(notes, &note_id).and_then(|note| note.excerpt.clone()))
        });
        let shown = noted.unwrap_or_else(|| stored.clone());
        marked(&shown.text, &shown.matches)
    };
    // The row has its full height from the start, so that a late excerpt moves no row under a finger.
    let awaited = rule_notes.is_some() && awaits_excerpt(hit);
    let snippet_class = match awaited {
        true => "hit-snippet hit-snippet-awaited",
        false => "hit-snippet",
    };
    let has_snippet = awaited || !hit.snippet.text.is_empty();
    // The excerpt is the link's description, not its name: the name stays the title and the
    // `Kind · Book` line. The hidden copy in the row is what sighted readers see.
    let snippet_id = has_snippet.then(|| format!("hit-snippet-{}", hit.id));
    let described_by = snippet_id.clone();
    let inactive = inactive_hit(library, hit);
    let has_tags = !tags.is_empty();
    let tags_view = tags
        .iter()
        .map(|t| view! { <span class="hit-tag">{t.clone()}</span> })
        .collect_view();
    view! {
        <li class="hit" class:inactive-hit=inactive>
            <a class="hit-link" id=format!("hit-{}", hit.id) href=href aria-describedby=described_by>
                <span class="hit-title">{title}</span>
                <span class="hit-meta">{meta}{inactive.then_some(" · Inactive")}</span>
                {has_tags.then(|| view! {
                    <span class="hit-tags">{tags_view}</span>
                })}
                {has_snippet.then(|| view! {
                    <span class=snippet_class id=snippet_id aria-hidden="true">{snippet}</span>
                })}
            </a>
        </li>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn highlight_splits_on_ranges() {
        let text = "Fire the fireball";
        let segs = highlight_segments(text, &[(0, 4), (9, 13)]);
        assert_eq!(
            segs,
            vec![(0, 4, true), (4, 9, false), (9, 13, true), (13, 17, false)]
        );
        let joined: String = segs.iter().map(|&(a, b, _)| &text[a..b]).collect();
        assert_eq!(joined, text);
    }

    #[test]
    fn highlight_ignores_bad_ranges_and_merges_overlaps() {
        let text = "héllo wörld";
        // (1,2) splits the two-byte é; (50,60) is out of bounds; (3,3) is empty.
        let segs = highlight_segments(text, &[(1, 2), (50, 60), (3, 3), (0, 3), (3, 6)]);
        assert_eq!(segs[0], (0, 6, true));
        assert_eq!(highlight_segments("", &[(0, 1)]), vec![]);
        assert_eq!(highlight_segments("abc", &[]), vec![(0, 3, false)]);
    }

    #[test]
    fn facets_follow_the_selected_kinds() {
        assert!(facet_fields_for(&[]).is_empty());
        let spell = facet_fields_for(&[EntryKind::Spell]);
        assert_eq!(
            spell.iter().map(|f| f.0).collect::<Vec<_>>(),
            ["school", "class", "spell_level"]
        );
        let both = facet_fields_for(&[EntryKind::Spell, EntryKind::Feat, EntryKind::Spell]);
        assert_eq!(both.len(), 4);
        let facets = vec![
            ("school".to_string(), "evocation".to_string()),
            ("cr".to_string(), "5".to_string()),
        ];
        assert_eq!(
            prune_facets(&facets, &[EntryKind::Spell]),
            vec![("school".to_string(), "evocation".to_string())]
        );
        assert!(prune_facets(&facets, &[]).is_empty());
    }

    #[test]
    fn new_kinds_offer_their_facets() {
        for (kind, field) in [
            (EntryKind::Race, "race_group"),
            (EntryKind::Trait, "trait_category"),
            (EntryKind::Archetype, "archetype_class"),
            (EntryKind::ClassOption, "group"),
            (EntryKind::RacialTrait, "racial_trait_race"),
            (EntryKind::Affliction, "affliction_type"),
        ] {
            assert_eq!(facet_fields_for(&[kind])[0].0, field);
        }
    }

    #[test]
    fn a_list_page_keeps_the_facets_its_kind_offers_one_value_per_field() {
        let facet = |f: &str, v: &str| (f.to_string(), v.to_string());
        let url = [
            facet("feat_type", "Combat"),
            facet("school", "evocation"),
            facet("feat_type", "General"),
        ];
        assert_eq!(
            list_facets(&url, EntryKind::Feat),
            [facet("feat_type", "Combat")]
        );
        assert_eq!(
            list_facets(&url, EntryKind::Spell),
            [facet("school", "evocation")]
        );
        assert!(list_facets(&url, EntryKind::Trap).is_empty());
        // A class option's group and a racial trait's race are index facets like the others.
        let group = [facet("group", "rage-power")];
        assert_eq!(list_facets(&group, EntryKind::ClassOption), group);
        assert!(list_facets(&group, EntryKind::Feat).is_empty());
        let race = [facet("racial_trait_race", "dwarf")];
        assert_eq!(list_facets(&race, EntryKind::RacialTrait), race);
        let poison = [facet("affliction_type", "poison")];
        assert_eq!(list_facets(&poison, EntryKind::Affliction), poison);
        assert!(list_facets(&poison, EntryKind::Rule).is_empty());
        assert_eq!(facet_label("affliction_type", "poison"), "Poison");
    }

    #[test]
    fn a_group_and_a_race_read_by_the_title_the_library_registered() {
        // Before the library has read its data the slug reads as words.
        assert_eq!(facet_label("group", "arcane-discovery"), "Arcane Discovery");
        assert_eq!(facet_label("racial_trait_race", "half-elf"), "Half Elf");
        register_facet_titles(
            "group",
            [(
                "arcane-discovery".to_string(),
                "Arcane discoveries".to_string(),
            )],
        );
        register_facet_titles(
            "racial_trait_race",
            [("half-elf".to_string(), "Half-Elf".to_string())],
        );
        assert_eq!(
            facet_label("group", "arcane-discovery"),
            "Arcane discoveries"
        );
        assert_eq!(facet_label("racial_trait_race", "half-elf"), "Half-Elf");
        // A title belongs to its field.
        assert_eq!(facet_label("cr", "half-elf"), "half-elf");
    }

    #[test]
    fn facet_labels_read_well_and_leave_values_alone() {
        assert_eq!(facet_label("race_group", "monster_race"), "Monster races");
        assert_eq!(facet_label("race_group", "other_race"), "Other races");
        assert_eq!(facet_label("class_type", "npc"), "NPC");
        // Both spellings read the same: the identifier form of the corpus before
        // phynics/cast-iron-data#287, and the lower-case words after it.
        for (value, label) in [
            ("magicalBeast", "Magical Beast"),
            ("magical beast", "Magical Beast"),
            ("monstrousHumanoid", "Monstrous Humanoid"),
            ("monstrous humanoid", "Monstrous Humanoid"),
        ] {
            assert_eq!(facet_label("creature_type", value), label);
        }
        // Every lowercase creature type reads as a title, not as its index value.
        for (value, label) in [
            ("aberration", "Aberration"),
            ("animal", "Animal"),
            ("construct", "Construct"),
            ("dragon", "Dragon"),
            ("fey", "Fey"),
            ("humanoid", "Humanoid"),
            ("ooze", "Ooze"),
            ("outsider", "Outsider"),
            ("plant", "Plant"),
            ("undead", "Undead"),
            ("vermin", "Vermin"),
        ] {
            assert_eq!(facet_label("creature_type", value), label);
        }
        assert_eq!(facet_label("size", "gargantuan"), "Gargantuan");
        assert_eq!(facet_label("class_type", "base"), "Base");
        assert_eq!(facet_label("trait_category", "combat"), "Combat");
        assert_eq!(
            facet_label("archetype_class", "arcane archer"),
            "Arcane Archer"
        );
        assert_eq!(
            facet_label("archetype_class", "knight of the road"),
            "Knight of the Road"
        );
        assert_eq!(
            facet_label("archetype_class", "Knight Of The Road"),
            "Knight of the Road"
        );
        assert_eq!(facet_label("archetype_class", "the road"), "The Road");
        // The index holds the slug of the class (#976).
        assert_eq!(
            facet_label("archetype_class", "unchained-summoner"),
            "Unchained Summoner"
        );
        // Two pages that are no class have archetypes (#1064).
        assert_eq!(facet_label("archetype_class", "familiar"), "Familiar");
        assert_eq!(
            facet_label("archetype_class", "animal-companion"),
            "Animal Companion"
        );
        // Fields that already read well are not touched.
        assert_eq!(facet_label("school", "evocation"), "Evocation");
        assert_eq!(facet_label("cr", "1/2"), "1/2");
        assert_eq!(facet_label("race_group", "unheard_of"), "unheard_of");
        // Spell level 0 reads as the word the rest of the app uses; other values stay numeric.
        assert_eq!(facet_label("spell_level", "0"), "Cantrips");
        assert_eq!(facet_label("spell_level", "5"), "5");
    }

    #[test]
    fn sizes_sort_from_fine_to_colossal() {
        let mut values: Vec<String> = [
            "medium",
            "colossal",
            "tiny",
            "Huge",
            "fine",
            "large",
            "gargantuan",
            "small",
            "diminutive",
        ]
        .map(String::from)
        .to_vec();
        sort_facet_values("size", &mut values);
        assert_eq!(
            values,
            [
                "fine",
                "diminutive",
                "tiny",
                "small",
                "medium",
                "large",
                "Huge",
                "gargantuan",
                "colossal"
            ]
        );
    }

    #[test]
    fn facet_pairs_sort_with_their_counts() {
        let mut pairs: Vec<(String, u32)> =
            vec![("10".into(), 1), ("2".into(), 5), ("1/2".into(), 7)];
        sort_facet_pairs("cr", &mut pairs);
        assert_eq!(pairs[0], ("1/2".to_string(), 7));
        assert_eq!(pairs[2], ("10".to_string(), 1));
    }

    #[test]
    fn challenge_ratings_sort_numerically_from_eighths_to_thirty() {
        // The corpus order is alphabetical (1/2, 1/3, 1/4, 1/6, 1/8, 1, 10, 2), which would
        // put a tenth above a second and every fraction before the whole numbers.
        let mut pairs: Vec<(String, u32)> = [
            "30", "3", "1/8", "20", "1/2", "10", "1/6", "2", "1/4", "1", "1/3", "12",
        ]
        .into_iter()
        .map(|value| (value.to_string(), 1))
        .collect();
        sort_facet_pairs("cr", &mut pairs);
        let order: Vec<&str> = pairs.iter().map(|(value, _)| value.as_str()).collect();
        assert_eq!(
            order,
            [
                "1/8", "1/6", "1/4", "1/3", "1/2", "1", "2", "3", "10", "12", "20", "30"
            ]
        );
    }

    /// Counts for a search state over a small index, as the Search view asks for them.
    fn counts_for(state: &SearchState, active: &[&str]) -> FilterCounts {
        use cast_iron_search::{DocInput, IndexBuilder};
        let doc = |id: &str, title: &str, kind: &str, source: &str, school: &str| DocInput {
            id: id.into(),
            title: title.into(),
            kind: kind.into(),
            source: source.into(),
            section: "S".into(),
            facets: vec![("school".into(), school.into())],
            text: "flame".into(),
            ..DocInput::default()
        };
        let mut builder = IndexBuilder::new();
        for d in [
            doc("spell:a", "Fire Bolt", "spell", "core", "evocation"),
            doc("spell:b", "Fire Wall", "spell", "apg", "evocation"),
            doc("spell:c", "Fire Shield", "spell", "core", "abjuration"),
            doc("feat:a", "Fire Mastery", "feat", "core", "none"),
        ] {
            builder.add(d);
        }
        let index = builder.build();
        index.filter_counts_eligible(&state.q, &state.query(0).filters, |id| active.contains(&id))
    }

    #[test]
    fn counts_of_an_empty_search_are_the_active_book_totals() {
        let all = ["spell:a", "spell:b", "spell:c", "feat:a"];
        let c = counts_for(&SearchState::default(), &all);
        assert_eq!((c.kind("spell"), c.kind("feat")), (3, 1));
        assert_eq!((c.source("core"), c.source("apg")), (3, 1));
        assert_eq!(c.facet("school", "evocation"), 2);
    }

    #[test]
    fn a_kind_filter_leaves_kind_counts_and_narrows_source_and_facet_counts() {
        let all = ["spell:a", "spell:b", "spell:c", "feat:a"];
        let state = SearchState {
            q: "fire".into(),
            kinds: vec![EntryKind::Spell],
            ..SearchState::default()
        };
        let c = counts_for(&state, &all);
        assert_eq!((c.kind("spell"), c.kind("feat")), (3, 1));
        assert_eq!((c.source("core"), c.source("apg")), (2, 1));
        assert_eq!(c.facet("school", "none"), 0);
        assert_eq!(c.total, 3);
    }

    #[test]
    fn a_source_filter_narrows_kind_and_facet_counts() {
        let all = ["spell:a", "spell:b", "spell:c", "feat:a"];
        let state = SearchState {
            q: "fire".into(),
            sources: vec!["apg".into()],
            ..SearchState::default()
        };
        let c = counts_for(&state, &all);
        assert_eq!((c.kind("spell"), c.kind("feat")), (1, 0));
        assert_eq!((c.source("core"), c.source("apg")), (3, 1));
        assert_eq!(c.facet("school", "evocation"), 1);
        assert_eq!(c.facet("school", "abjuration"), 0);
    }

    #[test]
    fn an_active_book_change_changes_the_counts() {
        let state = SearchState {
            q: "fire".into(),
            ..SearchState::default()
        };
        let both = counts_for(&state, &["spell:a", "spell:b", "spell:c", "feat:a"]);
        let core = counts_for(&state, &["spell:a", "spell:c", "feat:a"]);
        assert_eq!((both.kind("spell"), core.kind("spell")), (3, 2));
        assert_eq!((both.source("apg"), core.source("apg")), (1, 0));
        assert_eq!((both.total, core.total), (4, 3));
    }

    #[test]
    fn a_group_of_four_values_or_fewer_stays_pills() {
        assert!(as_pills(1));
        assert!(as_pills(PILL_LIMIT));
        assert!(!as_pills(PILL_LIMIT + 1));
    }

    #[test]
    fn every_facet_field_has_a_menu_that_names_it() {
        for kind in EntryKind::ALL {
            for (field, _) in facet_fields_of(kind) {
                // The four race groups always fit one row of pills.
                if *field == "race_group" {
                    assert!(facet_menu_spec(field).is_none());
                    continue;
                }
                let (spec, (singular, plural)) = facet_menu_spec(field)
                    .unwrap_or_else(|| panic!("{field} of {kind:?} has no menu"));
                assert_eq!(spec.field, *field);
                assert_ne!(singular, plural, "{field}");
                assert!(spec.all_label.starts_with("All "), "{field}");
            }
        }
        assert!(facet_menu_spec("no_such_field").is_none());
        // Kinds chosen together show their menus together: no two buttons read the same.
        let mut groups: Vec<&str> = EntryKind::ALL
            .into_iter()
            .flat_map(facet_fields_of)
            .filter_map(|(field, _)| facet_menu_spec(field))
            .map(|(spec, _)| spec.group)
            .collect();
        groups.sort_unstable();
        let total = groups.len();
        groups.dedup();
        // `class_type` is offered by two kinds and `cr` by three, and each is one field.
        assert_eq!(groups.len(), total - 3, "{groups:?}");
        assert_eq!(
            facet_menu_spec("creature_type").map(|(spec, _)| spec.group),
            Some("Creature type")
        );
        assert_eq!(
            facet_menu_spec("cr").map(|(spec, _)| spec.group),
            Some("CR")
        );
    }

    #[test]
    fn choosing_values_of_a_field_leaves_the_other_fields_alone() {
        let facet = |f: &str, v: &str| (f.to_string(), v.to_string());
        let facets = vec![facet("cr", "10"), facet("size", "large"), facet("cr", "11")];
        let values = ["12".to_string(), "1/2".to_string()];
        assert_eq!(
            set_field_values(&facets, "cr", &values),
            [
                facet("size", "large"),
                facet("cr", "12"),
                facet("cr", "1/2")
            ]
        );
        assert_eq!(
            set_field_values(&facets, "cr", &[]),
            [facet("size", "large")]
        );
        assert_eq!(
            set_field_values(&[], "cr", &values[..1]),
            [facet("cr", "12")]
        );
    }

    #[test]
    fn chip_names_carry_their_counts() {
        assert_eq!(chip_name("Spells", 12), "Spells, 12 entries");
        assert_eq!(chip_name("Feats", 1), "Feats, 1 entry");
        assert_eq!(chip_name("Rules", 0), "Rules, 0 entries");
        assert_eq!(chip_name("Feats", 1324), "Feats, 1,324 entries");
    }

    #[test]
    fn the_hint_counts_all_inactive_hits_and_names_the_most_common_book() {
        let hits = [
            summary("b", "bestiary"),
            summary("c", "bestiary"),
            summary("d", "um"),
        ];
        let hint =
            |hits: &[HitSummary]| inactive_matches(hits, |hit| hit.source.clone(), |_| Tier::Other);
        assert_eq!(hint(&hits), Some(("bestiary".to_string(), 1)));
        assert_eq!(hint(&[]), None);
    }

    #[test]
    fn an_inactive_tie_prefers_the_higher_tier_then_the_source_id() {
        // “core” (Rulebooks) ties “ap” (Adventures); the higher tier wins over the id order.
        let hits = [summary("a", "ap"), summary("b", "core")];
        let tier = |id: &str| match id {
            "core" => Tier::Rulebooks,
            "ap" => Tier::Adventures,
            _ => Tier::Other,
        };
        assert_eq!(
            inactive_matches(&hits, |hit| hit.source.clone(), tier),
            Some(("core".to_string(), 1))
        );
        // In one tier the source id ascending decides.
        let hits = [summary("a", "zeta"), summary("b", "alpha")];
        assert_eq!(
            inactive_matches(&hits, |hit| hit.source.clone(), |_| Tier::Other),
            Some(("alpha".to_string(), 1))
        );
    }

    #[test]
    fn the_hint_says_that_other_books_hold_matches_too() {
        let hidden = |count: usize, others: usize| {
            InactiveMatches {
                count,
                title: "Inner Sea Gods".into(),
                others,
            }
            .line()
        };
        assert_eq!(hidden(1, 0), "1 match in inactive books (Inner Sea Gods).");
        assert_eq!(
            hidden(12, 1),
            "12 matches in inactive books (Inner Sea Gods and 1 other)."
        );
        assert_eq!(
            hidden(1729, 20),
            "1,729 matches in inactive books (Inner Sea Gods and 20 others)."
        );
    }

    #[test]
    fn an_empty_search_with_hidden_matches_does_not_ask_to_check_the_spelling() {
        for filtered in [true, false] {
            assert!(empty_advice(false, false, filtered).starts_with("Check the spelling"));
            for advice in [
                empty_advice(true, false, filtered),
                empty_advice(false, true, filtered),
            ] {
                assert!(!advice.contains("spelling"), "{advice}");
            }
            assert!(empty_advice(true, true, filtered).starts_with("Show the inactive matches"));
        }
    }

    #[test]
    fn an_empty_search_names_a_filter_only_while_one_is_on() {
        for corrected in [true, false] {
            for hidden in [true, false] {
                assert!(empty_advice(corrected, hidden, true).contains("clear a filter"));
                assert!(!empty_advice(corrected, hidden, false).contains("filter"));
            }
        }
    }

    #[test]
    fn a_result_row_says_what_its_number_is() {
        use std::sync::Arc;
        let facets = |level: &str| {
            [
                ("class", "wizard"),
                ("school", "evocation"),
                ("spell_level", level),
            ]
            .map(|(field, value)| (Arc::<str>::from(field), Arc::<str>::from(value)))
        };
        assert_eq!(
            row_facet_tags("spell", &facets("3")),
            ["Evocation", "Level 3"]
        );
        assert_eq!(
            row_facet_tags("spell", &facets("0")),
            ["Evocation", "Cantrip"]
        );
        let creature = [
            ("alignment", "chaotic evil"),
            ("cr", "1/3"),
            ("creature_type", "humanoid"),
        ]
        .map(|(field, value)| (Arc::<str>::from(field), Arc::<str>::from(value)));
        assert_eq!(
            row_facet_tags("creature", &creature),
            ["CR 1/3", "Humanoid"]
        );
        let tags = |kind: &str, facets: &[(&str, &str)]| {
            let facets: Vec<_> = facets
                .iter()
                .map(|&(field, value)| (Arc::<str>::from(field), Arc::<str>::from(value)))
                .collect();
            row_facet_tags(kind, &facets)
        };
        let trap = [
            ("trap_type", "mechanical"),
            ("trap_type", "technological"),
            ("cr", "5"),
        ];
        assert_eq!(tags("trap", &trap), ["CR 5", "Mechanical"]);
        assert_eq!(tags("haunt", &[("cr", "3")]), ["CR 3"]);
        let poison = [("affliction_save", "Will"), ("affliction_type", "poison")];
        assert_eq!(tags("affliction", &poison), ["Poison", "Will save"]);
    }

    #[test]
    fn slots_and_changes_of_the_cr_have_their_own_order_and_words() {
        let sorted = |field: &str, values: &[&str]| -> Vec<String> {
            let mut pairs: Vec<(String, u32)> = values.iter().map(|v| (v.to_string(), 1)).collect();
            sort_facet_pairs(field, &mut pairs);
            pairs.iter().map(|(v, _)| facet_label(field, v)).collect()
        };
        assert_eq!(
            sorted("slot", &["other", "wrists", "belt"]),
            ["Belt", "Wrists", "Other slots"]
        );
        assert_eq!(
            sorted("template_cr", &["Varies", "+3", "+0", "-1", "-2"]),
            ["-2", "-1", "+0", "+3", "Varies"]
        );
        assert_eq!(
            sorted("ability_type", &["Sp", "Su", "Ex"]),
            ["Extraordinary (Ex)", "Supernatural (Su)", "Spell-Like (Sp)"]
        );
        assert_eq!(template_cr_text("+0 or +1"), "CR +0 or +1");
        assert_eq!(template_cr_text("Varies"), "CR varies");
    }

    #[test]
    fn an_older_library_knows_no_trap_rating() {
        use EntryKind::{Creature, Haunt, Trap};
        assert_eq!(newer_facet("cr", &[Trap]), Some("cr"));
        assert_eq!(newer_facet("cr", &[Haunt]), Some("cr"));
        assert_eq!(newer_facet("cr", &[Creature]), None);
        assert_eq!(newer_facet("trap_type", &[]), Some("trap_type"));
        assert_eq!(newer_facet("school", &[]), None);
    }

    #[test]
    fn a_kind_with_an_entry_of_the_typed_name_is_offered_first() {
        use EntryKind::{Archetype, Creature, Feat, Item, Rule};
        let counted = vec![
            (Rule, 21),
            (Feat, 9),
            (Creature, 117),
            (Item, 16),
            (Archetype, 13),
        ];
        assert_eq!(
            recovery_kinds(&[(Feat, 9)], counted.clone()),
            [(Feat, 9), (Creature, 117), (Rule, 21), (Item, 16)]
        );
        assert_eq!(
            recovery_kinds(&[], counted),
            [(Creature, 117), (Rule, 21), (Item, 16), (Archetype, 13)]
        );
    }

    fn summary(id: &str, source: &str) -> HitSummary {
        HitSummary {
            ord: 0,
            id: id.into(),
            title: String::new(),
            kind: "rule".into(),
            source: source.into(),
            score: 0.0,
        }
    }

    fn source(id: &str, title: &str) -> SourceInfo {
        SourceInfo {
            share_slot: None,
            id: id.into(),
            title: title.into(),
            aon: None,
            entry_count: 0,
            copyright: None,
            category: None,
            publication_date: None,
            series_kind: None,
            series: None,
            series_number: None,
            season: None,
            third_party: false,
        }
    }

    fn page_of(
        sources: &[SourceInfo],
        counts: &[(&str, usize)],
        selected: &[&str],
        filter: &str,
        show_all: bool,
    ) -> PublicationPage {
        page_choosing(sources, counts, selected, filter, show_all, &[])
    }

    /// A page where the reader has opened (`true`) or closed (`false`) some tiers.
    fn page_choosing(
        sources: &[SourceInfo],
        counts: &[(&str, usize)],
        selected: &[&str],
        filter: &str,
        show_all: bool,
        choices: &[(Tier, bool)],
    ) -> PublicationPage {
        let selected: Vec<String> = selected.iter().map(|id| (*id).to_string()).collect();
        let choices: BTreeMap<Tier, bool> = choices.iter().copied().collect();
        publication_page(
            sources,
            &selected,
            |id| {
                counts
                    .iter()
                    .find(|(source, _)| *source == id)
                    .map_or(0, |(_, count)| *count)
            },
            filter,
            show_all,
            &choices,
        )
    }

    #[test]
    fn the_adventures_chips_group_by_series_line() {
        use cast_iron_schema::SeriesKind;

        let mut runelords_one = source("runelords-1", "Pathfinder #1: Burnt Offerings");
        runelords_one.category = Some("Adventure Path".into());
        runelords_one.series_kind = Some(SeriesKind::AdventurePath);
        runelords_one.series = Some("Rise of the Runelords".into());
        runelords_one.series_number = Some("1".into());
        let mut runelords_two = source("runelords-2", "Pathfinder #2: The Skinsaw Murders");
        runelords_two.category = Some("Adventure Path".into());
        runelords_two.series_kind = Some(SeriesKind::AdventurePath);
        runelords_two.series = Some("Rise of the Runelords".into());
        runelords_two.series_number = Some("2".into());
        let mut curse = source("curse-1", "Pathfinder #7: Edge of Anarchy");
        curse.category = Some("Adventure Path".into());
        curse.series_kind = Some(SeriesKind::AdventurePath);
        curse.series = Some("Curse of the Crimson Throne".into());
        curse.series_number = Some("1".into());
        let mut module = source("module", "Pathfinder Module: Academy of Secrets");
        module.category = Some("Module".into());
        module.series_kind = Some(SeriesKind::Module);
        let mut society = source(
            "society",
            "Pathfinder Society S03-10 The Immortal Connundrum",
        );
        society.series_kind = Some(SeriesKind::Society);
        society.series_number = Some("3-10".into());
        society.season = Some(3);
        let mut players_guide = source("guide", "Rise of the Runelords Player's Guide");
        players_guide.category = Some("Adventure Path".into());

        let sources = [
            runelords_two,
            society,
            curse,
            players_guide,
            runelords_one,
            module,
        ];
        let counts = [
            ("runelords-1", 1),
            ("runelords-2", 1),
            ("curse-1", 1),
            ("module", 1),
            ("society", 1),
            ("guide", 1),
        ];
        let page = page_choosing(
            &sources,
            &counts,
            &[],
            "",
            false,
            &[(Tier::Adventures, true)],
        );
        let adventures = page.group(Tier::Adventures).expect("an Adventures group");
        let groups: Vec<_> = adventures
            .series
            .iter()
            .map(|group| (group.label.as_str(), group.ids.clone()))
            .collect();
        assert_eq!(
            groups,
            [
                ("Curse of the Crimson Throne", vec!["curse-1".to_string()]),
                (
                    "Rise of the Runelords",
                    vec!["runelords-1".to_string(), "runelords-2".to_string()]
                ),
                ("Modules", vec!["module".to_string()]),
                ("Season 3", vec!["society".to_string()]),
                ("Other", vec!["guide".to_string()]),
            ]
        );
        // Every listed chip appears in exactly one series group.
        let mut grouped: Vec<&str> = adventures
            .series
            .iter()
            .flat_map(|group| group.ids.iter().map(String::as_str))
            .collect();
        grouped.sort_unstable();
        let mut listed: Vec<&str> = adventures.ids.iter().map(String::as_str).collect();
        listed.sort_unstable();
        assert_eq!(grouped, listed);
    }

    #[test]
    fn publications_with_no_matches_are_not_listed() {
        let sources = [
            source("a", "Alpha"),
            source("b", "Beta"),
            source("c", "Gamma"),
        ];
        let page = page_of(&sources, &[("a", 5), ("b", 0), ("c", 2)], &[], "", false);
        assert_eq!(page.ids(), ["a", "c"]);
        assert_eq!(page.with_results, 2);
        assert_eq!(page.shown_with_results, 2);
        assert_eq!(page.more, 0);
    }

    #[test]
    fn the_first_page_keeps_the_twelve_largest_publications() {
        let sources: Vec<SourceInfo> = (0..20)
            .map(|n| source(&format!("s{n:02}"), &format!("Source {n:02}")))
            .collect();
        let counts: Vec<(&str, usize)> = sources
            .iter()
            .enumerate()
            .map(|(n, source)| (source.id.as_str(), n + 1))
            .collect();
        let page = page_of(&sources, &counts, &[], "", false);
        assert_eq!(page.ids().len(), PUBLICATION_TOP);
        assert_eq!(page.ids()[0], "s19");
        assert_eq!(page.ids()[PUBLICATION_TOP - 1], "s08");
        assert_eq!(page.with_results, 20);
        assert_eq!(page.shown_with_results, PUBLICATION_TOP);
        assert_eq!(page.more, 20 - PUBLICATION_TOP);
    }

    #[test]
    fn a_selected_publication_stays_visible_with_no_matches() {
        let sources = [
            source("a", "Alpha"),
            source("b", "Beta"),
            source("c", "Gamma"),
        ];
        let page = page_of(&sources, &[("a", 5), ("b", 0), ("c", 2)], &["b"], "", false);
        assert_eq!(page.ids()[0], "b");
        assert_eq!(page.ids(), ["b", "a", "c"]);
        assert_eq!(page.shown_with_results, 2);
        assert_eq!(page.more, 0);
    }

    #[test]
    fn a_name_filter_shows_every_match_and_no_zero_count_row() {
        let sources = [
            source("core", "Core Rulebook"),
            source("apg", "Advanced Player's Guide"),
            source("bestiary", "Bestiary"),
        ];
        let counts = [("core", 5), ("apg", 3), ("bestiary", 0)];
        let page = page_of(&sources, &counts, &[], "player", false);
        assert_eq!(page.ids(), ["apg"]);
        assert_eq!(page.matches, 1);
        assert_eq!(page.more, 0);
        // A phone types a curly apostrophe; the title prints a straight one (#975).
        for typed in ["player's", "player\u{2019}s", "players guide"] {
            let page = page_of(&sources, &counts, &[], typed, false);
            assert_eq!(page.ids(), ["apg"], "{typed}");
        }
        let none = page_of(&sources, &counts, &[], "bestiary", false);
        assert!(
            none.ids().is_empty(),
            "a zero-count publication stays hidden"
        );
    }

    #[test]
    fn show_all_lists_every_publication_with_results() {
        let sources: Vec<SourceInfo> = (0..20)
            .map(|n| source(&format!("s{n:02}"), &format!("Source {n:02}")))
            .collect();
        let counts: Vec<(&str, usize)> = sources
            .iter()
            .enumerate()
            .map(|(n, source)| (source.id.as_str(), n + 1))
            .collect();
        let page = page_of(&sources, &counts, &[], "", true);
        assert_eq!(page.ids().len(), 20);
        assert_eq!(page.shown_with_results, 20);
        assert_eq!(page.more, 0);
    }

    #[test]
    fn equal_counts_sort_by_title_and_the_selected_set_is_not_repeated() {
        let sources = [
            source("z", "Zebra"),
            source("a", "Alpha"),
            source("b", "Beta"),
        ];
        let counts = [("z", 2), ("a", 2), ("b", 0)];
        let page = page_of(&sources, &counts, &["z"], "", false);
        assert_eq!(page.ids(), ["z", "a"]);
        assert_eq!(page.with_results, 2);
    }

    #[test]
    fn a_pinned_publication_outside_the_name_box_is_not_counted() {
        let sources = [source("a", "Alpha"), source("b", "Beta")];
        let counts = [("a", 5), ("b", 0)];
        let page = page_of(&sources, &counts, &["b"], "alpha", false);
        // Beta stays visible so it can be cleared, but the name box has one match, not zero.
        assert_eq!(page.ids(), ["b", "a"]);
        assert_eq!(page.matches, 1);
        assert_eq!(
            publication_summary_line(&page, "alpha", false, false),
            "Showing the one matching publication with results."
        );
        let none = page_of(&sources, &counts, &["b"], "gamma", false);
        assert_eq!(none.matches, 0);
        assert_eq!(
            publication_summary_line(&none, "gamma", false, false),
            "No publication matches “gamma”."
        );
        assert_eq!(
            publication_summary_line(&none, "gamma", false, true),
            "No publication in your active results matches “gamma”."
        );
    }

    #[test]
    fn the_summary_counts_what_is_visible() {
        let sources: Vec<SourceInfo> = (0..20)
            .map(|n| source(&format!("s{n:02}"), &format!("Source {n:02}")))
            .collect();
        let counts: Vec<(&str, usize)> = sources
            .iter()
            .enumerate()
            .map(|(n, source)| (source.id.as_str(), n + 1))
            .collect();
        let page = page_of(&sources, &counts, &[], "", false);
        assert_eq!(
            publication_summary_line(&page, "", false, false),
            "Showing 12 of 20 publications with results."
        );
        // The wording follows the page it describes: a page with chips left out never says "all".
        let all = page_of(&sources, &counts, &[], "", true);
        assert_eq!(
            publication_summary_line(&all, "", true, false),
            "Showing all 20 publications with results."
        );
    }

    fn in_tier(id: &str, title: &str, category: &str) -> SourceInfo {
        SourceInfo {
            category: Some(category.into()),
            ..source(id, title)
        }
    }

    fn group_ids(page: &PublicationPage, tier: Tier) -> Vec<&str> {
        page.group(tier)
            .map(|group| group.ids.iter().map(String::as_str).collect())
            .unwrap_or_default()
    }

    #[test]
    fn groups_follow_the_tier_order_and_skip_empty_ones() {
        let sources = [
            in_tier("ap", "Adventure", "Adventure Path"),
            in_tier("misc", "Odds and Ends", "Miscellaneous"),
            in_tier("setting", "Setting", "Campaign Setting"),
            in_tier("core", "Core", "RPG"),
            in_tier("pc", "Companion", "Player Companion"),
            source("none", "No category"),
            in_tier("quiet", "Quiet Rulebook", "RPG"),
        ];
        let counts = [
            ("ap", 9),
            ("misc", 1),
            ("setting", 2),
            ("core", 3),
            ("pc", 4),
            ("none", 6),
            ("quiet", 0),
        ];
        let page = page_of(&sources, &counts, &[], "", false);
        let tiers: Vec<Tier> = page.groups.iter().map(|group| group.tier).collect();
        assert_eq!(
            tiers,
            [
                Tier::Rulebooks,
                Tier::PlayerCompanions,
                Tier::CampaignSetting,
                Tier::Adventures,
                Tier::Other
            ]
        );
        // The publication with no category is Other, after Miscellaneous only by count.
        assert_eq!(group_ids(&page, Tier::Other), ["none", "misc"]);
        // Adventures are closed by default and take no budget, but the group is present.
        assert_eq!(page.ids(), ["core", "pc", "setting", "none", "misc"]);
        assert!(group_ids(&page, Tier::Adventures).is_empty());
        assert_eq!(page.group(Tier::Adventures).unwrap().with_results, 1);
        let only_rulebooks = page_of(&sources, &[("core", 3)], &[], "", false);
        assert_eq!(only_rulebooks.groups.len(), 1, "empty groups are absent");
    }

    #[test]
    fn a_marked_book_is_its_own_group_after_every_paizo_tier() {
        let sources = [
            in_tier("core", "Core", "RPG"),
            SourceInfo {
                share_slot: None,
                id: "indie".into(),
                title: "Indie".into(),
                aon: None,
                entry_count: 0,
                copyright: None,
                // The marker wins over a Paizo category.
                category: Some("RPG".into()),
                publication_date: None,
                series_kind: None,
                series: None,
                series_number: None,
                season: None,
                third_party: true,
            },
        ];
        let counts = [("core", 3), ("indie", 2)];
        let page = page_of(&sources, &counts, &[], "", true);
        let tiers: Vec<Tier> = page.groups.iter().map(|group| group.tier).collect();
        assert_eq!(tiers, [Tier::Rulebooks, Tier::ThirdParty]);
        assert_eq!(group_ids(&page, Tier::ThirdParty), ["indie"]);
        assert_eq!(
            page.group(Tier::ThirdParty).unwrap().heading(),
            "Third party (1)"
        );
    }

    #[test]
    fn a_selected_publication_leads_its_own_tier_only() {
        let sources = [
            in_tier("big", "Big Rulebook", "RPG"),
            in_tier("small", "Small Rulebook", "RPG"),
            in_tier("pc", "Companion", "Player Companion"),
        ];
        let counts = [("big", 9), ("small", 1), ("pc", 5)];
        let page = page_of(&sources, &counts, &["small"], "", false);
        assert_eq!(group_ids(&page, Tier::Rulebooks), ["small", "big"]);
        assert_eq!(group_ids(&page, Tier::PlayerCompanions), ["pc"]);
        // A selection at zero is pinned inside its tier, and it does not count as a result.
        let pinned = page_of(&sources, &[("big", 9)], &["pc"], "", false);
        assert_eq!(group_ids(&pinned, Tier::PlayerCompanions), ["pc"]);
        assert_eq!(
            pinned.group(Tier::PlayerCompanions).unwrap().with_results,
            0
        );
        assert_eq!(pinned.shown_with_results, 1);
    }

    fn many(prefix: &str, category: &str, n: usize) -> Vec<SourceInfo> {
        (0..n)
            .map(|i| {
                in_tier(
                    &format!("{prefix}{i:02}"),
                    &format!("{prefix} {i:02}"),
                    category,
                )
            })
            .collect()
    }

    fn ranked_counts(sources: &[SourceInfo], base: usize) -> Vec<(&str, usize)> {
        sources
            .iter()
            .enumerate()
            .map(|(i, source)| (source.id.as_str(), base + i))
            .collect()
    }

    #[test]
    fn the_limit_is_spent_in_group_order_so_a_rulebook_is_never_hidden_for_a_lower_tier() {
        // Fifteen rulebooks with few results and ten companions with many: counts alone
        // would put the companions first.
        let mut sources = many("rb", "RPG", 15);
        sources.extend(many("pc", "Player Companion", 10));
        let mut counts = ranked_counts(&sources[..15], 1);
        counts.extend(ranked_counts(&sources[15..], 500));
        let page = page_of(&sources, &counts, &[], "", false);
        assert_eq!(page.ids().len(), PUBLICATION_TOP);
        assert_eq!(group_ids(&page, Tier::Rulebooks).len(), PUBLICATION_TOP);
        // The companions have no chip, but their group is there to say how many they hold.
        let companions = page.group(Tier::PlayerCompanions).expect("a heading");
        assert!(companions.ids.is_empty());
        assert_eq!(companions.with_results, 10);
        assert!(!companions.open, "a group with no chip starts closed");
        assert_eq!(companions.heading(), "Player Companions (10)");
        assert_eq!(page.more, 25 - PUBLICATION_TOP);
        // The largest rulebooks come first inside the group.
        assert_eq!(group_ids(&page, Tier::Rulebooks)[0], "rb14");
        // With room left over, the next tier fills the rest of the budget.
        let mut few = ranked_counts(&sources[..5], 1);
        few.extend(ranked_counts(&sources[15..], 500));
        let page = page_of(&sources, &few, &[], "", false);
        assert_eq!(group_ids(&page, Tier::Rulebooks).len(), 5);
        assert_eq!(group_ids(&page, Tier::PlayerCompanions).len(), 7);
        assert_eq!(page.more, 3);
        // Open, with seven of ten listed, the heading says so.
        let companions = page.group(Tier::PlayerCompanions).unwrap();
        assert!(companions.open);
        assert_eq!(companions.heading(), "Player Companions (7 of 10)");
    }

    #[test]
    fn adventures_take_no_budget_and_the_tier_after_them_uses_it() {
        let mut sources = many("rb", "RPG", 4);
        sources.extend(many("ap", "Adventure Path", 10));
        sources.extend(many("mod", "Module", 5));
        sources.extend(many("misc", "Miscellaneous", 12));
        let counts = ranked_counts(&sources, 1);
        let page = page_of(&sources, &counts, &[], "", false);
        assert_eq!(group_ids(&page, Tier::Rulebooks).len(), 4);
        // A closed disclosure would hide the chips, so the budget goes to the next tier.
        let adventures = page.group(Tier::Adventures).expect("adventures group");
        assert!(adventures.ids.is_empty());
        assert_eq!(adventures.with_results, 15);
        assert_eq!(adventures.heading(), "Adventures (15)");
        assert_eq!(group_ids(&page, Tier::Other).len(), PUBLICATION_TOP - 4);
        assert_eq!(page.more, 31 - PUBLICATION_TOP);
        // "Show all" lists them and opens the group, so nothing it lists is hidden.
        let all = page_of(&sources, &counts, &[], "", true);
        let adventures = all.group(Tier::Adventures).unwrap();
        assert_eq!(adventures.ids.len(), 15);
        assert!(adventures.open);
        assert_eq!(all.shown_with_results, 31);
        assert_eq!(all.more, 0);
    }

    #[test]
    fn a_selected_publication_is_shown_even_when_it_is_beyond_the_limit() {
        let mut sources = many("rb", "RPG", 15);
        sources.extend(many("pc", "Player Companion", 3));
        let counts = ranked_counts(&sources, 1);
        // pc02 is the largest companion, rb14 the largest rulebook.
        let page = page_of(&sources, &counts, &["pc00"], "", false);
        let rulebooks = group_ids(&page, Tier::Rulebooks);
        // The selection spends one slot of the budget, so eleven rulebooks remain.
        assert_eq!(rulebooks.len(), PUBLICATION_TOP - 1);
        assert_eq!(group_ids(&page, Tier::PlayerCompanions), ["pc00"]);
        assert_eq!(page.ids().len(), PUBLICATION_TOP);
    }

    /// Fifteen rulebooks that spend the whole budget, then companions, a setting and
    /// adventures, none of which gets a chip.
    fn broad_query() -> (Vec<SourceInfo>, Vec<(String, usize)>) {
        let mut sources = many("rb", "RPG", 15);
        sources.extend(many("pc", "Player Companion", 6));
        sources.extend(many("cs", "Campaign Setting", 3));
        sources.extend(many("ap", "Adventure Path", 8));
        sources.extend(many("misc", "Miscellaneous", 2));
        let counts = sources
            .iter()
            .enumerate()
            .map(|(i, source)| (source.id.clone(), i + 1))
            .collect();
        (sources, counts)
    }

    fn broad_page(
        selected: &[&str],
        filter: &str,
        show_all: bool,
        choices: &[(Tier, bool)],
    ) -> PublicationPage {
        let (sources, counts) = broad_query();
        let counts: Vec<(&str, usize)> = counts.iter().map(|(id, n)| (id.as_str(), *n)).collect();
        page_choosing(&sources, &counts, selected, filter, show_all, choices)
    }

    #[test]
    fn a_broad_query_shows_rulebook_chips_and_a_closed_heading_for_every_other_tier() {
        let page = broad_page(&[], "", false, &[]);
        let tiers: Vec<Tier> = page.groups.iter().map(|group| group.tier).collect();
        // This library has no third-party book, so that group is absent.
        assert_eq!(tiers, Tier::ALL[..5].to_vec());
        let headings: Vec<String> = page.groups.iter().map(PublicationGroup::heading).collect();
        assert_eq!(
            headings,
            [
                "Rulebooks (12 of 15)",
                "Player Companions (6)",
                "Campaign Setting (3)",
                "Adventures (8)",
                "Other (2)",
            ]
        );
        assert_eq!(group_ids(&page, Tier::Rulebooks).len(), PUBLICATION_TOP);
        for tier in &Tier::ALL[1..5] {
            let group = page.group(*tier).unwrap();
            assert!(group.ids.is_empty(), "{tier:?} has no chip");
            assert!(!group.open, "{tier:?} starts closed");
        }
        // The rule holds: nothing from a lower tier shows while a Rulebook is hidden.
        assert_eq!(page.ids().len(), PUBLICATION_TOP);
        assert!(page.ids().iter().all(|id| id.starts_with("rb")));
        // The numbers reconcile: shown plus the rest is every publication with results.
        assert_eq!(page.with_results, 34);
        assert_eq!(page.shown_with_results, PUBLICATION_TOP);
        assert_eq!(page.more, 34 - PUBLICATION_TOP);
        let held: usize = page.groups.iter().map(|group| group.with_results).sum();
        assert_eq!(held, page.with_results);
        assert_eq!(
            publication_summary_line(&page, "", false, false),
            "Showing 12 of 34 publications with results."
        );
    }

    #[test]
    fn a_tier_with_no_result_stays_hidden() {
        let (sources, mut counts) = broad_query();
        for (id, n) in &mut counts {
            if id.starts_with("cs") || id.starts_with("misc") {
                *n = 0;
            }
        }
        let counts: Vec<(&str, usize)> = counts.iter().map(|(id, n)| (id.as_str(), *n)).collect();
        let page = page_of(&sources, &counts, &[], "", false);
        let tiers: Vec<Tier> = page.groups.iter().map(|group| group.tier).collect();
        assert_eq!(
            tiers,
            [Tier::Rulebooks, Tier::PlayerCompanions, Tier::Adventures]
        );
    }

    #[test]
    fn opening_a_tier_lists_all_of_its_publications_without_show_all() {
        let page = broad_page(&[], "", false, &[(Tier::PlayerCompanions, true)]);
        let companions = page.group(Tier::PlayerCompanions).unwrap();
        assert!(companions.open);
        assert_eq!(companions.ids.len(), 6);
        assert_eq!(companions.heading(), "Player Companions (6)");
        // The other tiers and the Rulebook budget are untouched.
        assert_eq!(group_ids(&page, Tier::Rulebooks).len(), PUBLICATION_TOP);
        assert!(page.group(Tier::Adventures).unwrap().ids.is_empty());
        assert_eq!(page.shown_with_results, PUBLICATION_TOP + 6);
        assert_eq!(page.more, 34 - PUBLICATION_TOP - 6);
        assert_eq!(
            publication_summary_line(&page, "", false, false),
            "Showing 18 of 34 publications with results."
        );
        // Closing it again hides the chips from the count.
        let closed = broad_page(&[], "", false, &[(Tier::PlayerCompanions, false)]);
        assert_eq!(closed.shown_with_results, PUBLICATION_TOP);
        // Rulebooks have no disclosure: a stored answer does not change them.
        let stale = broad_page(&[], "", false, &[(Tier::Rulebooks, true)]);
        assert_eq!(group_ids(&stale, Tier::Rulebooks).len(), PUBLICATION_TOP);
    }

    #[test]
    fn chips_in_a_closed_disclosure_are_not_counted_as_shown() {
        let sources = [
            in_tier("core", "Core", "RPG"),
            in_tier("pc", "Companion", "Player Companion"),
            in_tier("pc2", "Another", "Player Companion"),
        ];
        let counts = [("core", 3), ("pc", 2), ("pc2", 1)];
        let open = page_of(&sources, &counts, &[], "", false);
        assert_eq!(open.shown_with_results, 3);
        assert_eq!(open.more, 0);
        // The reader closes the companions: their chips stay mounted but are not shown.
        let closed = page_choosing(
            &sources,
            &counts,
            &[],
            "",
            false,
            &[(Tier::PlayerCompanions, false)],
        );
        assert_eq!(group_ids(&closed, Tier::PlayerCompanions).len(), 2);
        assert_eq!(closed.shown_with_results, 1);
        assert_eq!(closed.more, 2);
        assert_eq!(
            closed.group(Tier::PlayerCompanions).unwrap().heading(),
            "Player Companions (2)"
        );
        assert_eq!(
            publication_summary_line(&closed, "", false, false),
            "Showing 1 of 3 publications with results."
        );
        // "Show all" does not claim everything while a group the reader closed hides chips.
        let all_closed = page_choosing(
            &sources,
            &counts,
            &[],
            "",
            true,
            &[(Tier::PlayerCompanions, false)],
        );
        assert_eq!(
            publication_summary_line(&all_closed, "", true, false),
            "Showing 1 of 3 publications with results."
        );
        assert_eq!(all_closed.more, 0, "the button reads 'Show fewer'");
    }

    #[test]
    fn show_all_lists_and_opens_every_tier() {
        let page = broad_page(&[], "", true, &[]);
        assert!(page.groups.iter().all(|group| group.open));
        assert_eq!(page.shown_with_results, 34);
        assert_eq!(page.more, 0);
        assert_eq!(
            publication_summary_line(&page, "", true, false),
            "Showing all 34 publications with results."
        );
        let headings: Vec<String> = page.groups.iter().map(PublicationGroup::heading).collect();
        assert_eq!(headings[0], "Rulebooks (15)");
        // A tier's own answer still wins.
        let reader = broad_page(&[], "", true, &[(Tier::Adventures, false)]);
        assert!(!reader.group(Tier::Adventures).unwrap().open);
    }

    #[test]
    fn a_selected_publication_forces_its_tier_open() {
        let page = broad_page(&["ap03"], "", false, &[(Tier::Adventures, false)]);
        let adventures = page.group(Tier::Adventures).unwrap();
        assert!(adventures.holds_selected);
        assert!(adventures.open, "a selection overrides the reader's answer");
        assert_eq!(adventures.ids, ["ap03"]);
        assert_eq!(adventures.heading(), "Adventures (1 of 8)");
        // The selection spends one slot of the budget, as before.
        assert_eq!(group_ids(&page, Tier::Rulebooks).len(), PUBLICATION_TOP - 1);
        // Opened by the reader, the tier lists everything and the selection spends no slot.
        let opened = broad_page(&["ap03"], "", false, &[(Tier::Adventures, true)]);
        assert_eq!(opened.group(Tier::Adventures).unwrap().ids.len(), 8);
        assert_eq!(group_ids(&opened, Tier::Rulebooks).len(), PUBLICATION_TOP);
        // A selection at zero still holds the group open.
        let sources = [
            in_tier("core", "Core", "RPG"),
            in_tier("ap", "Adventure", "Adventure Path"),
        ];
        let zero = page_of(&sources, &[("core", 3)], &["ap"], "", false);
        let adventures = zero.group(Tier::Adventures).unwrap();
        assert_eq!(adventures.with_results, 0);
        assert!(adventures.open);
    }

    #[test]
    fn the_name_box_opens_every_tier_it_matches() {
        let page = broad_page(&[], "ap 0", false, &[(Tier::Adventures, false)]);
        let adventures = page.group(Tier::Adventures).unwrap();
        assert!(adventures.open);
        assert_eq!(adventures.ids.len(), 8);
        assert!(page.group(Tier::PlayerCompanions).is_none());
        assert_eq!(page.more, 0);
    }

    #[test]
    fn the_name_box_lifts_the_limit_in_every_group() {
        let mut sources = many("rb", "RPG", 20);
        sources.extend(many("pc", "Player Companion", 20));
        let counts = ranked_counts(&sources, 1);
        let page = page_of(&sources, &counts, &[], "0", false);
        // Titles containing "0": rb 00-09, rb 10, 20.. and so on; the point is no limit.
        assert!(page.ids().len() > PUBLICATION_TOP);
        assert_eq!(page.more, 0);
        assert_eq!(page.ids().len(), page.matches);
    }

    #[test]
    fn a_close_click_while_the_name_box_forces_a_tier_open_records_no_choice() {
        // The steps of #141: the reader opens a tier, then the name box forces it open, then a
        // close click is answered by reopening and must not replace the earlier answer.
        let action = publication_toggle_action(false, true, true, false);
        assert_eq!(action, ToggleAction::ForceOpen);
        let sources = [
            in_tier("core", "Core", "RPG"),
            in_tier("pc", "Companion", "Player Companion"),
        ];
        let counts = [("core", 3), ("pc", 2)];
        let opened = page_choosing(
            &sources,
            &counts,
            &[],
            "",
            false,
            &[(Tier::PlayerCompanions, true)],
        );
        assert!(opened.group(Tier::PlayerCompanions).unwrap().open);
        // The box that forced it open is gone; the stored open answer still applies.
        let restored = page_choosing(
            &sources,
            &counts,
            &[],
            "",
            false,
            &[(Tier::PlayerCompanions, true)],
        );
        assert!(restored.group(Tier::PlayerCompanions).unwrap().open);
        // A close click with no force is the reader's choice and is recorded.
        assert_eq!(
            publication_toggle_action(false, false, true, false),
            ToggleAction::Record(false)
        );
        // A selection behaves the same way as the name box.
        assert_eq!(
            publication_toggle_action(true, false, true, false),
            ToggleAction::ForceOpen
        );
    }

    #[test]
    fn an_adventures_only_page_opens_adventures_and_spends_the_budget() {
        let sources = many("ap", "Adventure Path", 15);
        let counts = ranked_counts(&sources, 1);
        let page = page_of(&sources, &counts, &[], "", false);
        let adventures = page.group(Tier::Adventures).expect("an adventures group");
        assert!(adventures.open, "the only tier with results opens");
        assert_eq!(adventures.ids.len(), PUBLICATION_TOP);
        assert_eq!(adventures.heading(), "Adventures (12 of 15)");
        assert_eq!(page.shown_with_results, PUBLICATION_TOP);
        assert_eq!(page.more, 15 - PUBLICATION_TOP);
        assert_eq!(
            publication_summary_line(&page, "", false, false),
            "Showing 12 of 15 publications with results."
        );
    }

    #[test]
    fn a_reader_who_closed_adventures_keeps_them_closed_on_an_adventures_only_page() {
        let sources = many("ap", "Adventure Path", 15);
        let counts = ranked_counts(&sources, 1);
        let page = page_choosing(
            &sources,
            &counts,
            &[],
            "",
            false,
            &[(Tier::Adventures, false)],
        );
        let adventures = page.group(Tier::Adventures).unwrap();
        assert!(!adventures.open);
        assert!(adventures.ids.is_empty());
        assert_eq!(page.shown_with_results, 0);
        assert_eq!(page.more, 15);
    }

    #[test]
    fn a_third_party_only_page_opens_third_party_and_spends_the_budget() {
        let mut sources = many("tp", "RPG", 15);
        for source in &mut sources {
            source.third_party = true;
        }
        let counts = ranked_counts(&sources, 1);
        let page = page_of(&sources, &counts, &[], "", false);
        let third_party = page.group(Tier::ThirdParty).expect("a third-party group");
        assert!(third_party.open, "the only tier with results opens");
        assert_eq!(third_party.ids.len(), PUBLICATION_TOP);
        assert_eq!(third_party.heading(), "Third party (12 of 15)");
        assert_eq!(page.shown_with_results, PUBLICATION_TOP);
        // A reader who closed the group keeps it closed.
        let page = page_choosing(
            &sources,
            &counts,
            &[],
            "",
            false,
            &[(Tier::ThirdParty, false)],
        );
        let third_party = page.group(Tier::ThirdParty).unwrap();
        assert!(!third_party.open);
        assert!(third_party.ids.is_empty());
    }

    #[test]
    fn adventures_stay_collapsed_and_take_no_budget_when_another_tier_has_results() {
        let mut sources = many("rb", "RPG", 3);
        sources.extend(many("ap", "Adventure Path", 10));
        let counts = ranked_counts(&sources, 1);
        let page = page_of(&sources, &counts, &[], "", false);
        let adventures = page.group(Tier::Adventures).unwrap();
        assert!(!adventures.open);
        assert!(adventures.ids.is_empty(), "no chip sits in a closed tier");
        // The rulebooks keep the whole budget, as before.
        assert_eq!(group_ids(&page, Tier::Rulebooks).len(), 3);
        assert_eq!(page.more, 10);
    }

    #[test]
    fn the_summary_line_counts_what_the_groups_show() {
        let mut sources = many("rb", "RPG", 9);
        sources.extend(many("misc", "Miscellaneous", 11));
        let counts = ranked_counts(&sources, 1);
        let page = page_of(&sources, &counts, &[], "", false);
        // Nine rulebooks and three others, of twenty.
        assert_eq!(page.shown_with_results, PUBLICATION_TOP);
        assert_eq!(page.with_results, 20);
        assert_eq!(page.more, 20 - PUBLICATION_TOP);
        assert_eq!(
            publication_summary_line(&page, "", false, false),
            "Showing 12 of 20 publications with results."
        );
        let all = page_of(&sources, &counts, &[], "", true);
        assert_eq!(
            publication_summary_line(&all, "", true, false),
            "Showing all 20 publications with results."
        );
        // A pinned selection at zero is not counted, so the line never reads "1 of 0".
        let pinned = page_of(&sources, &[], &["rb00"], "", false);
        assert_eq!(pinned.shown_with_results, 0);
        assert_eq!(pinned.with_results, 0);
    }

    #[test]
    fn toggled_adds_and_removes() {
        let a = toggled(&[1, 2], &3);
        assert_eq!(a, vec![1, 2, 3]);
        assert_eq!(toggled(&a, &2), vec![1, 3]);
    }

    #[test]
    fn facet_values_sort_by_meaning() {
        let mut levels: Vec<String> = ["10", "2", "0", "9"].map(String::from).to_vec();
        sort_facet_values("spell_level", &mut levels);
        assert_eq!(levels, ["0", "2", "9", "10"]);
        let mut cr: Vec<String> = ["10", "1/2", "1", "1/8"].map(String::from).to_vec();
        sort_facet_values("cr", &mut cr);
        assert_eq!(cr, ["1/8", "1/2", "1", "10"]);
        let mut names: Vec<String> = ["fire", "Acid", "cold"].map(String::from).to_vec();
        sort_facet_values("school", &mut names);
        assert_eq!(names, ["Acid", "cold", "fire"]);
    }
}
