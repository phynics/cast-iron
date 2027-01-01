//! The pure core of the installer: manifest validation, work scheduling, progress,
//! the quota check, and the verification rule. No web types, so it is tested natively.

use crate::ui_language::UiLanguage;
#[cfg(test)]
use cast_iron_schema::manifest_check::REQUIRED_FILES;
pub use cast_iron_schema::manifest_check::{PlanError, validate_manifest};
use cast_iron_schema::{ContentManifest, ManifestFile};
use std::fmt;

/// Files that download at once.
pub const CONCURRENCY: usize = 3;
/// Tries per file before the install fails.
pub const MAX_ATTEMPTS: u32 = 3;

/// How long a library request may go without a single byte before the installer gives up on it.
///
/// The decision is "no progress", not a total time, so a slow but moving download of the 20 MB
/// search index on a poor link is never cut off. A response that starts and then goes silent,
/// as in #768, is. Fifteen seconds is far above the gaps of a live connection, even a mobile one
/// that changes network, and short enough that three attempts end within about two minutes. The
/// watchdog checks once per window, so a stall is found after 15 to 30 seconds of silence.
pub const STALL_WINDOW_MS: u32 = 15_000;

/// Watches the number of progress events of one request, once per [`STALL_WINDOW_MS`].
#[derive(Debug, Default)]
pub struct StallWatch {
    seen: u64,
}

impl StallWatch {
    /// Call at the end of each window with the progress count so far. True when the request made
    /// no progress during the whole window.
    pub fn stalled(&mut self, count: u64) -> bool {
        let stalled = count == self.seen;
        self.seen = count;
        stalled
    }
}

/// Why downloaded bytes are not the bytes that the manifest promised.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VerifyError {
    Size { expected: u64, actual: u64 },
    Hash { expected: String, actual: String },
}

impl fmt::Display for VerifyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            VerifyError::Size { expected, actual } => {
                write!(f, "expected {expected} bytes, got {actual}")
            }
            VerifyError::Hash { expected, .. } => {
                write!(
                    f,
                    "checksum mismatch (expected {})",
                    &expected[..expected.len().min(12)]
                )
            }
        }
    }
}

/// The one rule behind every integrity check: byte count first, then SHA-256.
pub fn verify_file(
    file: &ManifestFile,
    actual_len: u64,
    actual_sha256: &str,
) -> Result<(), VerifyError> {
    if actual_len != file.bytes {
        return Err(VerifyError::Size {
            expected: file.bytes,
            actual: actual_len,
        });
    }
    if !actual_sha256.eq_ignore_ascii_case(&file.sha256) {
        return Err(VerifyError::Hash {
            expected: file.sha256.clone(),
            actual: actual_sha256.to_string(),
        });
    }
    Ok(())
}

