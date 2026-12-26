//! The class statistics that a trade may name like a feature (#940): the class skills, the skill
//! ranks, the alignment, the saving throws and the base attack bonus of a class.
//!
//! No heading of a class page holds these values, so each one has a reserved anchor
//! ([`cast_iron_schema::class_statistics`]). [`trade_keys`] gives the anchors that a trade may
//! name in a class: its headings and the reserved anchors. A link target reads
//! [`crate::check::heading_keys`] instead, so a link to `ref/class/rogue#class-skills` stays an
//! error.
//!
//! This module holds two checks:
//!
//! 1. an error when a heading of a class page takes a reserved anchor;
//! 2. a warning when an archetype has a section such as "Class Skills" outside its listed
//!    features and stores no trade for it. A section that changes nothing gets a row in
//!    `trade-sentence-exceptions.toml`.

use crate::check::{Report, heading_keys, line_of};
use crate::check_features::{feature_part, outside_sections, scaffold_text};
use crate::check_printed_trades::{EXCEPTIONS_FILE, SectionRow};
use crate::load::Corpus;
use crate::trade_sentences::name_words;
use cast_iron_schema::class_statistics::{
    ALIGNMENT, BASE_ATTACK_BONUS, CLASS_SKILLS, SAVING_THROWS, SKILL_RANKS, is_statistic,
};
use cast_iron_schema::{EntryKind, RuleEntry, Trade};

/// One class statistic.
pub(crate) struct ClassStatistic {
    pub anchor: &'static str,
    /// The printed names that prove the statistic for a trade, the usual one first. "Skills" alone
    /// is none of them: Cad (fighter) prints class skills under it, and Eldritch Scoundrel
    /// (rogue) means class skills and skill ranks.
    names: &'static [&'static str],
    /// The archetype headings that state the statistic.
    headings: &'static [&'static str],
}

static CLASS_STATISTICS: [ClassStatistic; 5] = [
    ClassStatistic {
        anchor: CLASS_SKILLS,
        names: &["Class skills", "Class skill list"],
        headings: &[
            "Class Skills",
            "Class Skill",
            "Skills",
            "Armor Proficiency and Class Skills",
        ],
    },
    ClassStatistic {
        anchor: SKILL_RANKS,
        names: &[
            "Skill ranks",
            "Skill ranks per level",
            "Skill points per level",
        ],
        headings: &["Skill Ranks per Level", "Skill Ranks", "Skills"],
    },
    ClassStatistic {
        anchor: ALIGNMENT,
        names: &[
            "Alignment",
            "Alignment requirement",
            "Alignment restriction",
        ],
        headings: &["Alignment"],
    },
    ClassStatistic {
        anchor: SAVING_THROWS,
        names: &["Saving throws", "Base saving throws"],
        headings: &["Saving Throws", "Base Saving Throws"],
    },
    ClassStatistic {
        anchor: BASE_ATTACK_BONUS,
        names: &["Base attack bonus"],
        headings: &["Base Attack Bonus"],
    },
];

/// The anchors that a trade may name in `entry`, each with a text that names it: every heading,
/// and for a class the reserved anchors, one row per printed name.
pub fn trade_keys(entry: &RuleEntry) -> Vec<(String, String)> {
    let mut keys = heading_keys(entry);
    if entry.kind == EntryKind::Class {
        for statistic in &CLASS_STATISTICS {
            keys.extend(
                statistic
                    .names
                    .iter()
                    .map(|name| (statistic.anchor.to_string(), name.to_string())),
            );
        }
    }
    keys
}

/// The class statistics that a section with this heading may state. "Skills" may state two.
pub(crate) fn statistics_of_heading(heading: &str) -> Vec<&'static ClassStatistic> {
    let heading = scaffold_text(heading);
    CLASS_STATISTICS
        .iter()
        .filter(|statistic| {
            statistic
                .headings
                .iter()
                .any(|name| name.eq_ignore_ascii_case(&heading))
        })
        .collect()
}

