use super::{Result, english_base, fs, hash, json, parse, read_source, review_digest, write_pack};
use cast_iron_schema::language_pack::*;
use flate2::{Compression, GzBuilder, bufread::GzDecoder};
use std::collections::{BTreeMap, BTreeSet};
use std::io::{Read, Write};
use std::path::Path;

pub(super) fn compile(english: &Path, source: &Path, output: &Path, provisional: bool) -> Result {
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
    let (reviewed, provisional) = validate_local_records(
        &pack,
        &entries,
        &records,
        entries.len(),
        provisional,
        review_digest,
    )?;
    let (titles, lookup) = title_data(&entries, &records, &reviewed.usable)?;
    let mut files = BTreeMap::new();
    let mut inventory = BTreeMap::new();
    let mut add_file = |path: String, payload: Vec<u8>, gzip: Option<Decoded>| -> Result {
        if payload.len() as u64 > stored_limit(&path) {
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
    if let Some(set) = &provisional {
        let (titles, lookup) = title_data(&entries, &records, &set.usable)?;
        add_file(PROVISIONAL_LOOKUP.into(), json(&lookup)?, None)?;
        add_file(PROVISIONAL_TITLES.into(), json(&titles)?, None)?;
    }
    let (format_version, scope) = if provisional.is_some() {
        (PROVISIONAL_VERSION, PROVISIONAL_SCOPE)
    } else {
        (PILOT_VERSION, LOCAL_SCOPE)
    };
    let manifest = PilotManifest {
        format_version,
        scope: scope.into(),
        locale: pack.locale,
        revision: pack.revision,
        base,
        coverage: reviewed.coverage,
        provisional_coverage: provisional.map(|set| set.coverage),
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
    if file.bytes > stored_limit(&file.path) {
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
    Ok(check_local(english, dir, false)?.reviewed.lookup)
}

pub(super) fn check_local(
    english: &Path,
    dir: &Path,
    allow_provisional: bool,
) -> Result<VerifiedLocalRecords> {
    let manifest_path = dir.join("manifest.json");
    let manifest_bytes = bounded_read(&manifest_path, MAX_STORED)?;
    let manifest: PilotManifest = parse(&manifest_path, &manifest_bytes)?;
    let (base, _, entries) = english_base(english)?;
    if allow_provisional {
        manifest.validate_local(&base, entries.len())?;
    } else {
        manifest.validate(&base, entries.len())?;
    }
    let chunk_count = manifest.chunk_count();
    let expected = manifest.files.iter().map(|file| file.path.as_str());
    let expected_names: BTreeSet<_> = expected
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
            records.extend(manifest.read_chunk(index, &decoded)?);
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
    let provisional = manifest
        .provisional_coverage
        .as_ref()
        .map(|_| TitleSidecars {
            titles: &sidecars[PROVISIONAL_TITLES],
            lookup: &sidecars[PROVISIONAL_LOOKUP],
        });
    let verified = manifest.verify_local_records(
        PilotSidecars {
            notices: &sidecars[NOTICES],
            titles: &sidecars[TITLES],
            lookup: &sidecars[LOOKUP],
        },
        provisional,
        &entries,
        entries.len(),
        &records,
        review_digest,
    )?;
    let coverage = &manifest.coverage;
    let installed =
        manifest_bytes.len() as u64 + manifest.files.iter().map(|f| f.bytes).sum::<u64>();
    eprintln!(
        "verified {} pilot: {coverage:?}\n\
         gzip chunks: {gzip_bytes} stored bytes, {decoded_bytes} decoded bytes\n\
         installed: {installed} bytes (retaining gzip), largest decoded chunk: {largest_chunk} bytes",
        verified.source.locale
    );
    if let Some(coverage) = manifest.provisional_coverage {
        eprintln!("verified provisional coverage: {coverage:?}");
    }
    Ok(verified)
}
