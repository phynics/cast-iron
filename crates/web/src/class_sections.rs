//! The sections of a class page, for its section switcher (#170, part A).
//!
//! A class page is one long document. The switcher is a sticky bar of links that jump to the
//! start of a section; the whole page stays in the document (Find in page, screen readers). The
//! stops are **Overview · Requirements · Table · Features · Options · Archetypes · Favored · Spells**, and a
//! class shows only the stops it has:
//!
//! | Stop | Where it starts |
//! |---|---|
//! | Overview | the top of the page: title, summary card, introduction |
//! | Requirements | the top-level heading `Requirements` (a prestige class; #443) |
//! | Table | the top-level heading that the class's progression table follows (#918) |
//! | Features | the first top-level heading after the table that begins `Class Features`, or the first paragraph after the table when its heading is the only one |
//! | Options | the section that the page draws before Archetypes, when the class has an option group (#739) |
//! | Archetypes | the top-level heading `Archetypes` |
//! | Favored | the top-level heading `Favored Class Bonuses`; without it, the race list that the page draws when a race prints an option for the class (#942) |
//! | Spells | the `Spell list` panel, which exists when the class has a spell list |
//!
//! The mapping reads the headings that the corpus already types, so no entry id, anchor or
//! stored file changes (rule 3). A stop has no entry when its heading is missing.

use crate::views::progression;
use cast_iron_schema::{Block, headings::keyed_headings, headings::plain_text};

/// A stop after Overview. Overview is the page itself, so it has no value of its own: the route
/// of the Overview link has no `s=`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Section {
    Requirements,
    /// The class table: base attack bonus, saves and Special by level (#918).
    Table,
    Features,
    /// The selectable abilities of the class's option groups (#739). It has no body heading: the
    /// page draws the section, so the stop exists when the class has a group.
    Options,
    Archetypes,
    FavoredClassBonuses,
    Spells,
}

impl Section {
    /// The stops in the order the switcher shows them, after Overview.
    pub const ALL: [Section; 7] = [
        Section::Requirements,
        Section::Table,
        Section::Features,
        Section::Options,
        Section::Archetypes,
        Section::FavoredClassBonuses,
        Section::Spells,
    ];

    /// The `s=` value of the address, and the `data-class-section` of the target element.
    pub fn slug(self) -> &'static str {
        match self {
            Section::Requirements => "requirements",
            Section::Table => "table",
            Section::Features => "features",
            Section::Options => "options",
            Section::Archetypes => "archetypes",
            Section::FavoredClassBonuses => "favored-class-bonuses",
            Section::Spells => "spells",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Section::Requirements => "Requirements",
            Section::Table => "Table",
            Section::Features => "Features",
            Section::Options => "Options",
            Section::Archetypes => "Archetypes",
            Section::FavoredClassBonuses => "Favored",
            Section::Spells => "Spells",
        }
    }

    /// `overview` and an unknown value read as no section: the page opens at the top.
    pub fn from_slug(slug: &str) -> Option<Section> {
        Section::ALL
            .into_iter()
            .find(|section| section.slug().eq_ignore_ascii_case(slug.trim()))
    }
}

/// The sections that one class page has.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Sections {
    /// The heading key where Requirements starts.
    requirements: Option<String>,
    /// The heading key (the `h-` id without its prefix) of the class table.
    table: Option<String>,
    /// The heading key where Features starts.
    features: Option<String>,
    /// The index in the body of the paragraph where Features starts, on a page whose one
    /// `Class Features` heading has the table right under it: the heading is the table's.
    features_lead: Option<usize>,
    /// The heading key where Archetypes starts.
    archetypes: Option<String>,
    /// The heading key where Favored Class Bonuses starts.
    favored_class_bonuses: Option<String>,
    /// Whether the page has a `Spell list` panel to jump to.
    spells: bool,
    /// Whether the class has an option group, and so the page draws the Options section.
    options: bool,
    /// Whether the page lists the races that have an option for the class (#942).
    race_list: bool,
}

