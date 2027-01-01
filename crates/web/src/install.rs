//! Installer IO. The decisions live in [`plan`]; this file moves bytes.
//!
//! Order of an install: fetch the manifest, scan what the cache already holds (resume),
//! check space, copy the unchanged files of the installed library, download the rest, with
//! verification before every `cache.put`, store the manifest, re-read and re-hash everything,
//! write `active_library` in one transaction, and only then delete the other content caches.

pub mod plan;

use crate::content_cache::{self, FetchError};
use crate::diagnostics::{self, InstallRecord};
use crate::js;
use crate::single_file::SINGLE_FILE;
use crate::store::{self, ActiveLibrary, PendingInstall};
use cast_iron_schema::{ContentManifest, ManifestFile};
use futures::future::{Either, join_all, select};
use js_sys::Uint8Array;
use plan::{
    CONCURRENCY, DamagedFile, Failure, FailureKind, InstallPlan, MAX_ATTEMPTS, Phase, Progress,
    backoff_ms, validate_manifest, verify_file,
};
use std::cell::{Cell, RefCell};
use std::{ops::Deref, rc::Rc, sync::Arc};
use web_sys::Cache;

/// Called as the installer moves: the phase it is in and the files and bytes verified so far.
pub type Report<'a> = &'a dyn Fn(Phase, Progress);

/// How often the progress of a running download is reported. A file of 20 MB then moves the bar
/// while it arrives, and a fast connection does not redraw for every chunk.
const PROGRESS_TICK_MS: u32 = 400;

/// Path of the copy of the manifest that is stored with a version, relative to `content/`.
pub fn stored_manifest_path(version: &str) -> String {
    if SINGLE_FILE {
        return "manifest.json".to_string();
    }
    format!("{version}/manifest.json")
}

/// The parsed offer and the exact bytes received with it. Keep them together across an
/// install or an update so a local pack can bind to the manifest that supplied the library.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FetchedManifest(Arc<ManifestResponse>);

#[derive(Debug, PartialEq, Eq)]
struct ManifestResponse {
    parsed: ContentManifest,
    bytes: Vec<u8>,
}

impl Deref for FetchedManifest {
    type Target = ContentManifest;

    fn deref(&self) -> &ContentManifest {
        &self.0.parsed
    }
}

