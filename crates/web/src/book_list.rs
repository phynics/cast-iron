//! What a book page lists (#1014): the kinds a book holds, their entries A to Z or in page order,
//! and the muted text of a row. Pure, so it is tested natively; `views/book_list.rs` draws it.
//!
//! The library has no table of pages. `books.json` holds the order of the pages, and the number of
//! a page is in the `[[sources]]` of the entry itself, which the page reads while its rows are on
//! screen. A book without known chapters is stored in page order, so its order needs no number.

use cast_iron_schema::books::is_page_list;
use cast_iron_schema::{BookNode, BookTree, EntryId, EntryKind, RuleEntry, TypedFields};
use std::collections::HashMap;

/// A book with at most this many entries is one list. Choosing between kinds that hold a few
/// entries each is more work than reading them all.
pub const ONE_LIST_MAX: usize = 30;

/// The kinds a book holds, the largest first. Equal counts keep the order of `counts`.
pub fn kinds_by_size(counts: &[(EntryKind, usize)]) -> Vec<(EntryKind, usize)> {
    let mut held: Vec<(EntryKind, usize)> =
        counts.iter().copied().filter(|(_, n)| *n > 0).collect();
    cast_iron_sort::sort_by_key(&mut held, |(_, n)| std::cmp::Reverse(*n));
    held
}

/// Whether the printed chapters of a book are known. A book without them has one list by page, and
/// a list of what has none, in place of chapters.
pub fn knows_chapters(book: &BookTree) -> bool {
    !book.chapters.iter().all(is_page_list)
}

/// The place of each entry in the order of the book. An entry placed twice keeps its first place.
pub fn places(book: &BookTree) -> HashMap<&EntryId, usize> {
    fn walk<'a>(nodes: &'a [BookNode], places: &mut HashMap<&'a EntryId, usize>) {
        for node in nodes {
            if let Some(entry) = &node.entry {
                let next = places.len();
                places.entry(entry).or_insert(next);
            }
            walk(&node.children, places);
        }
    }
    let mut out = HashMap::new();
    walk(&book.chapters, &mut out);
    out
}

/// What an entry's own file says for its row on the page of one book.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Fact {
    /// The printed page in this book, as written: `221`, `12-14` or `inside cover`.
    pub page: Option<String>,
    /// The challenge rating of a creature.
    pub rating: Option<String>,
}

impl Fact {
    pub fn read(entry: &RuleEntry, book: &str) -> Self {
        let page = entry
            .sources
            .iter()
            .filter(|citation| citation.publication == book)
            .find_map(|citation| {
                let page = citation.page.as_deref()?.trim();
                (!page.is_empty()).then(|| page.to_string())
            });
        let rating = match &entry.fields {
            TypedFields::Creature(creature) => creature.cr,
            _ => None,
        };
        Self {
            page,
            rating: rating.map(|rating| rating.display()),
        }
    }

    /// The first page of the citation as a number, for the order of a book whose tree is not in
    /// page order.
    fn number(&self) -> Option<u32> {
        let page = self.page.as_deref()?;
        let end = page
            .find(|c: char| !c.is_ascii_digit())
            .unwrap_or(page.len());
        page[..end].parse().ok()
    }
}

/// The muted text of a row, each part only where the entry has it: `Goblin · CR 1/3 · p. 156`.
pub fn row_text(parent: Option<&str>, fact: Option<&Fact>) -> String {
    let mut parts: Vec<String> = parent.map(str::to_string).into_iter().collect();
    if let Some(fact) = fact {
        parts.extend(fact.rating.as_ref().map(|rating| format!("CR {rating}")));
        parts.extend(fact.page.as_ref().map(|page| {
            if page.starts_with(|c: char| c.is_ascii_digit()) {
                format!("p. {page}")
            } else {
                page.clone()
            }
        }));
    }
    parts.join(" · ")
}

/// Puts `rows` in page order. `place` is the place of a row in the book's own order. With `facts`
/// the page number comes first, and a row without one goes last.
pub fn sort_by_page(rows: &mut [usize], place: &[usize], facts: Option<&[Option<Fact>]>) {
    cast_iron_sort::sort_by_cached_key(rows, |&row| {
        let page = facts.map(|facts| {
            facts[row]
                .as_ref()
                .and_then(Fact::number)
                .unwrap_or(u32::MAX)
        });
        (page, place[row])
    });
}