/// Whether `trade` is about `statistic`. A trade that names a reserved anchor is about that one
/// only. Any other trade is about it when its printed name or its `power` says so: the class
/// skills of a mystery (`feature = "mystery", power = "class skills"`) also settle a Class Skills
/// section. An unresolved trade "Skills" may be about the class skills or the skill ranks.
fn covers(trade: &Trade, statistic: &ClassStatistic) -> bool {
    if let Some(feature) = &trade.feature
        && is_statistic(&feature.anchor)
    {
        return feature.anchor == statistic.anchor;
    }
    let says = |text: &str| {
        let words = name_words(text);
        let has = |run: &[&str]| words.windows(run.len()).any(|window| window == run);
        match statistic.anchor {
            CLASS_SKILLS => has(&["class", "skill"]),
            SKILL_RANKS => has(&["skill", "rank"]) || has(&["skill", "point"]),
            ALIGNMENT => has(&["alignment"]),
            SAVING_THROWS => has(&["saving", "throw"]),
            _ => has(&["base", "attack", "bonus"]),
        }
    };
    match &trade.feature {
        Some(feature) => says(&trade.printed) || feature.power.as_deref().is_some_and(says),
        None => {
            says(&trade.printed)
                || (matches!(statistic.anchor, CLASS_SKILLS | SKILL_RANKS)
                    && name_words(&trade.printed)
                        .last()
                        .is_some_and(|word| word == "skill"))
        }
    }
}

/// An error for every heading of a class page that takes a reserved anchor: a trade could then
/// mean the heading or the statistic.
pub(crate) fn check_reserved_anchors(corpus: &Corpus, report: &mut Report) {
    for stored in corpus.entries.values() {
        if stored.entry.kind != EntryKind::Class {
            continue;
        }
        for (key, text) in heading_keys(&stored.entry) {
            if is_statistic(&key) {
                report.problems.push(format!(
                    "{}:{}: [body] the heading `{text}` of a class page has the reserved anchor `{key}`, which trades use for the class statistic; write another anchor, such as `{{#{key}-feature}}`",
                    stored.path.display(),
                    line_of(&stored.text, &format!("{{#{key}}}")),
                ));
            }
        }
    }
}

/// A section outside the listed features that may change a class statistic no trade names.
struct OpenSection {
    /// The key of its heading: what an exception row names.
    key: String,
    title: String,
    statistics: Vec<&'static ClassStatistic>,
}

/// The [`OpenSection`]s of `entry`. A section "Skills" is settled by a trade for either of its two
/// statistics.
fn open_sections(entry: &RuleEntry) -> Vec<OpenSection> {
    let trades = entry.fields.trades();
    outside_sections(entry, feature_part(entry))
        .into_iter()
        .filter_map(|section| {
            let statistics = statistics_of_heading(&section.title);
            let open = !statistics.is_empty()
                && !trades
                    .iter()
                    .any(|trade| statistics.iter().any(|statistic| covers(trade, statistic)));
            match section.key {
                Some(key) if open => Some(OpenSection {
                    key,
                    title: section.title.trim().to_string(),
                    statistics,
                }),
                _ => None,
            }
        })
        .collect()
}

/// Whether `entry` is an archetype of a class. An archetype of a familiar or an animal companion
/// changes the statistics of a creature, which no trade names.
fn is_class_archetype(corpus: &Corpus, entry: &RuleEntry) -> bool {
    entry.kind == EntryKind::Archetype
        && crate::check::base_class_ids(corpus, entry)
            .iter()
            .any(|class| {
                corpus
                    .entries
                    .get(*class)
                    .is_some_and(|stored| stored.entry.kind == EntryKind::Class)
            })
}

