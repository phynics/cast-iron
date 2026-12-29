//! Typed access to `js/bridge.js` and a few small browser helpers.
//! Everything else in the crate stays in Rust.

use crate::install::plan::BrowserFeatures;
use crate::single_file::{APP_NAME, SINGLE_FILE};
use js_sys::{Function, Promise, Reflect, Uint8Array};
use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::JsFuture;
use web_sys::{IdbRequest, IdbTransaction};

#[wasm_bindgen(module = "/js/bridge.js")]
extern "C" {
    #[wasm_bindgen(js_name = idbOpen, catch)]
    pub async fn idb_open(
        name: &str,
        version: u32,
        on_upgrade: &Function,
    ) -> Result<JsValue, JsValue>;
    #[wasm_bindgen(js_name = idbRequest, catch)]
    pub async fn idb_request(request: &IdbRequest) -> Result<JsValue, JsValue>;
    #[wasm_bindgen(js_name = idbTxDone)]
    pub fn idb_tx_done(transaction: &IdbTransaction) -> Promise;
    #[wasm_bindgen(js_name = fetchBytes, catch)]
    pub async fn fetch_bytes(
        url: &str,
        controller: &web_sys::AbortController,
        on_progress: &Function,
    ) -> Result<JsValue, JsValue>;
    #[wasm_bindgen(js_name = sha256Hex, catch)]
    async fn sha256_hex_js(bytes: &Uint8Array) -> Result<JsValue, JsValue>;
    #[wasm_bindgen(js_name = gunzipSupported)]
    fn gunzip_supported_js() -> bool;
    #[wasm_bindgen(js_name = cacheReadGunzip, catch)]
    async fn cache_read_gunzip_js(cache: &web_sys::Cache, url: &str) -> Result<JsValue, JsValue>;
    #[wasm_bindgen(js_name = cacheGunzipReader, catch)]
    async fn cache_gunzip_reader_js(cache: &web_sys::Cache, url: &str) -> Result<JsValue, JsValue>;
    #[wasm_bindgen(js_name = readPiece, catch)]
    async fn read_piece_js(reader: &JsValue) -> Result<JsValue, JsValue>;
    #[wasm_bindgen(js_name = saveFile, catch)]
    async fn save_file_js(name: &str, text: &str, share: bool) -> Result<JsValue, JsValue>;
    #[wasm_bindgen(js_name = canShareLink, catch)]
    pub fn can_share_link(url: &str) -> Result<bool, JsValue>;
    #[wasm_bindgen(js_name = shareLink, catch)]
    pub async fn share_link(url: &str) -> Result<JsValue, JsValue>;
    #[wasm_bindgen(js_name = holdInstallLock, catch)]
    async fn hold_install_lock_js() -> Result<JsValue, JsValue>;
    #[wasm_bindgen(js_name = installLockHeld, catch)]
    async fn install_lock_held_js() -> Result<JsValue, JsValue>;
    #[wasm_bindgen(js_name = installLockFree, catch)]
    async fn install_lock_free_js() -> Result<JsValue, JsValue>;
    #[wasm_bindgen(js_name = storagePersist, catch)]
    async fn storage_persist_js() -> Result<JsValue, JsValue>;
    #[wasm_bindgen(js_name = storagePersisted, catch)]
    async fn storage_persisted_js() -> Result<JsValue, JsValue>;
    #[wasm_bindgen(js_name = storageEstimate, catch)]
    async fn storage_estimate_js() -> Result<JsValue, JsValue>;
    #[wasm_bindgen(js_name = registerServiceWorker, catch)]
    async fn register_service_worker_js(
        url: &str,
        scope: &str,
        on_waiting: &Function,
    ) -> Result<JsValue, JsValue>;
    #[wasm_bindgen(js_name = checkOfflineShell, catch)]
    pub async fn check_offline_shell(repair: bool) -> Result<JsValue, JsValue>;
    #[wasm_bindgen(js_name = checkShellUpdate, catch)]
    async fn check_shell_update_js() -> Result<JsValue, JsValue>;
    #[wasm_bindgen(js_name = applyShellUpdate)]
    pub fn apply_shell_update();
    #[wasm_bindgen(js_name = shellInfo, catch)]
    async fn shell_info_js(waiting: bool) -> Result<JsValue, JsValue>;
    #[wasm_bindgen(js_name = installAvailable)]
    pub fn install_available() -> bool;
    #[wasm_bindgen(js_name = promptInstall, catch)]
    async fn prompt_install_js() -> Result<JsValue, JsValue>;
}