/// Fetches and validates `content/manifest.json` from the network.
pub async fn fetch_manifest() -> Result<FetchedManifest, Failure> {
    let bytes = content_cache::fetch_network("manifest.json", Rc::new(|_: u64| ()))
        .await
        .map_err(|e| match e {
            FetchError::Network(_) => Failure::new(
                FailureKind::Network,
                "Couldn’t reach the library. Check your connection and try again.", "Die Bibliothek ist nicht erreichbar. Prüfe deine Verbindung und versuche es erneut.",
                format!("manifest.json: {e}"),
            ),
            FetchError::Status(_) => {
                Failure::plain(FailureKind::Server, format!("manifest.json: {e}"))
            }
        })?;
    let bytes = bytes.to_vec();
    let manifest: ContentManifest = serde_json::from_slice(&bytes).map_err(|e| {
        Failure::new(
            FailureKind::Integrity,
            plan::DAMAGED_LIST,
            plan::DAMAGED_LIST_DE,
            format!("manifest.json is not valid: {e}"),
        )
    })?;
    validate_manifest(&manifest)?;
    Ok(FetchedManifest(Arc::new(ManifestResponse {
        parsed: manifest,
        bytes,
    })))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UpdateCheck {
    UpToDate,
    Available(FetchedManifest),
}

/// Asks the network whether a newer library exists than `active_version`. Reads only the app's
/// own `content/manifest.json`. Used by the explicit check and the opt-out daily check (#206).
pub async fn check_for_update(active_version: &str) -> Result<UpdateCheck, Failure> {
    let manifest = fetch_manifest().await?;
    Ok(if manifest.content_version == active_version {
        UpdateCheck::UpToDate
    } else {
        UpdateCheck::Available(manifest)
    })
}

/// Downloads, verifies, and activates a library. Safe to call again after a failure:
/// files that are already cached and verify are skipped. Fails as [`FailureKind::Busy`], before it
/// changes anything, when another tab is downloading.
pub async fn install(
    manifest: &FetchedManifest,
    report: Report<'_>,
) -> Result<ActiveLibrary, Failure> {
    let version = manifest.content_version.clone();
    let plan = Rc::new(RefCell::new(InstallPlan::new(manifest.0.parsed.clone())?));
    let say = |phase: Phase| report(phase, plan.borrow().progress());
    // Held until this function returns, whatever the outcome.
    let lock = js::hold_install_lock().await.ok_or_else(another_tab)?;

    let started = diagnostics::now();
    let started_at = js::now_ms();
    // Best effort: the answer shows in Settings.
    let persist_granted = js::storage_persist().await;
    store::set_pending_install(&PendingInstall {
        content_version: version.clone(),
        started_at: js::now_ms(),
        files_total: u32::try_from(manifest.files.len()).unwrap_or(u32::MAX),
    })
    .await
    .map_err(storage_failure)?;

    let cache = content_cache::open(&version)
        .await
        .map_err(storage_message)?;

    // Read only: the installed library stays as it is until the new one is active.
    let installed = installed_library(&version).await;
    if let Some((_, library)) = &installed {
        plan.borrow_mut().reuse(library);
    }

    say(Phase::Scanning);
    let scan_started = diagnostics::now();
    let file_count = plan.borrow().file_count();
    let mut resumed_files = 0u32;
    for index in 0..file_count {
        let file = plan.borrow().file(index).clone();
        if cached_file_is_good(&cache, &file).await {
            plan.borrow_mut().mark_verified(index);
            resumed_files += 1;
            say(Phase::Scanning);
        }
    }

    // A copied file needs room as a downloaded one does: both libraries exist until activation.
    let to_store = plan.borrow().remaining_bytes();
    let estimate = js::storage_estimate().await;
    plan::check_space(to_store, estimate.usage, estimate.quota)
        .map_err(|e| Failure::new(FailureKind::Quota, e.to_string(), format!("Nicht genug Speicherplatz. Die Bibliothek benötigt etwa {}, der Browser bietet {}. Gib Speicherplatz frei und versuche es erneut.", crate::fmt::bytes(e.needed), crate::fmt::bytes(e.available)), ""))?;

    if let Some((from, library)) = &installed {
        for index in 0..file_count {
            let Some(source) = plan.borrow().copy_source(index) else {
                continue;
            };
            let file = plan.borrow().file(index).clone();
            // A file that is gone, unreadable or damaged there is downloaded. A failed write
            // stops the install, as it does for a downloaded file.
            match good_bytes(from, &library.files[source].path, &file).await {
                Some(bytes) => {
                    store_file(&cache, &file, &bytes).await?;
                    plan.borrow_mut().mark_verified(index);
                }
                None => plan.borrow_mut().must_download(index),
            }
            say(Phase::Scanning);
        }
    }
    let download_started = diagnostics::now();
    let to_download = plan.borrow().remaining_bytes();

    say(Phase::Downloading);
    let first_failure: RefCell<Option<Failure>> = RefCell::new(None);
    let pending = RefCell::new(plan.borrow().download_order().into_iter());
    let worker = || async {
        loop {
            if first_failure.borrow().is_some() {
                return;
            }
            let Some(index) = pending.borrow_mut().next() else {
                return;
            };
            let file = plan.borrow().file(index).clone();
            let received: Rc<dyn Fn(u64)> = {
                let plan = Rc::clone(&plan);
                Rc::new(move |bytes: u64| plan.borrow_mut().mark_received(index, bytes))
            };
            match download_file(&cache, &file, received).await {
                Ok(()) => {
                    plan.borrow_mut().mark_verified(index);
                    say(Phase::Downloading);
                }
                Err(failure) => {
                    first_failure.borrow_mut().get_or_insert(failure);
                    return;
                }
            }
        }
    };
    let downloads = join_all((0..CONCURRENCY).map(|_| worker()));
    with_ticks(downloads, || say(Phase::Downloading)).await;
    if let Some(failure) = first_failure.into_inner() {
        return Err(failure);
    }

    let previous = store::active_library().await.map_err(storage_failure)?;
    let refreshed_manifest = if previous.is_some_and(|active| active.content_version == version) {
        Some(stage_manifest(&cache, &version, &manifest.0.bytes).await?)
    } else {
        save_manifest(&cache, &stored_manifest_path(&version), &manifest.0.bytes).await?;
        None
    };

    let verify_started = diagnostics::now();
    verify_installed(manifest, report).await?;
    let activate_started = diagnostics::now();

    say(Phase::Activating);
    let active = ActiveLibrary {
        content_version: version.clone(),
        schema_version: manifest.schema_version,
        entry_count: manifest.entry_count,
        total_bytes: manifest.total_bytes,
        activated_at: js::now_ms(),
        refreshed_manifest,
    };
    store::activate_library(&active)
        .await
        .map_err(storage_failure)?;

    let finished = diagnostics::now();
    diagnostics::record_install(InstallRecord {
        content_version: version.clone(),
        started_at,
        total_ms: finished - started,
        scan_ms: download_started - scan_started,
        download_ms: verify_started - download_started,
        verify_ms: activate_started - verify_started,
        activate_ms: finished - activate_started,
        files: u32::try_from(manifest.files.len()).unwrap_or(u32::MAX),
        resumed_files,
        bytes: manifest.total_bytes,
        // What the scan and the copies left to fetch.
        downloaded_bytes: to_download,
        persist_granted,
        standalone: crate::pwa::detect_standalone(),
    });

    // Only now is it safe to drop the previous library and any stale pending install.
    if lock.exclusive() {
        prune_caches(&active, None).await;
    }
    report(Phase::Done, plan.borrow().progress());
    Ok(active)
}

/// The active library, when it can give files to an install of `next`. `None` for a first
/// install, for a repeat of the active version and when its list of files cannot be read: the
/// install then downloads everything.
async fn installed_library(next: &str) -> Option<(Cache, ContentManifest)> {
    let version = store::active_library()
        .await
        .ok()
        .flatten()?
        .content_version;
    if version == next {
        return None;
    }
    let cache = content_cache::open_existing(&version)
        .await
        .ok()
        .flatten()?;
    let manifest = stored_manifest(&cache, &version).await.ok()?;
    Some((cache, manifest))
}

/// The bytes that an update to `next` downloads, for Settings.
pub async fn download_size(next: &ContentManifest) -> u64 {
    let installed = installed_library(&next.content_version).await;
    plan::download_bytes(next, installed.as_ref().map(|(_, library)| library))
}

/// The manifest that was stored with a version. Reuse needs only the original file inventory.
async fn stored_manifest(cache: &Cache, version: &str) -> Result<ContentManifest, String> {
    parse_manifest(&read_manifest_bytes(cache, &stored_manifest_path(version)).await?)
}

fn parse_manifest(bytes: &Uint8Array) -> Result<ContentManifest, String> {
    serde_json::from_slice(&bytes.to_vec())
        .map_err(|e| format!("the stored manifest is damaged: {e}"))
}

async fn read_manifest_bytes(cache: &Cache, path: &str) -> Result<Uint8Array, String> {
    content_cache::read(cache, path)
        .await?
        .ok_or_else(|| "the stored library manifest is missing".to_string())
}

fn refreshed_manifest_path(version: &str, hash: &str) -> String {
    format!("{version}/manifest-for-{hash}.json")
}

/// An evicted refresh can fall back to the original manifest for the same verified files.
pub(crate) async fn active_manifest_bytes(
    cache: &Cache,
    active: &ActiveLibrary,
) -> Result<Uint8Array, String> {
    if let Some(hash) = &active.refreshed_manifest
        && hash.len() == 64
        && hash.bytes().all(|byte| byte.is_ascii_hexdigit())
        && let Ok(bytes) = read_manifest_bytes(
            cache,
            &refreshed_manifest_path(&active.content_version, hash),
        )
        .await
        && js::sha256_hex(&bytes).await.as_ref() == Ok(hash)
    {
        return Ok(bytes);
    }
    read_manifest_bytes(cache, &stored_manifest_path(&active.content_version)).await
}

async fn save_manifest(cache: &Cache, path: &str, bytes: &[u8]) -> Result<(), Failure> {
    content_cache::put(cache, path, &Uint8Array::from(bytes))
        .await
        .map_err(storage_message)?;
    let saved = read_manifest_bytes(cache, path).await.map_err(unreadable)?;
    if saved.to_vec() != bytes {
        return Err(unreadable(
            "the saved English manifest did not match its downloaded bytes".into(),
        ));
    }
    Ok(())
}

async fn stage_manifest(cache: &Cache, version: &str, bytes: &[u8]) -> Result<String, Failure> {
    let hash = js::sha256_hex(&Uint8Array::from(bytes))
        .await
        .map_err(unreadable)?;
    save_manifest(cache, &refreshed_manifest_path(version, &hash), bytes).await?;
    Ok(hash)
}

/// Explicitly adopts current manifest bytes for the same installed files. A different inventory
/// belongs to the ordinary library installer. The working manifest stays selected until both
/// the staged response and the Reader have verified.
#[cfg(not(feature = "single-file"))]
pub(crate) async fn refresh_manifest(
    library: &crate::library::Library,
) -> Result<Option<crate::library::Library>, Failure> {
    let offered = fetch_manifest().await?;
    let current = library.manifest();
    if offered.content_version != current.content_version
        || offered.schema_version != current.schema_version
        || offered.entry_count != current.entry_count
        || offered.total_bytes != current.total_bytes
        || offered.files != current.files
    {
        return Err(Failure::new(
            FailureKind::Integrity,
            "The server offers a different English library. Use the library update controls.",
            "Der Server bietet eine andere englische Bibliothek an. Verwende die Schaltflächen zum Aktualisieren der Bibliothek.",
            "",
        ));
    }

    let _lock = js::hold_install_lock().await.ok_or_else(another_tab)?;
    let active = library.active();
    if store::active_library()
        .await
        .map_err(storage_failure)?
        .as_ref()
        != Some(active)
    {
        return Err(unreadable("another tab changed the English library".into()));
    }
    let cache = installed_cache(current).await?;
    let previous = active_manifest_bytes(&cache, active)
        .await
        .map_err(unreadable)?;
    if previous.to_vec() == offered.0.bytes {
        return Ok(None);
    }

    verify_installed(&offered, &|_, _| {}).await?;
    let hash = stage_manifest(&cache, &active.content_version, &offered.0.bytes).await?;
    let refreshed = ActiveLibrary {
        refreshed_manifest: Some(hash),
        ..active.clone()
    };
    let reader = crate::library::Library::load(&refreshed)
        .await
        .map_err(|error| unreadable(error.to_string()))?;
    if active_manifest_bytes(&cache, &refreshed)
        .await
        .map_err(unreadable)?
        .to_vec()
        != offered.0.bytes
    {
        return Err(unreadable(
            "the refreshed English manifest could not be read back".into(),
        ));
    }
    if !store::activate_refreshed_manifest(active, &refreshed)
        .await
        .map_err(storage_failure)?
    {
        return Err(unreadable("another tab changed the English library".into()));
    }
    Ok(Some(reader))
}

/// Runs `work` to its end and calls `tick` every [`PROGRESS_TICK_MS`] on the way.
async fn with_ticks<T>(work: impl Future<Output = T>, tick: impl Fn()) -> T {
    futures::pin_mut!(work);
    loop {
        let pause = js::sleep(PROGRESS_TICK_MS);
        futures::pin_mut!(pause);
        let turn = select(work, pause).await;
        match turn {
            Either::Left((done, _)) => return done,
            Either::Right(((), rest)) => {
                tick();
                work = rest;
            }
        }
    }
}

fn another_tab() -> Failure {
    Failure::plain(FailureKind::Busy, "")
}

/// What the cache already holds of `manifest`, by the names of its keys. Zero files when the cache
/// is missing. The install screen shows it before the reader resumes an interrupted download.
pub async fn kept_progress(manifest: &ContentManifest) -> Progress {
    let urls = match content_cache::open_existing(&manifest.content_version).await {
        Ok(Some(cache)) => content_cache::cached_paths(&cache)
            .await
            .unwrap_or_default(),
        _ => Vec::new(),
    };
    plan::kept_files(manifest, &urls)
}

/// How many library files the cache of `version` holds. Zero when the cache is missing. It
/// lists the cache's keys and reads no body, so a paused update can show its progress at once;
/// the installer re-verifies each file when it resumes.
pub async fn cached_file_count(version: &str) -> usize {
    let Ok(Some(cache)) = content_cache::open_existing(version).await else {
        return 0;
    };
    let stored = format!("/{}", stored_manifest_path(version));
    content_cache::cached_paths(&cache).await.map_or(0, |urls| {
        urls.iter().filter(|url| !url.ends_with(&stored)).count()
    })
}

/// Drops a partly downloaded version that is no longer offered: its cache and its marker.
/// The marker goes only if it names this version, so a newer download is never forgotten. Another
/// tab that is downloading keeps its files.
pub async fn discard_pending(version: &str) {
    // The caller may have paused before a different tab finished this version. Only
    // the records read under the exclusive install lock can authorize deletion.
    let Some(_lock) = js::hold_install_lock()
        .await
        .filter(|lock| lock.exclusive())
    else {
        return;
    };
    if let Ok(Some(pending)) = store::pending_install().await
        && pending.content_version == version
        && let Ok(active) = store::active_library().await
        && active.is_none_or(|library| library.content_version != version)
        && content_cache::delete(&content_cache::cache_name(version))
            .await
            .is_ok()
    {
        let _ = store::clear_pending_install().await;
    }
}

// The activation transaction can finish just before the tab closes. On the next launch
// retry that cleanup once per app version and activation, off the startup path.
fn cleanup_stamp(active: &ActiveLibrary) -> String {
    format!(
        "{}:{}:{}",
        env!("CARGO_PKG_VERSION"),
        active.content_version,
        active.activated_at
    )
}

pub(crate) async fn prune_leftovers() {
    let Ok(Some(active)) = store::active_library().await else {
        return;
    };
    let Ok(last) = store::get_meta::<String>(store::KEY_CACHE_CLEANUP).await else {
        return;
    };
    if last == Some(cleanup_stamp(&active)) {
        return;
    }
    let Some(_lock) = js::hold_install_lock()
        .await
        .filter(|lock| lock.exclusive())
    else {
        return;
    };
    // Another tab may have activated or paused a download since boot. If either record
    // cannot be read, keep everything.
    let Ok(Some(active)) = store::active_library().await else {
        return;
    };
    let Ok(pending) = store::pending_install().await else {
        return;
    };
    prune_caches(&active, pending.as_ref()).await;
}

/// Called under the install lock. A failed sweep leaves the stamp alone so a reload retries it.
async fn prune_caches(active: &ActiveLibrary, pending: Option<&PendingInstall>) {
    let keep = content_cache::cache_name(&active.content_version);
    let paused = pending.map(|p| content_cache::cache_name(&p.content_version));
    let Ok(names) = content_cache::list_names().await else {
        return;
    };
    for name in names {
        if name != keep
            && Some(&name) != paused.as_ref()
            && content_cache::delete(&name).await.is_err()
        {
            return;
        }
    }
    let _ = store::set_meta(store::KEY_CACHE_CLEANUP, &cleanup_stamp(active)).await;
}

/// Re-reads every manifest file from the Cache API and re-hashes it. Goes on after a damaged file,
/// so a repair can fetch all of them at once.
pub async fn damaged_files(
    manifest: &ContentManifest,
    report: Report<'_>,
) -> Result<Vec<DamagedFile>, Failure> {
    let cache = installed_cache(manifest).await?;
    let mut damaged = Vec::new();
    let mut bytes_done = 0u64;
    for (index, file) in manifest.files.iter().enumerate() {
        let problem = match content_cache::read(&cache, &file.path).await {
            Ok(Some(bytes)) => {
                let sha = js::sha256_hex(&bytes).await.map_err(unreadable)?;
                verify_file(file, u64::from(bytes.length()), &sha)
                    .err()
                    .map(|e| format!("{} failed verification: {e}.", file.path))
            }
            Ok(None) => Some(format!("{} is missing from storage.", file.path)),
            Err(e) => Some(format!("{} cannot be read: {e}.", file.path)),
        };
        if let Some(detail) = problem {
            damaged.push(DamagedFile { index, detail });
        }
        bytes_done += file.bytes;
        report(
            Phase::Verifying,
            Progress {
                files_done: index + 1,
                files_total: manifest.files.len(),
                bytes_done,
                bytes_total: manifest.total_bytes,
            },
        );
    }
    Ok(damaged)
}

/// The last step before an activation: every file must verify.
async fn verify_installed(manifest: &ContentManifest, report: Report<'_>) -> Result<(), Failure> {
    let damaged = damaged_files(manifest, report).await?;
    if damaged.is_empty() {
        Ok(())
    } else {
        Err(Failure::plain(
            FailureKind::Integrity,
            plan::damage_detail(&damaged),
        ))
    }
}

/// Downloads the `damaged` files of the installed library again. Each new file verifies before it
/// replaces the stored one and is read back after that; the other files and the record of the
/// active library stay as they are. The caller has asked the server first whether it still offers
/// this version: a library that was replaced there has no files to fetch.
pub async fn repair(
    manifest: &ContentManifest,
    damaged: &[DamagedFile],
    report: Report<'_>,
) -> Result<(), Failure> {
    let _lock = js::hold_install_lock().await.ok_or_else(another_tab)?;
    let cache = installed_cache(manifest).await?;
    let mut progress = Progress {
        files_total: damaged.len(),
        bytes_total: damaged
            .iter()
            .map(|each| manifest.files[each.index].bytes)
            .sum(),
        ..Progress::default()
    };
    report(Phase::Downloading, progress);
    for each in damaged {
        let file = &manifest.files[each.index];
        // A repair that stopped halfway has already replaced some of them.
        if !cached_file_is_good(&cache, file).await {
            let arrived = Rc::new(Cell::new(0u64));
            let received: Rc<dyn Fn(u64)> = {
                let arrived = Rc::clone(&arrived);
                Rc::new(move |bytes: u64| arrived.set(bytes))
            };
            let tick = || {
                let mut now = progress;
                now.bytes_done += arrived.get().min(file.bytes);
                report(Phase::Downloading, now);
            };
            with_ticks(download_file(&cache, file, received), tick).await?;
            if !cached_file_is_good(&cache, file).await {
                return Err(Failure::plain(
                    FailureKind::Storage,
                    format!("{} does not verify after it was stored.", file.path),
                ));
            }
        }
        progress.files_done += 1;
        progress.bytes_done += file.bytes;
        report(Phase::Downloading, progress);
    }
    Ok(())
}

/// The cache of a library that is installed. A cache that is gone has nothing to repair: the next
/// start finds it missing and offers the whole download.
async fn installed_cache(manifest: &ContentManifest) -> Result<Cache, Failure> {
    let version = &manifest.content_version;
    content_cache::open_existing(version)
        .await
        .map_err(unreadable)?
        .ok_or_else(|| {
            Failure::new(
                FailureKind::Storage,
                "The library’s files are gone from this device. Reload the page to continue.", "Die Bibliotheksdateien fehlen auf diesem Gerät. Lade die Seite neu, um fortzufahren.",
                format!("The cache for library {version} is missing."),
            )
        })
}

fn unreadable(detail: String) -> Failure {
    Failure::new(
        FailureKind::Storage,
        "This browser couldn’t read its stored library. Reload the page and try again.",
        "Dieser Browser konnte die gespeicherte Bibliothek nicht lesen. Lade die Seite neu und versuche es erneut.",
        detail,
    )
}

/// The boot check. Confirms that the active library's cache exists and holds every file of the
/// manifest stored with it, returning both the validated manifest and the open cache handle so
/// `Library::load` does not open the cache a second time (#795). Looks at presence only;
/// "Verify library" re-hashes.
pub async fn check_installed_with_cache(
    active: &ActiveLibrary,
) -> Result<(ContentManifest, Cache), String> {
    let version = &active.content_version;
    let cache = content_cache::open_existing(version)
        .await?
        .ok_or_else(|| format!("the cache for library {version} is gone"))?;
    let manifest = parse_manifest(&active_manifest_bytes(&cache, active).await?)?;
    validate_manifest(&manifest).map_err(|e| e.to_string())?;
    if manifest.content_version != *version || manifest.schema_version != active.schema_version {
        return Err("the stored manifest does not match the active library".into());
    }
    let present: std::collections::HashSet<String> = content_cache::cached_paths(&cache)
        .await?
        .into_iter()
        .collect();
    let base = web_sys::window()
        .and_then(|w| w.document())
        .and_then(|d| d.base_uri().ok().flatten());
    for file in &manifest.files {
        let rel = content_cache::url(&file.path);
        let found = match base
            .as_deref()
            .and_then(|b| web_sys::Url::new_with_base(&rel, b).ok())
        {
            Some(resolved) => present.contains(&resolved.href()),
            None => {
                let suffix = format!("/{rel}");
                present.iter().any(|url| url.ends_with(&suffix))
            }
        };
        if !found {
            return Err(format!("{} is missing", file.path));
        }
    }
    Ok((manifest, cache))
}

/// True when the cache already holds this file and its bytes verify. Never fails: any problem
/// means "download it again".
async fn cached_file_is_good(cache: &Cache, file: &ManifestFile) -> bool {
    good_bytes(cache, &file.path, file).await.is_some()
}

/// The bytes stored at `path`, when they are the ones that `file` describes.
async fn good_bytes(cache: &Cache, path: &str, file: &ManifestFile) -> Option<Uint8Array> {
    let bytes = content_cache::read(cache, path).await.ok().flatten()?;
    let sha = js::sha256_hex(&bytes).await.ok()?;
    verify_file(file, u64::from(bytes.length()), &sha).ok()?;
    Some(bytes)
}

async fn store_file(cache: &Cache, file: &ManifestFile, bytes: &Uint8Array) -> Result<(), Failure> {
    content_cache::put(cache, &file.path, bytes)
        .await
        .map_err(|e| storage_message(format!("{}: {e}", file.path)))
}

/// Fetches one file with retries, verifies it, and only then puts it in the cache.
async fn download_file(
    cache: &Cache,
    file: &ManifestFile,
    received: Rc<dyn Fn(u64)>,
) -> Result<(), Failure> {
    let mut last = Failure::plain(FailureKind::Network, "no attempt was made");
    for attempt in 1..=MAX_ATTEMPTS {
        match fetch_verified(file, Rc::clone(&received)).await {
            Ok(bytes) => return store_file(cache, file, &bytes).await,
            Err(failure) => last = failure,
        }
        if attempt < MAX_ATTEMPTS {
            js::sleep(backoff_ms(attempt)).await;
        }
    }
    last.detail = format!(
        "{}: {} (after {MAX_ATTEMPTS} attempts)",
        file.path, last.detail
    );
    Err(last)
}

async fn fetch_verified(
    file: &ManifestFile,
    received: Rc<dyn Fn(u64)>,
) -> Result<Uint8Array, Failure> {
    let bytes = content_cache::fetch_network(&file.path, received)
        .await
        .map_err(|e| {
            let kind = match e {
                FetchError::Network(_) => FailureKind::Network,
                FetchError::Status(_) => FailureKind::Server,
            };
            Failure::plain(kind, e.to_string())
        })?;
    let sha = js::sha256_hex(&bytes)
        .await
        .map_err(|e| Failure::plain(FailureKind::Storage, e))?;
    verify_file(file, u64::from(bytes.length()), &sha)
        .map_err(|e| Failure::plain(FailureKind::Integrity, e.to_string()))?;
    Ok(bytes)
}

fn storage_message(detail: String) -> Failure {
    let kind = if detail.contains("Quota") {
        FailureKind::Quota
    } else {
        FailureKind::Storage
    };
    Failure::plain(kind, detail)
}

fn storage_failure(error: store::StoreError) -> Failure {
    Failure::plain(FailureKind::Storage, error.to_string())
}
