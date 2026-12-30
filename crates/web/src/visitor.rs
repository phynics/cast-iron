//! Read one printed entry before installation. The catalog and notices live only as long as
//! this visit. There is no Cache API write, pending download, activation or search index here.

use crate::install::{FetchedManifest, fetch_manifest, plan::verify_file};
use crate::library::{Resolution, manifest_row, resolve_in};
use crate::load_once::LoadOnce;
use crate::{content_cache, gunzip, js};
use cast_iron_schema::compact::CATALOG_FILE;
use cast_iron_schema::{
    ALIASES_FILE, AliasIndex, Catalog, ContentManifest, EntryId, LegalNotices, RuleEntry,
};
use std::rc::Rc;

pub struct Visit {
    manifest: FetchedManifest,
    pub catalog: Catalog,
    pub legal: Rc<LegalNotices>,
    aliases: LoadOnce<Rc<AliasIndex>>,
}

// Only a validated manifest supplies network paths. The reader's id selects a catalog row,
// never a filename. Check the compressed bytes before parsing or allocating a decoded file.
async fn file(manifest: &ContentManifest, name: &str) -> Result<Vec<u8>, String> {
    let row = manifest_row(manifest, name).ok_or_else(|| format!("Missing {name}"))?;
    let bytes = content_cache::fetch_network(&row.path, Rc::new(|_| ()))
        .await
        .map_err(|err| err.to_string())?;
    let hash = js::sha256_hex(&bytes).await?;
    verify_file(row, u64::from(bytes.length()), &hash).map_err(|err| err.to_string())?;
    let Some(info) = &row.gzip else {
        return Ok(bytes.to_vec());
    };
    let size = usize::try_from(info.bytes).map_err(|_| "File too large")?;
    let decoded = gunzip::gunzip(&bytes.to_vec(), size)?;
    if js::sha256_hex(&js_sys::Uint8Array::from(decoded.as_slice())).await? != info.sha256 {
        return Err(format!("Checksum mismatch reading {name}"));
    }
    Ok(decoded)
}

impl Visit {
    pub async fn load() -> Result<Rc<Self>, String> {
        let manifest = fetch_manifest().await.map_err(|err| err.detail)?;
        let (catalog, notices) =
            futures::join!(file(&manifest, CATALOG_FILE), file(&manifest, "legal.json"));
        let catalog = Catalog::decode_binary(&catalog?)?;
        let legal = serde_json::from_slice(&notices?).map_err(|e| e.to_string())?;
        Ok(Rc::new(Self {
            manifest,
            catalog,
            legal: Rc::new(legal),
            aliases: LoadOnce::default(),
        }))
    }

    pub async fn entry(&self, id: &EntryId) -> Result<Option<RuleEntry>, String> {
        let rows = &self.catalog.entries;
        let position = |id: &EntryId| rows.binary_search_by(|stub| stub.id.cmp(id)).ok();
        let index = if let Some(i) = position(id) {
            i
        } else {
            let aliases = self
                .aliases
                .get(async {
                    let bytes = file(&self.manifest, ALIASES_FILE).await?;
                    let aliases: AliasIndex =
                        serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
                    aliases.validate()?;
                    Ok::<_, String>(Rc::new(aliases))
                })
                .await?;
            let Resolution::Aliased { canonical, .. } = resolve_in(&self.catalog, &aliases, id)
            else {
                return Ok(None);
            };
            position(&canonical).ok_or("Missing alias target")?
        };
        let stub = &rows[index];
        let bytes = file(&self.manifest, &stub.shard).await?;
        let entries: Vec<RuleEntry> = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
        entries
            .into_iter()
            .find(|e| e.id == stub.id)
            .map(Some)
            .ok_or_else(|| format!("{} is missing from its file", stub.id))
    }
}
