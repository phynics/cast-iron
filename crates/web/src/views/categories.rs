//! The set of categories, their order, and the ways to browse each one.
//!
//! The order is a product decision (`PRODUCT.md`): quick lookup during play and character
//! research are equal, so the order puts the things used at the table first and the character
//! building categories next, then the rest. Matches over `EntryKind` stay exhaustive, so a new
//! kind cannot reach the hub without a description.

use crate::facets::prune_facets;
use crate::route::{ListSort, Route, RuleListPage};
use crate::views::filter_menu::MenuSpec;
use cast_iron_schema::EntryKind;

/// Primary categories in Home reading order, shared by chapters and the search kind selector.
pub const PRIMARY: [EntryKind; 9] = [
    EntryKind::Spell,
    EntryKind::Creature,
    EntryKind::Feat,
    EntryKind::Item,
    EntryKind::Class,
    EntryKind::PrestigeClass,
    EntryKind::ClassOption,
    EntryKind::Race,
    EntryKind::Trait,
];

/// The remaining kinds. Archetypes and racial traits are reached from their class or race, and
/// they are categories of their own for readers who want the whole list.
pub const MORE: [EntryKind; 8] = [
    EntryKind::Archetype,
    EntryKind::RacialTrait,
    EntryKind::Skill,
    EntryKind::Affliction,
    EntryKind::Trap,
    EntryKind::Haunt,
    EntryKind::Deity,
    EntryKind::Template,
];

/// Counts split into the primary categories (in hub order) and the rest, without empty kinds.
/// A kind that is in neither list lands in the second group, so it is never lost.
#[allow(clippy::type_complexity)]
pub fn arrange(
    counts: &[(EntryKind, usize)],
) -> (Vec<(EntryKind, usize)>, Vec<(EntryKind, usize)>) {
    let count_of = |kind: EntryKind| {
        counts
            .iter()
            .find(|(k, _)| *k == kind)
            .map(|(_, n)| *n)
            .filter(|n| *n > 0)
    };
    let primary = PRIMARY
        .iter()
        .filter_map(|&k| count_of(k).map(|n| (k, n)))
        .collect();
    let mut more: Vec<(EntryKind, usize)> = MORE
        .iter()
        .filter_map(|&k| count_of(k).map(|n| (k, n)))
        .collect();
    for &(kind, n) in counts {
        if n > 0 && kind != EntryKind::Rule && !PRIMARY.contains(&kind) && !MORE.contains(&kind) {
            more.push((kind, n));
        }
    }
    (primary, more)
}

/// A way to look at a category besides the A to Z list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Lens {
    /// A facet too large for a row of pills: one filter menu that narrows the list in place.
    Menu(MenuSpec),
    /// A related page, as a plain link beside the title.
    Link { label: &'static str, route: Route },
}

