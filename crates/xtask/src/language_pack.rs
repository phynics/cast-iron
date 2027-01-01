mod pilot;

use crate::{Result, read_library_file};
use cast_iron_schema::{
    ContentManifest, EntryId, RuleEntry, language_pack as format, manifest_check::validate_manifest,
};
use format::{Base, Coverage, English, Record, SourcePack};
use serde::{Deserialize, Serialize};

use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::io::{self, Write};
use std::{fs, path::Path};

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

const RECORDS: &str = "records.json";

pub(super) fn command(args: &[String]) -> Result {
    match args {
        [action, english, id] if action == "digest" => {
            let (_, _, entries) = english_base(Path::new(english))?;
            let id = EntryId::parse(id.as_str()).map_err(|e| e.to_string())?;
            let entry = format::resolve(&entries, &id)?;
            println!("{}", review_digest(entry)?);
            Ok(())
        }
        [action, english] if action == "conversion-context" => {
            conversion_context(Path::new(english), &mut io::stdout().lock())
        }
        [action, english, source, output] if action == "compile" => {
            compile(Path::new(english), Path::new(source), Path::new(output))
        }
        [action, english, pack] if action == "check" => check(Path::new(english), Path::new(pack)),
        [action, english, source, output]
            if matches!(action.as_str(), "compile-pilot" | "compile-provisional") =>
        {
            pilot::compile(
                Path::new(english),
                Path::new(source),
                Path::new(output),
                action == "compile-provisional",
            )
        }
        [action, english, pack] if action == "check-pilot" => {
            pilot::check(Path::new(english), Path::new(pack)).map(|_| ())
        }
        [action, english, pack] if action == "check-provisional" => {
            pilot::check_local(Path::new(english), Path::new(pack), true).map(|_| ())
        }
        [action, english, pack, title] if action == "lookup-pilot" => {
            let lookup = pilot::check(Path::new(english), Path::new(pack))?;
            println!("{}", String::from_utf8_lossy(&json(&lookup.find(title))?));
            Ok(())
        }
        _ => Err("see cargo xtask help for language-pack usage".into()),
    }
}

