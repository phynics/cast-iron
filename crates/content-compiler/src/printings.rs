//! Identify book versions once, while the compiler has all the bodies (#1329).
use crate::text::{blocks_text, inline_text};
use cast_iron_schema::{
    Block, BookIndex, BookNode, Catalog, EntryId, EntryKind, OptionGroupIndex, RelationIndex,
    RelationKind, RuleEntry,
};
use std::collections::{BTreeMap, BTreeSet};

/// Rows of catalog ordinals [entry, family representative, identical text representative].
/// Within a family, the first row is the newest. A singleton explicitly separates a namesake
/// from the other candidates. Unexamined entries retain the reader's ordinary fold behavior.
pub fn build(
    entries: &[RuleEntry],
    catalog: &Catalog,
    books: &BookIndex,
    relations: &RelationIndex,
    options: &OptionGroupIndex,
) -> Vec<[usize; 3]> {
    let mut containers = BTreeSet::new();
    for book in &books.books {
        mark_containers(&book.chapters, true, &mut containers);
    }
    let mut parents = BTreeMap::<_, Vec<_>>::new();
    let mut revisions = BTreeSet::new();
    for edge in &relations.edges {
        match edge.1 {
            RelationKind::Archetype | RelationKind::Part => {
                parents.entry(&edge.0).or_default().push(edge.2.as_str())
            }
            RelationKind::Revision => {
                revisions.insert((&edge.0, &edge.2));
            }
            _ => {}
        }
    }
    for group in &options.groups {
        for id in &group.entries {
            parents
                .entry(id)
                .or_insert_with(|| vec![group.slug.as_str()]);
        }
    }
    let mut candidates = BTreeMap::<_, Vec<usize>>::new();
    for (i, e) in entries.iter().enumerate() {
        if e.kind == EntryKind::Creature || e.source_ids.is_empty() {
            continue;
        }
        let parent = match e.kind {
            EntryKind::Affliction => e.parent.iter().map(EntryId::as_str).collect(),
            EntryKind::RacialTrait | EntryKind::ClassOption | EntryKind::Archetype => {
                parents.remove(&e.id).unwrap_or_default()
            }
            _ => Vec::new(),
        };
        let name = e
            .title
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .to_lowercase();
        candidates
            .entry((e.kind.slug(), name, parent))
            .or_default()
            .push(i);
    }
    let dates: BTreeMap<_, _> = catalog
        .sources
        .iter()
        .map(|s| (&s.id, &s.publication_date))
        .collect();
    let mut rows = Vec::new();
    for ((kind, name, _), mut ids) in candidates {
        // Some books introduce a catalog with prose and a table instead of EntryLinks.
        // The repeated instructions on reading these indexes are not standalone rules.
        if kind == EntryKind::Rule.slug() && is_index(&name) {
            continue;
        }
        let source = |i: usize| &entries[i].source_ids[0];
        if ids.iter().all(|&i| source(i) == source(ids[0])) {
            continue;
        }
        ids.sort_by_key(|&i| (std::cmp::Reverse(dates.get(source(i))), &entries[i].id));
        // Require every pair to qualify: a middle printing must not join two unrelated texts.
        let mut families: Vec<Vec<(usize, Text)>> = Vec::new();
        for i in ids {
            let e = &entries[i];
            if containers.contains(&e.id) && e.kind == EntryKind::Rule
                || e.body.iter().any(|b| matches!(b, Block::EntryLink { .. }))
            {
                continue;
            }
            let text = Text::new(&e.body);
            let family = families.iter_mut().find(|family| {
                family.iter().all(|(j, other)| {
                    let id = &entries[*j].id;
                    source(i) != source(*j)
                        && !revisions.contains(&(&e.id, id))
                        && !revisions.contains(&(id, &e.id))
                        && text.matches(other)
                })
            });
            if let Some(family) = family {
                family.push((i, text));
            } else {
                families.push(vec![(i, text)]);
            }
        }
        for family in families {
            for (i, text) in &family {
                let identical = family
                    .iter()
                    .find(|(_, other)| other.full == text.full)
                    .unwrap()
                    .0;
                rows.push([*i, family[0].0, identical]);
            }
        }
    }
    rows
}

fn is_index(name: &str) -> bool {
    matches!(
        name,
        "index"
            | "contents"
            | "table of contents"
            | "spell lists"
            | "feat descriptions"
            | "skill descriptions"
            | "spell descriptions"
            | "types of feats"
    ) || name.ends_with(" index")
        || name.ends_with(" spell list")
}

