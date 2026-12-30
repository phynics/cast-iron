use super::format::{Coverage, Eligibility, resolve, validate_records};
use super::{
    Base, English, EntryId, Record, Result, SourcePack, VERSION, english_base, fs, hash, json,
    parse, read_source, write_pack,
};
use flate2::{Compression, GzBuilder, bufread::GzDecoder};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::io::{Read, Write};
use std::path::Path;

const PILOT_VERSION: u32 = 2;
const LOCAL_SCOPE: &str = "local-pilot";
const TITLES: &str = "titles.json";
const LOOKUP: &str = "lookup.json";
const NOTICES: &str = "notices.json";
const CHUNK_RECORDS: usize = 16;
const MAX_DECODED: u64 = 1024 * 1024;
const MAX_STORED: u64 = 2 * MAX_DECODED;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct PilotManifest {
    format_version: u32,
    scope: String,
    locale: String,
    revision: String,
    base: Base,
    coverage: Coverage,
    record_count: usize,
    files: Vec<PilotFile>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct PilotFile {
    path: String,
    bytes: u64,
    sha256: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    gzip: Option<Decoded>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Decoded {
    bytes: u64,
    sha256: String,
}

#[derive(Serialize)]
struct Title {
    target: EntryId,
    english: String,
    localized: String,
}

#[derive(Serialize)]
#[serde(transparent)]
pub(super) struct Lookup(BTreeMap<String, BTreeSet<EntryId>>);

impl Lookup {
    pub(super) fn find(&self, title: &str) -> Option<&BTreeSet<EntryId>> {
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

fn title_data(english: &English, records: &[Record]) -> Result<(Vec<Title>, Lookup)> {
    let mut titles = Vec::new();
    let mut lookup = Lookup(BTreeMap::new());
    for record in records {
        let target = &record.metadata.target;
        let entry = resolve(english, target)?;
        let Some(localized) = &record.content.title else {
            continue;
        };
        if record.eligibility(entry)? != Eligibility::Usable {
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

fn chunk_name(index: usize) -> String {
    format!("entries-{index:06}.json.gz")
}

pub(super) fn compile(english: &Path, source: &Path, output: &Path) -> Result {
    // Keep pilots out of the normal content, shell and Prepared build trees.
    let parent = output
        .parent()
        .filter(|path| !path.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let parent = parent
        .canonicalize()
        .map_err(|e| format!("{}: {e}", parent.display()))?;
    let root = crate::root().canonicalize().map_err(|e| e.to_string())?;
    if parent.starts_with(&root) && !parent.starts_with(root.join(".cache")) {
        return Err("pilot output must be under .cache or outside the repository".into());
    }
    let (base, _, entries) = english_base(english)?;
    let (pack, records) = read_source(source)?;
    let coverage = validate_records(&pack, &entries, &records)?;
    let (titles, lookup) = title_data(&entries, &records)?;
    let mut files = BTreeMap::new();
    let mut inventory = BTreeMap::new();
    let mut add_file = |path: String, payload: Vec<u8>, gzip: Option<Decoded>| -> Result {
        if payload.len() as u64 > MAX_STORED {
            return Err(format!("{path} exceeds the pilot stored size limit"));
        }
        inventory.insert(
            path.clone(),
            PilotFile {
                path: path.clone(),
                bytes: payload.len() as u64,
                sha256: hash(&payload),
                gzip,
            },
        );
        files.insert(path, payload);
        Ok(())
    };
    for (index, chunk) in records.chunks(CHUNK_RECORDS).enumerate() {
        let path = chunk_name(index);
        let decoded = json(&chunk)?;
        if decoded.len() as u64 > MAX_DECODED {
            return Err(format!("{path} exceeds the pilot decoded size limit"));
        }
        let mut encoder = GzBuilder::new()
            .mtime(0)
            .operating_system(255)
            .write(Vec::new(), Compression::new(6));
        encoder.write_all(&decoded).map_err(|e| e.to_string())?;
        let stored = encoder.finish().map_err(|e| e.to_string())?;
        add_file(
            path,
            stored,
            Some(Decoded {
                bytes: decoded.len() as u64,
                sha256: hash(&decoded),
            }),
        )?;
    }
    add_file(LOOKUP.into(), json(&lookup)?, None)?;
    add_file(NOTICES.into(), json(&pack.notices)?, None)?;
    add_file(TITLES.into(), json(&titles)?, None)?;
    let manifest = PilotManifest {
        format_version: PILOT_VERSION,
        scope: LOCAL_SCOPE.into(),
        locale: pack.locale,
        revision: pack.revision,
        base,
        coverage,
        record_count: records.len(),
        files: inventory.into_values().collect(),
    };
    if json(&manifest)?.len() as u64 > MAX_STORED {
        return Err("pilot manifest exceeds the stored size limit".into());
    }
    write_pack(output, &manifest, files)
}

fn bounded_read(path: &Path, limit: u64) -> Result<Vec<u8>> {
    let open = || -> std::io::Result<Vec<u8>> {
        if !fs::symlink_metadata(path)?.file_type().is_file() {
            return Err(std::io::Error::other("expected a regular file"));
        }
        let mut bytes = Vec::new();
        fs::File::open(path)?
            .take(limit + 1)
            .read_to_end(&mut bytes)?;
        if bytes.len() as u64 > limit {
            return Err(std::io::Error::other("stored size exceeds limit"));
        }
        Ok(bytes)
    };
    open().map_err(|e| format!("{}: {e}", path.display()))
}

fn verified_file(dir: &Path, file: &PilotFile) -> Result<Vec<u8>> {
    if file.bytes > MAX_STORED {
        return Err(format!("{} exceeds the stored size limit", file.path));
    }
    let stored = bounded_read(&dir.join(&file.path), file.bytes)?;
    if stored.len() as u64 != file.bytes || hash(&stored) != file.sha256 {
        return Err(format!("{} stored size or hash mismatch", file.path));
    }
    Ok(stored)
}

fn decode(file: &PilotFile, stored: &[u8], expected: &Decoded) -> Result<Vec<u8>> {
    if expected.bytes > MAX_DECODED {
        return Err(format!("{} exceeds the decoded size limit", file.path));
    }
    let mut decoder = GzDecoder::new(stored);
    let mut decoded = Vec::new();
    (&mut decoder)
        .take(expected.bytes + 1)
        .read_to_end(&mut decoded)
        .map_err(|e| format!("{}: {e}", file.path))?;
    if !decoder.get_ref().is_empty()
        || decoded.len() as u64 != expected.bytes
        || hash(&decoded) != expected.sha256
    {
        return Err(format!("{} decoded size or hash mismatch", file.path));
    }
    Ok(decoded)
}

pub(super) fn check(english: &Path, dir: &Path) -> Result<Lookup> {
    let manifest_path = dir.join("manifest.json");
    let manifest_bytes = bounded_read(&manifest_path, MAX_STORED)?;
    let manifest: PilotManifest = parse(&manifest_path, &manifest_bytes)?;
    if manifest.format_version != PILOT_VERSION || manifest.scope != LOCAL_SCOPE {
        return Err("unsupported chunked local pilot format or scope".into());
    }
    let (base, _, entries) = english_base(english)?;
    if manifest.base != base {
        return Err("language pack requires a different English manifest".into());
    }
    if manifest.record_count > entries.len() {
        return Err("pilot record count exceeds English entry count".into());
    }
    let chunk_count = manifest.record_count.div_ceil(CHUNK_RECORDS);
    let expected: Vec<_> = (0..chunk_count)
        .map(chunk_name)
        .chain([LOOKUP.into(), NOTICES.into(), TITLES.into()])
        .collect();
    if !manifest.files.iter().map(|file| &file.path).eq(&expected) {
        return Err("invalid pilot file inventory".into());
    }
    let expected_names: BTreeSet<_> = expected
        .iter()
        .map(std::ffi::OsString::from)
        .chain([std::ffi::OsString::from("manifest.json")])
        .collect();
    let actual_names: std::io::Result<BTreeSet<_>> = fs::read_dir(dir)
        .map_err(|e| e.to_string())?
        .map(|file| file.map(|file| file.file_name()))
        .collect();
    if actual_names.map_err(|e| e.to_string())? != expected_names {
        return Err("missing or unexpected pilot files".into());
    }

    let mut records = Vec::new();
    let mut sidecars = BTreeMap::new();
    let mut gzip_bytes = 0;
    let mut decoded_bytes = 0;
    let mut largest_chunk = 0;
    for (index, file) in manifest.files.iter().enumerate() {
        let stored = verified_file(dir, file)?;
        if index < chunk_count {
            let gzip = file
                .gzip
                .as_ref()
                .ok_or("missing decoded chunk inventory")?;
            let decoded = decode(file, &stored, gzip)?;
            let chunk: Vec<Record> = parse(Path::new(&file.path), &decoded)?;
            let expected_len = (manifest.record_count - index * CHUNK_RECORDS).min(CHUNK_RECORDS);
            if chunk.len() != expected_len {
                return Err(format!("{} has the wrong record count", file.path));
            }
            records.extend(chunk);
            gzip_bytes += file.bytes;
            decoded_bytes += gzip.bytes;
            largest_chunk = largest_chunk.max(gzip.bytes);
        } else {
            if file.gzip.is_some() {
                return Err(format!("{} must be plain JSON", file.path));
            }
            sidecars.insert(file.path.as_str(), stored);
        }
    }
    let pack = SourcePack {
        format_version: VERSION,
        locale: manifest.locale,
        revision: manifest.revision,
        notices: parse(Path::new(NOTICES), &sidecars[NOTICES])?,
    };
    pack.validate()?;
    let coverage = validate_records(&pack, &entries, &records)?;
    if manifest.coverage != coverage {
        return Err("pilot coverage does not match its records".into());
    }
    let (titles, lookup) = title_data(&entries, &records)?;
    if json(&titles)? != sidecars[TITLES] || json(&lookup)? != sidecars[LOOKUP] {
        return Err("pilot titles or name lookup do not match eligible records".into());
    }
    let installed =
        manifest_bytes.len() as u64 + manifest.files.iter().map(|f| f.bytes).sum::<u64>();
    eprintln!(
        "verified {} pilot: {coverage:?}\n\
         gzip chunks: {gzip_bytes} stored bytes, {decoded_bytes} decoded bytes\n\
         installed: {installed} bytes (retaining gzip), largest decoded chunk: {largest_chunk} bytes",
        pack.locale
    );
    Ok(lookup)
}