/// Milliseconds to wait after failed attempt number `attempt` (1-based).
pub fn backoff_ms(attempt: u32) -> u32 {
    match attempt {
        0 | 1 => 500,
        2 => 1500,
        n => 1500 * (n - 1),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Progress {
    pub files_done: usize,
    pub files_total: usize,
    pub bytes_done: u64,
    pub bytes_total: u64,
}

impl Progress {
    /// Whole percent of bytes, 0 to 100.
    pub fn percent(&self) -> u8 {
        if self.bytes_total == 0 {
            return if self.files_done >= self.files_total {
                100
            } else {
                0
            };
        }
        ((self.bytes_done.min(self.bytes_total) as u128 * 100) / self.bytes_total as u128) as u8
    }

    /// One line for a status region, such as `3 of 24 files, 3.1 MB of 11.2 MB (28%)`.
    pub fn summary(&self, language: UiLanguage) -> String {
        if language == UiLanguage::German {
            return format!(
                "{} von {} Dateien, {} von {} ({} %)",
                self.files_done,
                self.files_total,
                crate::fmt::bytes(self.bytes_done),
                crate::fmt::bytes(self.bytes_total),
                self.percent()
            );
        }
        format!(
            "{} of {} files, {} of {} ({}%)",
            self.files_done,
            self.files_total,
            crate::fmt::bytes(self.bytes_done),
            crate::fmt::bytes(self.bytes_total),
            self.percent()
        )
    }
}

/// The files of `manifest` that a cache already holds, from the addresses of its keys. It proves
/// nothing about their bytes: the installer checks each file before it uses one.
pub fn kept_files(manifest: &ContentManifest, urls: &[String]) -> Progress {
    let start = format!("/content/{}/", manifest.content_version);
    let kept: std::collections::HashSet<&str> = urls
        .iter()
        .filter_map(|url| url.find(&start).map(|at| &url[at + "/content/".len()..]))
        .collect();
    let mut progress = Progress {
        files_total: manifest.files.len(),
        bytes_total: manifest.total_bytes,
        ..Progress::default()
    };
    for file in &manifest.files {
        if kept.contains(file.path.as_str()) {
            progress.files_done += 1;
            progress.bytes_done += file.bytes;
        }
    }
    progress
}

/// A stored library file that is gone, cannot be read, or fails its check.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DamagedFile {
    /// Its row in `manifest.files`.
    pub index: usize,
    /// The path and what is wrong with the file, for a bug report.
    pub detail: String,
}

/// The most damaged files that a bug report names one by one.
const NAMED_FILES: usize = 5;

/// The technical lines of the damaged files, for a bug report. A long list is cut.
pub fn damage_detail(damaged: &[DamagedFile]) -> String {
    let mut text = String::new();
    for file in damaged.iter().take(NAMED_FILES) {
        if !text.is_empty() {
            text.push(' ');
        }
        text.push_str(&file.detail);
    }
    if damaged.len() > NAMED_FILES {
        text.push_str(&format!(" And {} more files.", damaged.len() - NAMED_FILES));
    }
    text
}

/// For each file of `next`, the row of the `installed` library that holds the same bytes by its
/// SHA-256 and size. An update copies that file instead of downloading it. The paths differ,
/// because each starts with the version of its library.
pub fn installed_sources(
    next: &ContentManifest,
    installed: &ContentManifest,
) -> Vec<Option<usize>> {
    next.files
        .iter()
        .map(|file| {
            installed
                .files
                .iter()
                .position(|old| old.sha256 == file.sha256 && old.bytes == file.bytes)
        })
        .collect()
}

/// The bytes that an install of `next` downloads: the whole library, without the files that the
/// installed one already holds. A file that is damaged there is downloaded on top of this.
pub fn download_bytes(next: &ContentManifest, installed: Option<&ContentManifest>) -> u64 {
    let Some(installed) = installed else {
        return next.total_bytes;
    };
    next.files
        .iter()
        .zip(installed_sources(next, installed))
        .filter(|(_, source)| source.is_none())
        .map(|(file, _)| file.bytes)
        .sum()
}

/// Work scheduling over a validated manifest. Index `i` identifies `manifest.files[i]`.
#[derive(Debug, Clone)]
pub struct InstallPlan {
    manifest: ContentManifest,
    verified: Vec<bool>,
    /// Bytes that the current attempt for each file has received. They move the progress bar and
    /// prove nothing: only `verified` counts a file as done.
    received: Vec<u64>,
    /// The row of the installed library that each file is copied from. Such a file is not part of
    /// the download, so the progress leaves it out.
    installed: Vec<Option<usize>>,
}

impl InstallPlan {
    pub fn new(manifest: ContentManifest) -> Result<Self, PlanError> {
        validate_manifest(&manifest)?;
        let n = manifest.files.len();
        Ok(Self {
            manifest,
            verified: vec![false; n],
            received: vec![0; n],
            installed: vec![None; n],
        })
    }

    pub fn file(&self, index: usize) -> &ManifestFile {
        &self.manifest.files[index]
    }

    pub fn file_count(&self) -> usize {
        self.manifest.files.len()
    }

    /// Takes the files that the installed library holds out of the download.
    pub fn reuse(&mut self, installed: &ContentManifest) {
        self.installed = installed_sources(&self.manifest, installed);
    }

    /// The row of the installed library to copy a file from, when the file is not verified yet.
    pub fn copy_source(&self, index: usize) -> Option<usize> {
        self.installed[index].filter(|_| !self.verified[index])
    }

    /// The installed copy of a file is gone or damaged, so the file is downloaded.
    pub fn must_download(&mut self, index: usize) {
        self.installed[index] = None;
    }

    /// Records a file that is in the cache and verified, including one found there on resume.
    pub fn mark_verified(&mut self, index: usize) {
        self.verified[index] = true;
    }

    /// Records how many bytes of a file have arrived. A new attempt starts again from zero.
    pub fn mark_received(&mut self, index: usize, bytes: u64) {
        self.received[index] = bytes;
    }

    /// Build the shared queue once, after resume and reuse have verified their files.
    /// Start the largest transfer first. Interleave the smaller and larger halves in
    /// ascending order so that small files are spread out and the later workers have
    /// more bytes to take on when the largest transfer releases its worker (#1285).
    pub fn download_order(&self) -> Vec<usize> {
        let mut pending: Vec<_> = (0..self.file_count())
            .filter(|&i| !self.verified[i])
            .collect();
        cast_iron_sort::sort_by_key(&mut pending, |&i| self.file(i).bytes);
        let mut order = Vec::with_capacity(pending.len());
        if let Some(largest) = pending.pop() {
            order.push(largest);
            let (small, large) = pending.split_at(pending.len().div_ceil(2));
            for (i, &file) in small.iter().enumerate() {
                order.push(file);
                if let Some(&other) = large.get(i) {
                    order.push(other);
                }
            }
        }
        order
    }

    #[cfg(test)]
    pub fn is_complete(&self) -> bool {
        self.verified.iter().all(|&done| done)
    }

    pub fn remaining_bytes(&self) -> u64 {
        self.manifest
            .files
            .iter()
            .zip(&self.verified)
            .filter(|(_, done)| !**done)
            .map(|(file, _)| file.bytes)
            .sum()
    }

    /// Of the files to download: those that are verified, and the bytes that are verified or have
    /// arrived. The bytes go up while one large file downloads. A file that is copied from the
    /// installed library is not counted.
    pub fn progress(&self) -> Progress {
        let mut progress = Progress::default();
        for (index, file) in self.manifest.files.iter().enumerate() {
            if self.installed[index].is_some() {
                continue;
            }
            progress.files_total += 1;
            progress.bytes_total += file.bytes;
            if self.verified[index] {
                progress.files_done += 1;
                progress.bytes_done += file.bytes;
            } else {
                progress.bytes_done += self.received[index].min(file.bytes);
            }
        }
        progress
    }
}

/// The browser could not promise room for the download.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct QuotaShortfall {
    pub needed: u64,
    pub available: u64,
}

