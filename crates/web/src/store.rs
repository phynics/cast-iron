//! IndexedDB: the user's own state. Library files live in the Cache API, not here.
//!
//! Database `cast-iron`, version 1:
//! - `meta`: out-of-line string keys. `active_library`, `pending_install`, `theme`,
//!   `spell_density`, `update_check`, `auto_update_check`, `recent`, `continue_points` and the
//!   other `KEY_…` constants. `backup.rs` says for each one whether a backup file holds it.
//! - `bookmarks`: key path `entry_id` (see [`BookmarkKey`]).
//! - `collections`: key path `id`. Still created, never read or written: the collections
//!   feature was dropped (2026-11-16). Records in an old profile stay in place, unread.
//!
//! To change the shape, raise [`DB_VERSION`] and add an `if old_version < N` step in
//! [`stores_to_create`] and [`upgrade`]. Never edit an earlier step.

use crate::backup::{self, Device, Plan, Undo};
use crate::js;
use crate::reading_place::Place;
use crate::route::Route;
use cast_iron_schema::{AliasIndex, EntryId, EntryKind, ReleaseNotes};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::fmt;
use wasm_bindgen::prelude::*;
use web_sys::{
    IdbDatabase, IdbObjectStore, IdbObjectStoreParameters, IdbTransaction, IdbTransactionMode,
};

pub const DB_NAME: &str = "cast-iron";
pub const DB_VERSION: u32 = 1;

pub const META: &str = "meta";
pub const BOOKMARKS: &str = "bookmarks";
/// Kept only so the store still exists in a new database, as in an old one.
pub const COLLECTIONS: &str = "collections";

pub const KEY_ACTIVE_LIBRARY: &str = "active_library";
/// Maintenance state for this installation only. Never included in a backup.
pub const KEY_CACHE_CLEANUP: &str = "cache_cleanup";
pub const KEY_PENDING_INSTALL: &str = "pending_install";
pub const KEY_THEME: &str = "theme";
pub const KEY_SPELL_DENSITY: &str = "spell_density";
pub const KEY_DISABLED_BOOKS: &str = "disabled_books";
pub const KEY_BOOK_DEFAULTS: &str = crate::book_presets::DEFAULTS_KEY;
/// The third-party book ids that the profile has already seen. A book that is not in this set
/// arrived with a library update, so it starts disabled (#189).
pub const KEY_KNOWN_THIRD_PARTY: &str = "known_third_party";
/// The one-time third-party notice: `pending` queues it for Home, `shown` retires it.
pub const KEY_THIRD_PARTY_NOTICE: &str = "third_party_notice";
pub const THIRD_PARTY_NOTICE_PENDING: &str = "pending";
pub const THIRD_PARTY_NOTICE_SHOWN: &str = "shown";
pub const KEY_RECENT: &str = "recent";
/// One continue point per book, newest first. See [`ContinuePoint`].
pub const KEY_CONTINUE_POINTS: &str = "continue_points";
pub const KEY_RECENT_SEARCHES: &str = "recent_searches";
pub const KEY_SAVED_SEARCHES: &str = "saved_searches";
pub const KEY_ID_MIGRATION: &str = "id_migration";
/// Set once the stored disabled set has been read under the merged book ids. A book source id
/// can change while an install keeps its stored choices; this marker makes that rewrite happen
/// once, not on every load.
pub const KEY_BOOK_SOURCE_MIGRATION: &str = "book_source_migration";
pub const KEY_UPDATE_CHECK: &str = "update_check";
pub const KEY_AUTO_UPDATE_CHECK: &str = "auto_update_check";
/// The launches and the last install that Settings, Diagnostics shows (#423). Local only.
pub const KEY_DIAGNOSTICS: &str = "diagnostics";
/// The saved work of the tools, one text record each. The first name is from version 1.0, which
/// saved only weapons.
pub const KEY_ATTACK_ROUTINE: &str = "attack_routine_weapons";
pub const KEY_SPELLCASTING: &str = "spellcasting_worksheet";
pub const KEY_FRACTIONAL_BONUSES: &str = "fractional_bonuses";
pub const KEY_ENCOUNTER_BUILDER: &str = "tool:encounter_builder";
/// The alternate racial traits that the reader picked on the race pages (#1104).
pub const KEY_RACIAL_TRAITS: &str = "tool:racial_traits";
/// The key of a later tool is this and the name that the tool has in a backup file, so that an app
/// from before the tool can keep its record (`backup.rs`).
pub const TOOL_PREFIX: &str = "tool:";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StoreError {
    Backend(String),
    /// The browser dropped the connection, and it could not be opened again. Only a reload helps.
    Lost,
}

impl fmt::Display for StoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            StoreError::Backend(message) => write!(f, "local storage error: {message}"),
            StoreError::Lost => {
                f.write_str("The browser closed the storage connection. Reload the page.")
            }
        }
    }
}

impl std::error::Error for StoreError {}

impl From<JsValue> for StoreError {
    fn from(value: JsValue) -> Self {
        StoreError::Backend(js::describe(&value))
    }
}

impl From<serde_wasm_bindgen::Error> for StoreError {
    fn from(error: serde_wasm_bindgen::Error) -> Self {
        StoreError::Backend(error.to_string())
    }
}

type Result<T> = std::result::Result<T, StoreError>;

// ---- Records ----------------------------------------------------------------------------

/// The library that the reader uses. This record alone says that a library is ready.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ActiveLibrary {
    pub content_version: String,
    pub schema_version: u32,
    pub entry_count: u32,
    pub total_bytes: u64,
    /// Milliseconds since the Unix epoch.
    pub activated_at: f64,
    /// An explicitly refreshed manifest, verified before this pointer was saved.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub refreshed_manifest: Option<String>,
}

/// Set when a download starts and cleared on activation. It lets the next launch say
/// that an install was interrupted.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PendingInstall {
    pub content_version: String,
    pub started_at: f64,
    /// How many files the version has, so a paused update can say how far it got. Zero when the
    /// marker is from an older release.
    #[serde(default)]
    pub files_total: u32,
}

/// The last library update check: when it ran, and the newest manifest it saw. It survives a
/// reload and works offline, so the header pip and the Settings row do not wait for a network
/// answer.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct UpdateCheckRecord {
    /// Milliseconds since the Unix epoch.
    pub last_checked: f64,
    /// The `content_version` of the manifest the check read, when it read one.
    #[serde(default)]
    pub known_version: Option<String>,
    /// What the update to that library downloads, so Settings can name it after a reload.
    #[serde(default)]
    pub known_bytes: u64,
    /// Display metadata only. A fresh manifest is still required before downloading.
    #[serde(default)]
    pub known_label: Option<String>,
    /// The version tag of its rules. Settings compares it with the installed one.
    #[serde(default)]
    pub known_tag: Option<String>,
    /// What that library and the ones before it changed, so Settings shows it after a reload and
    /// offline.
    #[serde(default)]
    pub known_notes: Vec<ReleaseNotes>,
    /// The app build, its shell hash, that made the last check that got an answer. A record
    /// without it counts as another build's.
    #[serde(default)]
    pub build: Option<String>,
}

/// A whole entry keeps its original IndexedDB string key. A heading adds its exact
/// route anchor after a separator forbidden in EntryId. An older app skips these
/// rows rather than reading them as stars of the parent.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct BookmarkKey {
    pub id: EntryId,
    pub anchor: Option<String>,
}

impl From<EntryId> for BookmarkKey {
    fn from(id: EntryId) -> Self {
        Self { id, anchor: None }
    }
}

impl TryFrom<String> for BookmarkKey {
    type Error = &'static str;

    fn try_from(key: String) -> std::result::Result<Self, Self::Error> {
        let (id, anchor) = match key.split_once('#') {
            Some((_, "")) => return Err("empty heading anchor"),
            Some((id, anchor)) => (id, Some(anchor.to_string())),
            None => (key.as_str(), None),
        };
        Ok(Self {
            id: EntryId::parse(id).map_err(|_| "invalid bookmark id")?,
            anchor,
        })
    }
}

impl From<BookmarkKey> for String {
    fn from(key: BookmarkKey) -> Self {
        match key.anchor {
            Some(anchor) => format!("{}#{anchor}", key.id),
            None => key.id.into(),
        }
    }
}