/// A readable message for anything that JavaScript can throw.
pub fn describe(value: &JsValue) -> String {
    if let Some(text) = value.as_string() {
        return text;
    }
    if let Ok(message) = Reflect::get(value, &JsValue::from_str("message"))
        && let Some(message) = message.as_string()
    {
        let name = Reflect::get(value, &JsValue::from_str("name"))
            .ok()
            .and_then(|n| n.as_string())
            .filter(|n| n != "Error");
        return match name {
            Some(name) => format!("{name}: {message}"),
            None => message,
        };
    }
    format!("{value:?}")
}

/// Milliseconds since the Unix epoch.
pub fn now_ms() -> f64 {
    js_sys::Date::now()
}

/// Clears a browser timer when dropped, so that a `sleep` that loses a race leaves no timer behind.
struct ClearTimeout(i32);

impl Drop for ClearTimeout {
    fn drop(&mut self) {
        if let Some(window) = web_sys::window() {
            window.clear_timeout_with_handle(self.0);
        }
    }
}

/// Resolves after `ms` milliseconds. Dropping the future before then clears the timer.
pub async fn sleep(ms: u32) {
    let handle = std::cell::Cell::new(0);
    let promise = Promise::new(&mut |resolve, _| {
        if let Some(window) = web_sys::window()
            && let Ok(id) =
                window.set_timeout_with_callback_and_timeout_and_arguments_0(&resolve, ms as i32)
        {
            handle.set(id);
        }
    });
    let _clear = ClearTimeout(handle.get());
    let _ = JsFuture::from(promise).await;
}

/// How a file left the app.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Saved {
    Downloaded,
    Shared,
    /// The reader closed the share sheet.
    Stopped,
}

/// Gives a text to the reader as a file: through the share sheet with `share`, else as a download.
pub async fn save_file(name: &str, text: &str, share: bool) -> Result<Saved, String> {
    let how = save_file_js(name, text, share)
        .await
        .map_err(|e| describe(&e))?;
    Ok(match how.as_string().as_deref() {
        Some("shared") => Saved::Shared,
        Some("stopped") => Saved::Stopped,
        _ => Saved::Downloaded,
    })
}

/// What this browser offers of what an install needs. It only reads; nothing is called.
pub fn browser_features() -> BrowserFeatures {
    let get = |target: &JsValue, name: &str| {
        Reflect::get(target, &JsValue::from_str(name)).unwrap_or(JsValue::UNDEFINED)
    };
    // A missing parent reads as a missing feature: `Reflect::get` of `undefined` is an error.
    let has = |target: &JsValue, name: &str| get(target, name).is_truthy();
    let window: JsValue = js_sys::global().into();
    BrowserFeatures {
        // A browser too old to say is not taken for an insecure address.
        secure_context: get(&window, "isSecureContext").as_bool() != Some(false),
        cache: has(&window, "caches"),
        service_worker: has(&get(&window, "navigator"), "serviceWorker"),
        crypto_subtle: has(&get(&window, "crypto"), "subtle"),
        indexed_db: has(&window, "indexedDB"),
    }
}

/// Lowercase hex SHA-256, from `crypto.subtle`. Fails outside a secure context.
pub async fn sha256_hex(bytes: &Uint8Array) -> Result<String, String> {
    sha256_hex_js(bytes)
        .await
        .map_err(|e| describe(&e))?
        .as_string()
        .ok_or_else(|| "sha256 returned no text".to_string())
}

/// Whether the browser has `DecompressionStream`. Probed once per session: `read_file` is the
/// per-shard hot path, and the answer cannot change while the page lives.
pub fn gunzip_supported() -> bool {
    thread_local! {
        static SUPPORTED: std::cell::OnceCell<bool> = const { std::cell::OnceCell::new() };
    }
    SUPPORTED.with(|cell| *cell.get_or_init(gunzip_supported_js))
}

/// Reads `url` from the cache and gunzips it in the browser. `None` when the cache has no such
/// file. Call only when [`gunzip_supported`] is true.
pub async fn cache_read_gunzip(
    cache: &web_sys::Cache,
    url: &str,
) -> Result<Option<Uint8Array>, String> {
    let value = cache_read_gunzip_js(cache, url)
        .await
        .map_err(|e| describe(&e))?;
    if value.is_falsy() {
        return Ok(None);
    }
    Ok(Some(Uint8Array::new(&value)))
}

