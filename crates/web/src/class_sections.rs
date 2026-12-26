//! The sections of a class page (#170, part A), and the rows of its index (#1083).
//!
//! A class page is one long document. Its index names every part and every feature and jumps to
//! them; the whole page stays in the document (Find in page, screen readers). Some parts have an
//! address of their own, `?s=<slug>`; the other headings have the anchor of the text, `?a=<key>`.
//! A class has only the sections it needs:
//!
//! | Section | Where it starts |
//! |---|---|
//! | Spells | the box with the spell list and its levels, when the class has a list (#1082) |
//! | Requirements | the top-level heading `Requirements` (a prestige class; #443) |
//! | Table | the top-level heading that the class's progression table follows (#918) |
//! | Spell table | right after the class table, when it has spell columns (#1159); the page draws it |
//! | Features | the first top-level heading after the table that begins `Class Features`, or the first paragraph after the table when its heading is the only one |
//! | Options | the section that the page draws before Archetypes, when the class has an option group (#739) |
//! | Archetypes | the top-level heading `Archetypes` |
//! | Favored | the top-level heading `Favored Class Bonuses`; without it, the race list that the page draws when a race prints an option for the class (#942) |
//!
//! The mapping reads the headings that the corpus already types, so no entry id, anchor or
//! stored file changes (rule 3). A section has no entry when its heading is missing.

use crate::bold_features::Named;
use crate::page_index::{Note, Row};
use crate::route::Stop;
use crate::views::{footnotes, progression};
use cast_iron_schema::headings::{feature_of, keyed_headings, plain_text, split_heading_tag};
use cast_iron_schema::{Block, FeatureFact};

/// A part of a class page with an address of its own. The top of the page has none: its route has
/// no `s=`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Section {
    /// The spell list box under the summary card. It is no row of the index, whose last line links
    /// to the list itself.
    Spells,
    Requirements,
    /// The class table: base attack bonus, saves and Special by level (#918).
    Table,
    /// The spells per day and the spells known or prepared (#1159). The page draws it.
    SpellTable,
    Features,
    /// The selectable abilities of the class's option groups (#739). It has no body heading: the
    /// page draws the section, so it exists when the class has a group.
    Options,
    Archetypes,
    FavoredClassBonuses,
}

impl Section {
    /// The sections in the order of the page.
    pub const ALL: [Section; 8] = [
        Section::Spells,
        Section::Requirements,
        Section::Table,
        Section::SpellTable,
        Section::Features,
        Section::Options,
        Section::Archetypes,
        Section::FavoredClassBonuses,
    ];

    /// The `s=` value of the address, and the `data-class-section` of the target element.
    pub fn slug(self) -> &'static str {
        match self {
            Section::Requirements => "requirements",
            Section::Table => "table",
            Section::SpellTable => "spell-table",
            Section::Features => "features",
            Section::Options => "options",
            Section::Archetypes => "archetypes",
            Section::FavoredClassBonuses => "favored-class-bonuses",
            Section::Spells => "spells",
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
    /// Whether the page has the spell list box to jump to.
    spells: bool,
    /// Whether the page draws the spell table.
    spell_table: bool,
    /// Whether the class has an option group, and so the page draws the Options section.
    options: bool,
    /// Whether the page lists the races that have an option for the class (#942).
    race_list: bool,
}

impl Sections {
    /// Reads the sections from the body that the page renders. `body` must be the slice that the
    /// renderer gets, because the heading keys are numbered across it. `has_spell_list` is true
    /// when the page draws the spell list box.
    pub fn read(body: &[Block], has_spell_list: bool) -> Self {
        let headings: Vec<(u8, String, String)> = keyed_headings(body)
            .into_iter()
            .filter_map(|(block, key)| match block {
                Block::Heading { level, content, .. } => Some((*level, plain_text(content), key?)),
                _ => None,
            })
            .collect();
        // A section starts at a heading of the shallowest level: an archetype printed under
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
            spell_table: false,
            options: false,
            race_list: false,
        }
    }

    /// The one section of a page that is no class and lists archetypes (#1064).
    pub fn with_archetypes_only(key: String) -> Self {
        Self {
            archetypes: Some(key),
            ..Self::default()
        }
    }