impl BookmarkKey {
    pub fn with_id(&self, id: EntryId) -> Self {
        Self {
            id,
            anchor: self.anchor.clone(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Bookmark {
    #[serde(rename = "entry_id")]
    pub key: BookmarkKey,
    /// The title when bookmarked, so the list still reads if a later library drops the entry.
    pub title_snapshot: String,
    pub kind: EntryKind,
    pub added_at: f64,
}

impl Bookmark {
    pub fn new(
        key: impl Into<BookmarkKey>,
        title: impl Into<String>,
        kind: EntryKind,
        now: f64,
    ) -> Self {
        Self {
            key: key.into(),
            title_snapshot: title.into(),
            kind,
            added_at: now,
        }
    }
}
/// One recently viewed entry. Newest first in the stored list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Recent {
    pub id: EntryId,
    pub title: String,
}

/// Where a reader stopped inside one book. The book is the source, so a reader can continue a
/// different place in each book; the list keeps the most recently read book first.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ContinuePoint {
    pub source: String,
    pub entry_id: EntryId,
    /// Milliseconds since the Unix epoch.
    pub read_at: f64,
    /// Where the reader left the entry (#921). `None` is the top. A record from before the field
    /// has none, and a release that does not know it reads the record without it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub place: Option<Place>,
    /// The section of the chapter page that they read, when it was not the entry's own page (#1184).
    /// A release that does not know it opens the entry.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chapter: Option<ChapterStop>,
}

/// A place on a chapter page.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ChapterStop {
    pub chapter: String,
    /// The anchor of the section.
    pub anchor: String,
}

impl ContinuePoint {
    /// The page that Continue reading opens.
    pub fn route(&self) -> Route {
        match &self.chapter {
            Some(stop) => Route::BookChapter {
                source: self.source.clone(),
                chapter: stop.chapter.clone(),
                anchor: Some(stop.anchor.clone()),
            },
            None => Route::entry_in_book(self.entry_id.clone(), self.source.clone()),
        }
    }
}

/// Newest first, with the source as a stable tie-break.
pub fn sort_continue_points(points: &mut [ContinuePoint]) {
    cast_iron_sort::sort_by(points, |a, b| {
        b.read_at
            .total_cmp(&a.read_at)
            .then_with(|| a.source.cmp(&b.source))
    });
}

/// Records that the reader reached `entry_id` in `source` at `read_at`. One point per book: an
/// older point for the same book is replaced, and the list stays newest first. Re-reading a book
/// moves it to the front instead of adding a second row. A visit to the entry that the point already
/// names keeps its place, which is only replaced when the reader leaves (#921).
pub fn upsert_continue_point(
    points: &mut Vec<ContinuePoint>,
    source: &str,
    entry_id: EntryId,
    read_at: f64,
) {
    let place = place_of(points, source, &entry_id).and_then(Option::take);
    points.retain(|point| point.source != source);
    points.push(ContinuePoint {
        source: source.to_string(),
        entry_id,
        read_at,
        place,
        chapter: None,
    });
    sort_continue_points(points);
}

/// The place of the point that names this entry in this book. `None` when the book has no point, or
/// the reader has gone on to another entry since.
fn place_of<'a>(
    points: &'a mut [ContinuePoint],
    source: &str,
    entry_id: &EntryId,
) -> Option<&'a mut Option<Place>> {
    points
        .iter_mut()
        .find(|point| point.source == source && point.entry_id == *entry_id)
        .map(|point| &mut point.place)
}

/// The most recently read book, or `None` when no book has a point. The newest time wins; the
/// source name breaks a tie so the answer never depends on the stored order.
pub fn latest_continue_point(points: &[ContinuePoint]) -> Option<&ContinuePoint> {
    points.iter().max_by(|a, b| {
        a.read_at
            .total_cmp(&b.read_at)
            .then_with(|| b.source.cmp(&a.source))
    })
}

/// Resolves every stored point through `resolve`, which returns the canonical id when the entry
/// still exists. A point whose entry is gone is dropped; an alias takes its target's id. A
/// retired book source is mapped to the book that now holds it. The result keeps one point per
/// book, newest first, so the newest point wins when both old ids were stored.
///
/// `keep` answers for the resolved entry id and the resolved book id. A point it rejects is
/// skipped before its book is marked as seen, so an older point of the same book (stored under
/// a retired id) still shows when the newest one is stale (#543).
pub fn resolve_continue_points(
    points: &[ContinuePoint],
    resolve: impl Fn(&EntryId) -> Option<EntryId>,
    keep: impl Fn(&EntryId, &str) -> bool,
) -> Vec<ContinuePoint> {
    let mut seen = std::collections::BTreeSet::new();
    let mut out = Vec::new();
    for point in points {
        let Some(entry_id) = resolve(&point.entry_id) else {
            continue;
        };
        let source = crate::book_source::aliased_book_source(&point.source).to_string();
        if !keep(&entry_id, &source) || !seen.insert(source.clone()) {
            continue;
        }
        out.push(ContinuePoint {
            source,
            entry_id,
            read_at: point.read_at,
            place: point.place.clone(),
            chapter: point.chapter.clone(),
        });
    }
    sort_continue_points(&mut out);
    out
}

/// The once-per-alias-map marker. The value is the hash of `aliases.json`, not the content
/// version, because the map is append-only and a new alias can make an old id resolvable.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IdMigration {
    pub aliases_sha256: String,
}

/// Newest bookmark first, with the entry id as a tie-break so the order is stable.
pub fn sort_bookmarks(bookmarks: &mut [Bookmark]) {
    cast_iron_sort::sort_by(bookmarks, |a, b| {
        b.added_at
            .total_cmp(&a.added_at)
            .then_with(|| a.key.cmp(&b.key))
    });
}

// ---- Schema and migrations ---------------------------------------------------------------

pub struct StoreSpec {
    pub name: &'static str,
    pub key_path: Option<&'static str>,
}

const STORES_V1: [StoreSpec; 3] = [
    StoreSpec {
        name: META,
        key_path: None,
    },
    StoreSpec {
        name: BOOKMARKS,
        key_path: Some("entry_id"),
    },
    StoreSpec {
        name: COLLECTIONS,
        key_path: Some("id"),
    },
];

/// The object stores that an upgrade from `old_version` must create. `0` means a new database.
pub fn stores_to_create(old_version: u32) -> Vec<&'static StoreSpec> {
    let mut stores = Vec::new();
    if old_version < 1 {
        stores.extend(STORES_V1.iter());
    }
    // if old_version < 2 { stores.extend(STORES_V2.iter()); }
    stores
}

fn upgrade(db: &IdbDatabase, old_version: u32, _transaction: &IdbTransaction) -> Result<()> {
    for spec in stores_to_create(old_version) {
        match spec.key_path {
            Some(key_path) => {
                let params = IdbObjectStoreParameters::new();
                params.set_key_path(&JsValue::from_str(key_path));
                db.create_object_store_with_optional_parameters(spec.name, &params)?;
            }
            None => {
                db.create_object_store(spec.name)?;
            }
        }
    }
    // Later versions: migrate records here with `_transaction.object_store(..)`, keyed on `old_version`.
    Ok(())
}

// ---- Connection and transactions ----------------------------------------------------------

thread_local! {
    static DB: RefCell<Option<IdbDatabase>> = const { RefCell::new(None) };
    static OPENED: Cell<bool> = const { Cell::new(false) };
    static LOST: Cell<bool> = const { Cell::new(false) };
}

/// Whether the latest transaction could not be started on a connection that had worked before. A
/// tool then offers a reload, because a retry has nothing else to try.
pub fn connection_lost() -> bool {
    LOST.get()
}

async fn database() -> Result<IdbDatabase> {
    if let Some(db) = DB.with(|db| db.borrow().clone()) {
        return Ok(db);
    }
    let on_upgrade = Closure::once_into_js(
        move |db: IdbDatabase,
              old_version: u32,
              transaction: IdbTransaction|
              -> std::result::Result<(), JsValue> {
            upgrade(&db, old_version, &transaction).map_err(|e| JsValue::from_str(&e.to_string()))
        },
    );
    let db: IdbDatabase = js::idb_open(DB_NAME, DB_VERSION, on_upgrade.unchecked_ref())
        .await?
        .dyn_into()?;
    // Another tab may need to upgrade later: step aside. The browser can also close the
    // connection by itself. The next transaction opens another one.
    let close = db.clone();
    let on_close = Closure::<dyn FnMut()>::new(move || {
        close.close();
        DB.with(|db| *db.borrow_mut() = None);
    });
    db.set_onversionchange(Some(on_close.as_ref().unchecked_ref()));
    db.set_onclose(Some(on_close.as_ref().unchecked_ref()));
    on_close.forget();
    OPENED.set(true);
    DB.with(|slot| *slot.borrow_mut() = Some(db.clone()));
    Ok(db)
}

/// One transaction. The `done` promise exists before any request, so no outcome is missed.
struct Tx {
    tx: IdbTransaction,
    done: js_sys::Promise,
}

impl Tx {
    /// Starts a transaction. When that fails, the connection is opened again, once: no request
    /// has been made yet, so nothing can happen twice.
    async fn begin(stores: &[&str], write: bool) -> Result<Tx> {
        if crate::single_file::storage_off() {
            return Err(StoreError::Backend("Session-only reading".into()));
        }
        let mut tx = Tx::start(stores, write).await;
        if tx.is_err() {
            if let Some(db) = DB.with(|db| db.borrow_mut().take()) {
                db.close();
            }
            tx = Tx::start(stores, write).await;
        }
        let lost = tx.is_err() && OPENED.get();
        LOST.set(lost);
        if lost { Err(StoreError::Lost) } else { tx }
    }

    async fn start(stores: &[&str], write: bool) -> Result<Tx> {
        let db = database().await?;
        let names = js_sys::Array::new();
        for name in stores {
            names.push(&JsValue::from_str(name));
        }
        let mode = if write {
            IdbTransactionMode::Readwrite
        } else {
            IdbTransactionMode::Readonly
        };
        let tx = db.transaction_with_str_sequence_and_mode(&names, mode)?;
        let done = js::idb_tx_done(&tx);
        Ok(Tx { tx, done })
    }

    fn store(&self, name: &str) -> Result<IdbObjectStore> {
        Ok(self.tx.object_store(name)?)
    }

    /// Takes back what the transaction wrote.
    fn abort(&self) {
        let _ = self.tx.abort();
    }

    /// Waits for the commit. Dropping the transaction without this loses the failure signal.
    async fn finish(self) -> Result<()> {
        wasm_bindgen_futures::JsFuture::from(self.done).await?;
        Ok(())
    }
}

