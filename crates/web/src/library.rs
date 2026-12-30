//! Read access to the active library. Every read goes through the Cache API under the
//! active version. There is no network fallback: a missing file is an error to show.

use crate::book_presets::{self, Change};
use crate::content_cache;
use crate::diagnostics::{self, IndexLoad};
use crate::discovery::{CountedKey, DiscoveryCache, PerRevision};
use crate::graph::{BookLookup, Relations};
use crate::gunzip;
use crate::install;
use crate::linked::Linked;
use crate::load_once::LoadOnce;
use crate::lru::Lru;
use crate::membership::{self, BookMembership};
use crate::reading::{BookReading, ReadingCache};
use crate::revisions::EffectiveRevisions;
use crate::rule_texts::{self, FileTexts, RuleTexts};
use crate::single_file::{SINGLE_FILE, storage_off};
use crate::stat_search::StatIndex;
use crate::store::{self, ActiveLibrary};
use crate::views::book_tier::{
    PrintingOrder, PrintingOrders, Tier, printing_recency, source_ranks,
};
use cast_iron_schema::forms::{AnimalForm, FORMS_FILE};
use cast_iron_schema::race::{RACE_FACTS_FILE, RaceFactsIndex};
use cast_iron_schema::rule_lists::{RULE_LISTS_FILE, RuleLists};
use cast_iron_schema::stat_terms::{STAT_TERMS_FILE, StatTexts};
use cast_iron_schema::{
    ALIASES_FILE, AliasIndex, BACKLINKS_FILE, BOOKS_FILE, BacklinkIndex, BacklinkSource,
    BacklinkTarget, BookIndex, Catalog, ContentManifest, CoverageReport, EntryId, EntryKind,
    EntryStub, FAVORED_CLASS_OPTIONS_FILE, FEAT_PREREQUISITES_FILE, FavoredClassOptions,
    FeatPrerequisites, LEGACY_SECTIONS_FILE, LegacySections, LegalNotices, ManifestFile,
    OPTION_GROUPS_FILE, OptionGroupIndex, RELATIONS_FILE, REPLACES_FILE, RelationIndex,
    RelationLabel, ReplacesIndex, RetirementReason, RuleEntry, SPELL_LISTS_FILE, SourceInfo,
    SpellLists, TRADES_FILE, TradeIndex, WeaponEntry, backlink_shard, backlink_shard_path,
    can_state_weapon,
};
use cast_iron_search::{IndexLoader, SearchIndex};
use futures::future::{LocalBoxFuture, Shared};
use futures::{FutureExt, TryFutureExt};
use js_sys::Uint8Array;
use leptos::prelude::*;
use send_wrapper::SendWrapper;
use serde::de::DeserializeOwned;
use std::cell::{OnceCell, RefCell};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::rc::Rc;
use web_sys::Cache;

/// The running load of the search index, for every caller that waits for it.
type IndexTask = Shared<LocalBoxFuture<'static, Result<Rc<SearchIndex>, LibraryError>>>;

/// How long after the search index loads its correction table is built.
const CORRECTION_WARM_DELAY_MS: u32 = 1500;

/// Parsed shards to keep in memory.
const SHARD_CACHE: usize = 8;
/// Parsed reverse-link shards to keep in memory.
const BACKLINK_SHARD_CACHE: usize = 4;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LibraryError {
    /// A file that the manifest lists is not in the cache.
    Missing(String),
    /// A file is there but does not parse, or does not hold what the catalog promised.
    Corrupt {
        path: String,
        message: String,
    },
    UnknownEntry(String),
    Storage(String),
    BookSelection(String),
}

impl fmt::Display for LibraryError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LibraryError::Missing(path) => {
                write!(f, "The library file {path} is missing from this device.")
            }
            LibraryError::Corrupt { path, message } => {
                write!(f, "The library file {path} is damaged: {message}")
            }
            LibraryError::UnknownEntry(id) => write!(f, "No entry {id} exists in this library."),
            LibraryError::Storage(message) => write!(f, "Cannot read the library: {message}"),
            LibraryError::BookSelection(message) => {
                write!(f, "Cannot read your active-book choices: {message}")
            }
        }
    }
}

pub const UNREADABLE: &str = "Part of the library can't be read on this device.";

impl LibraryError {
    /// What a reader sees: no id, path or file name. The technical text of `Display` goes under
    /// a `Details for a bug report` disclosure.
    pub fn reader_message(&self) -> &'static str {
        match self {
            LibraryError::UnknownEntry(_) => {
                "This entry isn't in your library. The link may come from another version of Cast Iron."
            }
            LibraryError::Missing(_)
            | LibraryError::Corrupt { .. }
            | LibraryError::Storage(_)
            | LibraryError::BookSelection(_) => UNREADABLE,
        }
    }
}

impl std::error::Error for LibraryError {}

/// What an entry id means in the active library. Resolution is one step: an alias target
/// never resolves again, because the generated map forbids chains.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Resolution {
    /// The id is a catalog entry.
    Canonical(EntryId),
    /// A legacy id with a canonical target in this library.
    Aliased { canonical: EntryId, legacy: EntryId },
    /// The map retired this legacy id. The stored row keeps its snapshot.
    Retired {
        legacy: EntryId,
        reason: RetirementReason,
    },
    /// Neither an entry nor a mapped legacy id.
    Unknown(EntryId),
}

struct Inner {
    active: ActiveLibrary,
    manifest: ContentManifest,
    catalog: Catalog,
    versions: std::collections::HashMap<String, [usize; 3]>,
    cache: Cache,
    shards: RefCell<Lru<String, Rc<Vec<RuleEntry>>>>,
    /// What results pages keep of the rule files that they read (#1133).
    rule_texts: RefCell<RuleTexts>,
    index: RefCell<Option<Rc<SearchIndex>>>,
    /// The load of the search index while it runs. Everyone who asks meanwhile waits for this one.
    index_load: RefCell<Option<IndexTask>>,
    /// The per-book facts behind the printing order of search and list folds, built on first
    /// use from the immutable catalog.
    printing_orders: std::cell::OnceCell<PrintingOrders>,
    legal: LoadOnce<Rc<LegalNotices>>,
    coverage: LoadOnce<Rc<CoverageReport>>,
    /// The legacy alias map, loaded lazily once an unknown/legacy id is resolved or when
    /// `aliases_sha256` differs from the stored migration marker (#795).
    aliases: LoadOnce<Rc<AliasIndex>>,
    /// The manifest hash of `aliases.json`, used as the idempotent migration marker.
    aliases_sha256: String,
    /// Schema-3 files. `None` is "this library does not have the file", which is a normal state
    /// for schemas 1 and 2. The same holds for the optional files below.
    relations: LoadOnce<Option<Rc<Relations>>>,
    spell_lists: LoadOnce<Option<Rc<SpellLists>>>,
    books: LoadOnce<Option<Rc<BookLookup>>>,
    /// The table of old positional section addresses, read only when one arrives.
    legacy_sections: LoadOnce<Option<Rc<LegacySections>>>,
    /// The flattened Contents reading order of each book, built on first query. Contents
    /// visibility comes from the immutable catalog kind, so the active-book selection does not
    /// invalidate it; a new library instance starts empty, so an old content version never
    /// answers for a new one.
    readings: ReadingCache,
    /// Schema-4 class-option groups.
    option_groups: LoadOnce<Option<Rc<OptionGroupIndex>>>,
    forms: LoadOnce<Option<Rc<Vec<AnimalForm>>>>,
    rule_lists: LoadOnce<Option<Rc<RuleLists>>>,
    stats: LoadOnce<Rc<StatIndex>>,
    stat_texts: LoadOnce<Option<Rc<StatTexts>>>,
    stat_texts_loaded: RwSignal<bool>,
    feat_prerequisites: LoadOnce<Option<Rc<FeatPrerequisites>>>,
    favored_class_options: LoadOnce<Option<Rc<FavoredClassOptions>>>,
    race_facts: LoadOnce<Option<Rc<RaceFactsIndex>>>,
    /// Schema-4 typed replacements for archetypes and class options.
    trades: LoadOnce<Option<Rc<TradeIndex>>>,
    /// The optional reverse body-link descriptor.
    backlinks: LoadOnce<Option<Rc<BacklinkIndex>>>,
    backlink_shards: RefCell<Lru<u32, Rc<Vec<BacklinkTarget>>>>,
    disabled_books: RefCell<BTreeSet<String>>,
    /// Catalog entries per member book, counted once on first use. The catalog does not change
    /// for a loaded library.
    source_counts: OnceCell<BTreeMap<String, usize>>,
    /// The eligible id set of the current selection revision, shared by every `discovery()` call
    /// until the reader changes the active books or a new library is installed.
    discovery: DiscoveryCache,
    /// The effective revision state of the current selection revision. A new revision rebuilds
    /// it once; lists, chains, pages and count predicates all read the same value.
    revisions: RefCell<Option<(u64, Option<Rc<EffectiveRevisions>>)>>,
    /// Held while `revisions` is worked out, so that callers at the same time share the work.
    revisions_turn: futures::lock::Mutex<()>,
    /// Changes each time `revisions` does.
    revisions_loaded: RwSignal<u64>,
    selection_revision: RwSignal<u64>,
    selection_write_in_flight: RefCell<bool>,
    /// Set when IndexedDB refused the id rewrite. The library still reads correctly through
    /// `resolve`; Settings tells the reader that the conversion waits for storage.
    migration_refused: RwSignal<bool>,
}

/// The stored disabled set, after the first-run book default (`book_presets::defaults_action`)
/// and the third-party arrival rule.
/// A new install gets the `Paizo Rulebooks` choice written once; every other profile reads what
/// it stored, or an empty set (every book active) when it never stored anything. A third-party
/// book that the profile has not seen before (#189) starts disabled, and the profile's set of
/// seen third-party books is recorded so a later update can tell an arrival from a choice.
async fn settle_first_run_defaults(
    sources: &[SourceInfo],
    migrate_book_sources: bool,
    boot_meta: &store::BootMeta,
) -> Result<BTreeSet<String>, LibraryError> {
    let selection = |e: store::StoreError| LibraryError::BookSelection(e.to_string());
    let marker = boot_meta.book_defaults_marker.as_deref();
    let mut stored = boot_meta.disabled_books.clone();
    if migrate_book_sources && !boot_meta.book_source_migration_done {
        stored = store::settle_book_source_migration(stored.as_ref())
            .await
            .map_err(selection)?;
    }
    let known_third_party = boot_meta.known_third_party.as_ref();
    let books = book_presets::books_of(sources);
    let settled = book_presets::settle_books(marker, stored.as_ref(), known_third_party, &books);
    if SINGLE_FILE && storage_off() {
        return Ok(settled.disabled);
    }
    // This runs inside `Library::load`, before the `Library` handle exists, so no selection
    // write from the UI can overlap it. `apply_active_plan`'s in-flight flag guards writes
    // that the reader starts; there is nothing to guard here. Two tabs that load at once can
    // still race on `disabled_books`, exactly as the first-run seed already could: both
    // compute the same set for the same catalog, so the last write is the same choice.
    if settled.settle_marker {
        store::settle_book_defaults(Some(&settled.disabled))
            .await
            .map_err(selection)?;
    } else {
        let changed = stored
            .as_ref()
            .map_or(!settled.disabled.is_empty(), |stored| {
                stored != &settled.disabled
            });
        if changed {
            store::set_disabled_books(&settled.disabled)
                .await
                .map_err(selection)?;
        }
    }
    if known_third_party != Some(&settled.known_third_party) {
        store::set_known_third_party(&settled.known_third_party)
            .await
            .map_err(selection)?;
    }
    if settled.notice {
        store::queue_third_party_notice().await.map_err(selection)?;
    }
    Ok(settled.disabled)
}

