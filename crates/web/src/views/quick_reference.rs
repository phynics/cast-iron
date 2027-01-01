//! Quick reference (`#/quick/reference/<group>/<rule>`): names in four groups. A name opens the
//! text of its rule below it, which the page reads from the installed library
//! (docs/decisions/2026-12-24-quick-reference-shows-the-text-of-a-rule.md).

use crate::library::{Library, LibraryError, use_library};
use crate::quick_reference::{GROUPS, Place, Rule, excerpt};
use crate::route::{self, Route, use_route};
use crate::views::fresh::IntoFresh;
use crate::views::icons;
use crate::views::rich::RichBody;
use crate::views::spellcasting::plain_click;
use crate::views::tool::{derive, live, memo, on, segments};
use crate::views::tool::{ui, words};
use crate::views::util::{Shared, effect, local_resource, scroll_nearest};
use cast_iron_schema::{EntryId, RuleEntry};
use leptos::prelude::*;
use wasm_bindgen::JsCast;

const LIST: &str = "quick-list";
const PANEL: &str = "quick-panel";

/// Whether the library holds the entry of a rule. A name without one is not shown.
pub(super) fn is_here(library: &Library, rule: &Rule) -> bool {
    rule.entry().is_some_and(|id| library.stub(&id).is_some())
}

pub(super) fn group_heading(english: &'static str) -> Signal<String> {
    let german = match english {
        "Conditions" => "Zustände",
        "Actions" => "Aktionen",
        "Combat modifiers" => "Kampfmodifikatoren",
        "Every session" => "Für jede Spielsitzung",
        _ => english,
    };
    ui(english, german)
}

fn element(id: &str) -> Option<web_sys::Element> {
    web_sys::window()?.document()?.get_element_by_id(id)
}

fn top_of(id: &str) -> Option<f64> {
    Some(element(id)?.get_bounding_client_rect().top())
}

/// Runs `then` when the page of this turn is drawn, before the reader sees it.
fn when_drawn(then: impl FnOnce() + 'static) {
    request_animation_frame(then);
}

#[component]
pub fn QuickReference() -> impl IntoView {
    crate::views::tool::title("Quick reference", "Kurzübersicht");
    let library = use_library();
    let route = use_route();
    // The place stays while the reader leaves for another page.
    let place = Memo::new(move |last: Option<&Place>| match route.get() {
        Route::QuickReference(place) => place,
        _ => last.copied().unwrap_or_default(),
    });
    let group = memo(move || place.get().group);
    let choose = on(|group| {
        go(Place::of_group(group));
        when_drawn(|| {
            // The names of the other group start at the top of the list.
            let past = |list: &web_sys::Element| {
                let bar = element("quick-bar").map(|bar| bar.get_bounding_client_rect().bottom());
                bar.is_some_and(|bar| list.get_bounding_client_rect().top() < bar)
            };
            if let Some(list) = element(LIST).filter(past) {
                list.scroll_into_view();
            }
        });
    });
    let headings: Vec<_> = GROUPS
        .iter()
        .map(|group| group_heading(group.heading))
        .collect();
    view! {
        <div class="wide tool-page quick-page">
            <div class="quick-top">
                <div class="tool-head">
                    {crate::views::tool::breadcrumb()}
                    <h1>{words(ui("Quick reference", "Kurzübersicht"))}</h1>
                </div>
                <div id="quick-bar" class="quick-bar">
                    {segments(ui("Group", "Gruppe"), &headings, derive(move || group.get()), choose)}
                </div>
            </div>
            {live(move || names(&library, group.get(), place))}
        </div>
    }
    .into_fresh()
}

/// The names of a group.
fn names(library: &Library, group: usize, place: Memo<Place>) -> AnyView {
    let rules = GROUPS.get(group).map_or(&[][..], |group| group.rules);
    let names: Vec<_> = rules
        .iter()
        .enumerate()
        .filter(|(_, rule)| is_here(library, rule))
        .map(|(index, rule)| name(library.clone(), rule, group, index, place))
        .collect();
    if names.is_empty() {
        return view! { <p id=LIST class="muted">{words(ui("Your library has none of these rules.", "Deine Bibliothek enthält keine dieser Regeln."))}</p> }
            .into_any();
    }
    view! { <div id=LIST class="quick-list">{names}</div> }.into_any()
}

/// One name, and its text while it is open. The text follows the name in the page, so it is next
/// for the keyboard and for a screen reader.
fn name(
    library: Library,
    rule: &'static Rule,
    group: usize,
    index: usize,
    place: Memo<Place>,
) -> AnyView {
    let id = rule.dom_id();
    let is_open = memo(move || {
        let place = place.get();
        place.group == group && place.open == Some(index)
    });
    let button = id.clone();
    let press = move |_| {
        let top = top_of(&button);
        go(Place {
            group,
            open: (!is_open.get_untracked()).then_some(index),
            all: false,
        });
        // The text that closes above the name must not move it from under the finger.
        let button = button.clone();
        when_drawn(move || {
            if let Some((before, now)) = top.zip(top_of(&button))
                && (now - before).abs() > 1.0
            {
                route::scroll_to_offset(route::scrolled_to() + now - before);
            }
        });
    };
    view! {
        <button type="button" class="quick-name" id=id aria-expanded=move || is_open.get().to_string() on:click=press>
            <span>{rule.label}</span>
            {icons::chevron_down("quick-chevron")}
        </button>
        {live(move || {
            if is_open.get() {
                panel(&library, rule, place)
            } else {
                ().into_any()
            }
        })}
    }
    .into_any()
}

