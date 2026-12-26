//! The corpus-check rules for import rows (#779) and class-option powers (#537).
//!
//! The retired upstream import wrote a class feature as a bold name paragraph followed by labeled
//! rows. The corpus now prints feature prose (`docs/corpus-format.md`, "Import rows"), so in format
//! 4 such a row is an error in every `archetype`, `class_option` and `class` entry, and in the
//! [`FEATURE_RULES`]. The one allowance is `Details` in a class option without `features`.
//!
//! A class-option power is that same shape. The decision `2026-11-20-class-option-power-layout`
//! fixes one canonical row order, and `cast_iron_schema::power` holds the one classifier and
//! validator for it. Below format 4 this rule runs them on every `class_option` entry and reports each
//! candidate that fails validation as an error, with its path, line, entry id, power name and
//! reasons, and a summary warning.

use crate::check::{Report, body_text};
use crate::load::{Corpus, Stored};
use cast_iron_schema::headings::plain_text;
use cast_iron_schema::power::{
    ACTION_LABEL, ALIAS_LABELS, BlockKind, EFFECT_LABELS, Row, candidates, classify, is_import_row,
    validate_power, well_formed_ordinal,
};
use cast_iron_schema::{Block, EntryKind, Inline, ParagraphStyle, RuleEntry};

/// The 1-based line of the top-level body block `index`, as the parser recorded it. An entry that
/// carries no recorded lines (one built in a test) falls back to the first line of its body.
fn block_line(stored: &Stored, index: usize) -> usize {
    stored
        .block_lines
        .get(index)
        .copied()
        .unwrap_or_else(|| body_text(&stored.text).0)
}

/// The `rule` entries that are shaped like class features (#540): 17 `ability/*` lists, the 11
/// Core Rulebook class chapters filed as rules, and the 6 medium spirits.
const FEATURE_RULES: [&str; 34] = [
    "ref/ability/advanced-armor-training",
    "ref/ability/advanced-versatile-performances",
    "ref/ability/advanced-weapon-training",
    "ref/ability/animal-foci",
    "ref/ability/annointings",
    "ref/ability/bloodline-mutations",
    "ref/ability/capstones",
    "ref/ability/channel-energy",
    "ref/ability/combat-styles",
    "ref/ability/dares",
    "ref/ability/gunslinger-renowned-deeds",
    "ref/ability/judgments",
    "ref/ability/outer-rifts-exploits",
    "ref/ability/psi-tech",
    "ref/ability/swashbuckler-renowned-deeds",
    "ref/ability/vows",
    "ref/ability/ward-aspects",
    "ref/rule/class-barbarian/barbarian",
    "ref/rule/class-bard/bard",
    "ref/rule/class-cleric/cleric",
    "ref/rule/class-druid/druid",
    "ref/rule/class-fighter/fighter",
    "ref/rule/class-monk/monk",
    "ref/rule/class-paladin/paladin",
    "ref/rule/class-ranger/ranger",
    "ref/rule/class-rogue/rogue",
    "ref/rule/class-sorcerer/sorcerer",
    "ref/rule/class-wizard/wizard",
    "ref/rule/spirit-archmage/archmage",
    "ref/rule/spirit-champion/champion",
    "ref/rule/spirit-guardian/guardian",
    "ref/rule/spirit-hierophant/hierophant",
    "ref/rule/spirit-marshal/marshal",
    "ref/rule/spirit-trickster/trickster",
];

/// The import labels that are not effect rows, in the import's spelling.
const OTHER_LABELS: [&str; 16] = [
    "Gained",
    "Usage",
    "Replaces",
    "Alters",
    "Replace",
    "Alter",
    "Modifies",
    "Flavor",
    "Choice",
    "Info",
    "Prereq",
    "Gained class skills",
    "Lost class skills",
    "Details",
    "Spells",
    "Cantrips",
];

