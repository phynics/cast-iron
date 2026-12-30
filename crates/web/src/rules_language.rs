//! Optional local rules overlays for the current English Reader.
mod verify;

use crate::library::Library;
use crate::store::{self, ActiveLibrary, RulesLanguageWrite};
use cast_iron_schema::EntryId;
use cast_iron_schema::language_pack::{Content, Lookup, MAX_STORED, PilotManifest, SourcePack};
use js_sys::{Array, Uint8Array};
use leptos::{prelude::*, task::spawn_local};
use send_wrapper::SendWrapper;
use std::{collections::BTreeMap, rc::Rc};
use wasm_bindgen::{JsCast, JsValue};
use wasm_bindgen_futures::JsFuture;
use web_sys::File;

type Files = BTreeMap<String, Uint8Array>;

/// A fully verified snapshot. Its lookup merges both names by permanent English ID.
pub struct Pack {
    pub manifest: PilotManifest,
    pub source: SourcePack,
    pub stored_bytes: u64,
    pub(crate) origins: BTreeMap<String, Vec<Origin>>,
    overlays: BTreeMap<EntryId, Content>,
    lookup: Lookup,
}

#[derive(Eq, Ord, PartialEq, PartialOrd)]
pub(crate) struct Origin {
    pub edition: String,
    pub revision: String,
    pub rights: String,
}

impl Pack {
    /// An absent overlay or field means the reader should use its English value.
    pub fn overlay(&self, id: &EntryId) -> Option<&Content> {
        self.overlays.get(id)
    }

    pub fn lookup(&self, title: &str) -> impl Iterator<Item = &EntryId> {
        self.lookup.find(title).into_iter().flatten()
    }
}

#[derive(Clone)]
pub(crate) struct Candidate {
    pub pack: Rc<Pack>,
    files: Rc<Files>,
}

impl Candidate {
    pub async fn from_selection(library: &Library, selection: Vec<File>) -> Result<Self, String> {
        let chunk_count = (library.manifest().entry_count as usize)
            .div_ceil(cast_iron_schema::language_pack::CHUNK_RECORDS);
        if selection.len() > chunk_count + 4 {
            return Err("too many files for an English library of this size".into());
        }
        let mut chosen = BTreeMap::new();
        for file in selection {
            let name = file.name();
            if chosen.insert(name.clone(), file).is_some() {
                return Err(format!("selected {name} more than once"));
            }
        }
        let manifest_file = chosen
            .get(verify::MANIFEST)
            .ok_or("select the pack’s manifest.json")?;
        if manifest_file.size() > MAX_STORED as f64 {
            return Err("pack manifest exceeds the stored size limit".into());
        }
        let bytes = read_selected(manifest_file).await?;
        let manifest = verify::manifest(library, &bytes).await?;
        if chosen.len() != manifest.files.len() + 1 {
            return Err(verify::INVENTORY_MESSAGE.into());
        }
        for row in &manifest.files {
            let file = chosen
                .get(&row.path)
                .ok_or_else(|| format!("missing {}", row.path))?;
            if file.size() != row.bytes as f64 {
                return Err(format!("{}: size or hash mismatch", row.path));
            }
        }
        let mut files = cast_iron_sort::map_of([(verify::MANIFEST.into(), bytes)]);
        for row in &manifest.files {
            files.insert(row.path.clone(), read_selected(&chosen[&row.path]).await?);
        }
        Self::verify(library, manifest, files).await
    }

    async fn verify(
        library: &Library,
        manifest: PilotManifest,
        files: Files,
    ) -> Result<Self, String> {
        let pack = verify::verify(library, manifest, &files).await?;
        Ok(Self {
            pack: Rc::new(pack),
            files: Rc::new(files),
        })
    }

    async fn restore(library: &Library, files: Files) -> Result<Self, String> {
        let bytes = files
            .get(verify::MANIFEST)
            .ok_or("the saved pack manifest is missing")?;
        let manifest = verify::manifest(library, bytes).await?;
        Self::verify(library, manifest, files).await
    }

    pub(crate) fn usable(&self) -> bool {
        self.pack.manifest.coverage.translated_entries != 0
    }

    fn storage_value(&self, token: &str, selected: bool) -> Array {
        let files = Array::new();
        for (name, bytes) in self.files.iter() {
            let file = Array::new();
            file.push(&JsValue::from_str(name));
            file.push(bytes);
            files.push(&file);
        }
        let value = Array::new();
        value.push(&JsValue::from_str(token));
        value.push(&JsValue::from_bool(selected));
        value.push(&files);
        value
    }
}

async fn read_selected(file: &File) -> Result<Uint8Array, String> {
    let buffer = JsFuture::from(file.array_buffer())
        .await
        .map_err(|_| format!("couldn’t read {}", file.name()))?;
    Ok(Uint8Array::new(&buffer))
}