async fn request(request: Result<web_sys::IdbRequest>) -> Result<JsValue> {
    Ok(js::idb_request(&request?).await?)
}

fn to_js<T: Serialize>(value: &T) -> Result<JsValue> {
    Ok(value.serialize(&serde_wasm_bindgen::Serializer::json_compatible())?)
}

/// Decodes a record, or `None` for a missing key (`undefined`).
fn from_js<T: DeserializeOwned>(value: JsValue) -> Result<Option<T>> {
    if value.is_undefined() || value.is_null() {
        return Ok(None);
    }
    Ok(Some(serde_wasm_bindgen::from_value(value)?))
}

/// Decodes every record in an array. A record that no longer parses is skipped, not fatal.
fn from_js_all<T: DeserializeOwned>(array: JsValue) -> Vec<T> {
    js_sys::Array::from(&array)
        .iter()
        .filter_map(|item| serde_wasm_bindgen::from_value(item).ok())
        .collect()
}

// ---- meta -----------------------------------------------------------------------------------

pub async fn get_meta<T: DeserializeOwned>(key: &str) -> Result<Option<T>> {
    let tx = Tx::begin(&[META], false).await?;
    let store = tx.store(META)?;
    let value = request(store.get(&JsValue::from_str(key)).map_err(Into::into)).await?;
    tx.finish().await?;
    from_js(value)
}

pub async fn set_meta<T: Serialize>(key: &str, value: &T) -> Result<()> {
    let value = to_js(value)?;
    let tx = Tx::begin(&[META], true).await?;
    let store = tx.store(META)?;
    request(
        store
            .put_with_key(&value, &JsValue::from_str(key))
            .map_err(Into::into),
    )
    .await?;
    tx.finish().await
}

/// Reads, changes and writes one `meta` record in a single transaction, so that two tabs cannot
/// interleave their reads and writes. A record that no longer decodes counts as missing.
pub async fn update_meta<T, R>(key: &str, change: impl FnOnce(Option<T>) -> (T, R)) -> Result<R>
where
    T: Serialize + DeserializeOwned,
{
    let tx = Tx::begin(&[META], true).await?;
    let store = tx.store(META)?;
    let current = request(store.get(&JsValue::from_str(key)).map_err(Into::into)).await?;
    let (next, result) = change(from_js(current).unwrap_or(None));
    let value = to_js(&next)?;
    request(
        store
            .put_with_key(&value, &JsValue::from_str(key))
            .map_err(Into::into),
    )
    .await?;
    tx.finish().await?;
    Ok(result)
}

/// Applies a change to a user record only if it still matches the reader's snapshot. Else it writes
/// nothing and gives the stored text, `Some(None)` for no record.
pub async fn compare_meta(
    key: &str,
    expected: Option<&str>,
    next: &str,
) -> Result<Option<Option<String>>> {
    let tx = Tx::begin(&[META], true).await?;
    let compared = async {
        let store = tx.store(META)?;
        let key = JsValue::from_str(key);
        let value = request(store.get(&key).map_err(Into::into)).await?;
        let current: Option<String> = from_js(value)?;
        if current.as_deref() != expected {
            return Ok(Some(current));
        }
        request(
            store
                .put_with_key(&JsValue::from_str(next), &key)
                .map_err(Into::into),
        )
        .await?;
        Ok(None)
    }
    .await;
    let committed = tx.finish().await;
    compared.and_then(|other| committed.map(|()| other))
}

// Keep the complete pack and preference together as a structured clone of typed byte arrays.
#[cfg(not(feature = "single-file"))]
pub(crate) async fn rules_language_record() -> Result<JsValue> {
    let tx = Tx::begin(&[META], false).await?;
    let store = tx.store(META)?;
    let value = request(
        store
            .get(&JsValue::from_str("rules_language"))
            .map_err(Into::into),
    )
    .await?;
    tx.finish().await?;
    Ok(value)
}

#[cfg(not(feature = "single-file"))]
pub(crate) enum RulesLanguageWrite {
    Saved,
    PackChanged,
    LibraryChanged(Option<ActiveLibrary>),
}

#[cfg(not(feature = "single-file"))]
pub(crate) async fn write_rules_language(
    english: &ActiveLibrary,
    expected: Option<&str>,
    next: Option<&js_sys::Array>,
) -> Result<RulesLanguageWrite> {
    let tx = Tx::begin(&[META], true).await?;
    all_or_nothing(tx, async |tx| {
        let store = tx.store(META)?;
        let current: Option<ActiveLibrary> = from_js(
            request(
                store
                    .get(&JsValue::from_str(KEY_ACTIVE_LIBRARY))
                    .map_err(Into::into),
            )
            .await?,
        )?;
        if current.as_ref() != Some(english) {
            return Ok(RulesLanguageWrite::LibraryChanged(current));
        }

        let key = JsValue::from_str("rules_language");
        let current = request(store.get(&key).map_err(Into::into)).await?;
        let token = current
            .dyn_ref::<js_sys::Array>()
            .and_then(|array| array.get(0).as_string());
        if token.as_deref() != expected {
            return Ok(RulesLanguageWrite::PackChanged);
        }
        let change = match next {
            Some(next) => store.put_with_key(next, &key),
            None => store.delete(&key),
        };
        request(change.map_err(Into::into)).await?;
        Ok(RulesLanguageWrite::Saved)
    })
    .await
}

pub async fn remove_meta(key: &str) -> Result<()> {
    let tx = Tx::begin(&[META], true).await?;
    let store = tx.store(META)?;
    request(store.delete(&JsValue::from_str(key)).map_err(Into::into)).await?;
    tx.finish().await
}

pub async fn active_library() -> Result<Option<ActiveLibrary>> {
    get_meta(KEY_ACTIVE_LIBRARY).await
}

pub async fn pending_install() -> Result<Option<PendingInstall>> {
    get_meta(KEY_PENDING_INSTALL).await
}

pub async fn set_pending_install(pending: &PendingInstall) -> Result<()> {
    set_meta(KEY_PENDING_INSTALL, pending).await
}

pub async fn clear_pending_install() -> Result<()> {
    remove_meta(KEY_PENDING_INSTALL).await
}

/// Makes a verified library the active one, and clears the pending marker, in one transaction.
///
/// A profile that has no active library and no book-defaults marker is new, so the same
/// transaction marks it for the first-run book default (`book_presets::defaults_action`). A
/// profile that already had a library, as every profile from before the default existed has,
/// gets no marker and keeps its active set.
pub async fn activate_library(library: &ActiveLibrary) -> Result<()> {
    let value = to_js(library)?;
    let tx = Tx::begin(&[META], true).await?;
    let store = tx.store(META)?;
    let previous = request(
        store
            .get(&JsValue::from_str(KEY_ACTIVE_LIBRARY))
            .map_err(Into::into),
    )
    .await?;
    let marker = request(
        store
            .get(&JsValue::from_str(KEY_BOOK_DEFAULTS))
            .map_err(Into::into),
    )
    .await?;
    if previous.is_undefined() && marker.is_undefined() {
        request(
            store
                .put_with_key(
                    &JsValue::from_str(crate::book_presets::DEFAULTS_PENDING),
                    &JsValue::from_str(KEY_BOOK_DEFAULTS),
                )
                .map_err(Into::into),
        )
        .await?;
    }
    request(
        store
            .put_with_key(&value, &JsValue::from_str(KEY_ACTIVE_LIBRARY))
            .map_err(Into::into),
    )
    .await?;
    request(
        store
            .delete(&JsValue::from_str(KEY_PENDING_INSTALL))
            .map_err(Into::into),
    )
    .await?;
    tx.finish().await
}

/// Switches the manifest pointer without touching a pending download or reader data.
#[cfg(not(feature = "single-file"))]
pub(crate) async fn activate_refreshed_manifest(
    expected: &ActiveLibrary,
    refreshed: &ActiveLibrary,
) -> Result<bool> {
    let tx = Tx::begin(&[META], true).await?;
    all_or_nothing(tx, async |tx| {
        let store = tx.store(META)?;
        let key = JsValue::from_str(KEY_ACTIVE_LIBRARY);
        let current: Option<ActiveLibrary> =
            from_js(request(store.get(&key).map_err(Into::into)).await?)?;
        if current.as_ref() != Some(expected) {
            return Ok(false);
        }
        let value = to_js(refreshed)?;
        request(store.put_with_key(&value, &key).map_err(Into::into)).await?;
        Ok(true)
    })
    .await
}

pub async fn theme_preference() -> Result<Option<String>> {
    get_meta(KEY_THEME).await
}

pub async fn set_theme_preference(theme: &str) -> Result<()> {
    set_meta(KEY_THEME, &theme).await
}

/// The reader's spell-row density: `compact` or `wide` (the slug of the Expanded rows). Absent means `wide`.
pub async fn spell_density() -> Result<Option<String>> {
    get_meta(KEY_SPELL_DENSITY).await
}

pub async fn set_spell_density(density: &str) -> Result<()> {
    set_meta(KEY_SPELL_DENSITY, &density).await
}

/// Canonical book IDs hidden from discovery, or `None` when no choice was ever stored. Absent
/// means every installed book is active, except on a profile that the first-run default marks.
pub async fn stored_disabled_books() -> Result<Option<std::collections::BTreeSet<String>>> {
    get_meta(KEY_DISABLED_BOOKS).await
}

