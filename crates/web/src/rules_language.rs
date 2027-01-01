//! Optional local rules overlays for the current English Reader.
mod verify;

use crate::library::Library;
use crate::store::{self, ActiveLibrary, RulesLanguageWrite};
use cast_iron_schema::EntryId;
use cast_iron_schema::language_pack::{
    Content, Lookup, MAX_STORED, PilotManifest, SourcePack, VerifiedMode,
};
use js_sys::{Array, Uint8Array};
use leptos::{prelude::*, task::spawn_local};
use send_wrapper::SendWrapper;
use std::{
    collections::{BTreeMap, BTreeSet},
    rc::Rc,
};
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
    machine: BTreeSet<EntryId>,
    compounds: BTreeMap<String, Vec<EntryId>>,
    lookup: Lookup,
    provisional: Option<VerifiedMode>,
}

#[derive(Eq, Ord, PartialEq, PartialOrd)]
pub(crate) struct Origin {
    pub edition: String,
    pub revision: String,
    pub rights: String,
}

impl Pack {
    pub(crate) fn has_provisional(&self) -> bool {
        self.provisional
            .as_ref()
            .is_some_and(|mode| !mode.usable.is_empty())
    }
}

/// The verified pack and the preview preference at the time of this reactive read.
#[derive(Clone)]
pub(crate) struct PackView {
    pack: Rc<Pack>,
    preview: bool,
}

impl PartialEq for PackView {
    fn eq(&self, other: &Self) -> bool {
        self.preview == other.preview && Rc::ptr_eq(&self.pack, &other.pack)
    }
}

// The compiler's composed notice includes this sentence even for mixed-source entries.
const MACHINE_NOTICE: &str =
    "Maschinell übersetzt (Machine translation). Englisch bleibt maßgeblich.";

fn compound_key(title: &str) -> String {
    title
        .chars()
        .filter(|ch| !ch.is_whitespace() && !matches!(ch, '-' | '‐' | '‑'))
        .flat_map(char::to_lowercase)
        .collect()
}

#[derive(Clone, Copy)]
pub(crate) enum TranslationStatus {
    Machine,
    Provisional,
}

impl PackView {
    pub(crate) fn locale(&self) -> &str {
        &self.pack.source.locale
    }

    fn provisional(&self, id: &EntryId) -> bool {
        self.pack
            .provisional
            .as_ref()
            .is_some_and(|mode| mode.usable.contains(id))
    }

    /// Machine attribution takes priority over the preview status for a visible overlay.
    pub(crate) fn translation_status(&self, id: &EntryId) -> Option<TranslationStatus> {
        self.overlay(id)?;
        if self.pack.machine.contains(id) {
            Some(TranslationStatus::Machine)
        } else {
            self.provisional(id)
                .then_some(TranslationStatus::Provisional)
        }
    }

    /// An absent overlay or field means the reader should use its English value.
    pub(crate) fn overlay(&self, id: &EntryId) -> Option<&Content> {
        if !self.preview && self.provisional(id) {
            return None;
        }
        self.pack.overlays.get(id)
    }

    pub(crate) fn lookup(&self, title: &str) -> impl Iterator<Item = &EntryId> {
        let reviewed = self.pack.lookup.find(title);
        let provisional = self
            .pack
            .provisional
            .as_ref()
            .filter(|_| self.preview)
            .and_then(|mode| mode.lookup.find(title));
        let compounds = (self.locale() == "de")
            .then(|| self.pack.compounds.get(&compound_key(title)))
            .flatten();
        reviewed
            .into_iter()
            .flatten()
            .chain(provisional.into_iter().flatten())
            .chain(compounds.into_iter().flatten().filter(move |id| {
                self.overlay(id).is_some()
                    && !reviewed.is_some_and(|ids| ids.contains(*id))
                    && !provisional.is_some_and(|ids| ids.contains(*id))
            }))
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
        if selection.len() > chunk_count + 6 {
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
        self.pack.manifest.coverage.translated_entries != 0 || self.pack.has_provisional()
    }

    fn storage_value(&self, token: &str, selected: bool, preview: bool) -> Array {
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
        value.push(&JsValue::from_bool(preview));
        value
    }
}

async fn read_selected(file: &File) -> Result<Uint8Array, String> {
    let buffer = JsFuture::from(file.array_buffer())
        .await
        .map_err(|_| format!("couldn’t read {}", file.name()))?;
    Ok(Uint8Array::new(&buffer))
}

fn stored_files(value: &JsValue) -> Result<(bool, Files, bool), String> {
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
    let preview = value.get(3);
    let preview = if preview.is_undefined() {
        false
    } else {
        preview.as_bool().ok_or(damaged)?
    };
    Ok((selected, result, preview))
}

#[derive(Default, Clone)]
pub(crate) struct State {
    pub installed: Option<Candidate>,
    pub selected: bool,
    pub preview: bool,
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

    /// Search retains verified reviewed titles in English mode.
    pub(crate) fn installed(self) -> Option<PackView> {
        self.pack_view(false)
    }

    /// Tracks the current selection. Returns English fallback during startup or recovery.
    pub(crate) fn active(self) -> Option<PackView> {
        self.pack_view(true)
    }

    fn pack_view(self, require_selected: bool) -> Option<PackView> {
        self.state.with(|state| {
            if require_selected && !state.selected {
                return None;
            }
            Some(PackView {
                pack: state.installed.as_ref()?.pack.clone(),
                preview: state.selected && state.preview,
            })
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
                    Ok((selected, files, preview)) => {
                        match Candidate::restore(&library, files).await {
                            Ok(candidate) => {
                                state.selected = selected && candidate.usable();
                                state.preview = preview && candidate.pack.has_provisional();
                                state.installed = Some(candidate);
                            }
                            Err(error) => state.unreadable = Some(error),
                        }
                    }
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
        preview: bool,
    ) -> Result<(), SaveError> {
        let selected = selected && candidate.as_ref().is_some_and(Candidate::usable);
        let (expected, preview) = self.state.with_untracked(|state| {
            // Consent is tied to the verified installation. Any replacement starts off.
            let preview = preview
                && candidate
                    .as_ref()
                    .zip(state.installed.as_ref())
                    .is_some_and(|(next, current)| {
                        Rc::ptr_eq(&next.pack, &current.pack) && next.pack.has_provisional()
                    });
            (state.token.clone(), preview)
        });
        let token = format!("{}-{}", js_sys::Date::now(), js_sys::Math::random());
        let next = candidate
            .as_ref()
            .map(|candidate| candidate.storage_value(&token, selected, preview));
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
            preview,
            ready: true,
            unreadable: None,
            token: next.map(|_| token),
        }));
        Ok(())
    }
}
