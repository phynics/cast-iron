//! `feat-prerequisites.json`: what a row of the feat list shows under the title (#919).

use cast_iron_schema::{FeatPrerequisite, FeatPrerequisites, RuleEntry, TypedFields};

/// The prerequisite line of every feat that has one, in the order of `entries` (sorted by id).
pub fn prerequisites(entries: &[RuleEntry]) -> FeatPrerequisites {
    let mut feats = Vec::new();
    for entry in entries {
        if let TypedFields::Feat(fields) = &entry.fields
            && let Some(value) = &fields.prerequisites
        {
            let line = plain_line(value);
            if !line.is_empty() {
                feats.push(FeatPrerequisite(entry.id.clone(), line));
            }
        }
    }
    FeatPrerequisites { feats }
}

/// The value as one line of plain text: `[label](target)` leaves its label and `*` is dropped.
/// The field is free text, not checked inline notation: `Skill Focus (Knowledge [any])` and a lone
/// `*` are printed there, so the inline parser would refuse it.
fn plain_line(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    let mut rest = value;
    while let Some(open) = rest.find('[') {
        out.push_str(&rest[..open]);
        let after = &rest[open + 1..];
        let link = after.find(['[', ']']).and_then(|end| {
            let target = after[end..].strip_prefix("](")?;
            let close = target.find(')')?;
            Some((&after[..end], &target[close + 1..]))
        });
        match link {
            Some((label, next)) => {
                out.push_str(label);
                rest = next;
            }
            None => {
                out.push('[');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out.replace('*', "")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use cast_iron_schema::{EntryId, EntryKind, FeatFields};

    fn feat(id: &str, prerequisites: Option<&str>) -> RuleEntry {
        RuleEntry {
            id: EntryId::parse(id).unwrap(),
            kind: EntryKind::Feat,
            title: id.into(),
            aon: None,
            source_ids: vec!["book".into()],
            sources: vec![],
            expanded_in: vec![],
            stat_sets: vec![],
            stat_terms: vec![],
            section: vec![],
            parent: None,
            body: vec![],
            fields: TypedFields::Feat(FeatFields {
                prerequisites: prerequisites.map(str::to_string),
                ..Default::default()
            }),
            tags: vec![],
            race_group: None,
            affliction: None,
            trap: None,
            weapon: None,
            armor: None,
            price_cp: None,
            links: vec![],
            provenance: vec![],
            license_refs: vec![],
            relations: vec![],
        }
    }

    #[test]
    fn a_line_is_plain_text_and_a_feat_without_prerequisites_has_none() {
        let entries = [
            feat(
                "ref/feat/a",
                Some("Str 13, [Bellflower Network](ref/rule/f-antislavery) 10 TPA."),
            ),
            feat("ref/feat/b", None),
            feat("ref/feat/c", Some("Dodge,\n base attack bonus +4.")),
            feat("ref/feat/d", Some("  ")),
        ];
        let built = prerequisites(&entries);
        let line = |id: &str| built.line(&EntryId::parse(id).unwrap());
        assert_eq!(
            line("ref/feat/a"),
            Some("Str 13, Bellflower Network 10 TPA.")
        );
        assert_eq!(line("ref/feat/b"), None);
        assert_eq!(line("ref/feat/c"), Some("Dodge, base attack bonus +4."));
        assert_eq!(line("ref/feat/d"), None);
        assert_eq!(
            serde_json::to_string(&built).unwrap(),
            r#"{"feats":[["ref/feat/a","Str 13, Bellflower Network 10 TPA."],["ref/feat/c","Dodge, base attack bonus +4."]]}"#
        );
    }

    #[test]
    fn printed_brackets_stay_and_emphasis_goes() {
        for (value, line) in [
            (
                "Int 17, Skill Focus (Knowledge [any]), worshiper of Irori.",
                "Int 17, Skill Focus (Knowledge [any]), worshiper of Irori.",
            ),
            (
                "Ability to cast *summon monster or *summon nature's ally* spells, drow.",
                "Ability to cast summon monster or summon nature's ally spells, drow.",
            ),
            (
                "divine bond [mount], or the [Wrong Enemy](ref/rule/bad-beginnings) background",
                "divine bond [mount], or the Wrong Enemy background",
            ),
            ("an open [bracket", "an open [bracket"),
        ] {
            assert_eq!(plain_line(value), line);
        }
    }
}