impl fmt::Display for QuotaShortfall {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "Not enough storage: the library needs about {} more, and the browser offers {}. Free some space and retry.",
            crate::fmt::bytes(self.needed),
            crate::fmt::bytes(self.available)
        )
    }
}

/// Compares the bytes still to download, plus 5% headroom, with the free quota.
/// Unknown usage or quota (some browsers hide them) passes: the write itself would then fail loudly.
pub fn check_space(
    needed: u64,
    usage: Option<f64>,
    quota: Option<f64>,
) -> Result<(), QuotaShortfall> {
    let (Some(usage), Some(quota)) = (usage, quota) else {
        return Ok(());
    };
    if quota <= 0.0 {
        return Ok(());
    }
    let available = (quota - usage).max(0.0) as u64;
    if needed + needed / 20 > available {
        Err(QuotaShortfall { needed, available })
    } else {
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FailureKind {
    /// The manifest or a file could not be fetched: no answer, or the answer stopped.
    Network,
    /// The server answered with an error status.
    Server,
    /// The manifest is for another content format.
    Schema,
    Quota,
    /// A file did not match its size or checksum, or the manifest is not valid.
    Integrity,
    /// The Cache API or IndexedDB refused a write or read.
    Storage,
    /// Another tab holds the install lock.
    Busy,
}

/// Why an install stopped: a plain sentence for the reader, and the technical text (a path, a
/// checksum, the browser's own words) for a bug report. `detail` is empty when there is none.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Failure {
    pub kind: FailureKind,
    pub message: String,
    german: String,
    pub detail: String,
}

impl Failure {
    /// A failure with a message of its own.
    pub fn new(
        kind: FailureKind,
        message: impl Into<String>,
        german: impl Into<String>,
        detail: impl Into<String>,
    ) -> Self {
        Self {
            kind,
            message: message.into(),
            german: german.into(),
            detail: detail.into(),
        }
    }

    pub fn message(&self, language: UiLanguage) -> &str {
        language.text(&self.message, &self.german)
    }

    /// A failure with the usual sentence of its kind.
    pub fn plain(kind: FailureKind, detail: impl Into<String>) -> Self {
        let (english, german) = match kind {
            FailureKind::Network => (
                "The download stopped. Check your connection and try again.",
                "Der Download wurde unterbrochen. Prüfe deine Verbindung und versuche es erneut.",
            ),
            FailureKind::Server => (
                "The server can’t send the library right now. Try again later.",
                "Der Server kann die Bibliothek gerade nicht bereitstellen. Versuche es später erneut.",
            ),
            FailureKind::Schema => (
                "This library needs a newer version of the app. Reload the app, then try again.",
                "Diese Bibliothek benötigt eine neuere App-Version. Lade die App neu und versuche es erneut.",
            ),
            FailureKind::Quota => (
                "This device has no space left for the library. Free some space and try again.",
                "Auf diesem Gerät ist kein Speicherplatz für die Bibliothek frei. Gib Speicherplatz frei und versuche es erneut.",
            ),
            FailureKind::Integrity => (
                "Part of the library is damaged. Try again.",
                "Ein Teil der Bibliothek ist beschädigt. Versuche es erneut.",
            ),
            FailureKind::Storage => (
                "This browser couldn’t save the library on this device. Try again.",
                "Dieser Browser konnte die Bibliothek nicht auf diesem Gerät speichern. Versuche es erneut.",
            ),
            FailureKind::Busy => (
                "A download of the library is still running. Keep Cast Iron open until it finishes.",
                "Die Bibliothek wird noch heruntergeladen. Lass Cast Iron geöffnet, bis der Download abgeschlossen ist.",
            ),
        };
        Self::new(kind, english, german, detail)
    }

    /// Whether the files that arrived before this failure stay for the next try, which is worth
    /// saying only when the files themselves were the problem.
    pub fn keeps_files(&self) -> bool {
        matches!(
            self.kind,
            FailureKind::Network | FailureKind::Server | FailureKind::Integrity
        )
    }
}

impl From<PlanError> for Failure {
    fn from(error: PlanError) -> Self {
        let detail = error.to_string();
        match error {
            PlanError::SchemaMismatch { found, expected } if found > expected => {
                Failure::plain(FailureKind::Schema, detail)
            }
            PlanError::SchemaMismatch { .. } => Failure::new(
                FailureKind::Schema,
                "The library on the server is too old for this version of the app. Try again later.",
                "Die Bibliothek auf dem Server ist zu alt für diese App-Version. Versuche es später erneut.",
                detail,
            ),
            _ => Failure::new(
                FailureKind::Integrity,
                DAMAGED_LIST,
                DAMAGED_LIST_DE,
                detail,
            ),
        }
    }
}

/// The manifest is the library's list of files, and the only word for it in the interface.
pub const DAMAGED_LIST: &str = "The library’s list of files is damaged. Try again later.";

pub const DAMAGED_LIST_DE: &str =
    "Die Dateiliste der Bibliothek ist beschädigt. Versuche es später erneut.";

/// What Settings says when a check for a newer library fails. Only a missing answer is about the
/// reader's connection.
pub fn update_check_message(kind: FailureKind, language: UiLanguage) -> &'static str {
    match kind {
        FailureKind::Schema => {
            language.text("This library needs a different app version. Check for an app update.", "Diese Bibliothek benötigt eine andere App-Version. Prüfe, ob ein App-Update verfügbar ist.")
        }
        FailureKind::Integrity => {
            language.text("Couldn’t check the library. Its list of files is damaged on the server. Try again later.", "Die Bibliothek konnte nicht geprüft werden. Ihre Dateiliste auf dem Server ist beschädigt. Versuche es später erneut.")
        }
        FailureKind::Server => {
            language.text("Couldn’t check the library. The server has a problem. Try again later.", "Die Bibliothek konnte wegen eines Serverproblems nicht geprüft werden. Versuche es später erneut.")
        }
        _ => language.text("Couldn’t check the library. Check your connection and try again.", "Die Bibliothek konnte nicht geprüft werden. Prüfe deine Verbindung und versuche es erneut."),
    }
}