async fn load_aliases_from_cache(
    cache: &Cache,
    manifest: &ContentManifest,
) -> Result<Rc<AliasIndex>, LibraryError> {
    if !manifest_has_file(manifest, ALIASES_FILE) {
        return Ok(Rc::new(AliasIndex::default()));
    }
    let path = format!("{}/{ALIASES_FILE}", manifest.content_version);
    let bytes = read_file(cache, manifest, ALIASES_FILE).await?;
    let aliases: AliasIndex =
        serde_json::from_slice(&bytes).map_err(|e| LibraryError::Corrupt {
            path: path.clone(),
            message: e.to_string(),
        })?;
    aliases
        .validate()
        .map_err(|message| LibraryError::Corrupt { path, message })?;
    Ok(Rc::new(aliases))
}

/// True when the manifest lists `name` in the version directory. Libraries of schema 1 and 2
/// have no relation, spell-list, or book files, and every reader must treat them as absent.
pub fn manifest_has_file(manifest: &ContentManifest, name: &str) -> bool {
    let path = format!("{}/{name}", manifest.content_version);
    manifest.files.iter().any(|f| f.logical_path() == path)
}

/// The active library. Cloning is cheap and shares caches. Get it with [`use_library`].
///
/// The wrapper makes the handle `Send + Sync` so that Leptos context accepts it; the browser
/// runs this app on one thread, so it is never touched from another.
#[derive(Clone)]
pub struct Library(SendWrapper<Rc<Inner>>);

/// The library of the current Reader. Panics outside the Reader subtree.
pub fn use_library() -> Library {
    expect_context::<Library>()
}

impl Library {
    /// Loads an activated library: checks that its cache holds every manifest file, then reads
    /// the catalog. The search index, legal text, and coverage report load on first use.
    pub async fn load(active: &ActiveLibrary) -> Result<Library, LibraryError> {
        let check_started = diagnostics::now();
        let (manifest, cache) = install::check_installed_with_cache(active)
            .await
            .map_err(LibraryError::Storage)?;
        diagnostics::mark_library_check(diagnostics::now() - check_started);
        let catalog_started = diagnostics::now();
        let catalog = if manifest.schema_version >= 9 {
            let name = cast_iron_schema::compact::CATALOG_FILE;
            let bytes = read_file(&cache, &manifest, name).await?;
            Catalog::decode_binary(&bytes).map_err(|message| LibraryError::Corrupt {
                path: format!("{}/{name}", active.content_version),
                message,
            })?
        } else {
            let catalog: Catalog = read_json(&cache, &manifest, "catalog.json").await?;
            catalog
                .validate()
                .map_err(|message| LibraryError::Corrupt {
                    path: format!("{}/catalog.json", active.content_version),
                    message,
                })?;
            catalog
        };
        // Optional on older installed libraries, which retain the original title folds.
        let mut versions = std::collections::HashMap::new();
        if manifest_has_file(&manifest, "printings.json") {
            let rows: Vec<[usize; 3]> = read_json(&cache, &manifest, "printings.json").await?;
            for row @ [index, _, _] in rows {
                let stub = catalog
                    .entries
                    .get(index)
                    .ok_or_else(|| LibraryError::Corrupt {
                        path: "printings.json".into(),
                        message: "Missing catalog entry".into(),
                    })?;
                versions.insert(stub.id.to_string(), row);
            }
        }
        diagnostics::mark_catalog(diagnostics::now() - catalog_started);
        let boot_meta = if SINGLE_FILE && storage_off() {
            store::BootMeta::new_profile()
        } else {
            store::boot_meta()
                .await
                .map_err(|e| LibraryError::BookSelection(e.to_string()))?
        };
        let books_cell =
            if !boot_meta.book_source_migration_done && manifest_has_file(&manifest, BOOKS_FILE) {
                let index: BookIndex = read_json(&cache, &manifest, BOOKS_FILE).await?;
                Some(Some(Rc::new(BookLookup::new(index))))
            } else {
                None
            };
        let aliases_sha256 = if manifest_has_file(&manifest, ALIASES_FILE) {
            manifest
                .files
                .iter()
                .find(|file| {
                    file.logical_path() == format!("{}/{ALIASES_FILE}", manifest.content_version)
                })
                .map(|file| {
                    file.gzip
                        .as_ref()
                        .map(|decoded| decoded.sha256.clone())
                        .unwrap_or_else(|| file.sha256.clone())
                })
                .unwrap_or_default()
        } else {
            String::new()
        };
        let need_id_migration = !storage_off()
            && !aliases_sha256.is_empty()
            && boot_meta.id_migration_sha256.as_deref() != Some(aliases_sha256.as_str());
        let aliases = if need_id_migration {
            Some(load_aliases_from_cache(&cache, &manifest).await?)
        } else if !manifest_has_file(&manifest, ALIASES_FILE) {
            Some(Rc::new(AliasIndex::default()))
        } else {
            None
        };
        let migrate_book_sources = books_cell
            .as_ref()
            .and_then(|opt| opt.as_ref())
            .is_some_and(|books| !crate::book_source::has_retired_book(books));
        let disabled_books =
            settle_first_run_defaults(&catalog.sources, migrate_book_sources, &boot_meta).await?;
        let library = Library(SendWrapper::new(Rc::new(Inner {
            active: active.clone(),
            manifest,
            catalog,
            versions,
            cache,
            shards: RefCell::new(Lru::new(SHARD_CACHE)),
            rule_texts: RefCell::new(RuleTexts::new(rule_texts::LIMIT_BYTES)),
            index: RefCell::new(None),
            index_load: RefCell::new(None),
            printing_orders: std::cell::OnceCell::new(),
            legal: LoadOnce::default(),
            coverage: LoadOnce::default(),
            aliases: LoadOnce::new(aliases),
            aliases_sha256,
            relations: LoadOnce::default(),
            spell_lists: LoadOnce::default(),
            books: LoadOnce::new(books_cell),
            legacy_sections: LoadOnce::default(),
            readings: ReadingCache::default(),
            option_groups: LoadOnce::default(),
            forms: LoadOnce::default(),
            rule_lists: LoadOnce::default(),
            stats: LoadOnce::default(),
            stat_texts: LoadOnce::default(),
            stat_texts_loaded: RwSignal::new(false),
            feat_prerequisites: LoadOnce::default(),
            favored_class_options: LoadOnce::default(),
            race_facts: LoadOnce::default(),
            trades: LoadOnce::default(),
            backlinks: LoadOnce::default(),
            backlink_shards: RefCell::new(Lru::new(BACKLINK_SHARD_CACHE)),
            disabled_books: RefCell::new(disabled_books),
            source_counts: OnceCell::new(),
            discovery: DiscoveryCache::default(),
            revisions: RefCell::new(None),
            revisions_turn: Default::default(),
            revisions_loaded: RwSignal::new(0),
            selection_revision: RwSignal::new(0),
            selection_write_in_flight: RefCell::new(false),
            migration_refused: RwSignal::new(false),
        })));
        // The racial-trait facet holds the race's slug; its menu and pill read the race's title.
        crate::facets::register_facet_titles(
            "racial_trait_race",
            library.entries_of_kind(EntryKind::Race).filter_map(|stub| {
                let slug = stub.id.as_str().rsplit('/').next()?;
                Some((slug.to_string(), stub.title.clone()))
            }),
        );
        // A refused transaction is not fatal: every read still resolves the old id, and the
        // next load retries. Settings shows the non-blocking conversion notice meanwhile.
        if storage_off() {
            return Ok(library);
        }
        if need_id_migration {
            let migration = library.migrate_stored_ids().await;
            if conversion_is_pending(&migration) {
                if let Err(error) = &migration {
                    leptos::logging::warn!("the saved-item id conversion was refused: {error}");
                }
                library.0.migration_refused.set(true);
            }
        }
        // A kind can change between library versions (class options were `rule` before schema
        // 4). The stored snapshot is only a fallback for an entry the library no longer holds,
        // but keep it true while the entry is here. `refresh_bookmark_kinds` checks in a
        // readonly transaction first and only opens read-write when a row needs updating (#795).
        let kinds = library.clone();
        if let Err(error) =
            store::refresh_bookmark_kinds(|id| kinds.stub(id).map(|stub| stub.kind)).await
        {
            leptos::logging::warn!("the bookmark kind snapshots were not refreshed: {error}");
        }
        Ok(library)
    }

    /// Whether `aliases.json` is already loaded in memory (#795).
    pub fn aliases_loaded(&self) -> bool {
        self.0.aliases.borrow().is_some()
    }

    /// Loads `aliases.json` on demand when not yet cached (#795).
    pub async fn ensure_aliases(&self) -> Result<Rc<AliasIndex>, LibraryError> {
        let load = load_aliases_from_cache(&self.0.cache, &self.0.manifest);
        self.0.aliases.get(load).await
    }

    /// One-step legacy-to-canonical lookup. A canonical catalog id always wins; a retired id
    /// reports its reason and is left to its snapshot; an unmapped id is unknown.
    pub fn resolve(&self, id: &EntryId) -> Resolution {
        if let Some(aliases) = self.0.aliases.borrow().as_ref() {
            return resolve_in(&self.0.catalog, aliases, id);
        }
        resolve_in(&self.0.catalog, &AliasIndex::default(), id)
    }

    /// True when a stored row under `stored` is the saved item for `target`: either the row
    /// already uses the id, or the alias map sends it to `target`. This is the star contract,
    /// so a legacy row that a refused migration left behind still reads as pressed.
    pub fn resolves_to(&self, stored: &EntryId, target: &EntryId) -> bool {
        if let Some(aliases) = self.0.aliases.borrow().as_ref() {
            return resolves_to_in(&self.0.catalog, aliases, stored, target);
        }
        resolves_to_in(&self.0.catalog, &AliasIndex::default(), stored, target)
    }

    /// Only the parent follows aliases. Two headings never collapse onto one another.
    pub fn resolves_bookmark(
        &self,
        stored: &store::BookmarkKey,
        target: &store::BookmarkKey,
    ) -> bool {
        stored.anchor == target.anchor && self.resolves_to(&stored.id, &target.id)
    }

