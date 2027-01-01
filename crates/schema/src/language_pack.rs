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
    Provisional,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Content {
    pub title: Option<String>,
    pub body: Option<Vec<BodyBlock>>,
    /// Zero-based top-level English block addresses in otherwise protected spans.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub paragraphs: BTreeMap<String, [BodyBlock; 1]>,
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
    Provisional,
}

impl Record {
    pub fn eligibility(&self, digest: &str) -> Eligibility {
        if self.metadata.english_sha256 != digest {
            Eligibility::Stale
        } else {
            match self.metadata.review {
                Review::Draft => Eligibility::Draft,
                Review::Reviewed => Eligibility::Usable,
                Review::Provisional => Eligibility::Provisional,
            }
        }
    }
}

#[derive(Default)]
pub struct RecordSet {
    pub coverage: Coverage,
    pub usable: BTreeSet<EntryId>,
}

impl RecordSet {
    fn add(&mut self, record: &Record) {
        self.usable.insert(record.metadata.target.clone());
        self.coverage.translated_entries += 1;
        self.coverage.titles += usize::from(record.content.title.is_some());
        self.coverage.bodies += usize::from(record.content.body.is_some());
        self.coverage.sections += record.content.sections.len();
        self.coverage.display_fields += record.content.display.len();
    }
}

pub fn validate_records(
    pack: &SourcePack,
    english: &English,
    records: &[Record],
    english_count: usize,
    digest: impl Fn(&RuleEntry) -> Result<String>,
) -> Result<(Coverage, BTreeSet<EntryId>)> {
    let (reviewed, _) =
        validate_local_records(pack, english, records, english_count, false, digest)?;
    Ok((reviewed.coverage, reviewed.usable))
}