// Most menus name the same choice on their button, in Find and in the count.
// Keep the exceptions (such as "All creatures" for group) explicit below.
macro_rules! menus {
    ($($(#[$doc:meta])* $name:ident: $field:expr, $group:literal, $list:literal,
        $article:literal, $one:literal, $many:literal;)*) => {
        $(
            $(#[$doc])*
            pub const $name: MenuSpec = MenuSpec {
                field: $field,
                group: $group,
                all_label: concat!("All ", $many),
                find_label: concat!("Find ", $article, " ", $one),
                list_label: $list,
                singular: $one,
                plural: $many,
            };
        )*
    };
}

menus! {
    // Field, group label, list label, article, singular and plural.
    SPELL_CLASS_MENU: "class", "Spell class", "Spell class", "a", "class", "classes";
    SPELL_LEVEL_MENU: "spell_level", "Spell level", "Spell level", "a", "level", "levels";
    SEARCH_CLASS_TYPE_MENU: "class_type", "Class type", "Class type", "a", "class type", "class types";

    /// The feat type menu. About 40 types, so it has a find field.
    FEAT_TYPE_MENU: "feat_type", "Type", "Feat type", "a", "type", "types";

    /// The spell school menu. Nine schools, so it has no find field.
    SCHOOL_MENU: "school", "School", "Spell school", "a", "school", "schools";

    /// The saving throw of a spell. The values are those of `spell_row::saves`.
    SPELL_SAVE_MENU: "save", "Save", "Saving throw", "a", "save", "saves";

    /// The casting time of a spell, in the groups of `spell_row::cast_groups`.
    SPELL_CAST_MENU: "cast", "Casting time", "Casting time", "a", "casting time", "casting times";

    /// The trait category menu: Combat, Faith, Regional and the rest.
    TRAIT_CATEGORY_MENU: "trait_category", "Category", "Trait category", "a", "category", "categories";

    /// The item category menu. About 57 categories, so the find field matters.
    ITEM_CATEGORY_MENU: "item_category", "Category", "Item category", "a", "category", "categories";

    /// The item price menu. The values are the bands of `cast_iron_schema::price`.
    ITEM_PRICE_MENU: "price_band", "Price", "Item price", "a", "price", "prices";

    /// The item slot menu: the common slots, then `Other slots` (`cast_iron_schema::item_slots`).
    ITEM_SLOT_MENU: "slot", "Slot", "Item slot", "a", "slot", "slots";

    /// The class-option group menu. The labels come from `option-groups.json`, not from the facet
    /// value, because a slug such as `arcane-discovery` does not print as `Arcane discoveries`.
    CLASS_OPTION_GROUP_MENU: "group", "Group", "Class option group", "a", "group", "groups";

    /// The class type: core, base, hybrid and the rest, in the order of [`order_groups`].
    CLASS_TYPE_MENU: CLASS_GROUP_FIELD, "Type", "Class type", "a", "type", "types";

    /// The race group: the printed race chapters.
    RACE_GROUP_MENU: RACE_GROUP_FIELD, "Group", "Race group", "a", "group", "groups";

    /// The books that print an entry. No index holds the field: the list reads it from the catalog, and
    /// search has a filter for books of its own.
    BOOK_MENU: "book", "Book", "Book", "a", "book", "books";

    /// The archetype menu by the class it changes.
    ARCHETYPE_CLASS_MENU: "archetype_class", "Class", "Archetype class", "a", "class", "classes";

    /// The racial-trait menu by the race the trait is part of. The labels are the race titles from
    /// the catalog, registered with the facet labels.
    RACIAL_TRAIT_RACE_MENU: "racial_trait_race", "Race", "Racial trait race", "a", "race", "races";

    /// The deity alignment menu, in the order of the alignment grid.
    DEITY_ALIGNMENT_MENU: "deity_alignment", "Alignment", "Deity alignment", "an", "alignment", "alignments";

    /// The deity domain menu. 35 domains, so it has a find field.
    DEITY_DOMAIN_MENU: "domain", "Domain", "Deity domain", "a", "domain", "domains";

    /// The deity pantheon menu, by the pantheon a deity prints.
    PANTHEON_MENU: "pantheon", "Pantheon", "Pantheon", "a", "pantheon", "pantheons";

    /// Whether a template is acquired, inherited or simple.
    TEMPLATE_TYPE_MENU: "template_type", "Type", "Template type", "a", "type", "types";

    /// What a template adds to the CR of a creature. A template that prints a choice is under each.
    TEMPLATE_CR_MENU: "template_cr", "CR", "CR change", "a", "change", "changes";

    /// The creature type menu. Thirteen types, so it has a find field.
    CREATURE_TYPE_MENU: "creature_type", "Type", "Creature type", "a", "type", "types";

    /// The creature size menu, Fine to Colossal.
    CREATURE_SIZE_MENU: "size", "Size", "Creature size", "a", "size", "sizes";

    /// The creature alignment menu, in the order of the alignment grid.
    CREATURE_ALIGNMENT_MENU: "alignment", "Alignment", "Creature alignment", "an", "alignment", "alignments";

    /// The creature subtype menu. About 100 values, so the find field matters.
    CREATURE_SUBTYPE_MENU: "creature_subtype", "Subtype", "Creature subtype", "a", "subtype", "subtypes";

    /// The affliction type menu: poison, disease, curse and the other three. Six values, so it has
    /// no find field.
    AFFLICTION_TYPE_MENU: "affliction_type", "Type", "Affliction type", "a", "type", "types";

    /// The affliction save menu: the saving throw that the printed save names.
    AFFLICTION_SAVE_MENU: "affliction_save", "Save", "Save", "a", "save", "saves";

    /// The trap type menu: magic, mechanical and technological.
    TRAP_TYPE_MENU: "trap_type", "Type", "Trap type", "a", "type", "types";
}

/// The challenge rating menu of creatures, traps and haunts. About 35 values, shown in numeric order by
/// `sort_facet_pairs`, with a range in place of a find field.
pub const CR_MENU: MenuSpec = MenuSpec {
    field: "cr",
    group: "CR",
    all_label: "All CRs",
    find_label: "Find a CR",
    list_label: "Challenge rating",
    singular: "rating",
    plural: "ratings",
};

/// Monsters or NPCs. The button reads as what the list shows: `Show: NPCs`.
pub const CREATURE_GROUP_MENU: MenuSpec = MenuSpec {
    field: "creature_group",
    group: "Show",
    all_label: "All creatures",
    find_label: "Find a group",
    list_label: "Monster or NPC",
    singular: "group",
    plural: "groups",
};

/// The facet that sorts the Classes list into headed sections instead of A to Z. A short list
/// with a handful of well-known groups shows them all at once, so it needs no filter.
pub const CLASS_GROUP_FIELD: &str = "class_type";

/// The facet that sorts the Races list into headed sections, the printed race chapters.
pub const RACE_GROUP_FIELD: &str = "race_group";

/// The facet a kind's list is grouped by, if it is.
pub fn grouped_by(kind: EntryKind) -> Option<&'static str> {
    match kind {
        EntryKind::Class => Some(CLASS_GROUP_FIELD),
        EntryKind::Race => Some(RACE_GROUP_FIELD),
        _ => None,
    }
}

/// The class groups in the order the books present them: the Core Rulebook classes, then the
/// base classes of later books, the hybrids, the occult classes, the unchained revisions, the
/// alternate classes and the non-player classes. Prestige classes are a category of their own.
const CLASS_GROUP_ORDER: [&str; 7] = [
    "core",
    "base",
    "hybrid",
    "occult",
    "unchained",
    "alternate",
    "npc",
];

/// The race groups in the order of the Advanced Race Guide's race chapters: the Core Races,
/// the Featured Races, the Uncommon Races, then the races printed elsewhere.
const RACE_GROUP_ORDER: [&str; 4] = ["core_race", "featured_race", "uncommon_race", "other_race"];

/// The group values of a grouped kind in display order. A value that is not in the known list
/// keeps its place after them, alphabetically, so a new group in the corpus is shown rather
/// than lost. The values are the corpus's own and are not renamed here.
pub fn order_groups(kind: EntryKind, values: &[String]) -> Vec<String> {
    let known: &[&str] = match kind {
        EntryKind::Race => &RACE_GROUP_ORDER,
        _ => &CLASS_GROUP_ORDER,
    };
    let rank = |value: &str| {
        known
            .iter()
            .position(|known| known.eq_ignore_ascii_case(value))
            .unwrap_or(known.len())
    };
    let mut ordered: Vec<String> = values
        .iter()
        .filter(|value| !lens_skips(kind, grouped_by(kind).unwrap_or_default(), value))
        .cloned()
        .collect();
    cast_iron_sort::sort_by_key(&mut ordered, |value| (rank(value), value.to_lowercase()));
    ordered
}

pub fn lenses(kind: EntryKind) -> Vec<Lens> {
    match kind {
        EntryKind::Spell => vec![
            Lens::Menu(SCHOOL_MENU),
            Lens::Link {
                label: "Spell lists",
                route: Route::Spells,
            },
            Lens::Link {
                label: "Rituals",
                route: Route::rule_list(RuleListPage::Rituals),
            },
        ],
        EntryKind::Feat => vec![
            Lens::Menu(FEAT_TYPE_MENU),
            Lens::Link {
                label: "Feat chains",
                route: Route::feat_chains(),
            },
        ],
        // Without a filter both stand under headings by the same field, see `grouped_by`.
        EntryKind::Class => vec![
            Lens::Menu(CLASS_TYPE_MENU),
            Lens::Link {
                label: "Prestige classes",
                route: Route::browse_kind(EntryKind::PrestigeClass),
            },
        ],
        EntryKind::Race => vec![Lens::Menu(RACE_GROUP_MENU)],
        EntryKind::Trait => vec![Lens::Menu(TRAIT_CATEGORY_MENU)],
        EntryKind::Item => vec![
            Lens::Menu(ITEM_CATEGORY_MENU),
            Lens::Menu(ITEM_PRICE_MENU),
            Lens::Menu(ITEM_SLOT_MENU),
        ],
        EntryKind::Creature => vec![
            Lens::Menu(CREATURE_TYPE_MENU),
            Lens::Menu(CR_MENU),
            Lens::Menu(CREATURE_SIZE_MENU),
            Lens::Menu(CREATURE_ALIGNMENT_MENU),
            Lens::Menu(CREATURE_SUBTYPE_MENU),
            Lens::Menu(CREATURE_GROUP_MENU),
            Lens::Link {
                label: "Monster rules",
                route: Route::rule_list(RuleListPage::MonsterRules),
            },
        ],
        EntryKind::Archetype => vec![Lens::Menu(ARCHETYPE_CLASS_MENU)],
        EntryKind::ClassOption => vec![Lens::Menu(CLASS_OPTION_GROUP_MENU)],
        EntryKind::RacialTrait => vec![Lens::Menu(RACIAL_TRAIT_RACE_MENU)],
        EntryKind::Affliction => vec![
            Lens::Menu(AFFLICTION_TYPE_MENU),
            Lens::Menu(AFFLICTION_SAVE_MENU),
        ],
        EntryKind::Deity => vec![
            Lens::Menu(DEITY_ALIGNMENT_MENU),
            Lens::Menu(DEITY_DOMAIN_MENU),
            Lens::Menu(PANTHEON_MENU),
        ],
        EntryKind::Template => vec![Lens::Menu(TEMPLATE_TYPE_MENU), Lens::Menu(TEMPLATE_CR_MENU)],
        EntryKind::Trap => vec![Lens::Menu(TRAP_TYPE_MENU), Lens::Menu(CR_MENU)],
        EntryKind::Haunt => vec![Lens::Menu(CR_MENU)],
        EntryKind::Rule | EntryKind::PrestigeClass | EntryKind::Skill => Vec::new(),
    }
}

/// The filter menus of a kind, without the links.
pub fn menus(kind: EntryKind) -> Vec<MenuSpec> {
    lenses(kind)
        .into_iter()
        .filter_map(|lens| match lens {
            Lens::Menu(spec) => Some(spec),
            Lens::Link { .. } => None,
        })
        .collect()
}

/// Whether the list of a kind has a filter menu. A name field and the book are none.
pub fn has_filters(kind: EntryKind) -> bool {
    !menus(kind).is_empty()
}

/// The field whose values stand above the list as a strip: the first menu of the kind. Ratings are
/// chosen from a grid instead.
pub fn strip_field(kind: EntryKind) -> Option<MenuSpec> {
    menus(kind)
        .into_iter()
        .next()
        .filter(|spec| spec.field != CR_MENU.field)
}

/// The orders a kind's list offers besides the name, and the index field they order by.
pub fn list_order_of(kind: EntryKind) -> Option<(&'static str, [ListSort; 2])> {
    match kind {
        EntryKind::Creature | EntryKind::Trap | EntryKind::Haunt => {
            Some(("cr", [ListSort::RatingUp, ListSort::RatingDown]))
        }
        EntryKind::Item => Some((
            cast_iron_search::ORDER_FACET,
            [ListSort::PriceUp, ListSort::PriceDown],
        )),
        _ => None,
    }
}

/// The field that shows whether the library has the data of `field` for an entry. A creature with
/// a type and no subtype has none in print; one without a type has no data yet. An item without a
/// slot has none in print, and no field proves it: the empty one stands for every item.
pub fn proof_field(field: &str) -> &str {
    match field {
        "creature_subtype" => "creature_type",
        "slot" => "",
        field => field,
    }
}

/// The sentence in the panel of a menu: how several choices combine.
pub const OR_HINT: &str = "Choose more than one to list entries of any of them.";

/// What a row count of a kind's menu counts, for its accessible name: `feat`, `feats`.
pub fn count_noun(kind: EntryKind) -> (&'static str, &'static str) {
    match kind {
        EntryKind::Spell => ("spell", "spells"),
        EntryKind::Feat => ("feat", "feats"),
        EntryKind::Class => ("class", "classes"),
        EntryKind::PrestigeClass => ("prestige class", "prestige classes"),
        EntryKind::ClassOption => ("class option", "class options"),
        EntryKind::Race => ("race", "races"),
        EntryKind::Trait => ("trait", "traits"),
        EntryKind::RacialTrait => ("racial trait", "racial traits"),
        EntryKind::Archetype => ("archetype", "archetypes"),
        EntryKind::Skill => ("skill", "skills"),
        EntryKind::Creature => ("creature", "creatures"),
        EntryKind::Deity => ("deity", "deities"),
        EntryKind::Affliction => ("affliction", "afflictions"),
        EntryKind::Trap => ("trap", "traps"),
        EntryKind::Haunt => ("haunt", "haunts"),
        EntryKind::Item => ("item", "items"),
        EntryKind::Template => ("template", "templates"),
        EntryKind::Rule => ("entry", "entries"),
    }
}

/// The facets that a kind's list page applies: those that a filter menu of the kind owns, and the
/// books. Other facets in a URL are left to search.
pub fn applied_facets(kind: EntryKind, facets: &[(String, String)]) -> Vec<(String, String)> {
    let menus = menus(kind);
    let offered = prune_facets(facets, &[kind]);
    facets
        .iter()
        .filter(|pair| {
            let held = menus.iter().any(|spec| spec.field == pair.0) && offered.contains(pair);
            held || pair.0 == BOOK_MENU.field
        })
        .cloned()
        .collect()
}

/// Facet values the class groups leave out. Prestige classes are a category of their own.
pub fn lens_skips(kind: EntryKind, field: &str, value: &str) -> bool {
    kind == EntryKind::Class && field == "class_type" && value == "prestige"
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_browse_kind_has_one_place_and_rules_stay_in_books() {
        let mut all: Vec<EntryKind> = PRIMARY.iter().chain(MORE.iter()).copied().collect();
        assert_eq!(all.len(), EntryKind::ALL.len() - 1);
        all.sort();
        all.dedup();
        assert_eq!(all.len(), EntryKind::ALL.len() - 1, "a kind appears twice");
        for kind in EntryKind::ALL {
            assert_eq!(
                all.contains(&kind),
                kind != EntryKind::Rule,
                "unexpected hub membership for {kind:?}"
            );
        }
    }

    #[test]
    fn the_hub_order_is_play_then_character_research() {
        let counts: Vec<(EntryKind, usize)> = EntryKind::ALL.iter().map(|&k| (k, 3)).collect();
        let (primary, more) = arrange(&counts);
        let names: Vec<&str> = primary.iter().map(|(k, _)| k.label()).collect();
        assert_eq!(
            names,
            [
                "Spells",
                "Creatures",
                "Feats",
                "Items",
                "Classes",
                "Prestige classes",
                "Class options",
                "Races",
                "Traits"
            ]
        );
        assert_eq!(more.len(), 8);
    }

    #[test]
    fn rules_are_excluded_while_unknown_kinds_are_kept() {
        // An old library has no traits, racial traits, or archetypes.
        let counts = [
            (EntryKind::Spell, 10),
            (EntryKind::Trait, 0),
            (EntryKind::Skill, 4),
            (EntryKind::Archetype, 0),
            (EntryKind::Rule, 99),
        ];
        let (primary, more) = arrange(&counts);
        assert_eq!(primary, [(EntryKind::Spell, 10)]);
        assert_eq!(more, [(EntryKind::Skill, 4)]);
        assert!(!primary.iter().any(|(kind, _)| *kind == EntryKind::Rule));
        assert!(!more.iter().any(|(kind, _)| *kind == EntryKind::Rule));
    }

    #[test]
    fn lenses_point_at_pages_and_facets_the_index_has() {
        // Spells: a menu for the school, and links to the spell lists and rituals.
        let spell = lenses(EntryKind::Spell);
        assert_eq!(
            spell,
            [
                Lens::Menu(SCHOOL_MENU),
                Lens::Link {
                    label: "Spell lists",
                    route: Route::Spells,
                },
                Lens::Link {
                    label: "Rituals",
                    route: Route::rule_list(RuleListPage::Rituals),
                },
            ]
        );
        // Feats: a menu for the type (the field the index holds), and a plain link to chains.
        let feat = lenses(EntryKind::Feat);
        assert_eq!(feat.len(), 2);
        assert_eq!(feat[0], Lens::Menu(FEAT_TYPE_MENU));
        assert_eq!(FEAT_TYPE_MENU.field, "feat_type");
        assert!(matches!(
            &feat[1],
            Lens::Link {
                route: Route::FeatChains { .. },
                ..
            }
        ));
        // Only a field with a filter menu of the kind narrows its list in place.
        let facet = |f: &str, v: &str| (f.to_string(), v.to_string());
        let url = [
            facet("feat_type", "Combat"),
            facet("feat_type", "General"),
            facet("school", "evocation"),
        ];
        assert_eq!(
            applied_facets(EntryKind::Feat, &url),
            [facet("feat_type", "Combat"), facet("feat_type", "General")]
        );
        assert_eq!(
            applied_facets(EntryKind::Spell, &url),
            [facet("school", "evocation")]
        );
        assert!(lens_skips(EntryKind::Class, "class_type", "prestige"));
        assert!(!lens_skips(EntryKind::Class, "class_type", "npc"));
    }

    #[test]
    fn each_kind_has_the_menus_of_its_fields() {
        let menu = |kind| match lenses(kind).as_slice() {
            [Lens::Menu(spec), ..] => Some(*spec),
            _ => None,
        };
        assert_eq!(
            lenses(EntryKind::Item),
            [ITEM_CATEGORY_MENU, ITEM_PRICE_MENU, ITEM_SLOT_MENU].map(Lens::Menu)
        );
        assert_eq!(
            lenses(EntryKind::Template),
            [TEMPLATE_TYPE_MENU, TEMPLATE_CR_MENU].map(Lens::Menu)
        );
        assert_eq!(menu(EntryKind::Trait), Some(TRAIT_CATEGORY_MENU));
        assert_eq!(menu(EntryKind::Archetype), Some(ARCHETYPE_CLASS_MENU));
        assert_eq!(menu(EntryKind::ClassOption), Some(CLASS_OPTION_GROUP_MENU));
        assert_eq!(menu(EntryKind::RacialTrait), Some(RACIAL_TRAIT_RACE_MENU));
        assert_eq!(RACIAL_TRAIT_RACE_MENU.field, "racial_trait_race");
        assert_eq!(
            lenses(EntryKind::Affliction),
            [AFFLICTION_TYPE_MENU, AFFLICTION_SAVE_MENU].map(Lens::Menu)
        );
        assert_eq!(
            lenses(EntryKind::Trap),
            [TRAP_TYPE_MENU, CR_MENU].map(Lens::Menu)
        );
        assert_eq!(lenses(EntryKind::Haunt), [Lens::Menu(CR_MENU)]);
        assert_eq!(strip_field(EntryKind::Haunt), None);
        assert!(list_order_of(EntryKind::Haunt).is_some());
        assert_eq!(AFFLICTION_TYPE_MENU.field, "affliction_type");
        assert_eq!(ITEM_CATEGORY_MENU.field, "item_category");
        assert_eq!(TRAIT_CATEGORY_MENU.field, "trait_category");
        assert_eq!(ARCHETYPE_CLASS_MENU.field, "archetype_class");
        // The fields are the ones the index holds for the kind.
        for (kind, spec) in [
            (EntryKind::Item, ITEM_CATEGORY_MENU),
            (EntryKind::Trait, TRAIT_CATEGORY_MENU),
            (EntryKind::Archetype, ARCHETYPE_CLASS_MENU),
            (EntryKind::RacialTrait, RACIAL_TRAIT_RACE_MENU),
            (EntryKind::Affliction, AFFLICTION_TYPE_MENU),
            (EntryKind::Spell, SCHOOL_MENU),
        ] {
            let url = [(spec.field.to_string(), "x".to_string())];
            assert_eq!(applied_facets(kind, &url), url, "{kind:?}");
        }
        // Creatures: the type stands on the strip, and the other menus in the row.
        assert_eq!(
            menus(EntryKind::Creature),
            [
                CREATURE_TYPE_MENU,
                CR_MENU,
                CREATURE_SIZE_MENU,
                CREATURE_ALIGNMENT_MENU,
                CREATURE_SUBTYPE_MENU,
                CREATURE_GROUP_MENU,
            ]
        );
        assert_eq!(strip_field(EntryKind::Creature), Some(CREATURE_TYPE_MENU));
        assert_eq!(strip_field(EntryKind::Skill), None);
        assert_eq!(CREATURE_TYPE_MENU.field, "creature_type");
        assert_eq!(CR_MENU.field, "cr");
        // A class option's group is a list filter, so its URL survives into the list.
        let group = [(
            CLASS_OPTION_GROUP_MENU.field.to_string(),
            "arcane-discovery".to_string(),
        )];
        assert_eq!(applied_facets(EntryKind::ClassOption, &group), group);
        // Classes and races: headed sections, and the same field on the strip.
        assert_eq!(strip_field(EntryKind::Class), Some(CLASS_TYPE_MENU));
        assert_eq!(strip_field(EntryKind::Race), Some(RACE_GROUP_MENU));
        assert!(has_filters(EntryKind::Trait));
        assert!(!has_filters(EntryKind::Skill));
        assert!(!has_filters(EntryKind::Rule));
        assert_eq!(grouped_by(EntryKind::Class), Some("class_type"));
        assert_eq!(grouped_by(EntryKind::Race), Some("race_group"));
        assert_eq!(grouped_by(EntryKind::Item), None);
        let race_url = [("race_group".to_string(), "core_race".to_string())];
        assert_eq!(applied_facets(EntryKind::Race, &race_url), race_url);
    }

    #[test]
    fn two_creature_facets_narrow_the_list_together_and_keep_their_url_order() {
        let facet = |f: &str, v: &str| (f.to_string(), v.to_string());
        let url = [facet("creature_type", "dragon"), facet("cr", "10")];
        assert_eq!(
            applied_facets(EntryKind::Creature, &url),
            [facet("creature_type", "dragon"), facet("cr", "10")]
        );
        // The menus take several values, so a second value for one field stays.
        let repeated = [
            facet("creature_type", "dragon"),
            facet("creature_type", "ooze"),
            facet("cr", "10"),
        ];
        assert_eq!(applied_facets(EntryKind::Creature, &repeated), repeated);
        // Every list filters by book.
        let book = [facet("book", "core-rulebook")];
        assert_eq!(applied_facets(EntryKind::Skill, &book), book);
        // The exact price orders the item list and is no filter.
        assert_eq!(
            applied_facets(EntryKind::Item, &[facet("price_cp", "100")]),
            []
        );
        // Facets that no creature menu owns stay with search.
        assert_eq!(
            applied_facets(EntryKind::Creature, &[facet("school", "evocation")]),
            []
        );
    }

    #[test]
    fn class_groups_follow_the_order_of_the_books_and_keep_unknown_ones() {
        let values = |list: &[&str]| list.iter().map(|v| v.to_string()).collect::<Vec<_>>();
        assert_eq!(
            order_groups(
                EntryKind::Class,
                &values(&[
                    "npc",
                    "alternate",
                    "prestige",
                    "unchained",
                    "occult",
                    "hybrid",
                    "base",
                    "core"
                ])
            ),
            [
                "core",
                "base",
                "hybrid",
                "occult",
                "unchained",
                "alternate",
                "npc"
            ]
        );
        // A group the list does not know goes last, alphabetically; casing is the corpus's.
        assert_eq!(
            order_groups(EntryKind::Class, &values(&["Zeta", "core", "alpha", "NPC"])),
            ["core", "NPC", "alpha", "Zeta"]
        );
        assert!(order_groups(EntryKind::Class, &[]).is_empty());
        // Races follow the chapters of the Advanced Race Guide.
        assert_eq!(
            order_groups(
                EntryKind::Race,
                &values(&["other_race", "uncommon_race", "core_race", "featured_race"])
            ),
            ["core_race", "featured_race", "uncommon_race", "other_race"]
        );
    }
}
