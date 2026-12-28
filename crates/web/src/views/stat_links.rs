//! Which of the terms in a line note also get a link in the printed words (#1179).
//! Work on the layout copy only. The source references and reverse index stay intact.

use super::stat_note::{Line, Term};
use cast_iron_schema::headings::slugify;
use cast_iron_schema::stat_layout::{Layout, Pair, Part};
use cast_iron_schema::{EntryId, Inline};

/// Use a source link's label as ordinary text only when the same destination is in the note.
/// Keep emphasis, markers and links to specific headings.
fn unwrap_links(items: &mut Vec<Inline>, terms: &[Term]) {
    let mut at = 0;
    while at < items.len() {
        match &mut items[at] {
            Inline::Link {
                target,
                anchor: None,
                c,
            } if terms
                .iter()
                .any(|term| matches!(term, Term::Entry(id) if id == target)) =>
            {
                let children = std::mem::take(c);
                items.splice(at..=at, children);
                continue;
            }
            Inline::Em { c } | Inline::Strong { c } => unwrap_links(c, terms),
            _ => {}
        }
        at += 1;
    }
}

/// The matcher already chose the rule. Locate its words without changing their printed case
/// or turning a part of another word into a link.
fn link_first(items: &mut Vec<Inline>, name: &str, id: &EntryId) -> bool {
    for (index, item) in items.iter_mut().enumerate() {
        match item {
            Inline::Em { c } | Inline::Strong { c } => {
                if link_first(c, name, id) {
                    return true;
                }
            }
            Inline::Text { v } => {
                let word = |ch: char| ch.is_alphanumeric();
                // The same rule can read “rock throwing” or “rock-throwing”.
                let printed = v.to_ascii_lowercase().replace('-', " ");
                for (start, _) in printed.match_indices(name) {
                    let end = start + name.len();
                    if v[..start].ends_with(word) || v[end..].starts_with(word) {
                        continue;
                    }
                    let mut replacement = Vec::new();
                    if start > 0 {
                        replacement.push(Inline::text(&v[..start]));
                    }
                    replacement.push(Inline::Link {
                        target: id.clone(),
                        anchor: None,
                        c: vec![Inline::text(&v[start..end])],
                    });
                    if end < v.len() {
                        replacement.push(Inline::text(&v[end..]));
                    }
                    items.splice(index..=index, replacement);
                    return true;
                }
            }
            _ => {}
        }
    }
    false
}

pub(super) fn value_links(
    label: &str,
    value: &mut Vec<Inline>,
    terms: &[Term],
    linked: &mut Vec<EntryId>,
) {
    unwrap_links(value, terms);
    if !matches!(label, "Melee" | "Ranged" | "Special Attacks") {
        return;
    }
    for term in terms {
        let Term::Entry(id) = term else { continue };
        let Some(slug) = id.as_str().strip_prefix("ref/umr/") else {
            continue;
        };
        // A source link inside an attack can put both the rider and its local exception
        // in the line note. Only the creature's own ability describes this attack.
        if linked.contains(id)
            || terms
                .iter()
                .any(|term| matches!(term, Term::Own { name, .. } if slugify(name) == slug))
        {
            continue;
        }
        if link_first(value, &slug.replace('-', " "), id) {
            linked.push(id.clone());
        }
    }
}

pub(super) fn apply(layout: &mut Layout, lines: &[Line], linked: &mut Vec<EntryId>) {
    // A frame starts a fresh stat set, even if the attacks are in a later block.
    if layout.framed {
        linked.clear();
    }
    if lines.is_empty() {
        return;
    }
    let mut apply_pair = |pair: &mut Pair| {
        if let Some(line) = lines.iter().find(|line| line.label == pair.label) {
            value_links(&pair.label, &mut pair.value, &line.terms, linked);
            for under in &mut pair.under {
                unwrap_links(&mut under.value, &line.terms);
            }
        }
    };
    for part in layout.parts.iter_mut().chain(&mut layout.below) {
        match part {
            Part::Lines(rows) => {
                for row in rows {
                    row.pairs.iter_mut().for_each(&mut apply_pair)
                }
            }
            Part::Strip(_, cells) => cells.iter_mut().for_each(&mut apply_pair),
            Part::Section(_) => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cast_iron_schema::headings::plain_text;

    fn id(slug: &str) -> EntryId {
        EntryId::parse(format!("ref/umr/{slug}")).unwrap()
    }

    fn link(slug: &str, text: &str) -> Inline {
        Inline::Link {
            target: id(slug),
            anchor: None,
            c: vec![Inline::text(text)],
        }
    }

    #[test]
    fn only_the_first_whole_mention_in_attack_order_links() {
        let terms = [Term::Entry(id("grab")), Term::Entry(id("swallow-whole"))];
        let mut linked = vec![];
        let mut melee = vec![Inline::text("grabbing bite (plus Grab and grab)")];
        value_links("Melee", &mut melee, &terms, &mut linked);
        assert_eq!(
            melee,
            [
                Inline::text("grabbing bite (plus "),
                link("grab", "Grab"),
                Inline::text(" and grab)")
            ]
        );
        let mut ranged = vec![link("grab", "grab")];
        value_links("Ranged", &mut ranged, &terms, &mut linked);
        assert_eq!(ranged, [Inline::text("grab")]);
        let mut special = vec![Inline::Em {
            c: vec![Inline::text("Swallow-Whole")],
        }];
        value_links("Special Attacks", &mut special, &terms, &mut linked);
        assert_eq!(
            special,
            [Inline::Em {
                c: vec![link("swallow-whole", "Swallow-Whole")]
            }]
        );
    }

    #[test]
    fn a_new_frame_resets_the_first_mention_even_before_its_attack_lines() {
        let lines = [Line {
            block: 0,
            label: "Melee".into(),
            terms: std::rc::Rc::new(vec![Term::Entry(id("grab"))]),
        }];
        let attack = cast_iron_schema::stat_layout::plain(&[cast_iron_schema::StatRow {
            label: "Melee".into(),
            value: vec![Inline::text("grab")],
        }]);
        let mut linked = Vec::new();
        let mut first = attack.clone();
        apply(&mut first, &lines, &mut linked);
        assert_ne!(first, attack);
        let mut repeated = attack.clone();
        apply(&mut repeated, &lines, &mut linked);
        assert_eq!(repeated, attack);
        let mut frame = Layout {
            framed: true,
            ..Layout::default()
        };
        apply(&mut frame, &[], &mut linked);
        let mut second = attack;
        apply(&mut second, &lines, &mut linked);
        assert_eq!(first, second);
    }

    #[test]
    fn keep_other_destinations_and_prefer_local_abilities() {
        let terms = [
            Term::Entry(id("grab")),
            Term::Own {
                name: "Grab".into(),
                text: None,
                anchor: "grab".into(),
            },
        ];
        let mut items = vec![
            link("grab", "grab"),
            Inline::text(" and "),
            link("trip", "trip"),
        ];
        let words = plain_text(&items);
        value_links("Melee", &mut items, &terms, &mut vec![]);
        assert_eq!(plain_text(&items), words);
        assert_eq!(
            items,
            [
                Inline::text("grab"),
                Inline::text(" and "),
                link("trip", "trip")
            ]
        );
        let mut senses = vec![link("scent", "scent")];
        value_links(
            "Senses",
            &mut senses,
            &[Term::Entry(id("scent"))],
            &mut vec![],
        );
        assert_eq!(senses, [Inline::text("scent")]);
    }
}
