//! One transient, offline rule preview for the entry body.

use super::sources::{SourceRow, citation_text};
use super::util::{kind_and_book, kind_name};
use crate::library::{Library, Resolution};
use crate::route::Route;
use cast_iron_schema::headings::plain_text;
use cast_iron_schema::{Block, EntryId, EntryKind, Inline, ParagraphStyle, RuleEntry};
use leptos::prelude::*;
use leptos::task::spawn_local;
use send_wrapper::SendWrapper;
use std::time::Duration;
use wasm_bindgen::{JsCast, closure::Closure};
use web_sys::{Element, Event, EventTarget, HtmlElement, KeyboardEvent, PointerEvent};

const NOTE_ID: &str = "rule-link-preview";
const HOVER_DELAY: Duration = Duration::from_millis(350);
const LEAVE_DELAY: Duration = Duration::from_millis(180);
const EXCERPT_LIMIT: usize = 200;

struct Note {
    title: String,
    credit: String,
    excerpt: String,
}

impl Note {
    async fn read(library: Library, id: &EntryId) -> Option<Self> {
        let entry = library.entry(id).await.ok()?;
        let excerpt = opening_sentence(&entry)?;
        let source = match entry.source_ids.first() {
            Some(publication) => {
                let title = library.source(publication)?.title.clone();
                let page = entry
                    .sources
                    .iter()
                    .find(|citation| citation.publication == *publication)
                    .and_then(|citation| citation.page.clone());
                Some(citation_text(&SourceRow {
                    title,
                    page,
                    href: None,
                }))
            }
            // A topic page is in no book.
            None => None,
        };
        Some(Self {
            title: entry.title,
            credit: kind_and_book(kind_name(entry.kind), source.as_deref()),
            excerpt,
        })
    }
}

/// The paragraph a preview reads. A rule's is its first block. A deity and a template open with
/// labelled rows (`**Acquired:** present`), so theirs is the first paragraph without a label: for
/// a deity, the one under `Description` when it has that heading.
fn opening_block(entry: &RuleEntry) -> Option<&Block> {
    let unlabelled = |block: &&Block| {
        matches!(block, Block::Paragraph { style: ParagraphStyle::Normal, content }
            if !matches!(content.first(), Some(Inline::Strong { .. })))
    };
    match entry.kind {
        EntryKind::Deity | EntryKind::Template => {
            let description = entry
                .body
                .iter()
                .skip_while(|block| {
                    !matches!(block, Block::Heading { content, .. }
                        if plain_text(content) == "Description")
                })
                .find(unlabelled);
            description.or_else(|| entry.body.iter().find(unlabelled))
        }
        _ => entry
            .body
            .iter()
            .find(|block| !matches!(block, Block::Heading { .. })),
    }
}

fn opening_sentence(entry: &RuleEntry) -> Option<String> {
    let block = opening_block(entry)?;
    let Block::Paragraph {
        style: ParagraphStyle::Normal,
        content,
    } = block
    else {
        return None;
    };
    if matches!(content.first(), Some(Inline::Strong { c }) if plain_text(c).trim_end().ends_with(':'))
    {
        return None;
    }
    let body = plain_text(content);
    let mut sentence = String::new();
    let mut length = 0;
    for (index, word) in body.split_whitespace().enumerate() {
        if index == 0 && matches!(word.to_ascii_lowercase().as_str(), "see" | "also" | "refer") {
            return None;
        }
        length += word.chars().count() + usize::from(index > 0);
        if length > EXCERPT_LIMIT {
            return None;
        }
        if index > 0 {
            sentence.push(' ');
        }
        sentence.push_str(word);
        let end = word.trim_end_matches(['"', '”', '’']);
        if end.ends_with("...") || end.ends_with('…') {
            return None;
        }
        if end.ends_with(['.', '!', '?']) && !abbreviation(end) {
            return (index >= 3).then_some(sentence);
        }
    }
    None
}

fn abbreviation(word: &str) -> bool {
    let Some(stem) = word.strip_suffix('.') else {
        return false;
    };
    let stem = stem
        .trim_start_matches(['(', '"', '“'])
        .rsplit('-')
        .next()
        .unwrap_or(stem);
    stem.len() == 1
        || matches!(
            stem,
            "e.g" | "i.e" | "ft" | "in" | "lb" | "lbs" | "p" | "pp" | "vs" | "etc"
        )
}

#[derive(Default)]
struct State {
    serial: u32,
    active: Option<Trigger>,
    timer: Option<TimeoutHandle>,
}

struct Trigger {
    link: Element,
    focused: bool,
    positioning_focus: bool,
}

