//! The set of categories, their order, and the ways to browse each one.
//!
//! The order is a product decision (`PRODUCT.md`): quick lookup during play and character
//! research are equal, so the order puts the things used at the table first and the character
//! building categories next, then the rest. Matches over `EntryKind` stay exhaustive, so a new
//! kind cannot reach the hub without a description.

use crate::route::{ListSort, Route, RuleListPage};
use crate::views::filter_menu::MenuSpec;
use crate::views::search::prune_facets;
use cast_iron_schema::EntryKind;

/// The categories that `PRODUCT.md` names, in the order of the hub.
pub const PRIMARY: [EntryKind; 9] = [
    EntryKind::Spell,
    EntryKind::Feat,
    EntryKind::Class,
    EntryKind::PrestigeClass,
    EntryKind::ClassOption,
    EntryKind::Race,
    EntryKind::Trait,
    EntryKind::Item,
    EntryKind::Creature,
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

/// One line on what a category holds and how it is browsed.
pub fn blurb(kind: EntryKind) -> &'static str {
    match kind {
        EntryKind::Rule => "Rules are read through Books and search",
        EntryKind::Spell => "Spell descriptions, with lists by class and level",
        EntryKind::Feat => "Feats by type, with prerequisites and the chains they form",
        EntryKind::Class => "Core, base, and NPC classes, with their archetypes",
        EntryKind::PrestigeClass => "Advanced classes and what a character needs to enter them",
        EntryKind::Race => "Player and monster races, with their racial traits",
        EntryKind::Trait => "Character traits and drawbacks, by category",
        EntryKind::Item => "Weapons, armor, gear, and magic items",
        EntryKind::Creature => "Monsters and NPCs, by type, size, and challenge rating",
        EntryKind::Archetype => "Class variants, with a filter by class",
        EntryKind::RacialTrait => "Standard and alternate traits of every race",
        EntryKind::Skill => "What each skill does and how to use it",
        EntryKind::Affliction => "Diseases, poisons, curses, and other lasting effects",
        EntryKind::Trap => "Traps and their mechanics",
        EntryKind::Haunt => "Haunts and how to destroy them",
        EntryKind::Deity => "Deities, by alignment, domain, and pantheon",
        EntryKind::Template => "Changes that make a new creature out of another",
        EntryKind::ClassOption => "Bloodlines, domains, rage powers, and other class choices",
    }
}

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
    /// A related page, as a plain link in the filter row.
    Link { label: &'static str, route: Route },
}

/// The feat type menu. About 40 types, so it has a find field.
pub const FEAT_TYPE_MENU: MenuSpec = MenuSpec {
    field: "feat_type",
    group: "Type",
    all_label: "All types",
    find_label: "Find a type",
    list_label: "Feat type",
    singular: "type",
    plural: "types",
};

/// The spell school menu. Nine schools, so it has no find field.
pub const SCHOOL_MENU: MenuSpec = MenuSpec {
    field: "school",
    group: "School",
    all_label: "All schools",
    find_label: "Find a school",
    list_label: "Spell school",
    singular: "school",
    plural: "schools",
};

/// The saving throw of a spell. The values are those of `spell_row::saves`.
pub const SPELL_SAVE_MENU: MenuSpec = MenuSpec {
    field: "save",
    group: "Save",
    all_label: "All saves",
    find_label: "Find a save",
    list_label: "Saving throw",
    singular: "save",
    plural: "saves",
};

/// The casting time of a spell, in the groups of `spell_row::cast_groups`.
pub const SPELL_CAST_MENU: MenuSpec = MenuSpec {
    field: "cast",
    group: "Casting time",
    all_label: "All casting times",
    find_label: "Find a casting time",
    list_label: "Casting time",
    singular: "casting time",
    plural: "casting times",
};

/// The trait category menu: Combat, Faith, Regional and the rest.
pub const TRAIT_CATEGORY_MENU: MenuSpec = MenuSpec {
    field: "trait_category",
    group: "Category",
    all_label: "All categories",
    find_label: "Find a category",
    list_label: "Trait category",
    singular: "category",
    plural: "categories",
};

