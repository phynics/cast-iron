//! Topic pages: rules pages that no book prints (#989).
//!
//! `Specific Rulesets` and its like only list rules of other entries, from several books. Such a
//! page names no book. It has the tag [`TOPIC_TAG`], no `source_ids`, no `[[sources]]` row and at
//! least one [`Block::EntryLink`]. The compiler derives the books of the listed topics
//! ([`listed_books`]) and ships them in the catalog stub ([`crate::EntryStub::listed_books`]), so
//! the reader sees the page while any of those books is active.

use crate::{Block, EntryId, EntryKind, RuleEntry};
use std::collections::BTreeSet;

/// The tag that marks a rules page as a topic page. Only a page with the tag may have no book, so
/// a lost `source_ids` line on another page is still an error.
pub const TOPIC_TAG: &str = "topic-index";

/// Whether the entry has the tag of a topic page, valid or not.
pub fn has_topic_tag(entry: &RuleEntry) -> bool {
    entry.tags.iter().any(|tag| tag == TOPIC_TAG)
}

/// Whether the entry is a topic page: the only kind of entry that may have no book.
pub fn is_topic_page(entry: &RuleEntry) -> bool {
    entry.kind == EntryKind::Rule
        && has_topic_tag(entry)
        && entry.source_ids.is_empty()
        && entry.sources.is_empty()
        && !listed_entries(entry).is_empty()
}

/// The entries that the page lists as `entry-link` rows, in page order. An inline reference in the
/// text is not a listed topic.
pub fn listed_entries(entry: &RuleEntry) -> Vec<&EntryId> {
    fn walk<'a>(blocks: &'a [Block], out: &mut Vec<&'a EntryId>) {
        for block in blocks {
            match block {
                Block::EntryLink { target, .. } => out.push(target),
                Block::List { items, .. } => {
                    for item in items {
                        walk(item, out);
                    }
                }
                Block::Quote { content } => walk(content, out),
                _ => {}
            }
        }
    }
    let mut out = Vec::new();
    walk(&entry.body, &mut out);
    out
}

/// The distinct books of the topics that a topic page lists, in page order. A listed topic page
/// gives the books of its own topics in its place. Each page is read once, so a loop of topic
/// pages ends. Empty for an entry that is not a topic page, and for a topic page that reaches no
/// book, which is an error everywhere else.
pub fn listed_books<'a>(
    page: &'a RuleEntry,
    find: &dyn Fn(&EntryId) -> Option<&'a RuleEntry>,
) -> Vec<String> {
    fn walk<'a>(
        page: &'a RuleEntry,
        find: &dyn Fn(&EntryId) -> Option<&'a RuleEntry>,
        seen: &mut BTreeSet<&'a EntryId>,
        books: &mut Vec<String>,
    ) {
        if !is_topic_page(page) || !seen.insert(&page.id) {
            return;
        }
        for target in listed_entries(page) {
            let Some(entry) = find(target) else {
                continue;
            };
            for book in &entry.source_ids {
                if !books.contains(book) {
                    books.push(book.clone());
                }
            }
            walk(entry, find, seen, books);
        }
    }
    let mut books = Vec::new();
    walk(page, find, &mut BTreeSet::new(), &mut books);
    books
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Citation, Inline};

    fn entry(id: &str, books: &[&str], tags: &[&str], listed: &[&str]) -> RuleEntry {
        let mut entry: RuleEntry = serde_json::from_value(serde_json::json!({
            "id": id, "kind": "rule", "title": id, "source_ids": books, "tags": tags,
            "body": [], "fields": {"kind": "none"}, "provenance": [], "license_refs": [],
        }))
        .unwrap();
        entry.body = listed
            .iter()
            .map(|target| Block::EntryLink {
                target: EntryId::parse(*target).unwrap(),
                title: target.to_string(),
            })
            .collect();
        entry
    }

    fn topic(id: &str, listed: &[&str]) -> RuleEntry {
        entry(id, &[], &[TOPIC_TAG], listed)
    }

    fn books_of(entries: &[RuleEntry], page: &str) -> Vec<String> {
        let find = |id: &EntryId| entries.iter().find(|entry| entry.id == *id);
        let page = find(&EntryId::parse(page).unwrap()).unwrap();
        listed_books(page, &find)
    }

    #[test]
    fn each_condition_of_a_topic_page_counts() {
        let page = topic("ref/rule/page", &["ref/rule/a"]);
        assert!(is_topic_page(&page));

        let mut other_kind = page.clone();
        other_kind.kind = EntryKind::Skill;
        assert!(!is_topic_page(&other_kind));
        let mut untagged = page.clone();
        untagged.tags = vec!["other".into()];
        assert!(!is_topic_page(&untagged));
        let mut in_a_book = page.clone();
        in_a_book.source_ids = vec!["core".into()];
        assert!(!is_topic_page(&in_a_book));
        let mut cited = page.clone();
        cited.sources = vec![Citation {
            publication: "core".into(),
            page: None,
        }];
        assert!(!is_topic_page(&cited));

        // An inline reference is not a listed topic.
        let mut prose = page;
        prose.body = vec![Block::Paragraph {
            style: Default::default(),
            content: vec![Inline::Link {
                target: EntryId::parse("ref/rule/a").unwrap(),
                anchor: None,
                c: vec![],
            }],
        }];
        assert!(!is_topic_page(&prose));
    }

    #[test]
    fn the_books_follow_the_page_order_through_a_listed_topic_page() {
        let entries = [
            topic(
                "ref/rule/page",
                &[
                    "ref/rule/b",
                    "ref/rule/nested",
                    "ref/rule/a",
                    "ref/rule/gone",
                ],
            ),
            topic("ref/rule/nested", &["ref/rule/c", "ref/rule/a"]),
            entry("ref/rule/a", &["core"], &[], &[]),
            entry("ref/rule/b", &["uc", "core"], &[], &[]),
            // An ordinary page: its own book counts, the entries that it lists do not.
            entry("ref/rule/c", &["ucp"], &[], &["ref/rule/d"]),
            entry("ref/rule/d", &["um"], &[], &[]),
        ];
        assert_eq!(books_of(&entries, "ref/rule/page"), ["uc", "core", "ucp"]);
        assert_eq!(books_of(&entries, "ref/rule/nested"), ["ucp", "core"]);
        assert!(books_of(&entries, "ref/rule/c").is_empty());
    }

    #[test]
    fn a_loop_of_topic_pages_ends() {
        let mut entries = [
            topic("ref/rule/one", &["ref/rule/two"]),
            topic("ref/rule/two", &["ref/rule/one"]),
            entry("ref/rule/a", &["core"], &[], &[]),
        ];
        assert!(books_of(&entries, "ref/rule/one").is_empty());
        entries[1] = topic("ref/rule/two", &["ref/rule/one", "ref/rule/a"]);
        assert_eq!(books_of(&entries, "ref/rule/one"), ["core"]);
        assert_eq!(books_of(&entries, "ref/rule/two"), ["core"]);
    }
}
