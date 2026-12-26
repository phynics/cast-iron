//! The scope of a search: the kind, and optionally the facet values, that a list page hands to
//! Quick search and that the results page shows again.
//!
//! One scope type serves both places. Quick search derives it from the page that was open when
//! the layer opened; the results page derives it from the route it displays. Either place shows
//! it as a removable pill ([`ScopePill`]), and removing it searches everything. No browser calls
//! here, so the rules are tested natively.

use crate::route::Route;
use crate::views::categories::{BOOK_MENU, applied_facets};
use crate::views::icons;
use crate::views::search::facet_label;
use cast_iron_schema::EntryKind;
use cast_iron_schema::item_slots::OTHER_SLOT;
use cast_iron_search::Filters;
use leptos::prelude::*;
use serde::{Deserialize, Serialize};

/// What a search is limited to. Always one kind; a list page that filters by facet adds them,
/// and a book-filtered list adds the publication. `source_title` is the book's display name; it
/// is stored with a recent search so the pill still names the book after a reload.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Scope {
    pub kind: EntryKind,
    pub facets: Vec<(String, String)>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_title: Option<String>,
}

/// `combat` becomes `Combat`.
fn upper_first(text: &str) -> String {
    let mut chars = text.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

/// Fields whose values are a number or a fraction, and the name they keep in front of the
/// value. A bare `10` would read like a count next to another facet, so it reads `CR 10`
/// (`Search CR 10 Dragon creatures`), and a level reads `Level 5` (`Search Level 5 spells`).
/// This is the one table to extend when a kind gains another numeric facet.
const NUMERIC_FACET_NAMES: [(&str, &str); 3] = [
    ("cr", "CR"),
    ("spell_level", "Level"),
    ("template_cr", "CR"),
];

fn numeric_facet_name(field: &str) -> Option<&'static str> {
    NUMERIC_FACET_NAMES
        .iter()
        .find_map(|(name, prefix)| (*name == field).then_some(*prefix))
}

/// Spell level 0 names the spell category itself, so it never takes the kind noun after it:
/// `Cantrips`, not `Cantrips spells`. The value stays `0` in filters and routes.
fn is_cantrips(field: &str, value: &str) -> bool {
    field == "spell_level" && value == "0"
}

/// One facet as a phrase. Numeric facets say their field; every other value keeps the label
/// that its menu shows.
fn facet_phrase(field: &str, value: &str) -> String {
    if is_cantrips(field, value) {
        return "Cantrips".to_string();
    }
    if field == "slot" && value == OTHER_SLOT {
        return "Other slot".to_string();
    }
    match numeric_facet_name(field) {
        Some(name) => format!("{name} {value}"),
        None => upper_first(&facet_label(field, value)),
    }
}

impl Scope {
    /// The scope that Quick search takes from the page that is open: a kind's list page limits
    /// the search to that kind, to the facet value that narrows the list, and to the book that a
    /// book page chose. Every other page has none. Rules are read through Books, so they have no
    /// list page to scope from.
    pub fn of_page(route: &Route) -> Option<Self> {
        match route {
            Route::BrowseKind {
                kind,
                facets,
                source,
                ..
            } if *kind != EntryKind::Rule => Some(Self {
                kind: *kind,
                // Search has a filter of its own for books, and no such field.
                facets: applied_facets(*kind, facets)
                    .into_iter()
                    .filter(|(field, _)| *field != BOOK_MENU.field)
                    .collect(),
                source: source.clone(),
                source_title: None,
            }),
            // The spell hub searches spells.
            Route::Spells => Some(Self {
                kind: EntryKind::Spell,
                facets: Vec::new(),
                source: None,
                source_title: None,
            }),
            // Feat chains search feats.
            Route::FeatChains { .. } => Some(Self {
                kind: EntryKind::Feat,
                facets: Vec::new(),
                source: None,
                source_title: None,
            }),
            // A class's list searches that class's spells, narrowed to the schools chosen. The
            // level is left out on purpose: the index holds the class and the level of a spell
            // as two independent facets, so a Wizard and level 3 pair would also match a spell
            // that is level 3 for another class and level 5 for the Wizard.
            Route::SpellList {
                class,
                facets: chosen,
                ..
            } => {
                let schools = chosen.iter().filter(|(field, _)| field == "school");
                let mut facets: Vec<(String, String)> = schools.cloned().collect();
                facets.push(("class".to_string(), class.clone()));
                Some(Self {
                    kind: EntryKind::Spell,
                    facets,
                    source: None,
                    source_title: None,
                })
            }
            _ => None,
        }
    }