/// The item category menu. About 57 categories, so the find field matters.
pub const ITEM_CATEGORY_MENU: MenuSpec = MenuSpec {
    field: "item_category",
    group: "Category",
    all_label: "All categories",
    find_label: "Find a category",
    list_label: "Item category",
    singular: "category",
    plural: "categories",
};

/// The item price menu. The values are the bands of `cast_iron_schema::price`.
pub const ITEM_PRICE_MENU: MenuSpec = MenuSpec {
    field: "price_band",
    group: "Price",
    all_label: "All prices",
    find_label: "Find a price",
    list_label: "Item price",
    singular: "price",
    plural: "prices",
};

/// The item slot menu: the common slots, then `Other slots` (`cast_iron_schema::item_slots`).
pub const ITEM_SLOT_MENU: MenuSpec = MenuSpec {
    field: "slot",
    group: "Slot",
    all_label: "All slots",
    find_label: "Find a slot",
    list_label: "Item slot",
    singular: "slot",
    plural: "slots",
};

/// The class-option group menu. The labels come from `option-groups.json`, not from the facet
/// value, because a slug such as `arcane-discovery` does not print as `Arcane discoveries`.
pub const CLASS_OPTION_GROUP_MENU: MenuSpec = MenuSpec {
    field: "group",
    group: "Group",
    all_label: "All groups",
    find_label: "Find a group",
    list_label: "Class option group",
    singular: "group",
    plural: "groups",
};

/// The class type: core, base, hybrid and the rest, in the order of [`order_groups`].
pub const CLASS_TYPE_MENU: MenuSpec = MenuSpec {
    field: CLASS_GROUP_FIELD,
    group: "Type",
    all_label: "All types",
    find_label: "Find a type",
    list_label: "Class type",
    singular: "type",
    plural: "types",
};

/// The race group: the printed race chapters.
pub const RACE_GROUP_MENU: MenuSpec = MenuSpec {
    field: RACE_GROUP_FIELD,
    group: "Group",
    all_label: "All groups",
    find_label: "Find a group",
    list_label: "Race group",
    singular: "group",
    plural: "groups",
};

/// The books that print an entry. No index holds the field: the list reads it from the catalog, and
/// search has a filter for books of its own.
pub const BOOK_MENU: MenuSpec = MenuSpec {
    field: "book",
    group: "Book",
    all_label: "All books",
    find_label: "Find a book",
    list_label: "Book",
    singular: "book",
    plural: "books",
};

/// The archetype menu by the class it changes.
pub const ARCHETYPE_CLASS_MENU: MenuSpec = MenuSpec {
    field: "archetype_class",
    group: "Class",
    all_label: "All classes",
    find_label: "Find a class",
    list_label: "Archetype class",
    singular: "class",
    plural: "classes",
};

/// The racial-trait menu by the race the trait is part of. The labels are the race titles from
/// the catalog, registered with the facet labels.
pub const RACIAL_TRAIT_RACE_MENU: MenuSpec = MenuSpec {
    field: "racial_trait_race",
    group: "Race",
    all_label: "All races",
    find_label: "Find a race",
    list_label: "Racial trait race",
    singular: "race",
    plural: "races",
};

/// The deity alignment menu, in the order of the alignment grid.
pub const DEITY_ALIGNMENT_MENU: MenuSpec = MenuSpec {
    field: "deity_alignment",
    group: "Alignment",
    all_label: "All alignments",
    find_label: "Find an alignment",
    list_label: "Deity alignment",
    singular: "alignment",
    plural: "alignments",
};

/// The deity domain menu. 35 domains, so it has a find field.
pub const DEITY_DOMAIN_MENU: MenuSpec = MenuSpec {
    field: "domain",
    group: "Domain",
    all_label: "All domains",
    find_label: "Find a domain",
    list_label: "Deity domain",
    singular: "domain",
    plural: "domains",
};