/// How many stops, Overview included, a switcher needs. A page with only Overview and Features
/// is short, and two segments would add a jump it hardly needs; it keeps whatever contents
/// disclosure it has. Every class of the corpus has a table, so every class page gets the bar. A prestige class has Requirements as well, so it gets the bar: its
/// introduction can run to 2,000 px at 390 px before the Requirements (#443).
const MIN_STOPS: usize = 3;

impl Sections {
    /// Reads the stops from the body that the page renders. `body` must be the slice that the
    /// renderer gets, because the heading keys are numbered across it. `has_spell_list` is true
    /// when the page draws a `Spell list` panel.
    pub fn read(body: &[Block], has_spell_list: bool) -> Self {
        let headings: Vec<(u8, String, String)> = keyed_headings(body)
            .into_iter()
            .filter_map(|(block, key)| match block {
                Block::Heading { level, content, .. } => Some((*level, plain_text(content), key?)),
                _ => None,
            })
            .collect();
        // The stops are headings of the shallowest level: an archetype printed under
        // `Archetypes` has its own `Class Features` heading further down.
        let top = headings.iter().map(|(level, ..)| *level).min();
        let top_level = |wanted: &dyn Fn(&str) -> bool| {
            headings
                .iter()
                .find(|(level, title, _)| Some(*level) == top && wanted(&title.to_lowercase()))
                .map(|(.., key)| key.clone())
        };
        let (table, features, features_lead) = table_and_features(body, top);
        Self {
            requirements: top_level(&|title| title.trim() == "requirements"),
            table,
            features,
            features_lead,
            archetypes: top_level(&|title| title.trim() == "archetypes"),
            favored_class_bonuses: top_level(&|title| title.trim() == "favored class bonuses"),
            spells: has_spell_list,
            options: false,
            race_list: false,
        }
    }

    /// The same stops, plus Options when the class has at least one option group.
    pub fn with_options(mut self, has_option_group: bool) -> Self {
        self.options = has_option_group;
        self
    }

    /// The same stops, plus Favored when the page lists races for the class.
    pub fn with_race_list(mut self, has_race_list: bool) -> Self {
        self.race_list = has_race_list;
        self
    }

    /// The heading key of the Favored Class Bonuses section.
    pub fn favored_key(&self) -> Option<&str> {
        self.favored_class_bonuses.as_deref()
    }

    /// The heading key of the Archetypes section, whether or not the page has a switcher.
    pub fn archetypes_key(&self) -> Option<&str> {
        self.archetypes.as_deref()
    }

    /// The index in the body of the paragraph where Features starts, when no heading does.
    pub fn features_lead(&self) -> Option<usize> {
        self.features_lead
    }

    pub fn has(&self, section: Section) -> bool {
        match section {
            Section::Requirements => self.requirements.is_some(),
            Section::Table => self.table.is_some(),
            Section::Features => self.features.is_some() || self.features_lead.is_some(),
            Section::Options => self.options,
            Section::Archetypes => self.archetypes.is_some(),
            Section::FavoredClassBonuses => self.favored_class_bonuses.is_some() || self.race_list,
            Section::Spells => self.spells,
        }
    }

    /// The stops after Overview that this class has, in switcher order.
    pub fn present(&self) -> Vec<Section> {
        Section::ALL
            .into_iter()
            .filter(|section| self.has(*section))
            .collect()
    }

    /// Whether the page gets a switcher. When it does not, the page keeps its contents disclosure.
    pub fn worth_a_switcher(&self) -> bool {
        self.present().len() + 1 >= MIN_STOPS
    }

    /// `(heading key, section)` of each body heading that a stop starts at, for the renderer.
    /// Spells has no body heading: its target is the panel. Features can start at a paragraph: see
    /// [`Self::features_lead`].
    pub fn body_marks(&self) -> Vec<(String, Section)> {
        [
            (self.requirements.as_ref(), Section::Requirements),
            (self.table.as_ref(), Section::Table),
            (self.features.as_ref(), Section::Features),
            (self.archetypes.as_ref(), Section::Archetypes),
            (
                self.favored_class_bonuses.as_ref(),
                Section::FavoredClassBonuses,
            ),
        ]
        .into_iter()
        .filter_map(|(key, section)| Some((key?.clone(), section)))
        .collect()
    }
}