    /// The scope that a results page shows: a search limited to exactly one kind and, at most,
    /// one publication. Several kinds are a choice the Kind filter already shows.
    pub fn of_search(
        kinds: &[EntryKind],
        facets: &[(String, String)],
        sources: &[String],
    ) -> Option<Self> {
        match (kinds, sources) {
            ([kind], []) => Some(Self {
                kind: *kind,
                facets: facets.to_vec(),
                source: None,
                source_title: None,
            }),
            ([kind], [source]) => Some(Self {
                kind: *kind,
                facets: facets.to_vec(),
                source: Some(source.clone()),
                source_title: None,
            }),
            _ => None,
        }
    }

    /// The same scope with the book's display name, which Quick search reads from the library.
    pub fn with_source_title(mut self, title: Option<String>) -> Self {
        self.source_title = title;
        self
    }

    /// `feats`, or `Combat feats` when a facet narrows it. The facets come first and keep their
    /// capital, so the phrase reads after "Search". A numeric facet goes first and keeps its
    /// field name (`CR 10 Dragon creatures`). An item category is already a plural noun
    /// (`Wondrous Items`, `Rods`), so it stands without the kind: `Search Rods`. A book filter
    /// appends the book's name: `feats in Core Rulebook`.
    pub fn phrase(&self) -> String {
        // `Monsters` and `NPCs` are nouns, so the choice of one takes the place of the kind's.
        let groups_of_kind: Vec<&str> = self
            .facets
            .iter()
            .filter(|(field, _)| field == "creature_group")
            .map(|(_, value)| value.as_str())
            .collect();
        let noun = match groups_of_kind.as_slice() {
            [one] if one.eq_ignore_ascii_case("npc") => "NPCs".to_string(),
            [one] => facet_label("creature_group", one).to_lowercase(),
            _ => self.kind.label().to_lowercase(),
        };
        let cantrips = self
            .facets
            .iter()
            .any(|(field, value)| is_cantrips(field, value));
        // Values of one field read as one phrase joined by "or" (`Evocation or Illusion`), as the
        // engine matches them: a spell has one school, so any of them keeps it.
        let mut groups: Vec<(&str, Vec<String>)> = Vec::new();
        for (field, value) in &self.facets {
            // Prices follow the noun.
            if field == "creature_group" || field == "price_band" {
                continue;
            }
            let phrase = facet_phrase(field, value);
            match groups.iter_mut().find(|(name, _)| name == field) {
                Some((_, phrases)) => phrases.push(phrase),
                None => groups.push((field, vec![phrase])),
            }
        }
        // A run of ratings reads as the range it is: `CR 5 to 8`.
        if let Some((_, phrases)) = groups.iter_mut().find(|(field, _)| *field == "cr") {
            let ratings: Vec<String> = self
                .facets
                .iter()
                .filter(|(field, _)| field == "cr")
                .map(|(_, value)| value.clone())
                .collect();
            if let Some(range) = crate::rating::range_label(&ratings) {
                *phrases = vec![format!("CR {range}")];
            }
        }
        // Numbers lead so the phrase reads as a qualifier on the noun (`CR 10 Dragon creatures`),
        // a size or a slot goes before the other qualities (`Large Undead creatures`), and a class
        // comes last, next to the noun (`Evocation Wizard spells`).
        let rank = |field: &str, phrases: &[String]| -> u8 {
            if field == "class" {
                3
            } else if numeric_facet_name(field).is_some()
                && !phrases.iter().any(|p| p == "Cantrips")
            {
                0
            } else if field == "size" || field == "slot" {
                1
            } else {
                2
            }
        };
        cast_iron_sort::sort_by_key(&mut groups, |(field, phrases)| rank(field, phrases));
        let facets: Vec<String> = groups
            .into_iter()
            .map(|(_, phrases)| phrases.join(" or "))
            .collect();
        let mut phrase = if facets.is_empty() {
            noun
        } else if (self.kind == EntryKind::Item
            && self
                .facets
                .iter()
                .any(|(field, _)| field == "item_category"))
            || cantrips
            || (self.kind == EntryKind::Race
                && self.facets.iter().any(|(field, _)| field == "race_group"))
            || (self.kind == EntryKind::ClassOption
                && self.facets.iter().any(|(field, _)| field == "group"))
            || (self.kind == EntryKind::Deity
                && self.facets.iter().any(|(field, _)| field == "pantheon"))
        {
            facets.join(" ")
        } else {
            format!("{} {noun}", facets.join(" "))
        };
        let prices: Vec<String> = self
            .facets
            .iter()
            .filter(|(field, _)| field == "price_band")
            .map(|(field, value)| facet_label(field, value).to_lowercase())
            .collect();
        if !prices.is_empty() {
            phrase = format!("{phrase} priced {}", prices.join(" or "));
        }
        if let Some(title) = &self.source_title {
            phrase = format!("{phrase} in {title}");
        }
        phrase
    }