/// The deity pantheon menu, by the pantheon a deity prints.
pub const PANTHEON_MENU: MenuSpec = MenuSpec {
    field: "pantheon",
    group: "Pantheon",
    all_label: "All pantheons",
    find_label: "Find a pantheon",
    list_label: "Pantheon",
    singular: "pantheon",
    plural: "pantheons",
};

/// Whether a template is acquired, inherited or simple.
pub const TEMPLATE_TYPE_MENU: MenuSpec = MenuSpec {
    field: "template_type",
    group: "Type",
    all_label: "All types",
    find_label: "Find a type",
    list_label: "Template type",
    singular: "type",
    plural: "types",
};

/// What a template adds to the CR of a creature. A template that prints a choice is under each.
pub const TEMPLATE_CR_MENU: MenuSpec = MenuSpec {
    field: "template_cr",
    group: "CR",
    all_label: "All changes",
    find_label: "Find a change",
    list_label: "CR change",
    singular: "change",
    plural: "changes",
};

/// The creature type menu. Thirteen types, so it has a find field.
pub const CREATURE_TYPE_MENU: MenuSpec = MenuSpec {
    field: "creature_type",
    group: "Type",
    all_label: "All types",
    find_label: "Find a type",
    list_label: "Creature type",
    singular: "type",
    plural: "types",
};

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

/// The creature size menu, Fine to Colossal.
pub const CREATURE_SIZE_MENU: MenuSpec = MenuSpec {
    field: "size",
    group: "Size",
    all_label: "All sizes",
    find_label: "Find a size",
    list_label: "Creature size",
    singular: "size",
    plural: "sizes",
};

/// The creature alignment menu, in the order of the alignment grid.
pub const CREATURE_ALIGNMENT_MENU: MenuSpec = MenuSpec {
    field: "alignment",
    group: "Alignment",
    all_label: "All alignments",
    find_label: "Find an alignment",
    list_label: "Creature alignment",
    singular: "alignment",
    plural: "alignments",
};

/// The creature subtype menu. About 100 values, so the find field matters.
pub const CREATURE_SUBTYPE_MENU: MenuSpec = MenuSpec {
    field: "creature_subtype",
    group: "Subtype",
    all_label: "All subtypes",
    find_label: "Find a subtype",
    list_label: "Creature subtype",
    singular: "subtype",
    plural: "subtypes",
};

/// The affliction type menu: poison, disease, curse and the other three. Six values, so it has
/// no find field.
pub const AFFLICTION_TYPE_MENU: MenuSpec = MenuSpec {
    field: "affliction_type",
    group: "Type",
    all_label: "All types",
    find_label: "Find a type",
    list_label: "Affliction type",
    singular: "type",
    plural: "types",
};

/// The affliction save menu: the saving throw that the printed save names.
pub const AFFLICTION_SAVE_MENU: MenuSpec = MenuSpec {
    field: "affliction_save",
    group: "Save",
    all_label: "All saves",
    find_label: "Find a save",
    list_label: "Save",
    singular: "save",
    plural: "saves",
};

/// The trap type menu: magic, mechanical and technological.
pub const TRAP_TYPE_MENU: MenuSpec = MenuSpec {
    field: "trap_type",
    group: "Type",
    all_label: "All types",
    find_label: "Find a type",
    list_label: "Trap type",
    singular: "type",
    plural: "types",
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
            assert!(!blurb(kind).is_empty());
            assert!(!blurb(kind).ends_with('.'), "one line, no full stop");
        }
        // Most class options are choices that a feature grants, not replacements of one (#976).
        assert!(!blurb(EntryKind::ClassOption).contains("in place of"));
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
                "Feats",
                "Classes",
                "Prestige classes",
                "Class options",
                "Races",
                "Traits",
                "Items",
                "Creatures"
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
        // Spells: a menu for the school, and a plain link to the spell lists.
        let spell = lenses(EntryKind::Spell);
        assert_eq!(spell.len(), 2);
        assert_eq!(spell[0], Lens::Menu(SCHOOL_MENU));
        assert!(matches!(
            &spell[1],
            Lens::Link {
                label: "Spell lists",
                route: Route::Spells,
            }
        ));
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
