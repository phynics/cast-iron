//! Typed overlays and shared verification for local rules language packs.

use crate::{Block, EntryId, RuleEntry, TypedFields, headings::keyed_headings};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

type Result<T = ()> = std::result::Result<T, String>;
pub const VERSION: u32 = 1;
pub type English = BTreeMap<EntryId, RuleEntry>;

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct SourcePack {
    pub format_version: u32,
    pub locale: String,
    pub revision: String,
    pub notices: BTreeMap<String, String>,
}

impl SourcePack {
    pub fn validate(&self) -> Result {
        if self.format_version != VERSION {
            return Err(format!(
                "unsupported language pack format {}",
                self.format_version
            ));
        }
        let mut parts = self.locale.split('-');
        let language = parts.next().unwrap_or_default();
        if !(2..=3).contains(&language.len())
            || !language.bytes().all(|b| b.is_ascii_lowercase())
            || language == "en"
            || !parts.all(|part| {
                (2..=8).contains(&part.len()) && part.bytes().all(|b| b.is_ascii_alphanumeric())
            })
        {
            return Err(format!("invalid locale {:?}", self.locale));
        }
        if self.revision.trim().is_empty()
            || self.notices.is_empty()
            || self
                .notices
                .iter()
                .any(|(id, text)| id.trim().is_empty() || text.trim().is_empty())
        {
            return Err("pack requires a revision and named, nonempty notices".into());
        }
        Ok(())
    }
}

#[derive(Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Base {
    pub schema_version: u32,
    pub content_version: String,
    pub manifest_sha256: String,
}