    /// The id that a stored row is shown and saved under: the alias target when the map has
    /// one, otherwise the stored id itself. Retired and unknown rows keep their own id so
    /// that their snapshot stays visible.
    pub fn canonical_target(&self, stored: &EntryId) -> EntryId {
        if let Some(aliases) = self.0.aliases.borrow().as_ref() {
            return canonical_target_in(&self.0.catalog, aliases, stored);
        }
        canonical_target_in(&self.0.catalog, &AliasIndex::default(), stored)
    }

    /// Rewrites stored bookmark and recent ids to canonical targets. Idempotent: the marker
    /// records the alias file hash, so a second load with the same map changes nothing.
    pub async fn migrate_stored_ids(&self) -> Result<bool, store::StoreError> {
        let Ok(aliases) = self.ensure_aliases().await else {
            return Ok(false);
        };
        if aliases.is_empty() || self.0.aliases_sha256.is_empty() {
            return Ok(false);
        }
        let catalog = &self.0.catalog;
        store::migrate_entry_ids(
            &aliases,
            &self.0.aliases_sha256,
            |id| catalog_has(catalog, id),
            |id| self.stub(id).map(|stub| stub.kind),
        )
        .await
    }

    pub fn active(&self) -> &ActiveLibrary {
        &self.0.active
    }

    pub fn version(&self) -> &str {
        &self.0.active.content_version
    }

    pub fn manifest(&self) -> &ContentManifest {
        &self.0.manifest
    }

    #[cfg(not(feature = "single-file"))]
    pub(crate) async fn language_base(
        &self,
    ) -> Result<cast_iron_schema::language_pack::Base, String> {
        let bytes = content_cache::read(
            &self.0.cache,
            &install::stored_manifest_path(self.version()),
        )
        .await?
        .ok_or("the stored English manifest is missing")?;
        Ok(cast_iron_schema::language_pack::Base {
            schema_version: self.manifest().schema_version,
            content_version: self.version().into(),
            manifest_sha256: crate::js::sha256_hex(&bytes).await?,
        })
    }

    #[cfg(not(feature = "single-file"))]
    pub(crate) async fn verified_language_shard(&self, path: &str) -> Result<Vec<u8>, String> {
        let manifest = self.manifest();
        let row = manifest_row(manifest, path).ok_or("missing English shard inventory")?;
        let bytes = read_file_bytes(&self.0.cache, manifest, path)
            .await
            .map_err(|e| e.to_string())?;
        let (size, sha256) = row
            .gzip
            .as_ref()
            .map_or((row.bytes, &row.sha256), |row| (row.bytes, &row.sha256));
        if u64::from(bytes.length()) != size || crate::js::sha256_hex(&bytes).await? != *sha256 {
            return Err(format!("English shard {path} does not match its manifest"));
        }
        Ok(bytes.to_vec())
    }

    pub fn catalog(&self) -> &Catalog {
        &self.0.catalog
    }

    pub fn sources(&self) -> &[SourceInfo] {
        &self.0.catalog.sources
    }

    pub fn selection_revision(&self) -> RwSignal<u64> {
        self.0.selection_revision
    }

    /// True when the last id rewrite was refused, so saved items still hold legacy ids.
    pub fn migration_refused(&self) -> bool {
        self.0.migration_refused.get_untracked()
    }

    pub fn book_active(&self, canonical_id: &str) -> bool {
        !self.0.disabled_books.borrow().contains(canonical_id)
    }

    /// True when the reader has turned off at least one book. Search uses it to skip the
    /// hidden-match count when every book is active.
    pub fn has_inactive_books(&self) -> bool {
        !self.0.disabled_books.borrow().is_empty()
    }

    pub fn is_entry_active(&self, id: &EntryId) -> bool {
        let Some(stub) = self.stub(id) else {
            return false;
        };
        self.is_stub_active(stub)
    }

    /// The active-book test for a catalog stub, without a second id lookup: the entry is
    /// visible while any of its member books is active (see [`crate::membership`]). Discovery
    /// asks this for every entry in the catalog.
    pub(crate) fn is_stub_active(&self, stub: &EntryStub) -> bool {
        BookMembership::new(&self.0.disabled_books.borrow()).is_visible(stub)
    }

    /// Runs `f` with the book lookup, or `None` for a library without `books.json`. The closure
    /// form keeps the `RefCell` borrow alive for the call without cloning the lookup.
    pub(crate) fn with_books<R>(&self, f: impl FnOnce(Option<&BookLookup>) -> R) -> R {
        let books = self.0.books.borrow();
        f(books.as_ref().and_then(Option::as_deref))
    }

    /// The flattened Contents reading order of one book, built on first use. The candidate
    /// membership test, the breadcrumb trail and previous/next all read this value. It depends
    /// only on the immutable chapter tree and the catalog kind, so changing the active books
    /// does not rebuild it.
    pub(crate) fn reading(&self, book: usize) -> Option<Rc<BookReading>> {
        self.with_books(|books| {
            let tree = books?.book_at(book)?;
            Some(self.0.readings.get_or_build(book, || {
                BookReading::new(tree, &|id| self.contents_hidden(id))
            }))
        })
    }

    fn contents_hidden(&self, id: &EntryId) -> bool {
        self.stub(id)
            .is_some_and(|stub| cast_iron_schema::books::hidden_from_contents(stub.kind))
    }

    /// True when the catalog stub is a member of `source`, whether or not that book is active.
    /// It allocates nothing.
    pub(crate) fn stub_is_in_source(&self, stub: &EntryStub, source: &str) -> bool {
        membership::is_member(stub, source)
    }

    /// How many entries of each kind a book holds, in the order of [`EntryKind::ALL`], whether or
    /// not the book is active.
    pub fn kinds_of_source(&self, source: &str) -> Vec<(EntryKind, usize)> {
        let mut counts = EntryKind::ALL.map(|kind| (kind, 0));
        for stub in &self.0.catalog.entries {
            if self.stub_is_in_source(stub, source)
                && let Some((_, n)) = counts.iter_mut().find(|(kind, _)| *kind == stub.kind)
            {
                *n += 1;
            }
        }
        counts.to_vec()
    }

    /// How many catalog entries each book holds, whether or not the book is active. An entry
    /// counts once for each book that prints it. A book with no entries has no row. The first
    /// call makes one pass over the catalog; later calls reuse the result.
    pub fn source_entry_counts(&self) -> &BTreeMap<String, usize> {
        self.0
            .source_counts
            .get_or_init(|| membership::count_by_book(&self.0.catalog.entries))
    }

