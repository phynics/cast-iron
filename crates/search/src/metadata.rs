//! Interned metadata for the v3 search index wire format.

use crate::IndexError;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct DocMeta {
    pub id: String,
    pub title: String,
    pub aliases: Vec<String>,
    pub kind: Arc<str>,
    pub source: Arc<str>,
    pub section: String,
    pub facets: Vec<(Arc<str>, Arc<str>)>,
    pub chapter: String,
    pub anchor: String,
    pub len_title: u32,
    pub len_alias: u32,
    pub len_text: u32,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct MetaSection {
    pub docs: Vec<DocMeta>,
    pub avg_title: f32,
    pub avg_alias: f32,
    pub avg_text: f32,
}

/// Build runtime metadata while sharing every repeated kind, source, and facet string.
pub(crate) fn intern(
    docs: Vec<RawDocMeta>,
    avg_title: f32,
    avg_alias: f32,
    avg_text: f32,
) -> MetaSection {
    let mut pool: BTreeMap<String, Arc<str>> = BTreeMap::new();
    for doc in &docs {
        pool.entry(doc.kind.clone())
            .or_insert_with(|| Arc::from(doc.kind.as_str()));
        pool.entry(doc.source.clone())
            .or_insert_with(|| Arc::from(doc.source.as_str()));
        for (field, value) in &doc.facets {
            pool.entry(field.clone())
                .or_insert_with(|| Arc::from(field.as_str()));
            pool.entry(value.clone())
                .or_insert_with(|| Arc::from(value.as_str()));
        }
    }
    let docs = docs
        .into_iter()
        .map(|doc| DocMeta {
            id: doc.id,
            title: doc.title,
            aliases: doc.aliases,
            kind: Arc::clone(&pool[&doc.kind]),
            source: Arc::clone(&pool[&doc.source]),
            section: doc.section,
            facets: doc
                .facets
                .into_iter()
                .map(|(field, value)| (Arc::clone(&pool[&field]), Arc::clone(&pool[&value])))
                .collect(),
            chapter: doc.chapter,
            anchor: doc.anchor,
            len_title: doc.len_title,
            len_alias: doc.len_alias,
            len_text: doc.len_text,
        })
        .collect();
    MetaSection {
        docs,
        avg_title,
        avg_alias,
        avg_text,
    }
}

#[derive(Debug)]
pub(crate) struct RawDocMeta {
    pub id: String,
    pub title: String,
    pub aliases: Vec<String>,
    pub kind: String,
    pub source: String,
    pub section: String,
    pub facets: Vec<(String, String)>,
    pub chapter: String,
    pub anchor: String,
    pub len_title: u32,
    pub len_alias: u32,
    pub len_text: u32,
}

#[derive(Serialize, Deserialize)]
struct WireMeta {
    strings: Vec<String>,
    docs: Vec<WireDoc>,
    avg_title: f32,
    avg_alias: f32,
    avg_text: f32,
}

#[derive(Serialize, Deserialize)]
struct WireDoc {
    id: String,
    title: String,
    aliases: Vec<String>,
    kind: u16,
    source: u16,
    section: String,
    facets: Vec<(u16, u16)>,
    chapter: String,
    anchor: String,
    len_title: u32,
    len_alias: u32,
    len_text: u32,
}

// Kept byte-for-byte compatible with the original v2 postcard structure.
#[derive(Serialize, Deserialize)]
struct LegacyMeta {
    docs: Vec<LegacyDoc>,
    avg_title: f32,
    avg_alias: f32,
    avg_text: f32,
}

#[derive(Serialize, Deserialize)]
struct LegacyDoc {
    id: String,
    title: String,
    aliases: Vec<String>,
    kind: String,
    source: String,
    section: String,
    facets: Vec<(String, String)>,
    chapter: String,
    anchor: String,
    len_title: u32,
    len_alias: u32,
    len_text: u32,
}

pub(crate) fn encode_v3(meta: &MetaSection) -> Vec<u8> {
    let strings: BTreeSet<&str> = meta
        .docs
        .iter()
        .flat_map(|doc| {
            std::iter::once(doc.kind.as_ref())
                .chain(std::iter::once(doc.source.as_ref()))
                .chain(
                    doc.facets
                        .iter()
                        .flat_map(|(field, value)| [field.as_ref(), value.as_ref()]),
                )
        })
        .collect();
    assert!(strings.len() <= usize::from(u16::MAX) + 1);
    let table: Vec<&str> = strings.into_iter().collect();
    let ids: BTreeMap<&str, u16> = table
        .iter()
        .enumerate()
        .map(|(i, value)| (*value, i as u16))
        .collect();
    let wire = WireMeta {
        strings: table.into_iter().map(str::to_owned).collect(),
        docs: meta
            .docs
            .iter()
            .map(|doc| WireDoc {
                id: doc.id.clone(),
                title: doc.title.clone(),
                aliases: doc.aliases.clone(),
                kind: ids[doc.kind.as_ref()],
                source: ids[doc.source.as_ref()],
                section: doc.section.clone(),
                facets: doc
                    .facets
                    .iter()
                    .map(|(field, value)| (ids[field.as_ref()], ids[value.as_ref()]))
                    .collect(),
                chapter: doc.chapter.clone(),
                anchor: doc.anchor.clone(),
                len_title: doc.len_title,
                len_alias: doc.len_alias,
                len_text: doc.len_text,
            })
            .collect(),
        avg_title: meta.avg_title,
        avg_alias: meta.avg_alias,
        avg_text: meta.avg_text,
    };
    postcard::to_allocvec(&wire).expect("postcard v3 metadata encoding")
}

pub(crate) fn encode_v2(meta: &MetaSection) -> Vec<u8> {
    let wire = LegacyMeta {
        docs: meta
            .docs
            .iter()
            .map(|doc| LegacyDoc {
                id: doc.id.clone(),
                title: doc.title.clone(),
                aliases: doc.aliases.clone(),
                kind: doc.kind.to_string(),
                source: doc.source.to_string(),
                section: doc.section.clone(),
                facets: doc
                    .facets
                    .iter()
                    .map(|(field, value)| (field.to_string(), value.to_string()))
                    .collect(),
                chapter: doc.chapter.clone(),
                anchor: doc.anchor.clone(),
                len_title: doc.len_title,
                len_alias: doc.len_alias,
                len_text: doc.len_text,
            })
            .collect(),
        avg_title: meta.avg_title,
        avg_alias: meta.avg_alias,
        avg_text: meta.avg_text,
    };
    postcard::to_allocvec(&wire).expect("postcard v2 metadata encoding")
}

pub(crate) fn decode_v3(bytes: &[u8]) -> Result<MetaSection, IndexError> {
    let wire: WireMeta =
        postcard::from_bytes(bytes).map_err(|_| IndexError::Corrupt("metadata decode failed"))?;
    if wire.strings.len() > usize::from(u16::MAX) + 1
        || wire.strings.windows(2).any(|pair| pair[0] >= pair[1])
    {
        return Err(IndexError::Corrupt("bad metadata string table"));
    }
    let strings: Vec<Arc<str>> = wire.strings.into_iter().map(Arc::from).collect();
    let get = |id: u16| {
        strings
            .get(usize::from(id))
            .cloned()
            .ok_or(IndexError::Corrupt("metadata string id out of bounds"))
    };
    let mut docs = Vec::with_capacity(wire.docs.len());
    for doc in wire.docs {
        docs.push(DocMeta {
            id: doc.id,
            title: doc.title,
            aliases: doc.aliases,
            kind: get(doc.kind)?,
            source: get(doc.source)?,
            section: doc.section,
            facets: doc
                .facets
                .into_iter()
                .map(|(field, value)| Ok((get(field)?, get(value)?)))
                .collect::<Result<_, IndexError>>()?,
            chapter: doc.chapter,
            anchor: doc.anchor,
            len_title: doc.len_title,
            len_alias: doc.len_alias,
            len_text: doc.len_text,
        });
    }
    Ok(MetaSection {
        docs,
        avg_title: wire.avg_title,
        avg_alias: wire.avg_alias,
        avg_text: wire.avg_text,
    })
}

pub(crate) fn decode_v2(bytes: &[u8]) -> Result<MetaSection, IndexError> {
    let wire: LegacyMeta =
        postcard::from_bytes(bytes).map_err(|_| IndexError::Corrupt("metadata decode failed"))?;
    Ok(intern(
        wire.docs
            .into_iter()
            .map(|doc| RawDocMeta {
                id: doc.id,
                title: doc.title,
                aliases: doc.aliases,
                kind: doc.kind,
                source: doc.source,
                section: doc.section,
                facets: doc.facets,
                chapter: doc.chapter,
                anchor: doc.anchor,
                len_title: doc.len_title,
                len_alias: doc.len_alias,
                len_text: doc.len_text,
            })
            .collect(),
        wire.avg_title,
        wire.avg_alias,
        wire.avg_text,
    ))
}
