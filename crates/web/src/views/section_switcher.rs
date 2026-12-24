//! The class page's section switcher: a sticky bar of links under the summary card
//! (#170, part A). `class_sections` says which stops a class has and where they start.
//!
//! It is a row of anchored jumps, not ARIA tabs. Every section stays in the document, so Find in
//! page and a screen reader's heading list reach all of it; a link moves the page to the start
//! of its section and the address records it (`?s=archetypes`), so Back returns to the section
//! before. The current stop, shown with `aria-current`, is the section in view (#918): the last
//! one chosen until the reader scrolls, then the one at the reading line (`scroll_mark`). Scrolling
//! changes the mark and nothing else: no address, no history entry, no focus, no announcement.

use crate::class_sections::Section;
use crate::route::{self, ArchFilter, Route, use_route};
use crate::scroll_mark::{Layout, ScrollMark};
use cast_iron_schema::EntryId;
use leptos::prelude::*;
use send_wrapper::SendWrapper;
use std::time::Duration;
use wasm_bindgen::{JsCast, closure::Closure};

/// How long the row stays where it is after a pointer has left the bar. The click of a tap comes
/// after the finger is up.
const AFTER_TAP: Duration = Duration::from_millis(300);

/// The marked stop, and what decides it.
#[derive(Clone, Copy)]
struct Mark {
    shown: RwSignal<Option<Section>>,
    state: StoredValue<ScrollMark>,
    /// The last route scroll that the state knows of.
    seen: StoredValue<u32>,
}

impl Mark {
    fn new(chosen: Option<Section>) -> Self {
        Self {
            shown: RwSignal::new(chosen),
            state: StoredValue::new(ScrollMark::new(chosen)),
            seen: StoredValue::new(route::scroll_generation()),
        }
    }

    /// Changes the state and shows the stop that follows from it. A page that is gone since does
    /// nothing.
    fn update(self, change: impl FnOnce(&mut ScrollMark) -> Option<Section>) {
        if let Some(next) = self.state.try_update_value(change)
            && self
                .shown
                .try_get_untracked()
                .is_some_and(|shown| shown != next)
        {
            self.shown.set(next);
        }
    }

    /// Tells the state about a scroll that the app made since the last look.
    fn catch_up(self) {
        let now = route::scroll_generation();
        if self.seen.try_get_value().is_some_and(|seen| seen != now) {
            self.seen.set_value(now);
            self.update(|state| {
                state.measured(measure());
                state.arrived(route::landing());
                state.at(scrolled())
            });
        }
    }

    /// One scroll event. It reads the scroll offset and no layout, except for the one that seems to
    /// end a hold.
    fn on_scroll(self) {
        self.catch_up();
        self.update(|state| {
            let y = scrolled();
            if state.is_leaving(y) {
                state.measured(measure());
            }
            state.scrolled(y)
        });
    }

    fn on_layout(self) {
        self.catch_up();
        self.update(|state| {
            state.measured(measure());
            state.at(scrolled())
        });
    }

    fn choose(self, stop: Option<Section>) {
        self.update(|state| {
            state.choose(stop);
            stop
        });
    }

    /// The jump to a stop that the address names runs in the next frame. When none has run by the
    /// frame after it (a filter wrote its section to the address), the stop is no longer held.
    fn expect_jump(self) {
        request_animation_frame(move || {
            request_animation_frame(move || {
                self.catch_up();
                self.update(|state| {
                    state.expire();
                    state.at(scrolled())
                });
            });
        });
    }

    /// Follows scrolling and layout while the switcher is on the page.
    fn follow(self) {
        let scroll = window_event_listener(leptos::ev::scroll, move |_| self.on_scroll());
        let resize = window_event_listener(leptos::ev::resize, move |_| self.on_layout());
        // Every change that moves a section (rows that arrive, a disclosure, a filter) changes the
        // height of the page. The callback runs after layout, so its reads cost none.
        let changed = Closure::<dyn FnMut()>::new(move || self.on_layout());
        let observer = web_sys::ResizeObserver::new(changed.as_ref().unchecked_ref()).ok();
        if let (Some(observer), Some(body)) = (&observer, document().body()) {
            observer.observe(&body);
        }
        // `on_cleanup` needs a `Send + Sync` closure; the values stay on this thread.
        let held = SendWrapper::new((observer, changed));
        on_cleanup(move || {
            scroll.remove();
            resize.remove();
            if let Some(observer) = &held.0 {
                observer.disconnect();
            }
        });
    }
}

fn scrolled() -> f64 {
    window().scroll_y().unwrap_or(0.0)
}

fn measure() -> Layout {
    let y = scrolled();
    let mut starts = Vec::new();
    if let Ok(found) = document().query_selector_all("[data-class-section]") {
        for index in 0..found.length() {
            if let Some(element) = found.item(index)
                && let Ok(element) = element.dyn_into::<web_sys::Element>()
                && let Some(section) = element
                    .get_attribute("data-class-section")
                    .and_then(|slug| Section::from_slug(&slug))
            {
                starts.push((section, element.get_bounding_client_rect().top() + y));
            }
        }
    }
    let root = document().document_element();
    Layout {
        starts,
        covered: super::option_list::covered_to(),
        view: root
            .as_ref()
            .map_or(0.0, |root| f64::from(root.client_height())),
        document: root.map_or(0.0, |root| f64::from(root.scroll_height())),
    }
}

