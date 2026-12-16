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
        for entry in &self.entries {
            let shard = *indices.entry(&entry.shard).or_insert_with(|| {
                shards.push(entry.shard.clone());
                shards.len() - 1
            });
            let books = entry
                .member_books()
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
            });
        }
        if !tail.is_empty() {
            return Err("trailing catalog bytes".into());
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
