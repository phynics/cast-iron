//! A saved search keeps a name and the same route a reader can share. Results and book
//! preferences belong to the library that opens it.
use super::{live_list::LoadedFacets, share_entry, share_set::page_address};
use crate::focus_guard::focus_by_id;
use crate::route::{self, Route};
use crate::ui_language::{UiLanguage, use_ui_language};
use crate::views::discovery_language::{label as ui_label, translate as ui_text};
use crate::{habitat, rating, store};
use cast_iron_schema::EntryKind;
use leptos::prelude::*;
use leptos::task::spawn_local;
use serde::{Deserialize, Serialize};

const KEY: &str = store::KEY_SAVED_SEARCHES;
pub(super) const BACKUP_NOTE: &str =
    "Saved searches stay in this browser profile. Backups don’t include them.";
const READ_ERROR: &str = "Couldn’t read saved searches on this device.";
const CONFLICT: &str = "Saved searches changed in another tab. Reopen Search and try again.";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Saved {
    name: String,
    href: String,
}

/// Never use arbitrary stored text as a link or copy the browser's query string. In particular,
/// an encounter's party limits and a class cart's choices are private to their own tools.
pub(super) fn destination(route: &Route) -> Option<String> {
    match route {
        Route::Search {
            q,
            kinds,
            sources,
            facets,
            linked,
            ..
        } if !q.trim().is_empty()
            || !kinds.is_empty()
            || !sources.is_empty()
            || !facets.is_empty()
            || linked.is_some() => {}
        Route::BrowseKind {
            kind: EntryKind::Creature | EntryKind::Spell,
            adds: false,
            facets,
            ..
        } if !facets.iter().any(|(key, _)| key == habitat::PARTY) => {}
        Route::SpellList { .. } => {}
        _ => return None,
    }
    // A book's own list includes its printed entries even if the book is disabled.
    // Reopen it as an editable filter over the current reader's active books instead.
    if let Route::BrowseKind {
        source: Some(book), ..
    } = route
    {
        let mut list = route.with_source(None);
        if let Route::BrowseKind { facets, .. } = &mut list {
            facets.retain(|(key, _)| key != "book");
            facets.push(("book".into(), book.clone()));
        }
        return Some(list.href());
    }
    Some(route.href())
}

fn shared_link(base: &str, href: &str) -> String {
    let base = base.split(['?', '#']).next().unwrap_or_default();
    let separator = if href.contains('?') { '&' } else { '?' };
    format!("{base}{href}{separator}shared=1")
}

async fn read() -> Result<(Option<String>, Vec<Saved>), &'static str> {
    let raw = store::get_meta::<String>(KEY)
        .await
        .map_err(|_| READ_ERROR)?;
    let list = raw
        .as_deref()
        .map(|text| serde_json::from_slice(text.as_bytes()))
        .transpose()
        .map_err(|_| READ_ERROR)?
        .unwrap_or_default();
    Ok((raw, list))
}

enum Change {
    Add(Saved),
    Rename(Saved, String),
    Remove(Saved),
}

fn change(list: &mut Vec<Saved>, edit: Change) -> Result<(), &'static str> {
    let position = |old: &Saved| list.iter().position(|row| row == old).ok_or(CONFLICT);
    let (mut row, at) = match edit {
        Change::Remove(old) => {
            list.remove(position(&old)?);
            return Ok(());
        }
        Change::Rename(mut old, name) => {
            let at = position(&old)?;
            old.name = name;
            (old, Some(at))
        }
        Change::Add(new) => (new, None),
    };
    row.name = row.name.trim().into();
    if row.name.is_empty() {
        return Err("Enter a name for this search.");
    }
    if list
        .iter()
        .enumerate()
        .any(|(i, other)| Some(i) != at && other.name.eq_ignore_ascii_case(&row.name))
    {
        return Err("That name is already taken. Choose another name.");
    }
    match at {
        Some(i) => list[i] = row,
        None => list.insert(0, row),
    }
    Ok(())
}

async fn save(edit: Change) -> Result<Vec<Saved>, &'static str> {
    let (raw, mut list) = read().await?;
    change(&mut list, edit)?;
    let error = "Couldn’t save the change on this device. Try again.";
    let next = serde_json::to_string(&list).map_err(|_| error)?;
    if store::compare_meta(KEY, raw.as_deref(), &next)
        .await
        .map_err(|_| error)?
        .is_some()
    {
        return Err(CONFLICT);
    }
    Ok(list)
}