/// A warning for every section that states a class statistic without a trade, and an error for
/// every row of `rows` that settles none.
pub(crate) fn check_statistic_sections(corpus: &Corpus, rows: &[SectionRow], report: &mut Report) {
    let mut used = vec![false; rows.len()];
    for stored in corpus.entries.values() {
        let entry = &stored.entry;
        if !is_class_archetype(corpus, entry) {
            continue;
        }
        for section in open_sections(entry) {
            let mut settled = false;
            for (row, used) in rows.iter().zip(&mut used) {
                if row.entry == entry.id.as_str() && row.section == section.key {
                    *used = true;
                    settled = true;
                }
            }
            if settled {
                continue;
            }
            let trades = section
                .statistics
                .iter()
                .map(|statistic| {
                    format!(
                        "`{{ alters = \"{}\", feature = \"{}\" }}`",
                        statistic.names[0], statistic.anchor
                    )
                })
                .collect::<Vec<_>>()
                .join(" or ");
            // The class skills of a mystery, bloodline or spirit are not the list of the class.
            let narrower = if section
                .statistics
                .iter()
                .any(|statistic| statistic.anchor == CLASS_SKILLS)
            {
                ", or `power = \"class skills\"` on the feature that grants them, such as a mystery"
            } else {
                ""
            };
            report.warnings.push(format!(
                "{}:{}: [trades] the section `{}` has no trade; store {trades}{narrower}. If it changes nothing, add an `[[exception]]` with `entry`, `section = \"{}\"`, `reason` and `issue` to `{EXCEPTIONS_FILE}`",
                stored.path.display(),
                line_of(&stored.text, &format!("{{#{}}}", section.key)),
                section.title,
                section.key,
            ));
        }
    }
    for (row, used) in rows.iter().zip(&used) {
        if *used {
            continue;
        }
        let why = match corpus.entries.get(&row.entry) {
            None => "the entry does not exist",
            Some(stored) if !is_class_archetype(corpus, &stored.entry) => {
                "the entry is no archetype of a class"
            }
            Some(stored)
                if !outside_sections(&stored.entry, feature_part(&stored.entry))
                    .iter()
                    .any(|section| {
                        section.key.as_ref() == Some(&row.section)
                            && !statistics_of_heading(&section.title).is_empty()
                    }) =>
            {
                "the entry has no such section about class skills, skill ranks, alignment, saving throws or base attack bonus outside its features"
            }
            Some(_) => "a trade already states the section",
        };
        report.problems.push(format!(
            "{EXCEPTIONS_FILE}:{}: [trades] exception for `{}` in the section `{}`: {why}; remove the row",
            row.line, row.entry, row.section
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::check_printed_trades::parse_exceptions;
    use crate::testkit::{corpus_in_format, heading, link, paragraph, rule};
    use cast_iron_schema::{
        ArchetypeFields, Block, EntryId, FeatureFact, FeatureRef, Inline, Relation, RelationKind,
        TradeOp, TypedFields, class_statistics,
    };

    const ID: &str = "ref/arc-rogue/swordmaster";

    fn text(text: &str) -> Block {
        paragraph(vec![Inline::text(text)])
    }

    fn class(headings: &[(&str, &str)]) -> RuleEntry {
        let mut entry = rule(
            "ref/class/rogue",
            headings
                .iter()
                .map(|(anchor, text)| heading(Some(anchor), text))
                .collect(),
        );
        entry.kind = EntryKind::Class;
        entry.fields = TypedFields::Class(Default::default());
        entry
    }

    fn rogue() -> RuleEntry {
        class(&[("trap-sense", "Trap Sense (Ex)")])
    }

    fn archetype(body: Vec<Block>, features: &[&str], trades: Vec<Trade>) -> RuleEntry {
        let mut entry = rule(ID, body);
        entry.kind = EntryKind::Archetype;
        entry.fields = TypedFields::Archetype(ArchetypeFields {
            features: features
                .iter()
                .map(|anchor| FeatureFact {
                    anchor: (*anchor).into(),
                    level: None,
                })
                .collect(),
            trades,
            ..Default::default()
        });
        entry.relations = vec![Relation {
            kind: RelationKind::Archetype,
            target: EntryId::parse("ref/class/rogue").unwrap(),
            label: None,
        }];
        entry
    }

    fn trade(printed: &str, anchor: Option<&str>, power: Option<&str>) -> Trade {
        Trade {
            feature: anchor.map(|anchor| FeatureRef {
                anchor: anchor.into(),
                power: power.map(str::to_string),
                ..Default::default()
            }),
            ..Trade::unresolved(TradeOp::Alters, printed)
        }
    }

    /// The warnings of the section check for an archetype with one section.
    fn warnings(anchor: &str, title: &str, features: &[&str], trades: Vec<Trade>) -> Vec<String> {
        let body = vec![heading(Some(anchor), title), text("Any.")];
        let corpus = corpus_in_format(4, vec![rogue(), archetype(body, features, trades)]);
        let mut report = Report::default();
        check_statistic_sections(&corpus, &[], &mut report);
        assert!(report.problems.is_empty(), "{:?}", report.problems);
        report.warnings
    }

    #[test]
    fn every_reserved_anchor_has_a_statistic() {
        let anchors: Vec<&str> = CLASS_STATISTICS
            .iter()
            .map(|statistic| statistic.anchor)
            .collect();
        assert_eq!(anchors, class_statistics::ALL);
    }

    #[test]
    fn only_a_class_adds_the_reserved_anchors() {
        let keys = trade_keys(&rogue());
        for anchor in class_statistics::ALL {
            assert!(keys.iter().any(|(key, _)| key == anchor), "{anchor}");
        }
        assert!(keys.iter().any(|(key, _)| key == "trap-sense"));
        // "Skills" alone proves no statistic.
        assert!(keys.iter().all(|(_, name)| name != "Skills"));
        let other = archetype(vec![heading(Some("trance"), "Trance")], &[], vec![]);
        assert_eq!(trade_keys(&other), heading_keys(&other));
        assert!(
            heading_keys(&rogue())
                .iter()
                .all(|(key, _)| !is_statistic(key))
        );
    }

    #[test]
    fn a_trade_may_name_every_class_statistic() {
        for (printed, anchor) in [
            ("Class skills", "class-skills"),
            ("Skill ranks", "skill-ranks"),
            ("Alignment", "alignment"),
            ("Saving throws", "saving-throws"),
            ("Base attack bonus", "base-attack-bonus"),
        ] {
            let body = vec![text(&format!("This ability alters {printed}."))];
            let entry = archetype(body, &[], vec![trade(printed, Some(anchor), None)]);
            let report = crate::check(&corpus_in_format(4, vec![rogue(), entry]));
            assert!(
                report.problems.is_empty(),
                "{printed}: {:?}",
                report.problems
            );
            assert!(
                report.warnings.is_empty(),
                "{printed}: {:?}",
                report.warnings
            );
        }
        // Another name is still no anchor, and the message lists the statistics.
        let body = vec![text("This ability alters skills.")];
        let entry = archetype(body, &[], vec![trade("Skills", Some("skills"), None)]);
        let report = crate::check(&corpus_in_format(4, vec![rogue(), entry]));
        assert_eq!(report.problems.len(), 1, "{:?}", report.problems);
        assert!(
            report.problems[0].contains(
                "Use one of: trap-sense; for a class statistic: class-skills, skill-ranks, alignment, saving-throws, base-attack-bonus"
            ),
            "{:?}",
            report.problems
        );
    }

    #[test]
    fn a_class_heading_may_not_take_a_reserved_anchor() {
        let found = |entry| {
            let mut report = Report::default();
            check_reserved_anchors(&corpus_in_format(4, vec![entry]), &mut report);
            report.problems
        };
        let problems = found(class(&[("class-skills", "Class Skills")]));
        assert_eq!(problems.len(), 1, "{problems:?}");
        assert!(
            problems[0].contains("reserved anchor `class-skills`")
                && problems[0].contains("`{#class-skills-feature}`"),
            "{problems:?}"
        );
        // A derived key has the `sec-` prefix, as on the pages of the NPC classes.
        let mut derived = class(&[]);
        derived.body = vec![heading(None, "Class Skills")];
        assert!(found(derived).is_empty());
        // The heading of an archetype is no feature of a class.
        let body = vec![heading(Some("class-skills"), "Class Skills")];
        assert!(found(archetype(body, &[], vec![])).is_empty());
    }

    #[test]
    fn a_reserved_anchor_is_no_link_target() {
        let entry = rule(
            "ref/rule/example",
            vec![paragraph(vec![link(
                "ref/class/rogue",
                Some("class-skills"),
                "class skills",
            )])],
        );
        let report = crate::check(&corpus_in_format(4, vec![rogue(), entry]));
        assert_eq!(report.problems.len(), 1, "{:?}", report.problems);
        assert!(
            report.problems[0].contains("points at a heading that does not exist"),
            "{:?}",
            report.problems
        );
    }

    #[test]
    fn a_section_without_a_trade_is_a_warning() {
        let cases: [(&str, &[&str]); 5] = [
            (
                "Class Skills",
                &["{ alters = \"Class skills\", feature = \"class-skills\" }"],
            ),
            (
                "Class Skill",
                &["{ alters = \"Class skills\", feature = \"class-skills\" }"],
            ),
            (
                "Skill Ranks per Level",
                &["{ alters = \"Skill ranks\", feature = \"skill-ranks\" }"],
            ),
            (
                "Alignment",
                &["{ alters = \"Alignment\", feature = \"alignment\" }"],
            ),
            // The heading may mean either, so the message offers both.
            (
                "Skills",
                &[
                    "{ alters = \"Class skills\", feature = \"class-skills\" }",
                    "{ alters = \"Skill ranks\", feature = \"skill-ranks\" }",
                ],
            ),
        ];
        for (title, trades) in cases {
            let found = warnings("place", title, &[], vec![]);
            assert_eq!(found.len(), 1, "{title}: {found:?}");
            for trade in trades {
                assert!(found[0].contains(trade), "{title}: {found:?}");
            }
            assert!(found[0].contains("section = \"place\""), "{found:?}");
            // A listed feature states what it changes by its own rules.
            assert!(warnings("place", title, &["place"], vec![]).is_empty());
        }
        assert!(warnings("place", "Bonus Feats", &[], vec![]).is_empty());
    }

    #[test]
    fn a_trade_about_the_statistic_settles_its_section() {
        let section = |title, trade| warnings("place", title, &[], vec![trade]).is_empty();
        assert!(section(
            "Class Skills",
            trade("Class skills", Some("class-skills"), None)
        ));
        // Dual-Cursed Oracle: the class skills of a mystery.
        assert!(section(
            "Class Skills",
            trade(
                "Additional class skills from her mystery",
                Some("mystery"),
                Some("class skills")
            )
        ));
        assert!(section(
            "Class Skills",
            trade("Bonus", Some("mystery"), Some("class skills"))
        ));
        // An unresolved trade settles it too: the other checks ask for its feature.
        assert!(section("Class Skills", trade("Skills", None, None)));
        assert!(section("Skills", trade("Class skills", None, None)));
        assert!(section(
            "Skill Ranks per Level",
            trade("Skill points", None, None)
        ));
        assert!(!section("Class Skills", trade("Trap sense", None, None)));
        assert!(!section(
            "Class Skills",
            trade("Skill ranks per level", Some("skill-ranks"), None)
        ));
        assert!(!section(
            "Alignment",
            trade("Class skills", Some("class-skills"), None)
        ));
    }

    #[test]
    fn an_archetype_of_no_class_is_not_asked() {
        // Decoy is an archetype of a familiar.
        let mut familiar = rogue();
        familiar.kind = EntryKind::Rule;
        familiar.fields = TypedFields::None;
        let body = vec![
            heading(Some("class-skills"), "Class Skills"),
            text("Bluff."),
        ];
        let corpus = corpus_in_format(4, vec![familiar, archetype(body, &[], vec![])]);
        let mut report = Report::default();
        check_statistic_sections(&corpus, &[], &mut report);
        assert!(report.warnings.is_empty(), "{:?}", report.warnings);
    }

    const ROW: &str = r#"
[[exception]]
entry = "ref/arc-rogue/swordmaster"
section = "alignment"
reason = "The section prints Any, like the class."
issue = "phynics/cast-iron#940"
"#;

    /// The problems and warnings for an archetype with an Alignment section and these rows.
    fn with_rows(rows: &str, trades: Vec<Trade>) -> (Vec<String>, Vec<String>) {
        let body = vec![heading(Some("alignment"), "Alignment"), text("Any.")];
        let corpus = corpus_in_format(4, vec![rogue(), archetype(body, &[], trades)]);
        let mut report = Report::default();
        let rows = parse_exceptions(rows).unwrap().sections;
        check_statistic_sections(&corpus, &rows, &mut report);
        (report.problems, report.warnings)
    }

    #[test]
    fn a_row_with_a_reason_settles_a_section() {
        let (problems, warnings) = with_rows(ROW, vec![]);
        assert!(problems.is_empty(), "{problems:?}");
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(with_rows("", vec![]).1.len(), 1);
    }

    #[test]
    fn a_row_that_settles_no_section_is_an_error() {
        let settled = || vec![trade("Alignment", Some("alignment"), None)];
        for (rows, trades, why) in [
            (ROW.to_string(), settled(), "a trade already states"),
            (
                ROW.replace("\"alignment\"", "\"class-skills\""),
                settled(),
                "no such section",
            ),
            (
                ROW.replace("ref/arc-rogue/swordmaster", "ref/arc-rogue/other"),
                settled(),
                "does not exist",
            ),
            (
                ROW.replace("ref/arc-rogue/swordmaster", "ref/class/rogue"),
                settled(),
                "no archetype of a class",
            ),
        ] {
            let (problems, warnings) = with_rows(&rows, trades);
            assert_eq!(problems.len(), 1, "{problems:?}");
            assert!(
                problems[0].contains(why) && problems[0].contains("remove the row"),
                "{problems:?}"
            );
            assert!(warnings.is_empty(), "{warnings:?}");
        }
    }

    #[test]
    fn a_row_names_a_sentence_or_a_section() {
        for (bad, why) in [
            (
                ROW.replace("section = ", "feature = "),
                "write `feature` and `sentence`",
            ),
            (
                ROW.replace("section = ", "sentence = "),
                "write `feature` and `sentence`",
            ),
            (
                format!("{ROW}feature = \"trance\"\n"),
                "write `feature` and `sentence`",
            ),
            (
                format!("{ROW}{ROW}"),
                "a second exception for the same section",
            ),
        ] {
            let error = parse_exceptions(&bad).unwrap_err();
            assert!(error.contains(why), "{error}");
        }
    }
}
