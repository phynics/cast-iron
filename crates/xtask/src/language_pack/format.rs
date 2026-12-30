use super::{English, Result, VERSION, review_digest};
use cast_iron_schema::{Block, EntryId, RuleEntry, TypedFields, headings::keyed_headings};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct SourcePack {
    pub(super) format_version: u32,
    pub(super) locale: String,
    pub(super) revision: String,
    pub(super) notices: BTreeMap<String, String>,
}

impl SourcePack {
    pub(super) fn validate(&self) -> Result {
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
pub(super) struct Base {
    pub(super) schema_version: u32,
    pub(super) content_version: String,
    pub(super) manifest_sha256: String,
}

#[derive(Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Inventory {
    pub(super) path: String,
    pub(super) bytes: u64,
    pub(super) sha256: String,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Manifest {
    pub(super) pack: SourcePack,
    pub(super) base: Base,
    pub(super) coverage: Coverage,
    pub(super) files: Vec<Inventory>,
}

#[derive(Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Coverage {
    english_entries: usize,
    translated_entries: usize,
    titles: usize,
    bodies: usize,
    sections: usize,
    display_fields: usize,
    stale: usize,
    draft: usize,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Record {
    pub(super) metadata: Metadata,
    pub(super) content: Content,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Metadata {
    pub(super) target: EntryId,
    source_locator: String,
    source_revision: String,
    edition: String,
    rights_basis: String,
    notice: String,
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
pub(super) struct Content {
    pub(super) title: Option<String>,
    body: Option<Vec<BodyBlock>>,
    #[serde(default)]
    sections: BTreeMap<String, Section>,
    #[serde(default)]
    display: BTreeMap<String, String>,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Section {
    title: Option<String>,
    body: Option<Vec<BodyBlock>>,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
enum BodyBlock {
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
enum Inline {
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
pub(super) enum Eligibility {
    Stale,
    Draft,
    Usable,
}

impl Record {
    pub(super) fn eligibility(&self, entry: &RuleEntry) -> Result<Eligibility> {
        Ok(if self.metadata.english_sha256 != review_digest(entry)? {
            Eligibility::Stale
        } else if self.metadata.review == Review::Draft {
            Eligibility::Draft
        } else {
            Eligibility::Usable
        })
    }
}

pub(super) fn validate_records(
    pack: &SourcePack,
    english: &English,
    records: &[Record],
) -> Result<Coverage> {
    let mut coverage = Coverage {
        english_entries: english.len(),
        ..Coverage::default()
    };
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
        match record.eligibility(entry)? {
            Eligibility::Stale => coverage.stale += 1,
            Eligibility::Draft => coverage.draft += 1,
            Eligibility::Usable => {
                coverage.translated_entries += 1;
                coverage.titles += usize::from(record.content.title.is_some());
                coverage.bodies += usize::from(record.content.body.is_some());
                coverage.sections += record.content.sections.len();
                coverage.display_fields += record.content.display.len();
            }
        }
    }
    Ok(coverage)
}

pub(super) fn resolve<'a>(english: &'a English, id: &EntryId) -> Result<&'a RuleEntry> {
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
    use cast_iron_schema::Inline as EnglishInline;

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
