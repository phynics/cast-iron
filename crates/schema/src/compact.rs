//! Schema 9 wire formats. The public models and the legacy JSON readers stay unchanged.
use crate::{
    Catalog, EntryId, EntryKind, EntryStub, SourceInfo, SpellListClass, SpellListDetail,
    SpellListSpell, SpellLists,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const CATALOG_FILE: &str = "catalog.bin";

// A single JSON line keeps the sparse publication fields extensible and lets the
// publication screen read credits without a postcard decoder. The remaining bytes
// are postcard rows. No serde skip_serializing_if attributes on positional fields.
#[derive(Serialize, Deserialize)]
struct Header {
    sources: Vec<SourceInfo>,
    shards: Vec<String>,
    kinds: Vec<EntryKind>,
    count: usize,
    /// The positions of the rows that are topic pages (#989). The books of such a row are
    /// [`EntryStub::listed_books`], and its entry has no source. The row itself is positional and
    /// cannot take a field, and it is never without books, because a reader that does not know
    /// this key stops at a row with none. The key is absent without a topic page.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    topic_pages: Vec<usize>,
}

#[derive(Serialize, Deserialize)]
struct Row {
    id: EntryId,
    title: String,
    parent: Option<EntryId>,
    kind: usize,
    shard: usize,
    books: Vec<usize>,
}

impl Catalog {
    pub fn encode_binary(&self) -> Result<Vec<u8>, String> {
        self.validate()?;
        let mut shards = Vec::new();
        let mut indices = BTreeMap::new();
        let mut sources = BTreeMap::new();
        for (i, source) in self.sources.iter().enumerate() {
            sources.insert(source.id.as_str(), i);
        }
        let mut rows = Vec::with_capacity(self.entries.len());
        let mut topic_pages = Vec::new();
        for entry in &self.entries {
            let shard = *indices.entry(&entry.shard).or_insert_with(|| {
                shards.push(entry.shard.clone());
                shards.len() - 1
            });
            // `validate` made sure that an entry without a source has listed books.
            let books: &[String] = if entry.source.is_empty() {
                topic_pages.push(rows.len());
                &entry.listed_books
            } else {
                entry.member_books()
            };
            let books = books
                .iter()
                .map(|id| {
                    sources
                        .get(id.as_str())
                        .copied()
                        .ok_or_else(|| format!("unknown catalog publication {id}"))
                })
                .collect::<Result<_, _>>()?;
            rows.push(Row {
                id: entry.id.clone(),
                title: entry.title.clone(),
                parent: entry.parent.clone(),
                kind: EntryKind::ALL
                    .iter()
                    .position(|kind| *kind == entry.kind)
                    .ok_or("unknown catalog kind")?,
                shard,
                books,
            });
        }
        let header = Header {
            sources: self.sources.clone(),
            shards,
            kinds: EntryKind::ALL.to_vec(),
            count: rows.len(),
            topic_pages,
        };
        let mut bytes = serde_json::to_vec(&header).map_err(|e| e.to_string())?;
        bytes.push(b'\n');
        postcard::to_extend(&rows, bytes).map_err(|e| e.to_string())
    }

    pub fn decode_binary(bytes: &[u8]) -> Result<Self, String> {
        let split = bytes
            .iter()
            .position(|b| *b == b'\n')
            .ok_or("missing catalog header")?;
        let header: Header = serde_json::from_slice(&bytes[..split]).map_err(|e| e.to_string())?;
        let (count, mut tail) =
            postcard::take_from_bytes::<usize>(&bytes[split + 1..]).map_err(|e| e.to_string())?;
        if count != header.count || count > tail.len() / 7 {
            return Err("invalid catalog length".into());
        }
        let mut entries = Vec::with_capacity(count);
        for _ in 0..count {
            let (row, rest) = postcard::take_from_bytes::<Row>(tail).map_err(|e| e.to_string())?;
            tail = rest;
            let book = |idx: usize| {
                header
                    .sources
                    .get(idx)
                    .map(|s| s.id.clone())
                    .ok_or("invalid catalog source")
            };
            let source = book(*row.books.first().ok_or("missing catalog source")?)?;
            let books = if row.books.len() == 1 {
                Vec::new()
            } else {
                row.books.into_iter().map(book).collect::<Result<_, _>>()?
            };
            entries.push(EntryStub {
                id: row.id,
                title: row.title,
                parent: row.parent,
                kind: *header.kinds.get(row.kind).ok_or("invalid catalog kind")?,
                shard: header
                    .shards
                    .get(row.shard)
                    .ok_or("invalid catalog shard")?
                    .clone(),
                source,
                books,
                listed_books: Vec::new(),
            });
        }
        if !tail.is_empty() {
            return Err("trailing catalog bytes".into());
        }
        for position in header.topic_pages {
            let stub = entries
                .get_mut(position)
                .filter(|stub| stub.listed_books.is_empty())
                .ok_or("invalid topic page")?;
            let source = std::mem::take(&mut stub.source);
            stub.listed_books = if stub.books.is_empty() {
                vec![source]
            } else {
                std::mem::take(&mut stub.books)
            };
        }
        let catalog = Self {
            sources: header.sources,
            entries,
        };
        catalog.validate()?;
        Ok(catalog)
    }
}

/// The three short fields repeat heavily. Gists are mostly unique and stay inline.
#[derive(Serialize, Deserialize)]
pub struct PackedLists {
    spells: Vec<SpellListSpell>,
    classes: Vec<SpellListClass>,
    facts: Vec<String>,
    details: Vec<(usize, usize, usize, String)>,
    /// `[position in spells, id]`: the spell that the first sentence says a spell functions like.
    /// Optional and additive; an older app ignores it. No page reads it yet, so the client is
    /// built without it.
    #[cfg(feature = "printed-fields")]
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub functions_like: Vec<(u32, EntryId)>,
    /// `[position in spells, id of the mythic version, its line]` (phynics/cast-iron#1168), by
    /// position. The line is empty when the corpus has none. Optional and additive, as
    /// `functions_like` is.
    #[cfg(feature = "printed-fields")]
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub mythic: Vec<(u32, EntryId, String)>,
}

impl PackedLists {
    pub fn pack(lists: &SpellLists) -> Self {
        let mut facts = Vec::new();
        let mut ids = BTreeMap::new();
        let mut intern = |s: &str| {
            if let Some(i) = ids.get(s) {
                return *i;
            }
            let i = facts.len();
            ids.insert(s.to_owned(), i);
            facts.push(s.to_owned());
            i
        };
        let details = lists
            .details
            .iter()
            .map(|d| {
                (
                    intern(&d.school),
                    intern(&d.casting_time),
                    intern(&d.saving_throw),
                    d.gist.clone(),
                )
            })
            .collect();
        Self {
            spells: lists.spells.clone(),
            classes: lists.classes.clone(),
            facts,
            details,
            #[cfg(feature = "printed-fields")]
            functions_like: Vec::new(),
            #[cfg(feature = "printed-fields")]
            mythic: Vec::new(),
        }
    }

    pub fn unpack(self) -> Result<SpellLists, String> {
        if !self.details.is_empty() && self.details.len() != self.spells.len() {
            return Err("spell detail count mismatch".into());
        }
        let fact = |i: usize| self.facts.get(i).cloned().ok_or("invalid spell fact");
        let mut details = Vec::with_capacity(self.details.len());
        for (school, casting_time, saving_throw, gist) in self.details {
            details.push(SpellListDetail {
                school: fact(school)?,
                casting_time: fact(casting_time)?,
                saving_throw: fact(saving_throw)?,
                gist,
            });
        }
        Ok(SpellLists {
            spells: self.spells,
            classes: self.classes,
            details,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An installed app has no field for a key that a later compiler adds to `lists.json`, such
    /// as `mythic`: it reads the file as before.
    #[test]
    fn packed_lists_ignore_a_key_they_do_not_know() {
        let json = r#"{"spells":[],"classes":[],"facts":[],"details":[],
            "a_later_key":[[0,"ref/spell/a/mythic","A line"]]}"#;
        let packed: PackedLists = serde_json::from_str(json).unwrap();
        packed.unpack().unwrap();
    }

    #[test]
    fn catalog_retains_multi_book_order_and_rejects_bad_tables() {
        let catalog: Catalog = serde_json::from_str(r#"{
            "sources":[{"id":"one","title":"One","entry_count":1},{"id":"two","title":"Two","entry_count":2}],
            "entries":[
              {"id":"ref/spell/a","kind":"spell","title":"A\nβ","source":"two","books":["two","one"],"shard":"a"},
              {"id":"ref/spell/b","kind":"spell","title":"B","source":"two","parent":"ref/spell/a","shard":"a"}
            ]
        }"#).unwrap();
        let mut data = catalog.encode_binary().unwrap();
        assert_eq!(Catalog::decode_binary(&data).unwrap(), catalog);
        assert_eq!(catalog.encode_binary().unwrap(), data);
        data.push(0);
        assert!(Catalog::decode_binary(&data).is_err());
        data.pop();
        *data.last_mut().unwrap() = 7;
        assert!(Catalog::decode_binary(&data).is_err());
        data.pop();
        assert!(Catalog::decode_binary(&data).is_err());
    }

    fn topic_catalog() -> Catalog {
        serde_json::from_str(r#"{
            "sources":[{"id":"one","title":"One","entry_count":1},{"id":"two","title":"Two","entry_count":2}],
            "entries":[
              {"id":"ref/rule/a","kind":"rule","title":"A","source":"two","books":["two","one"],"shard":"a"},
              {"id":"ref/rule/b","kind":"rule","title":"B","source":"","listed_books":["one"],"shard":"a"},
              {"id":"ref/rule/c","kind":"rule","title":"C","source":"one","shard":"a"},
              {"id":"ref/rule/d","kind":"rule","title":"D","source":"","listed_books":["two","one"],"shard":"a"}
            ]
        }"#).unwrap()
    }

    fn header_line(data: &[u8]) -> (String, &[u8]) {
        let split = data.iter().position(|b| *b == b'\n').unwrap();
        (
            String::from_utf8(data[..split].to_vec()).unwrap(),
            &data[split..],
        )
    }

    #[test]
    fn a_topic_page_keeps_its_listed_books_and_belongs_to_none() {
        let catalog = topic_catalog();
        let data = catalog.encode_binary().unwrap();
        let (header, _) = header_line(&data);
        assert!(header.ends_with(r#","topic_pages":[1,3]}"#), "{header}");
        let decoded = Catalog::decode_binary(&data).unwrap();
        assert_eq!(decoded, catalog);
        assert!(decoded.entries[1].member_books().is_empty());
        assert_eq!(decoded.entries[3].listed_books, ["two", "one"]);
    }

    #[test]
    fn a_reader_without_the_header_key_finds_books_in_every_row() {
        // The released reader ignores the key and stops at a row that has no books.
        let data = topic_catalog().encode_binary().unwrap();
        let (header, rows) = header_line(&data);
        let mut old = header.replace(r#","topic_pages":[1,3]"#, "").into_bytes();
        old.extend_from_slice(rows);
        let read = Catalog::decode_binary(&old).unwrap();
        assert_eq!(read.entries[1].member_books(), ["one"]);
        assert_eq!(read.entries[3].member_books(), ["two", "one"]);
    }

    #[test]
    fn a_catalog_without_topic_pages_has_no_header_key() {
        let mut catalog = topic_catalog();
        catalog.entries.retain(|stub| stub.listed_books.is_empty());
        let data = catalog.encode_binary().unwrap();
        assert!(!header_line(&data).0.contains("topic_pages"));
        assert_eq!(Catalog::decode_binary(&data).unwrap(), catalog);
    }

    #[test]
    fn bad_topic_page_positions_and_an_entry_without_books_are_errors() {
        let data = topic_catalog().encode_binary().unwrap();
        let (header, rows) = header_line(&data);
        for bad in ["[1,4]", "[1,3,3]"] {
            let mut damaged = header.replace("[1,3]", bad).into_bytes();
            damaged.extend_from_slice(rows);
            assert!(Catalog::decode_binary(&damaged).is_err(), "{bad}");
        }
        let mut catalog = topic_catalog();
        catalog.entries[1].listed_books.clear();
        assert!(catalog.encode_binary().is_err());
    }

    #[test]
    fn list_facts_share_indices_even_for_empty_fields() {
        let mut lists = SpellLists::default();
        for name in ["one", "two"] {
            lists
                .spells
                .push(SpellListSpell(EntryId::parse(name).unwrap(), name.into()));
            lists.details.push(SpellListDetail {
                school: "illusion".into(),
                gist: name.into(),
                ..Default::default()
            });
        }
        let packed = PackedLists::pack(&lists);
        assert_eq!(packed.facts, ["illusion", ""]);
        let data = serde_json::to_vec(&packed).unwrap();
        let mut decoded: PackedLists = serde_json::from_slice(&data).unwrap();
        assert_eq!(packed.unpack().unwrap(), lists);
        decoded.details[1].1 = 99;
        assert!(decoded.unpack().is_err());
    }
}