/// Where the class table and Features start: `(table key, features key, features paragraph)`.
///
/// The corpus prints the table right under a top-level heading: its own (`Class Table`, `Class
/// Features and Spells Per Day`), with `Class Features` further down, or the page's only `Class
/// Features`. In the second case the heading and the table are the Table stop, and Features starts
/// at the paragraph after the table, so each stop has its own part of the page.
fn table_and_features(
    body: &[Block],
    top: Option<u8>,
) -> (Option<String>, Option<String>, Option<usize>) {
    let keyed = keyed_headings(body);
    let key_at = |index: usize| match body.get(index) {
        Some(block @ Block::Heading { level, .. }) if Some(*level) == top => keyed
            .iter()
            .find(|(found, _)| std::ptr::eq(*found, block))
            .and_then(|(_, key)| key.clone()),
        _ => None,
    };
    let features_from = |from: usize| {
        (from..body.len()).find_map(|index| match &body[index] {
            Block::Heading { content, .. }
                if plain_text(content)
                    .trim()
                    .to_lowercase()
                    .starts_with("class features") =>
            {
                key_at(index)
            }
            _ => None,
        })
    };
    let table = body
        .iter()
        .position(
            |block| matches!(block, Block::Table(table) if progression::split(table).is_some()),
        )
        .and_then(|at| Some((at, key_at(at.checked_sub(1)?)?)));
    let Some((at, table)) = table else {
        return (None, features_from(0), None);
    };
    if let Some(features) = features_from(at) {
        return (Some(table), Some(features), None);
    }
    match (features_from(0), body.get(at + 1)) {
        (Some(only), Some(Block::Paragraph { .. })) if only == table => {
            (Some(table), None, Some(at + 1))
        }
        // Nothing after the table to jump to: the one heading is the Features stop, and it
        // reaches the table as well.
        (Some(only), _) if only == table => (None, Some(only), None),
        (features, _) => (Some(table), features, None),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cast_iron_schema::Inline;

    fn h(level: u8, title: &str, anchor: Option<&str>) -> Block {
        Block::Heading {
            level,
            anchor: anchor.map(String::from),
            content: vec![Inline::text(title)],
        }
    }

    fn p(text: &str) -> Block {
        Block::Paragraph {
            style: cast_iron_schema::ParagraphStyle::Normal,
            content: vec![Inline::text(text)],
        }
    }

    /// A caster's body in the corpus's shape: features, capstones, archetypes (each with its own
    /// deeper headings), the matrix and the favored class bonuses.
    fn wizard() -> Vec<Block> {
        vec![
            p("Role: ..."),
            h(
                2,
                "Class Features and Spells Per Day",
                Some("class-features"),
            ),
            h(3, "Arcane Bond (Ex or Sp)", Some("arcane-bond")),
            h(2, "Alternate Capstones", None),
            h(2, "Archetypes", None),
            h(3, "Class Features", None),
            h(2, "Archetypes by Feature", None),
            h(2, "Favored Class Bonuses", None),
        ]
    }

    fn class_table() -> Block {
        let row = |cells: [&str; 3], header| cast_iron_schema::TableRow {
            cells: cells
                .into_iter()
                .map(|text| cast_iron_schema::TableCell {
                    header,
                    colspan: 1,
                    rowspan: 1,
                    content: vec![Inline::text(text)],
                })
                .collect(),
        };
        Block::Table(cast_iron_schema::Table {
            caption: vec![],
            head: vec![row(["Level", "Base Attack Bonus", "Special"], true)],
            body: vec![row(["1st", "+0", "Sneak attack"], false)],
            foot: vec![],
        })
    }

    #[test]
    fn a_table_with_its_own_heading_is_a_stop_before_features() {
        for title in ["Class Table", "Class Features and Spells Per Day"] {
            let body = vec![
                p("Role: ..."),
                h(3, title, Some("the-table")),
                class_table(),
                h(3, "Spells Known", None),
                h(3, "Class Features", Some("class-features")),
                h(4, "Sneak Attack", None),
            ];
            let sections = Sections::read(&body, false);
            assert_eq!(sections.present(), [Section::Table, Section::Features]);
            assert!(sections.worth_a_switcher());
            assert_eq!(sections.features_lead(), None);
            assert_eq!(
                sections.body_marks(),
                [
                    ("the-table".to_string(), Section::Table),
                    ("class-features".to_string(), Section::Features),
                ],
                "{title}"
            );
        }
    }

    #[test]
    fn a_heading_shared_with_the_table_is_the_table_stop_and_features_starts_after_it() {
        let mut body = vec![
            h(3, "Class Features", Some("class-features")),
            class_table(),
            p("All of the following are class features."),
            h(3, "Archetypes", None),
        ];
        let sections = Sections::read(&body, false);
        assert_eq!(
            sections.present(),
            [Section::Table, Section::Features, Section::Archetypes]
        );
        assert_eq!(sections.features_lead(), Some(2));
        assert_eq!(
            sections.body_marks()[0],
            ("class-features".to_string(), Section::Table)
        );
        // With no text after the table, the heading stays the Features stop.
        body.remove(2);
        let sections = Sections::read(&body, false);
        assert_eq!(sections.present(), [Section::Features, Section::Archetypes]);
        assert_eq!(sections.features_lead(), None);
    }

    #[test]
    fn a_class_without_a_class_table_has_no_table_stop() {
        assert!(!Sections::read(&wizard(), true).has(Section::Table));
        // A table under a deeper heading is not the page's class table.
        let body = vec![
            h(2, "Class Features", None),
            h(3, "Companion", None),
            class_table(),
        ];
        let sections = Sections::read(&body, false);
        assert!(!sections.has(Section::Table));
        assert!(sections.has(Section::Features));
    }

    #[test]
    fn a_caster_has_every_stop() {
        let sections = Sections::read(&wizard(), true);
        assert_eq!(
            sections.present(),
            [
                Section::Features,
                Section::Archetypes,
                Section::FavoredClassBonuses,
                Section::Spells
            ]
        );
        assert!(sections.worth_a_switcher());
    }

    #[test]
    fn a_non_caster_has_no_spells_stop() {
        let sections = Sections::read(&wizard(), false);
        assert_eq!(
            sections.present(),
            [
                Section::Features,
                Section::Archetypes,
                Section::FavoredClassBonuses
            ]
        );
        assert!(!sections.has(Section::Spells));
        assert!(sections.worth_a_switcher());
    }

    #[test]
    fn the_stops_start_at_the_top_level_headings_not_an_archetypes_own() {
        // The deeper `Class Features` under `Archetypes` is not the Features stop, and
        // `Archetypes by Feature` is not the Archetypes stop.
        let marks = Sections::read(&wizard(), true).body_marks();
        assert_eq!(
            marks,
            [
                ("class-features".to_string(), Section::Features),
                ("sec-archetypes".to_string(), Section::Archetypes),
                (
                    "sec-favored-class-bonuses".to_string(),
                    Section::FavoredClassBonuses
                ),
            ]
        );
    }

    #[test]
    fn the_first_class_features_heading_wins() {
        let body = vec![
            h(2, "Class Features", Some("a")),
            h(2, "Class Features and Spells Per Day", Some("b")),
        ];
        assert_eq!(
            Sections::read(&body, false).body_marks(),
            [("a".to_string(), Section::Features)]
        );
    }

    #[test]
    fn a_prestige_class_has_requirements_and_features() {
        // Requirements, Class Skills, Class Features: Overview, Requirements and Features are
        // three stops, so the page gets a switcher (#443).
        let prestige = vec![
            p("A long introduction."),
            h(3, "Requirements", Some("requirements")),
            h(3, "Class Skills", None),
            h(3, "Class Features", Some("class-features")),
        ];
        let sections = Sections::read(&prestige, false);
        assert_eq!(
            sections.present(),
            [Section::Requirements, Section::Features]
        );
        assert!(sections.worth_a_switcher());
        assert_eq!(
            sections.body_marks(),
            [
                ("requirements".to_string(), Section::Requirements),
                ("class-features".to_string(), Section::Features),
            ]
        );
    }

    #[test]
    fn requirements_is_a_stop_only_at_the_top_level_and_with_its_exact_title() {
        // A deeper `Requirements` (an archetype's, under a top-level heading) and a heading that
        // only mentions the word are not stops.
        let body = vec![
            h(2, "Class Features", None),
            h(3, "Requirements", None),
            h(2, "Requirements for Entry", None),
        ];
        let sections = Sections::read(&body, false);
        assert!(!sections.has(Section::Requirements));
        assert_eq!(sections.present(), [Section::Features]);
    }

    #[test]
    fn a_stop_without_its_heading_is_left_out() {
        // A prestige class without a Requirements heading has Overview and Features: too few for
        // a switcher.
        let prestige = vec![h(2, "Class Skills", None), h(2, "Class Features", None)];
        let sections = Sections::read(&prestige, false);
        assert_eq!(sections.present(), [Section::Features]);
        assert!(!sections.worth_a_switcher());
        // A body with no headings has no stops.
        let none = Sections::read(&[p("Only text")], false);
        assert!(none.present().is_empty());
        assert!(!none.worth_a_switcher());
        // A spell list without a Features heading is Overview and Spells: too few again.
        let list_only = Sections::read(&[p("text")], true);
        assert_eq!(list_only.present(), [Section::Spells]);
        assert!(!list_only.worth_a_switcher());
    }

    #[test]
    fn a_heading_that_only_mentions_the_words_is_not_a_stop() {
        let body = vec![
            h(2, "Favored Class Bonuses by Level", None),
            h(2, "Archetypes by Feature", None),
            h(2, "Using Class Features", None),
        ];
        assert!(Sections::read(&body, false).present().is_empty());
    }

    #[test]
    fn a_duplicate_heading_uses_its_own_key() {
        // The keys come from the shared numbering, so a repeated `Archetypes` stays distinct.
        let body = vec![
            h(2, "Archetypes", Some("archetypes")),
            h(2, "Archetypes", Some("archetypes")),
        ];
        assert_eq!(
            Sections::read(&body, false).body_marks(),
            [("archetypes".to_string(), Section::Archetypes)]
        );
    }

    #[test]
    fn options_is_a_stop_between_features_and_archetypes_when_the_class_has_a_group() {
        let sections = Sections::read(&wizard(), true).with_options(true);
        assert_eq!(
            sections.present(),
            [
                Section::Features,
                Section::Options,
                Section::Archetypes,
                Section::FavoredClassBonuses,
                Section::Spells
            ]
        );
        // It has no body heading to mark: the page draws the section.
        assert_eq!(sections.body_marks().len(), 3);
        let without = Sections::read(&wizard(), true);
        assert!(!without.has(Section::Options));
        assert_eq!(
            without.present(),
            [
                Section::Features,
                Section::Archetypes,
                Section::FavoredClassBonuses,
                Section::Spells
            ]
        );
    }

    #[test]
    fn a_race_list_makes_the_favored_stop_without_the_printed_heading() {
        let body = vec![h(2, "Class Features", Some("class-features"))];
        let sections = Sections::read(&body, true).with_race_list(true);
        assert_eq!(
            sections.present(),
            [
                Section::Features,
                Section::FavoredClassBonuses,
                Section::Spells
            ]
        );
        assert_eq!(sections.favored_key(), None);
        // The page draws the heading, so the body has none to mark.
        assert_eq!(sections.body_marks().len(), 1);
    }

    #[test]
    fn options_counts_towards_the_three_stops_a_switcher_needs() {
        // Overview, Features and Options are three stops: the page gets a bar. Without the group
        // the same page has two and keeps its contents disclosure.
        let body = vec![h(2, "Class Features", Some("class-features"))];
        assert!(!Sections::read(&body, false).worth_a_switcher());
        assert!(
            Sections::read(&body, false)
                .with_options(true)
                .worth_a_switcher()
        );
    }

    #[test]
    fn slugs_round_trip_and_overview_is_no_section() {
        for section in Section::ALL {
            assert_eq!(Section::from_slug(section.slug()), Some(section));
        }
        assert_eq!(Section::from_slug("Archetypes"), Some(Section::Archetypes));
        assert_eq!(Section::from_slug("OPTIONS"), Some(Section::Options));
        assert_eq!(Section::from_slug("overview"), None);
        assert_eq!(Section::from_slug(""), None);
        assert_eq!(Section::from_slug("nope"), None);
    }
}