/// Reads the stored set, lets `next` work out the new one, and writes it when it differs, all in
/// one transaction: two tabs cannot write over each other's choices, however old the page is.
/// A set that does not decode is an error and stays as it is. Returns the set that is now stored.
pub async fn update_disabled_books(
    next: &mut dyn FnMut(&std::collections::BTreeSet<String>) -> std::collections::BTreeSet<String>,
) -> Result<std::collections::BTreeSet<String>> {
    let tx = Tx::begin(&[META], true).await?;
    let store = tx.store(META)?;
    let key = JsValue::from_str(KEY_DISABLED_BOOKS);
    let value = request(store.get(&key).map_err(Into::into)).await?;
    let stored: std::collections::BTreeSet<String> = from_js(value)?.unwrap_or_default();
    let next = next(&stored);
    if next != stored {
        request(store.put_with_key(&to_js(&next)?, &key).map_err(Into::into)).await?;
    }
    tx.finish().await?;
    Ok(next)
}

pub async fn set_disabled_books(ids: &std::collections::BTreeSet<String>) -> Result<()> {
    set_meta(KEY_DISABLED_BOOKS, ids).await
}

/// Rewrites the stored disabled set once and records the marker in the same transaction.
/// Returns the set to use now, or `None` when the profile never stored a choice. The caller
/// runs this only when the installed library no longer has the retired tree.
pub async fn settle_book_source_migration(
    stored: Option<&std::collections::BTreeSet<String>>,
) -> Result<Option<std::collections::BTreeSet<String>>> {
    let migrated = stored.map(crate::book_source::migrate_disabled_books);
    let tx = Tx::begin(&[META], true).await?;
    let store = tx.store(META)?;
    if let Some(migrated) = &migrated
        && stored != Some(migrated)
    {
        request(
            store
                .put_with_key(&to_js(migrated)?, &JsValue::from_str(KEY_DISABLED_BOOKS))
                .map_err(Into::into),
        )
        .await?;
    }
    request(
        store
            .put_with_key(
                &JsValue::from_bool(true),
                &JsValue::from_str(KEY_BOOK_SOURCE_MIGRATION),
            )
            .map_err(Into::into),
    )
    .await?;
    tx.finish().await?;
    Ok(migrated)
}

pub async fn set_known_third_party(ids: &std::collections::BTreeSet<String>) -> Result<()> {
    set_meta(KEY_KNOWN_THIRD_PARTY, ids).await
}

/// The one-time third-party notice: absent when it never applied, `pending` until Home shows
/// it, `shown` after that.
pub async fn third_party_notice() -> Result<Option<String>> {
    get_meta(KEY_THIRD_PARTY_NOTICE).await
}

/// Queues the notice for the next Home mount. Called by the load that turns third-party books
/// off for an existing profile.
pub async fn queue_third_party_notice() -> Result<()> {
    set_meta(KEY_THIRD_PARTY_NOTICE, &THIRD_PARTY_NOTICE_PENDING).await
}

/// Retires the notice after Home has shown it, so it appears once.
pub async fn settle_third_party_notice() -> Result<()> {
    set_meta(KEY_THIRD_PARTY_NOTICE, &THIRD_PARTY_NOTICE_SHOWN).await
}

/// Steady-state boot metadata read in one readonly `META` transaction (#795).
#[derive(Debug, Default)]
pub struct BootMeta {
    pub book_defaults_marker: Option<String>,
    pub disabled_books: Option<std::collections::BTreeSet<String>>,
    pub book_source_migration_done: bool,
    pub known_third_party: Option<std::collections::BTreeSet<String>>,
    pub id_migration_sha256: Option<String>,
}

impl BootMeta {
    /// What a new profile holds, for a browser that keeps nothing.
    pub fn new_profile() -> Self {
        Self {
            book_defaults_marker: Some(crate::book_presets::DEFAULTS_PENDING.to_string()),
            book_source_migration_done: true,
            ..Self::default()
        }
    }
}

/// Reads all steady-state boot metadata keys in a single readonly IndexedDB transaction (#795).
pub async fn boot_meta() -> Result<BootMeta> {
    let tx = Tx::begin(&[META], false).await?;
    let store = tx.store(META)?;
    let r_defaults = store.get(&JsValue::from_str(KEY_BOOK_DEFAULTS))?;
    let r_disabled = store.get(&JsValue::from_str(KEY_DISABLED_BOOKS))?;
    let r_migrated = store.get(&JsValue::from_str(KEY_BOOK_SOURCE_MIGRATION))?;
    let r_third = store.get(&JsValue::from_str(KEY_KNOWN_THIRD_PARTY))?;
    let r_id_mig = store.get(&JsValue::from_str(KEY_ID_MIGRATION))?;

    let book_defaults_marker = from_js(request(Ok(r_defaults)).await?)?;
    let disabled_books = from_js(request(Ok(r_disabled)).await?)?;
    let book_source_migration_done =
        from_js::<bool>(request(Ok(r_migrated)).await?)?.unwrap_or(false);
    let known_third_party = from_js(request(Ok(r_third)).await?)?;
    let id_migration_sha256 =
        from_js::<IdMigration>(request(Ok(r_id_mig)).await?)?.map(|m| m.aliases_sha256);
    Ok(BootMeta {
        book_defaults_marker,
        disabled_books,
        book_source_migration_done,
        known_third_party,
        id_migration_sha256,
    })
}

/// Settles the first-run book default in one transaction: writes `disabled` when there is one,
/// and marks the default done, so a crash between the two cannot leave a half-applied default.
pub async fn settle_book_defaults(
    disabled: Option<&std::collections::BTreeSet<String>>,
) -> Result<()> {
    let tx = Tx::begin(&[META], true).await?;
    let store = tx.store(META)?;
    if let Some(disabled) = disabled {
        request(
            store
                .put_with_key(&to_js(disabled)?, &JsValue::from_str(KEY_DISABLED_BOOKS))
                .map_err(Into::into),
        )
        .await?;
    }
    request(
        store
            .put_with_key(
                &JsValue::from_str(crate::book_presets::DEFAULTS_SETTLED),
                &JsValue::from_str(KEY_BOOK_DEFAULTS),
            )
            .map_err(Into::into),
    )
    .await?;
    tx.finish().await
}

pub async fn update_check() -> Result<Option<UpdateCheckRecord>> {
    get_meta(KEY_UPDATE_CHECK).await
}

pub async fn set_update_check(record: &UpdateCheckRecord) -> Result<()> {
    set_meta(KEY_UPDATE_CHECK, record).await
}

/// Whether the automatic update check is on. An absent value is on: that is the owner's
/// default, and a device that never touched the switch keeps it. A read that fails says nothing
/// about the choice, and the caller must not check.
pub async fn auto_update_check_enabled() -> Result<bool> {
    Ok(get_meta::<bool>(KEY_AUTO_UPDATE_CHECK)
        .await?
        .unwrap_or(true))
}

pub async fn set_auto_update_check(enabled: bool) -> Result<()> {
    set_meta(KEY_AUTO_UPDATE_CHECK, &enabled).await
}

/// Every stored continue point, newest first.
pub async fn continue_points() -> Result<Vec<ContinuePoint>> {
    let mut points = get_meta::<Vec<ContinuePoint>>(KEY_CONTINUE_POINTS)
        .await?
        .unwrap_or_default();
    sort_continue_points(&mut points);
    Ok(points)
}

/// What `record_continue_point` did.
#[derive(Debug, Clone, PartialEq)]
pub enum ContinueWrite {
    Recorded,
    /// The Reader's library is not the active one: nothing was written. The active record at the
    /// time of the check, when there is one, is what the Reader must open.
    Stale(Option<ActiveLibrary>),
}

/// Whether a Reader that opened `version` still shows the active library. A point recorded
/// from a replaced library would name entries and book membership the active one may not have.
pub fn reader_is_current(active: Option<&ActiveLibrary>, version: &str) -> bool {
    active.is_some_and(|active| active.content_version == version)
}

/// Records a visit inside a book in one transaction, so two quick visits cannot drop each
/// other's point the way a separate read and write could. `version` is the content version of
/// the library the Reader shows. The same transaction compares it with `active_library`, so a
/// tab that kept its old catalog after another tab activated a replacement writes nothing
/// (#725).
pub async fn record_continue_point(
    source: &str,
    entry_id: &EntryId,
    read_at: f64,
    version: &str,
) -> Result<ContinueWrite> {
    let (source, entry_id) = (source.to_string(), entry_id.clone());
    edit_continue_points(
        version,
        Box::new(move |points| upsert_continue_point(points, &source, entry_id, read_at)),
    )
    .await
}

/// Records that the reader stopped at a section of a chapter page (#1184). `entry_id` is the entry
/// that the section prints.
pub async fn record_chapter_point(
    source: &str,
    entry_id: &EntryId,
    stop: ChapterStop,
    read_at: f64,
    version: &str,
) -> Result<ContinueWrite> {
    let (source, entry_id) = (source.to_string(), entry_id.clone());
    edit_continue_points(
        version,
        Box::new(move |points| {
            upsert_continue_point(points, &source, entry_id, read_at);
            if let Some(point) = points.iter_mut().find(|point| point.source == source) {
                (point.place, point.chapter) = (None, Some(stop));
            }
        }),
    )
    .await
}

/// Records where the reader left `entry_id` in `source` (#921). It changes nothing when that is no
/// longer the book's point: the reader has cleared it or opened another entry of the book.
pub async fn record_place(
    source: &str,
    entry_id: &EntryId,
    place: Option<Place>,
    version: &str,
) -> Result<ContinueWrite> {
    let (source, entry_id) = (source.to_string(), entry_id.clone());
    edit_continue_points(
        version,
        Box::new(move |points| {
            if let Some(stored) = place_of(points, &source, &entry_id) {
                *stored = place;
            }
        }),
    )
    .await
}