    /// The member book a row names for this entry under the current active books: its first
    /// book while that is active, else the highest-priority active one. It borrows from the
    /// stub, so it allocates nothing. `None` for a topic page, which is in no book.
    pub fn row_book<'s>(&self, stub: &'s EntryStub) -> Option<&'s str> {
        BookMembership::new(&self.0.disabled_books.borrow())
            .row_book(stub, |book| self.source(book).map_or(Tier::Other, Tier::of))
    }

    /// [`Self::row_book`] for an entry id, or `None` when the catalog has no such entry.
    pub fn entry_row_book(&self, id: &EntryId) -> Option<&str> {
        self.stub(id).and_then(|stub| self.row_book(stub))
    }

    pub async fn set_book_active(
        &self,
        canonical_id: &str,
        active: bool,
    ) -> Result<(), LibraryError> {
        let ids = [canonical_id.to_owned()];
        if active {
            self.update_active_books(&ids, &[]).await
        } else {
            self.update_active_books(&[], &ids).await
        }
    }

    /// Activates and deactivates many books with one stored write and one revision bump, so a
    /// preset refreshes discovery once. It changes only the disabled set: downloads and
    /// stars stay, and ids that are in neither list keep their state.
    pub async fn update_active_books(
        &self,
        activate: &[String],
        deactivate: &[String],
    ) -> Result<(), LibraryError> {
        let (activate, deactivate) = (activate.to_vec(), deactivate.to_vec());
        self.apply_active_plan(move |_| Change {
            activate,
            deactivate,
        })
        .await
        .map(|_| ())
    }

    /// Like [`Self::update_active_books`], but the caller states what it wants and the change is
    /// worked out inside the write path, after any earlier write has finished. `plan` receives
    /// the state at that moment (`true` for an active book) and returns the change to make. A
    /// preset must use this: a plan made from the screen's state before a second tap's earlier
    /// write landed would keep a stray book active. Returns the change that was applied, which is
    /// what Undo reverses, and the selection revision that followed it.
    pub async fn apply_active_plan<F>(&self, plan: F) -> Result<Planned, LibraryError>
    where
        F: FnOnce(&dyn Fn(&str) -> bool) -> Change,
    {
        let _slot = self.wait_for_write_slot().await;
        self.write_plan(plan).await
    }

    /// Like [`Self::apply_active_plan`], but only while the selection is still at `revision`:
    /// the check runs once this write owns the slot, after every earlier write has landed. Undo
    /// uses it, bound to the revision that its change produced, so an Undo that was clicked
    /// while another change was saving does nothing once that change has landed: it would
    /// otherwise put back books that the newer change had chosen on purpose. Returns `None`
    /// when the selection had moved on, and writes nothing.
    pub async fn apply_active_plan_at<F>(
        &self,
        revision: u64,
        plan: F,
    ) -> Result<Option<Planned>, LibraryError>
    where
        F: FnOnce(&dyn Fn(&str) -> bool) -> Change,
    {
        let _slot = self.wait_for_write_slot().await;
        if self.0.selection_revision.get_untracked() != revision {
            return Ok(None);
        }
        self.write_plan(plan).await.map(Some)
    }

    /// Waits for the write slot. A write that arrives while another is saving waits its turn, so
    /// no control has to disable itself (which would drop keyboard focus) and two quick toggles
    /// both land. The new set is computed only after the earlier write has finished.
    async fn wait_for_write_slot(&self) -> WriteSlot<'_> {
        loop {
            {
                let mut busy = self.0.selection_write_in_flight.borrow_mut();
                if !*busy {
                    *busy = true;
                    break;
                }
            }
            crate::js::sleep(5).await;
        }
        WriteSlot(&self.0.selection_write_in_flight)
    }

    /// Plans and writes one change, from the set that is stored now: another tab may have changed
    /// it since this page read it. The caller holds the write slot.
    async fn write_plan<F>(&self, plan: F) -> Result<Planned, LibraryError>
    where
        F: FnOnce(&dyn Fn(&str) -> bool) -> Change,
    {
        let mut plan = Some(plan);
        let mut change = Change::default();
        let mut next = |stored: &BTreeSet<String>| match plan.take() {
            Some(plan) => {
                let (planned, next) = commit_plan(stored, plan);
                change = planned;
                next
            }
            None => stored.clone(),
        };
        let stored = store::update_disabled_books(&mut next)
            .await
            .map_err(|e| LibraryError::Storage(e.to_string()))?;
        self.show_selection(stored);
        Ok(Planned {
            change,
            revision: self.0.selection_revision.get_untracked(),
        })
    }

    /// Takes over the stored set, and starts a new revision when it is another one.
    fn show_selection(&self, stored: BTreeSet<String>) {
        if stored == *self.0.disabled_books.borrow() {
            return;
        }
        *self.0.disabled_books.borrow_mut() = stored;
        let _ = self
            .0
            .selection_revision
            .try_update(|revision| *revision = revision.wrapping_add(1));
    }

    /// Reads the stored set again, for a page that comes back into view after another tab may have
    /// changed it. A set that cannot be read leaves the page as it is. `before_change` runs just
    /// before another set is shown.
    pub async fn refresh_selection(&self, before_change: fn()) {
        let _slot = self.wait_for_write_slot().await;
        if let Ok(stored) = store::stored_disabled_books().await {
            let stored = stored.unwrap_or_default();
            if stored != *self.0.disabled_books.borrow() {
                before_change();
            }
            self.show_selection(stored);
        }
    }

    /// A snapshot keeps its book choice even across a later change in another tab.
    pub fn discovery(&self) -> crate::discovery::Discovery {
        let revision = self.0.selection_revision.get_untracked();
        let disabled = self
            .0
            .discovery
            .disabled
            .get(revision, || self.0.disabled_books.borrow().clone());
        crate::discovery::Discovery::new(self.clone(), disabled, revision)
    }

    /// One value of selection `revision`, built at most once per revision. A snapshot from an
    /// older revision builds its own and leaves the cache alone, so a stale page cannot replace
    /// what belongs to the current selection.
    pub(crate) fn per_selection<T>(
        &self,
        revision: u64,
        slot: impl FnOnce(&DiscoveryCache) -> &PerRevision<T>,
        build: impl FnOnce() -> T,
    ) -> Rc<T> {
        if revision == self.0.selection_revision.get_untracked() {
            slot(&self.0.discovery).get(revision, build)
        } else {
            Rc::new(build())
        }
    }

    /// The search masks of selection `revision`, for a search that is limited to the entries of
    /// `limit`.
    pub(crate) fn limited_masks(
        &self,
        revision: u64,
        limit: &Linked,
        build: impl FnOnce() -> crate::discovery::SelectionMasks,
    ) -> Rc<crate::discovery::SelectionMasks> {
        if revision == self.0.selection_revision.get_untracked() {
            self.0.discovery.limited(revision, limit, build)
        } else {
            Rc::new(build())
        }
    }

    /// The narrowed `entries` mask for `(revision, key)`, built at most once per pair (#790).
    pub(crate) fn counted_mask(
        &self,
        revision: u64,
        key: CountedKey,
        build: impl FnOnce() -> cast_iron_search::EligibleMask,
    ) -> Rc<cast_iron_search::EligibleMask> {
        if revision == self.0.selection_revision.get_untracked() {
            self.0.discovery.counted_mask(revision, key, build)
        } else {
            Rc::new(build())
        }
    }

    pub fn source(&self, id: &str) -> Option<&SourceInfo> {
        let sources = &self.0.catalog.sources;
        match sources.binary_search_by(|s| s.id.as_str().cmp(id)) {
            Ok(i) => Some(&sources[i]),
            Err(_) => sources.iter().find(|s| s.id == id),
        }
    }

    fn printing_orders(&self) -> &PrintingOrders {
        self.0
            .printing_orders
            .get_or_init(|| PrintingOrders::new(&self.0.catalog.sources))
    }

    /// Where an entry's printing sits among the printings of one rule: the order that search
    /// breaks ties by, so a list fold and a result list agree. Needs no file read.
    pub fn printing_order(&self, stub: &EntryStub) -> PrintingOrder {
        self.printing_orders().of(stub)
    }

    /// Rank only by the books that can supply this match. An inactive or
    /// filtered-out credit must neither promote nor hide a multi-book entry.
    pub(crate) fn printing_version(
        &self,
        id: &str,
        sources: &[String],
    ) -> Option<crate::printings::Version> {
        let &[index, family, text] = self.0.versions.get(id)?;
        let stub = &self.0.catalog.entries[index];
        let date = membership::members(stub)
            .iter()
            .filter(|book| {
                self.book_active(book)
                    && (sources.is_empty() || sources.iter().any(|s| s.eq_ignore_ascii_case(book)))
            })
            .map(|book| self.printing_orders().date_rank(book))
            .max();
        Some(crate::printings::Version {
            family,
            text,
            rank: (std::cmp::Reverse(date), index),
        })
    }

    pub fn stub(&self, id: &EntryId) -> Option<&EntryStub> {
        catalog_stub(self.catalog(), id)
    }

    pub fn entries_of_kind(&self, kind: EntryKind) -> impl Iterator<Item = &EntryStub> {
        self.0
            .catalog
            .entries
            .iter()
            .filter(move |s| s.kind == kind)
    }

    /// Totals per kind over the rows that the lists of the active books show. Reading them is
    /// cheap: only the first call after a change of books counts. The totals are without the
    /// revisions until something has loaded those ([`Self::revisions`]), and the reader of this
    /// signal then runs again.
    pub fn shown_kind_counts(&self) -> Vec<(EntryKind, usize)> {
        self.0.revisions_loaded.track();
        let revision = self.0.selection_revision.get_untracked();
        let loaded = self.0.revisions.borrow();
        let revisions = loaded.as_ref().filter(|(of, _)| *of == revision);
        self.discovery()
            .kind_counts(revisions.and_then(|(_, state)| state.as_deref()))
    }

    /// True while a third-party book is on. Only such a book revises rules of other books, so
    /// without one the revisions change no row.
    pub fn has_third_party_on(&self) -> bool {
        (self.sources().iter()).any(|book| book.third_party && self.book_active(&book.id))
    }

    /// The full entry, from its shard. Shards are parsed once and kept in a small LRU.
    pub async fn entry(&self, id: &EntryId) -> Result<RuleEntry, LibraryError> {
        let stub = self
            .stub(id)
            .ok_or_else(|| LibraryError::UnknownEntry(id.to_string()))?;
        let shard = self.shard(&stub.shard).await?;
        shard
            .iter()
            .find(|entry| entry.id == *id)
            .cloned()
            .ok_or_else(|| LibraryError::Corrupt {
                path: stub.shard.clone(),
                message: format!("the shard does not contain {id}"),
            })
    }

    /// What `read` makes of each entry of `ids`, in the order of `ids`. The entries are read from
    /// their shards, each shard once, so the options of one group cost the one or two shards that
    /// hold them (#739). An id the catalog does not know is left out.
    pub async fn read_entries<T>(
        &self,
        ids: &[EntryId],
        read: impl Fn(&RuleEntry) -> T,
    ) -> Result<Vec<(EntryId, T)>, LibraryError> {
        let mut paths: Vec<&str> = ids
            .iter()
            .filter_map(|id| self.stub(id).map(|stub| stub.shard.as_str()))
            .collect();
        cast_iron_sort::sort(&mut paths);
        paths.dedup();
        // Where each wanted id sits in `ids` (the first, when an id is listed twice), and what is
        // read for it, by that place. One map of ids keeps the code small: the values are not in a
        // map of their own.
        let mut place: BTreeMap<&EntryId, usize> = BTreeMap::new();
        for (index, id) in ids.iter().enumerate() {
            place.entry(id).or_insert(index);
        }
        let mut found: Vec<Option<T>> = ids.iter().map(|_| None).collect();
        for path in paths {
            let shard = self.shard(path).await?;
            for entry in shard.iter() {
                if let Some(&index) = place.get(&entry.id) {
                    found[index] = Some(read(entry));
                }
            }
        }
        Ok(ids
            .iter()
            .zip(found)
            .filter_map(|(id, value)| value.map(|value| (id.clone(), value)))
            .collect())
    }

    /// The entries of the active books that state a weapon. It reads the few shards that can hold
    /// one, past the cache of [`Self::entry`]: the text of the entries is not kept.
    pub async fn weapons(&self) -> Result<Vec<WeaponEntry>, LibraryError> {
        let items = self.entries_of_kind(EntryKind::Item);
        let mut paths: Vec<&str> = items
            .filter(|stub| can_state_weapon(&stub.id))
            .map(|stub| stub.shard.as_str())
            .collect();
        cast_iron_sort::sort(&mut paths);
        paths.dedup();
        let mut weapons = Vec::new();
        for path in paths {
            let entries: Vec<WeaponEntry> =
                read_json(&self.0.cache, &self.0.manifest, path).await?;
            weapons.extend(
                (entries.into_iter())
                    .filter(|entry| entry.weapon.is_some() && self.is_entry_active(&entry.id)),
            );
        }
        Ok(weapons)
    }

    /// What an entry states as a weapon. An older id finds its entry, and a book that is off is no
    /// matter: the reader asked for this one.
    pub async fn weapon(&self, id: &EntryId) -> Result<Option<WeaponEntry>, LibraryError> {
        if self.stub(id).is_none() {
            let _ = self.ensure_aliases().await;
        }
        let id = match self.resolve(id) {
            Resolution::Aliased { canonical, .. } => canonical,
            _ => id.clone(),
        };
        let stub = self.stub(&id).filter(|stub| can_state_weapon(&stub.id));
        let Some(stub) = stub else {
            return Ok(None);
        };
        let entries: Vec<WeaponEntry> =
            read_json(&self.0.cache, &self.0.manifest, &stub.shard).await?;
        Ok(entries.into_iter().find(|entry| entry.id == id))
    }

    async fn shard(&self, path: &str) -> Result<Rc<Vec<RuleEntry>>, LibraryError> {
        let shard = self.shard_once(path).await?;
        self.0
            .shards
            .borrow_mut()
            .insert(path.to_string(), shard.clone());
        Ok(shard)
    }

    /// The entries of a shard for one look at them. The shard is not kept, so a list that looks
    /// into many shards does not fill the memory with them.
    pub async fn shard_once(&self, path: &str) -> Result<Rc<Vec<RuleEntry>>, LibraryError> {
        let kept = self.0.shards.borrow_mut().get(&path.to_string());
        match kept {
            Some(shard) => Ok(shard),
            None => {
                let parsed = read_json(&self.0.cache, &self.0.manifest, path).await?;
                Ok(Rc::new(parsed))
            }
        }
    }

    /// The headings and the text of the rules of a file, read from it once while the store has
    /// room for them.
    pub(crate) async fn rule_texts(&self, path: &str) -> Result<FileTexts, LibraryError> {
        if let Some(texts) = self.0.rule_texts.borrow_mut().get(path) {
            return Ok(texts);
        }
        let shard = self.shard_once(path).await?;
        Ok(self.0.rule_texts.borrow_mut().keep(path, &shard))
    }

    /// Only the first stat block search reads creature shards. Keep the lines, never the
    /// whole entries, and give the browser a turn during a large shard (also in Prepared).
    pub(crate) async fn creature_stats(&self) -> Result<Rc<StatIndex>, LibraryError> {
        self.0
            .stats
            .get(async {
                let mut paths: Vec<_> = self
                    .entries_of_kind(EntryKind::Creature)
                    .map(|stub| stub.shard.as_str())
                    .collect();
                cast_iron_sort::sort(&mut paths);
                paths.dedup();
                let mut stats = StatIndex::default();
                for path in paths {
                    let shard = self.shard_once(path).await?;
                    for batch in shard.chunks(32) {
                        for entry in batch.iter().filter(|e| e.kind == EntryKind::Creature) {
                            stats.add(entry.id.clone(), &entry.body, &entry.stat_sets);
                        }
                        crate::js::sleep(0).await;
                    }
                }
                Ok(Rc::new(stats))
            })
            .await
    }

    /// The search index, loaded from `search.bin` on first use. The load pauses between its steps,
    /// so a second caller can arrive while it runs: both wait for the same load. It runs in a task
    /// of its own and goes on when the screen that asked for it is gone.
    pub async fn search_index(&self) -> Result<Rc<SearchIndex>, LibraryError> {
        if let Some(index) = self.0.index.borrow().clone() {
            return Ok(index);
        }
        let running = self.0.index_load.borrow().clone();
        let load = running.unwrap_or_else(|| {
            let library = self.clone();
            let load = async move {
                let loaded = library.load_index().await;
                // After a failure the next caller tries again.
                *library.0.index_load.borrow_mut() = None;
                loaded
            }
            .boxed_local()
            .shared();
            *self.0.index_load.borrow_mut() = Some(load.clone());
            leptos::task::spawn_local(load.clone().map(drop));
            load
        });
        load.await
    }

    async fn load_index(&self) -> Result<Rc<SearchIndex>, LibraryError> {
        let mut started = diagnostics::now();
        // The file stays outside the WASM memory, which never shrinks. Each step copies in what it
        // reads, and the pause after it lets the browser answer the reader.
        let mut file = SequentialFile::open(&self.0.cache, &self.0.manifest, "search.bin").await?;
        let corrupt = |e: cast_iron_search::IndexError| LibraryError::Corrupt {
            path: format!("{}/search.bin", self.version()),
            message: format!("{e:?}"),
        };
        let header = file.take(IndexLoader::HEADER_LEN.min(file.len)).await?;
        let mut read_ms = diagnostics::now() - started;
        let legacy = self.0.manifest.schema_version < 9;
        let mut loader = SearchIndex::loader(file.len, &header, legacy).map_err(corrupt)?;
        let mut decode_ms = 0.0;
        loop {
            started = diagnostics::now();
            let bytes = file.take(loader.wants().len()).await?;
            read_ms += diagnostics::now() - started;
            started = diagnostics::now();
            let more = loader.step(|_| bytes).map_err(corrupt)?;
            decode_ms += diagnostics::now() - started;
            crate::js::sleep(0).await;
            if !more {
                break;
            }
        }
        let (bytes, stored_bytes) = (file.len as u64, file.stored_len);
        file.finish().await?;
        started = diagnostics::now();
        let mut index = loader.finish().map_err(corrupt)?;
        diagnostics::mark_index_load(IndexLoad {
            read_ms,
            decode_ms: decode_ms + diagnostics::now() - started,
            bytes,
            stored_bytes,
        });
        // Equal relevance orders by product line; equal relevance + product line orders by
        // latest printing; extra member books let book filters/chips see every printing (#790).
        index.configure(
            source_ranks(&self.0.catalog.sources),
            printing_recency(self.printing_orders(), &self.0.catalog.entries),
            self.0.catalog.entries.iter().flat_map(|stub| {
                stub.member_books()
                    .iter()
                    .skip(1)
                    .map(|book| (stub.id.as_str(), book.as_str()))
            }),
        );
        crate::js::sleep(0).await;
        // The first key press of a search should cost what the next ones cost.
        self.discovery().warm(&index);
        let index = Rc::new(index);
        *self.0.index.borrow_mut() = Some(index.clone());
        // "Did you mean" needs the title-word table, which takes tens of milliseconds to build and
        // a quarter of a second on a slow phone. Build it in parts a moment after the index is
        // ready, so that neither the first misspelled query nor a tap waits for all of it. A
        // correction asked for sooner builds it itself.
        let warm = index.clone();
        leptos::task::spawn_local(async move {
            // The filter chips of the results page need these lists and the first suggestions do not,
            // so they do not hold up the index.
            crate::js::sleep(0).await;
            warm.warm_filter_lists();
            crate::js::sleep(CORRECTION_WARM_DELAY_MS).await;
            let mut warmer = cast_iron_search::CorrectionWarmer::default();
            while warm.warm_corrections_step(&mut warmer) {
                crate::js::sleep(0).await;
            }
        });
        Ok(index)
    }

    pub async fn legal(&self) -> Result<Rc<LegalNotices>, LibraryError> {
        let load = read_json(&self.0.cache, &self.0.manifest, "legal.json");
        self.0.legal.get(load.map_ok(Rc::new)).await
    }

    /// Whether this library has the relation index. False for schemas 1 and 2: the screens that
    /// need it then hide their panels instead of failing.
    pub fn has_relations(&self) -> bool {
        manifest_has_file(&self.0.manifest, RELATIONS_FILE)
    }

    /// Whether the library says which entries refer to an entry.
    pub fn has_backlinks(&self) -> bool {
        manifest_has_file(&self.0.manifest, BACKLINKS_FILE)
    }

    pub fn has_spell_lists(&self) -> bool {
        manifest_has_file(&self.0.manifest, SPELL_LISTS_FILE)
    }

    pub fn has_rule_lists(&self) -> bool {
        manifest_has_file(&self.0.manifest, RULE_LISTS_FILE)
    }

    pub fn has_books(&self) -> bool {
        manifest_has_file(&self.0.manifest, BOOKS_FILE)
    }

    /// The relation index, with its inverse lookup, loaded on first use and parsed once.
    /// `Ok(None)` means that this library has no such file.
    pub async fn relations(&self) -> Result<Option<Rc<Relations>>, LibraryError> {
        self.lazy(&self.0.relations, RELATIONS_FILE, |index: RelationIndex| {
            Relations::new(index)
        })
        .await
    }

    /// The effective revision state for the current active-book selection. `None` when the
    /// library has no relation index. The first call at a selection revision reads the relation
    /// graph and the two merged revisions' printed links; every later call reuses the same value.
    pub async fn revisions(&self) -> Result<Option<Rc<EffectiveRevisions>>, LibraryError> {
        let revision = self.0.selection_revision.get_untracked();
        if let Some(state) = self.ready_revisions(revision) {
            return Ok(state);
        }
        let _turn = self.0.revisions_turn.lock().await;
        // Whoever had the turn before may have worked it out.
        if let Some(state) = self.ready_revisions(revision) {
            return Ok(state);
        }
        let keep = |state: Option<Rc<EffectiveRevisions>>| {
            *self.0.revisions.borrow_mut() = Some((revision, state.clone()));
            let loaded = self.0.revisions_loaded;
            let _ = loaded.try_update(|count| *count = count.wrapping_add(1));
            Ok(state)
        };
        let Some(relations) = self.relations().await? else {
            return keep(None);
        };
        // A merged revision names its destination in the printed body. Read only the two links
        // whose own book is active; a merge target lets the graph point the base's dependents
        // at the feat that absorbed it.
        let mut merge_targets = BTreeMap::new();
        for (revision_id, label, _) in relations.revision_edges() {
            if label != Some(RelationLabel::Merged) || !self.is_entry_active(revision_id) {
                continue;
            }
            if let Ok(entry) = self.entry(revision_id).await
                && let Some(link) = entry.links.first()
            {
                merge_targets.insert(revision_id.clone(), link.target.clone());
            }
        }
        let discovery = self.discovery();
        let state = Rc::new(EffectiveRevisions::build(
            relations,
            |id| self.is_entry_active(id),
            |id| self.stub(id).map(|stub| stub.source.clone()),
            |id| merge_targets.get(id).cloned(),
            discovery.shared_ids(),
        ));
        keep(Some(state))
    }

    /// Spell lists per class and level. `Ok(None)` for a library without `lists.json`.
    pub async fn spell_lists(&self) -> Result<Option<Rc<SpellLists>>, LibraryError> {
        if self.0.manifest.schema_version >= 9 {
            if !self.has_spell_lists() {
                return Ok(None);
            }
            let load = async {
                let packed: cast_iron_schema::compact::PackedLists =
                    read_json(&self.0.cache, &self.0.manifest, SPELL_LISTS_FILE).await?;
                let lists = packed.unpack().map_err(|message| LibraryError::Corrupt {
                    path: format!("{}/{SPELL_LISTS_FILE}", self.version()),
                    message,
                })?;
                Ok(Some(Rc::new(lists)))
            };
            return self.0.spell_lists.get(load).await;
        }
        self.lazy(
            &self.0.spell_lists,
            SPELL_LISTS_FILE,
            |lists: SpellLists| lists,
        )
        .await
    }

    /// The books in original chapter order. `Ok(None)` for a library without `books.json`.
    pub async fn books(&self) -> Result<Option<Rc<BookLookup>>, LibraryError> {
        self.lazy(&self.0.books, BOOKS_FILE, |index: BookIndex| {
            BookLookup::new(index)
        })
        .await
    }

    /// The table of old positional section addresses (`toc-2-26`) and the stable anchors they
    /// stand for. `Ok(None)` for a library without `legacy-sections.json`, which resolves an old
    /// address against its own tree (`books::resolve_legacy_anchor`).
    pub async fn legacy_sections(&self) -> Result<Option<Rc<LegacySections>>, LibraryError> {
        self.lazy(
            &self.0.legacy_sections,
            LEGACY_SECTIONS_FILE,
            |table: LegacySections| table,
        )
        .await
    }

    /// The declared class-option groups and the entries each holds. `Ok(None)` for a library
    /// without `option-groups.json`, which is every schema-3 library.
    pub async fn option_groups(&self) -> Result<Option<Rc<OptionGroupIndex>>, LibraryError> {
        self.lazy(
            &self.0.option_groups,
            OPTION_GROUPS_FILE,
            |index: OptionGroupIndex| {
                crate::facets::register_facet_titles(
                    "group",
                    index
                        .groups
                        .iter()
                        .map(|group| (group.slug.clone(), group.label.clone())),
                );
                index
            },
        )
        .await
    }

    pub async fn forms(&self) -> Result<Option<Rc<Vec<AnimalForm>>>, LibraryError> {
        self.lazy(&self.0.forms, FORMS_FILE, |forms: Vec<AnimalForm>| forms)
            .await
    }

    /// The rituals and the monster rules. `Ok(None)` for a library built before the file (#1168).
    pub async fn rule_lists(&self) -> Result<Option<Rc<RuleLists>>, LibraryError> {
        self.lazy(&self.0.rule_lists, RULE_LISTS_FILE, |lists: RuleLists| {
            lists
        })
        .await
    }

    /// An open label can fill in its catalog links as each optional read completes.
    pub fn track_stat_details(&self) {
        self.0.stat_texts_loaded.track();
        self.0.revisions_loaded.track();
    }

    /// An individual preview must never hold up navigation for a read.
    pub fn ready_stat_texts(&self) -> Option<Rc<StatTexts>> {
        self.0.stat_texts.borrow().clone().flatten()
    }

    /// Outer None means the graph is still loading. Inner None means this library has none.
    pub fn ready_revisions(&self, revision: u64) -> Option<Option<Rc<EffectiveRevisions>>> {
        self.0
            .revisions
            .borrow()
            .as_ref()
            .filter(|(of, _)| *of == revision)
            .map(|(_, state)| state.clone())
    }

    /// The printing a saved feat opens under the current book selection. While the revision
    /// graph is loading, English is safer than displaying a translation of the wrong printing.
    #[cfg(not(feature = "single-file"))]
    pub(crate) fn saved_printing(&self, id: &EntryId) -> Option<EntryId> {
        let revision = self.0.selection_revision.get();
        if self.stub(id)?.kind != EntryKind::Feat || !self.has_third_party_on() {
            return Some(id.clone());
        }
        self.0.revisions_loaded.track();
        let state = self.ready_revisions(revision)?;
        Some(
            state
                .as_ref()
                .and_then(|state| state.view().in_force(id))
                .filter(|active| active.is_revised())
                .map_or_else(|| id.clone(), |active| active.revision.clone()),
        )
    }

    /// The short texts of the terms in stat blocks, preloaded with a creature. `Ok(None)` for
    /// a library built before the file (#1155).
    pub async fn stat_texts(&self) -> Result<Option<Rc<StatTexts>>, LibraryError> {
        let result = self
            .lazy(&self.0.stat_texts, STAT_TERMS_FILE, |texts: StatTexts| {
                texts
            })
            .await;
        if result.is_ok() && self.0.stat_texts_loaded.try_get_untracked() == Some(false) {
            self.0.stat_texts_loaded.set(true);
        }
        result
    }

    /// The prerequisite line of each feat, for the rows of the feat list. `Ok(None)` for a
    /// library built before the file (#919).
    pub async fn feat_prerequisites(&self) -> Result<Option<Rc<FeatPrerequisites>>, LibraryError> {
        self.lazy(
            &self.0.feat_prerequisites,
            FEAT_PREREQUISITES_FILE,
            |index: FeatPrerequisites| index,
        )
        .await
    }

    /// The race headings with a favored class option, by class. `Ok(None)` for a library built
    /// before the file (#942).
    pub async fn favored_class_options(
        &self,
    ) -> Result<Option<Rc<FavoredClassOptions>>, LibraryError> {
        self.lazy(
            &self.0.favored_class_options,
            FAVORED_CLASS_OPTIONS_FILE,
            |index: FavoredClassOptions| index,
        )
        .await
    }

    /// The values, the standard traits and the alternate traits of each race. `Ok(None)` for a
    /// library built before the file: a race page then has no cart (#1104).
    pub async fn race_facts(&self) -> Result<Option<Rc<RaceFactsIndex>>, LibraryError> {
        self.lazy(
            &self.0.race_facts,
            RACE_FACTS_FILE,
            |index: RaceFactsIndex| index,
        )
        .await
    }

    /// The trades of archetypes and class options. A schema-6 library has `trades.json`. A
    /// schema-4 or schema-5 library has `replaces.json` instead, which holds printed names only,
    /// so its rows come back as unresolved `Replaces` trades: the Replaces line works, and no
    /// compatibility filter has a feature to compare. `Ok(None)` for a library with neither file.
    pub async fn trades(&self) -> Result<Option<Rc<TradeIndex>>, LibraryError> {
        let load = async {
            if manifest_has_file(&self.0.manifest, TRADES_FILE) {
                let parsed: TradeIndex =
                    read_json(&self.0.cache, &self.0.manifest, TRADES_FILE).await?;
                Ok(Some(Rc::new(parsed)))
            } else if manifest_has_file(&self.0.manifest, REPLACES_FILE) {
                let older: ReplacesIndex =
                    read_json(&self.0.cache, &self.0.manifest, REPLACES_FILE).await?;
                Ok(Some(Rc::new(TradeIndex::from_replaces(older))))
            } else {
                Ok(None)
            }
        };
        self.0.trades.get(load).await
    }

    /// The entries whose bodies link to `target`, or `Ok(None)` when the library has no
    /// reverse index or no row for the target. Only the target's shard is read.
    pub async fn backlinks(
        &self,
        target: &EntryId,
    ) -> Result<Option<Vec<BacklinkSource>>, LibraryError> {
        let Some(index) = self.backlink_index().await? else {
            return Ok(None);
        };
        let shard = backlink_shard(target.as_str(), index.shards);
        let rows = self.backlink_shard(shard).await?;
        Ok(rows
            .iter()
            .find(|row| &row.0 == target)
            .map(|row| row.1.clone()))
    }

    async fn backlink_index(&self) -> Result<Option<Rc<BacklinkIndex>>, LibraryError> {
        let load = async {
            if !self.has_backlinks() {
                return Ok(None);
            }
            let path = format!("{}/{BACKLINKS_FILE}", self.version());
            let bytes = read_file(&self.0.cache, &self.0.manifest, BACKLINKS_FILE).await?;
            let index = parse_backlink_index(&bytes)
                .map_err(|message| LibraryError::Corrupt { path, message })?;
            Ok(Some(Rc::new(index)))
        };
        self.0.backlinks.get(load).await
    }

    async fn backlink_shard(&self, shard: u32) -> Result<Rc<Vec<BacklinkTarget>>, LibraryError> {
        if let Some(hit) = self.0.backlink_shards.borrow_mut().get(&shard) {
            return Ok(hit);
        }
        let path = backlink_shard_path(shard);
        let parsed: Vec<BacklinkTarget> = read_json(&self.0.cache, &self.0.manifest, &path).await?;
        let parsed = Rc::new(parsed);
        self.0
            .backlink_shards
            .borrow_mut()
            .insert(shard, parsed.clone());
        Ok(parsed)
    }

    async fn lazy<T: DeserializeOwned, U>(
        &self,
        slot: &LoadOnce<Option<Rc<U>>>,
        file: &str,
        build: impl FnOnce(T) -> U,
    ) -> Result<Option<Rc<U>>, LibraryError> {
        let load = async {
            if !manifest_has_file(&self.0.manifest, file) {
                return Ok(None);
            }
            let parsed: T = read_json(&self.0.cache, &self.0.manifest, file).await?;
            Ok(Some(Rc::new(build(parsed))))
        };
        slot.get(load).await
    }

    pub async fn coverage(&self) -> Result<Rc<CoverageReport>, LibraryError> {
        let load = read_json(&self.0.cache, &self.0.manifest, "coverage.json");
        self.0.coverage.get(load.map_ok(Rc::new)).await
    }
}