/// How long the browser may decode a [`FileStream`] before it gets a chance to answer the reader.
const DECODE_SLICE_MS: f64 = 24.0;

/// A file that is read from its start to its end. The browser decodes a stored gzip file piece by
/// piece, so the decoded file is never in memory as a whole, and a tap or a key press waits for one
/// slice of the work at most.
pub struct FileStream {
    /// Gives the next piece. None when the first piece is the whole file.
    reader: Option<JsValue>,
    /// The piece that is being copied, and how much of it already is.
    piece: Uint8Array,
    at: u32,
    slice_began: f64,
}

impl FileStream {
    /// `None` when the cache has no such file. Call only when [`gunzip_supported`] is true.
    pub async fn gunzip(cache: &web_sys::Cache, url: &str) -> Result<Option<Self>, String> {
        let reader = cache_gunzip_reader_js(cache, url)
            .await
            .map_err(|e| describe(&e))?;
        Ok(reader
            .is_truthy()
            .then(|| Self::new(Some(reader), Uint8Array::new_with_length(0))))
    }

    /// A file that is in memory already.
    pub fn whole(bytes: Uint8Array) -> Self {
        Self::new(None, bytes)
    }

    fn new(reader: Option<JsValue>, piece: Uint8Array) -> Self {
        Self {
            reader,
            piece,
            at: 0,
            slice_began: now_ms(),
        }
    }

    /// Gets the next piece once the last one is used up. False at the end of the file.
    async fn advance(&mut self) -> Result<bool, String> {
        let Some(reader) = &self.reader else {
            return Ok(false);
        };
        if now_ms() - self.slice_began >= DECODE_SLICE_MS {
            sleep(0).await;
            self.slice_began = now_ms();
        }
        let piece = read_piece_js(reader).await.map_err(|e| describe(&e))?;
        let more = piece.is_truthy();
        if more {
            self.piece = piece.unchecked_into();
            self.at = 0;
        }
        Ok(more)
    }

    /// The next `len` decoded bytes.
    pub async fn take(&mut self, len: usize) -> Result<Vec<u8>, String> {
        let mut out = vec![0; len];
        let mut filled = 0;
        while filled < len {
            let left = self.piece.length() - self.at;
            if left == 0 {
                if !self.advance().await? {
                    return Err("the decoded file is too short".into());
                }
                continue;
            }
            let part = (left as usize).min(len - filled);
            let end = self.at + part as u32;
            self.piece
                .subarray(self.at, end)
                .copy_to(&mut out[filled..filled + part]);
            self.at = end;
            filled += part;
        }
        Ok(out)
    }

    /// Confirms that the file ends here. The browser compares the gzip checksum at the end only,
    /// so a file counts as read after this and not before.
    pub async fn finish(&mut self) -> Result<(), String> {
        while self.at == self.piece.length() {
            if !self.advance().await? {
                return Ok(());
            }
        }
        Err("the decoded file is too long".into())
    }
}

/// The right to write the library's caches, which one tab has at a time. Dropping it gives it
/// back. It is empty in a browser without Web Locks, where nothing keeps two tabs apart.
pub struct InstallLock(Option<Function>);

impl InstallLock {
    /// Browsers without Web Locks allow manual installation but cannot safely prune in the background.
    pub fn exclusive(&self) -> bool {
        self.0.is_some()
    }
}

impl Drop for InstallLock {
    fn drop(&mut self) {
        if let Some(release) = &self.0 {
            let _ = release.call0(&JsValue::UNDEFINED);
        }
    }
}

/// Takes the install lock. `None` when another tab holds it.
pub async fn hold_install_lock() -> Option<InstallLock> {
    match hold_install_lock_js().await {
        Ok(answer) if answer.is_null() => None,
        Ok(answer) => Some(InstallLock(answer.dyn_into().ok())),
        Err(_) => Some(InstallLock(None)),
    }
}

/// Whether a tab holds the install lock. `None` when the browser cannot say.
pub async fn install_lock_held() -> Option<bool> {
    install_lock_held_js()
        .await
        .ok()
        .and_then(|held| held.as_bool())
}

/// Resolves when no tab holds the install lock any more. False when the browser cannot wait.
pub async fn install_lock_free() -> bool {
    install_lock_free_js().await.is_ok()
}