/// The import's spelling of `label`, ignoring case: an import label, a numbered effect label such
/// as `Ability2`, or a level label `At 8th Level`.
fn import_label(label: &str) -> Option<String> {
    let lower = label.to_ascii_lowercase();
    if let Some(ordinal) = lower
        .strip_prefix("at ")
        .and_then(|rest| rest.strip_suffix(" level"))
    {
        let (digits, suffix) = ordinal.split_at(ordinal.find(|c: char| !c.is_ascii_digit())?);
        return well_formed_ordinal(digits, suffix).map(|_| format!("At {ordinal} Level"));
    }
    let base = lower.trim_end_matches(|c: char| c.is_ascii_digit());
    let effect = EFFECT_LABELS
        .iter()
        .chain(&ALIAS_LABELS)
        .chain([&ACTION_LABEL])
        .find(|known| known.eq_ignore_ascii_case(base));
    if let Some(known) = effect {
        return Some(format!("{known}{}", &lower[base.len()..]));
    }
    OTHER_LABELS
        .iter()
        .find(|known| known.eq_ignore_ascii_case(&lower))
        .map(ToString::to_string)
}

/// The import label that a paragraph starts with, in any spelling of the row: `**Usage:** x`,
/// `**Usage**: x`, `**Usage** x`, another case, or emphasis around the bold text. A paragraph of
/// bold text alone, without a colon, is a printed subhead and no row.
fn row_label(block: &Block) -> Option<String> {
    let Block::Paragraph {
        style: ParagraphStyle::Normal,
        content,
    } = block
    else {
        return None;
    };
    let mut inlines = content.as_slice();
    let mut followed = false;
    while let Some(Inline::Em { c }) = inlines.first() {
        followed |= inlines.len() > 1;
        inlines = c;
    }
    let Some(Inline::Strong { c }) = inlines.first() else {
        return None;
    };
    followed |= inlines.len() > 1;
    let text = plain_text(c);
    let text = text.trim();
    if !followed && !text.ends_with(':') {
        return None;
    }
    import_label(text.trim_end_matches([':', ',']).trim_end())
}

/// Whether `block` of `entry` is a row that only the import wrote.
///
/// The rows are those of [`is_import_row`] and of [`row_label`], a plain `At Nth level:` upgrade,
/// the two class-skill rows, `Details`, and in a class option `Spells` and `Cantrips` (classes and
/// archetypes print those two labels). A class option without `features` may hold `Details` rows:
/// the companions, bardic masterpieces, ranger traps and Hellknight orders were left out of the
/// rewrite (ruling Q2 on #540).
fn finding(entry: &RuleEntry, block: &Block) -> bool {
    let in_scope = match entry.kind {
        EntryKind::Archetype | EntryKind::ClassOption | EntryKind::Class => true,
        EntryKind::Rule => FEATURE_RULES.contains(&entry.id.as_str()),
        _ => false,
    };
    if !in_scope {
        return false;
    }
    let label = row_label(block);
    let kind = match &label {
        Some(label) => BlockKind::Row(Row {
            label: label.clone(),
            content: &[],
        }),
        None => classify(block),
    };
    let option = entry.kind == EntryKind::ClassOption;
    is_import_row(&kind)
        || matches!(&kind, BlockKind::LegacyUpgrade(upgrade) if upgrade.separator == ':')
        || match label.as_deref() {
            Some("Gained class skills" | "Lost class skills") => true,
            Some("Details") => !option || !entry.fields.features().is_empty(),
            Some("Spells" | "Cantrips") => option,
            _ => false,
        }
}

fn check_import_rows(corpus: &Corpus, report: &mut Report) {
    if corpus.config.format < crate::FEATURES_FORMAT {
        return;
    }
    for stored in corpus.entries.values() {
        let entry = &stored.entry;
        for (index, block) in entry.body.iter().enumerate() {
            if finding(entry, block) {
                report.problems.push(format!(
                    "{}:{}: [feature-prose] entry `{}` has an import row; use printed feature prose",
                    stored.path.display(),
                    block_line(stored, index),
                    entry.id
                ));
            }
        }
    }
}