    /// The field's placeholder and accessible name: `Search feats`, `Search Combat feats`.
    pub fn placeholder(&self) -> String {
        format!("Search {}", self.phrase())
    }

    /// The text of the pill: `Feats`, `Combat feats`.
    pub fn label(&self) -> String {
        upper_first(&self.phrase())
    }

    /// The results page's count line with the scope named: `12 results in Combat feats`,
    /// `18 results in Feats`.
    pub fn results_line(&self, results: &str) -> String {
        format!("{results} in {}", self.label())
    }

    /// The control that widens a facet scope back to the whole kind: `Show all feats`.
    pub fn show_all_label(&self) -> String {
        format!("Show all {}", self.kind.label().to_lowercase())
    }

    /// The accessible name of the pill's remove control. It contains the visible text.
    pub fn remove_label(&self) -> String {
        format!("Remove scope: {}", self.label())
    }

    /// The engine filters that carry the scope.
    pub fn filters(&self) -> Filters {
        Filters {
            kinds: vec![self.kind.slug().to_string()],
            sources: self.source.iter().cloned().collect(),
            facets: self.facets.clone(),
        }
    }

    /// The results page for `q` with this scope applied.
    pub fn route(&self, q: impl Into<String>) -> Route {
        Route::Search {
            q: q.into(),
            kinds: vec![self.kind],
            sources: self.source.iter().cloned().collect(),
            facets: self.facets.clone(),
            linked: None,
            sections: false,
        }
    }
}

/// The scope as a Filter-role pill with a 44 px remove target. The whole pill is the button, so
/// the visible text and the cross are one target and one accessible name.
#[component]
pub fn ScopePill(scope: Scope, on_remove: Callback<()>) -> impl IntoView {
    view! {
        <FilterPill label=scope.label() name=scope.remove_label() on_remove=on_remove />
    }
}