/// Whether the load should show the Settings conversion notice. Only a refused transaction
/// counts; `Ok(false)` means the alias hash already matched and nothing waits for storage.
fn conversion_is_pending(result: &Result<bool, store::StoreError>) -> bool {
    result.is_err()
}

pub(crate) fn catalog_stub<'a>(catalog: &'a Catalog, id: &EntryId) -> Option<&'a EntryStub> {
    let entries = &catalog.entries;
    match entries.binary_search_by(|stub| stub.id.cmp(id)) {
        Ok(i) => Some(&entries[i]),
        // The catalog promises sorted ids; a scan keeps lookups right if that ever slips.
        Err(_) => entries.iter().find(|stub| stub.id == *id),
    }
}

fn catalog_has(catalog: &Catalog, id: &EntryId) -> bool {
    debug_assert!(
        catalog
            .entries
            .windows(2)
            .all(|pair| pair[0].id < pair[1].id),
        "catalog entries are sorted by unique id"
    );
    catalog
        .entries
        .binary_search_by(|stub| stub.id.cmp(id))
        .is_ok()
}

pub(crate) fn resolve_in(catalog: &Catalog, aliases: &AliasIndex, id: &EntryId) -> Resolution {
    if catalog_has(catalog, id) {
        return Resolution::Canonical(id.clone());
    }
    if let Some(alias) = aliases.alias(id) {
        return Resolution::Aliased {
            canonical: alias.target.clone(),
            legacy: id.clone(),
        };
    }
    if let Some(retired) = aliases.retirement(id) {
        return Resolution::Retired {
            legacy: id.clone(),
            reason: retired.reason,
        };
    }
    Resolution::Unknown(id.clone())
}