fn hash(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

fn review_digest(entry: &RuleEntry) -> Result<String> {
    Ok(hash(&json(entry)?))
}

/// Stream verified entries and canonical heading keys to local conversion tools.
fn conversion_context(dir: &Path, output: &mut impl Write) -> Result {
    use cast_iron_schema::headings::keyed_headings;
    use serde_json::json;

    let (base, corpus_tag, entries) = english_base(dir)?;
    let mut line =
        |value: serde_json::Value| writeln!(output, "{value}").map_err(|e| e.to_string());
    line(json!({"base": base, "corpus_tag": corpus_tag}))?;
    for entry in entries.values() {
        let headings: Vec<_> = keyed_headings(&entry.body)
            .into_iter()
            .filter_map(|(heading, key)| {
                let index = entry
                    .body
                    .iter()
                    .position(|block| std::ptr::eq(block, heading));
                key.map(|key| (key, index))
            })
            .collect();
        line(json!({
            "entry": entry,
            "english_sha256": review_digest(entry)?,
            "headings": headings,
        }))?;
    }
    Ok(())
}

fn json(value: &impl serde::Serialize) -> Result<Vec<u8>> {
    serde_json::to_vec(value).map_err(|e| e.to_string())
}

fn read(path: &Path) -> Result<Vec<u8>> {
    fs::read(path).map_err(|e| format!("{}: {e}", path.display()))
}

fn parse<T: serde::de::DeserializeOwned>(path: &Path, bytes: &[u8]) -> Result<T> {
    serde_json::from_slice(bytes).map_err(|e| format!("{}: {e}", path.display()))
}

fn read_toml<T: serde::de::DeserializeOwned>(path: &Path) -> Result<T> {
    let source = fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    toml::from_str(&source).map_err(|e| format!("{}: {e}", path.display()))
}

fn read_record(path: &Path) -> Result<Record> {
    let source = fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let source = source.replace("\r\n", "\n");
    let (header, body) = source
        .strip_prefix("+++\n")
        .and_then(|source| source.split_once("\n+++\n"))
        .ok_or_else(|| {
            format!(
                "{}: expected +++ delimited TOML front matter",
                path.display()
            )
        })?;
    let metadata: format::Metadata =
        toml::from_str(header).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(Record {
        metadata,
        content: parse(path, body.as_bytes())?,
    })
}

fn english_base(dir: &Path) -> Result<(Base, Option<String>, English)> {
    let path = dir.join("manifest.json");
    let bytes = read(&path)?;
    let manifest: ContentManifest = parse(&path, &bytes)?;
    validate_manifest(&manifest).map_err(|e| e.to_string())?;
    let mut entries = BTreeMap::new();
    let prefix = format!("{}/entries/", manifest.content_version);
    for file in manifest
        .files
        .iter()
        .filter(|file| file.logical_path().starts_with(&prefix))
    {
        let decoded = read_library_file(dir, file)?;
        let (bytes, digest) = file
            .gzip
            .as_ref()
            .map_or((file.bytes, file.sha256.as_str()), |gzip| {
                (gzip.bytes, gzip.sha256.as_str())
            });
        if decoded.len() as u64 != bytes || hash(&decoded) != digest {
            return Err(format!(
                "{} does not match the English manifest",
                file.logical_path()
            ));
        }
        let shard: Vec<RuleEntry> = parse(Path::new(file.logical_path()), &decoded)?;
        for entry in shard {
            let id = entry.id.clone();
            if entries.insert(id.clone(), entry).is_some() {
                return Err(format!("duplicate English ID {id}"));
            }
        }
    }
    if entries.is_empty() || entries.len() != manifest.entry_count as usize {
        return Err("English manifest entry count does not match its shards".into());
    }
    let base = Base {
        schema_version: manifest.schema_version,
        content_version: manifest.content_version,
        manifest_sha256: hash(&bytes),
    };
    Ok((base, manifest.corpus_tag, entries))
}

fn compile(english: &Path, source: &Path, output: &Path) -> Result {
    let (base, _, entries) = english_base(english)?;
    let (pack, records) = read_source(source)?;
    let (coverage, _) =
        format::validate_records(&pack, &entries, &records, entries.len(), review_digest)?;
    let payload = json(&records)?;
    let manifest = Manifest {
        pack,
        base,
        coverage,
        files: vec![inventory(&payload)],
    };
    write_pack(output, &manifest, [(RECORDS, payload)])?;
    println!(
        "compiled {} pack: {:?}",
        manifest.pack.locale, manifest.coverage
    );
    Ok(())
}

fn read_source(source: &Path) -> Result<(SourcePack, Vec<Record>)> {
    let pack: SourcePack = read_toml(&source.join("pack.toml"))?;
    pack.validate()?;
    let dir = source.join("records");
    let mut paths = Vec::new();
    for file in fs::read_dir(&dir).map_err(|e| format!("{}: {e}", dir.display()))? {
        let file = file.map_err(|e| e.to_string())?;
        let path = file.path();
        if path.extension().is_some_and(|ext| ext == "translation") {
            paths.push(path);
        }
    }
    paths.sort();
    let mut by_id = BTreeMap::new();
    for path in paths {
        let record = read_record(&path)?;
        let id = record.metadata.target.clone();
        if by_id.insert(id.clone(), record).is_some() {
            return Err(format!("{}: duplicate target {id}", path.display()));
        }
    }
    Ok((pack, by_id.into_values().collect()))
}

fn write_pack<P: AsRef<Path>>(
    output: &Path,
    manifest: &impl serde::Serialize,
    files: impl IntoIterator<Item = (P, Vec<u8>)>,
) -> Result {
    let manifest_bytes = json(manifest)?;
    // The manifest is written last. A partial output cannot pass the reader's check.
    fs::create_dir(output).map_err(|e| format!("{}: {e}", output.display()))?;
    for (path, payload) in files {
        let path = output.join(path);
        fs::write(&path, payload).map_err(|e| format!("{}: {e}", path.display()))?;
    }
    fs::write(output.join("manifest.json"), manifest_bytes).map_err(|e| e.to_string())
}

fn inventory(payload: &[u8]) -> Inventory {
    Inventory {
        path: RECORDS.into(),
        bytes: payload.len() as u64,
        sha256: hash(payload),
    }
}

fn check(english: &Path, pack: &Path) -> Result {
    let (base, _, entries) = english_base(english)?;
    let path = pack.join("manifest.json");
    let manifest: Manifest = parse(&path, &read(&path)?)?;
    manifest.pack.validate()?;
    if manifest.base != base {
        return Err("language pack requires a different English manifest".into());
    }
    let path = pack.join(RECORDS);
    let payload = read(&path)?;
    if manifest.files != [inventory(&payload)] {
        return Err("language pack file inventory, size or hash mismatch".into());
    }
    let records: Vec<Record> = parse(&path, &payload)?;
    let (coverage, _) = format::validate_records(
        &manifest.pack,
        &entries,
        &records,
        entries.len(),
        review_digest,
    )?;
    if manifest.coverage != coverage {
        return Err("language pack coverage does not match its records".into());
    }
    println!("verified {} pack: {coverage:?}", manifest.pack.locale);
    Ok(())
}

#[cfg(test)]
mod tests;