enum Editor {
    New(String),
    Existing(Saved),
}

fn editor(target: Editor, cancel: Callback<()>, done: Callback<Vec<Saved>>) -> AnyView {
    let language = use_ui_language();
    let input = NodeRef::<leptos::html::Input>::new();
    let busy = RwSignal::new(false);
    let error = RwSignal::new("");
    let (old, note_id) = match &target {
        Editor::New(_) => (None, "save-search-note"),
        Editor::Existing(row) => (Some(row.clone()), "edit-search-note"),
    };
    let initial = old.as_ref().map(|s| s.name.clone()).unwrap_or_default();
    let commit = Callback::new(move |edit: Change| {
        if busy.get_untracked() {
            return;
        }
        busy.set(true);
        spawn_local(async move {
            let result = save(edit).await;
            if busy.try_set(false).is_some() {
                return;
            }
            match result {
                Ok(list) => done.run(list),
                Err(message) => {
                    error.set(message);
                    if let Some(field) = input.get_untracked() {
                        let _ = field.focus();
                    }
                }
            }
        });
    });
    input.on_load(|node| {
        let _ = node.focus();
        node.select();
    });
    view! {
        <form class="entry-sharing search-editor"
            on:keydown=move |ev| {
                if ev.key() == "Escape" && !ev.is_composing() && !busy.get_untracked() {
                    ev.prevent_default();
                    ev.stop_propagation();
                    cancel.run(());
                }
            }
            on:submit=move |ev| {
                ev.prevent_default();
                if let Some(node) = input.get_untracked() {
                    let name = node.value();
                    commit.run(match &target {
                        Editor::New(href) => Change::Add(Saved { name, href: href.clone() }),
                        Editor::Existing(row) => Change::Rename(row.clone(), name),
                    });
                }
            }>
            <label>{ui_label("Search name")}
                <input type="text" node_ref=input autocomplete="off" required maxlength="100"
                    aria-describedby=note_id prop:value=initial />
            </label>
            <small class="hint" id=note_id>{crate::ui_language::label(BACKUP_NOTE, "Gespeicherte Suchen bleiben in diesem Browserprofil. Sie sind in Sicherungen nicht enthalten.")}</small>
            <div class="actions">
                <button class="btn btn-primary" disabled=move || busy.get() type="submit">
                    {crate::ui_language::label(
                        if old.is_some() { "Rename" } else { "Save" },
                        if old.is_some() { "Umbenennen" } else { "Speichern" },
                    )}
                </button>
                <button class="btn" disabled=move || busy.get() type="button"
                    on:click=move |_| cancel.run(())>{ui_label("Cancel")}</button>
                {old.map(|row| view! {
                    <button class="text-btn" disabled=move || busy.get() type="button"
                        on:click=move |_| commit.run(Change::Remove(row.clone()))>{ui_label("Remove search")}</button>
                })}
            </div>
            <span class="error" role="alert">{move || ui_text(language.get(), error.get())}</span>
        </form>
    }
    .into_any()
}