fn resolves_to_in(
    catalog: &Catalog,
    aliases: &AliasIndex,
    stored: &EntryId,
    target: &EntryId,
) -> bool {
    stored == target
        || matches!(
            resolve_in(catalog, aliases, stored),
            Resolution::Aliased { canonical, .. } if canonical == *target
        )
}

fn canonical_target_in(catalog: &Catalog, aliases: &AliasIndex, stored: &EntryId) -> EntryId {
    match resolve_in(catalog, aliases, stored) {
        Resolution::Aliased { canonical, .. } => canonical,
        _ => stored.clone(),
    }
}

/// What a selection write did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Planned {
    /// The books that the write turned on and off. It is empty when the set already matched, and
    /// then nothing was written.
    pub change: Change,
    /// The selection revision after the write: the one a change reads back as its own. Undo binds
    /// to it, and it stops describing the set as soon as any later change succeeds.
    pub revision: u64,
}

/// Holds the write slot of the selection, and frees it when dropped, however the write ends.
struct WriteSlot<'a>(&'a RefCell<bool>);

impl Drop for WriteSlot<'_> {
    fn drop(&mut self) {
        *self.0.borrow_mut() = false;
    }
}

fn is_book_disabled(disabled: &BTreeSet<String>, canonical_id: &str) -> bool {
    disabled.contains(canonical_id)
}

/// The disabled set after one update. Ids in neither list, including ids that this catalog
/// does not know, keep their state. An id in both lists ends active.
fn next_disabled(
    current: &BTreeSet<String>,
    activate: &[String],
    deactivate: &[String],
) -> BTreeSet<String> {
    let mut next = current.clone();
    next.extend(deactivate.iter().cloned());
    for id in activate {
        next.remove(id);
    }
    next
}

/// Works out one write from the stored set as it is now: what `plan` asks for, and the disabled
/// set that results. The write path calls this after it owns the write slot, so a plan never
/// starts from a set that an earlier write is about to change.
fn commit_plan(
    current: &BTreeSet<String>,
    plan: impl FnOnce(&dyn Fn(&str) -> bool) -> Change,
) -> (Change, BTreeSet<String>) {
    let change = plan(&|id| !is_book_disabled(current, id));
    let next = next_disabled(current, &change.activate, &change.deactivate);
    (change, next)
}

/// The manifest row of a library file, by the name the reader uses (its logical path).
pub(crate) fn manifest_row<'a>(
    manifest: &'a ContentManifest,
    relative: &str,
) -> Option<&'a ManifestFile> {
    let logical = format!("{}/{relative}", manifest.content_version);
    manifest
        .files
        .iter()
        .find(|file| file.logical_path() == logical)
}