fn mark_containers<'a>(nodes: &'a [BookNode], root: bool, ids: &mut BTreeSet<&'a EntryId>) {
    for node in nodes {
        if (root
            || node.lists_children
            || node.children.iter().any(|child| child.entry != node.entry))
            && let Some(id) = &node.entry
        {
            ids.insert(id);
        }
        mark_containers(&node.children, false, ids);
    }
}

struct Text {
    prose: Vec<String>,
    full: Vec<String>,
}

impl Text {
    fn new(body: &[Block]) -> Self {
        fn paragraphs(body: &[Block], out: &mut String) {
            for block in body {
                match block {
                    Block::Paragraph { content, .. } => {
                        out.push_str(&inline_text(content));
                        out.push(' ');
                    }
                    Block::List { items, .. } => {
                        for item in items {
                            paragraphs(item, out);
                        }
                    }
                    Block::Quote { content } => paragraphs(content, out),
                    _ => {}
                }
            }
        }
        let mut prose = String::new();
        paragraphs(body, &mut prose);
        Self {
            prose: words(&prose),
            full: words(&blocks_text(body)),
        }
    }

    fn matches(&self, other: &Self) -> bool {
        if self.prose.is_empty() && other.prose.is_empty() {
            shared_wording(&self.full, &other.full)
        } else {
            shared_wording(&self.prose, &other.prose)
        }
    }
}

// Ignore typography, but keep signs, fractions and decimals in printed numbers.
fn words(s: &str) -> Vec<String> {
    let mut normalized = String::new();
    let lower = s.to_lowercase();
    let mut chars = lower.chars().peekable();
    while let Some(c) = chars.next() {
        if matches!(c, '+' | '−' | '-' | '–') {
            while chars.next_if(|c| c.is_whitespace()).is_some() {}
        }
        let digit = chars.peek().is_some_and(char::is_ascii_digit);
        normalized.push(match c {
            '+' | '−' | '-' | '–' if digit => {
                if c == '+' {
                    '+'
                } else {
                    '-'
                }
            }
            '.' | '/' if digit && normalized.ends_with(|c: char| c.is_ascii_digit()) => c,
            c if c.is_alphanumeric() => c,
            _ => ' ',
        });
    }
    normalized.split_whitespace().map(str::to_owned).collect()
}

/// Maximum coverage by ordered, non-overlapping runs of at least three words. A run
/// either extends the previous diagonal or starts three words back. Four rows suffice.
fn shared_wording(a: &[String], b: &[String]) -> bool {
    if a.len() < b.len() {
        return shared_wording(b, a);
    }
    if b.len() < 3 {
        return false;
    }
    let mut best = vec![vec![0usize; b.len() + 1]; 4];
    let mut run = vec![0usize; b.len() + 1];
    for i in 3..=a.len() {
        let mut diagonal = 0;
        for j in 3..=b.len() {
            let n = if a[i - 3..i] == b[j - 3..j] {
                (diagonal + 1).max(best[(i - 3) % 4][j - 3] + 3)
            } else {
                0
            };
            diagonal = std::mem::replace(&mut run[j], n);
            best[i % 4][j] = n.max(best[(i - 1) % 4][j]).max(best[i % 4][j - 1]);
        }
        if best[i % 4][b.len()] * 2 >= b.len() {
            return true;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn chapter_indexes_do_not_become_rule_versions() {
        assert!(is_index("feat descriptions"));
        assert!(is_index("wizard spell list"));
        assert!(!is_index("scent"));
    }

    #[test]
    fn half_of_the_shorter_in_ordered_phrases() {
        let a = words("one two three four five six");
        assert!(shared_wording(
            &a,
            &words("zero one two three eight nine ten")
        ));
        assert!(!shared_wording(&a, &words("one two four five eight nine")));
        assert!(!shared_wording(&a, &words("one two")));
        assert!(shared_wording(
            &words("a b c x y z d e f"),
            &words("a b c g h i d e f")
        ));
        assert!(!shared_wording(
            &words("a b c a b c d"),
            &words("a b c x y z z")
        ));
    }
    #[test]
    fn typography_is_immaterial_but_values_count() {
        assert_eq!(words("Fortitude—save, −2."), words("fortitude save -2"));
        assert_ne!(words("1/2 lb"), words("1.2 lb"));
        assert_ne!(words("+2"), words("-2"));
        assert_ne!(words("2d6 + 3"), words("2d6 − 3"));
        assert_eq!(words("2d6 − 3"), words("2d6 -3"));
        assert_eq!(words("2d6 + 3"), words("2d6 +3"));
    }
}
