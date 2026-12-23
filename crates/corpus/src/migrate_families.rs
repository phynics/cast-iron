//! `migrate-family-kinds`: give the deity and creature template entries their own kind (#673).
//!
//! The entries are rules until a corpus says otherwise. This step changes the `kind` line of an
//! entry and nothing else: no file moves, no id and no body changes, and the corpus format number
//! stays.
//!
//! The rule that selects an entry uses its directory and the labels its body prints, never its
//! title or prose:
//!
//! - `entries/faith/`: a `rule` that prints `Alignment`, `Pantheon`, `Areas of Concern` and
//!   `Favored Weapon` becomes a `deity`.
//! - `entries/template/`: a `rule` that prints `Challenge rating`, and one of `Acquired`,
//!   `Inherited` and `Simple`, becomes a `template`.
//!
//! Every other entry of the two directories is listed with the reason it stays.

use crate::{Corpus, Stored};
use cast_iron_schema::headings::plain_text;
use cast_iron_schema::{Block, EntryKind, Inline};
use std::fs;
use std::path::Path;

struct Family {
    dir: &'static str,
    kind: EntryKind,
    /// Every one of these labels is printed.
    all: &'static [&'static str],
    /// At least one of these is printed too; empty when `all` is enough.
    any: &'static [&'static str],
}

const FAMILIES: [Family; 2] = [
    Family {
        dir: "entries/faith",
        kind: EntryKind::Deity,
        all: &[
            "Alignment",
            "Pantheon",
            "Areas of Concern",
            "Favored Weapon",
        ],
        any: &[],
    },
    Family {
        dir: "entries/template",
        kind: EntryKind::Template,
        all: &["Challenge rating"],
        any: &["Acquired", "Inherited", "Simple"],
    },
];

/// The bold labels that open a row of a top-level paragraph, without their colon.
fn labels(body: &[Block]) -> Vec<String> {
    let mut found = Vec::new();
    for block in body {
        if let Block::Paragraph { content, .. } = block
            && matches!(content.first(), Some(Inline::Strong { .. }))
        {
            found.extend(content.iter().filter_map(|inline| match inline {
                Inline::Strong { c } => {
                    Some(plain_text(c).trim().trim_end_matches(':').to_string())
                }
                _ => None,
            }));
        }
    }
    found
}

/// What the step does with one entry of a family's directory.
#[derive(Debug, PartialEq, Eq)]
enum Verdict {
    Convert,
    Done,
    LeaveOut(String),
}

fn verdict(family: &Family, kind: EntryKind, body: &[Block]) -> Verdict {
    if kind == family.kind {
        return Verdict::Done;
    }
    if kind != EntryKind::Rule {
        return Verdict::LeaveOut(format!("kind is `{}`, not `rule`", kind.slug()));
    }
    let printed = labels(body);
    let has = |label: &str| printed.iter().any(|p| p.eq_ignore_ascii_case(label));
    let missing: Vec<&str> = family.all.iter().copied().filter(|l| !has(l)).collect();
    if !missing.is_empty() {
        return Verdict::LeaveOut(format!("prints no `{}`", missing.join("`, no `")));
    }
    if !family.any.is_empty() && !family.any.iter().any(|l| has(l)) {
        return Verdict::LeaveOut(format!("prints none of `{}`", family.any.join("`, `")));
    }
    Verdict::Convert
}

/// The file with the `kind` line of its header changed. The header's line is the first one; the
/// `kind` of `[fields]` follows it and stays.
fn with_kind(stored: &Stored, kind: EntryKind) -> Result<String, String> {
    let from = "\nkind = \"rule\"\n";
    if !stored.text.contains(from) {
        return Err(format!(
            "{}: no `kind = \"rule\"` line to change",
            stored.path.display()
        ));
    }
    Ok(stored
        .text
        .replacen(from, &format!("\nkind = \"{}\"\n", kind.slug()), 1))
}

/// Runs the step and returns its report. A rerun changes nothing.
pub fn migrate_family_kinds(dir: &Path) -> Result<String, String> {
    let corpus = Corpus::load(dir).map_err(|errors| {
        let lines: Vec<String> = errors.iter().map(ToString::to_string).collect();
        format!("could not read the corpus:\n{}", lines.join("\n"))
    })?;
    let mut report = String::new();
    for family in &FAMILIES {
        let (mut converted, mut done, mut left) = (0, 0, Vec::new());
        for stored in corpus.entries.values() {
            if !stored.path.starts_with(family.dir) {
                continue;
            }
            match verdict(family, stored.entry.kind, &stored.entry.body) {
                Verdict::Convert => {
                    let path = dir.join(&stored.path);
                    fs::write(&path, with_kind(stored, family.kind)?)
                        .map_err(|e| format!("cannot write {}: {e}", path.display()))?;
                    converted += 1;
                }
                Verdict::Done => done += 1,
                Verdict::LeaveOut(reason) => {
                    left.push(format!("  {}: {reason}\n", stored.entry.id));
                }
            }
        }
        report.push_str(&format!(
            "{}: {converted} converted to `{}`, {done} already `{}`, {} left out\n",
            family.dir,
            family.kind.slug(),
            family.kind.slug(),
            left.len()
        ));
        report.extend(left);
    }
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(label: &str) -> Block {
        Block::Paragraph {
            style: Default::default(),
            content: vec![Inline::Strong {
                c: vec![Inline::text(label)],
            }],
        }
    }

    #[test]
    fn a_rule_is_converted_by_the_labels_it_prints_and_a_converted_one_stays() {
        let template = &FAMILIES[1];
        let body = [row("Acquired:"), row("Challenge rating:")];
        assert_eq!(verdict(template, EntryKind::Rule, &body), Verdict::Convert);
        assert_eq!(verdict(template, EntryKind::Template, &body), Verdict::Done);
        assert_eq!(
            verdict(template, EntryKind::Rule, &body[..1]),
            Verdict::LeaveOut("prints no `Challenge rating`".into())
        );
        assert_eq!(
            verdict(template, EntryKind::Rule, &body[1..]),
            Verdict::LeaveOut("prints none of `Acquired`, `Inherited`, `Simple`".into())
        );
        assert_eq!(
            verdict(template, EntryKind::Creature, &body),
            Verdict::LeaveOut("kind is `creature`, not `rule`".into())
        );
    }
}