/// On the empty Search screen, independent of the recent history and its Clear action.
pub(super) fn saved() -> AnyView {
    let language = use_ui_language();
    let rows = RwSignal::new(Vec::<Saved>::new());
    let error = RwSignal::new("");
    let part = route::late_part();
    spawn_local(async move {
        match read().await {
            Ok((_, list)) => {
                rows.try_set(list);
            }
            Err(message) => {
                error.try_set(message);
            }
        }
        drop(part);
    });
    let editing = RwSignal::new(None::<usize>);
    let close = Callback::new(move |()| {
        let at = editing.get_untracked().unwrap_or_default();
        editing.set(None);
        request_animation_frame(move || {
            if let Some(len) = rows.try_with(Vec::len) {
                if len == 0 {
                    focus_by_id("search-input");
                } else {
                    focus_by_id(&format!("edit-search-{}", at.min(len - 1)));
                }
            }
        });
    });
    let done = Callback::new(move |list| {
        rows.set(list);
        close.run(());
    });
    view! {
        {move || (!error.get().is_empty()).then(|| view! { <p class="error">{ui_text(language.get(), error.get())}</p> })}
        {move || rows.with(|list| (!list.is_empty()).then(|| {
            let items = list.iter().enumerate().map(|(i, row)| {
                let link = match destination(&Route::parse(&row.href)) {
                    Some(href) => view! { <a href=href>{row.name.clone()}</a> }.into_any(),
                    None => view! { <span>{row.name.clone()}{ui_label(" (unavailable)")}</span> }.into_any(),
                };
                let row = row.clone();
                let name = row.name.clone();
                view! {
                    <li>
                        {link}
                        <button type="button" class="text-btn" id=format!("edit-search-{i}")
                            aria-label=move || match language.get() {
                                UiLanguage::English => format!("Edit {name}"),
                                UiLanguage::German => format!("„{name}“ bearbeiten"),
                            }
                            aria-expanded=move || (editing.get() == Some(i)).to_string()
                            on:click=move |_| editing.set(Some(i))>{ui_label("Edit")}</button>
                        {move || (editing.get() == Some(i)).then(|| editor(Editor::Existing(row.clone()), close, done))}
                    </li>
                }
            }).collect_view();
            view! {
                <section aria-labelledby="saved-heading">
                    <h2 id="saved-heading">{ui_label("Saved searches")}</h2>
                    <ul class="saved-searches">{items}</ul>
                </section>
            }
        }))}
    }.into_any()
}

fn unavailable(field: &str, value: &str, rows: &crate::list_filter::RowFacets) -> bool {
    match field {
        "terrain" => !habitat::TERRAINS.contains(&value),
        "climate" => !habitat::CLIMATES.contains(&value),
        "include" => !habitat::INCLUDES.contains(&value),
        "cr" if rating::SCALE.contains(&value) => false,
        _ => !rows
            .values(field)
            .iter()
            .any(|v| v.value.eq_ignore_ascii_case(value)),
    }
}

pub(super) fn list(edit: super::name_filter::NameEdit, loaded: LoadedFacets) -> AnyView {
    let current = route::use_route();
    let invalid = Signal::derive(move || {
        current.with(|route| {
            let choices = match route {
                Route::BrowseKind { facets, .. } | Route::SpellList { facets, .. } => facets,
                _ => return false,
            };
            loaded.with(|ready| {
                let Some(Ok(rows)) = ready else { return false };
                choices.iter().any(|(k, v)| unavailable(k, v, rows))
            })
        })
    });
    actions(
        Callback::new(move |()| edit.flush()),
        Signal::derive(move || edit.pending()),
        invalid,
    )
}

#[derive(Clone, Copy, PartialEq)]
enum Panel {
    Save,
    Share,
}