#[derive(Clone, Copy)]
struct Preview {
    state: StoredValue<State, LocalStorage>,
    note: NodeRef<leptos::html::Span>,
    content: RwSignal<Option<Note>>,
}

impl State {
    fn clear_timer(&mut self) {
        if let Some(timer) = self.timer.take() {
            timer.clear();
        }
    }

    fn reset(&mut self) {
        self.clear_timer();
        self.serial = self.serial.wrapping_add(1);
        if let Some(trigger) = self.active.take()
            && trigger.link.get_attribute("aria-describedby").as_deref() == Some(NOTE_ID)
        {
            let _ = trigger.link.remove_attribute("aria-describedby");
        }
    }
}

impl Preview {
    fn dismiss(self) {
        let was_active = self.state.try_with_value(|state| state.active.is_some());
        if was_active != Some(true) {
            return;
        }
        self.state.update_value(State::reset);
        if let Some(note) = self.note.try_get_untracked().flatten() {
            let _ = note.remove_attribute("data-side");
        }
        self.content.set(None);
    }

    fn trigger(self, link: Element, focused: bool, library: &Library) {
        let showing = focused && self.visible();
        let keep_current = self.state.try_update_value(|state| {
            let Some(trigger) = state.active.as_mut() else {
                return false;
            };
            if showing && trigger.link == link {
                trigger.focused = true;
            } else if focused || (!trigger.focused && trigger.link != link) {
                return false;
            }
            state.clear_timer();
            true
        });
        if keep_current != Some(false) {
            return;
        }
        let Some(id) = rule_target(&link, library) else {
            return;
        };
        self.dismiss();
        let Some(serial) = self.state.try_update_value(|state| {
            state.active = Some(Trigger {
                link,
                focused,
                positioning_focus: focused,
            });
            state.serial
        }) else {
            return;
        };
        let library = library.clone();
        let read = move || {
            spawn_local(async move {
                if self.link_at(serial).is_none() {
                    return;
                }
                let note = Note::read(library, &id).await;
                if self.link_at(serial).is_none() {
                    return;
                }
                if let Some(note) = note {
                    self.content.set(Some(note));
                    request_animation_frame(move || self.place(serial));
                } else {
                    self.dismiss();
                }
            });
        };
        if focused {
            // Tab may scroll the link into view before the next frame. Later scrolls
            // cancel even a slow shard read, just as they dismiss a visible note.
            request_animation_frame(move || {
                self.state.try_update_value(|state| {
                    if state.serial == serial
                        && let Some(trigger) = &mut state.active
                    {
                        trigger.positioning_focus = false;
                    }
                });
            });
            read();
        } else {
            let timer = set_timeout_with_handle(read, HOVER_DELAY);
            self.state.update_value(|state| state.timer = timer.ok());
        }
    }

    /// The serial distinguishes visits to the same link, including a read that outlives Escape.
    fn link_at(self, serial: u32) -> Option<Element> {
        self.state.try_with_value(|state| {
            let trigger = state.active.as_ref()?;
            (state.serial == serial && trigger.link.is_connected()).then(|| trigger.link.clone())
        })?
    }

    fn place(self, serial: u32) {
        let Some(link) = self.link_at(serial) else {
            return;
        };
        let Some(note) = self.note.try_get_untracked().flatten() else {
            return;
        };
        if position(&link, &note) {
            let _ = link.set_attribute("aria-describedby", NOTE_ID);
        } else {
            self.dismiss();
        }
    }

    fn pointer_over(self, event: PointerEvent, library: &Library) {
        if event.pointer_type() != "mouse" {
            return;
        }
        if let Some(link) = prose_link(element(event.target()))
            && !is_within(&link, element(event.related_target()).as_ref())
        {
            self.trigger(link, false, library);
        }
    }

    fn pointer_out(self, event: PointerEvent) {
        if event.pointer_type() != "mouse" {
            return;
        }
        let target = element(event.target());
        let next = element(event.related_target());
        let should_leave = self.state.try_with_value(|state| {
            state.active.as_ref().is_some_and(|trigger| {
                !trigger.focused
                    && (inside_note(target.as_ref()) || is_within(&trigger.link, target.as_ref()))
                    && !inside_note(next.as_ref())
                    && !is_within(&trigger.link, next.as_ref())
            })
        });
        if should_leave != Some(true) {
            return;
        }
        if !self.visible() {
            self.dismiss();
            return;
        }
        self.state.update_value(|state| {
            state.clear_timer();
            state.timer = set_timeout_with_handle(move || self.dismiss(), LEAVE_DELAY).ok();
        });
    }