    /// The same sections, plus the spell table when the class prints one.
    pub fn with_spell_table(mut self, has_spell_table: bool) -> Self {
        self.spell_table = has_spell_table;
        self
    }

    /// The same sections, plus Options when the class has at least one option group.
    pub fn with_options(mut self, has_option_group: bool) -> Self {
        self.options = has_option_group;
        self
    }

    /// The same sections, plus Favored when the page lists races for the class.
    pub fn with_race_list(mut self, has_race_list: bool) -> Self {
        self.race_list = has_race_list;
        self
    }

    /// The heading key of the Favored Class Bonuses section.
    pub fn favored_key(&self) -> Option<&str> {
        self.favored_class_bonuses.as_deref()
    }

    /// The heading key of the Archetypes section.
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
            Section::SpellTable => self.spell_table,
            Section::Features => self.features.is_some() || self.features_lead.is_some(),
            Section::Options => self.options,
            Section::Archetypes => self.archetypes.is_some(),
            Section::FavoredClassBonuses => self.favored_class_bonuses.is_some() || self.race_list,
            Section::Spells => self.spells,
        }
    }

    /// The sections that this class has, in the order of the page.
    pub fn present(&self) -> Vec<Section> {
        Section::ALL
            .into_iter()
            .filter(|section| self.has(*section))
            .collect()
    }

    /// `(heading key, section)` of each body heading that a section starts at, for the
    /// renderer. Spells has no body heading: its target is the box. Features can start at a paragraph: see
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

/// What the page draws in the text of a class. A position is the index of the block that follows.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Drawn {
    /// Where the spell table goes.
    pub spell_table: Option<usize>,
    /// Where the Options section goes, its name and its number of options.
    pub options: Option<(usize, String, String)>,
    /// How many archetypes the list under the Archetypes heading has.
    pub archetypes: Option<usize>,
    /// Where the race list goes, and how many races it has.
    pub races: Option<(usize, usize)>,
}

/// The rows of the page's index, in the order of the text: the class itself, each top-level heading,
/// each heading or bold name (`named`) under Class Features with its level, and the sections that the
/// page draws.
pub fn index_rows(
    title: &str,
    body: &[Block],
    sections: &Sections,
    features: &[FeatureFact],
    named_features: &[Named],
    drawn: &Drawn,
) -> Vec<Row> {
    let count = |n: usize| Note::Count(crate::fmt::count(n));
    let marks = sections.body_marks();
    let keyed = keyed_headings(body);
    let top = keyed
        .iter()
        .filter_map(|(block, _)| match block {
            Block::Heading { level, .. } => Some(*level),
            _ => None,
        })
        .min();
    let races = drawn.races.map(|(_, races)| count(races));
    let named = |section: Section| {
        let (name, note) = match section {
            Section::Requirements => ("Requirements", None),
            Section::Table => ("Class table", None),
            Section::SpellTable => ("Spell table", None),
            Section::Features => ("Class features", None),
            Section::Archetypes => ("Archetypes", drawn.archetypes.map(count)),
            Section::FavoredClassBonuses => ("Favored class options", races.clone()),
            Section::Spells => ("Spell list", None),
            Section::Options => ("Options", None),
        };
        Row::part(Some(Stop::Section(section)), name, note)
    };
    let mut rows = vec![Row::part(None, title, None)];
    let mut in_features = false;
    for at in 0..=body.len() {
        if drawn.spell_table == Some(at) {
            in_features = false;
            rows.push(named(Section::SpellTable));
        }
        if let Some((_, label, number)) = drawn.options.as_ref().filter(|(place, ..)| *place == at)
        {
            in_features = false;
            let mut row = named(Section::Options);
            row.name.clone_from(label);
            row.note = Some(Note::Count(number.clone()));
            rows.push(row);
        }
        if sections.favored_key().is_none() && drawn.races.is_some_and(|(place, _)| place == at) {
            in_features = false;
            rows.push(named(Section::FavoredClassBonuses));
        }
        let Some(block) = body.get(at) else { break };
        if sections.features_lead() == Some(at) {
            in_features = true;
            rows.push(named(Section::Features));
        }
        rows.extend(
            named_features
                .iter()
                .filter(|named| named.at == at)
                .map(Named::row),
        );
        let Block::Heading {
            level,
            anchor,
            content,
        } = block
        else {
            continue;
        };
        let key = keyed
            .iter()
            .find(|(found, _)| std::ptr::eq(*found, block))
            .and_then(|(_, key)| key.clone());
        let Some(key) = key.filter(|_| !footnotes::is_note_heading(block)) else {
            continue;
        };
        if Some(*level) == top {
            let section = marks.iter().find(|(mark, _)| *mark == key);
            in_features = section.is_some_and(|(_, section)| *section == Section::Features);
            rows.push(match section {
                Some((_, section)) => named(*section),
                None => Row::part(
                    Some(Stop::Anchor(key)),
                    plain_text(content).trim().to_string(),
                    None,
                ),
            });
        } else if in_features && Some(*level) == top.map(|top| top + 1) {
            let (name, tag) = split_heading_tag(content);
            rows.push(Row {
                stop: Some(Stop::Anchor(key)),
                name: plain_text(&name).trim().to_string(),
                tag,
                note: feature_of(anchor.as_deref(), features)
                    .and_then(|fact| fact.level)
                    .filter(|level| *level > 0)
                    .map(Note::Level),
                nested: true,
                chosen: false,
            });
        }
    }
    rows
}

