//! The corpus-check rule for class-option powers (#537).
//!
//! A class-option power is a bold name paragraph followed by labeled rows. The decision
//! `2026-11-20-class-option-power-layout` fixes one canonical row order, and
//! `cast_iron_schema::power` holds the one classifier and validator for it. This rule runs them on
//! every `class_option` entry and reports each candidate that fails validation as an error, with
//! its path, line, entry id, power name and reasons. It was a warning until the pin of corpus
//! v0.1.35 resolved the review queue (#557).
//!
//! A power that print cannot settle is listed in `power-exceptions.toml` in the corpus root (see
//! `docs/corpus-format.md`, "Class-option powers", section "Power exceptions"): the rule skips a
//! failing power that the file names, and reports an exception that names no power (unused), or a
//! power that passes (obsolete), as an error. The summary line stays a warning.

use crate::check::{Report, body_text};
use crate::load::{Corpus, Stored};
use cast_iron_schema::EntryKind;
use cast_iron_schema::power::{BlockKind, candidates, classify, is_import_row, validate_power};
use serde::Deserialize;
use std::collections::BTreeSet;
use std::path::Path;

/// The optional file in the corpus root that lists the powers allowed to fail validation.
pub const EXCEPTIONS_FILE: &str = "power-exceptions.toml";

/// `power-exceptions.toml`: one `[[exception]]` row per power. The corpus repository's script
/// checks `span_sha256` against the power's source text; the rule here requires its form (64
/// lowercase hex digits) and does not compute it.
#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct ExceptionFile {
    #[serde(default)]
    exception: Vec<toml::Spanned<PowerException>>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct PowerException {
    /// The entry id (`ref/hkorder/order-of-the-chain`).
    id: String,
    /// The power's name as the entry writes it (`Reckoning`).
    name: String,
    /// Which power of that name in the entry, counting from 1.
    occurrence: u32,
    /// The SHA-256 of the power's source text, for the corpus repository's own check.
    span_sha256: String,
    /// Why print cannot settle the power.
    reason: String,
    /// The book title and page that was checked, or why none exists.
    print: String,
}

/// An entry id, a power name and an occurrence.
type PowerKey = (String, String, u32);

impl PowerException {
    fn key(&self) -> PowerKey {
        (self.id.clone(), self.name.clone(), self.occurrence)
    }
}

/// The 1-based line that byte `offset` of `text` is on.
fn line_at(text: &str, offset: usize) -> usize {
    text[..offset.min(text.len())].matches('\n').count() + 1
}

/// Reads and validates the exceptions file of the corpus in `dir`. A missing file holds no
/// exception.
fn read_exceptions(dir: &Path) -> Result<Vec<PowerException>, String> {
    let path = dir.join(EXCEPTIONS_FILE);
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(format!("{EXCEPTIONS_FILE}:1: cannot read file: {error}")),
    };
    parse_exceptions(&text)
}

fn parse_exceptions(text: &str) -> Result<Vec<PowerException>, String> {
    let file: ExceptionFile = toml::from_str(text).map_err(|error| {
        let line = error.span().map_or(1, |span| line_at(text, span.start));
        format!("{EXCEPTIONS_FILE}:{line}: {}", error.message())
    })?;
    let mut seen = BTreeSet::new();
    let mut rows = Vec::new();
    for spanned in file.exception {
        let line = line_at(text, spanned.span().start);
        let row = spanned.into_inner();
        let at = |message: String| {
            format!(
                "{EXCEPTIONS_FILE}:{line}: exception `{}` of entry `{}`: {message}",
                row.name, row.id
            )
        };
        if row.occurrence == 0 {
            return Err(at("`occurrence` counts from 1".into()));
        }
        if row.span_sha256.len() != 64
            || !row
                .span_sha256
                .bytes()
                .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
        {
            return Err(at("`span_sha256` is 64 lowercase hex digits".into()));
        }
        if row.reason.trim().is_empty() || row.print.trim().is_empty() {
            return Err(at("`reason` and `print` need a text".into()));
        }
        if !seen.insert(row.key()) {
            return Err(at(format!(
                "a second exception for occurrence {}",
                row.occurrence
            )));
        }
        rows.push(row);
    }
    Ok(rows)
}

