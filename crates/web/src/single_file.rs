//! The build for one HTML file that holds the app and its library and opens from disk (#1052).
//!
//! `cargo xtask single-file` builds it with the feature `single-file` and packs it. The library is
//! in data blocks of the page. A page from disk has no service worker, no Cache API and nothing
//! to download, so this build has no installer and no update check. Without the feature,
//! [`SINGLE_FILE`] is a constant `false` and the compiler drops what depends on it. It cannot drop
//! an `await`, so a branch that waits needs `#[cfg]` instead.

/// Whether this build reads its library from the page.
pub const SINGLE_FILE: bool = cfg!(feature = "single-file");

/// The name in the title of the page, in its masthead and in a problem report.
pub const APP_NAME: &str = if SINGLE_FILE {
    "Prepared Cast Iron"
} else {
    "Cast Iron"
};

/// Where the app is that installs and updates. A page from disk has no address to share.
pub const WEBSITE: &str = "https://phynics.github.io/cast-iron/";

/// Where the file is offered.
pub const RELEASES: &str = "https://github.com/phynics/cast-iron/releases/latest";

#[cfg(not(feature = "single-file"))]
pub fn storage_off() -> bool {
    false
}

#[cfg(not(feature = "single-file"))]
pub fn storage_notice() {}

#[cfg(feature = "single-file")]
pub use build::*;

#[cfg(feature = "single-file")]
mod build {
    use super::RELEASES;
    use crate::app::Boot;
    use crate::content_cache;
    use crate::js;
    use crate::library::{Library, LibraryError};
    use crate::store::{self, ActiveLibrary};
    use crate::views::icons;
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
        static SESSION_NOTICE: Cell<Option<&'static str>> = const { Cell::new(None) };
    }

    /// The library of the page, as a cache: it answers `match` and `keys`, and nothing else.
    pub fn embedded() -> Option<Cache> {
        Some(embedded_cache().unchecked_into())
    }

    /// Storage is unavailable or its book choices cannot be read.
    pub fn storage_off() -> bool {
        SESSION_NOTICE.get().is_some()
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
            refreshed_manifest: None,
        };
        // This also marks a new profile for the first-run book choice.
        if store::activate_library(&active).await.is_err() {
            SESSION_NOTICE.set(Some("This browser does not keep stars and settings for this file. Reading and search work."));
        }
        match Library::load(&active).await {
            Err(LibraryError::BookSelection(_)) => {
                // The embedded bytes are intact. Do not reset or migrate the reader's
                // persisted choices while showing the default books for this session.
                SESSION_NOTICE.set(Some("Saved book choices could not be read. Using default books for this session. Changes won’t be saved."));
                Library::load(&active).await.map_err(|e| e.to_string())
            }
            result => result.map_err(|e| e.to_string()),
        }
    }

    /// The screen for a file whose library cannot be read, such as a download that was cut off.
    #[component]
    pub fn DamagedFile(detail: String) -> impl IntoView {
        view! {
            <div class="app app-install">
                <main id="main" tabindex="-1" class="install-main recovery-main">
                    <h1>"This file is not complete"</h1>
                    <p class="error" role="alert">"Cast Iron can’t read the rules library in this file. The copy may have been cut off."</p>
                    <p>
                        <a class="page-link" href=RELEASES target="_blank" rel="noopener noreferrer">
                            <span>"Get the file again"</span>
                            {icons::external_link()}
                            <span class="sr-only">" (opens in a new tab)"</span>
                        </a>
                    </p>
                    {crate::views::util::recovery_details(detail)}
                </main>
            </div>
        }
    }

    /// Says that nothing will be kept, when the browser refused its storage. It stands above each
    /// page, in the column of the page.
    pub fn storage_notice() -> impl IntoView {
        SESSION_NOTICE.get().map(|notice| {
            view! {
                <p class="notice" role="status" data-testid="storage-off">{notice}</p>
            }
        })
    }
}