#[derive(Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Coverage {
    pub english_entries: usize,
    pub translated_entries: usize,
    titles: usize,
    bodies: usize,
    pub sections: usize,
    display_fields: usize,
    stale: usize,
    draft: usize,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Record {
    pub metadata: Metadata,
    pub content: Content,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Metadata {
    pub target: EntryId,
    pub source_locator: String,
    pub source_revision: String,
    pub edition: String,
    pub rights_basis: String,
    pub notice: String,
    review: Review,
    english_sha256: String,
}

#[derive(Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
enum Review {
    Draft,
    Reviewed,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Content {
    pub title: Option<String>,
    pub body: Option<Vec<BodyBlock>>,
    #[serde(default)]
    pub sections: BTreeMap<String, Section>,
    #[serde(default)]
    pub display: BTreeMap<String, String>,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Section {
    pub title: Option<String>,
    pub body: Option<Vec<BodyBlock>>,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum BodyBlock {
    List {
        ordered: bool,
        items: Vec<Vec<BodyBlock>>,
    },
    Paragraph {
        content: Vec<Inline>,
    },
    Table {
        headings: Vec<Vec<Inline>>,
        rows: Vec<Vec<Vec<Inline>>>,
    },
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum Inline {
    Break,
    Text {
        text: String,
    },
    Emphasis {
        content: Vec<Inline>,
    },
    Strong {
        content: Vec<Inline>,
    },
    Link {
        target: EntryId,
        anchor: Option<String>,
        label: String,
    },
}

#[derive(PartialEq, Eq)]
pub enum Eligibility {
    Stale,
    Draft,
    Usable,
}

impl Record {
    pub fn eligibility(&self, digest: &str) -> Eligibility {
        if self.metadata.english_sha256 != digest {
            Eligibility::Stale
        } else if self.metadata.review == Review::Draft {
            Eligibility::Draft
        } else {
            Eligibility::Usable
        }
    }
}

pub fn validate_records(
    pack: &SourcePack,
    english: &English,
    records: &[Record],
    english_count: usize,
    digest: impl Fn(&RuleEntry) -> Result<String>,
) -> Result<(Coverage, BTreeSet<EntryId>)> {
    let mut coverage = Coverage {
        english_entries: english_count,
        ..Coverage::default()
    };
    let mut usable = BTreeSet::new();
    let mut previous = None;
    for record in records {
        let id = &record.metadata.target;
        if previous.is_some_and(|prev| prev >= id) {
            return Err(format!("duplicate or unsorted target {id}"));
        }
        previous = Some(id);
        let entry = resolve(english, id).map_err(|e| format!("{id}: {e}"))?;
        record
            .validate(pack, english, entry)
            .map_err(|e| format!("{id}: {e}"))?;
        match record.eligibility(&digest(entry)?) {
            Eligibility::Stale => coverage.stale += 1,
            Eligibility::Draft => coverage.draft += 1,
            Eligibility::Usable => {
                usable.insert(id.clone());
                coverage.translated_entries += 1;
                coverage.titles += usize::from(record.content.title.is_some());
                coverage.bodies += usize::from(record.content.body.is_some());
                coverage.sections += record.content.sections.len();
                coverage.display_fields += record.content.display.len();
            }
        }
    }
    Ok((coverage, usable))
}

pub fn resolve<'a>(english: &'a English, id: &EntryId) -> Result<&'a RuleEntry> {
    english
        .get(id)
        .filter(|_| id.as_str().starts_with("ref/"))
        .ok_or_else(|| format!("unknown permanent English ID {id}"))
}

impl Record {
    fn validate(&self, pack: &SourcePack, english: &English, entry: &RuleEntry) -> Result {
        let meta = &self.metadata;
        let content = &self.content;
        for value in [
            &meta.source_locator,
            &meta.source_revision,
            &meta.edition,
            &meta.rights_basis,
        ] {
            nonempty(value)?;
        }
        if !pack.notices.contains_key(&meta.notice) {
            return Err(format!("unknown notice {:?}", meta.notice));
        }
        if meta.english_sha256.len() != 64
            || !meta
                .english_sha256
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        {
            return Err("invalid English review digest".into());
        }
        if content.title.is_none()
            && content.body.is_none()
            && content.sections.is_empty()
            && content.display.is_empty()
        {
            return Err("record has no localized fields".into());
        }
        if let Some(title) = &content.title {
            nonempty(title)?;
        }
        if let Some(body) = &content.body {
            validate_span(&entry.body, body, english)?;
        }
        let headings = keyed_headings(&entry.body);
        for (anchor, section) in &content.sections {
            let (heading, _) = headings
                .iter()
                .find(|(_, key)| key.as_ref() == Some(anchor))
                .ok_or_else(|| format!("unknown English section {anchor:?}"))?;
            if section.title.is_none() && section.body.is_none() {
                return Err(format!("empty section mapping {anchor:?}"));
            }
            if let Some(title) = &section.title {
                nonempty(title)?;
            }
            if let Some(body) = &section.body {
                let at = entry
                    .body
                    .iter()
                    .position(|block| std::ptr::eq(block, *heading))
                    .ok_or_else(|| {
                        format!("section body requires a top-level heading: {anchor:?}")
                    })?;
                validate_span(&entry.body[at + 1..], body, english)?;
            }
        }
        for (key, value) in &content.display {
            if display_field(&entry.fields, key).is_none() {
                return Err(format!("unknown or absent English display field {key:?}"));
            }
            nonempty(value)?;
        }
        Ok(())
    }
}

fn display_field<'a>(fields: &'a TypedFields, key: &str) -> Option<&'a str> {
    match (fields, key) {
        (TypedFields::Spell(spell), "casting_time") => spell.casting_time.as_deref(),
        (TypedFields::Spell(spell), "components") => spell.components.as_deref(),
        (TypedFields::Spell(spell), "range") => spell.range.as_deref(),
        (TypedFields::Spell(spell), "duration") => spell.duration.as_deref(),
        (TypedFields::Spell(spell), "saving_throw") => spell.saving_throw.as_deref(),
        (TypedFields::Spell(spell), "spell_resistance") => spell.spell_resistance.as_deref(),
        (TypedFields::Feat(feat), "prerequisites") => feat.prerequisites.as_deref(),
        (TypedFields::Feat(feat), "benefit") => feat.benefit.as_deref(),
        (TypedFields::Feat(feat), "normal") => feat.normal.as_deref(),
        (TypedFields::Feat(feat), "special") => feat.special.as_deref(),
        _ => None,
    }
}

fn nonempty(text: &str) -> Result {
    if text.trim().is_empty() {
        return Err("empty text field".into());
    }
    Ok(())
}

fn validate_span(english_span: &[Block], body: &[BodyBlock], english: &English) -> Result {
    let end = english_span
        .iter()
        .position(|block| matches!(block, Block::Heading { .. }))
        .unwrap_or(english_span.len());
    let span = &english_span[..end];
    let leading_stats = span
        .iter()
        .take_while(|block| matches!(block, Block::StatBlock { .. }))
        .count();
    let prose = &span[leading_stats..];
    if prose.is_empty() || !prose.iter().all(replaceable) {
        return Err("body requires replaceable English prose after any leading stat blocks".into());
    }
    validate_blocks(body, english)
}

fn replaceable(block: &Block) -> bool {
    match block {
        Block::Paragraph { .. } | Block::Table(_) => true,
        Block::List { items, .. } => items.iter().flatten().all(replaceable),
        Block::Heading { .. }
        | Block::Quote { .. }
        | Block::StatBlock { .. }
        | Block::EntryLink { .. } => false,
    }
}

fn validate_blocks(body: &[BodyBlock], english: &English) -> Result {
    if body.is_empty() {
        return Err("empty localized body or list item".into());
    }
    for block in body {
        match block {
            BodyBlock::List { items, .. } => {
                if items.is_empty() {
                    return Err("empty localized list".into());
                }
                for item in items {
                    validate_blocks(item, english)?;
                }
            }
            BodyBlock::Paragraph { content } => validate_text(content, english)?,
            BodyBlock::Table { headings, rows } => {
                if headings.is_empty()
                    || rows.is_empty()
                    || rows.iter().any(|row| row.len() != headings.len())
                {
                    return Err("table requires headings and rows of the same width".into());
                }
                for cell in headings.iter().chain(rows.iter().flatten()) {
                    if !cell.is_empty() {
                        validate_text(cell, english)?;
                    }
                }
            }
        }
    }
    Ok(())
}

fn validate_text(content: &[Inline], english: &English) -> Result {
    if content.is_empty() {
        return Err("empty inline content".into());
    }
    for item in content {
        match item {
            Inline::Text { text } if text.is_empty() => return Err("empty text node".into()),
            Inline::Text { .. } | Inline::Break => {}
            Inline::Emphasis { content } | Inline::Strong { content } => {
                validate_text(content, english)?
            }
            Inline::Link {
                target,
                anchor,
                label,
            } => {
                nonempty(label)?;
                let entry = resolve(english, target)?;
                if let Some(anchor) = anchor
                    && !keyed_headings(&entry.body)
                        .iter()
                        .any(|(_, key)| key.as_ref() == Some(anchor))
                {
                    return Err(format!("unknown English link anchor {target}#{anchor}"));
                }
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Inline as EnglishInline;

    #[test]
    fn overlays_leave_structural_blocks_in_english() {
        let english = English::new();
        let localized = [BodyBlock::Paragraph {
            content: vec![Inline::Text {
                text: "Klang".into(),
            }],
        }];
        let stats = Block::StatBlock {
            title: None,
            rows: vec![],
        };
        let prose = Block::Paragraph {
            style: Default::default(),
            content: vec![EnglishInline::text("Sound")],
        };
        let heading = Block::Heading {
            level: 2,
            anchor: None,
            content: vec![EnglishInline::text("Notes")],
        };
        let child = Block::EntryLink {
            target: EntryId::parse("ref/bell").unwrap(),
            title: "Sound".into(),
        };
        let list = |block| Block::List {
            ordered: false,
            items: vec![vec![block]],
        };

        assert!(validate_span(&[stats.clone(), prose.clone()], &localized, &english).is_ok());
        assert!(
            validate_span(
                &[list(prose.clone()), heading.clone()],
                &localized,
                &english
            )
            .is_ok()
        );
        for span in [
            vec![],
            vec![stats.clone()],
            vec![prose.clone(), stats.clone()],
            vec![stats.clone(), prose.clone(), child],
            vec![prose.clone(), list(heading)],
            vec![list(stats)],
            vec![Block::Quote {
                content: vec![prose],
            }],
        ] {
            assert!(
                validate_span(&span, &localized, &english).is_err(),
                "{span:?}"
            );
        }

        for items in [vec![], vec![vec![]]] {
            let invalid = [BodyBlock::List {
                ordered: false,
                items,
            }];
            assert!(validate_blocks(&invalid, &english).is_err());
        }
    }
}

pub const PILOT_VERSION: u32 = 2;
pub const LOCAL_SCOPE: &str = "local-pilot";
pub const TITLES: &str = "titles.json";
pub const LOOKUP: &str = "lookup.json";
pub const NOTICES: &str = "notices.json";
pub const CHUNK_RECORDS: usize = 16;
pub const MAX_DECODED: u64 = 1024 * 1024;
pub const MAX_STORED: u64 = 2 * MAX_DECODED;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PilotManifest {
    pub format_version: u32,
    pub scope: String,
    pub locale: String,
    pub revision: String,
    pub base: Base,
    pub coverage: Coverage,
    pub record_count: usize,
    pub files: Vec<PilotFile>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PilotFile {
    pub path: String,
    pub bytes: u64,
    pub sha256: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gzip: Option<Decoded>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Decoded {
    pub bytes: u64,
    pub sha256: String,
}

#[derive(Serialize)]
pub struct Title {
    pub target: EntryId,
    pub english: String,
    pub localized: String,
}

#[derive(Serialize)]
#[serde(transparent)]
pub struct Lookup(BTreeMap<String, BTreeSet<EntryId>>);

impl Lookup {
    pub fn find(&self, title: &str) -> Option<&BTreeSet<EntryId>> {
        self.0.get(&lookup_key(title))
    }
}

fn lookup_key(title: &str) -> String {
    title
        .split_whitespace()
        .map(str::to_lowercase)
        .collect::<Vec<_>>()
        .join(" ")
}

pub fn title_data(
    english: &English,
    records: &[Record],
    usable: &BTreeSet<EntryId>,
) -> Result<(Vec<Title>, Lookup)> {
    let mut titles = Vec::new();
    let mut lookup = Lookup(BTreeMap::new());
    for record in records {
        let target = &record.metadata.target;
        let entry = resolve(english, target)?;
        let Some(localized) = &record.content.title else {
            continue;
        };
        if !usable.contains(target) {
            continue;
        }
        for title in [&entry.title, localized] {
            lookup
                .0
                .entry(lookup_key(title))
                .or_default()
                .insert(target.clone());
        }
        titles.push(Title {
            target: target.clone(),
            english: entry.title.clone(),
            localized: localized.clone(),
        });
    }
    Ok((titles, lookup))
}

pub fn chunk_name(index: usize) -> String {
    format!("entries-{index:06}.json.gz")
}

pub struct PilotSidecars<'a> {
    pub notices: &'a [u8],
    pub titles: &'a [u8],
    pub lookup: &'a [u8],
}

impl PilotManifest {
    pub fn chunk_count(&self) -> usize {
        self.record_count.div_ceil(CHUNK_RECORDS)
    }

    pub fn validate(&self, base: &Base, english_count: usize) -> Result {
        if self.format_version != PILOT_VERSION || self.scope != LOCAL_SCOPE {
            return Err("unsupported chunked local pilot format or scope".into());
        }
        if &self.base != base {
            return Err("language pack requires a different English manifest".into());
        }
        if self.record_count > english_count {
            return Err("pilot record count exceeds English entry count".into());
        }
        let expected = (0..self.chunk_count()).map(chunk_name).chain([
            LOOKUP.into(),
            NOTICES.into(),
            TITLES.into(),
        ]);
        if !self
            .files
            .iter()
            .map(|file| file.path.as_str())
            .eq(expected)
        {
            return Err("invalid pilot file inventory".into());
        }
        for (index, file) in self.files.iter().enumerate() {
            if file.bytes > MAX_STORED {
                return Err(format!("{} exceeds the stored size limit", file.path));
            }
            match &file.gzip {
                Some(decoded) if index < self.chunk_count() && decoded.bytes <= MAX_DECODED => {}
                None if index >= self.chunk_count() => {}
                _ => return Err(format!("{} has invalid decoded inventory", file.path)),
            }
        }
        Ok(())
    }

    pub fn read_chunk(&self, index: usize, decoded: &[u8]) -> Result<Vec<Record>> {
        let file = self
            .files
            .get(index)
            .filter(|_| index < self.chunk_count())
            .ok_or("pilot chunk is outside its inventory")?;
        let chunk: Vec<Record> =
            serde_json::from_slice(decoded).map_err(|e| format!("{}: {e}", file.path))?;
        let expected = (self.record_count - index * CHUNK_RECORDS).min(CHUNK_RECORDS);
        if chunk.len() != expected {
            return Err(format!("{} has the wrong record count", file.path));
        }
        Ok(chunk)
    }

    pub fn verify_records(
        &self,
        sidecars: PilotSidecars<'_>,
        english: &English,
        english_count: usize,
        records: &[Record],
        digest: impl Fn(&RuleEntry) -> Result<String>,
    ) -> Result<(SourcePack, BTreeSet<EntryId>, Lookup)> {
        let PilotSidecars {
            notices,
            titles,
            lookup,
        } = sidecars;
        let pack = SourcePack {
            format_version: VERSION,
            locale: self.locale.clone(),
            revision: self.revision.clone(),
            notices: serde_json::from_slice(notices).map_err(|e| format!("{NOTICES}: {e}"))?,
        };
        pack.validate()?;
        let (coverage, usable) = validate_records(&pack, english, records, english_count, digest)?;
        if self.coverage != coverage {
            return Err("pilot coverage does not match its records".into());
        }
        let (expected_titles, expected_lookup) = title_data(english, records, &usable)?;
        let json_error = |e: serde_json::Error| e.to_string();
        if serde_json::to_vec(&expected_titles).map_err(json_error)? != titles
            || serde_json::to_vec(&expected_lookup).map_err(json_error)? != lookup
        {
            return Err("pilot titles or name lookup do not match eligible records".into());
        }
        Ok((pack, usable, expected_lookup))
    }
}

impl Record {
    /// All permanent IDs whose English entries are needed to verify this record.
    pub fn referenced_ids<'a>(&'a self, ids: &mut BTreeSet<&'a EntryId>) {
        fn inline<'a>(nodes: &'a [Inline], ids: &mut BTreeSet<&'a EntryId>) {
            for node in nodes {
                match node {
                    Inline::Link { target, .. } => {
                        ids.insert(target);
                    }
                    Inline::Emphasis { content } | Inline::Strong { content } => {
                        inline(content, ids)
                    }
                    Inline::Break | Inline::Text { .. } => {}
                }
            }
        }
        fn blocks<'a>(body: &'a [BodyBlock], ids: &mut BTreeSet<&'a EntryId>) {
            for block in body {
                match block {
                    BodyBlock::List { items, .. } => {
                        items.iter().for_each(|item| blocks(item, ids))
                    }
                    BodyBlock::Paragraph { content } => inline(content, ids),
                    BodyBlock::Table { headings, rows } => {
                        for cell in headings.iter().chain(rows.iter().flatten()) {
                            inline(cell, ids);
                        }
                    }
                }
            }
        }
        ids.insert(&self.metadata.target);
        for body in self.content.body.iter().chain(
            self.content
                .sections
                .values()
                .filter_map(|section| section.body.as_ref()),
        ) {
            blocks(body, ids);
        }
    }
}
