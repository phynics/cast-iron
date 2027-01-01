use super::{Files, Origin, Pack};
use crate::{gunzip, js, library::Library};
use cast_iron_schema::EntryId;
use cast_iron_schema::language_pack::{
    English, LOOKUP, MAX_STORED, NOTICES, PROVISIONAL_LOOKUP, PROVISIONAL_TITLES, PilotManifest,
    PilotSidecars, Record, TITLES, TitleSidecars,
};
use js_sys::Uint8Array;
use serde_json::value::RawValue;
use std::collections::{BTreeMap, BTreeSet};

pub(super) const MANIFEST: &str = "manifest.json";

async fn verify_bytes(bytes: &Uint8Array, size: u64, hash: &str) -> Result<(), String> {
    if u64::from(bytes.length()) != size || js::sha256_hex(bytes).await? != hash {
        return Err("size or hash mismatch".into());
    }
    Ok(())
}

pub(super) async fn manifest(
    library: &Library,
    bytes: &Uint8Array,
) -> Result<PilotManifest, String> {
    if u64::from(bytes.length()) > MAX_STORED {
        return Err("pack manifest exceeds the stored size limit".into());
    }
    let manifest: PilotManifest =
        serde_json::from_slice(&bytes.to_vec()).map_err(|e| format!("pack manifest: {e}"))?;
    let count = library.manifest().entry_count as usize;
    if library.catalog().entries.len() != count {
        return Err("the English catalog does not match its manifest".into());
    }
    manifest.validate_local(&library.language_base().await?, count)?;
    Ok(manifest)
}

pub(super) const INVENTORY_MESSAGE: &str =
    "select all files in the pack, including its manifest, chunks and sidecars";

pub(super) async fn verify(
    library: &Library,
    manifest: PilotManifest,
    files: &Files,
) -> Result<Pack, String> {
    if files.len() != manifest.files.len() + 1 {
        return Err(INVENTORY_MESSAGE.into());
    }
    let mut records = Vec::new();
    let mut stored_bytes = u64::from(files[MANIFEST].length());
    for (index, row) in manifest.files.iter().enumerate() {
        let stored = files
            .get(&row.path)
            .ok_or_else(|| format!("missing {}", row.path))?;
        verify_bytes(stored, row.bytes, &row.sha256)
            .await
            .map_err(|e| format!("{}: {e}", row.path))?;
        stored_bytes += row.bytes;
        if let Some(gzip) = &row.gzip {
            let member = stored.to_vec();
            let decoded = gunzip::gunzip_checked(&member, gzip.bytes as usize)
                .map_err(|e| format!("{}: {e}", row.path))?;
            verify_bytes(
                &Uint8Array::from(decoded.as_slice()),
                gzip.bytes,
                &gzip.sha256,
            )
            .await
            .map_err(|e| format!("{} decoded: {e}", row.path))?;
            records.extend(manifest.read_chunk(index, &decoded)?);
        }
    }
    // Historical composed packs can combine sourced and machine fields in one
    // record. Reject the whole pack, including machine attribution in drafts.
    let notices = files[NOTICES].to_vec();
    reject_machine_attribution(&notices, &records)?;

    let mut ids = BTreeSet::new();
    for record in &records {
        record.referenced_ids(&mut ids);
    }
    let (english, digests) = english_entries(library, ids).await?;
    let provisional_bytes = manifest.provisional_coverage.as_ref().map(|_| {
        (
            files[PROVISIONAL_TITLES].to_vec(),
            files[PROVISIONAL_LOOKUP].to_vec(),
        )
    });
    let verified = manifest.verify_local_records(
        PilotSidecars {
            notices: &notices,
            titles: &files[TITLES].to_vec(),
            lookup: &files[LOOKUP].to_vec(),
        },
        provisional_bytes
            .as_ref()
            .map(|(titles, lookup)| TitleSidecars { titles, lookup }),
        &english,
        library.manifest().entry_count as usize,
        &records,
        |entry| {
            digests
                .get(&entry.id)
                .cloned()
                .ok_or_else(|| format!("missing English digest for {}", entry.id))
        },
    )?;
    // Discard draft and stale records before exposing the reader snapshot.
    let mut origins: BTreeMap<String, BTreeSet<Origin>> = BTreeMap::new();
    let mut compounds: BTreeMap<String, Vec<EntryId>> = BTreeMap::new();
    let overlays = cast_iron_sort::map_of(records.into_iter().filter_map(|record| {
        let metadata = record.metadata;
        if !verified.reviewed.usable.contains(&metadata.target)
            && !verified
                .provisional
                .as_ref()
                .is_some_and(|mode| mode.usable.contains(&metadata.target))
        {
            return None;
        }
        if verified.source.locale == "de"
            && let Some(title) = &record.content.title
        {
            let key = super::compound_key(title);
            if !key.is_empty() {
                compounds
                    .entry(key)
                    .or_default()
                    .push(metadata.target.clone());
            }
        }
        origins.entry(metadata.notice).or_default().insert(Origin {
            edition: metadata.edition,
            revision: metadata.source_revision,
            rights: metadata.rights_basis,
        });
        Some((metadata.target, record.content))
    }));
    let origins = cast_iron_sort::map_of(
        origins
            .into_iter()
            .map(|(notice, origins)| (notice, origins.into_iter().collect())),
    );
    Ok(Pack {
        manifest,
        source: verified.source,
        stored_bytes,
        origins,
        overlays,
        compounds,
        lookup: verified.reviewed.lookup,
        provisional: verified.provisional,
    })
}

