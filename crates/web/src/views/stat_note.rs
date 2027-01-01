//! The note on a line of a creature's stat block (#1155): the label is a button, and the note has
//! the short text of every term of the line.
//!
//! The note is a native popover right after its button. The browser opens and closes it (a second
//! press, a press elsewhere, Escape), leaves the focus alone, says the state to a screen reader and
//! takes the note next in the tab order. This module fills and places it.

use crate::library::{Library, use_library};
use crate::route::{self, Route};
use crate::views::link_preview::visible_band;
use crate::views::sources::{SourceRow, citation_text};
use cast_iron_schema::headings::{RESERVED_ANCHOR_KEYS, keyed_headings, slugify};
use cast_iron_schema::stat_terms::{StatTerm, own_name, own_text};
use cast_iron_schema::{Block, EntryId, RuleEntry};
use leptos::leptos_dom::helpers::WindowListenerHandle;
use leptos::prelude::*;
use std::cell::Cell;
use std::rc::Rc;
use web_sys::{Event, HtmlElement};

const GAP: f64 = 8.0;
/// The note is at most this high, in pixels at the normal text size: the page stays in view.
const MAX_HEIGHT: f64 = 480.0;

thread_local! {
    /// The reader followed a link of a note down the page.
    static JUMPS: Cell<bool> = const { Cell::new(false) };
}

/// Whether the jump that arrives now comes from a note. The focus then moves to the ability.
pub fn takes_jump() -> bool {
    JUMPS.take()
}

#[derive(Clone)]
pub enum Term {
    Entry(EntryId),
    /// An ability of the creature itself, further down the page.
    Own {
        name: String,
        text: Option<String>,
        anchor: String,
    },
}

/// A line that has a note.
#[derive(Clone)]
pub struct Line {
    pub block: usize,
    pub label: String,
    pub(super) terms: Rc<Vec<Term>>,
}

/// The lines of an entry that have a note, and the paragraphs that need an address because a note
/// leads to them. A term whose books are all off is left out, as a list leaves out its row.
pub fn lines(library: &Library, entry: &RuleEntry) -> (Vec<Line>, Vec<(usize, String)>) {
    let mut named: Vec<(usize, String)> = Vec::new();
    if entry.stat_terms.is_empty() {
        return (Vec::new(), named);
    }
    // A saved link can target a paragraph even when the browser cannot show its note.
    let notes = supports_notes();
    let headings = keyed_headings(&entry.body);
    let mut anchor_of = |at: usize, name: &str| {
        if let Some((_, key)) = named.iter().find(|(own, _)| *own == at) {
            return Some(key.clone());
        }
        let block = entry.body.get(at)?;
        if matches!(block, Block::Heading { .. }) {
            return headings
                .iter()
                .find(|(heading, _)| std::ptr::eq(*heading, block))
                .and_then(|(_, key)| key.clone());
        }
        let base = slugify(name);
        let mut key = base.clone();
        let mut number = 2;
        while RESERVED_ANCHOR_KEYS.contains(&key.as_str())
            || headings
                .iter()
                .any(|(_, used)| used.as_deref() == Some(&key))
            || named.iter().any(|(_, used)| *used == key)
        {
            key = format!("{base}-{number}");
            number += 1;
        }
        named.push((at, key.clone()));
        Some(key)
    };
    let mut lines = Vec::new();
    for line in &entry.stat_terms {
        let mut terms = Vec::new();
        for term in &line.2 {
            match term {
                StatTerm::Entry(id) if library.is_entry_active(id) => {
                    terms.push(Term::Entry(id.clone()));
                }
                StatTerm::Entry(_) => {}
                StatTerm::Own(at) => {
                    let at = *at as usize;
                    if let Some(name) = own_name(&entry.body, at)
                        && let Some(anchor) = anchor_of(at, &name)
                    {
                        let text = own_text(&entry.body, at);
                        terms.push(Term::Own { name, text, anchor });
                    }
                }
            }
        }
        let explains = |term: &Term| !matches!(term, Term::Own { text: None, .. });
        if notes && terms.iter().any(explains) {
            lines.push(Line {
                block: line.0 as usize,
                label: line.1.clone(),
                terms: Rc::new(terms),
            });
        }
    }
    (lines, named)
}

fn supports_notes() -> bool {
    document().create_element("button").is_ok_and(|button| {
        button.matches(":popover-open").is_ok()
            && js_sys::Reflect::has(&button, &"popoverTargetElement".into()).unwrap_or(false)
            && js_sys::Reflect::get(&button, &"showPopover".into()).is_ok_and(|v| v.is_function())
    })
}