/// Where the installer is. The UI renders it; the driver moves it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Phase {
    /// Fetching `content/manifest.json`.
    Checking,
    /// The manifest is valid and the user has not chosen to download yet.
    Offer,
    /// Looking at what the cache already holds.
    Scanning,
    Downloading,
    /// The final pass that re-reads and re-hashes every file.
    Verifying,
    Activating,
    Done,
    Failed(Failure),
}

impl Phase {
    pub fn is_busy(&self) -> bool {
        matches!(
            self,
            Phase::Checking
                | Phase::Scanning
                | Phase::Downloading
                | Phase::Verifying
                | Phase::Activating
        )
    }

    pub fn label(&self, language: UiLanguage) -> &'static str {
        match self {
            Phase::Checking => language.text("Checking the library", "Bibliothek wird geprüft"),
            Phase::Offer => language.text("Ready to download", "Bereit zum Download"),
            Phase::Scanning => language.text(
                "Checking what is already stored",
                "Gespeicherte Dateien werden geprüft",
            ),
            Phase::Downloading => language.text("Downloading", "Download läuft"),
            Phase::Verifying => language.text("Verifying every file", "Dateien werden geprüft"),
            Phase::Activating => language.text("Activating", "Bibliothek wird aktiviert"),
            Phase::Done => language.text(
                "The library is installed.",
                "Die Bibliothek ist installiert.",
            ),
            Phase::Failed(_) => language.text("Installation stopped", "Installation abgebrochen"),
        }
    }
}

/// What the browser offers of what an install needs. `js::browser_features` reads it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BrowserFeatures {
    /// HTTPS or `localhost`. A browser gives the next three only to such an address.
    pub secure_context: bool,
    pub cache: bool,
    pub service_worker: bool,
    pub crypto_subtle: bool,
    pub indexed_db: bool,
}