fn stored_files(value: &JsValue) -> Result<(bool, Files), String> {
    let damaged = "the saved language pack is unreadable";
    let value = value.dyn_ref::<Array>().ok_or(damaged)?;
    let selected = value.get(1).as_bool().ok_or(damaged)?;
    let files: Array = value.get(2).dyn_into().map_err(|_| damaged)?;
    let mut result = BTreeMap::new();
    for file in files.iter() {
        let file = file.dyn_ref::<Array>().ok_or(damaged)?;
        let name = file.get(0).as_string().ok_or(damaged)?;
        let bytes: Uint8Array = file.get(1).dyn_into().map_err(|_| damaged)?;
        if result.insert(name, bytes).is_some() {
            return Err(damaged.into());
        }
    }
    Ok((selected, result))
}

#[derive(Default, Clone)]
pub(crate) struct State {
    pub installed: Option<Candidate>,
    pub selected: bool,
    pub ready: bool,
    pub unreadable: Option<String>,
    token: Option<String>,
}

pub(crate) enum SaveError {
    LibraryChanged(Option<ActiveLibrary>),
    Other(String),
}

/// Reactive state scoped to the current English Reader.
#[derive(Clone, Copy)]
pub struct RulesLanguage {
    state: RwSignal<SendWrapper<State>>,
}

/// Gets the language state inside the installed site's Reader subtree.
pub fn use_rules_language() -> RulesLanguage {
    expect_context()
}

impl RulesLanguage {
    pub(crate) fn provide(library: Library) {
        let language = Self {
            state: RwSignal::new(SendWrapper::new(State::default())),
        };
        provide_context(language);
        spawn_local(language.load(library));
    }

    /// Tracks the verified installation independently of the reading preference.
    pub fn installed(self) -> Option<Rc<Pack>> {
        self.state.with(|state| {
            state
                .installed
                .as_ref()
                .map(|candidate| candidate.pack.clone())
        })
    }

    /// Tracks the current selection. Returns English fallback during startup or recovery.
    pub fn active(self) -> Option<Rc<Pack>> {
        self.state.with(|state| {
            if state.selected {
                state
                    .installed
                    .as_ref()
                    .map(|candidate| candidate.pack.clone())
            } else {
                None
            }
        })
    }

    pub(crate) fn stored_pack_unavailable(self) -> bool {
        self.state
            .with(|state| state.token.is_some() && state.unreadable.is_some())
    }

    pub(crate) fn snapshot(self) -> State {
        self.state.with(|state| State::clone(state))
    }

    async fn load(self, library: Library) {
        let mut state = State {
            ready: true,
            ..State::default()
        };
        match store::rules_language_record().await {
            Ok(value) if value.is_undefined() => {}
            Ok(value) => {
                state.token = value
                    .dyn_ref::<Array>()
                    .and_then(|array| array.get(0).as_string());
                match stored_files(&value) {
                    Ok((selected, files)) => match Candidate::restore(&library, files).await {
                        Ok(candidate) => {
                            state.selected = selected && candidate.usable();
                            state.installed = Some(candidate);
                        }
                        Err(error) => state.unreadable = Some(error),
                    },
                    Err(error) => state.unreadable = Some(error),
                }
            }
            Err(error) => state.unreadable = Some(error.to_string()),
        }
        self.state.try_set(SendWrapper::new(state));
    }

    /// Commits one complete replacement. The old selection stays live until IDB confirms it.
    pub(crate) async fn save(
        self,
        library: Library,
        candidate: Option<Candidate>,
        selected: bool,
    ) -> Result<(), SaveError> {
        let selected = selected && candidate.as_ref().is_some_and(Candidate::usable);
        let expected = self.state.with_untracked(|state| state.token.clone());
        let token = format!("{}-{}", js_sys::Date::now(), js_sys::Math::random());
        let next = candidate
            .as_ref()
            .map(|candidate| candidate.storage_value(&token, selected));
        match store::write_rules_language(library.active(), expected.as_deref(), next.as_ref())
            .await
            .map_err(|error| SaveError::Other(error.to_string()))?
        {
            RulesLanguageWrite::Saved => {}
            RulesLanguageWrite::PackChanged => {
                self.load(library).await;
                return Err(SaveError::Other(
                    "another tab changed the saved language pack. Try again.".into(),
                ));
            }
            RulesLanguageWrite::LibraryChanged(current) => {
                return Err(SaveError::LibraryChanged(current));
            }
        }
        self.state.try_set(SendWrapper::new(State {
            installed: candidate,
            selected,
            ready: true,
            unreadable: None,
            token: next.map(|_| token),
        }));
        Ok(())
    }
}