pub(super) fn actions(
    flush: Callback<()>,
    pending: Signal<bool>,
    invalid: Signal<bool>,
) -> AnyView {
    let current = route::use_route();
    let language = use_ui_language();
    let href = Memo::new(move |_| current.with(destination));
    let opened = RwSignal::new(None::<(Panel, String)>);
    let panel = Memo::new(move |_| {
        opened.with(|state| {
            let (which, at) = state.as_ref()?;
            href.with(|target| {
                (!pending.get() && target.as_ref() == Some(at)).then(|| (*which, at.clone()))
            })
        })
    });
    let active = move |which| panel.with(|p| p.as_ref().is_some_and(|(kind, _)| *kind == which));
    let message = RwSignal::new("");
    super::util::effect(move || {
        href.track();
        message.set("");
        if panel.get_untracked().is_none() {
            opened.set(None);
        }
    });
    let close = Callback::new(move |()| {
        let id = if opened.with_untracked(|p| matches!(p, Some((Panel::Share, _)))) {
            "share-list"
        } else {
            "save-search"
        };
        opened.set(None);
        focus_by_id(id);
    });
    let done = Callback::new(move |_: Vec<Saved>| {
        close.run(());
        message.set("Saved in Search.");
    });
    let toggle = move |which| {
        flush.run(());
        message.set("");
        let next = href.get_untracked().map(|at| (which, at));
        opened.update(|p| *p = if *p == next { None } else { next });
    };
    // The controls stay mounted as the query changes. A freshly edited list must never show
    // the preceding query's saved confirmation or share URL.
    let content = move || {
        let (which, target) = panel.get()?;
        match which {
            Panel::Save => Some(editor(Editor::New(target), close, done)),
            Panel::Share => {
                // A click can arrive in the same event as an edit, before the panel
                // leaves the DOM. Use its validated target even for that last click.
                let url = Memo::new(move |_| {
                    panel.with(|p| match p {
                        Some((Panel::Share, href)) => shared_link(&page_address(), href),
                        _ => String::new(),
                    })
                });
                let status = RwSignal::new("");
                Some(view! {
                    <div class="entry-sharing" on:keydown=move |ev| {
                        if ev.key() == "Escape" {
                            ev.prevent_default();
                            ev.stop_propagation();
                            close.run(());
                        }
                    }>
                        <p>{crate::ui_language::label("Only the search and filters are shared. Results depend on the other reader’s active books.", "Der Link teilt nur die Suche und ihre Filter. Die Ergebnisse hängen von den aktiven Büchern der anderen Person ab.")}</p>
                        {share_entry::link_actions(url, status)}
                    </div>
                }.into_any())
            }
        }
    };
    let parameters =
        Memo::new(move |_| current.with(|r| route::list_parameters(r, &route::current_hash())));
    view! {
        <div class="search-actions" hidden=move || href.with(Option::is_none)>
            <button type="button" class="text-btn" id="save-search"
                aria-expanded=move || active(Panel::Save).to_string()
                on:click=move |_| toggle(Panel::Save)>{ui_label("Save search")}</button>
            <button type="button" class="text-btn" id="share-list"
                aria-expanded=move || active(Panel::Share).to_string()
                on:click=move |_| toggle(Panel::Share)>{ui_label("Share list")}</button>
            <span role="status">{move || ui_text(language.get(), message.get())}</span>
            {content}
        </div>
        {move || parameters.get().shared.then(|| view! {
            <p class="hint">{ui_label("This list uses your active books. Your results may differ.")}</p>
        })}
        {move || (parameters.get().dropped || invalid.get()).then(|| view! {
            <p class="notice" role="status">{crate::ui_language::label("Some filters are unavailable in this library. Check the filters or reset the list.", "Einige Filter sind in dieser Bibliothek nicht verfügbar. Prüfe die Filter oder setze die Liste zurück.")}</p>
        })}
    }.into_any()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_use_only_their_own_criteria() {
        let hash = "#/browse/kind/creature?facet=creature_type:undead&facet=creature_type:aberration&facet=cr:3&facet=cr:4&facet=cr:5&facet=cr:6&scope=stat&name=trample&sort=cr";
        let href = destination(&Route::parse(&format!("{hash}&pick=private"))).unwrap();
        assert_eq!(href, hash);
        let printed =
            Route::parse("#/browse/kind/creature?source=bestiary&facet=creature_type:dragon");
        assert_eq!(
            destination(&printed).as_deref(),
            Some("#/browse/kind/creature?facet=creature_type:dragon&facet=book:bestiary"),
        );
        assert_eq!(
            shared_link("https://example.org/sub/?private", &href),
            format!("https://example.org/sub/{hash}&shared=1")
        );
        for bad in [
            "#/search",
            "javascript:alert(1)",
            "#/books/manage?set=A",
            "#/quick/encounter/creatures?name=wolf",
            "#/browse/kind/creature?facet=party_xp:spent",
        ] {
            assert!(destination(&Route::parse(bad)).is_none(), "{bad}");
        }
    }

    #[test]
    fn edits_reject_duplicate_names_and_stale_removals() {
        let mut list = Vec::new();
        let add = |name: &str| {
            Change::Add(Saved {
                name: name.into(),
                href: "#/search?q=wolf".into(),
            })
        };
        change(&mut list, add(" Wolf ")).unwrap();
        assert_eq!(list[0].name, "Wolf");
        let first = list[0].clone();
        assert!(change(&mut list, add("wolf")).is_err());
        change(&mut list, Change::Rename(first.clone(), "Pack".into())).unwrap();
        assert!(change(&mut list, Change::Remove(first.clone())).is_err());
        assert_eq!(list[0].href, first.href);
        let renamed = list[0].clone();
        change(&mut list, Change::Remove(renamed)).unwrap();
        assert!(list.is_empty());
    }
}