/// Where the class table and Features start: `(table key, features key, features paragraph)`.
///
/// The corpus prints the table right under a top-level heading: its own (`Class Table`, `Class
/// Features and Spells Per Day`), with `Class Features` further down, or the page's only `Class
/// Features`. In the second case the heading and the table are the Table section, and Features starts
/// at the paragraph after the table, so each section has its own part of the page.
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
        // Nothing after the table to jump to: the one heading is the Features section, and it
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
    fn a_table_with_its_own_heading_is_a_section_before_features() {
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
    fn a_heading_shared_with_the_table_is_the_table_section_and_features_starts_after_it() {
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
        // With no text after the table, the heading stays the Features section.
        body.remove(2);
        let sections = Sections::read(&body, false);
        assert_eq!(sections.present(), [Section::Features, Section::Archetypes]);
        assert_eq!(sections.features_lead(), None);
    }

    #[test]
    fn a_class_without_a_class_table_has_no_table_section() {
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
    fn a_caster_has_the_spells_section_first() {
        let sections = Sections::read(&wizard(), true);
        assert_eq!(
            sections.present(),
            [
                Section::Spells,
                Section::Features,
                Section::Archetypes,
                Section::FavoredClassBonuses,
            ]
        );
    }

    #[test]
    fn a_non_caster_has_no_spells_section() {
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
    }

    #[test]
    fn the_sections_start_at_the_top_level_headings_not_an_archetypes_own() {
        // The deeper `Class Features` under `Archetypes` is not the Features section, and
        // `Archetypes by Feature` is not the Archetypes section.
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
        assert_eq!(
            sections.body_marks(),
            [
                ("requirements".to_string(), Section::Requirements),
                ("class-features".to_string(), Section::Features),
            ]
        );
    }

    #[test]
    fn requirements_is_a_section_only_at_the_top_level_and_with_its_exact_title() {
        // A deeper `Requirements` (an archetype's, under a top-level heading) and a heading that
        // only mentions the word are not sections.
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
    fn a_section_without_its_heading_is_left_out() {
        let prestige = vec![h(2, "Class Skills", None), h(2, "Class Features", None)];
        let sections = Sections::read(&prestige, false);
        assert_eq!(sections.present(), [Section::Features]);
        // A body with no headings has no sections.
        let none = Sections::read(&[p("Only text")], false);
        assert!(none.present().is_empty());
        let list_only = Sections::read(&[p("text")], true);
        assert_eq!(list_only.present(), [Section::Spells]);
    }

    #[test]
    fn a_heading_that_only_mentions_the_words_is_not_a_section() {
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
    fn options_is_a_section_when_the_class_has_a_group() {
        let sections = Sections::read(&wizard(), true).with_options(true);
        assert_eq!(
            sections.present(),
            [
                Section::Spells,
                Section::Features,
                Section::Options,
                Section::Archetypes,
                Section::FavoredClassBonuses,
            ]
        );
        // It has no body heading to mark: the page draws the section.
        assert_eq!(sections.body_marks().len(), 3);
        let without = Sections::read(&wizard(), true);
        assert!(!without.has(Section::Options));
        assert_eq!(
            without.present(),
            [
                Section::Spells,
                Section::Features,
                Section::Archetypes,
                Section::FavoredClassBonuses,
            ]
        );
    }

    #[test]
    fn a_race_list_makes_the_favored_section_without_the_printed_heading() {
        let body = vec![h(2, "Class Features", Some("class-features"))];
        let sections = Sections::read(&body, true).with_race_list(true);
        assert_eq!(
            sections.present(),
            [
                Section::Spells,
                Section::Features,
                Section::FavoredClassBonuses,
            ]
        );
        assert_eq!(sections.favored_key(), None);
        // The page draws the heading, so the body has none to mark.
        assert_eq!(sections.body_marks().len(), 1);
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

    /// A row as text: its name, its note, and an indent for a feature.
    fn told(rows: &[Row]) -> Vec<String> {
        rows.iter()
            .map(|row| {
                let note = match &row.note {
                    Some(Note::Level(level)) => format!(" @{level}"),
                    Some(Note::Count(count)) => format!(" ({count})"),
                    None => String::new(),
                };
                let indent = if row.nested { "  " } else { "" };
                format!("{indent}{}{note}", row.printed())
            })
            .collect()
    }

    fn fact(anchor: &str, level: Option<u8>) -> FeatureFact {
        FeatureFact {
            anchor: anchor.into(),
            level,
        }
    }

    #[test]
    fn the_index_names_every_part_and_feature_in_the_order_of_the_text() {
        let body = vec![
            p("Role: ..."),
            h(3, "Class Table", None),
            class_table(),
            h(3, "Class Features", Some("class-features")),
            h(4, "Weapon and Armor Proficiency", None),
            h(4, "Channel Energy (Su)", Some("channel-energy")),
            h(5, "A detail", None),
            h(3, "Ex-Clerics", None),
            h(4, "Not a feature", None),
            h(3, "Archetypes", None),
            h(3, "Favored Class Bonuses", None),
        ];
        let sections = Sections::read(&body, true).with_options(true);
        let drawn = Drawn {
            spell_table: Some(3),
            options: Some((9, "Options".into(), "95 + 43".into())),
            archetypes: Some(16),
            races: Some((11, 24)),
        };
        let features = [fact("channel-energy", Some(1))];
        let rows = index_rows("Cleric", &body, &sections, &features, &[], &drawn);
        assert_eq!(
            told(&rows),
            [
                "Cleric",
                "Class table",
                "Spell table",
                "Class features",
                "  Weapon and Armor Proficiency",
                "  Channel Energy (Su) @1",
                "Ex-Clerics",
                "Options (95 + 43)",
                "Archetypes (16)",
                "Favored class options (24)",
            ]
        );
        assert_eq!(rows[0].stop, None);
        assert_eq!(rows[3].stop, Some(Stop::Section(Section::Features)));
        assert_eq!(rows[5].stop, Some(Stop::Anchor("channel-energy".into())));
        assert_eq!(rows[6].stop, Some(Stop::Anchor("sec-ex-clerics".into())));
    }

    #[test]
    fn the_sections_that_the_page_draws_have_rows_without_a_heading() {
        // One `Class Features` heading for the table and the text, as a prestige class prints it.
        let body = vec![
            h(3, "Requirements", None),
            h(3, "Class Features", Some("class-features")),
            class_table(),
            p("All of the following are class features."),
        ];
        let sections = Sections::read(&body, false)
            .with_options(true)
            .with_race_list(true);
        let drawn = Drawn {
            spell_table: Some(3),
            options: Some((4, "Rogue talents".into(), "52".into())),
            archetypes: None,
            races: Some((4, 3)),
        };
        assert_eq!(
            told(&index_rows("Shadow", &body, &sections, &[], &[], &drawn)),
            [
                "Shadow",
                "Requirements",
                "Class table",
                "Spell table",
                "Class features",
                "Rogue talents (52)",
                "Favored class options (3)",
            ]
        );
    }
}