pub const INSECURE_ADDRESS: &str = "This address is not secure, so your browser cannot save the library. Open Cast Iron over HTTPS, or on localhost.";
pub const MISSING_FEATURE: &str = "This browser cannot save the library for offline use. Open Cast Iron in a current browser, outside a private window.";

/// Why the library cannot be installed here, in the words the install screen shows. `None` when
/// it can. The address comes first: an insecure one takes features away from a current browser.
pub fn install_blocker(features: BrowserFeatures, language: UiLanguage) -> Option<&'static str> {
    let BrowserFeatures {
        secure_context,
        cache,
        service_worker,
        crypto_subtle,
        indexed_db,
    } = features;
    if !secure_context {
        Some(language.text(INSECURE_ADDRESS, "Diese Adresse ist unsicher. Deshalb kann dein Browser die Bibliothek nicht speichern. Öffne Cast Iron über HTTPS oder auf localhost."))
    } else if !(cache && service_worker && crypto_subtle && indexed_db) {
        Some(language.text(MISSING_FEATURE, "Dieser Browser kann die Bibliothek nicht für die Offline-Nutzung speichern. Öffne Cast Iron in einem aktuellen Browser außerhalb eines privaten Fensters."))
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cast_iron_schema::SCHEMA_VERSION;

    fn file(version: &str, name: &str, bytes: u64) -> ManifestFile {
        ManifestFile {
            path: format!("{version}/{name}"),
            sha256: "ab".repeat(32),
            bytes,
            gzip: None,
        }
    }

    fn manifest() -> ContentManifest {
        let v = "v0123456789abcdef";
        let mut files: Vec<ManifestFile> = REQUIRED_FILES.iter().map(|n| file(v, n, 100)).collect();
        files.push(file(v, "entries/spell-000.json", 600));
        ContentManifest {
            schema_version: SCHEMA_VERSION,
            content_version: v.into(),
            total_bytes: 1000,
            files,
            entry_count: 7,
            datasets: vec![],
            corpus_tag: None,
            corpus_date: None,
            releases: vec![],
        }
    }

    #[test]
    fn a_request_that_keeps_receiving_bytes_never_stalls() {
        let mut watch = StallWatch::default();
        for count in 1..=50 {
            assert!(!watch.stalled(count), "window {count}");
        }
    }

    #[test]
    fn a_request_with_no_bytes_for_a_whole_window_stalls() {
        let mut watch = StallWatch::default();
        // The response started and sent two chunks, then went silent.
        assert!(!watch.stalled(3));
        assert!(watch.stalled(3));
    }

    #[test]
    fn a_request_that_never_answers_stalls_in_the_first_window() {
        assert!(StallWatch::default().stalled(0));
    }

    #[test]
    fn one_late_chunk_resets_the_watch() {
        let mut watch = StallWatch::default();
        assert!(!watch.stalled(2));
        assert!(!watch.stalled(3));
        assert!(watch.stalled(3));
    }

    #[test]
    fn a_good_manifest_validates() {
        assert_eq!(validate_manifest(&manifest()), Ok(()));
    }

    #[test]
    fn schema_one_to_four_libraries_remain_readable_during_the_upgrade() {
        let mut old = manifest();
        let current = old.files[0].path.clone();
        old.files[0].path = current.replace("catalog.bin", "catalog.json");
        for version in [1, 2, 3, 4] {
            old.schema_version = version;
            assert_eq!(validate_manifest(&old), Ok(()), "schema {version}");
        }
        old.files[0].path = current;
        old.schema_version = SCHEMA_VERSION;
        assert_eq!(validate_manifest(&old), Ok(()));
    }

    #[test]
    fn a_schema_three_library_opens_and_offers_an_update_rather_than_crashing() {
        // The active library a reader already installed stays usable; the update check compares
        // the published content version and offers the current-schema library.
        let mut active = manifest();
        active.schema_version = 3;
        active.files[0].path = active.files[0].path.replace("catalog.bin", "catalog.json");
        active.content_version = "v0000000000000003".into();
        for file in &mut active.files {
            file.path = file
                .path
                .replacen("v0123456789abcdef", &active.content_version, 1);
        }
        assert_eq!(validate_manifest(&active), Ok(()));
        assert!(active.schema_version < SCHEMA_VERSION);

        let mut published = active.clone();
        published.schema_version = SCHEMA_VERSION;
        published.files[0].path = published.files[0]
            .path
            .replace("catalog.json", "catalog.bin");
        published.content_version = "v0000000000000004".into();
        for file in &mut published.files {
            file.path = file
                .path
                .replacen(&active.content_version, &published.content_version, 1);
        }
        assert_eq!(validate_manifest(&published), Ok(()));
        assert_ne!(active.content_version, published.content_version);
    }

    #[test]
    fn other_schema_versions_are_rejected_with_a_message() {
        let mut m = manifest();
        m.schema_version = SCHEMA_VERSION + 1;
        let error = validate_manifest(&m).unwrap_err();
        assert!(matches!(error, PlanError::SchemaMismatch { .. }));
        assert!(error.to_string().contains("Reload the app"), "{error}");
        m.schema_version = 0;
        assert!(
            validate_manifest(&m)
                .unwrap_err()
                .to_string()
                .contains("older")
        );
        assert_eq!(
            Failure::from(validate_manifest(&m).unwrap_err()).kind,
            FailureKind::Schema
        );
    }

    #[test]
    fn unsafe_paths_hashes_and_versions_are_rejected() {
        let v = "v0123456789abcdef";
        for path in [
            format!("{v}/../x"),
            format!("{v}//x"),
            format!("{v}/a b"),
            "other/catalog.json".to_string(),
            format!("{v}/"),
            v.to_string(),
            format!("/{v}/x"),
            format!("{v}/a\\b"),
        ] {
            let mut m = manifest();
            m.files[0].path = path.clone();
            assert!(
                matches!(validate_manifest(&m), Err(PlanError::BadPath(_))),
                "{path}"
            );
        }
        let mut m = manifest();
        m.files[0].sha256 = "AB".repeat(32);
        assert!(matches!(validate_manifest(&m), Err(PlanError::BadHash(_))));
        let mut m = manifest();
        m.content_version = "../evil".into();
        assert!(matches!(
            validate_manifest(&m),
            Err(PlanError::BadVersion(_))
        ));
    }

    #[test]
    fn duplicates_missing_files_and_wrong_totals_are_rejected() {
        let mut m = manifest();
        m.files.push(m.files[0].clone());
        m.total_bytes += 100;
        assert!(matches!(
            validate_manifest(&m),
            Err(PlanError::DuplicatePath(_))
        ));
        let mut m = manifest();
        m.files.remove(3);
        m.total_bytes -= 100;
        assert!(matches!(validate_manifest(&m), Err(PlanError::Missing(_))));
        let mut m = manifest();
        m.total_bytes = 5;
        assert!(matches!(
            validate_manifest(&m),
            Err(PlanError::TotalMismatch { .. })
        ));
    }

    #[test]
    fn verification_checks_size_before_hash() {
        let f = file("v1", "x", 10);
        assert_eq!(verify_file(&f, 10, &"ab".repeat(32)), Ok(()));
        assert_eq!(verify_file(&f, 10, &"AB".repeat(32)), Ok(()));
        assert!(matches!(
            verify_file(&f, 9, &"ab".repeat(32)),
            Err(VerifyError::Size {
                expected: 10,
                actual: 9
            })
        ));
        assert!(matches!(
            verify_file(&f, 10, &"cd".repeat(32)),
            Err(VerifyError::Hash { .. })
        ));
    }

    #[test]
    fn backoff_grows() {
        assert!(backoff_ms(1) < backoff_ms(2));
        assert!(backoff_ms(2) < backoff_ms(3));
    }

    #[test]
    fn downloads_start_with_the_largest_then_alternate_size_halves() {
        let mut m = manifest();
        for (row, bytes) in m.files.iter_mut().zip([200, 50, 400, 100, 250]) {
            row.bytes = bytes;
        }
        let mut plan = InstallPlan::new(m).unwrap();
        assert_eq!(plan.download_order(), [2, 1, 0, 3, 4]);
        // Split only the missing files, even when the largest is already cached.
        plan.mark_verified(2);
        assert_eq!(plan.download_order(), [4, 1, 0, 3]);
        plan.mark_verified(1);
        plan.mark_verified(4);
        assert_eq!(plan.download_order(), [0, 3]);
        plan.mark_verified(0);
        assert_eq!(plan.download_order(), [3]);
        plan.mark_verified(3);
        assert!(plan.download_order().is_empty());
    }

    #[test]
    fn plan_hands_out_each_unverified_file_once_and_resumes() {
        let mut plan = InstallPlan::new(manifest()).unwrap();
        assert_eq!(plan.progress().percent(), 0);
        plan.mark_verified(0);
        plan.mark_verified(4);
        let claimed = plan.download_order();
        assert_eq!(claimed, vec![3, 1, 2]);
        assert!(!plan.is_complete());
        assert_eq!(plan.remaining_bytes(), 300);
        for i in claimed {
            plan.mark_verified(i);
        }
        assert!(plan.is_complete());
        let p = plan.progress();
        assert_eq!(
            (p.files_done, p.files_total, p.bytes_done, p.percent()),
            (5, 5, 1000, 100)
        );
    }

    /// The next version of `manifest()`: the same files under other paths, with the last one
    /// changed. The first two rows swap their hashes, so a match is by hash and not by place.
    fn next_and_installed() -> (ContentManifest, ContentManifest) {
        let mut installed = manifest();
        for (index, file) in installed.files.iter_mut().enumerate() {
            file.sha256 = format!("{index:02}").repeat(32);
        }
        let mut next = installed.clone();
        next.content_version = "vfedcba9876543210".into();
        for file in &mut next.files {
            file.path = file
                .path
                .replacen(&installed.content_version, &next.content_version, 1);
        }
        let first = next.files[0].sha256.clone();
        next.files[0].sha256 = next.files[1].sha256.clone();
        next.files[1].sha256 = first;
        next.files[4].sha256 = "ff".repeat(32);
        (next, installed)
    }

    #[test]
    fn an_update_copies_the_files_with_the_same_hash_and_size() {
        let (mut next, installed) = next_and_installed();
        assert_eq!(
            installed_sources(&next, &installed),
            vec![Some(1), Some(0), Some(2), Some(3), None]
        );
        assert_eq!(download_bytes(&next, Some(&installed)), 600);
        assert_eq!(download_bytes(&next, None), 1000);
        // The same hash with another size is another file.
        next.files[2].bytes = 99;
        assert_eq!(installed_sources(&next, &installed)[2], None);
    }

    #[test]
    fn the_progress_counts_only_what_is_downloaded() {
        let (next, installed) = next_and_installed();
        let mut plan = InstallPlan::new(next).unwrap();
        plan.reuse(&installed);
        let p = plan.progress();
        assert_eq!((p.files_total, p.bytes_total), (1, 600));
        // The space check still needs room for every file that the new cache does not hold.
        assert_eq!(plan.remaining_bytes(), 1000);
        assert_eq!(plan.copy_source(0), Some(1));
        plan.mark_verified(0);
        assert_eq!(plan.copy_source(0), None);
        assert_eq!(plan.progress().files_done, 0);
        // A damaged installed file joins the download.
        plan.must_download(1);
        let p = plan.progress();
        assert_eq!(
            (p.files_done, p.files_total, p.bytes_done, p.bytes_total),
            (0, 2, 0, 700)
        );
    }

    #[test]
    fn a_large_file_moves_the_bytes_before_it_is_verified() {
        let mut plan = InstallPlan::new(manifest()).unwrap();
        plan.mark_verified(0);
        plan.mark_received(4, 450);
        let p = plan.progress();
        assert_eq!((p.files_done, p.bytes_done, p.percent()), (1, 550, 55));
        // What is left to fetch, and with it the space check, counts verified files only.
        assert_eq!(plan.remaining_bytes(), 900);
        // A second attempt starts again, and an answer that is too long never overstates.
        plan.mark_received(4, 0);
        assert_eq!(plan.progress().bytes_done, 100);
        plan.mark_received(4, 5_000);
        assert_eq!(plan.progress().bytes_done, 700);
        // A verified file counts once.
        plan.mark_verified(4);
        assert_eq!(plan.progress().bytes_done, 700);
        assert!(!plan.is_complete());
    }

    #[test]
    fn kept_files_are_the_rows_that_the_cache_names() {
        let m = manifest();
        let url = |path: &str| format!("https://example.org/cast-iron/content/{path}");
        let mut urls: Vec<String> = m.files[..2].iter().map(|f| url(&f.path)).collect();
        urls.push(url(&m.files[4].path));
        // The stored manifest and a file of another version are no rows of this library.
        urls.push(url("v0123456789abcdef/manifest.json"));
        urls.push(url("v9/entries/spell-000.json"));
        let kept = kept_files(&m, &urls);
        assert_eq!(
            (
                kept.files_done,
                kept.files_total,
                kept.bytes_done,
                kept.bytes_total
            ),
            (3, 5, 800, 1000)
        );
        assert_eq!(kept_files(&m, &[]).files_done, 0);
    }

    #[test]
    fn a_bug_report_names_the_first_damaged_files_and_counts_the_rest() {
        let damaged = |n: usize| -> Vec<DamagedFile> {
            (0..n)
                .map(|index| DamagedFile {
                    index,
                    detail: format!("file-{index} is missing."),
                })
                .collect()
        };
        assert_eq!(damage_detail(&damaged(1)), "file-0 is missing.");
        assert_eq!(
            damage_detail(&damaged(2)),
            "file-0 is missing. file-1 is missing."
        );
        let long = damage_detail(&damaged(8));
        assert!(long.contains("file-4 is missing."), "{long}");
        assert!(!long.contains("file-5"), "{long}");
        assert!(long.ends_with("And 3 more files."), "{long}");
    }

    #[test]
    fn a_failure_keeps_the_technical_text_out_of_its_sentence() {
        for kind in [
            FailureKind::Network,
            FailureKind::Server,
            FailureKind::Schema,
            FailureKind::Quota,
            FailureKind::Integrity,
            FailureKind::Storage,
            FailureKind::Busy,
        ] {
            let failure = Failure::plain(kind, "v1/x: checksum mismatch");
            assert!(!failure.message.contains("checksum"), "{}", failure.message);
            assert_eq!(failure.detail, "v1/x: checksum mismatch");
        }
        let mut m = manifest();
        m.total_bytes = 5;
        let failure = Failure::from(validate_manifest(&m).unwrap_err());
        assert_eq!(failure.kind, FailureKind::Integrity);
        assert_eq!(failure.message, DAMAGED_LIST);
        assert!(failure.detail.contains("5 bytes"), "{}", failure.detail);
        m.schema_version = SCHEMA_VERSION + 1;
        let failure = Failure::from(validate_manifest(&m).unwrap_err());
        assert!(failure.message.contains("Reload the app"));
    }

    #[test]
    fn only_a_missing_answer_blames_the_connection() {
        assert!(
            update_check_message(FailureKind::Network, UiLanguage::English).contains("connection")
        );
        for kind in [
            FailureKind::Server,
            FailureKind::Integrity,
            FailureKind::Schema,
        ] {
            assert!(!update_check_message(kind, UiLanguage::English).contains("connection"));
        }
        assert!(
            update_check_message(FailureKind::Server, UiLanguage::English)
                .contains("The server has a problem")
        );
        assert!(
            update_check_message(FailureKind::Integrity, UiLanguage::English)
                .contains("list of files is damaged")
        );
    }

    #[test]
    fn progress_has_a_one_line_summary() {
        let p = Progress {
            files_done: 3,
            files_total: 24,
            bytes_done: 1024 * 1024,
            bytes_total: 4 * 1024 * 1024,
        };
        assert_eq!(
            p.summary(UiLanguage::English),
            "3 of 24 files, 1.0 MB of 4.0 MB (25%)"
        );
    }

    #[test]
    fn progress_percent_is_bounded() {
        let p = Progress {
            files_done: 1,
            files_total: 2,
            bytes_done: 250,
            bytes_total: 1000,
        };
        assert_eq!(p.percent(), 25);
        let p = Progress {
            files_done: 0,
            files_total: 0,
            bytes_done: 0,
            bytes_total: 0,
        };
        assert_eq!(p.percent(), 100);
        let p = Progress {
            files_done: 0,
            files_total: 1,
            bytes_done: 5000,
            bytes_total: 1000,
        };
        assert_eq!(p.percent(), 100);
    }

    #[test]
    fn quota_check_leaves_headroom_and_tolerates_unknowns() {
        assert!(check_space(100, Some(0.0), Some(1000.0)).is_ok());
        assert!(check_space(100, Some(950.0), Some(1000.0)).is_err());
        assert!(check_space(100, Some(895.0), Some(1000.0)).is_ok()); // 105 free fits 100 + 5%
        assert!(check_space(100, Some(896.0), Some(1000.0)).is_err());
        assert!(check_space(100, None, Some(10.0)).is_ok());
        assert!(check_space(100, Some(5.0), None).is_ok());
        let error = check_space(5_000_000, Some(0.0), Some(1_000_000.0)).unwrap_err();
        assert!(error.to_string().contains("Not enough storage"));
    }

    #[test]
    fn phases_report_busy() {
        assert!(Phase::Downloading.is_busy());
        assert!(!Phase::Offer.is_busy());
        assert!(!Phase::Failed(Failure::plain(FailureKind::Network, "x")).is_busy());
    }

    #[test]
    fn an_install_needs_a_secure_address_and_every_feature() {
        let all = BrowserFeatures {
            secure_context: true,
            cache: true,
            service_worker: true,
            crypto_subtle: true,
            indexed_db: true,
        };
        assert_eq!(install_blocker(all, UiLanguage::English), None);
        for missing in [
            BrowserFeatures {
                cache: false,
                ..all
            },
            BrowserFeatures {
                service_worker: false,
                ..all
            },
            BrowserFeatures {
                crypto_subtle: false,
                ..all
            },
            BrowserFeatures {
                indexed_db: false,
                ..all
            },
        ] {
            assert_eq!(
                install_blocker(missing, UiLanguage::English),
                Some(MISSING_FEATURE),
                "{missing:?}"
            );
        }
        // Plain HTTP takes these three away; the address is the reason to give.
        let plain_http = BrowserFeatures {
            secure_context: false,
            cache: false,
            service_worker: false,
            crypto_subtle: false,
            indexed_db: true,
        };
        assert_eq!(
            install_blocker(plain_http, UiLanguage::English),
            Some(INSECURE_ADDRESS)
        );
    }
}