/// One Filter-role pill. `label` is what the reader sees and `name` is the accessible name, which
/// must contain it. The list page's book filter uses it with `Remove filter: {Book}`; search's
/// scope uses [`ScopePill`].
#[component]
pub fn FilterPill(label: String, name: String, on_remove: Callback<()>) -> impl IntoView {
    view! {
        <button class="scope-pill" type="button" aria-label=name on:click=move |_| on_remove.run(())>
            <span>{label}</span>
            {icons::close()}
        </button>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scope(kind: EntryKind, facets: Vec<(String, String)>) -> Scope {
        Scope {
            kind,
            facets,
            source: None,
            source_title: None,
        }
    }

    fn feats() -> Scope {
        scope(EntryKind::Feat, Vec::new())
    }

    fn combat_feats() -> Scope {
        scope(EntryKind::Feat, vec![("feat_type".into(), "combat".into())])
    }

    fn combat_feats_cased() -> Scope {
        scope(EntryKind::Feat, vec![("feat_type".into(), "Combat".into())])
    }

    fn core_feats() -> Scope {
        let mut scope = scope(EntryKind::Feat, Vec::new());
        scope.source = Some("core-rulebook".into());
        scope.source_title = Some("Core Rulebook".into());
        scope
    }

    #[test]
    fn a_kind_page_scopes_the_search_to_its_kind_and_no_other_page_does() {
        assert_eq!(
            Scope::of_page(&Route::browse_kind(EntryKind::Feat)),
            Some(feats())
        );
        // A letter group is still the same list.
        assert_eq!(
            Scope::of_page(&Route::browse_kind_letter(EntryKind::Feat, 'B')),
            Some(feats())
        );
        // A facet that narrows the list narrows the search, and a letter does not.
        assert_eq!(
            Scope::of_page(&Route::browse_kind_facets(
                EntryKind::Feat,
                vec![("feat_type".into(), "Combat".into())]
            )),
            Some(combat_feats_cased())
        );
        assert_eq!(
            Scope::of_page(
                &Route::browse_kind_facets(
                    EntryKind::Feat,
                    vec![("feat_type".into(), "Combat".into())]
                )
                .with_letter('C')
            ),
            Some(combat_feats_cased())
        );
        // A facet the kind does not have is not a scope.
        assert_eq!(
            Scope::of_page(&Route::browse_kind_facets(
                EntryKind::Feat,
                vec![("school".into(), "evocation".into())]
            )),
            Some(feats())
        );
        for route in [
            Route::Home,
            Route::books(),
            Route::Settings,
            Route::search("fire"),
            Route::browse_kind(EntryKind::Rule),
        ] {
            assert_eq!(Scope::of_page(&route), None, "{route:?}");
        }
    }

    #[test]
    fn a_class_option_group_a_race_and_an_affliction_type_are_scopes_like_any_facet() {
        crate::views::search::register_facet_titles(
            "group",
            [("rage-power".to_string(), "Rage powers".to_string())],
        );
        crate::views::search::register_facet_titles(
            "racial_trait_race",
            [("dwarf".to_string(), "Dwarf".to_string())],
        );
        let rage = Route::browse_kind_facets(
            EntryKind::ClassOption,
            vec![("group".into(), "rage-power".into())],
        );
        let rage = Scope::of_page(&rage).unwrap();
        assert_eq!(
            rage.facets,
            [("group".to_string(), "rage-power".to_string())]
        );
        // The group's label names the kind, so it takes no noun after it.
        assert_eq!(rage.placeholder(), "Search Rage powers");
        assert_eq!(rage.label(), "Rage powers");
        assert_eq!(rage.remove_label(), "Remove scope: Rage powers");
        assert_eq!(rage.results_line("12 results"), "12 results in Rage powers");
        assert_eq!(rage.show_all_label(), "Show all class options");

        let dwarf = Route::browse_kind_facets(
            EntryKind::RacialTrait,
            vec![("racial_trait_race".into(), "dwarf".into())],
        );
        let dwarf = Scope::of_page(&dwarf).unwrap();
        assert_eq!(dwarf.placeholder(), "Search Dwarf racial traits");
        assert_eq!(dwarf.label(), "Dwarf racial traits");
        assert_eq!(dwarf.remove_label(), "Remove scope: Dwarf racial traits");

        let disease = Route::browse_kind_facets(
            EntryKind::Affliction,
            vec![("affliction_type".into(), "disease".into())],
        );
        let disease = Scope::of_page(&disease).unwrap();
        assert_eq!(disease.placeholder(), "Search Disease afflictions");
        assert_eq!(disease.show_all_label(), "Show all afflictions");
    }

    #[test]
    fn feat_chains_scope_the_search_to_feats() {
        let feats = scope(EntryKind::Feat, Vec::new());
        assert_eq!(Scope::of_page(&Route::feat_chains()), Some(feats.clone()));
        assert_eq!(
            Scope::of_page(&Route::FeatChains {
                open: Some(cast_iron_schema::EntryId::parse("ref/feat/power-attack").unwrap())
            }),
            Some(feats.clone())
        );
        assert_eq!(feats.placeholder(), "Search feats");
        assert_eq!(feats.remove_label(), "Remove scope: Feats");
    }

    #[test]
    fn the_spell_hub_and_a_class_list_scope_the_search_to_spells() {
        let spells = scope(EntryKind::Spell, Vec::new());
        assert_eq!(Scope::of_page(&Route::Spells), Some(spells.clone()));
        assert_eq!(spells.placeholder(), "Search spells");

        // A class list names its class; the level is not part of the scope, because the index
        // cannot pair a class with a level.
        let wizard = Route::spell_list("Wizard", Some(3));
        let scope_of = Scope::of_page(&wizard).unwrap();
        assert_eq!(
            scope_of.facets,
            [("class".to_string(), "Wizard".to_string())]
        );
        assert_eq!(scope_of.placeholder(), "Search Wizard spells");
        assert_eq!(
            Scope::of_page(&Route::spell_list("Wizard", None)),
            Some(scope_of)
        );

        // Chosen schools come first and several read as one phrase, in the order chosen.
        let narrowed = Route::SpellList {
            class: "Elementalist Wizard".into(),
            level: Some(5),
            facets: vec![
                ("school".into(), "evocation".into()),
                // Search has no field for a save.
                ("save".into(), "will".into()),
                ("school".into(), "conjuration".into()),
            ],
            name: String::new(),
        };
        let narrowed = Scope::of_page(&narrowed).unwrap();
        assert_eq!(
            narrowed.placeholder(),
            "Search Evocation or Conjuration Elementalist Wizard spells"
        );
        assert_eq!(
            narrowed.filters().facets,
            [
                ("school".to_string(), "evocation".to_string()),
                ("school".to_string(), "conjuration".to_string()),
                ("class".to_string(), "Elementalist Wizard".to_string()),
            ]
        );
    }

    #[test]
    fn the_field_names_the_scope() {
        assert_eq!(feats().placeholder(), "Search feats");
        assert_eq!(combat_feats().placeholder(), "Search Combat feats");
        let prestige = Scope::of_page(&Route::browse_kind(EntryKind::PrestigeClass)).unwrap();
        assert_eq!(prestige.placeholder(), "Search prestige classes");
    }

    #[test]
    fn a_menu_value_reads_after_search_for_every_kind() {
        let scope = |kind, field: &str, value: &str| {
            self::scope(kind, vec![(field.to_string(), value.to_string())])
        };
        assert_eq!(
            scope(EntryKind::Spell, "school", "evocation").placeholder(),
            "Search Evocation spells"
        );
        assert_eq!(
            scope(EntryKind::Trait, "trait_category", "Combat").placeholder(),
            "Search Combat traits"
        );
        assert_eq!(
            scope(EntryKind::Archetype, "archetype_class", "wizard").placeholder(),
            "Search Wizard archetypes"
        );
        // A category names the items itself, so the kind is not said twice.
        let cheap = scope(EntryKind::Item, "price_band", "0-1");
        assert_eq!(cheap.placeholder(), "Search items priced up to 1 gp");
        let rods = scope(EntryKind::Item, "item_category", "Rods");
        assert_eq!(rods.placeholder(), "Search Rods");
        assert_eq!(rods.label(), "Rods");
        assert_eq!(rods.show_all_label(), "Show all items");
        assert_eq!(rods.results_line("4 results"), "4 results in Rods");
    }

    #[test]
    fn a_numeric_facet_keeps_its_field_name_before_the_other_facets() {
        // One facet: a bare `10` would read like a count, so it says CR.
        let cr10 = scope(EntryKind::Creature, vec![("cr".into(), "10".into())]);
        assert_eq!(cr10.placeholder(), "Search CR 10 creatures");
        assert_eq!(cr10.label(), "CR 10 creatures");

        // Two facets: the numeric one leads, the type keeps its title-case menu label.
        let dragon_cr10 = scope(
            EntryKind::Creature,
            vec![
                ("creature_type".into(), "dragon".into()),
                ("cr".into(), "10".into()),
            ],
        );
        assert_eq!(dragon_cr10.placeholder(), "Search CR 10 Dragon creatures");
        assert_eq!(dragon_cr10.label(), "CR 10 Dragon creatures");
        assert_eq!(
            dragon_cr10.results_line("17 results"),
            "17 results in CR 10 Dragon creatures"
        );

        // A book source still comes after the facets and names the book.
        let mut in_book = dragon_cr10;
        in_book.source = Some("bestiary".into());
        in_book.source_title = Some("Bestiary".into());
        assert_eq!(
            in_book.placeholder(),
            "Search CR 10 Dragon creatures in Bestiary"
        );
        assert_eq!(in_book.label(), "CR 10 Dragon creatures in Bestiary");
        assert_eq!(in_book.show_all_label(), "Show all creatures");
    }

    #[test]
    fn a_creature_scope_reads_as_a_phrase_with_its_range_its_size_and_its_noun() {
        let facet = |field: &str, value: &str| (field.to_string(), value.to_string());
        let ratings = ["5", "6", "7", "8"].map(|value| facet("cr", value));
        let mut facets = vec![facet("creature_type", "undead")];
        facets.extend(ratings);
        facets.push(facet("size", "large"));
        assert_eq!(
            scope(EntryKind::Creature, facets.clone()).label(),
            "CR 5 to 8 Large Undead creatures"
        );
        facets.push(facet("creature_group", "monster"));
        assert_eq!(
            scope(EntryKind::Creature, facets).label(),
            "CR 5 to 8 Large Undead monsters"
        );
        let npcs = scope(EntryKind::Creature, vec![facet("creature_group", "npc")]);
        assert_eq!(npcs.placeholder(), "Search NPCs");
        assert_eq!(npcs.show_all_label(), "Show all creatures");
        // Both groups are every creature, and ratings with a gap are listed one by one.
        let both = vec![
            facet("creature_group", "npc"),
            facet("creature_group", "monster"),
            facet("cr", "1"),
            facet("cr", "3"),
        ];
        assert_eq!(
            scope(EntryKind::Creature, both).label(),
            "CR 1 or CR 3 creatures"
        );
    }

    #[test]
    fn a_spell_level_facet_says_level() {
        let level_5 = scope(EntryKind::Spell, vec![("spell_level".into(), "5".into())]);
        assert_eq!(level_5.placeholder(), "Search Level 5 spells");
        assert_eq!(level_5.label(), "Level 5 spells");
        assert_eq!(
            level_5.results_line("12 results"),
            "12 results in Level 5 spells"
        );

        // The prefix table covers every numeric facet, not only CR.
        assert_eq!(numeric_facet_name("cr"), Some("CR"));
        assert_eq!(numeric_facet_name("spell_level"), Some("Level"));
        assert_eq!(numeric_facet_name("school"), None);
    }

    #[test]
    fn a_cantrip_facet_names_the_category_without_repeating_the_kind() {
        let cantrips = scope(EntryKind::Spell, vec![("spell_level".into(), "0".into())]);
        assert_eq!(cantrips.placeholder(), "Search Cantrips");
        assert_eq!(cantrips.label(), "Cantrips");
        assert_eq!(
            cantrips.results_line("18 results"),
            "18 results in Cantrips"
        );
        // The stored value stays `0` for the route and the engine filter.
        assert_eq!(
            cantrips.filters().facets,
            [("spell_level".to_string(), "0".to_string())]
        );

        // Another facet reads before the word, and the kind noun still stays out.
        let evocation_cantrips = scope(
            EntryKind::Spell,
            vec![
                ("school".into(), "evocation".into()),
                ("spell_level".into(), "0".into()),
            ],
        );
        assert_eq!(
            evocation_cantrips.placeholder(),
            "Search Evocation Cantrips"
        );
        assert_eq!(evocation_cantrips.label(), "Evocation Cantrips");
    }

    #[test]
    fn race_groups_already_name_the_kind() {
        for (group, label) in [
            ("core_race", "Core races (Advanced Race Guide)"),
            ("featured_race", "Featured races"),
            ("uncommon_race", "Uncommon races"),
            ("other_race", "Other races"),
        ] {
            let group_scope = scope(EntryKind::Race, vec![("race_group".into(), group.into())]);
            assert_eq!(group_scope.label(), label);
            assert_eq!(group_scope.placeholder(), format!("Search {label}"));
        }
    }

    #[test]
    fn the_pill_names_the_scope_and_its_remove_control_repeats_that_name() {
        assert_eq!(feats().label(), "Feats");
        assert_eq!(combat_feats().label(), "Combat feats");
        assert_eq!(feats().remove_label(), "Remove scope: Feats");
        assert_eq!(combat_feats().remove_label(), "Remove scope: Combat feats");
        // The visible text is part of the accessible name (WCAG 2.5.3).
        assert!(
            combat_feats()
                .remove_label()
                .contains(&combat_feats().label())
        );
    }

    #[test]
    fn the_results_line_names_the_scope_and_the_widening_control_names_the_kind() {
        assert_eq!(
            combat_feats().results_line("12 results"),
            "12 results in Combat feats"
        );
        assert_eq!(feats().results_line("18 results"), "18 results in Feats");
        assert_eq!(feats().results_line("No results"), "No results in Feats");
        assert_eq!(combat_feats().show_all_label(), "Show all feats");
        let prestige = Scope::of_page(&Route::browse_kind(EntryKind::PrestigeClass)).unwrap();
        assert_eq!(prestige.show_all_label(), "Show all prestige classes");
    }

    #[test]
    fn the_scope_becomes_engine_filters_and_a_results_route() {
        let filters = combat_feats().filters();
        assert_eq!(filters.kinds, ["feat"]);
        assert_eq!(filters.facets, [("feat_type".into(), "combat".into())]);
        assert!(filters.sources.is_empty());
        assert_eq!(
            feats().route("grapple"),
            Route::Search {
                q: "grapple".into(),
                kinds: vec![EntryKind::Feat],
                sources: Vec::new(),
                facets: Vec::new(),
                linked: None,
                sections: false,
            }
        );
        assert_eq!(
            combat_feats().route("grapple").href(),
            "#/search?q=grapple&kind=feat&facet=feat_type:combat"
        );
    }

    #[test]
    fn a_results_page_shows_a_scope_only_for_exactly_one_kind() {
        assert_eq!(
            Scope::of_search(&[EntryKind::Feat], &[], &[]),
            Some(feats())
        );
        assert_eq!(
            Scope::of_search(
                &[EntryKind::Feat],
                &[("feat_type".into(), "combat".into())],
                &[]
            ),
            Some(combat_feats())
        );
        assert_eq!(Scope::of_search(&[], &[], &[]), None);
        assert_eq!(
            Scope::of_search(&[EntryKind::Feat, EntryKind::Spell], &[], &[]),
            None
        );
        // One publication narrows the scope too; several do not.
        let mut book = feats();
        book.source = Some("core-rulebook".into());
        assert_eq!(
            Scope::of_search(&[EntryKind::Feat], &[], &["core-rulebook".into()]),
            Some(book)
        );
        assert_eq!(
            Scope::of_search(
                &[EntryKind::Feat],
                &[],
                &["core-rulebook".into(), "bestiary".into()]
            ),
            None
        );
    }

    #[test]
    fn the_route_a_scope_makes_gives_the_same_scope_back() {
        let route = combat_feats().route("x");
        let Route::Search {
            kinds,
            facets,
            sources,
            ..
        } = Route::parse(&route.href())
        else {
            panic!("not a search route");
        };
        assert_eq!(
            Scope::of_search(&kinds, &facets, &sources),
            Some(combat_feats())
        );
    }

    #[test]
    fn a_book_filter_scopes_quick_search_to_the_kind_and_the_book() {
        let route = Route::browse_kind(EntryKind::Feat).with_source(Some("core-rulebook".into()));
        let page = Scope::of_page(&route).unwrap();
        assert_eq!(page.source.as_deref(), Some("core-rulebook"));
        // Quick search fills the title from the library; the pill then names the book.
        let named = page.with_source_title(Some("Core Rulebook".into()));
        assert_eq!(named, core_feats());
        assert_eq!(named.label(), "Feats in Core Rulebook");
        assert_eq!(named.placeholder(), "Search feats in Core Rulebook");
        assert_eq!(named.remove_label(), "Remove scope: Feats in Core Rulebook");
        assert_eq!(named.filters().sources, ["core-rulebook"]);
        assert_eq!(
            named.route("grapple").href(),
            "#/search?q=grapple&kind=feat&source=core-rulebook"
        );
    }
}