fn reject_machine_attribution(notices: &[u8], records: &[Record]) -> Result<(), String> {
    const MACHINE_NOTICE: &str =
        "Maschinell übersetzt (Machine translation). Englisch bleibt maßgeblich.";
    let notices: BTreeMap<String, String> =
        serde_json::from_slice(notices).map_err(|e| format!("{NOTICES}: {e}"))?;
    if notices.contains_key("machine")
        || notices
            .values()
            .any(|notice| notice.contains(MACHINE_NOTICE))
        || records.iter().any(|record| {
            record.metadata.notice == "machine"
                || record
                    .metadata
                    .source_locator
                    .split(" | ")
                    .any(|locator| locator.starts_with("machine/"))
        })
    {
        return Err("This pack contains machine translations. Choose a source-only pack.".into());
    }
    Ok(())
}

async fn english_entries(
    library: &Library,
    ids: BTreeSet<&EntryId>,
) -> Result<(English, BTreeMap<EntryId, String>), String> {
    let mut shards: BTreeMap<&str, BTreeSet<&EntryId>> = BTreeMap::new();
    for id in ids {
        let stub = library
            .stub(id)
            .filter(|_| id.as_str().starts_with("ref/"))
            .ok_or_else(|| format!("unknown permanent English ID {id}"))?;
        shards.entry(&stub.shard).or_default().insert(id);
    }
    let mut english = English::new();
    let mut digests = BTreeMap::new();
    for (path, wanted) in shards {
        let bytes = library.verified_language_shard(path).await?;
        let objects: Vec<&RawValue> = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
        for raw in objects {
            #[derive(serde::Deserialize)]
            struct Key {
                id: EntryId,
            }
            let bytes = raw.get().as_bytes();
            let key: Key = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
            if wanted.contains(&key.id) {
                let entry = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
                // Hash the compiler's canonical object bytes. Reserializing with the browser's
                // schema would omit printed fields used by the native review digest.
                let sha = js::sha256_hex(&Uint8Array::from(bytes)).await?;
                digests.insert(key.id.clone(), sha);
                if english.insert(key.id, entry).is_some() {
                    return Err(format!("duplicate English ID in {path}"));
                }
            }
        }
    }
    Ok((english, digests))
}
