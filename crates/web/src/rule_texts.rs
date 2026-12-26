//! The headings and the plain text of the rules that a results page has read (#1133). A file of
//! rules takes longer to read and parse than the search, so a row takes its link and its excerpt
//! from here when the file was read before. The files themselves are not kept.
//!
//! The store belongs to one loaded library, so a new library version starts without it.

use crate::views::entry_contents::{Heading, headings};
use cast_iron_schema::{EntryId, RuleEntry};
use std::rc::Rc;

/// The most bytes of text and headings that the store keeps. See
/// `docs/decisions/2026-12-26-rule-headings-and-text-are-kept.md`.
pub(crate) const LIMIT_BYTES: usize = 12 * 1024 * 1024;

/// What a row needs of one rule.
pub(crate) struct RuleText {
    pub(crate) id: EntryId,
    pub(crate) headings: Vec<Heading>,
    pub(crate) text: String,
}

impl RuleText {
    fn of(entry: &RuleEntry) -> Self {
        let mut text = String::new();
        append_blocks_text(&entry.body, &mut text);
        text.shrink_to_fit();
        Self {
            id: entry.id.clone(),
            headings: headings(&entry.body),
            text,
        }
    }

    fn bytes(&self) -> usize {
        let headings: usize = self
            .headings
            .iter()
            .map(|heading| heading.title.len() + heading.anchor.len())
            .sum();
        self.id.as_str().len() + self.text.len() + headings
    }
}

/// The rules of one file of the library.
pub(crate) type FileTexts = Rc<Vec<RuleText>>;

/// The files whose rules were read, the least recently used first. Every rule of a file stays,
/// not only the listed one: the next letter lists other rules of the same file.
pub(crate) struct RuleTexts {
    limit: usize,
    bytes: usize,
    files: Vec<(String, FileTexts, usize)>,
}

impl RuleTexts {
    pub(crate) fn new(limit: usize) -> Self {
        Self {
            limit,
            bytes: 0,
            files: Vec::new(),
        }
    }

    /// The rules of the file at `path`, if they are still here.
    pub(crate) fn get(&mut self, path: &str) -> Option<FileTexts> {
        let at = self.files.iter().position(|(known, ..)| known == path)?;
        let file = self.files.remove(at);
        let texts = Rc::clone(&file.1);
        self.files.push(file);
        Some(texts)
    }

    /// Takes what rows need from the entries of a file, and drops the files used longest ago
    /// until the store is within its limit. A file that alone is over the limit is not kept.
    pub(crate) fn keep(&mut self, path: &str, entries: &[RuleEntry]) -> FileTexts {
        let texts: FileTexts = Rc::new(entries.iter().map(RuleText::of).collect());
        let bytes = texts.iter().map(RuleText::bytes).sum();
        self.files.retain(|(known, _, held)| {
            let other = known != path;
            if !other {
                self.bytes -= held;
            }
            other
        });
        if bytes <= self.limit {
            while self.bytes + bytes > self.limit {
                let (.., oldest) = self.files.remove(0);
                self.bytes -= oldest;
            }
            self.bytes += bytes;
            self.files.push((path.to_owned(), Rc::clone(&texts), bytes));
        }
        texts
    }
}

/// The text of a rule as the search index writes it, so that an excerpt reads the same.
fn append_blocks_text(blocks: &[cast_iron_schema::Block], out: &mut String) {
    use cast_iron_schema::Block;
    use cast_iron_schema::headings::plain_text;
    for block in blocks {
        match block {
            Block::Heading { content, .. } | Block::Paragraph { content, .. } => {
                let s = plain_text(content);
                if !s.is_empty() {
                    if !out.is_empty() {
                        out.push(' ');
                    }
                    out.push_str(&s);
                }
            }
            Block::List { items, .. } => {
                for item in items {
                    append_blocks_text(item, out);
                }
            }
            Block::Table(table) => {
                for row in table
                    .head
                    .iter()
                    .chain(table.body.iter())
                    .chain(table.foot.iter())
                {
                    // One row per line and a bar between the cells, as the compiler writes the
                    // stored text, so an excerpt shows the row that matched (#974).
                    out.push('\n');
                    for (i, cell) in row.cells.iter().enumerate() {
                        if i > 0 {
                            out.push_str(" | ");
                        }
                        out.push_str(&plain_text(&cell.content));
                    }
                }
                out.push('\n');
            }
            Block::Quote { content } => append_blocks_text(content, out),
            Block::StatBlock { title, rows } => {
                if let Some(title) = title
                    && !title.is_empty()
                {
                    if !out.is_empty() {
                        out.push(' ');
                    }
                    out.push_str(title);
                }
                for row in rows {
                    if !out.is_empty() {
                        out.push(' ');
                    }
                    out.push_str(&row.label);
                    out.push(' ');
                    out.push_str(&plain_text(&row.value));
                }
            }
            Block::EntryLink { title, .. } => {
                if !title.is_empty() {
                    if !out.is_empty() {
                        out.push(' ');
                    }
                    out.push_str(title);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(name: &str, words: usize) -> Vec<RuleEntry> {
        let json = format!(
            r#"[{{"id":"ref/rule/{name}","kind":"rule","title":"{name}","source_ids":["core"],
                "sources":[],"fields":{{"kind":"none"}},"provenance":[],"license_refs":[],"body":[
                {{"t":"heading","level":2,"content":[{{"t":"text","v":"Grapple"}}]}},
                {{"t":"paragraph","content":[{{"t":"text","v":"{}"}}]}}]}}]"#,
            "a".repeat(words)
        );
        serde_json::from_str(&json).unwrap()
    }

    #[test]
    fn a_kept_file_gives_the_headings_and_the_text_of_its_rules() {
        let mut store = RuleTexts::new(1000);
        assert!(store.get("a.json").is_none());
        store.keep("a.json", &file("a", 3));
        let texts = store.get("a.json").unwrap();
        assert_eq!(texts[0].id.as_str(), "ref/rule/a");
        assert_eq!(texts[0].headings[0].title, "Grapple");
        assert_eq!(texts[0].text, "Grapple aaa");
    }

    #[test]
    fn the_store_stays_within_its_limit_and_drops_the_file_used_longest_ago() {
        // One file is about 130 bytes here.
        let mut store = RuleTexts::new(300);
        store.keep("a.json", &file("a", 100));
        store.keep("b.json", &file("b", 100));
        assert!(store.get("a.json").is_some());
        store.keep("c.json", &file("c", 100));
        assert!(store.get("b.json").is_none());
        assert!(store.get("a.json").is_some() && store.get("c.json").is_some());
        assert!(store.bytes <= store.limit);
        // The same file again counts once.
        let before = store.bytes;
        store.keep("c.json", &file("c", 100));
        assert_eq!(store.bytes, before);
        // A file over the limit on its own is read but not kept, and drops nothing.
        assert_eq!(store.keep("d.json", &file("d", 400)).len(), 1);
        assert!(store.get("d.json").is_none());
        assert_eq!(store.bytes, before);
    }
}
