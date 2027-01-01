//! One transient, offline rule preview for the entry body.

use super::sources::{SourceRow, citation_text};
use super::util::{kind_and_book, kind_name};
use super::{stat_note, translated};
use crate::library::{Library, Resolution};
use crate::route::Route;
#[cfg(not(feature = "single-file"))]
use crate::rules_language::RulesLanguage;
use crate::spell_row;
use cast_iron_schema::headings::plain_text;
use cast_iron_schema::stat_terms::first_sentence;
use cast_iron_schema::{Block, EntryId, EntryKind, Inline, ParagraphStyle, RuleEntry};
use leptos::prelude::*;
use leptos::task::spawn_local;
use send_wrapper::SendWrapper;
use std::time::Duration;
use wasm_bindgen::{JsCast, closure::Closure};
use web_sys::{Element, Event, EventTarget, HtmlElement, KeyboardEvent, PointerEvent};

const GAP: f64 = 8.0;
const NOTE_ID: &str = "rule-link-preview";
const HOVER_DELAY: Duration = Duration::from_millis(350);
const LEAVE_DELAY: Duration = Duration::from_millis(180);

struct Note {
    id: EntryId,
    /// A canonical section key, or the opening span when there is no key.
    section: Option<String>,
    stat: bool,
    title: String,
    credit: String,
    excerpt: String,
    open: Option<String>,
}

impl Note {
    fn stat(library: &Library, id: &EntryId, open: Option<String>) -> Option<Self> {
        let (title, place, excerpt) = stat_note::ready(library, id)?;
        let kind = if id.as_str().starts_with("ref/umr/") {
            "Monster rule"
        } else {
            kind_name(library.stub(id)?.kind)
        };
        Some(Self {
            id: id.clone(),
            section: None,
            stat: true,
            title,
            credit: kind_and_book(kind, (!place.is_empty()).then_some(&place)),
            excerpt,
            open,
        })
    }

    async fn read(library: Library, id: &EntryId, translated: bool) -> Option<Self> {
        let entry = library.entry(id).await.ok()?;
        let line = if spell_row::is_spell(entry.kind.slug(), id.as_str()) {
            library
                .spell_lists()
                .await
                .ok()
                .flatten()
                .and_then(|lists| spell_row::line(&lists, id.as_str()).map(spell_row::punctuated))
        } else {
            None
        };
        let excerpt = match line.or_else(|| opening_sentence(&entry)) {
            Some(excerpt) => excerpt,
            None if translated => String::new(),
            None => return None,
        };
        let section = opening_block(&entry).and_then(|opening| {
            let start = entry
                .body
                .iter()
                .position(|block| std::ptr::eq(block, opening))?;
            let heading = entry.body[..start]
                .iter()
                .rev()
                .find(|block| matches!(block, Block::Heading { .. }))?;
            cast_iron_schema::headings::keyed_headings(&entry.body)
                .into_iter()
                .find_map(|(block, key)| {
                    if std::ptr::eq(block, heading) {
                        key
                    } else {
                        None
                    }
                })
        });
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
            id: id.clone(),
            section,
            stat: false,
            title: entry.title,
            credit: kind_and_book(kind_name(entry.kind), source.as_deref()),
            excerpt,
            open: None,
        })
    }
}