pub(crate) fn check_class_option_powers(corpus: &Corpus, report: &mut Report) {
    check_import_rows(corpus, report);
    // The layout check reads a plain "At 8th level, ..." paragraph below a bold subhead as an old
    // upgrade. Format 4 prints such prose, and there every other marker is an import row already.
    if corpus.config.format >= crate::FEATURES_FORMAT {
        return;
    }
    let mut candidate_total = 0usize;
    let mut failing_total = 0usize;
    let mut failing_entries = 0usize;
    let mut candidate_entries = 0usize;
    for stored in corpus.entries.values() {
        let entry = &stored.entry;
        if entry.kind != EntryKind::ClassOption {
            continue;
        }
        let mut failing = 0usize;
        let found = candidates(&entry.body);
        if !found.is_empty() {
            candidate_entries += 1;
        }
        for candidate in found {
            candidate_total += 1;
            let Err(problems) = validate_power(candidate.blocks(&entry.body)) else {
                continue;
            };
            failing += 1;
            let reasons: Vec<String> = problems
                .iter()
                .map(|problem| format!("{problem} [{}]", problem.reason()))
                .collect();
            report.problems.push(format!(
                "{}:{}: [powers] entry `{}`: the power `{}` is not in the canonical form: {}",
                stored.path.display(),
                block_line(stored, candidate.start),
                entry.id,
                candidate.name,
                reasons.join("; ")
            ));
        }
        failing_total += failing;
        if failing > 0 {
            failing_entries += 1;
        }
    }
    if failing_total > 0 {
        report.warnings.push(format!(
            "{failing_total} of {candidate_total} class-option powers are not in the canonical form, in {failing_entries} of {candidate_entries} entries that hold a power"
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testkit::{paragraph, rule};
    use cast_iron_schema::{Block, ClassOptionFields, Inline, TypedFields};

    fn strong(text: &str) -> Inline {
        Inline::Strong {
            c: vec![Inline::text(text)],
        }
    }

    fn name(text: &str) -> Block {
        paragraph(vec![strong(text)])
    }

    fn row(label: &str, value: &str) -> Block {
        paragraph(vec![
            strong(&format!("{label}:")),
            Inline::text(format!(" {value}")),
        ])
    }

    fn option(id: &str, kind: EntryKind, body: Vec<Block>) -> cast_iron_schema::RuleEntry {
        let mut entry = rule(id, body);
        if kind == EntryKind::ClassOption {
            entry.kind = kind;
            entry.fields = TypedFields::ClassOption(ClassOptionFields {
                group: "hex".into(),
                ..Default::default()
            });
        }
        entry
    }

    fn archetype(body: Vec<Block>) -> cast_iron_schema::RuleEntry {
        let mut entry = rule("ref/arc/test", body);
        entry.kind = EntryKind::Archetype;
        entry.fields = TypedFields::Archetype(Default::default());
        entry
    }

    fn format_four(entry: cast_iron_schema::RuleEntry) -> Report {
        let corpus = crate::testkit::corpus_in_format(crate::FEATURES_FORMAT, vec![entry]);
        let mut report = Report::default();
        check_import_rows(&corpus, &mut report);
        report
    }

    fn class_entry(body: Vec<Block>) -> cast_iron_schema::RuleEntry {
        let mut entry = rule("ref/class/test", body);
        entry.kind = EntryKind::Class;
        entry.fields = TypedFields::Class(Default::default());
        entry
    }

    fn plain_option(body: Vec<Block>) -> cast_iron_schema::RuleEntry {
        option("ref/hex/test", EntryKind::ClassOption, body)
    }

    fn converted_option(body: Vec<Block>) -> cast_iron_schema::RuleEntry {
        let mut entry = plain_option(body);
        let TypedFields::ClassOption(fields) = &mut entry.fields else {
            unreachable!()
        };
        fields.features.push(cast_iron_schema::FeatureFact {
            anchor: "example".into(),
            level: None,
        });
        entry
    }

    fn feature_rule(body: Vec<Block>) -> cast_iron_schema::RuleEntry {
        rule("ref/ability/dares", body)
    }

    fn assert_rejected(entry: cast_iron_schema::RuleEntry, form: &str) {
        let id = entry.id.to_string();
        let report = format_four(entry);
        assert_eq!(
            report.problems.len(),
            1,
            "{form} {id}: {:?}",
            report.problems
        );
        assert!(
            report.problems[0].contains(&format!("[feature-prose] entry `{id}`")),
            "{form}: {:?}",
            report.problems
        );
        assert!(report.warnings.is_empty(), "{form}: {:?}", report.warnings);
    }

    /// Every row form that is an import row in every kind in scope.
    fn import_forms() -> Vec<(String, Block)> {
        use cast_iron_schema::power::{ALIAS_LABELS, EFFECT_LABELS};
        let mut forms: Vec<(String, Block)> = EFFECT_LABELS
            .into_iter()
            .chain(ALIAS_LABELS)
            .chain([
                "Ability2",
                "Action",
                "Action2",
                "Gained",
                "Usage",
                "Replaces",
                "Alters",
                "Replace",
                "Alter",
                "Modifies",
                "At 8th Level",
                "Flavor",
                "Choice",
                "Info",
                "Prereq",
                "Gained class skills",
                "Lost class skills",
            ])
            .map(|label| (label.to_string(), row(label, "Text.")))
            .collect();
        forms.push((
            "bold lead".into(),
            paragraph(vec![strong("At 8th level,"), Inline::text(" text.")]),
        ));
        forms.push((
            "plain upgrade".into(),
            paragraph(vec![Inline::text("At 8th level: The bonus is +6.")]),
        ));
        forms
    }

    #[test]
    fn every_import_row_form_is_an_error_in_every_kind_in_scope() {
        for (form, block) in import_forms() {
            for make in [
                archetype,
                class_entry,
                plain_option,
                converted_option,
                feature_rule,
            ] {
                assert_rejected(make(vec![block.clone()]), &form);
            }
        }
    }

    #[test]
    fn details_stays_valid_only_in_an_option_without_features() {
        for make in [archetype, class_entry, converted_option, feature_rule] {
            assert_rejected(make(vec![row("Details", "Text.")]), "Details");
        }
        assert_silent(&format_four(plain_option(vec![row("Details", "Text.")])));
    }

    #[test]
    fn spell_and_cantrip_rows_are_import_rows_only_in_class_options() {
        for label in ["Spells", "Cantrips"] {
            assert_rejected(converted_option(vec![row(label, "Text.")]), label);
            assert_rejected(plain_option(vec![row(label, "Text.")]), label);
            for make in [archetype, class_entry, feature_rule] {
                assert_silent(&format_four(make(vec![row(label, "Text.")])));
            }
        }
    }

    fn emphasis(c: Vec<Inline>) -> Inline {
        Inline::Em { c }
    }

    #[test]
    fn every_spelling_of_a_row_is_rejected() {
        let text = || Inline::text(" Text.");
        let forms = [
            (
                "colon outside the bold",
                vec![strong("Replaces"), Inline::text(": Text.")],
            ),
            ("no colon", vec![strong("Replaces"), text()]),
            ("lower case", vec![strong("usage:"), text()]),
            ("upper case", vec![strong("PASSIVE ABILITY:"), text()]),
            ("numbered, lower case", vec![strong("ability2:"), text()]),
            (
                "level row, lower case",
                vec![strong("at 8th level:"), text()],
            ),
            (
                "lead with the comma outside",
                vec![strong("At 8th level"), Inline::text(", text.")],
            ),
            (
                "emphasis around the row",
                vec![emphasis(vec![strong("Usage:"), text()])],
            ),
            (
                "emphasis around the label",
                vec![emphasis(vec![strong("Usage:")]), text()],
            ),
        ];
        for (form, content) in forms {
            assert_rejected(archetype(vec![paragraph(content)]), form);
        }
    }

    #[test]
    fn bold_subheads_and_other_labels_are_no_rows() {
        // A bardic masterpiece prints `Action` as a subhead.
        assert_silent(&format_four(plain_option(vec![
            paragraph(vec![strong("Action")]),
            paragraph(vec![emphasis(vec![strong("Usage")])]),
            row("Special", "Text."),
            row("At 21st century", "Text."),
            paragraph(vec![strong("Vow of Peace:"), Inline::text(" Text.")]),
        ])));
    }

    #[test]
    fn only_the_listed_rule_entries_are_read() {
        assert_rejected(rule("ref/ability/vows", vec![row("Info", "Text.")]), "Info");
        assert_silent(&format_four(rule(
            "ref/ability/evasion",
            vec![row("Passive", "Text.")],
        )));
    }

    #[test]
    fn class_error_points_to_the_import_row_after_printed_text() {
        let entry = class_entry(vec![row("Role", "Printed."), row("Usage", "Once.")]);
        let corpus = crate::testkit::corpus_in_format(crate::FEATURES_FORMAT, vec![entry]);
        let stored = &corpus.entries["ref/class/test"];
        let line = stored
            .text
            .lines()
            .position(|l| l.starts_with("**Usage:**"))
            .unwrap()
            + 1;
        let mut report = Report::default();
        check_import_rows(&corpus, &mut report);
        assert_eq!(report.problems.len(), 1);
        assert!(report.problems[0].starts_with(&format!("{}:{line}:", stored.path.display())));
    }

    #[test]
    fn printed_run_ins_and_older_formats_remain_valid() {
        assert_silent(&format_four(archetype(vec![
            row("Special", "A printed requirement."),
            row("Prerequisite", "Printed text."),
            row("Element", "Fire."),
            row("Deities", "Printed text."),
            row("Spells", "Printed text."),
            row("Replacement Power", "A printed label."),
            paragraph(vec![Inline::text("At 8th level, the bonus increases.")]),
        ])));
        assert_silent(&check(vec![archetype(canonical("Example"))]).0);
    }

    /// The report of the rule on entries, and the corpus.
    fn check(entries: Vec<cast_iron_schema::RuleEntry>) -> (Report, Corpus) {
        let corpus = crate::testkit::corpus_in_format(2, entries);
        let mut report = Report::default();
        check_class_option_powers(&corpus, &mut report);
        (report, corpus)
    }

    /// Asserts that the rule reports nothing at all, as an error or as a warning.
    fn assert_silent(report: &Report) {
        assert!(report.problems.is_empty(), "{:?}", report.problems);
        assert!(report.warnings.is_empty(), "{:?}", report.warnings);
    }

    /// A power with its `Gained` row after the effect, and the same power in canonical form.
    fn failing(label: &str) -> Vec<Block> {
        vec![
            name(label),
            row("Passive", "It works."),
            row("Gained", "At 1st Level"),
        ]
    }

    fn canonical(label: &str) -> Vec<Block> {
        vec![
            name(label),
            row("Gained", "At 1st Level"),
            row("Passive", "It works."),
        ]
    }

    #[test]
    fn printed_level_prose_below_a_subhead_is_valid_in_format_four() {
        let body = vec![
            name("Night Sight"),
            paragraph(vec![Inline::text("At 8th level, the range doubles.")]),
        ];
        let entry = option("ref/hex/night", EntryKind::ClassOption, body);
        let run = |format| {
            let corpus = crate::testkit::corpus_in_format(format, vec![entry.clone()]);
            let mut report = Report::default();
            check_class_option_powers(&corpus, &mut report);
            report.problems
        };
        assert_eq!(run(crate::FEATURES_FORMAT), Vec::<String>::new());
        assert_eq!(run(crate::FEATURES_FORMAT - 1).len(), 1);
    }

    #[test]
    fn a_new_invalid_power_is_an_error_with_its_place_id_name_and_reason() {
        let mut body = canonical("Fine Power (Ex)");
        body.extend(failing("Bad Power (Su)"));
        let (report, corpus) = check(vec![option(
            "ref/hex/example",
            EntryKind::ClassOption,
            body,
        )]);
        // The power is the one error; the summary is the one warning.
        assert_eq!(report.problems.len(), 1, "{:?}", report.problems);
        assert_eq!(report.warnings.len(), 1, "{:?}", report.warnings);
        let error = &report.problems[0];
        assert!(error.contains("entries/hex/example.md:"), "{error}");
        assert!(error.contains("entry `ref/hex/example`"), "{error}");
        assert!(error.contains("the power `Bad Power (Su)`"), "{error}");
        assert!(error.contains("[out-of-order]"), "{error}");
        // The line is the line of the name in the entry file.
        let line: usize = error
            .split("example.md:")
            .nth(1)
            .and_then(|rest| rest.split(':').next())
            .and_then(|digits| digits.parse().ok())
            .expect("a line number");
        let stored = &corpus.entries["ref/hex/example"];
        assert_eq!(
            stored.text.lines().nth(line - 1),
            Some("**Bad Power (Su)**"),
            "{}",
            stored.text
        );
        // The summary names the counts and stays a warning.
        assert!(
            report.warnings[0].contains(
                "1 of 2 class-option powers are not in the canonical form, in 1 of 1 entries"
            ),
            "{:?}",
            report.warnings
        );
    }

    #[test]
    fn two_powers_with_one_name_report_their_own_lines() {
        let mut body = failing("Twin (Su)");
        body.extend(failing("Twin (Su)"));
        let (report, _) = check(vec![option("ref/hex/twin", EntryKind::ClassOption, body)]);
        assert_eq!(report.problems.len(), 2, "{:?}", report.problems);
        let lines: Vec<&str> = report
            .problems
            .iter()
            .map(|error| {
                error
                    .split("twin.md:")
                    .nth(1)
                    .unwrap()
                    .split(':')
                    .next()
                    .unwrap()
            })
            .collect();
        assert_ne!(lines[0], lines[1], "{:?}", report.problems);
    }

    #[test]
    fn a_matching_line_inside_an_earlier_paragraph_does_not_take_the_error() {
        // A hard break puts `**Bad Power (Su)**` alone on a line of a prose paragraph.
        let prose = paragraph(vec![
            Inline::text("Intro"),
            Inline::Break,
            strong("Bad Power (Su)"),
        ]);
        let mut body = vec![prose];
        body.extend(failing("Bad Power (Su)"));
        let (report, corpus) = check(vec![option("ref/hex/prose", EntryKind::ClassOption, body)]);
        let line: usize = report.problems[0]
            .split("prose.md:")
            .nth(1)
            .and_then(|rest| rest.split(':').next())
            .and_then(|digits| digits.parse().ok())
            .expect("a line number");
        let text = &corpus.entries["ref/hex/prose"].text;
        let lines: Vec<&str> = text.lines().collect();
        let matching: Vec<usize> = lines
            .iter()
            .enumerate()
            .filter(|(_, l)| **l == "**Bad Power (Su)**")
            .map(|(i, _)| i + 1)
            .collect();
        assert_eq!(matching.len(), 2, "{text}");
        assert_eq!(line, matching[1], "{text}");
    }

    #[test]
    fn the_owner_cases_of_2026_11_21_pass_or_fail_with_their_own_reason() {
        let canonical = vec![
            name("Noble Visage (Su)"),
            row("Passive", "A bonus."),
            row("Standard", "Touch an ally."),
            row("Usage", "3 + Wisdom modifier times/day"),
            row("Replaces", "The inspiring word ability"),
            name("Natural Spell Combat (Ex)"),
            row("Choice", "One spell."),
            row("Ability", "Use spell combat."),
            row("Special", "More than once."),
            paragraph(vec![Inline::text("Another paragraph of the note.")]),
            // A section label that holds upgrade-like rows is no power.
            name("Base Evolutions"),
            row("At 1st Level", "Gain an evolution."),
        ];
        let (report, _) = check(vec![option(
            "ref/domain/nobility",
            EntryKind::ClassOption,
            canonical,
        )]);
        assert_silent(&report);

        // The action row first, then the passive row, is print's order and valid.
        let (report, _) = check(vec![option(
            "ref/domain/backwards",
            EntryKind::ClassOption,
            vec![
                name("Backwards (Su)"),
                row("Standard", "Touch."),
                row("Passive", "A bonus."),
            ],
        )]);
        assert_silent(&report);

        // Two actions are two effect rows.
        let (report, _) = check(vec![option(
            "ref/domain/twice",
            EntryKind::ClassOption,
            vec![
                name("Twice (Su)"),
                row("Standard", "Touch."),
                row("Swift", "Again."),
            ],
        )]);
        assert_eq!(report.problems.len(), 1, "{:?}", report.problems);
        assert!(
            report.problems[0].contains("[multiple-effect-rows]"),
            "{:?}",
            report.problems
        );
    }

    #[test]
    fn canonical_powers_and_other_kinds_report_nothing() {
        let (report, _) = check(vec![option(
            "ref/hex/fine",
            EntryKind::ClassOption,
            canonical("Fine (Ex)"),
        )]);
        assert_silent(&report);
        // The same failing body in an entry of another kind is not checked.
        let (report, _) = check(vec![option(
            "ref/rule/other",
            EntryKind::Rule,
            failing("Bad (Su)"),
        )]);
        assert_silent(&report);
    }
}