/// Reads one library file by its logical path, decoded. A row without `gzip` is read as stored.
/// A row with `gzip` is decoded by the browser (`DecompressionStream`) or, when the browser has
/// none, by `miniz_oxide`. Either way the decoded length must equal `gzip.bytes`. The fallback
/// also compares the SHA-256 of the decoded bytes, because the browser's decoder checks the
/// CRC-32 itself and the fallback does not.
///
/// The bytes stay outside the WASM memory; [`read_file`] copies them in.
async fn read_file_bytes(
    cache: &Cache,
    manifest: &ContentManifest,
    relative: &str,
) -> Result<Uint8Array, LibraryError> {
    let logical = format!("{}/{relative}", manifest.content_version);
    let row =
        manifest_row(manifest, relative).ok_or_else(|| LibraryError::Missing(logical.clone()))?;
    let Some(decoded) = &row.gzip else {
        return content_cache::read(cache, &row.path)
            .await
            .map_err(LibraryError::Storage)?
            .ok_or(LibraryError::Missing(logical));
    };
    let corrupt = |message: String| LibraryError::Corrupt {
        path: logical.clone(),
        message,
    };
    let missing = || LibraryError::Missing(row.path.clone());
    let native = crate::js::gunzip_supported();
    let bytes = if native {
        content_cache::read_gunzip(cache, &row.path)
            .await
            .map_err(corrupt)?
            .ok_or_else(missing)?
    } else {
        let stored = content_cache::read(cache, &row.path)
            .await
            .map_err(LibraryError::Storage)?
            .ok_or_else(missing)?;
        // The fallback inflates into a buffer of exactly the listed size, so it checks the length
        // itself.
        let size = usize::try_from(decoded.bytes)
            .map_err(|_| corrupt("the listed size is too large".into()))?;
        let decoded = gunzip::gunzip(&stored.to_vec(), size).map_err(|e| corrupt(e.into()))?;
        Uint8Array::from(decoded.as_slice())
    };
    if u64::from(bytes.length()) != decoded.bytes {
        return Err(corrupt("the decoded size is not the listed size".into()));
    }
    if !native {
        let sha256 = crate::js::sha256_hex(&bytes)
            .await
            .map_err(LibraryError::Storage)?;
        if sha256 != decoded.sha256 {
            return Err(corrupt("the decoded file does not match its hash".into()));
        }
    }
    Ok(bytes)
}

/// A file of the library that is read from its start to its end. Where the browser can decode a
/// gzip stream, the decoded file is never in memory as a whole.
struct SequentialFile {
    logical: String,
    /// The decoded size.
    len: usize,
    /// The size in the cache.
    stored_len: u64,
    stream: crate::js::FileStream,
}

impl SequentialFile {
    async fn open(
        cache: &Cache,
        manifest: &ContentManifest,
        relative: &str,
    ) -> Result<Self, LibraryError> {
        let logical = format!("{}/{relative}", manifest.content_version);
        let row = manifest_row(manifest, relative)
            .ok_or_else(|| LibraryError::Missing(logical.clone()))?;
        let (len, stream) = match &row.gzip {
            Some(decoded) if crate::js::gunzip_supported() => {
                let stream = content_cache::stream_gunzip(cache, &row.path)
                    .await
                    .map_err(LibraryError::Storage)?
                    .ok_or_else(|| LibraryError::Missing(row.path.clone()))?;
                (decoded.bytes, stream)
            }
            _ => {
                let bytes = read_file_bytes(cache, manifest, relative).await?;
                let len = u64::from(bytes.length());
                (len, crate::js::FileStream::whole(bytes))
            }
        };
        Ok(Self {
            logical,
            len: usize::try_from(len).unwrap_or(usize::MAX),
            stored_len: row.bytes,
            stream,
        })
    }

    fn corrupt(&self, message: String) -> LibraryError {
        LibraryError::Corrupt {
            path: self.logical.clone(),
            message,
        }
    }

    /// The next `len` bytes.
    async fn take(&mut self, len: usize) -> Result<Vec<u8>, LibraryError> {
        // The size comes from the file's own header, which nothing has checked yet.
        if len > self.len {
            return Err(self.corrupt("a part is larger than the file".into()));
        }
        let part = self.stream.take(len).await;
        part.map_err(|message| self.corrupt(message))
    }

    /// Confirms that the whole file was read, and that it was not damaged.
    async fn finish(mut self) -> Result<(), LibraryError> {
        let end = self.stream.finish().await;
        end.map_err(|message| self.corrupt(message))
    }
}

/// [`read_file_bytes`] for a file that is parsed whole.
async fn read_file(
    cache: &Cache,
    manifest: &ContentManifest,
    relative: &str,
) -> Result<Vec<u8>, LibraryError> {
    read_file_bytes(cache, manifest, relative)
        .await
        .map(|bytes| bytes.to_vec())
}

/// Reads the reverse-index descriptor: valid JSON that names the format this client reads and
/// an addressable shard count. A descriptor this client cannot read is an error, and the entry
/// screen answers an error by showing no "Referenced by" panel, so the entry stays readable.
fn parse_backlink_index(bytes: &[u8]) -> Result<BacklinkIndex, String> {
    let index: BacklinkIndex = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
    index.validate()?;
    Ok(index)
}