    fn visible(self) -> bool {
        self.note
            .try_get_untracked()
            .flatten()
            .is_some_and(|note| note.has_attribute("data-side"))
    }

    fn global_events(self) {
        // Capture scroll from the viewport and from any scrollable element.
        let events = [
            "keydown",
            "pointerdown",
            "scroll",
            "resize",
            "hashchange",
            "blur",
        ];
        let listener =
            Closure::<dyn FnMut(Event)>::new(move |event: Event| match event.type_().as_str() {
                "keydown" if event.unchecked_ref::<KeyboardEvent>().key() == "Escape" => {
                    self.dismiss()
                }
                "pointerdown" if !inside_note(element(event.target()).as_ref()) => self.dismiss(),
                "scroll" => {
                    let focusing = self.state.try_with_value(|state| {
                        state
                            .active
                            .as_ref()
                            .is_some_and(|trigger| trigger.positioning_focus)
                    });
                    if focusing != Some(true) || self.visible() {
                        self.dismiss();
                    }
                }
                "resize" | "hashchange" | "blur" => self.dismiss(),
                _ => {}
            });
        let window = SendWrapper::new(leptos::prelude::window());
        for event in events {
            let _ = window.add_event_listener_with_callback_and_bool(
                event,
                listener.as_ref().unchecked_ref(),
                event != "blur",
            );
        }
        let listener = SendWrapper::new(listener);
        on_cleanup(move || {
            for event in events {
                let _ = window.remove_event_listener_with_callback_and_bool(
                    event,
                    listener.as_ref().unchecked_ref(),
                    event != "blur",
                );
            }
            self.state.update_value(State::reset);
        });
    }
}

fn element(target: Option<EventTarget>) -> Option<Element> {
    target?.dyn_into().ok()
}

fn prose_link(target: Option<Element>) -> Option<Element> {
    target?.closest("p[data-rule-prose] a.xref").ok().flatten()
}

fn inside_note(target: Option<&Element>) -> bool {
    target.is_some_and(|target| {
        target
            .closest("#rule-link-preview")
            .ok()
            .flatten()
            .is_some()
    })
}

fn is_within(link: &Element, target: Option<&Element>) -> bool {
    target.is_some_and(|target| link.contains(Some(target)))
}

fn rule_target(link: &Element, library: &Library) -> Option<EntryId> {
    if link.has_attribute("aria-describedby") || link.closest("sup, sub").ok().flatten().is_some() {
        return None;
    }
    let Route::Entry {
        id, anchor: None, ..
    } = Route::parse(&link.get_attribute("href")?)
    else {
        return None;
    };
    let id = match library.resolve(&id) {
        Resolution::Canonical(id) | Resolution::Aliased { canonical: id, .. } => id,
        _ => return None,
    };
    if !matches!(
        library.stub(&id)?.kind,
        EntryKind::Rule | EntryKind::Deity | EntryKind::Template
    ) {
        return None;
    }
    let paragraph = link.closest("p").ok().flatten()?.text_content()?;
    (paragraph.trim() != link.text_content()?.trim()).then_some(id)
}

fn position(link: &Element, note: &HtmlElement) -> bool {
    const GAP: f64 = 8.0;
    // A wrapped link's bounding box includes unrelated prose. Bridging that box
    // would intercept clicks on the intervening text or leave a gap on slow hover.
    if link.get_client_rects().length() != 1 {
        return false;
    }
    let document = leptos::prelude::document();
    let Some(root) = document.document_element() else {
        return false;
    };
    let viewport_width = f64::from(root.client_width());
    let viewport_height = f64::from(root.client_height());
    let mut top = GAP;
    let mut bottom = viewport_height - GAP;
    if let Ok(Some(header)) = document.query_selector(".app-header") {
        // In a short view the masthead can be above the top edge.
        top += header.get_bounding_client_rect().bottom().max(0.0);
        if let Ok(Some(nav)) = header.query_selector("nav") {
            let nav = nav.get_bounding_client_rect();
            if nav.top() > top && nav.bottom() >= viewport_height - 1.0 {
                bottom = nav.top() - GAP;
            }
        }
    }
    if let Ok(Some(switcher)) = document.query_selector(".entry > .section-switcher") {
        top = top.max(switcher.get_bounding_client_rect().bottom() + GAP);
    }
    let link = link.get_bounding_client_rect();
    let note_rect = note.get_bounding_client_rect();
    let right = viewport_width - GAP;
    if link.top() < top - GAP || link.bottom() > bottom + GAP {
        return false;
    }
    let below = link.bottom() + GAP;
    let above = link.top() - GAP - note_rect.height();
    let (y, side) = if below + note_rect.height() <= bottom {
        (below, "below")
    } else if above >= top {
        (above, "above")
    } else {
        return false;
    };
    let max_x = right - note_rect.width();
    if max_x < GAP {
        return false;
    }
    let x = link.left().clamp(GAP, max_x);
    let bridge_left = link.left().max(x);
    let bridge_right = link.right().min(x + note_rect.width());
    if bridge_right <= bridge_left {
        return false;
    }
    let style = note.style();
    for (name, value) in [
        ("left", x),
        ("top", y),
        ("--preview-bridge-left", bridge_left - x),
        ("--preview-bridge-width", bridge_right - bridge_left),
    ] {
        let _ = style.set_property(name, &format!("{value}px"));
    }
    let _ = note.set_attribute("data-side", side);
    true
}