/// The rows of a short book under their kinds. `rows` is in page order, and so are the kinds, by
/// the first row of each.
pub fn under_kinds(
    rows: &[usize],
    kind: impl Fn(usize) -> EntryKind,
) -> Vec<(EntryKind, Vec<usize>)> {
    let mut out: Vec<(EntryKind, Vec<usize>)> = Vec::new();
    for &row in rows {
        let of = kind(row);
        match out.iter_mut().find(|(kind, _)| *kind == of) {
            Some((_, held)) => held.push(row),
            None => out.push((of, vec![row])),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id(value: &str) -> EntryId {
        EntryId::parse(value).unwrap()
    }

    fn node(title: &str, entry: Option<&str>, children: Vec<BookNode>) -> BookNode {
        BookNode {
            title: title.to_string(),
            entry: entry.map(id),
            anchor: None,
            review: None,
            collapse: false,
            lists_children: false,
            children,
        }
    }

    fn book(chapters: Vec<BookNode>) -> BookTree {
        BookTree {
            source: "b".into(),
            title: "B".into(),
            basis: String::new(),
            review: vec![],
            chapters,
        }
    }

    fn fact(page: Option<&str>, rating: Option<&str>) -> Fact {
        Fact {
            page: page.map(str::to_string),
            rating: rating.map(str::to_string),
        }
    }

    #[test]
    fn the_largest_kind_comes_first_and_empty_kinds_are_left_out() {
        let counts = [
            (EntryKind::Spell, 3),
            (EntryKind::Feat, 0),
            (EntryKind::Race, 9),
            (EntryKind::Item, 3),
        ];
        assert_eq!(
            kinds_by_size(&counts),
            [
                (EntryKind::Race, 9),
                (EntryKind::Spell, 3),
                (EntryKind::Item, 3)
            ]
        );
    }

    #[test]
    fn a_list_by_page_is_no_chapter() {
        let by_page =
            |titles: &[&str]| book(titles.iter().map(|t| node(t, None, vec![])).collect());
        assert!(!knows_chapters(&by_page(&["Page order"])));
        assert!(!knows_chapters(&by_page(&["Page order", "Unpaged"])));
        assert!(!knows_chapters(&by_page(&["Unpaged"])));
        assert!(!knows_chapters(&by_page(&[])));
        assert!(knows_chapters(&by_page(&[
            "Races",
            "New entries (page order)"
        ])));
    }

    #[test]
    fn an_entry_placed_twice_keeps_its_first_place() {
        let book = book(vec![
            node(
                "Page order",
                None,
                vec![
                    node("A", Some("ref/a"), vec![node("B", Some("ref/b"), vec![])]),
                    node("A", Some("ref/a"), vec![]),
                ],
            ),
            node("Unpaged", None, vec![node("C", Some("ref/c"), vec![])]),
        ]);
        let places = places(&book);
        assert_eq!(places[&id("ref/a")], 0);
        assert_eq!(places[&id("ref/b")], 1);
        assert_eq!(places[&id("ref/c")], 2);
    }

    #[test]
    fn a_row_says_only_what_its_entry_has() {
        assert_eq!(row_text(None, None), "");
        assert_eq!(row_text(Some("Goblin"), None), "Goblin");
        assert_eq!(row_text(None, Some(&fact(None, None))), "");
        assert_eq!(
            row_text(Some("Goblin"), Some(&fact(Some("156"), Some("1/3")))),
            "Goblin · CR 1/3 · p. 156"
        );
        assert_eq!(row_text(None, Some(&fact(Some("12-14"), None))), "p. 12-14");
        assert_eq!(
            row_text(None, Some(&fact(Some("inside cover"), None))),
            "inside cover"
        );
    }

    #[test]
    fn page_order_follows_the_book_or_the_numbers_with_unpaged_rows_last() {
        // Rows 0..4 with these places in the book's own order.
        let place = [3, 0, 2, 1];
        let mut rows = vec![0, 1, 2, 3];
        sort_by_page(&mut rows, &place, None);
        assert_eq!(rows, [1, 3, 2, 0]);
        // A curated tree ends with the entries it does not place, so the numbers decide.
        let facts = [
            Some(fact(Some("9"), None)),
            Some(fact(Some("110-112"), None)),
            Some(fact(Some("inside cover"), None)),
            Some(fact(Some("9"), None)),
        ];
        sort_by_page(&mut rows, &place, Some(&facts));
        assert_eq!(rows, [3, 0, 1, 2]);
    }

    #[test]
    fn a_short_book_lists_its_kinds_in_the_order_of_their_first_page() {
        let kinds = [EntryKind::Creature, EntryKind::Item, EntryKind::Creature];
        assert_eq!(
            under_kinds(&[1, 0, 2], |row| kinds[row]),
            [
                (EntryKind::Item, vec![1]),
                (EntryKind::Creature, vec![0, 2])
            ]
        );
    }
}