type PointsEdit = Box<dyn FnOnce(&mut Vec<ContinuePoint>)>;

/// Changes the stored points in one transaction, unless the Reader's library is not the active one.
async fn edit_continue_points(version: &str, edit: PointsEdit) -> Result<ContinueWrite> {
    let tx = Tx::begin(&[META], true).await?;
    let store = tx.store(META)?;
    let active = from_js::<ActiveLibrary>(
        request(
            store
                .get(&JsValue::from_str(KEY_ACTIVE_LIBRARY))
                .map_err(Into::into),
        )
        .await?,
    )
    .ok()
    .flatten();
    if !reader_is_current(active.as_ref(), version) {
        tx.finish().await?;
        return Ok(ContinueWrite::Stale(active));
    }
    let stored = from_js::<Vec<ContinuePoint>>(
        request(
            store
                .get(&JsValue::from_str(KEY_CONTINUE_POINTS))
                .map_err(Into::into),
        )
        .await?,
    )?
    .unwrap_or_default();
    let mut points = stored;
    edit(&mut points);
    request(
        store
            .put_with_key(&to_js(&points)?, &JsValue::from_str(KEY_CONTINUE_POINTS))
            .map_err(Into::into),
    )
    .await?;
    tx.finish().await?;
    Ok(ContinueWrite::Recorded)
}

/// Removes every continue point, so Clear on the Search page also forgets where the reader stopped.
pub async fn clear_continue_points() -> Result<()> {
    remove_meta(KEY_CONTINUE_POINTS).await
}

// ---- bookmarks ------------------------------------------------------------------------------

/// Newest first.
pub async fn list_bookmarks() -> Result<Vec<Bookmark>> {
    let tx = Tx::begin(&[BOOKMARKS], false).await?;
    let store = tx.store(BOOKMARKS)?;
    let all = request(store.get_all().map_err(Into::into)).await?;
    tx.finish().await?;
    let mut bookmarks: Vec<Bookmark> = from_js_all(all);
    sort_bookmarks(&mut bookmarks);
    Ok(bookmarks)
}

/// The rows whose stored kind no longer matches the library. An entry the catalog lacks, or a
/// row whose kind already matches, is left alone.
fn refreshed_kinds(
    bookmarks: &[Bookmark],
    kind_of: impl Fn(&EntryId) -> Option<EntryKind>,
) -> Vec<Bookmark> {
    bookmarks
        .iter()
        .filter_map(|bookmark| {
            let kind = kind_of(&bookmark.key.id)?;
            if kind == bookmark.kind {
                return None;
            }
            let mut updated = bookmark.clone();
            updated.kind = kind;
            Some(updated)
        })
        .collect()
}

/// Rewrites the stored kind snapshot of every bookmark whose entry's kind changed. A kind is
/// not a permanent contract (class options were `rule` before schema 4), so a star made by an
/// older library would otherwise keep the old label after its entry went missing.
pub async fn refresh_bookmark_kinds(
    kind_of: impl Fn(&EntryId) -> Option<EntryKind>,
) -> Result<usize> {
    // Check in a readonly transaction first so steady-state launches open zero read-write
    // transactions when no bookmark needs a refresh (#795).
    let ro = Tx::begin(&[BOOKMARKS], false).await?;
    let ro_store = ro.store(BOOKMARKS)?;
    let all = request(ro_store.get_all().map_err(Into::into)).await?;
    let bookmarks = from_js_all::<Bookmark>(all);
    if refreshed_kinds(&bookmarks, &kind_of).is_empty() {
        return Ok(0);
    }
    let tx = Tx::begin(&[BOOKMARKS], true).await?;
    let store = tx.store(BOOKMARKS)?;
    let all = request(store.get_all().map_err(Into::into)).await?;
    let bookmarks = from_js_all::<Bookmark>(all);
    let updates = refreshed_kinds(&bookmarks, kind_of);
    for bookmark in &updates {
        request(store.put(&to_js(bookmark)?).map_err(Into::into)).await?;
    }
    tx.finish().await?;
    Ok(updates.len())
}

// ---- saved items that resolve through the alias map -------------------------------------------
//
// A star is "some stored row resolves to this canonical id" (design 6.2). The callers build
// `matches` from `Library::resolves_to`, so a legacy row that a refused migration left behind
// still counts as pressed and is removed by one unstar.

/// Every stored row that `matches` accepts, newest first.
pub async fn bookmarks_matching(matches: impl Fn(&BookmarkKey) -> bool) -> Result<Vec<Bookmark>> {
    Ok(list_bookmarks()
        .await?
        .into_iter()
        .filter(|bookmark| matches(&bookmark.key))
        .collect())
}

/// The stored rows that one saved item owns. The star and unstar paths share this rule, so a
/// legacy row and a canonical row for the same article are always treated as one item.
pub fn matching_rows(
    bookmarks: &[Bookmark],
    matches: impl Fn(&BookmarkKey) -> bool,
) -> Vec<&Bookmark> {
    bookmarks
        .iter()
        .filter(|bookmark| matches(&bookmark.key))
        .collect()
}

/// Adds a bookmark only when no stored row `matches`. Returns whether it was added, so a
/// long-lived legacy row cannot gain a canonical duplicate.
pub async fn put_bookmark_unless_matching(
    bookmark: &Bookmark,
    matches: impl Fn(&BookmarkKey) -> bool,
) -> Result<bool> {
    let tx = Tx::begin(&[BOOKMARKS], true).await?;
    let store = tx.store(BOOKMARKS)?;
    let all = request(store.get_all().map_err(Into::into)).await?;
    let current = from_js_all::<Bookmark>(all);
    if !matching_rows(&current, matches).is_empty() {
        tx.finish().await?;
        return Ok(false);
    }
    request(store.add(&to_js(bookmark)?).map_err(Into::into)).await?;
    tx.finish().await?;
    Ok(true)
}

/// Deletes every stored row that `matches`, in one transaction, and returns the count.
pub async fn delete_bookmarks_matching(matches: impl Fn(&BookmarkKey) -> bool) -> Result<usize> {
    let tx = Tx::begin(&[BOOKMARKS], true).await?;
    let store = tx.store(BOOKMARKS)?;
    let all = request(store.get_all().map_err(Into::into)).await?;
    let current = from_js_all::<Bookmark>(all);
    let mut deleted = 0;
    for row in matching_rows(&current, matches) {
        request(store.delete(&to_js(&row.key)?).map_err(Into::into)).await?;
        deleted += 1;
    }
    tx.finish().await?;
    Ok(deleted)
}

// ---- canonical id migration ------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
struct MigrationPlan {
    puts: Vec<Bookmark>,
    deletes: Vec<BookmarkKey>,
    recent: Vec<Recent>,
    recent_changed: bool,
}

impl MigrationPlan {
    fn changed(&self) -> bool {
        !self.puts.is_empty() || !self.deletes.is_empty() || self.recent_changed
    }
}

/// One bookmark after merging every stored row that resolves to the same target.
fn merge_rows(
    target: &BookmarkKey,
    rows: &[&Bookmark],
    target_kind: Option<EntryKind>,
) -> Bookmark {
    assert!(!rows.is_empty(), "a merge group always has a row");
    let added_at = rows
        .iter()
        .map(|row| row.added_at)
        .min_by(f64::total_cmp)
        .expect("non-empty");
    let earliest: Vec<&Bookmark> = rows
        .iter()
        .copied()
        .filter(|row| row.added_at.total_cmp(&added_at) == std::cmp::Ordering::Equal)
        .collect();
    // The slug, not the enum declaration order, is the documented tie-break, so a later
    // variant that sorts earlier alphabetically wins without changing this rule.
    let kind = target_kind.unwrap_or_else(|| {
        earliest
            .iter()
            .map(|row| row.kind)
            .min_by_key(|kind| kind.slug())
            .expect("non-empty")
    });
    let title_snapshot = earliest
        .iter()
        .map(|row| row.title_snapshot.as_str())
        .min()
        .expect("non-empty")
        .to_string();
    Bookmark {
        key: target.clone(),
        title_snapshot,
        kind,
        added_at,
    }
}

fn rewrite_recent(
    recents: &[Recent],
    aliases: &AliasIndex,
    known: impl Fn(&EntryId) -> bool,
) -> (Vec<Recent>, bool) {
    let mut seen = std::collections::BTreeSet::new();
    let mut out = Vec::new();
    let mut changed = false;
    for recent in recents {
        let id = aliases
            .alias(&recent.id)
            .filter(|alias| known(&alias.target))
            .map_or_else(|| recent.id.clone(), |alias| alias.target.clone());
        if id != recent.id {
            changed = true;
        }
        if !seen.insert(id.clone()) {
            changed = true;
            continue;
        }
        out.push(Recent {
            id,
            title: recent.title.clone(),
        });
    }
    (out, changed)
}