/// One term, ready to draw.
struct Row {
    name: String,
    place: String,
    text: String,
    target: Route,
    /// Set for an ability of this page.
    anchor: Option<String>,
}

fn entry_row(library: &Library, id: &EntryId) -> Option<Row> {
    let stub = library.stub(id)?;
    let selection = library.selection_revision().get_untracked();
    let revisions = library.ready_revisions(selection);
    // The catalog destination is safe immediately. Never show a base feat's text
    // until we know whether the reader's books revise, merge or remove it.
    let texts = library.ready_stat_texts();
    let text_of = |id: &EntryId| {
        let texts = texts.as_ref()?;
        if revisions.is_none() && stub.kind == cast_iron_schema::EntryKind::Feat {
            return None;
        }
        let at = texts.terms.binary_search_by(|row| row.id.cmp(id)).ok()?;
        Some(&texts.terms[at])
    };
    // A revision that is on takes the place of its base, as on the page of the entry. A removed or
    // merged feat keeps its name and has no text.
    let revision = revisions
        .as_ref()
        .and_then(|state| state.as_ref())
        .and_then(|revisions| revisions.view().in_force(id));
    let (shown, stub) = match revision {
        Some(active) if active.is_revised() => (
            text_of(&active.revision),
            library.stub(&active.revision).unwrap_or(stub),
        ),
        Some(_) => (None, stub),
        None => (text_of(id), stub),
    };
    let place = library.row_book(stub).and_then(|book| {
        let page = shown
            .and_then(|row| row.pages.iter().find(|(source, _)| source == book))
            .map(|(_, page)| page.clone());
        Some(citation_text(&SourceRow {
            title: library.source(book)?.title.clone(),
            page,
            href: None,
        }))
    });
    Some(Row {
        name: shown
            .map(|row| row.name.clone())
            .filter(|name| !name.is_empty())
            .unwrap_or_else(|| stub.title.clone()),
        place: place.unwrap_or_default(),
        text: shown.map(|row| row.text.clone()).unwrap_or_default(),
        target: Route::entry(id.clone()),
        anchor: None,
    })
}

/// The same citation, book selection and revision as the dotted label. A title alone
/// is not a preview. Monster rules need no revision graph.
pub(super) fn ready(library: &Library, id: &EntryId) -> Option<(String, String, String)> {
    if !library.is_entry_active(id) {
        return None;
    }
    let row = entry_row(library, id)?;
    (!row.text.is_empty()).then_some((row.name, row.place, row.text))
}

fn rows(library: &Library, terms: &[Term], page: &Route) -> Vec<Row> {
    library.track_stat_details();
    terms
        .iter()
        .filter_map(|term| match term {
            Term::Entry(id) => entry_row(library, id),
            Term::Own { name, text, anchor } => {
                let mut target = page.clone();
                if let Route::Entry { anchor: at, .. } = &mut target {
                    *at = Some(anchor.clone());
                }
                Some(Row {
                    name: name.clone(),
                    place: "Below".to_string(),
                    text: text.clone().unwrap_or_default(),
                    target,
                    anchor: Some(anchor.clone()),
                })
            }
        })
        .collect()
}