async fn read_json<T: DeserializeOwned>(
    cache: &Cache,
    manifest: &ContentManifest,
    relative: &str,
) -> Result<T, LibraryError> {
    let bytes = read_file(cache, manifest, relative).await?;
    serde_json::from_slice(&bytes).map_err(|e| LibraryError::Corrupt {
        path: format!("{}/{relative}", manifest.content_version),
        message: e.to_string(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use cast_iron_schema::ManifestFile;

    fn ids(values: &[&str]) -> Vec<String> {
        values.iter().map(|value| value.to_string()).collect()
    }

    #[test]
    fn bulk_update_changes_only_the_listed_books_and_keeps_unknown_ids() {
        let current: BTreeSet<String> = ids(&["kept-unknown", "a"]).into_iter().collect();
        let next = next_disabled(&current, &ids(&["a"]), &ids(&["b", "c"]));
        assert_eq!(
            next.into_iter().collect::<Vec<_>>(),
            ids(&["b", "c", "kept-unknown"])
        );
        // Repeating the same update changes nothing, so the caller skips the write.
        let again = next_disabled(&current, &[], &[]);
        assert_eq!(again, current);
    }

    #[test]
    fn a_book_in_both_lists_ends_active() {
        let next = next_disabled(&BTreeSet::new(), &ids(&["a"]), &ids(&["a", "b"]));
        assert_eq!(next.into_iter().collect::<Vec<_>>(), ids(&["b"]));
    }

    /// The books of a small shelf, in the order the presets see them.
    fn shelf() -> Vec<book_presets::PresetBook<'static>> {
        use crate::views::book_tier::Tier;
        let book = |id, tier| book_presets::PresetBook {
            id,
            tier,
            third_party: false,
        };
        vec![
            book("core", Tier::Rulebooks),
            book("apg", Tier::Rulebooks),
            book("companion", Tier::PlayerCompanions),
            book("setting", Tier::CampaignSetting),
            book("path", Tier::Adventures),
        ]
    }

    fn disabled(values: &[&str]) -> BTreeSet<String> {
        values.iter().map(|value| value.to_string()).collect()
    }

    #[test]
    fn a_second_preset_is_planned_from_the_set_the_first_left() {
        let books = shelf();
        let start = BTreeSet::new();
        // Two taps in a row: Paizo Rulebooks, then Paizo Rulebooks & More.
        let (_, after_first) = commit_plan(&start, |active| {
            book_presets::plan(book_presets::Preset::PaizoRulebooks, &books, active)
        });
        assert_eq!(after_first, disabled(&["companion", "path", "setting"]));
        let (change, after_second) = commit_plan(&after_first, |active| {
            book_presets::plan(book_presets::Preset::PaizoRulebooksAndMore, &books, active)
        });
        // Exactly the second preset's books are active: nothing stray is left on or off.
        assert_eq!(after_second, disabled(&["path"]));
        assert_eq!(change.activate, ["companion", "setting"]);
        assert_eq!(change.deactivate, Vec::<String>::new());
    }

    #[test]
    fn a_plan_made_from_a_stale_set_leaves_a_stray_book() {
        // This is the race that `apply_active_plan` closes: the second plan is made while the
        // first write has not landed, so it sees every book active and activates nothing.
        let books = shelf();
        let start = BTreeSet::new();
        let stale = book_presets::plan(book_presets::Preset::PaizoRulebooksAndMore, &books, |_| {
            true
        });
        let (_, after_first) = commit_plan(&start, |active| {
            book_presets::plan(book_presets::Preset::PaizoRulebooks, &books, active)
        });
        let stale_result = next_disabled(&after_first, &stale.activate, &stale.deactivate);
        assert_ne!(stale_result, disabled(&["path"]));
        assert!(stale_result.contains("companion"));
    }

    #[test]
    fn a_plan_that_changes_nothing_writes_nothing() {
        let books = shelf();
        let current = disabled(&["companion", "path", "setting"]);
        let (change, next) = commit_plan(&current, |active| {
            book_presets::plan(book_presets::Preset::PaizoRulebooks, &books, active)
        });
        assert!(change.is_empty());
        assert_eq!(next, current);
    }

    fn manifest(files: &[&str]) -> ContentManifest {
        ContentManifest {
            schema_version: 2,
            content_version: "v1".into(),
            total_bytes: 0,
            files: files
                .iter()
                .map(|p| ManifestFile {
                    path: format!("v1/{p}"),
                    sha256: String::new(),
                    bytes: 0,
                    gzip: None,
                })
                .collect(),
            entry_count: 0,
            datasets: vec![],
            corpus_tag: None,
            corpus_date: None,
            releases: vec![],
        }
    }

    #[test]
    fn a_schema_two_library_has_none_of_the_schema_three_files() {
        let old = manifest(&["catalog.json", "legal.json", "entries/spell-000.json"]);
        for name in [
            RELATIONS_FILE,
            SPELL_LISTS_FILE,
            BOOKS_FILE,
            ALIASES_FILE,
            BACKLINKS_FILE,
        ] {
            assert!(!manifest_has_file(&old, name), "{name}");
        }
        let new = manifest(&[
            "catalog.json",
            "relations.json",
            "books.json",
            "aliases.json",
        ]);
        assert!(manifest_has_file(&new, RELATIONS_FILE));
        assert!(manifest_has_file(&new, BOOKS_FILE));
        assert!(manifest_has_file(&new, ALIASES_FILE));
        assert!(!manifest_has_file(&new, SPELL_LISTS_FILE));
        // A file of another version directory does not count.
        let mut other = manifest(&[]);
        other.files.push(ManifestFile {
            path: "v0/relations.json".into(),
            sha256: String::new(),
            bytes: 0,
            gzip: None,
        });
        assert!(!manifest_has_file(&other, RELATIONS_FILE));
    }

    #[test]
    fn book_selection_defaults_new_books_active_and_allows_zero_active() {
        let disabled = BTreeSet::new(); // missing preference means all active
        assert!(!is_book_disabled(&disabled, "new-book"));
        let disabled = BTreeSet::from(["a".to_owned(), "future".to_owned()]);
        assert!(is_book_disabled(&disabled, "a"));
        assert!(!is_book_disabled(&disabled, "new-book")); // unknown IDs are retained, new books active
        assert!(is_book_disabled(&BTreeSet::from(["a".to_owned()]), "a")); // zero active is valid
    }

    fn aliases() -> AliasIndex {
        serde_json::from_str(
            r#"{
                "format": 1,
                "legacy": {"count": 4, "sha256": ""},
                "entries": [
                    {"old": "legacy/a", "target": "ref/rule/a", "basis": "direct"},
                    {"old": "legacy/b", "target": "ref/rule/b", "basis": "derived"},
                    {"old": "legacy/b-2", "target": "ref/rule/b", "basis": "shared"}
                ],
                "retired": [
                    {"old": "legacy/retired", "reason": "no_source", "note": "no counterpart"}
                ]
            }"#,
        )
        .unwrap()
    }

    fn catalog(ids: &[&str]) -> Catalog {
        let mut entries: Vec<EntryStub> = ids
            .iter()
            .map(|id| EntryStub {
                id: EntryId::parse(*id).unwrap(),
                kind: EntryKind::Rule,
                title: id.to_string(),
                source: "s".into(),
                books: vec![],
                listed_books: vec![],
                parent: None,
                shard: "entries/rule-000.json".into(),
            })
            .collect();
        entries.sort_by(|a, b| a.id.cmp(&b.id));
        Catalog {
            sources: vec![],
            entries,
        }
    }

    fn id(value: &str) -> EntryId {
        EntryId::parse(value).unwrap()
    }

    #[test]
    fn alias_file_rejects_a_format_it_does_not_read_and_an_unsorted_map() {
        assert!(aliases().validate().is_ok());
        let mut wrong_format = aliases();
        wrong_format.format = 2;
        assert!(wrong_format.validate().is_err());
        let mut unsorted = aliases();
        unsorted.entries.swap(0, 1);
        assert!(unsorted.validate().is_err());
    }

    #[test]
    fn a_corrupt_backlink_descriptor_is_rejected_so_the_panel_stays_hidden() {
        let good = br#"{"format":1,"shards":16,"links":3,"targets":2}"#;
        assert_eq!(parse_backlink_index(good).unwrap().shards, 16);

        // Each of these makes the loader return an error, which the entry screen turns into
        // an absent panel rather than a broken page. Unparsable JSON has no path in
        // `BacklinkIndex::validate`, so the loader's parse step owns that case.
        for (case, bytes) in [
            (
                "wrong format",
                br#"{"format":2,"shards":16,"links":0,"targets":0}"#.as_slice(),
            ),
            (
                "zero shards",
                br#"{"format":1,"shards":0,"links":0,"targets":0}"#.as_slice(),
            ),
            (
                "too many shards",
                br#"{"format":1,"shards":101,"links":0,"targets":0}"#.as_slice(),
            ),
            ("unparsable json", b"{not json".as_slice()),
        ] {
            assert!(parse_backlink_index(bytes).is_err(), "{case}");
        }
    }

    #[test]
    fn only_a_refused_migration_asks_the_reader_to_wait() {
        assert!(!conversion_is_pending(&Ok(false)));
        assert!(!conversion_is_pending(&Ok(true)));
        assert!(conversion_is_pending(&Err(store::StoreError::Backend(
            "quota".into()
        ))));
    }

    #[test]
    fn catalog_lookup_uses_the_sorted_order_without_a_scan() {
        let catalog = catalog(&["ref/rule/a", "ref/rule/b", "ref/rule/c"]);
        assert!(catalog_has(&catalog, &id("ref/rule/a")));
        assert!(catalog_has(&catalog, &id("ref/rule/c")));
        assert!(!catalog_has(&catalog, &id("ref/rule/between")));
        assert!(!catalog_has(&catalog, &id("0")));
    }

    #[test]
    fn every_alias_row_of_a_sorted_catalog_resolves_to_a_catalog_target() {
        // The cutover fixture: two shared rows and one derived row name a target each, and
        // the direct row is the 1:1 control. Sortedness is what makes the target lookups
        // agree with `catalog_has`, so a many:1 row is never dropped from the merge plan.
        let catalog = catalog(&["ref/race/trait", "ref/rule/direct", "ref/rule/shared"]);
        assert!(catalog.validate().is_ok());
        let aliases: AliasIndex = serde_json::from_str(
            r#"{
                "format": 1,
                "legacy": {"count": 5, "sha256": ""},
                "entries": [
                    {"old": "legacy/direct", "target": "ref/rule/direct", "basis": "direct"},
                    {"old": "legacy/shared-a", "target": "ref/rule/shared", "basis": "shared"},
                    {"old": "legacy/shared-b", "target": "ref/rule/shared", "basis": "shared"},
                    {"old": "legacy/trait-a", "target": "ref/race/trait", "basis": "derived"},
                    {"old": "legacy/trait-b", "target": "ref/race/trait", "basis": "shared"}
                ],
                "retired": []
            }"#,
        )
        .unwrap();
        assert!(aliases.validate().is_ok());
        for (old, target) in [
            ("legacy/direct", "ref/rule/direct"),
            ("legacy/shared-a", "ref/rule/shared"),
            ("legacy/shared-b", "ref/rule/shared"),
            ("legacy/trait-a", "ref/race/trait"),
            ("legacy/trait-b", "ref/race/trait"),
        ] {
            assert!(catalog_has(&catalog, &id(target)), "{target}");
            assert_eq!(
                resolve_in(&catalog, &aliases, &id(old)),
                Resolution::Aliased {
                    canonical: id(target),
                    legacy: id(old),
                },
                "{old}"
            );
        }
    }

    #[test]
    fn resolve_returns_canonical_aliased_retired_and_unknown() {
        let aliases = aliases();
        let catalog = catalog(&["ref/rule/a", "ref/rule/b"]);
        assert_eq!(
            resolve_in(&catalog, &aliases, &id("ref/rule/a")),
            Resolution::Canonical(id("ref/rule/a"))
        );
        assert_eq!(
            resolve_in(&catalog, &aliases, &id("legacy/a")),
            Resolution::Aliased {
                canonical: id("ref/rule/a"),
                legacy: id("legacy/a"),
            }
        );
        assert_eq!(
            resolve_in(&catalog, &aliases, &id("legacy/retired")),
            Resolution::Retired {
                legacy: id("legacy/retired"),
                reason: RetirementReason::NoSource,
            }
        );
        assert_eq!(
            resolve_in(&catalog, &aliases, &id("legacy/missing")),
            Resolution::Unknown(id("legacy/missing"))
        );
    }

    #[test]
    fn resolve_is_one_step_even_if_a_map_contains_a_chain() {
        let aliases: AliasIndex = serde_json::from_str(
            r#"{
                "format": 1,
                "legacy": {"count": 2, "sha256": ""},
                "entries": [
                    {"old": "legacy/a", "target": "ref/rule/b", "basis": "direct"},
                    {"old": "legacy/b", "target": "ref/rule/c", "basis": "direct"}
                ],
                "retired": []
            }"#,
        )
        .unwrap();
        let catalog = catalog(&["ref/rule/b", "ref/rule/c"]);
        // `legacy/a` stops at `ref/rule/b`; it never follows the second row to `ref/rule/c`.
        assert_eq!(
            resolve_in(&catalog, &aliases, &id("legacy/a")),
            Resolution::Aliased {
                canonical: id("ref/rule/b"),
                legacy: id("legacy/a"),
            }
        );
    }

    #[test]
    fn a_stored_legacy_row_resolves_to_its_canonical_target() {
        let aliases = aliases();
        let catalog = catalog(&["ref/rule/a", "ref/rule/b"]);
        assert!(resolves_to_in(
            &catalog,
            &aliases,
            &id("legacy/a"),
            &id("ref/rule/a")
        ));
        // The canonical row itself counts, which is what makes the star pressed.
        assert!(resolves_to_in(
            &catalog,
            &aliases,
            &id("ref/rule/a"),
            &id("ref/rule/a")
        ));
        // Another target, a retired id, and an unknown id do not.
        assert!(!resolves_to_in(
            &catalog,
            &aliases,
            &id("legacy/a"),
            &id("ref/rule/b")
        ));
        assert!(!resolves_to_in(
            &catalog,
            &aliases,
            &id("legacy/retired"),
            &id("ref/rule/a")
        ));
        assert!(resolves_to_in(
            &catalog,
            &aliases,
            &id("legacy/retired"),
            &id("legacy/retired")
        ));
        assert!(!resolves_to_in(
            &catalog,
            &aliases,
            &id("legacy/missing"),
            &id("ref/rule/a")
        ));
    }

    #[test]
    fn canonical_target_keeps_retired_and_unknown_rows_under_their_own_id() {
        let aliases = aliases();
        let catalog = catalog(&["ref/rule/a", "ref/rule/b"]);
        assert_eq!(
            canonical_target_in(&catalog, &aliases, &id("legacy/a")),
            id("ref/rule/a")
        );
        assert_eq!(
            canonical_target_in(&catalog, &aliases, &id("legacy/retired")),
            id("legacy/retired")
        );
        assert_eq!(
            canonical_target_in(&catalog, &aliases, &id("legacy/missing")),
            id("legacy/missing")
        );
        assert_eq!(
            canonical_target_in(&catalog, &aliases, &id("ref/rule/b")),
            id("ref/rule/b")
        );
    }

    fn stub(id: &str, books: &[&str]) -> EntryStub {
        EntryStub {
            id: EntryId::parse(id).unwrap(),
            kind: EntryKind::Rule,
            title: id.to_string(),
            source: books[0].into(),
            books: if books.len() > 1 {
                books.iter().map(|book| book.to_string()).collect()
            } else {
                vec![]
            },
            listed_books: vec![],
            parent: None,
            shard: "entries/rule-000.json".into(),
        }
    }

    /// The per-book count the Books page used to compute: one catalog scan per book.
    fn naive_count(entries: &[EntryStub], book: &str) -> usize {
        entries
            .iter()
            .filter(|stub| stub.member_books().iter().any(|member| member == book))
            .count()
    }

    #[test]
    fn one_pass_book_counts_match_a_scan_per_book() {
        let entries = vec![
            stub("a/one", &["book-a"]),
            stub("a/two", &["book-a", "book-b"]),
            stub("b/one", &["book-b"]),
            stub("b/two", &["book-b", "book-a", "book-c"]),
            stub("c/one", &["book-c"]),
        ];
        let counts = membership::count_by_book(&entries);
        for book in ["book-a", "book-b", "book-c", "book-empty", "nope"] {
            assert_eq!(
                counts.get(book).copied().unwrap_or(0),
                naive_count(&entries, book),
                "{book}"
            );
        }
        assert_eq!(counts.get("book-a"), Some(&3));
        assert_eq!(counts.get("book-b"), Some(&3));
        assert_eq!(counts.get("book-c"), Some(&2));
        // An entry counts once for each book, so the total exceeds the entry count.
        assert_eq!(counts.values().sum::<usize>(), 8);
        assert!(!counts.contains_key("book-empty"));
    }
}