/// The full rewrite plan. Retired and unknown rows are left untouched; they render from
/// their snapshot. Aliased rows merge by target, and an existing canonical row at a target
/// joins the same group so a retry after a partial commit produces the same rows.
fn plan_migration(
    bookmarks: &[Bookmark],
    recents: &[Recent],
    aliases: &AliasIndex,
    known: impl Fn(&EntryId) -> bool,
    kind_of: impl Fn(&EntryId) -> Option<EntryKind>,
) -> MigrationPlan {
    let mut groups: BTreeMap<BookmarkKey, Vec<&Bookmark>> = BTreeMap::new();
    for bookmark in bookmarks {
        let Some(alias) = aliases.alias(&bookmark.key.id) else {
            continue;
        };
        if known(&alias.target) {
            groups
                .entry(bookmark.key.with_id(alias.target.clone()))
                .or_default()
                .push(bookmark);
        }
    }

    let mut puts = Vec::new();
    let mut deletes = Vec::new();
    for (target, mut rows) in groups {
        if let Some(existing) = bookmarks.iter().find(|row| row.key == target)
            && !rows.iter().any(|row| row.key == target)
        {
            rows.push(existing);
        }
        puts.push(merge_rows(&target, &rows, kind_of(&target.id)));
        for row in rows {
            if row.key != target {
                deletes.push(row.key.clone());
            }
        }
    }
    cast_iron_sort::sort(&mut deletes);
    deletes.dedup();
    let (recent, recent_changed) = rewrite_recent(recents, aliases, known);
    MigrationPlan {
        puts,
        deletes,
        recent,
        recent_changed,
    }
}

/// Whether the stored marker already records this alias-file hash. An absent or unreadable
/// marker never matches, so the idempotent rewrite runs again instead of failing on every
/// load; a damaged marker costs one rewrite.
fn marker_is_current(read: Result<Option<IdMigration>>, aliases_sha256: &str) -> bool {
    read.ok()
        .flatten()
        .is_some_and(|marker| marker.aliases_sha256 == aliases_sha256)
}

/// Rewrites stored bookmark and recent ids to their canonical targets in one transaction,
/// then writes the alias-file hash marker. A second run with the same map changes nothing.
/// A transaction that fails before commit leaves every row as it was.
pub async fn migrate_entry_ids(
    aliases: &AliasIndex,
    aliases_sha256: &str,
    known: impl Fn(&EntryId) -> bool,
    kind_of: impl Fn(&EntryId) -> Option<EntryKind>,
) -> Result<bool> {
    if aliases.is_empty() || aliases_sha256.is_empty() {
        return Ok(false);
    }
    let tx = Tx::begin(&[BOOKMARKS, META], true).await?;
    let meta = tx.store(META)?;
    let marker = from_js::<IdMigration>(
        request(
            meta.get(&JsValue::from_str(KEY_ID_MIGRATION))
                .map_err(Into::into),
        )
        .await?,
    );
    if marker_is_current(marker, aliases_sha256) {
        tx.finish().await?;
        return Ok(false);
    }
    let recents = from_js::<Vec<Recent>>(
        request(meta.get(&JsValue::from_str(KEY_RECENT)).map_err(Into::into)).await?,
    )
    .ok()
    .flatten()
    .unwrap_or_default();
    let bookmark_store = tx.store(BOOKMARKS)?;
    let all = request(bookmark_store.get_all().map_err(Into::into)).await?;
    let bookmarks = from_js_all::<Bookmark>(all);
    let plan = plan_migration(&bookmarks, &recents, aliases, known, kind_of);
    for bookmark in &plan.puts {
        request(bookmark_store.put(&to_js(bookmark)?).map_err(Into::into)).await?;
    }
    for id in &plan.deletes {
        request(bookmark_store.delete(&to_js(id)?).map_err(Into::into)).await?;
    }
    if plan.recent_changed {
        request(
            meta.put_with_key(&to_js(&plan.recent)?, &JsValue::from_str(KEY_RECENT))
                .map_err(Into::into),
        )
        .await?;
    }
    let marker = IdMigration {
        aliases_sha256: aliases_sha256.to_string(),
    };
    request(
        meta.put_with_key(&to_js(&marker)?, &JsValue::from_str(KEY_ID_MIGRATION))
            .map_err(Into::into),
    )
    .await?;
    tx.finish().await?;
    Ok(plan.changed())
}

// ---- backup ----------------------------------------------------------------------------------

/// The records that a backup file can hold, in one transaction.
async fn read_device(tx: &Tx) -> Result<Device> {
    let text = |value: &JsValue| js_sys::JSON::stringify(value).ok()?.as_string();
    let stars = request(tx.store(BOOKMARKS)?.get_all().map_err(Into::into)).await?;
    let meta = tx.store(META)?;
    let keys = request(meta.get_all_keys().map_err(Into::into)).await?;
    let mut device = Device::default();
    for star in js_sys::Array::from(&stars) {
        device.stars.extend(text(&star));
    }
    for key in js_sys::Array::from(&keys) {
        let Some(name) = key.as_string().filter(|name| backup::is_in(name)) else {
            continue;
        };
        let value = request(meta.get(&key).map_err(Into::into)).await?;
        if let Some(value) = text(&value) {
            device.meta.insert(name, value);
        }
    }
    Ok(device)
}

/// Runs the requests of one transaction. An error takes back all of them.
async fn all_or_nothing<T>(tx: Tx, work: impl AsyncFnOnce(&Tx) -> Result<T>) -> Result<T> {
    match work(&tx).await {
        Ok(done) => tx.finish().await.map(|()| done),
        Err(error) => {
            tx.abort();
            Err(error)
        }
    }
}

pub async fn backup_device() -> Result<Device> {
    let tx = Tx::begin(&[BOOKMARKS, META], false).await?;
    all_or_nothing(tx, read_device).await
}

async fn put_json(store: &IdbObjectStore, json: &str, key: Option<&str>) -> Result<()> {
    let value = js_sys::JSON::parse(json)?;
    let put = match key {
        Some(key) => store.put_with_key(&value, &JsValue::from_str(key)),
        None => store.put(&value),
    };
    request(put.map_err(Into::into)).await.map(|_| ())
}

/// Writes a backup in one transaction. `plan` works out the change from the records as they are in it:
/// another tab may have changed them since the reader saw the list. A plan with different records than
/// `shown` writes nothing and comes back, for the reader to look at.
pub async fn restore(
    plan: &dyn Fn(&Device) -> Plan,
    shown: &Plan,
) -> Result<std::result::Result<Undo, Plan>> {
    let tx = Tx::begin(&[BOOKMARKS, META], true).await?;
    all_or_nothing(tx, async |tx| {
        let device = read_device(tx).await?;
        let plan = plan(&device);
        if &plan != shown {
            return Ok(Err(plan));
        }
        let (stars, meta) = (tx.store(BOOKMARKS)?, tx.store(META)?);
        for (_, star) in &plan.stars {
            put_json(&stars, star, None).await?;
        }
        for value in plan.writes.iter().flat_map(|write| &write.values) {
            put_json(&meta, &value.after, Some(&value.key)).await?;
        }
        Ok(Ok(plan.into_undo()))
    })
    .await
}