/// Shows `place` on this history entry, so Back leaves the page in one step.
fn go(place: Place) {
    route::replace(&Route::QuickReference(place));
}

fn panel(library: &Library, rule: &'static Rule, place: Memo<Place>) -> AnyView {
    let Some(id) = rule.entry() else {
        return ().into_any();
    };
    let entry = {
        let (library, id) = (library.clone(), id.clone());
        local_resource(async move { library.entry(&id).await.map(Shared::new) })
    };
    let mut waits = true;
    effect(move || {
        if entry.with(Option::is_some) && waits {
            waits = false;
            // After the frame that opens a new page at its start.
            when_drawn(|| when_drawn(show_panel));
        }
    });
    let all = memo(move || place.get().all);
    let off = (!library.is_entry_active(&id)).then(|| super::entry::off_notice(library, &id));
    let page = Route::Entry {
        id: id.clone(),
        anchor: rule.anchor.map(str::to_string),
        book: None,
        chain: None,
        section: None,
        arch: Default::default(),
    };
    let own = id.clone();
    let text = live(move || {
        entry.with(|entry| match entry {
            None => view! { <p class="quick-wait muted" role="status">{words(ui("Loading…", "Wird geladen …"))}</p> }.into_any(),
            Some(entry) => text(entry.as_ref(), rule, &id, all.get(), place),
        })
    });
    view! {
        <div class="quick-panel" id=PANEL role="group" aria-label=rule.label tabindex="-1"
            on:click=move |event| stay_here(&event, &own)>
            // The name again, for a text that is longer than the view. It lies behind the row of
            // the name until that row has gone under the bar.
            <div class="quick-again" aria-hidden="true">{rule.label}</div>
            {off}
            {text}
            <p class="quick-page-link"><a href=page.href()>{words(ui("Open the page", "Seite öffnen"))}</a></p>
        </div>
    }
    .into_any()
}

/// Brings the whole text into view when it has the room, and its start when it has not. Back and
/// Forward return to where the reader was instead.
fn show_panel() {
    if !route::restores_offset()
        && let Some(panel) = element(PANEL)
    {
        scroll_nearest(&panel);
    }
}

fn text(
    entry: Result<&Shared<RuleEntry>, &LibraryError>,
    rule: &'static Rule,
    id: &EntryId,
    all: bool,
    place: Memo<Place>,
) -> AnyView {
    let entry = match entry {
        Ok(entry) => entry,
        Err(error) => {
            // It takes the place of `Loading…`, so it says itself.
            return view! {
                <p class="notice" role="alert">{error.reader_message()}</p>
                {(!matches!(error, LibraryError::UnknownEntry(_))).then(super::util::verify_link)}
            }
            .into_any();
        }
    };
    let Some((body, more)) = excerpt(&entry.body, rule.part, all) else {
        return view! { <p class="muted">{words(ui("The text of this rule is on its page.", "Der Regeltext steht auf der zugehörigen Seite."))}</p> }.into_any();
    };
    let more = more.then(|| {
        let press = move |_| {
            go(Place {
                all: true,
                ..place.get_untracked()
            });
            // The button is gone. The keyboard goes on from the start of the text.
            when_drawn(|| {
                if let Some(panel) =
                    element(PANEL).and_then(|panel| panel.dyn_into::<web_sys::HtmlElement>().ok())
                {
                    let options = web_sys::FocusOptions::new();
                    options.set_prevent_scroll(true);
                    let _ = panel.focus_with_options(&options);
                }
            });
        };
        view! { <button type="button" class="text-btn quick-more" on:click=press>{words(ui("More", "Mehr"))}</button> }
    });
    view! {
        <RichBody body anchor=None entry=id.clone() book=None />
        {more}
    }
    .into_any()
}

/// A mark in the text and the note that it cites are both here, so the link between them stays on
/// this page. Every other link goes to its page.
fn stay_here(event: &web_sys::MouseEvent, own: &EntryId) {
    let link = event
        .target()
        .and_then(|target| target.dyn_into::<web_sys::Element>().ok())
        .and_then(|target| target.closest("a[href]").ok().flatten())
        .and_then(|link| link.get_attribute("href"));
    if let Some(link) = link
        && plain_click(event)
        && let Route::Entry {
            id,
            anchor: Some(anchor),
            ..
        } = Route::parse(&link)
        && id == *own
        && let Some(target) = element(&format!("h-{anchor}")).or_else(|| element(&anchor))
        && target.closest(".rich").ok().flatten().is_some()
    {
        event.prevent_default();
        route::scroll_to_anchor(&anchor);
    }
}