pub fn validate_local_records(
    pack: &SourcePack,
    english: &English,
    records: &[Record],
    english_count: usize,
    allow_provisional: bool,
    digest: impl Fn(&RuleEntry) -> Result<String>,
) -> Result<(RecordSet, Option<RecordSet>)> {
    let mut reviewed = RecordSet::default();
    reviewed.coverage.english_entries = english_count;
    let mut provisional = allow_provisional.then(RecordSet::default);
    if let Some(set) = &mut provisional {
        set.coverage.english_entries = english_count;
    }
    let mut previous = None;
    for record in records {
        let id = &record.metadata.target;
        if previous.is_some_and(|prev| prev >= id) {
            return Err(format!("duplicate or unsorted target {id}"));
        }
        previous = Some(id);
        if record.metadata.review == Review::Provisional && !allow_provisional {
            return Err(format!(
                "{id}: provisional records require a local provisional pack"
            ));
        }
        let entry = resolve(english, id).map_err(|e| format!("{id}: {e}"))?;
        record
            .validate(pack, english, entry)
            .map_err(|e| format!("{id}: {e}"))?;
        match record.eligibility(&digest(entry)?) {
            Eligibility::Stale => reviewed.coverage.stale += 1,
            Eligibility::Draft => reviewed.coverage.draft += 1,
            Eligibility::Usable => reviewed.add(record),
            Eligibility::Provisional => provisional
                .as_mut()
                .ok_or("missing provisional record set")?
                .add(record),
        }
    }
    Ok((reviewed, provisional))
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
            && content.paragraphs.is_empty()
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
        for (key, paragraph) in &content.paragraphs {
            validate_paragraph(&entry.body, key, paragraph, english)?;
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

fn validate_paragraph(
    body: &[Block],
    key: &str,
    paragraph: &[BodyBlock; 1],
    english: &English,
) -> Result {
    use crate::Inline as Original;
    fn original_links<'a>(nodes: &'a [Original], out: &mut Vec<(&'a EntryId, Option<&'a str>)>) {
        for node in nodes {
            match node {
                Original::Link { target, anchor, .. } => out.push((target, anchor.as_deref())),
                Original::Em { c }
                | Original::Strong { c }
                | Original::Sub { c }
                | Original::Sup { c } => original_links(c, out),
                _ => {}
            }
        }
    }
    fn localized_links<'a>(nodes: &'a [Inline], out: &mut Vec<(&'a EntryId, Option<&'a str>)>) {
        for node in nodes {
            match node {
                Inline::Link { target, anchor, .. } => out.push((target, anchor.as_deref())),
                Inline::Emphasis { content } | Inline::Strong { content } => {
                    localized_links(content, out)
                }
                _ => {}
            }
        }
    }
    let index = key
        .parse::<usize>()
        .map_err(|_| "invalid paragraph address")?;
    let Some(Block::Paragraph {
        style: crate::ParagraphStyle::Normal,
        content,
    }) = body.get(index)
    else {
        return Err("expected an ordinary English paragraph".into());
    };
    let heading = |block: &Block| matches!(block, Block::Heading { .. });
    let start = body[..index].iter().rposition(heading).map_or(0, |i| i + 1);
    // Whole-body and paragraph addresses must be disjoint even across source trees.
    if index.to_string() != key
        || body[start..]
            .iter()
            .take_while(|b| !heading(b))
            .skip_while(|b| matches!(b, Block::StatBlock { .. }))
            .all(replaceable)
    {
        return Err("use the whole span for replaceable prose".into());
    }
    let [
        BodyBlock::Paragraph {
            content: translated,
        },
    ] = paragraph
    else {
        return Err("expected exactly one localized paragraph".into());
    };
    let mut before = Vec::new();
    let mut after = Vec::new();
    original_links(content, &mut before);
    localized_links(translated, &mut after);
    if before != after {
        return Err("paragraph link targets or anchors changed".into());
    }
    validate_text(translated, english)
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
    fn only_library_wide_title_indexes_get_the_larger_limit() {
        for path in [TITLES, LOOKUP, PROVISIONAL_TITLES, PROVISIONAL_LOOKUP] {
            assert_eq!(stored_limit(path), 8 * 1024 * 1024);
        }
        for path in [
            NOTICES,
            "manifest.json",
            "entries-000000.json.gz",
            "other.json",
        ] {
            assert_eq!(stored_limit(path), 2 * 1024 * 1024);
        }
    }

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
        let mixed = [prose.clone(), stats.clone()];
        assert!(validate_paragraph(&mixed, "0", &localized, &english).is_ok());
        let linked = Block::Paragraph {
            style: Default::default(),
            content: vec![EnglishInline::Link {
                target: EntryId::parse("ref/rule/sound").unwrap(),
                anchor: Some("tone".into()),
                c: vec![EnglishInline::text("Sound")],
            }],
        };
        assert!(validate_paragraph(&[linked, stats.clone()], "0", &localized, &english).is_err());
        for key in ["1", "2", "00", "-1"] {
            assert!(validate_paragraph(&mixed, key, &localized, &english).is_err());
        }
        assert!(
            validate_paragraph(&[stats.clone(), prose.clone()], "1", &localized, &english).is_err()
        );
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
pub const PROVISIONAL_VERSION: u32 = 3;
pub const PROVISIONAL_SCOPE: &str = "local-provisional";
pub const PROVISIONAL_TITLES: &str = "provisional-titles.json";
pub const PROVISIONAL_LOOKUP: &str = "provisional-lookup.json";
pub const LOCAL_SCOPE: &str = "local-pilot";
pub const TITLES: &str = "titles.json";
pub const LOOKUP: &str = "lookup.json";
pub const NOTICES: &str = "notices.json";
pub const CHUNK_RECORDS: usize = 16;
pub const MAX_DECODED: u64 = 1024 * 1024;
pub const MAX_STORED: u64 = 2 * MAX_DECODED;

/// Title indexes cover the entire library, unlike chunks of 16 records.
pub fn stored_limit(path: &str) -> u64 {
    match path {
        TITLES | LOOKUP | PROVISIONAL_TITLES | PROVISIONAL_LOOKUP => 8 * 1024 * 1024,
        _ => MAX_STORED,
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PilotManifest {
    pub format_version: u32,
    pub scope: String,
    pub locale: String,
    pub revision: String,
    pub base: Base,
    pub coverage: Coverage,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub provisional_coverage: Option<Coverage>,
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

pub struct TitleSidecars<'a> {
    pub titles: &'a [u8],
    pub lookup: &'a [u8],
}

pub struct VerifiedMode {
    pub usable: BTreeSet<EntryId>,
    pub lookup: Lookup,
}

pub struct VerifiedLocalRecords {
    pub source: SourcePack,
    pub reviewed: VerifiedMode,
    pub provisional: Option<VerifiedMode>,
}

fn verify_mode(
    sidecars: TitleSidecars<'_>,
    english: &English,
    records: &[Record],
    set: RecordSet,
) -> Result<VerifiedMode> {
    let (titles, lookup) = title_data(english, records, &set.usable)?;
    let json_error = |e: serde_json::Error| e.to_string();
    if serde_json::to_vec(&titles).map_err(json_error)? != sidecars.titles
        || serde_json::to_vec(&lookup).map_err(json_error)? != sidecars.lookup
    {
        return Err("pilot titles or name lookup do not match eligible records".into());
    }
    Ok(VerifiedMode {
        usable: set.usable,
        lookup,
    })
}

impl PilotManifest {
    pub fn chunk_count(&self) -> usize {
        self.record_count.div_ceil(CHUNK_RECORDS)
    }

    pub fn validate(&self, base: &Base, english_count: usize) -> Result {
        if self.format_version != PILOT_VERSION {
            return Err("unsupported chunked local pilot format or scope".into());
        }
        self.validate_local(base, english_count)
    }

    fn allows_provisional(&self) -> Result<bool> {
        match (
            self.format_version,
            self.scope.as_str(),
            &self.provisional_coverage,
        ) {
            (PILOT_VERSION, LOCAL_SCOPE, None) => Ok(false),
            (PROVISIONAL_VERSION, PROVISIONAL_SCOPE, Some(_)) => Ok(true),
            _ => Err("unsupported chunked local pilot format or scope".into()),
        }
    }

    pub fn validate_local(&self, base: &Base, english_count: usize) -> Result {
        let provisional = self.allows_provisional()?;
        if &self.base != base {
            return Err("language pack requires a different English manifest".into());
        }
        if self.record_count > english_count {
            return Err("pilot record count exceeds English entry count".into());
        }
        let provisional_paths = provisional
            .then_some([PROVISIONAL_LOOKUP, PROVISIONAL_TITLES])
            .into_iter()
            .flatten();
        let expected = (0..self.chunk_count()).map(chunk_name).chain(
            [LOOKUP, NOTICES]
                .into_iter()
                .chain(provisional_paths)
                .chain([TITLES])
                .map(str::to_owned),
        );
        if !self
            .files
            .iter()
            .map(|file| file.path.as_str())
            .eq(expected)
        {
            return Err("invalid pilot file inventory".into());
        }
        for (index, file) in self.files.iter().enumerate() {
            if file.bytes > stored_limit(&file.path) {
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
        if self.format_version != PILOT_VERSION {
            return Err("unsupported chunked local pilot format or scope".into());
        }
        let verified =
            self.verify_local_records(sidecars, None, english, english_count, records, digest)?;
        Ok((
            verified.source,
            verified.reviewed.usable,
            verified.reviewed.lookup,
        ))
    }

    pub fn verify_local_records(
        &self,
        sidecars: PilotSidecars<'_>,
        provisional_sidecars: Option<TitleSidecars<'_>>,
        english: &English,
        english_count: usize,
        records: &[Record],
        digest: impl Fn(&RuleEntry) -> Result<String>,
    ) -> Result<VerifiedLocalRecords> {
        let allow_provisional = self.allows_provisional()?;
        if allow_provisional != provisional_sidecars.is_some() {
            return Err("pilot provisional sidecars do not match its format".into());
        }
        if records.len() != self.record_count {
            return Err("pilot record count does not match its records".into());
        }
        let source = SourcePack {
            format_version: VERSION,
            locale: self.locale.clone(),
            revision: self.revision.clone(),
            notices: serde_json::from_slice(sidecars.notices)
                .map_err(|e| format!("{NOTICES}: {e}"))?,
        };
        source.validate()?;
        let (reviewed, provisional) = validate_local_records(
            &source,
            english,
            records,
            english_count,
            allow_provisional,
            digest,
        )?;
        if self.coverage != reviewed.coverage
            || self.provisional_coverage.as_ref() != provisional.as_ref().map(|set| &set.coverage)
        {
            return Err("pilot coverage does not match its records".into());
        }
        Ok(VerifiedLocalRecords {
            source,
            reviewed: verify_mode(
                TitleSidecars {
                    titles: sidecars.titles,
                    lookup: sidecars.lookup,
                },
                english,
                records,
                reviewed,
            )?,
            provisional: provisional
                .zip(provisional_sidecars)
                .map(|(set, sidecars)| verify_mode(sidecars, english, records, set))
                .transpose()?,
        })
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
        for paragraph in self.content.paragraphs.values() {
            blocks(paragraph, ids);
        }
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