/// The label of `line` with its note, for the inside of a `dt`.
pub fn label(line: Line, id: String, button_label: AnyView) -> AnyView {
    let library = use_library();
    let current = route::use_route();
    let note = NodeRef::<leptos::html::Div>::new();
    let open = RwSignal::new(false);
    let Line { label, terms, .. } = line;
    let terms = super::util::Shared::from_rc(terms);
    // They listen while the note is open.
    let listeners = StoredValue::new(Vec::<WindowListenerHandle>::new());
    let ignore = move || {
        let _ = listeners.try_update_value(|held| {
            for handle in held.drain(..) {
                handle.remove();
            }
        });
    };
    on_cleanup(ignore);
    let toggled = move |_: Event| {
        ignore();
        let Some(note) = note.get_untracked() else {
            return;
        };
        let opened = is_open(&note);
        open.set(opened);
        if !opened {
            let _ = note.remove_attribute("data-placed");
            return;
        }
        let scrolled = note.clone();
        listeners.set_value(vec![
            window_event_listener(leptos::ev::scroll, move |_| cut_at_bars(&scrolled)),
            window_event_listener(leptos::ev::resize, move |_| place(&note)),
        ]);
    };
    let shown = move || {
        if !open.get() {
            return Vec::new();
        }
        // Only the open label subscribes to the creature's preload. The same terms in
        // the same order let Leptos update each row in place, keeping its link focused.
        request_animation_frame(move || {
            if let Some(note) = note.try_get_untracked().flatten()
                && is_open(&note)
            {
                place(&note);
                if let Some(link) = document().active_element()
                    && note.contains(Some(&link))
                {
                    super::util::scroll_nearest(&link);
                }
            }
        });
        rows(&library, &terms, &current.get_untracked())
            .into_iter()
            .map(|row| {
                let Row {
                    name,
                    place,
                    text,
                    target,
                    anchor,
                } = row;
                let href = target.href();
                let follow = move |event: web_sys::MouseEvent| {
                    if event.button() != 0
                        || event.ctrl_key()
                        || event.meta_key()
                        || event.shift_key()
                        || event.alt_key()
                    {
                        return;
                    }
                    if let Some(note) = note.get_untracked() {
                        let _ = note.hide_popover();
                    }
                    let Some(anchor) = &anchor else {
                        return;
                    };
                    if current.get_untracked() == target {
                        event.prevent_default();
                        route::scroll_to_anchor_with(anchor, true);
                    } else {
                        JUMPS.set(true);
                    }
                };
                view! {
                    <li>
                        <a href=href on:click=follow>{name}</a>
                        <small>{place}</small>
                        {(!text.is_empty()).then(|| view! { <p>{text}</p> })}
                    </li>
                }
            })
            .collect_view()
    };
    view! {
        <button type="button" class="term" popovertarget=id.clone()>{button_label}</button>
        <div id=id class="term-note" popover="" role="group" aria-label=label
            node_ref=note on:toggle=toggled>
            <ul role="list">{shown}</ul>
        </div>
    }
    .into_any()
}

fn is_open(note: &HtmlElement) -> bool {
    note.matches(":popover-open").unwrap_or(false)
}

/// Places the note under its line, or above it when there is more room, in the coordinates of the
/// page: it scrolls with the line.
fn place(note: &HtmlElement) {
    if let Some(label) = note.previous_element_sibling() {
        place_at(note, &label, false);
    }
}

/// A label popover scrolls with the page. A touch preview is fixed until the next scroll.
pub(super) fn place_at(note: &HtmlElement, label: &web_sys::Element, fixed: bool) {
    let Some(window) = web_sys::window() else {
        return;
    };
    let Some(root) = document().document_element() else {
        return;
    };
    let (top, bottom) = visible_band();
    let own = label.get_bounding_client_rect();
    // A list of spells can fill the view. The note then stands at the label and not at its line.
    let line = label
        .closest(".stat-row, .stat-cell")
        .ok()
        .flatten()
        .map(|line| line.get_bounding_client_rect())
        .filter(|line| bottom - line.bottom() >= 200.0 || line.top() - top >= 200.0)
        .unwrap_or_else(|| own.clone());
    let style = note.style();
    let set = |name: &str, value: f64| {
        let _ = style.set_property(name, &format!("{value}px"));
    };
    let _ = style.remove_property("max-height");
    let _ = style.remove_property("clip-path");
    let height = note.get_bounding_client_rect().height().min(MAX_HEIGHT);
    let below = bottom - line.bottom() - GAP;
    let above = line.top() - top - GAP;
    let is_below = below >= height || below >= above;
    let height = height.min(if is_below { below } else { above }).max(96.0);
    set("max-height", height);
    let scrolled = |offset: Result<f64, _>| {
        if fixed {
            0.0
        } else {
            offset.unwrap_or_default()
        }
    };
    let y = match is_below {
        true => line.bottom() + GAP,
        false => line.top() - GAP - height,
    };
    set("top", y + scrolled(window.page_y_offset()));
    let widest = f64::from(root.client_width()) - note.get_bounding_client_rect().width() - GAP;
    let x = own.left().min(widest).max(GAP);
    set("left", x + scrolled(window.page_x_offset()));
    let _ = note.set_attribute("data-placed", "");
}

/// A scroll takes the note under the bars of the app, as the page goes under them. The note is
/// above every other layer, so the part under a bar is cut.
fn cut_at_bars(note: &HtmlElement) {
    let (top, bottom) = visible_band();
    let rect = note.get_bounding_client_rect();
    let over = top - GAP - rect.top();
    let under = rect.bottom() - bottom - GAP;
    let style = note.style();
    if over > 0.0 || under > 0.0 {
        // The negative values leave the shadow at the other edges.
        let (over, under) = (over.max(-GAP), under.max(-GAP));
        let _ = style.set_property("clip-path", &format!("inset({over}px -1rem {under}px)"));
    } else {
        let _ = style.remove_property("clip-path");
    }
}