/// Asks for persistent storage. False when unsupported or refused.
pub async fn storage_persist() -> bool {
    storage_persist_js().await.is_ok_and(|v| v.is_truthy())
}

pub async fn storage_persisted() -> bool {
    storage_persisted_js().await.is_ok_and(|v| v.is_truthy())
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct StorageEstimate {
    pub usage: Option<f64>,
    pub quota: Option<f64>,
}

pub async fn storage_estimate() -> StorageEstimate {
    let Ok(value) = storage_estimate_js().await else {
        return StorageEstimate::default();
    };
    let field = |name: &str| {
        Reflect::get(&value, &JsValue::from_str(name))
            .ok()
            .and_then(|v| v.as_f64())
    };
    StorageEstimate {
        usage: field("usage"),
        quota: field("quota"),
    }
}

/// Registers `sw.js` relative to the document base. `on_waiting` fires when a newer shell waits.
pub async fn register_service_worker(on_waiting: impl Fn() + 'static) -> Result<bool, String> {
    let callback = Closure::<dyn Fn()>::new(on_waiting);
    let result = register_service_worker_js("sw.js", "./", callback.as_ref().unchecked_ref()).await;
    // The worker can announce a waiting update at any time, so the callback lives for the page.
    callback.forget();
    result.map(|v| v.is_truthy()).map_err(|e| describe(&e))
}

/// Looks for a newer `sw.js` now. Needs the network.
pub async fn check_shell_update() -> Result<(), String> {
    check_shell_update_js()
        .await
        .map(|_| ())
        .map_err(|e| describe(&e))
}

/// What the selected service worker reports about the app shell.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShellInfo {
    /// The hash of the shell files, which also names the shell's cache.
    pub version: String,
    /// The app version, such as `1.1.0`. A worker of v1.0.0 or older does not report one.
    pub release: Option<String>,
    /// The ISO date of the commit the shell was built from, when git was available.
    pub date: Option<String>,
}

/// The version and build date that the selected service worker reports.
pub async fn shell_info(waiting: bool) -> Option<ShellInfo> {
    if SINGLE_FILE {
        return Some(ShellInfo {
            version: APP_NAME.to_string(),
            release: Some(env!("CARGO_PKG_VERSION").to_string()),
            date: None,
        });
    }
    let value = shell_info_js(waiting).await.ok()?;
    if value.is_null() || value.is_undefined() {
        return None;
    }
    let get = |name: &str| Reflect::get(&value, &JsValue::from_str(name)).ok();
    let text = |name: &str| get(name)?.as_string().filter(|text| !text.is_empty());
    Some(ShellInfo {
        version: text("version")?,
        release: text("release"),
        date: text("date"),
    })
}

/// The window event that fires when the install prompt appears or goes away.
pub const INSTALL_CHANGE_EVENT: &str = "cast-iron:install-change";

/// Opens the browser's install prompt. `Some("accepted" | "dismissed")` is the user's choice;
/// `None` means that no prompt was held or it failed.
pub async fn prompt_install() -> Option<String> {
    prompt_install_js().await.ok().and_then(|v| v.as_string())
}

/// Writes `text` to the clipboard with `navigator.clipboard.writeText`. The call goes through
/// reflection, so it needs no bridge code and no unstable `web-sys` API. It fails when the
/// page has no clipboard (an insecure context) or the browser refuses.
pub async fn copy_text(text: &str) -> Result<(), String> {
    let window = web_sys::window().ok_or("There is no window.")?;
    let clipboard = Reflect::get(&window.navigator(), &JsValue::from_str("clipboard"))
        .map_err(|e| describe(&e))?;
    if clipboard.is_undefined() || clipboard.is_null() {
        return Err("This browser has no clipboard here.".to_string());
    }
    let write: Function = Reflect::get(&clipboard, &JsValue::from_str("writeText"))
        .map_err(|e| describe(&e))?
        .dyn_into()
        .map_err(|_| "This browser cannot copy here.".to_string())?;
    let promise: Promise = write
        .call1(&clipboard, &JsValue::from_str(text))
        .map_err(|e| describe(&e))?
        .dyn_into()
        .map_err(|_| "This browser cannot copy here.".to_string())?;
    JsFuture::from(promise).await.map_err(|e| describe(&e))?;
    Ok(())
}
