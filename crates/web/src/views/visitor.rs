//! Read a shared rule without installing the library. An entry link stays a normal hash route,
//! including when the reader chooses to download the library at the current place.

use super::fresh::IntoFresh as _;
use super::util::{Shared, effect, local_resource, recovery_details, set_title};
use super::{entry, entry_contents, legal, race_traits, rich, share_entry, sources};
use crate::app::{Boot, boot_check, use_app};
use crate::focus_guard::focus_main;
use crate::load_once::LoadOnce;
use crate::route::{self, Route};
use crate::ui_language::label;
use crate::visitor::Visit;
use cast_iron_schema::{EntryId, EntryKind, RuleEntry};
use leptos::prelude::*;
use std::rc::Rc;

/// A book position, a class tab or a set of picks needs the full reader. Preserve that
/// address through the normal installer, so the visitor never sees a different selection.
pub(crate) fn destination(route: &Route) -> Option<EntryId> {
    match route {
        Route::Entry {
            id,
            book: None,
            section: None,
            arch,
            ..
        } if *arch == Default::default() => Some(id.clone()),
        _ => None,
    }
}

#[component]
pub fn Visitor() -> impl IntoView {
    let app = use_app();
    let current = route::use_route();
    let review = RwSignal::new(false);
    // Keep the verified entry through setup, even if the network goes away. The installer
    // handles new addresses while it is open, including during a running download.
    let id = Memo::new(move |previous: Option<&Option<EntryId>>| {
        if review.get() {
            previous.cloned().flatten()
        } else {
            current.with(destination)
        }
    });
    let session = RwSignal::new(Shared::<LoadOnce<Rc<Visit>>>::default());
    effect(move || {
        if id.get().is_none() {
            app.boot.set(Boot::Install { notice: None });
            route::scroll_to_top();
            request_animation_frame(focus_main);
        }
    });
    move || {
        let Some(id) = id.get() else {
            return ().into_any();
        };
        let visit = session.get();
        set_title("Shared entry");
        let loaded = local_resource(async move {
            // Another tab may have started or finished a download since this visit began.
            // A late check must not replace the installer the reader just opened.
            let boot = boot_check().await;
            if session.is_disposed() || current.with_untracked(destination).as_ref() != Some(&id) {
                return Ok(None);
            }
            if !matches!(boot, Boot::Visitor) {
                if !review.get_untracked() {
                    app.boot.set(boot);
                }
                return Ok(None);
            }
            let data = visit.get(Visit::load()).await?;
            let entry = data.entry(&id).await?;
            Ok::<_, String>(entry.map(|entry| (data, entry)))
        });
        (move || {
            if review.get() {
                return view! { <super::installer::InstallerScreen notice=None review /> }.into_any();
            }
            view! {
                <div class="app app-install visitor">
                    <header class="app-header">
                        <span class="brand">
                            <span class="brand-mark" aria-hidden="true"></span>
                            <span class="sr-only">"Cast Iron"</span>
                        </span>
                        <button type="button" class="text-btn" on:click=move |_| {
                            review.set(true);
                            route::scroll_to_top();
                            request_animation_frame(focus_main);
                        }>{label("Download for offline use", "Für die Offline-Nutzung herunterladen")}</button>
                    </header>
                    <main id="main" tabindex="-1">
                        <article class="entry">
                            {move || loaded.with(|state| match state {
                                None => view! { <p class="status" role="status">{label("Opening entry…", "Eintrag wird geöffnet…")}</p> }.into_fresh(),
                                Some(Err(error)) => view! {
                                    <h1>{label("Couldn’t open this entry", "Der Eintrag konnte nicht geöffnet werden")}</h1>
                                    <p class="error" role="alert">{label("Check your connection and try again.", "Prüfe deine Verbindung und versuche es erneut.")}</p>
                                    <button class="btn" type="button" on:click=move |_| session.set(Shared::default())>{label("Retry", "Erneut versuchen")}</button>
                                    {recovery_details(error.clone())}
                                }.into_fresh(),
                                Some(Ok(None)) => view! {
                                    <h1>{label("Entry unavailable", "Eintrag nicht verfügbar")}</h1>
                                    <p class="error" role="alert">{label("This link doesn’t match an entry in the current library.", "Dieser Link verweist auf keinen Eintrag in der aktuellen Bibliothek.")}</p>
                                }.into_fresh(),
                                Some(Ok(Some((data, entry)))) => article(data, entry),
                            })}
                        </article>
                    </main>
                    <footer class="app-footer">
                        <p>{label("Cast Iron is an unofficial fan project. It is not published, endorsed, or approved by Paizo Inc.", "Cast Iron ist ein inoffizielles Fanprojekt. Es wird von Paizo Inc. weder veröffentlicht noch unterstützt oder genehmigt.")}</p>
                    </footer>
                </div>
            }.into_fresh()
        }).into_any()
    }
}

