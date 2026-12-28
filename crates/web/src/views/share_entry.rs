//! An ordinary entry address works in the installed reader, a browser and Prepared Cast Iron.
//! Only the printed entry and heading travel. Picks and book sets have their own share actions.

use super::{entry_contents, icons, saved_searches, share_set::page_address};
use crate::js;
use crate::route::{self, Route};
use crate::single_file::WEBSITE;
use cast_iron_schema::{EntryId, RuleEntry};
use leptos::prelude::*;
use leptos::task::spawn_local;

fn address(base: &str, id: &EntryId, heading: &str) -> String {
    let anchor = (!heading.is_empty()).then(|| heading.to_string());
    format!("{base}{}", Route::entry_at(id.clone(), anchor).href())
}

pub(super) fn control(entry: &RuleEntry, revised: bool) -> impl IntoView + use<> {
    let id = entry.id.clone();
    let headings = entry_contents::headings(&entry.body);
    let current = route::use_route();
    let open = RwSignal::new(false);
    let button = NodeRef::<leptos::html::Button>::new();
    view! {
        <button class="btn share-entry" type="button" node_ref=button
            aria-label=format!("Share {}", entry.title) title="Share this entry"
            aria-expanded=move || open.get().to_string()
            on:click=move |_| open.update(|value| *value = !*value)>
            {icons::install_share()}
        </button>
        {move || open.get().then(|| {
            // Read the live place when the panel opens. An index jump keeps the entry mounted.
            let selected = current.with(|route| {
                let anchor = route.anchor()?;
                headings.iter().find(|h| h.anchor == anchor || h.title == anchor)
                    .map(|h| h.anchor.clone())
            }).unwrap_or_default();
            let heading = RwSignal::new(selected.clone());
            let message = RwSignal::new("");
            let base = page_address();
            let id = id.clone();
            let url = Memo::new(move |_| address(&base, &id, &heading.get()));
            let pick = (!headings.is_empty()).then(|| view! {
                <label>"Link to"
                    <select on:change=move |event| {
                        heading.set(event_target_value(&event));
                        message.set("");
                    }>
                        <option value="">"Whole entry"</option>
                        {headings.iter().zip(entry_contents::share_labels(&headings)).map(|(h, label)| view! {
                            <option value=h.anchor.clone() selected=h.anchor == selected prop:selected=h.anchor == selected>{label}</option>
                        }).collect_view()}
                    </select>
                </label>
            });
            view! {
                <div class="entry-sharing" on:keydown=move |event| {
                    if event.key() == "Escape" {
                        open.set(false);
                        if let Some(node) = button.get_untracked() { let _ = node.focus(); }
                    }
                }>
                    {revised.then(|| view! {
                        <p>"Visitors see the original rule. Readers with the library installed see the version from their own active books."</p>
                    })}
                    {pick}
                    {link_actions(url, message)}
                </div>
            }
        })}
    }
}

/// The same share sheet, clipboard and selectable fallback serve rules and lists.
pub(super) fn link_actions(url: Memo<String>, message: RwSignal<&'static str>) -> AnyView {
    let native = js::can_share_link(&url.get_untracked()).unwrap_or(false);
    view! {
        <div class="actions">
            {native.then(|| view! {
                <button class="btn btn-primary" type="button" on:click=move |_| {
                    message.set("");
                    let link = url.get_untracked();
                    if link.is_empty() { return; }
                    spawn_local(async move {
                        if js::share_link(&link).await.is_err() {
                            message.try_set("Couldn’t share. Copy the link instead.");
                        }
                    });
                }>"Share…"</button>
            })}
            <button class="btn" type="button" on:click=move |_| {
                let link = url.get_untracked();
                if link.is_empty() { return; }
                spawn_local(async move {
                    let result = js::copy_text(&link).await;
                    if url.try_get_untracked().as_ref() == Some(&link) {
                        message.try_set(if result.is_ok() { "Link copied." }
                            else { "Select the link below and copy it." });
                    }
                });
            }>"Copy Cast Iron link"</button>
            <span role="status">{move || message.get()}</span>
        </div>
        <input type="text" readonly aria-label="Cast Iron link"
            prop:value=move || url.get() on:click=move |ev| {
                event_target::<web_sys::HtmlInputElement>(&ev).select();
            } />
    }
    .into_any()
}

// A chat viewer may have no access to the Home Screen app’s offline storage. A pasted address
// is data for this reader only. Never navigate to it, import choices, or read the clipboard.
fn pasted(text: &str, base: &str) -> Option<Route> {
    let (from, hash) = text.trim().split_once('#')?;
    if from != WEBSITE && (base.is_empty() || from != base) {
        return None;
    }
    match Route::parse(&format!("#{hash}")) {
        Route::Entry { id, anchor, .. } => Some(Route::entry_at(id, anchor)),
        list => saved_searches::destination(&list).map(|_| list),
    }
}

pub(super) fn open_link() -> impl IntoView {
    let input = NodeRef::<leptos::html::Input>::new();
    let invalid = RwSignal::new(false);
    view! {
        <details class="article-contents open-entry-link">
            <summary>{icons::chevron_right("disclosure-chevron")}"Open a Cast Iron link"</summary>
            <form on:submit=move |event| {
                event.prevent_default();
                if let Some(field) = input.get_untracked() {
                    if let Some(route) = pasted(&field.value(), &page_address()) {
                        // If Home removes the focused input, WebKit can scroll to its former
                        // selection after the entry has already jumped to the linked heading.
                        let _ = field.blur();
                        if saved_searches::destination(&route).is_some() {
                            // Preserve the original filter parameters so the list can report
                            // obsolete choices. Only navigate within this reader, never to
                            // the pasted origin or any other route.
                            let raw = field.value();
                            if let Some((_, hash)) = raw.trim().split_once('#') {
                                route::navigate_hash(hash);
                            }
                        } else {
                            route::navigate(&route);
                        }
                    } else {
                        invalid.set(true);
                    }
                }
            }>
                <label>"Paste an entry link or list link"
                    <input node_ref=input type="text" autocomplete="off" autocapitalize="off"
                        spellcheck="false" on:input=move |_| invalid.set(false) />
                </label>
                <button type="submit" class="btn">"Open link"</button>
            </form>
            {move || invalid.get().then(|| view! {
                <p class="error" role="alert">"Use a Cast Iron link to a rule or heading. You can also open a shared list."</p>
            })}
        </details>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_heading_round_trips_without_a_build_or_a_book() {
        let base = "https://example.org/rules/pf/";
        let id = EntryId::parse("ref/class/wizard").unwrap();
        let link = address(base, &id, "a & b");
        assert_eq!(
            link,
            format!("{base}#/entry/ref/class/wizard?a=a%20%26%20b")
        );
        assert_eq!(
            pasted(&format!("{link}&book=core-rulebook&pick=abc"), base),
            Some(Route::entry_at(id.clone(), Some("a & b".into())))
        );
        assert_eq!(
            pasted(&address(WEBSITE, &id, ""), base),
            Some(Route::entry(id))
        );
    }

    #[test]
    fn pasted_links_never_leave_the_reader_or_apply_settings() {
        for text in [
            "https://elsewhere.invalid/#/entry/ref/spell/fly",
            "javascript:alert(1)",
            "#/entry/ref/spell/fly",
            &format!("{WEBSITE}#/books/manage?set=ABC"),
        ] {
            assert!(pasted(text, WEBSITE).is_none());
        }
    }
}
