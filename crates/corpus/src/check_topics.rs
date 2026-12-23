//! The corpus-check rules for topic pages (#989): rules pages that only list topics of several
//! books, so no book prints the page itself.
//!
//! Every other entry names at least one book. The exception needs the tag [`TOPIC_TAG`], so a
//! lost `source_ids` line on an ordinary page is still an error. A book tree cannot place the
//! page either: the check of the book nodes refuses a placement that `source_ids` does not name.

use crate::check::{Report, line_of};
use crate::load::Corpus;
use cast_iron_schema::EntryKind;
use cast_iron_schema::topics::{TOPIC_TAG, has_topic_tag, listed_books, listed_entries};

pub(crate) fn check_topic_pages(corpus: &Corpus, report: &mut Report) {
    let find = |id: &cast_iron_schema::EntryId| {
        corpus.entries.get(id.as_str()).map(|stored| &stored.entry)
    };
    for stored in corpus.entries.values() {
        let entry = &stored.entry;
        let path = stored.path.display();
        if !has_topic_tag(entry) {
            if entry.source_ids.is_empty() {
                report.problems.push(format!(
                    "{path}:1: `{}` names no book. Add the books that print it to `source_ids`. Only a topic page has no book: a rules page with the tag `{TOPIC_TAG}` that lists its topics as `entry-link` blocks",
                    entry.id
                ));
            }
            continue;
        }
        let mut wrong = |needle: &str, message: &str| {
            report.problems.push(format!(
                "{path}:{}: `{}` has the tag `{TOPIC_TAG}`, but {message}",
                line_of(&stored.text, needle),
                entry.id
            ));
        };
        let mut valid = true;
        let mut check = |ok: bool, needle: &str, message: &str| {
            if !ok {
                valid = false;
                wrong(needle, message);
            }
        };
        check(
            entry.kind == EntryKind::Rule,
            "kind = ",
            "only a rules page (`kind = \"rule\"`) can be a topic page",
        );
        check(
            entry.source_ids.is_empty(),
            "source_ids",
            "a topic page is in no book; remove `source_ids`, or remove the tag when a book prints the page",
        );
        check(
            entry.sources.is_empty(),
            "[[sources]]",
            "no book prints a topic page; remove its `[[sources]]` rows",
        );
        check(
            !listed_entries(entry).is_empty(),
            TOPIC_TAG,
            "it lists no topic; add an `entry-link` block for each one",
        );
        if valid && listed_books(entry, &find).is_empty() {
            report.problems.push(format!(
                "{path}:{}: the topics that `{}` lists are in no book, so the page would never show; list at least one entry that has `source_ids`",
                line_of(&stored.text, "::: entry-link"),
                entry.id
            ));
        }
    }
    check_history_rows(corpus, report);
}

/// A `[[book_order.unplaced]]` row says that a book could not place the entry. A page without a
/// book makes the row untrue, and the coverage report would repeat it.
fn check_history_rows(corpus: &Corpus, report: &mut Report) {
    let Some(history) = &corpus.history else {
        return;
    };
    let mut text = None;
    for row in &history.book_order.unplaced {
        if !corpus
            .entries
            .get(&row.entry)
            .is_some_and(|stored| has_topic_tag(&stored.entry))
        {
            continue;
        }
        let text = text.get_or_insert_with(|| {
            std::fs::read_to_string(corpus.dir.join("history.toml")).unwrap_or_default()
        });
        report.problems.push(format!(
            "history.toml:{}: `{}` is a topic page and is in no book, so no book leaves it unplaced; remove the `[[book_order.unplaced]]` row",
            line_of(text, &format!("entry = \"{}\"", row.entry)),
            row.entry
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testkit::{corpus, link, paragraph, rule};
    use cast_iron_schema::{Block, Citation, CoverageHistory, EntryId, RuleEntry, Unplaced};

    fn topic(id: &str, listed: &[&str]) -> RuleEntry {
        let mut entry = rule(
            id,
            listed
                .iter()
                .map(|target| Block::EntryLink {
                    target: EntryId::parse(*target).unwrap(),
                    title: target.rsplit('/').next().unwrap().to_string(),
                })
                .collect(),
        );
        entry.source_ids.clear();
        entry.tags = vec![TOPIC_TAG.into()];
        entry
    }

    fn problems(entries: Vec<RuleEntry>) -> Vec<String> {
        let mut report = Report::default();
        check_topic_pages(&corpus(entries), &mut report);
        report.problems
    }

    #[test]
    fn a_topic_page_without_a_book_passes_the_whole_check() {
        let c = corpus(vec![
            topic("ref/rule/topics", &["ref/rule/a", "ref/rule/nested"]),
            topic("ref/rule/nested", &["ref/rule/a"]),
            rule("ref/rule/a", vec![]),
        ]);
        let report = crate::check::check(&c);
        assert!(report.problems.is_empty(), "{:?}", report.problems);
    }

    #[test]
    fn a_page_that_lost_its_books_is_an_error() {
        let mut lost = rule("ref/rule/lost", vec![]);
        lost.source_ids.clear();
        let found = problems(vec![lost]);
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(found[0].contains("names no book"), "{found:?}");
    }

    #[test]
    fn the_tag_needs_every_other_condition() {
        let a = || rule("ref/rule/a", vec![]);
        let page = || topic("ref/rule/topics", &["ref/rule/a"]);

        let mut in_a_book = page();
        in_a_book.source_ids = vec!["core-rulebook".into()];
        let mut other_kind = page();
        other_kind.kind = EntryKind::Skill;
        let mut cited = page();
        cited.sources = vec![Citation {
            publication: "core-rulebook".into(),
            page: None,
        }];
        // A link in the text is not a listed topic.
        let mut prose = page();
        prose.body = vec![paragraph(vec![link("ref/rule/a", None, "A")])];

        for (entry, part) in [
            (in_a_book, "remove `source_ids`"),
            (other_kind, "only a rules page"),
            (cited, "`[[sources]]` rows"),
            (prose, "lists no topic"),
        ] {
            let found = problems(vec![entry, a()]);
            assert_eq!(found.len(), 1, "{found:?}");
            assert!(found[0].contains(part), "{found:?}");
        }
    }

    #[test]
    fn topic_pages_that_only_list_each_other_are_an_error() {
        let found = problems(vec![
            topic("ref/rule/one", &["ref/rule/two"]),
            topic("ref/rule/two", &["ref/rule/one"]),
        ]);
        assert_eq!(found.len(), 2, "{found:?}");
        assert!(found[0].contains("are in no book"), "{found:?}");
    }

    #[test]
    fn an_unplaced_row_for_a_topic_page_has_to_go() {
        let history = |entry: &str| {
            let mut c = corpus(vec![
                topic("ref/rule/topics", &["ref/rule/a"]),
                rule("ref/rule/a", vec![]),
            ]);
            let mut history = CoverageHistory::default();
            history.book_order.unplaced = vec![Unplaced {
                entry: entry.into(),
                reason: "no page number".into(),
            }];
            c.history = Some(history);
            let mut report = Report::default();
            check_topic_pages(&c, &mut report);
            report.problems
        };
        let found = history("ref/rule/topics");
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(found[0].starts_with("history.toml:1: `ref/rule/topics`"));
        assert!(found[0].ends_with("remove the `[[book_order.unplaced]]` row"));
        assert!(history("ref/rule/a").is_empty());
    }
}