/// Takes a restore back, but not a record that has changed since. Gives the names of those.
pub async fn undo_restore(undo: &Undo) -> Result<Vec<String>> {
    let tx = Tx::begin(&[BOOKMARKS, META], true).await?;
    all_or_nothing(tx, async |tx| {
        let device = read_device(tx).await?;
        let (back, stay) = undo.split(&device);
        let (stars, meta) = (tx.store(BOOKMARKS)?, tx.store(META)?);
        for id in undo.stars_to_remove(&device) {
            request(stars.delete(&JsValue::from_str(id)).map_err(Into::into)).await?;
        }
        for value in back {
            match &value.before {
                Some(before) => put_json(&meta, before, Some(&value.key)).await?,
                None => {
                    let key = JsValue::from_str(&value.key);
                    request(meta.delete(&key).map_err(Into::into)).await?;
                }
            }
        }
        Ok(stay)
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bookmark(id: &str, at: f64) -> Bookmark {
        Bookmark::new(EntryId::parse(id).unwrap(), id, EntryKind::Spell, at)
    }

    #[test]
    fn a_kind_snapshot_refreshes_only_where_the_library_disagrees() {
        let mut option = bookmark("ref/arcanedisc/arcane-builder", 2.0);
        option.kind = EntryKind::Rule;
        let spell = bookmark("ref/spell/fireball", 1.0);
        let gone = bookmark("ref/rule/missing", 3.0);
        let rows = [option.clone(), spell.clone(), gone.clone()];
        let updates = refreshed_kinds(&rows, |id| match id.as_str() {
            "ref/arcanedisc/arcane-builder" => Some(EntryKind::ClassOption),
            "ref/spell/fireball" => Some(EntryKind::Spell),
            _ => None,
        });
        assert_eq!(updates.len(), 1);
        assert_eq!(updates[0].key.id, option.key.id);
        assert_eq!(updates[0].kind, EntryKind::ClassOption);
        // The stored title and time are not a kind question.
        assert_eq!(updates[0].title_snapshot, option.title_snapshot);
        assert_eq!(updates[0].added_at, option.added_at);
        // A row the library lacks and a row that already agrees stay untouched.
        assert!(refreshed_kinds(&rows, |_| None).is_empty());
        assert!(refreshed_kinds(&[spell], |_| Some(EntryKind::Spell)).is_empty());
    }

    #[test]
    fn a_star_made_under_rule_becomes_a_haunt_after_the_schema_7_upgrade() {
        // The 45 haunts were rules before schema 7. Ids do not change, so the star stays and
        // only its stored kind label follows the library.
        let mut star = bookmark("ref/haunt/cold-spot", 4.0);
        star.kind = EntryKind::Rule;
        let updates = refreshed_kinds(&[star.clone()], |_| Some(EntryKind::Haunt));
        assert_eq!(updates.len(), 1);
        assert_eq!(updates[0].key.id, star.key.id);
        assert_eq!(updates[0].kind, EntryKind::Haunt);
        assert!(refreshed_kinds(&updates, |_| Some(EntryKind::Haunt)).is_empty());
    }

    #[test]
    fn a_new_database_gets_every_store_and_a_current_one_gets_none() {
        let names: Vec<_> = stores_to_create(0).iter().map(|s| s.name).collect();
        assert_eq!(names, [META, BOOKMARKS, COLLECTIONS]);
        assert!(stores_to_create(DB_VERSION).is_empty());
    }

    #[test]
    fn key_paths_match_the_record_fields() {
        let record = serde_json::to_value(bookmark("a/b", 1.0)).unwrap();
        for spec in stores_to_create(0) {
            match spec.name {
                BOOKMARKS => assert!(record.get(spec.key_path.unwrap()).is_some()),
                COLLECTIONS => assert_eq!(spec.key_path, Some("id")),
                _ => assert!(spec.key_path.is_none()),
            }
        }
    }

    #[test]
    fn bookmarks_sort_newest_first_with_stable_ties() {
        let mut list = vec![bookmark("b", 1.0), bookmark("a", 1.0), bookmark("c", 5.0)];
        sort_bookmarks(&mut list);
        let ids: Vec<_> = list.iter().map(|b| b.key.id.as_str()).collect();
        assert_eq!(ids, ["c", "a", "b"]);
    }

    fn aliases() -> AliasIndex {
        serde_json::from_str(
            r#"{
                "format": 1,
                "legacy": {"count": 4, "sha256": ""},
                "entries": [
                    {"old": "legacy/a", "target": "ref/rule/merged", "basis": "direct"},
                    {"old": "legacy/b", "target": "ref/rule/merged", "basis": "shared"},
                    {"old": "legacy/c", "target": "ref/rule/other", "basis": "direct"}
                ],
                "retired": [
                    {"old": "legacy/retired", "reason": "no_source"}
                ]
            }"#,
        )
        .unwrap()
    }

    fn id(value: &str) -> EntryId {
        EntryId::parse(value).unwrap()
    }

    fn row(entry: &str, title: &str, kind: EntryKind, at: f64) -> Bookmark {
        Bookmark {
            key: id(entry).into(),
            title_snapshot: title.into(),
            kind,
            added_at: at,
        }
    }

    fn recent(entry: &str, title: &str) -> Recent {
        Recent {
            id: id(entry),
            title: title.into(),
        }
    }

    fn known(_: &EntryId) -> bool {
        true
    }

    #[test]
    fn migration_merges_by_target_with_min_time_and_target_kind() {
        let rows = vec![
            row("legacy/a", "Zulu", EntryKind::Spell, 10.0),
            row("legacy/b", "Alpha", EntryKind::Rule, 5.0),
        ];
        let plan = plan_migration(&rows, &[], &aliases(), known, |_| Some(EntryKind::Feat));
        assert_eq!(plan.puts.len(), 1);
        let merged = &plan.puts[0];
        assert_eq!(merged.key.id, id("ref/rule/merged"));
        assert_eq!(merged.added_at, 5.0);
        assert_eq!(merged.kind, EntryKind::Feat);
        assert_eq!(merged.title_snapshot, "Alpha"); // the earliest row
        assert_eq!(
            plan.deletes,
            [
                BookmarkKey::from(id("legacy/a")),
                BookmarkKey::from(id("legacy/b"))
            ]
        );
    }

    #[test]
    fn migration_falls_back_to_the_earliest_kind_and_title_with_lexicographic_ties() {
        // Spell is declared before Feat, so the old declaration-order min chose Spell.
        // The serialized slugs are "feat" < "spell", which is the documented tie-break.
        let rows = vec![
            row("legacy/a", "Zulu", EntryKind::Spell, 7.0),
            row("legacy/b", "Alpha", EntryKind::Feat, 7.0),
        ];
        let plan = plan_migration(&rows, &[], &aliases(), known, |_| None);
        let merged = &plan.puts[0];
        assert_eq!(merged.kind, EntryKind::Feat);
        assert_eq!(merged.title_snapshot, "Alpha");
        assert_eq!(merged.added_at, 7.0);

        // Read order does not change the result.
        let reversed = vec![
            row("legacy/b", "Alpha", EntryKind::Feat, 7.0),
            row("legacy/a", "Zulu", EntryKind::Spell, 7.0),
        ];
        let again = plan_migration(&reversed, &[], &aliases(), known, |_| None);
        assert_eq!(again.puts[0].kind, EntryKind::Feat);
        assert_eq!(again.puts[0].title_snapshot, "Alpha");
    }

    #[test]
    fn migration_leaves_canonical_retired_and_unknown_rows_untouched() {
        let rows = vec![
            row("ref/rule/merged", "Canonical", EntryKind::Rule, 1.0),
            row("legacy/retired", "Retired", EntryKind::Spell, 2.0),
            row("legacy/missing", "Missing", EntryKind::Spell, 3.0),
        ];
        let plan = plan_migration(&rows, &[], &aliases(), known, |_| None);
        assert!(plan.puts.is_empty());
        assert!(plan.deletes.is_empty());
    }

    #[test]
    fn migration_joins_an_existing_canonical_row_to_the_alias_group() {
        let rows = vec![
            row("legacy/a", "Old", EntryKind::Spell, 3.0),
            row("ref/rule/merged", "New", EntryKind::Rule, 1.0),
        ];
        let plan = plan_migration(&rows, &[], &aliases(), known, |_| None);
        assert_eq!(plan.puts.len(), 1);
        assert_eq!(plan.puts[0].key.id, id("ref/rule/merged"));
        assert_eq!(plan.puts[0].title_snapshot, "New");
        assert_eq!(plan.deletes, [BookmarkKey::from(id("legacy/a"))]);
    }

    #[test]
    fn migration_is_idempotent_on_its_own_output() {
        let aliases = aliases();
        let rows = vec![
            row("legacy/a", "Zulu", EntryKind::Spell, 10.0),
            row("legacy/b", "Alpha", EntryKind::Rule, 5.0),
        ];
        let recents = vec![recent("legacy/a", "Zulu"), recent("legacy/b", "Alpha")];
        let plan = plan_migration(&rows, &recents, &aliases, known, |_| None);
        let again = plan_migration(&plan.puts, &plan.recent, &aliases, known, |_| None);
        assert!(again.puts.is_empty());
        assert!(again.deletes.is_empty());
        assert!(!again.recent_changed);
        assert_eq!(again.recent, plan.recent);
        assert!(!again.changed());
    }

    #[test]
    fn a_legacy_row_and_its_canonical_row_are_one_saved_item() {
        // `matches` stands in for `Library::resolves_to` on `ref/rule/merged`: the alias
        // maps `legacy/a` there, and the canonical row is already there.
        let target = id("ref/rule/merged");
        let rows = vec![
            row("legacy/a", "Old", EntryKind::Spell, 2.0),
            row("ref/rule/merged", "New", EntryKind::Rule, 1.0),
            row("legacy/c", "Other", EntryKind::Rule, 3.0),
        ];
        let matches = |stored: &BookmarkKey| {
            stored.anchor.is_none() && (stored.id == target || stored.id == id("legacy/a"))
        };
        let owned = matching_rows(&rows, matches);
        // Star sees the item as already saved, so it adds no canonical duplicate.
        assert_eq!(owned.len(), 2);
        // Unstar deletes both keys, so the legacy row cannot resurrect.
        let keys: Vec<_> = owned.iter().map(|row| row.key.id.as_str()).collect();
        assert_eq!(keys, ["legacy/a", "ref/rule/merged"]);
        assert!(!matches(&id("legacy/c").into()));
    }

    #[test]
    fn migration_keeps_each_heading_and_the_entry_independent() {
        let mut rows = vec![bookmark("legacy/a", 1.0)];
        for (entry, anchor) in [
            ("legacy/a", "same"),
            ("legacy/a", "same-2"),
            ("ref/rule/merged", "same"),
        ] {
            let mut heading = bookmark(entry, 2.0);
            heading.key.anchor = Some(anchor.into());
            rows.push(heading);
        }
        let plan = plan_migration(&rows, &[], &aliases(), known, |_| None);
        assert_eq!(plan.deletes.len(), 3);
        assert_eq!(plan.puts.len(), 3);
        for (row, anchor) in plan.puts.iter().zip([None, Some("same"), Some("same-2")]) {
            assert_eq!(row.key.id, id("ref/rule/merged"));
            assert_eq!(row.key.anchor.as_deref(), anchor);
            assert_eq!(
                serde_json::from_str::<Bookmark>(&serde_json::to_string(row).unwrap()).unwrap(),
                *row
            );
        }
    }

    #[test]
    fn recent_rewrite_resolves_dedupes_newest_first_and_keeps_retired() {
        let recents = vec![
            recent("legacy/a", "First"),
            recent("legacy/b", "Second"),
            recent("legacy/retired", "Old"),
            recent("legacy/c", "Other"),
        ];
        let (rewritten, changed) = rewrite_recent(&recents, &aliases(), known);
        assert!(changed);
        let ids: Vec<&str> = rewritten.iter().map(|r| r.id.as_str()).collect();
        assert_eq!(ids, ["ref/rule/merged", "legacy/retired", "ref/rule/other"]);
        assert_eq!(rewritten[0].title, "First"); // the newest row keeps its title
    }

    #[test]
    fn a_missing_or_unreadable_migration_marker_runs_the_rewrite_again() {
        let marker = |hash: &str| IdMigration {
            aliases_sha256: hash.to_string(),
        };
        assert!(marker_is_current(Ok(Some(marker("h1"))), "h1"));
        assert!(!marker_is_current(Ok(Some(marker("h1"))), "h2"));
        assert!(!marker_is_current(Ok(None), "h1"));
        // A marker that no longer parses must read as absent, not fail every load.
        assert!(!marker_is_current(
            Err(StoreError::Backend("damaged marker".into())),
            "h1"
        ));
    }

    #[test]
    fn records_round_trip_through_json_and_ignore_stored_collection_ids() {
        let b = bookmark("core/x", 3.0);
        let json = serde_json::to_string(&b).unwrap();
        assert_eq!(serde_json::from_str::<Bookmark>(&json).unwrap(), b);
        // Rows written while collections existed still read: the field is ignored.
        let old = r#"{"entry_id":"core/x","title_snapshot":"X","kind":"spell","added_at":1,"collection_ids":["c"]}"#;
        let read = serde_json::from_str::<Bookmark>(old).unwrap();
        assert_eq!(read.key.id, id("core/x"));
        let plain = r#"{"entry_id":"core/x","title_snapshot":"X","kind":"spell","added_at":1}"#;
        assert!(serde_json::from_str::<Bookmark>(plain).is_ok());
    }

    fn point(source: &str, entry: &str, at: f64) -> ContinuePoint {
        ContinuePoint {
            source: source.into(),
            entry_id: id(entry),
            read_at: at,
            place: None,
            chapter: None,
        }
    }

    #[test]
    fn a_place_stays_with_its_entry_and_goes_with_another() {
        let place = Place {
            headings: vec!["h-spells".into()],
            block: 2,
            share: 5000,
        };
        let mut points = vec![point("a", "ref/rule/a1", 10.0)];
        *place_of(&mut points, "a", &id("ref/rule/a1")).unwrap() = Some(place.clone());
        // Opened again: the place stays until the reader leaves.
        upsert_continue_point(&mut points, "a", id("ref/rule/a1"), 20.0);
        assert_eq!(points[0].place, Some(place.clone()));
        // An alias keeps it.
        let resolved = resolve_continue_points(&points, |_| Some(id("ref/rule/new")), |_, _| true);
        assert_eq!(resolved[0].place, Some(place));
        // The next entry of the book starts without one, and the one that was left has none to set.
        upsert_continue_point(&mut points, "a", id("ref/rule/a2"), 30.0);
        assert_eq!(points[0].place, None);
        assert!(place_of(&mut points, "a", &id("ref/rule/a1")).is_none());
    }

    #[test]
    fn a_point_without_a_place_is_the_record_that_older_releases_write() {
        let old = r#"{"source":"a","entry_id":"ref/rule/a","read_at":10.0}"#;
        let read: ContinuePoint = serde_json::from_str(old).unwrap();
        assert_eq!(read, point("a", "ref/rule/a", 10.0));
        assert_eq!(serde_json::to_string(&read).unwrap(), old);
    }

    #[test]
    fn a_book_has_one_continue_point_and_rereading_moves_it_to_the_front() {
        let mut points = Vec::new();
        upsert_continue_point(&mut points, "a", id("ref/rule/a1"), 10.0);
        upsert_continue_point(&mut points, "b", id("ref/rule/b1"), 20.0);
        upsert_continue_point(&mut points, "a", id("ref/rule/a2"), 30.0);
        assert_eq!(
            points,
            [
                point("a", "ref/rule/a2", 30.0),
                point("b", "ref/rule/b1", 20.0)
            ]
        );
        // The replaced point for `a` is gone: one point per book.
        assert_eq!(points.iter().filter(|p| p.source == "a").count(), 1);
    }

    #[test]
    fn the_latest_continue_point_is_the_most_recent_book_with_a_stable_tie() {
        assert!(latest_continue_point(&[]).is_none());
        let points = [
            point("a", "ref/rule/a", 10.0),
            point("b", "ref/rule/b", 20.0),
            point("c", "ref/rule/c", 20.0),
        ];
        // A tie for the time uses the source name, not the stored order.
        assert_eq!(latest_continue_point(&points).unwrap().source, "b");
        let reversed = [
            point("c", "ref/rule/c", 20.0),
            point("b", "ref/rule/b", 20.0),
            point("a", "ref/rule/a", 10.0),
        ];
        assert_eq!(latest_continue_point(&reversed).unwrap().source, "b");
    }

    #[test]
    fn continue_points_follow_an_alias_and_drop_an_entry_the_library_lost() {
        let points = [
            point("a", "legacy/a", 30.0),
            point("b", "missing", 20.0),
            point("c", "ref/rule/c", 10.0),
        ];
        let resolved = resolve_continue_points(
            &points,
            |entry| match entry.as_str() {
                "legacy/a" => Some(id("ref/rule/merged")),
                "ref/rule/c" => Some(id("ref/rule/c")),
                _ => None,
            },
            |_, _| true,
        );
        assert_eq!(
            resolved,
            [
                point("a", "ref/rule/merged", 30.0),
                point("c", "ref/rule/c", 10.0)
            ]
        );
    }

    #[test]
    fn a_stale_newest_point_does_not_hide_an_older_valid_point_of_the_same_book() {
        // `prpg-core-rulebook` is a retired id of `core-rulebook`. The newest point names an
        // entry the book dropped; the older one, stored under the old id, is still valid.
        let points = [
            point("core-rulebook", "ref/rule/stale", 30.0),
            point("prpg-core-rulebook", "ref/rule/kept", 20.0),
        ];
        let resolved = resolve_continue_points(
            &points,
            |entry| Some(entry.clone()),
            |entry, book| book == "core-rulebook" && entry.as_str() == "ref/rule/kept",
        );
        assert_eq!(resolved, [point("core-rulebook", "ref/rule/kept", 20.0)]);
    }

    #[test]
    fn a_stored_retired_book_source_resolves_to_the_merged_book() {
        let keep = |entry: &EntryId| Some(entry.clone());
        let all = |_: &EntryId, _: &str| true;
        // A point stored under the printed tree's old id opens the merged book.
        assert_eq!(
            resolve_continue_points(&[point("gamemastery-guide", "ref/rule/a", 10.0)], keep, all),
            [point("game-mastery-guide", "ref/rule/a", 10.0)]
        );
        // When both old ids have a point, the newer one wins and one row remains.
        let points = [
            point("gamemastery-guide", "ref/rule/printed", 30.0),
            point("game-mastery-guide", "ref/rule/topic", 20.0),
            point("core-rulebook", "ref/rule/core", 10.0),
        ];
        assert_eq!(
            resolve_continue_points(&points, keep, all),
            [
                point("game-mastery-guide", "ref/rule/printed", 30.0),
                point("core-rulebook", "ref/rule/core", 10.0)
            ]
        );
    }

    #[test]
    fn a_reader_is_current_only_while_its_version_is_the_active_one() {
        let active = |version: &str| ActiveLibrary {
            content_version: version.into(),
            schema_version: 8,
            entry_count: 1,
            total_bytes: 1,
            activated_at: 1.0,
            refreshed_manifest: None,
        };
        assert!(reader_is_current(Some(&active("v1")), "v1"));
        assert!(!reader_is_current(Some(&active("v2")), "v1"));
        assert!(!reader_is_current(None, "v1"));
    }

    #[test]
    fn continue_points_round_trip_and_an_unreadable_list_reads_as_empty() {
        let points = [point("a", "ref/rule/a", 3.0)];
        let json = serde_json::to_string(&points).unwrap();
        assert_eq!(
            serde_json::from_str::<Vec<ContinuePoint>>(&json).unwrap(),
            points
        );
        // The reader starts from nothing, never from a damaged key.
        assert!(serde_json::from_str::<Vec<ContinuePoint>>(r#"[{"source":"a"}]"#).is_err());
    }

    #[test]
    fn update_check_records_round_trip_and_accept_an_older_shape() {
        let record = UpdateCheckRecord {
            last_checked: 3.0,
            known_version: Some("vabc".into()),
            known_bytes: 42,
            known_label: Some("v1".into()),
            known_tag: Some("v0.1.90".into()),
            known_notes: vec![ReleaseNotes {
                version: "v0.1.90".into(),
                date: Some("2027-01-04".into()),
                notes: vec!["Rules.".into()],
            }],
            build: Some("abc".into()),
        };
        let json = serde_json::to_string(&record).unwrap();
        assert_eq!(
            serde_json::from_str::<UpdateCheckRecord>(&json).unwrap(),
            record
        );
        // A record written before the version was stored still reads, as a time-only check.
        let older = r#"{"last_checked":1.5}"#;
        let read: UpdateCheckRecord = serde_json::from_str(older).unwrap();
        assert_eq!(read.last_checked, 1.5);
        assert_eq!(read.known_version, None);
        assert_eq!(read.known_bytes, 0);
        assert_eq!(read.build, None);
        // v1.0.0 stored the offer without notes.
        let offer =
            r#"{"last_checked":1.5,"known_version":"vabc","known_bytes":42,"known_label":"v1"}"#;
        let read: UpdateCheckRecord = serde_json::from_str(offer).unwrap();
        assert_eq!(read.known_version.as_deref(), Some("vabc"));
        assert!(read.known_notes.is_empty());
        assert_eq!(read.known_tag, None);
    }
}
