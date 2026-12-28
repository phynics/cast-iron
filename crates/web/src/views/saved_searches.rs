//! A saved search keeps a name and the same route a reader can share. Results and book
//! preferences belong to the library that opens it.
use super::{live_list::LoadedFacets, share_entry, share_set::page_address};
use crate::focus_guard::focus_by_id;
use crate::route::{self, Route};
use crate::{habitat, rating, store};
use cast_iron_schema::EntryKind;
use leptos::prelude::*;
use leptos::task::spawn_local;
use serde::{Deserialize, Serialize};

const KEY: &str = store::KEY_SAVED_SEARCHES;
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

fn change(
    list: &mut Vec<Saved>,
    old: Option<&Saved>,
    name: Option<&str>,
    href: &str,
) -> Result<(), &'static str> {
    let name = name.map(str::trim);
    if let Some(name) = name {
        if name.is_empty() {
            return Err("Enter a name for this search.");
        }
        if list
            .iter()
            .any(|row| Some(row) != old && row.name.eq_ignore_ascii_case(name))
        {
            return Err("That name is already taken. Choose another name.");
        }
    }
    if let Some(old) = old {
        let at = list.iter().position(|row| row == old).ok_or(CONFLICT)?;
        if let Some(name) = name {
            list[at].name = name.into();
        } else {
            list.remove(at);
        }
    } else if let Some(name) = name {
        list.insert(
            0,
            Saved {
                name: name.into(),
                href: href.into(),
            },
        );
    }
    Ok(())
}

async fn save(
    old: Option<Saved>,
    name: Option<String>,
    href: String,
) -> Result<Vec<Saved>, &'static str> {
    let (raw, mut list) = read().await?;
    change(&mut list, old.as_ref(), name.as_deref(), &href)?;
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

fn editor(
    old: Option<Saved>,
    href: String,
    cancel: Callback<()>,
    done: Callback<Vec<Saved>>,
) -> AnyView {
    let input = NodeRef::<leptos::html::Input>::new();
    let busy = RwSignal::new(false);
    let error = RwSignal::new("");
    let initial = old.as_ref().map(|s| s.name.clone()).unwrap_or_default();
    let rename = old.is_some();
    let commit = Callback::new(move |name: Option<String>| {
        if busy.get_untracked() {
            return;
        }
        busy.set(true);
        let pending = save(old.clone(), name, href.clone());
        spawn_local(async move {
            let result = pending.await;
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
                if let Some(node) = input.get_untracked() { commit.run(Some(node.value())); }
            }>
            <label>"Search name"
                <input type="text" node_ref=input autocomplete="off" required maxlength="100"
                    prop:value=initial />
            </label>
            <div class="actions">
                <button class="btn btn-primary" disabled=move || busy.get() type="submit">
                    {if rename { "Rename" } else { "Save" }}
                </button>
                <button class="btn" disabled=move || busy.get() type="button"
                    on:click=move |_| cancel.run(())>"Cancel"</button>
                {rename.then(|| view! {
                    <button class="text-btn" disabled=move || busy.get() type="button"
                        on:click=move |_| commit.run(None)>"Remove search"</button>
                })}
            </div>
            <span class="error" role="alert">{move || error.get()}</span>
        </form>
    }
    .into_any()
}

/// On the empty Search screen, independent of the recent history and its Clear action.
pub(super) fn saved() -> AnyView {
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
        {move || (!error.get().is_empty()).then(|| view! { <p class="error">{error.get()}</p> })}
        {move || rows.with(|list| (!list.is_empty()).then(|| {
            let items = list.iter().enumerate().map(|(i, row)| {
                let link = match destination(&Route::parse(&row.href)) {
                    Some(href) => view! { <a href=href>{row.name.clone()}</a> }.into_any(),
                    None => view! { <span>{row.name.clone()}" (unavailable)"</span> }.into_any(),
                };
                let row = row.clone();
                view! {
                    <li>
                        {link}
                        <button type="button" class="text-btn" id=format!("edit-search-{i}")
                            aria-label=format!("Edit {}", row.name)
                            aria-expanded=move || (editing.get() == Some(i)).to_string()
                            on:click=move |_| editing.set(Some(i))>"Edit"</button>
                        {move || (editing.get() == Some(i)).then(|| editor(Some(row.clone()), String::new(), close, done))}
                    </li>
                }
            }).collect_view();
            view! {
                <section aria-labelledby="saved-heading">
                    <h2 id="saved-heading">"Saved searches"</h2>
                    <ul class="saved-searches">{items}</ul>
                </section>
            }
        }))}
    }.into_any()
}

fn unavailable(field: &str, value: &str, rows: &crate::list_filter::RowFacets) -> bool {
    match field {
        "terrain" => !habitat::TERRAINS.contains(&value),
        "climate" => !matches!(value, "cold" | "temperate" | "warm"),
        "include" => !matches!(value, "broad" | "unknown"),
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
            Panel::Save => Some(editor(None, target, close, done)),
            Panel::Share => {
                let address = shared_link(&page_address(), &target);
                let url = Memo::new(move |_| {
                    if pending.get() || !active(Panel::Share) {
                        String::new()
                    } else {
                        address.clone()
                    }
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
                        <p>"Only the search and filters are shared. Results depend on the other reader’s active books."</p>
                        {share_entry::link_actions(url, status)}
                    </div>
                }.into_any())
            }
        }
    };
    let parameters = Memo::new(move |_| {
        let route = current.get();
        let raw = route::current_hash();
        let args = |s: &str| s.split_once('?').map_or(0, |(_, q)| q.split('&').count());
        let shared = raw
            .split_once('?')
            .is_some_and(|(_, q)| q.split('&').any(|p| p == "shared=1"));
        (
            shared,
            args(&raw) > args(&route.href()) + usize::from(shared),
        )
    });
    view! {
        <div class="search-actions" hidden=move || href.with(Option::is_none)>
            <button type="button" class="text-btn" id="save-search"
                aria-expanded=move || active(Panel::Save).to_string()
                on:click=move |_| toggle(Panel::Save)>"Save search"</button>
            <button type="button" class="text-btn" id="share-list"
                aria-expanded=move || active(Panel::Share).to_string()
                on:click=move |_| toggle(Panel::Share)>"Share list"</button>
            <span role="status">{move || message.get()}</span>
            {content}
        </div>
        {move || parameters.get().0.then(|| view! {
            <p class="hint">"This list uses your active books. Your results may differ."</p>
        })}
        {move || (parameters.get().1 || invalid.get()).then(|| view! {
            <p class="notice" role="status">"Some filters are unavailable in this library. Check the filters or reset the list."</p>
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
        change(&mut list, None, Some(" Wolf "), "#/search?q=wolf").unwrap();
        let first = list[0].clone();
        assert!(change(&mut list, None, Some("wolf"), "#/search?q=fire").is_err());
        change(&mut list, Some(&first), Some("Pack"), "").unwrap();
        assert!(change(&mut list, Some(&first), None, "").is_err());
        assert_eq!(list[0].href, first.href);
        let renamed = list[0].clone();
        change(&mut list, Some(&renamed), None, "").unwrap();
        assert!(list.is_empty());
    }
}
