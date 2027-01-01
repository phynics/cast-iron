//! An ordinary entry address works in the installed reader, a browser and Prepared Cast Iron.
//! Only the printed entry and heading travel. Picks and book sets have their own share actions.

use super::{entry_contents, icons, saved_searches, share_set::page_address, util::Shared};
use crate::js;
use crate::route::{self, Route};
use crate::single_file::WEBSITE;
use crate::ui_language::{UiLanguage, use_ui_language};
use crate::views::discovery_language::{label as ui_label, translate as ui_text};
use cast_iron_schema::{EntryId, RuleEntry};
use leptos::prelude::*;
use leptos::task::spawn_local;

fn address(base: &str, id: &EntryId, heading: &str) -> String {
    let anchor = (!heading.is_empty()).then(|| heading.to_string());
    format!("{base}{}", Route::entry_at(id.clone(), anchor).href())
}

pub(super) fn control(
    entry: &RuleEntry,
    revised: bool,
    headings: Shared<Vec<entry_contents::Heading>>,
) -> impl IntoView + use<> {
    let language = use_ui_language();
    let title = entry.title.clone();
    let id = entry.id.clone();
    let current = route::use_route();
    let open = RwSignal::new(false);
    let button = NodeRef::<leptos::html::Button>::new();
    view! {
        <button class="btn share-entry" type="button" node_ref=button
            aria-label=move || match language.get() {
                UiLanguage::English => format!("Share {title}"),
                UiLanguage::German => format!("„{title}“ teilen"),
            }
            title=ui_label("Share this entry")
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
                <label>{ui_label("Link to")}
                    <select on:change=move |event| {
                        heading.set(event_target_value(&event));
                        message.set("");
                    }>
                        <option value="">{ui_label("Whole entry")}</option>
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
                        <p>{ui_label("Visitors see the original rule. Readers with the library installed see the version from their own active books.")}</p>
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
    let language = use_ui_language();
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
                }>{ui_label("Share…")}</button>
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
            }>{ui_label("Copy Cast Iron link")}</button>
            <span role="status">{move || ui_text(language.get(), message.get())}</span>
        </div>
        <input type="text" readonly aria-label=ui_label("Cast Iron link")
            prop:value=move || url.get() on:click=move |ev| {
                event_target::<web_sys::HtmlInputElement>(&ev).select();
            } />
    }
    .into_any()
}

// Recognize an address while the reader edits it, including incomplete or unsupported
// links. Only pasted() can decide whether the reader can open it.
pub(super) fn looks_like_link(text: &str) -> bool {
    let text = text.trim_start();
    text.contains("://")
        || text.contains("#/")
        || text.starts_with("//")
        || [
            "http:",
            "https:",
            "www.",
            "javascript:",
            "data:",
            "mailto:",
            "file:",
        ]
        .iter()
        .any(|prefix| {
            text.get(..prefix.len())
                .is_some_and(|s| s.eq_ignore_ascii_case(prefix))
        })
}

// A chat viewer may have no access to the Home Screen app’s offline storage. A pasted address
// is data for this reader only. Never navigate to it, import choices, or read the clipboard.
pub(super) fn pasted(text: &str, base: &str) -> Option<String> {
    let text = text.trim();
    let (from, hash) = text.split_at(text.find('#')?);
    if from != WEBSITE && (base.is_empty() || from != base) {
        return None;
    }
    match Route::parse(hash) {
        Route::Entry { id, anchor, .. } => Some(Route::entry_at(id, anchor).href()),
        // Keep obsolete filter values so the list can warn about them.
        list => saved_searches::destination(&list).map(|_| hash.to_owned()),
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
            Some(Route::entry_at(id.clone(), Some("a & b".into())).href())
        );
        assert_eq!(
            pasted(&address(WEBSITE, &id, ""), base),
            Some(Route::entry(id).href())
        );
    }

    #[test]
    fn addresses_stay_out_of_search_while_being_edited() {
        for text in [
            " https:/",
            "HTTP://example.org",
            "www.example.org",
            "#/settings",
            "javascript:alert(1)",
            "example.org/#/entry/ref/spell/fly",
        ] {
            assert!(looks_like_link(text), "{text}");
        }
        for text in [
            "",
            "magic missile",
            "kind:spell",
            "1/3",
            "Knowledge (local)",
        ] {
            assert!(!looks_like_link(text), "{text}");
        }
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