pub(super) fn prose(content: Vec<AnyView>, companion_sheet: bool) -> AnyView {
    let Some(library) = use_context::<Library>() else {
        return view! { <div class="rich" class:companion-sheet=companion_sheet>{content}</div> }
            .into_any();
    };
    let preview = Preview {
        state: StoredValue::new_local(State::default()),
        note: NodeRef::new(),
        content: RwSignal::new(None),
    };
    preview.global_events();
    // Keep the floating note outside the rules body so its final Notes group stays last.
    let hover_library = library.clone();
    view! {
        <div class="rich" class:companion-sheet=companion_sheet
            on:pointerover=move |event| preview.pointer_over(event, &hover_library)
            on:pointerout=move |event| preview.pointer_out(event)
            on:focusin=move |event: web_sys::FocusEvent| {
                if let Some(link) = prose_link(element(event.target()))
                    && link.matches(":focus-visible").unwrap_or(false)
                    // Back returned the focus to the link. The reader has not asked for its text.
                    && !crate::route::holds_offset()
                {
                    preview.trigger(link, true, &library);
                }
            }
            on:focusout=move |event: web_sys::FocusEvent| {
                let target = element(event.target());
                // Removing a focused link can dispatch blur after its view owner has disposed.
                if preview.state.try_with_value(|state| state.active.as_ref()
                    .is_some_and(|trigger| trigger.focused && Some(&trigger.link) == target.as_ref()))
                    == Some(true)
                {
                    preview.dismiss();
                }
            }
        >
            {content}
        </div>
        <span id=NOTE_ID class="link-preview" role="tooltip" node_ref=preview.note
            on:pointerover=move |event: PointerEvent| {
                if event.pointer_type() == "mouse" {
                    preview.state.update_value(State::clear_timer);
                }
            }
            on:pointerout=move |event| preview.pointer_out(event)
            hidden=move || preview.content.with(Option::is_none)
        >
            {move || preview.content.with(|content| content.as_ref().map(|note| view! {
                <strong>{note.title.clone()}</strong>
                <small>{note.credit.clone()}</small>
                <span>{note.excerpt.clone()}</span>
            }))}
        </span>
    }.into_any()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_deity_and_a_template_preview_their_prose_past_the_labelled_rows() {
        let paragraph =
            |parts: serde_json::Value| serde_json::json!({"t": "paragraph", "content": parts});
        let text = |v: &str| serde_json::json!([{"t": "text", "v": v}]);
        let label = |v: &str| serde_json::json!([{"t": "strong", "c": [{"t": "text", "v": v}]}]);
        let heading =
            serde_json::json!({"t": "heading", "level": 2, "content": text("Description")});
        let entry = |kind: &str, body: serde_json::Value| -> RuleEntry {
            serde_json::from_value(serde_json::json!({
                "id": "ref/faith/x", "kind": kind, "title": "X", "source_ids": ["s"],
                "body": body, "fields": {"kind": "none"}, "provenance": [], "license_refs": [],
            }))
            .unwrap()
        };
        let template = entry(
            "template",
            serde_json::json!([
                paragraph(label("Acquired:")),
                paragraph(text("A cursed creature spreads its curse.")),
            ]),
        );
        assert_eq!(
            opening_sentence(&template).as_deref(),
            Some("A cursed creature spreads its curse.")
        );
        let deity = entry(
            "deity",
            serde_json::json!([
                paragraph(label("Sub:")),
                paragraph(text("A boon that a follower gets.")),
                heading,
                paragraph(text("The god of river crossings.")),
            ]),
        );
        assert_eq!(
            opening_sentence(&deity).as_deref(),
            Some("The god of river crossings.")
        );
    }
}