/// The paragraph a preview reads. A rule's is its first block. A deity and a template open with
/// labelled rows (`**Template:** acquired`), so theirs is the first paragraph without a label: for
/// a deity, the one under `Description` when it has that heading.
fn opening_block(entry: &RuleEntry) -> Option<&Block> {
    let unlabelled = |block: &&Block| {
        matches!(block, Block::Paragraph { style: ParagraphStyle::Normal, content }
            if !matches!(content.first(), Some(Inline::Strong { .. })))
    };
    match entry.kind {
        // Spell entries start with statistics and sometimes a flavour quote.
        EntryKind::Spell => entry.body.iter().find(unlabelled),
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
    first_sentence(&plain_text(content))
}

#[derive(Default)]
struct State {
    serial: u32,
    active: Option<Trigger>,
    timer: Option<TimeoutHandle>,
    // A real finger went down here. Keyboard and assistive clicks need no second press.
    finger: Option<Element>,
}

struct Trigger {
    link: Element,
    focused: bool,
    positioning_focus: bool,
    touch: bool,
}

#[derive(Clone, Copy)]
struct Preview {
    state: StoredValue<State, LocalStorage>,
    note: NodeRef<leptos::html::Span>,
    content: RwSignal<Option<Note>>,
    #[cfg(not(feature = "single-file"))]
    language: Option<RulesLanguage>,
}

impl State {
    fn clear_timer(&mut self) {
        if let Some(timer) = self.timer.take() {
            timer.clear();
        }
    }

    fn reset(&mut self) {
        self.clear_timer();
        self.finger = None;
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
            let _ = HtmlElement::style(&note).remove_property("max-height");
        }
        self.content.set(None);
    }

    fn escape(self) {
        // Return only focus that would otherwise disappear with Open. While the
        // note is still visible, focusin recognises its trigger and won't reopen it.
        if document()
            .active_element()
            .is_some_and(|el| el.id() == "open-stat-rule")
            && let Some(link) = self.state.with_value(|state| {
                let trigger = state.active.as_ref()?;
                trigger.touch.then(|| trigger.link.clone())
            })
            && link.is_connected()
        {
            let options = web_sys::FocusOptions::new();
            options.set_prevent_scroll(true);
            let _ = link
                .unchecked_ref::<HtmlElement>()
                .focus_with_options(&options);
        }
        self.dismiss();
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
        let stat = is_stat(&link);
        let Some(id) = rule_target(&link, library, stat) else {
            return;
        };
        self.dismiss();
        let Some(serial) = self.state.try_update_value(|state| {
            state.active = Some(Trigger {
                link,
                focused,
                positioning_focus: focused,
                touch: false,
            });
            state.serial
        }) else {
            return;
        };
        let library = library.clone();
        #[cfg(not(feature = "single-file"))]
        let has_translation = self
            .language
            .and_then(RulesLanguage::active)
            .is_some_and(|pack| pack.overlay(&id).is_some());
        #[cfg(feature = "single-file")]
        let has_translation = false;
        let read = move || {
            spawn_local(async move {
                if self.link_at(serial).is_none() {
                    return;
                }
                let note = if stat {
                    Note::stat(&library, &id, None)
                } else {
                    Note::read(library, &id, has_translation).await
                };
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
        if self
            .state
            .with_value(|state| state.active.as_ref().is_some_and(|t| t.touch))
        {
            let _ = note.set_attribute("data-side", "touch");
            stat_note::place_at(&note, &link, true);
            let _ = link.set_attribute("aria-describedby", NOTE_ID);
            super::filter_menu::focus_without_scroll("open-stat-rule");
        } else if position(&link, &note) {
            let _ = link.set_attribute("aria-describedby", NOTE_ID);
        } else {
            self.dismiss();
        }
    }

    fn down(self, event: &PointerEvent) {
        let target = element(event.target());
        if inside_note(target.as_ref()) {
            return;
        }
        let finger = target
            .filter(|_| event.pointer_type() == "touch")
            .and_then(|el| el.closest(STAT_LINK).ok().flatten());
        let same = self.state.with_value(|state| {
            state
                .active
                .as_ref()
                .is_some_and(|t| t.touch && Some(&t.link) == finger.as_ref())
        });
        if !same {
            self.dismiss();
            self.state.update_value(|state| state.finger = finger);
        }
    }

    // Only cancel the default action of the first, completed tap with a ready text.
    // No pointer event is cancelled, so long press still belongs to the browser.
    fn click(self, event: web_sys::MouseEvent, library: &Library) {
        let Some(link) = self.state.try_update_value(|s| s.finger.take()).flatten() else {
            return;
        };
        if event.detail() == 0
            || event.button() != 0
            || event.ctrl_key()
            || event.meta_key()
            || event.alt_key()
            || event.shift_key()
            || !is_within(&link, element(event.target()).as_ref())
        {
            return;
        }
        let Some(id) = rule_target(&link, library, true) else {
            return;
        };
        let Some(note) = Note::stat(library, &id, link.get_attribute("href")) else {
            return;
        };
        event.prevent_default();
        let serial = self.state.try_update_value(|state| {
            state.active = Some(Trigger {
                link,
                focused: false,
                positioning_focus: false,
                touch: true,
            });
            state.serial
        });
        if let Some(serial) = serial {
            self.content.set(Some(note));
            request_animation_frame(move || self.place(serial));
        }
    }

    fn pointer_over(self, event: PointerEvent, library: &Library) {
        if event.pointer_type() != "mouse" {
            return;
        }
        if let Some(link) = preview_link(element(event.target()))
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
            "pointercancel",
            "contextmenu",
            "scroll",
            "resize",
            "hashchange",
            "blur",
        ];
        let listener =
            Closure::<dyn FnMut(Event)>::new(move |event: Event| match event.type_().as_str() {
                "keydown" if event.unchecked_ref::<KeyboardEvent>().key() == "Escape" => {
                    self.escape()
                }
                "pointerdown" => self.down(event.unchecked_ref()),
                "contextmenu" | "pointercancel" => self.state.update_value(|s| s.finger = None),
                "scroll" if !inside_note(element(event.target()).as_ref()) => {
                    self.state.update_value(|s| s.finger = None);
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

const STAT_LINK: &str = ".creature-stats .stat-block dd a.xref";

fn is_stat(link: &Element) -> bool {
    link.matches(STAT_LINK).unwrap_or(false)
}

fn preview_link(target: Option<Element>) -> Option<Element> {
    let link = target?.closest("a.xref").ok()??;
    (is_stat(&link) || link.matches("p[data-rule-prose] a.xref").unwrap_or(false)).then_some(link)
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

fn rule_target(link: &Element, library: &Library, stat: bool) -> Option<EntryId> {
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
    if stat {
        return Some(id);
    }
    if !matches!(
        library.stub(&id)?.kind,
        EntryKind::Rule | EntryKind::Deity | EntryKind::Template | EntryKind::Spell
    ) {
        return None;
    }
    let paragraph = link.closest("p").ok().flatten()?.text_content()?;
    (paragraph.trim() != link.text_content()?.trim()).then_some(id)
}

/// The band of the view that no bar of the app covers, less a small gap at both ends.
pub(super) fn visible_band() -> (f64, f64) {
    let document = leptos::prelude::document();
    let viewport_height = document
        .document_element()
        .map_or(0.0, |root| f64::from(root.client_height()));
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
    if let Ok(Some(bar)) = document.query_selector(".page-index-bar") {
        top = top.max(bar.get_bounding_client_rect().bottom() + GAP);
    }
    (top, bottom)
}

fn position(link: &Element, note: &HtmlElement) -> bool {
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
    let (top, bottom) = visible_band();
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

fn preview_excerpt(note: &Note) -> AnyView {
    let reading = translated::Reading::new(note.id.clone());
    let english = note.excerpt.clone();
    let section = note.section.clone();
    let stat = note.stat;
    view! {
        <span id="preview-text">{move || {
            let locale_and_text = reading.as_ref().and_then(|reading| reading.content(|content, locale| {
                if stat { return None; }
                let body = translated::body(content, section.as_deref())?;
                let text = body.iter().find_map(|block| match block {
                    cast_iron_schema::language_pack::BodyBlock::Paragraph { content } => {
                        first_sentence(&plain_text(&translated::inlines(content)))
                    }
                    _ => None,
                })?;
                Some((locale.to_owned(), text))
            }));
            match locale_and_text {
                Some((locale, text)) => view! { <span lang=locale>{text}</span> }.into_any(),
                None => {
                    let fallback = !stat && reading.as_ref().is_some_and(translated::Reading::uses_pack);
                    view! {
                        <span lang="en">{english.clone()}</span>
                        {fallback.then(|| translated::fallback("English fallback"))}
                    }.into_any()
                }
            }
        }}</span>
    }.into_any()
}

pub(super) fn prose(content: AnyView, companion_sheet: bool, creature: bool) -> AnyView {
    let Some(library) = use_context::<Library>() else {
        return view! { <div class="rich" class:companion-sheet=companion_sheet>{content}</div> }
            .into_any();
    };
    let preview = Preview {
        state: StoredValue::new_local(State::default()),
        note: NodeRef::new(),
        content: RwSignal::new(None),
        #[cfg(not(feature = "single-file"))]
        language: use_context::<RulesLanguage>(),
    };
    preview.global_events();
    // Keep the floating note outside the rules body so its final Notes group stays last.
    let hover_library = library.clone();
    let tap_library = library.clone();
    view! {
        <div class="rich" class:companion-sheet=companion_sheet
            class:creature-stats=creature
            on:click=move |event| preview.click(event, &tap_library)
            on:pointerover=move |event| preview.pointer_over(event, &hover_library)
            on:pointerout=move |event| preview.pointer_out(event)
            on:focusin=move |event: web_sys::FocusEvent| {
                if let Some(link) = preview_link(element(event.target()))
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
        <span id=NOTE_ID class="link-preview" node_ref=preview.note
            role=move || preview.content.with(|note| if note.as_ref().is_some_and(|n| n.open.is_some()) {"group"} else {"tooltip"})
            on:pointerover=move |event: PointerEvent| {
                if event.pointer_type() == "mouse" {
                    preview.state.update_value(State::clear_timer);
                }
            }
            on:pointerout=move |event| preview.pointer_out(event)
            hidden=move || preview.content.with(Option::is_none)
        >
            {move || preview.content.with(|content| content.as_ref().map(|note| view! {
                {
                    let reading = translated::Reading::new(note.id.clone());
                    let status = reading.clone();
                    view! {
                        <strong>{translated::name(reading, note.title.clone())}</strong>
                        {move || status.as_ref().is_some_and(translated::Reading::provisional)
                            .then(translated::provisional_label)}
                    }
                }
                <small>{note.credit.clone()}</small>
                {preview_excerpt(note)}
                {note.open.clone().map(|href| view! {
                    <a id="open-stat-rule" aria-describedby="preview-text" href=href>{format!("Open {}", note.title)}</a>
                })}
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