/// `stops` are the sections after Overview that this class has, in switcher order.
#[component]
pub fn SectionSwitcher(id: EntryId, book: Option<String>, stops: Vec<Section>) -> impl IntoView {
    let current = use_route();
    let row = NodeRef::<leptos::html::Ul>::new();
    // The stop that the address names. An address that names one this class lacks (`?s=spells` on
    // a fighter) opens at the top, and an `a=` in it wins over the stop.
    let named = {
        let stops = stops.clone();
        Memo::new(move |_| {
            current.with(|route| {
                route
                    .section()
                    .filter(|named| stops.contains(named) && route.anchor().is_none())
            })
        })
    };
    let mark = Mark::new(named.get_untracked());
    mark.follow();
    crate::views::util::effect(move || {
        match named.get() {
            Some(stop) => mark.choose(Some(stop)),
            // Back to the plain address returns to an offset, and the offset decides the mark.
            None => mark.state.update_value(ScrollMark::leave),
        }
        mark.expect_jump();
    });
    // The marked link can be beyond the phone's right edge. Scroll only the row, so the page and
    // focus stay. A reader who is on the bar with the keyboard keeps the link they are at in view.
    let reveal_marked = move || {
        let Some(row) = row.get() else { return };
        if row.scroll_width() > row.client_width()
            && !matches!(row.query_selector("a:focus-visible"), Ok(Some(_)))
            && let Ok(Some(link)) = row.query_selector("a[aria-current='true']")
            && let Some(link) = link.dyn_ref::<web_sys::HtmlElement>()
        {
            reveal_link(&row, link);
        }
    };
    // The row must not move under a pointer: the press would land on one link and the release on
    // another. So a mark that scrolling moved waits until the pointer has been off the bar for a
    // moment. A stop that the reader chose is shown at once, because its click is over.
    let pointer = StoredValue::new((false, 0_u32));
    crate::views::util::effect(move || {
        mark.shown.track();
        if !pointer.get_value().0 || mark.state.with_value(ScrollMark::is_chosen) {
            reveal_marked();
        }
    });
    let pointer_on =
        move |_| pointer.update_value(|(on, visit)| (*on, *visit) = (true, *visit + 1));
    let pointer_off = move |_| {
        let left = pointer.get_value().1;
        set_timeout(
            move || {
                if pointer
                    .try_get_value()
                    .is_some_and(|(_, visit)| visit == left)
                {
                    pointer.set_value((false, left));
                    reveal_marked();
                }
            },
            AFTER_TAP,
        );
    };
    let items = std::iter::once(None).chain(stops.iter().copied().map(Some));
    let links = items
        .map(|section| {
            // A stop keeps the archetype choices of the address, so a jump to Features and back
            // does not drop the filter.
            let target = {
                let (id, book) = (id.clone(), book.clone());
                move |arch: ArchFilter| Route::Entry {
                    id: id.clone(),
                    anchor: None,
                    book: book.clone(),
                    section,
                    arch,
                }
            };
            let href = {
                let target = target.clone();
                move || target(current.with(Route::arch)).href()
            };
            let label = section.map_or("Overview", Section::label);
            let aria_label = match section {
                Some(Section::Table) => Some("Class Table"),
                Some(Section::FavoredClassBonuses) => Some("Favored Class Bonuses"),
                _ => None,
            };
            view! {
                <li>
                    <a
                        href=href
                        aria-label=aria_label
                        aria-current=move || (mark.shown.get() == section).then_some("true")
                        on:click=move |event: leptos::ev::MouseEvent| {
                            // The address already names this stop, so the link would change
                            // nothing and the page would stay where the reader scrolled it.
                            let plain = event.button() == 0
                                && !event.ctrl_key()
                                && !event.meta_key()
                                && !event.shift_key()
                                && !event.alt_key();
                            if !plain {
                                return;
                            }
                            // The press moved nothing; the click shows the whole of a link that
                            // was partly out of the row.
                            if let Some(row) = row.get_untracked() {
                                reveal_link(&row, &event_target::<web_sys::HtmlElement>(&event));
                            }
                            mark.choose(section);
                            if current.get_untracked() == target(current.get_untracked().arch()) {
                                event.prevent_default();
                                match section {
                                    Some(section) => {
                                        route::scroll_to_section(section);
                                    }
                                    None => route::scroll_to_top(),
                                }
                            }
                        }
                    >{label}</a>
                </li>
            }
        })
        .collect_view();
    view! {
        <nav class="section-switcher" aria-label="Sections">
            <ul
                node_ref=row
                on:pointerenter=pointer_on
                on:pointerleave=pointer_off
                on:focusin=move |event| {
                    // Chromium can leave a partially visible link clipped when the row is sticky.
                    // Only for the keyboard: a press focuses the link too, and the row must not
                    // move between the press and the release.
                    let link = event_target::<web_sys::HtmlElement>(&event);
                    if let Some(row) = row.get()
                        && link.matches(":focus-visible").unwrap_or(false)
                    {
                        reveal_link(&row, &link);
                    }
                }
            >{links}</ul>
        </nav>
    }
}

/// Keeps the current link of a row that scrolls sideways in sight, now and whenever `track` says
/// that another one is current: an address can open a part whose link is out of sight.
pub(super) fn reveal_current(row: NodeRef<leptos::html::Ul>, track: impl Fn() + 'static) {
    crate::views::util::effect(move || {
        track();
        request_animation_frame(move || {
            if let Some(row) = row.try_get_untracked().flatten()
                && let Ok(Some(link)) = row.query_selector("a[aria-current]")
                && let Some(link) = link.dyn_ref::<web_sys::HtmlElement>()
            {
                reveal_link(&row, link);
            }
        });
    });
}

/// The positioned row is the offset parent of each link. Leave page scrolling to the browser.
pub(super) fn reveal_link(row: &web_sys::HtmlElement, link: &web_sys::HtmlElement) {
    let left = link.offset_left();
    let right = left + link.offset_width();
    if left < row.scroll_left() || right > row.scroll_left() + row.client_width() {
        row.set_scroll_left(left - (row.client_width() - link.offset_width()) / 2);
    }
}