/// The 1-based line of the top-level body block `index`, as the parser recorded it. An entry that
/// carries no recorded lines (one built in a test) falls back to the first line of its body.
fn block_line(stored: &Stored, index: usize) -> usize {
    stored
        .block_lines
        .get(index)
        .copied()
        .unwrap_or_else(|| body_text(&stored.text).0)
}

pub(crate) fn check_class_option_powers(corpus: &Corpus, report: &mut Report) {
    match read_exceptions(&corpus.dir) {
        Ok(exceptions) => check_powers(corpus, &exceptions, report),
        Err(error) => {
            report.problems.push(error);
            check_powers(corpus, &[], report);
        }
    }
}

// The importer also generated metadata outside power blocks. "Spells" is a
// printed run-in in archetypes and classes, but an import row in class options.
fn is_feature_import(kind: EntryKind, block: &BlockKind<'_>) -> bool {
    is_import_row(block)
        || matches!(block, BlockKind::Row(row) if
        matches!(row.label.as_str(), "Details" | "Gained class skills" | "Lost class skills")
        || (kind == EntryKind::ClassOption && row.label == "Spells"))
}

fn check_powers(corpus: &Corpus, exceptions: &[PowerException], report: &mut Report) {
    let wanted: BTreeSet<PowerKey> = exceptions.iter().map(PowerException::key).collect();
    // The exceptions that name a failing power, and those that name one that passes.
    let mut used: BTreeSet<PowerKey> = BTreeSet::new();
    let mut passing: BTreeSet<PowerKey> = BTreeSet::new();
    let mut candidate_total = 0usize;
    let mut failing_total = 0usize;
    let mut excepted_total = 0usize;
    let mut failing_entries = 0usize;
    let mut candidate_entries = 0usize;
    for stored in corpus.entries.values() {
        let entry = &stored.entry;
        // Check individual rows before candidate detection or exception handling.
        if corpus.config.format >= crate::FEATURES_FORMAT
            && (entry.kind == EntryKind::Archetype || !entry.fields.features().is_empty())
        {
            for (index, block) in entry.body.iter().enumerate() {
                if is_feature_import(entry.kind, &classify(block)) {
                    report.problems.push(format!(
                        "{}:{}: [feature-prose] entry `{}` has a bold import row; use printed feature prose",
                        stored.path.display(), block_line(stored, index), entry.id
                    ));
                }
            }
        }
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
            let key: PowerKey = (
                entry.id.to_string(),
                candidate.name.clone(),
                u32::try_from(candidate.occurrence).unwrap_or(u32::MAX),
            );
            let excepted = wanted.contains(&key);
            let Err(problems) = validate_power(candidate.blocks(&entry.body)) else {
                if excepted {
                    passing.insert(key);
                }
                continue;
            };
            if excepted {
                used.insert(key);
                excepted_total += 1;
                continue;
            }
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
    for row in exceptions {
        let key = row.key();
        if used.contains(&key) {
            continue;
        }
        let why = if passing.contains(&key) {
            "the power is in the canonical form; remove the exception"
        } else {
            "no class-option power matches; remove the exception"
        };
        report.problems.push(format!(
            "{EXCEPTIONS_FILE}: [powers] exception for `{}` (occurrence {}) of entry `{}`: {why}",
            row.name, row.occurrence, row.id
        ));
    }
    if failing_total > 0 {
        let excepted = if excepted_total > 0 {
            format!("; {excepted_total} more have an exception in `{EXCEPTIONS_FILE}`")
        } else {
            String::new()
        };
        report.warnings.push(format!(
            "{failing_total} of {candidate_total} class-option powers are not in the canonical form, in {failing_entries} of {candidate_entries} entries that hold a power{excepted}"
        ));
    } else if excepted_total > 0 {
        report.warnings.push(format!(
            "{excepted_total} of {candidate_total} class-option powers have an exception in `{EXCEPTIONS_FILE}` and no other is outside the canonical form"
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testkit::{corpus, paragraph, rule};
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
        check_powers(&corpus, &[], &mut report);
        report
    }

    #[test]
    fn archetypes_reject_even_isolated_import_rows() {
        use cast_iron_schema::power::{ALIAS_LABELS, EFFECT_LABELS};
        for label in EFFECT_LABELS.into_iter().chain(ALIAS_LABELS).chain([
            "Ability2",
            "Action",
            "Action2",
            "Gained",
            "Flavor",
            "Choice",
            "Info",
            "Usage",
            "Prereq",
            "Replaces",
            "Alters",
            "Replace",
            "Alter",
            "Modifies",
            "At 8th Level",
        ]) {
            let report = format_four(archetype(vec![row(label, "Text.")]));
            assert_eq!(report.problems.len(), 1, "{label}");
            assert!(report.problems[0].contains("[feature-prose] entry `ref/arc/test`"));
        }
        let lead = paragraph(vec![strong("At 8th level,"), Inline::text(" text.")]);
        assert_eq!(format_four(archetype(vec![lead])).problems.len(), 1);
    }

    #[test]
    fn feature_facts_switch_an_option_from_rows_to_printed_prose() {
        let mut entry = option("ref/hex/test", EntryKind::ClassOption, canonical("Example"));
        assert!(format_four(entry.clone()).problems.is_empty());
        let TypedFields::ClassOption(fields) = &mut entry.fields else {
            unreachable!()
        };
        fields.features.push(cast_iron_schema::FeatureFact {
            anchor: "example".into(),
            level: Some(1),
        });
        let report = format_four(entry);
        assert_eq!(report.problems.len(), 2);
        assert!(
            report
                .problems
                .iter()
                .all(|p| p.contains("[feature-prose]"))
        );
    }

    #[test]
    fn converted_options_reject_metadata_outside_power_blocks() {
        for label in [
            "Details",
            "Spells",
            "Gained class skills",
            "Lost class skills",
        ] {
            let mut entry = option(
                "ref/hex/test",
                EntryKind::ClassOption,
                vec![row(label, "Fly, Swim")],
            );
            assert_silent(&format_four(entry.clone()));
            let TypedFields::ClassOption(fields) = &mut entry.fields else {
                unreachable!()
            };
            fields.features.push(cast_iron_schema::FeatureFact {
                anchor: "example".into(),
                level: None,
            });
            let report = format_four(entry);
            assert_eq!(report.problems.len(), 1, "{label}");
            assert!(report.problems[0].contains("[feature-prose]"));
        }
    }

    #[test]
    fn class_error_points_to_the_import_row_after_printed_text() {
        let mut entry = rule(
            "ref/class/test",
            vec![row("Role", "Printed."), row("Usage", "Once.")],
        );
        entry.kind = EntryKind::Class;
        entry.fields = TypedFields::Class(cast_iron_schema::ClassFields {
            features: vec![cast_iron_schema::FeatureFact {
                anchor: "example".into(),
                level: None,
            }],
            ..Default::default()
        });
        let corpus = crate::testkit::corpus_in_format(crate::FEATURES_FORMAT, vec![entry]);
        let stored = &corpus.entries["ref/class/test"];
        let line = stored
            .text
            .lines()
            .position(|l| l.starts_with("**Usage:**"))
            .unwrap()
            + 1;
        let mut report = Report::default();
        check_powers(&corpus, &[], &mut report);
        assert_eq!(report.problems.len(), 1);
        assert!(report.problems[0].starts_with(&format!("{}:{line}:", stored.path.display())));
    }

    #[test]
    fn printed_run_ins_and_pre_transition_archetypes_remain_valid() {
        assert_silent(&format_four(archetype(vec![
            row("Special", "A printed requirement."),
            row("Spells", "Printed text."),
            row("Replacement Power", "A printed label."),
            paragraph(vec![Inline::text("At 8th level, the bonus increases.")]),
        ])));
        assert_silent(&check(vec![archetype(canonical("Example"))]).0);
    }

    /// The report of the rule on entries and no exceptions file, and the corpus.
    fn check(entries: Vec<cast_iron_schema::RuleEntry>) -> (Report, Corpus) {
        let corpus = corpus(entries);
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

    fn excepted(entries: Vec<cast_iron_schema::RuleEntry>, file: &str) -> Report {
        let corpus = corpus(entries);
        let exceptions = parse_exceptions(file).expect("a valid exceptions file");
        let mut report = Report::default();
        check_powers(&corpus, &exceptions, &mut report);
        report
    }

    const BAD_POWER_EXCEPTION: &str = r#"
[[exception]]
id = "ref/hex/example"
name = "Bad Power (Su)"
occurrence = 1
span_sha256 = "0000000000000000000000000000000000000000000000000000000000000000"
reason = "print cannot settle it"
print = "Core Rulebook p. 1"
"#;

    #[test]
    fn an_exception_passes_the_failing_power_it_names_and_the_summary_counts_it() {
        let mut body = canonical("Fine Power (Ex)");
        body.extend(failing("Bad Power (Su)"));
        body.extend(failing("Other Bad Power (Su)"));
        let report = excepted(
            vec![option("ref/hex/example", EntryKind::ClassOption, body)],
            BAD_POWER_EXCEPTION,
        );
        // The power without an exception is the one error; the summary is the one warning.
        assert_eq!(report.problems.len(), 1, "{:?}", report.problems);
        assert!(
            report.problems[0].contains("`Other Bad Power (Su)`"),
            "{:?}",
            report.problems
        );
        assert_eq!(report.warnings.len(), 1, "{:?}", report.warnings);
        assert!(
            report.warnings[0].contains("1 of 3 class-option powers are not in the canonical form")
                && report.warnings[0]
                    .contains("1 more have an exception in `power-exceptions.toml`"),
            "{:?}",
            report.warnings
        );
    }

    #[test]
    fn with_every_failing_power_excepted_no_error_and_one_note_remain() {
        let report = excepted(
            vec![option(
                "ref/hex/example",
                EntryKind::ClassOption,
                failing("Bad Power (Su)"),
            )],
            BAD_POWER_EXCEPTION,
        );
        assert!(report.problems.is_empty(), "{:?}", report.problems);
        assert_eq!(report.warnings.len(), 1, "{:?}", report.warnings);
        assert!(
            report.warnings[0].contains("1 of 1 class-option powers have an exception"),
            "{:?}",
            report.warnings
        );
    }

    #[test]
    fn an_exception_counts_the_occurrence_among_powers_of_one_name() {
        let mut body = canonical("Twin (Su)");
        body.extend(failing("Twin (Su)"));
        let file = BAD_POWER_EXCEPTION
            .replace("Bad Power (Su)", "Twin (Su)")
            .replace("occurrence = 1", "occurrence = 2");
        let report = excepted(
            vec![option("ref/hex/example", EntryKind::ClassOption, body)],
            &file,
        );
        assert!(report.problems.is_empty(), "{:?}", report.problems);
        assert_eq!(report.warnings.len(), 1, "{:?}", report.warnings);
        assert!(
            report.warnings[0].contains("have an exception"),
            "{:?}",
            report.warnings
        );
        // The same exception for occurrence 1 names a power that passes.
        let mut body = canonical("Twin (Su)");
        body.extend(failing("Twin (Su)"));
        let file = file.replace("occurrence = 2", "occurrence = 1");
        let report = excepted(
            vec![option("ref/hex/example", EntryKind::ClassOption, body)],
            &file,
        );
        assert!(
            report
                .problems
                .iter()
                .any(|error| error.contains("remove the exception")
                    && error.contains("canonical form")),
            "{:?}",
            report.problems
        );
    }

    #[test]
    fn an_obsolete_or_unused_exception_is_an_error() {
        // Obsolete: the power it names passes.
        let report = excepted(
            vec![option(
                "ref/hex/example",
                EntryKind::ClassOption,
                canonical("Bad Power (Su)"),
            )],
            BAD_POWER_EXCEPTION,
        );
        assert_eq!(report.problems.len(), 1, "{:?}", report.problems);
        assert!(
            report.problems[0]
                .contains("power-exceptions.toml: [powers] exception for `Bad Power (Su)`")
                && report.problems[0].contains("the power is in the canonical form"),
            "{:?}",
            report.problems
        );
        // Unused: no power in the corpus matches it.
        let report = excepted(
            vec![option(
                "ref/hex/other",
                EntryKind::ClassOption,
                failing("Bad Power (Su)"),
            )],
            BAD_POWER_EXCEPTION,
        );
        assert!(
            report
                .problems
                .iter()
                .any(|error| error.contains("no class-option power matches")),
            "{:?}",
            report.problems
        );
        // The failing power in the other entry is an error too.
        assert!(
            report
                .problems
                .iter()
                .any(|error| error.contains("is not in the canonical form: ")),
            "{:?}",
            report.problems
        );
    }

    #[test]
    fn the_exceptions_file_is_read_strictly() {
        assert!(parse_exceptions("").expect("an empty file").is_empty());
        let rows = parse_exceptions(BAD_POWER_EXCEPTION).expect("a valid file");
        assert_eq!(rows.len(), 1);
        for (broken, fragment) in [
            (
                BAD_POWER_EXCEPTION.replace("occurrence = 1", "occurrence = 0"),
                "counts from 1",
            ),
            (
                BAD_POWER_EXCEPTION.replace("print cannot settle it", " "),
                "need a text",
            ),
            (
                BAD_POWER_EXCEPTION.replace("occurrence = 1", "occurrence = 1\nextra = 1"),
                "unknown field",
            ),
            (
                format!("{BAD_POWER_EXCEPTION}{BAD_POWER_EXCEPTION}"),
                "a second exception",
            ),
            (
                BAD_POWER_EXCEPTION.replace(&"0".repeat(64), "abc"),
                "64 lowercase hex digits",
            ),
            (
                BAD_POWER_EXCEPTION.replace(&"0".repeat(64), &"A".repeat(64)),
                "64 lowercase hex digits",
            ),
            (
                BAD_POWER_EXCEPTION.replace(
                    "span_sha256 = \"0000000000000000000000000000000000000000000000000000000000000000\"\n",
                    "",
                ),
                "missing field `span_sha256`",
            ),
        ] {
            let error = parse_exceptions(&broken).expect_err(&broken);
            assert!(
                error.starts_with("power-exceptions.toml:") && error.contains(fragment),
                "{error}"
            );
        }
    }

    #[test]
    fn an_error_inside_a_row_names_the_line_of_that_row() {
        let file = format!(
            "{BAD_POWER_EXCEPTION}{}",
            BAD_POWER_EXCEPTION.replace("occurrence = 1", "occurrence = 0")
        );
        let error = parse_exceptions(&file).expect_err("the second row is bad");
        // The row's span starts at its first key, the line after its `[[exception]]` header.
        let second_row = BAD_POWER_EXCEPTION.lines().count() + 2;
        assert!(
            error.starts_with(&format!("power-exceptions.toml:{second_row}:")),
            "{error} (the second row's first key is on line {second_row})"
        );
    }

    #[test]
    fn a_bad_exceptions_file_is_a_problem_and_a_missing_one_is_not() {
        let dir = std::env::temp_dir().join(format!("cast-iron-powers-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("a temporary directory");
        assert!(
            read_exceptions(&dir)
                .expect("no file, no exception")
                .is_empty()
        );
        std::fs::write(dir.join(EXCEPTIONS_FILE), "[[exception]]\nid = 1\n").expect("write");
        let error = read_exceptions(&dir).expect_err("a bad file");
        assert!(error.starts_with("power-exceptions.toml:2:"), "{error}");
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn a_malformed_file_is_one_problem_and_the_failing_powers_still_fail() {
        let dir = std::env::temp_dir().join(format!("cast-iron-powers-bad-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("a temporary directory");
        std::fs::write(dir.join(EXCEPTIONS_FILE), "[[exception]]\nid = 1\n").expect("write");
        let mut corpus = corpus(vec![option(
            "ref/hex/example",
            EntryKind::ClassOption,
            failing("Bad Power (Su)"),
        )]);
        corpus.dir = dir.clone();
        let mut report = Report::default();
        check_class_option_powers(&corpus, &mut report);
        std::fs::remove_dir_all(&dir).ok();
        // The file error comes first; with no exception read, the failing power is an error too.
        assert_eq!(report.problems.len(), 2, "{:?}", report.problems);
        assert!(report.problems[0].starts_with("power-exceptions.toml:"));
        assert!(
            report.problems[1].contains("`Bad Power (Su)`"),
            "{:?}",
            report.problems
        );
    }

    #[test]
    fn an_exception_for_an_entry_that_is_not_a_class_option_matches_no_power() {
        // The same failing body in a rule entry is not checked, so the exception names nothing.
        let report = excepted(
            vec![option(
                "ref/hex/example",
                EntryKind::Rule,
                failing("Bad Power (Su)"),
            )],
            BAD_POWER_EXCEPTION,
        );
        assert_eq!(report.problems.len(), 1, "{:?}", report.problems);
        assert!(
            report.problems[0].contains("no class-option power matches"),
            "{:?}",
            report.problems
        );
    }
}