fn article(data: &Visit, entry: &RuleEntry) -> AnyView {
    set_title(&entry.title);
    let source = |id: &str| data.catalog.sources.iter().find(|s| s.id == id);
    let citations = sources::rows(&entry.sources, |id| {
        source(id).map(|s| (s.title.clone(), None))
    });
    let copyrights = entry
        .source_ids
        .iter()
        .filter_map(|id| source(id)?.copyright.clone())
        .map(|line| view! { <p class="copyright">{line}</p> })
        .collect_view();
    let route = route::use_route();
    let missing = RwSignal::new(false);
    let layout = (entry.kind == EntryKind::Race).then(|| {
        let listed = race_traits::listed_in(&data.catalog, &entry.body);
        crate::race_sections::lay_out(&entry.body, listed.as_ref())
    });
    let body = layout.as_ref().map_or(&entry.body, |race| &race.body);
    let headings = Shared::new(entry_contents::destinations(body));
    let share = share_entry::control(entry, false, headings.clone());
    effect(move || {
        let anchor = route.with(|r| r.anchor().map(|a| a.into_owned()));
        let key = anchor.map(|a| {
            headings
                .iter()
                .find(|h| h.title == a)
                .map_or(a, |h| h.anchor.clone())
        });
        request_animation_frame(move || {
            if missing.is_disposed() {
                return;
            }
            let found = key.as_deref().is_some_and(|key| {
                document()
                    .get_element_by_id(&rich::heading_dom_id(key))
                    .is_some()
                    && route::scroll_to_anchor_with(key, true)
            });
            missing.set(key.is_some() && !found);
            if !found {
                route::scroll_to_top();
                focus_main();
            }
        });
    });
    view! {
        <header class="entry-head">
            <div class="entry-title-row">
                <h1 data-testid="entry-title" lang="en">{entry.title.clone()}</h1>
                {share}
            </div>
            <p class="muted">{entry.kind.label()}</p>
            <p class="sources-line">{sources::line_text(&citations)}</p>
        </header>
        {move || missing.get().then(|| view! {
            <p class="notice" role="status">{label("The linked heading is missing. Showing the whole entry.", "Die verlinkte Überschrift fehlt. Der ganze Eintrag wird angezeigt.")}</p>
        })}
        <div class="rich">{rich::blocks(body)}</div>
        <footer class="entry-foot">
            {copyrights}
            <p class="muted">{entry::licence_line(&entry.license_refs)}</p>
            {legal::visitor_notices(Shared::from_rc(data.legal.clone()))}
        </footer>
    }.into_fresh()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_plain_rule_links_can_skip_library_setup() {
        let wizard = "#/entry/ref/class/wizard";
        assert_eq!(
            destination(&Route::parse(&format!("{wizard}?a=arcane-bond"))),
            Some(EntryId::parse("ref/class/wizard").unwrap())
        );
        for extra in [
            "?book=core-rulebook",
            "?s=archetypes",
            "?keep=arcane-bond",
            "?pick=abc",
        ] {
            assert_eq!(
                destination(&Route::parse(&format!("{wizard}{extra}"))),
                None,
                "{extra}"
            );
        }
        assert_eq!(destination(&Route::parse("#/search?q=fireball")), None);
    }
}
