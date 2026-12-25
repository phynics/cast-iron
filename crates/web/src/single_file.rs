//! The build for one HTML file that holds the app and its library and opens from disk (#1052).
//!
//! `cargo xtask single-file` builds it with the feature `single-file` and packs it. The library is
//! in data blocks of the page. A page from disk has no service worker, no Cache API and nothing
//! to download, so this build has no installer and no update check. Without the feature,
//! [`SINGLE_FILE`] is a constant `false` and the compiler drops what depends on it. It cannot drop
//! an `await`, so a branch that waits needs `#[cfg]` instead.

/// Whether this build reads its library from the page.
pub const SINGLE_FILE: bool = cfg!(feature = "single-file");

#[cfg(not(feature = "single-file"))]
pub fn storage_off() -> bool {
    false
}

#[cfg(feature = "single-file")]
pub use build::*;

#[cfg(feature = "single-file")]
mod build {
    use crate::app::Boot;
    use crate::content_cache;
    use crate::fmt;
    use crate::js;
    use crate::library::{Library, use_library};
    use crate::store::{self, ActiveLibrary};
    use crate::views::release_notes;
    use cast_iron_schema::ContentManifest;
    use leptos::prelude::*;
    use std::cell::Cell;
    use wasm_bindgen::prelude::*;
    use web_sys::Cache;

    #[wasm_bindgen(module = "/js/embedded.js")]
    extern "C" {
        #[wasm_bindgen(js_name = embeddedCache)]
        fn embedded_cache() -> JsValue;
    }

    thread_local! {
        static STORAGE_OFF: Cell<bool> = const { Cell::new(false) };
    }

    /// The library of the page, as a cache: it answers `match` and `keys`, and nothing else.
    pub fn embedded() -> Option<Cache> {
        Some(embedded_cache().unchecked_into())
    }

    /// Whether the browser refused IndexedDB. Reading and search work without it.
    pub fn storage_off() -> bool {
        STORAGE_OFF.get()
    }

    /// Opens the library of the page, also when the browser refuses IndexedDB.
    pub async fn boot() -> Boot {
        match open().await {
            Ok(library) => Boot::Ready(library),
            Err(detail) => Boot::DamagedFile(detail),
        }
    }

    async fn open() -> Result<Library, String> {
        let cache = embedded().ok_or("no library")?;
        let bytes = content_cache::read(&cache, "manifest.json")
            .await?
            .ok_or("manifest.json is missing")?;
        let manifest: ContentManifest =
            serde_json::from_slice(&bytes.to_vec()).map_err(|e| e.to_string())?;
        let active = ActiveLibrary {
            content_version: manifest.content_version,
            schema_version: manifest.schema_version,
            entry_count: manifest.entry_count,
            total_bytes: manifest.total_bytes,
            activated_at: js::now_ms(),
        };
        // This also marks a new profile for the first-run book choice.
        STORAGE_OFF.set(store::activate_library(&active).await.is_err());
        Library::load(&active).await.map_err(|e| e.to_string())
    }

    /// The screen for a file whose library cannot be read, such as a download that was cut off.
    #[component]
    pub fn DamagedFile(detail: String) -> impl IntoView {
        view! {
            <div class="app app-install">
                <main id="main" tabindex="-1" class="install-main recovery-main">
                    <h1>"This file is not complete"</h1>
                    <p class="error" role="alert">"Cast Iron can’t read the rules library in this file. The copy may have been cut off."</p>
                    <p>"Get this file again from where you got it, and compare its size."</p>
                    {crate::views::util::recovery_details(detail)}
                </main>
            </div>
        }
    }

    /// Says that nothing will be kept, when the browser refused its storage.
    #[component]
    pub fn StorageNotice() -> impl IntoView {
        storage_off().then(|| view! {
            <p class="notice" role="status" data-testid="storage-off">
                "This browser does not keep stars and settings for this file. Reading and search work."
            </p>
        })
    }

    /// "Version & updates" for a file that has no updates.
    #[component]
    pub fn VersionSection() -> impl IntoView {
        let library = use_library();
        let manifest = library.manifest();
        let corpus = fmt::corpus_label(manifest.corpus_tag.as_deref(), &manifest.content_version);
        view! {
            <section class="settings-section" id="set-updates" tabindex="-1" aria-labelledby="set-updates-title">
                <h2 id="set-updates-title">"Version"</h2>
                <dl class="facts">
                    <div><dt>"App"</dt><dd data-testid="shell-version">{env!("CARGO_PKG_VERSION")}</dd></div>
                    <div><dt>"Rules library"</dt><dd data-testid="library-version">{corpus}" · "{fmt::library_date(manifest)}</dd></div>
                </dl>
                <p class="muted">"The app and its library are in this one file. It never updates and never uses the network."</p>
                {release_notes::installed(manifest.releases.clone(), manifest.corpus_tag.as_deref(), "library")}
            </section>
        }
    }
}
