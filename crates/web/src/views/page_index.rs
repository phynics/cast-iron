//! The index of a long page (#1083): every part and every feature, each a link to its place.
//!
//! On a phone it is the panel of a bar that sticks under the masthead. The bar names the part and
//! the feature on screen, and a tap opens the index. From 64rem the index is a column beside the
//! text, always open, and there is no bar. Both are one list in the document; the style sheet says
//! which of the two it is.
//!
//! The index holds links, not ARIA tabs. The whole page stays in the document, so Find in page and
//! a screen reader's heading list reach all of it. A link moves the page to its place and the
//! address records it (`?s=archetypes`, `?a=channel-energy`), so Back returns to the place before.
//! The current row, shown with `aria-current`, is the place in view: the last one chosen until the
//! reader scrolls, then the one at the reading line (`scroll_mark`). Scrolling changes the mark and
//! nothing else: no address, no history entry, no focus, no announcement.
//!
//! The rows come from the page (`page_index::Row`), so any kind of entry can have an index.

use crate::focus_guard::FocusTicket;
use crate::page_index::{Note, Row, place_name, row_of};
use crate::route::{self, Route, Stop, use_route};
use crate::scroll_mark::{Landed, Layout, ScrollMark};
use crate::views::filter_menu::focus_without_scroll;
use crate::views::fresh::IntoFresh;
use crate::views::icons;
use crate::views::util::Shared;
use cast_iron_schema::EntryId;
use leptos::prelude::*;
use send_wrapper::SendWrapper;
use std::time::Duration;
use wasm_bindgen::{JsCast, closure::Closure};

/// How long the list stays where it is after a pointer has left it. The click of a tap comes after
/// the finger is up.
const AFTER_TAP: Duration = Duration::from_millis(300);

pub(super) const BUTTON_ID: &str = "page-index-button";
const PANEL_ID: &str = "page-index-panel";

/// The link after the last row, to a page that belongs to the entry (the spell list of a class).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OutLink {
    pub name: String,
    pub count: String,
    pub href: String,
}

/// Whether the page on screen has an index, or the card of an archetype, and the place `anchor`. A
/// move there scrolls the page and does not build it again.
pub fn shows(anchor: &str) -> bool {
    matches!(
        document().query_selector(".page-index, .trade-card"),
        Ok(Some(_))
    ) && Stop::Anchor(anchor.to_string()).element().is_some()
}

/// The marked row, and what decides it.
#[derive(Clone)]
pub(super) struct Mark {
    rows: Shared<Vec<Row>>,
    pub(super) shown: RwSignal<Option<usize>>,
    state: StoredValue<ScrollMark>,
    /// The last route scroll that the state knows of.
    seen: StoredValue<u32>,
}

impl Mark {
    /// A mark that follows the page and the address. `named` is the row that the address names.
    pub(super) fn of_page(rows: Shared<Vec<Row>>, named: Memo<Option<usize>>) -> Self {
        let mark = Self::new(rows, named.get_untracked());
        mark.follow();
        let own = mark.clone();
        crate::views::util::effect(move || {
            match named.get() {
                Some(row) => own.choose(Some(row)),
                // Back to the plain address returns to an offset, and the offset decides the mark.
                None => own.state.update_value(ScrollMark::leave),
            }
            own.expect_jump();
        });
        mark
    }

    fn new(rows: Shared<Vec<Row>>, chosen: Option<usize>) -> Self {
        Self {
            rows,
            shown: RwSignal::new(chosen),
            state: StoredValue::new(ScrollMark::new(chosen)),
            seen: StoredValue::new(route::scroll_generation()),
        }
    }

    /// Changes the state and shows the row that follows from it. A page that is gone since does
    /// nothing.
    fn update(&self, change: impl FnOnce(&mut ScrollMark) -> Option<usize>) {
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
    fn catch_up(&self) {
        let now = route::scroll_generation();
        if self.seen.try_get_value().is_some_and(|seen| seen != now) {
            self.seen.set_value(now);
            let landed = route::landing().and_then(|landing| {
                Some(Landed {
                    row: row_of(&self.rows, &landing.stop)?,
                    y: landing.y,
                    past: landing.past,
                })
            });
            self.update(|state| {
                state.measured(self.measure());
                state.arrived(landed);
                state.at(route::scrolled_to())
            });
        }
    }

    /// One scroll event. It reads the scroll offset and no layout, except for the one that seems to
    /// end a hold.
    fn on_scroll(&self) {
        self.catch_up();
        self.update(|state| {
            let y = route::scrolled_to();
            if state.is_leaving(y) {
                state.measured(self.measure());
            }
            state.scrolled(y)
        });
    }

    fn on_layout(&self) {
        self.catch_up();
        self.update(|state| {
            state.measured(self.measure());
            state.at(route::scrolled_to())
        });
    }

    pub(super) fn choose(&self, row: Option<usize>) {
        self.update(|state| {
            state.choose(row);
            row
        });
    }

    /// The jump to a place that the address names runs in the next frame. When none has run by the
    /// frame after it (a filter wrote its section to the address), the place is no longer held.
    fn expect_jump(&self) {
        let mark = self.clone();
        request_animation_frame(move || {
            request_animation_frame(move || {
                mark.catch_up();
                mark.update(|state| {
                    state.expire();
                    state.at(route::scrolled_to())
                });
            });
        });
    }

    /// Follows scrolling and layout while the index is on the page.
    fn follow(&self) {
        let (on_scroll, on_resize, on_change) = (self.clone(), self.clone(), self.clone());
        let on_address = self.clone();
        let scroll = window_event_listener(leptos::ev::scroll, move |_| on_scroll.on_scroll());
        let resize = window_event_listener(leptos::ev::resize, move |_| on_resize.on_layout());
        // When Back comes before the app has seen the address of a tap, the route never changes
        // (`provide_route`), so no jump follows and the tapped row must not stay marked.
        let address = window_event_listener(leptos::ev::hashchange, move |_| {
            on_address.expect_jump();
        });
        // Every change that moves a place (rows that arrive, a disclosure, a filter) changes the
        // height of the page. The callback runs after layout, so its reads cost none.
        let changed = Closure::<dyn FnMut()>::new(move || on_change.on_layout());
        let observer = web_sys::ResizeObserver::new(changed.as_ref().unchecked_ref()).ok();
        if let (Some(observer), Some(body)) = (&observer, document().body()) {
            observer.observe(&body);
        }
        // `on_cleanup` needs a `Send + Sync` closure; the values stay on this thread.
        let held = SendWrapper::new((observer, changed));
        on_cleanup(move || {
            scroll.remove();
            resize.remove();
            address.remove();
            if let Some(observer) = &held.0 {
                observer.disconnect();
            }
        });
    }

    fn measure(&self) -> Layout {
        let y = route::scrolled_to();
        let starts = self
            .rows
            .iter()
            .enumerate()
            .filter_map(|(at, row)| {
                let start = row.stop.as_ref()?.element()?;
                Some((at, start.get_bounding_client_rect().top() + y))
            })
            .collect();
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
}

/// Scrolls the list, and only the list, so that the current row is in view.
fn reveal_current(list: &web_sys::HtmlElement) {
    if let Ok(Some(row)) = list.query_selector("a[aria-current]")
        && let Some(row) = row.dyn_ref::<web_sys::HtmlElement>()
    {
        // The list is positioned, so it is the offset parent of each link.
        let (top, height) = (row.offset_top(), row.offset_height());
        if top < list.scroll_top() || top + height > list.scroll_top() + list.client_height() {
            list.set_scroll_top(top - (list.client_height() - height) / 2);
        }
    }
}

/// The page that an index belongs to, for the addresses of its rows.
#[derive(Clone)]
pub enum Page {
    Entry {
        id: EntryId,
        book: Option<String>,
    },
    Chapter {
        source: String,
        chapter: String,
    },
    /// Its places have no address.
    Legal,
}

impl Page {
    /// The address of a place. A row of an entry keeps the choices of the address on screen
    /// (`current`), so a jump to a feature and back does not drop the filters of the archetypes or
    /// the options.
    fn at(&self, stop: Option<Stop>, current: ReadSignal<Route>) -> Route {
        let (anchor, section) = match stop {
            Some(Stop::Anchor(anchor)) => (Some(anchor), None),
            Some(Stop::Section(section)) => (None, Some(section)),
            None => (None, None),
        };
        match self.clone() {
            Page::Legal => Route::Legal,
            Page::Entry { id, book } => Route::Entry {
                id,
                anchor,
                book,
                chain: current.with(Route::chain),
                section,
                arch: current.with(Route::arch),
            },
            Page::Chapter { source, chapter } => Route::BookChapter {
                source,
                chapter,
                anchor,
            },
        }
    }
}

/// `rows` are the places in the order of the text, from the top of the page. The panel opens at
/// the current row and closes on a choice, Escape, a tap beside it or when the focus leaves it.
#[component]
pub fn PageIndex(
    page: Page,
    rows: Vec<Row>,
    #[prop(optional_no_strip)] out: Option<OutLink>,
) -> impl IntoView {
    let current = use_route();
    let rows = Shared::new(rows);
    let list = NodeRef::<leptos::html::Div>::new();
    let nav = NodeRef::<leptos::html::Nav>::new();
    let open = RwSignal::new(false);
    let follow_link = super::dialog_entries::phone_panel(open, BUTTON_ID);
    // The row that the address names. An address that names a place this page lacks opens at the
    // top, and an `a=` wins over an `s=`.
    let named = {
        let rows = rows.clone();
        Memo::new(move |_| {
            current.with(|route| {
                let stop = match route.anchor() {
                    Some(anchor) => Stop::Anchor(anchor.into_owned()),
                    None => Stop::Section(route.section()?),
                };
                row_of(&rows, &stop)
            })
        })
    };
    let mark = Mark::of_page(rows.clone(), named);
    // The current row can be out of sight in a long list. A reader who is in the list with the
    // keyboard keeps the row they are at in view.
    let reveal = move || {
        if let Some(list) = list.try_get_untracked().flatten()
            && !matches!(list.query_selector("a:focus-visible"), Ok(Some(_)))
        {
            reveal_current(&list);
        }
    };
    // The list must not move under a pointer: the press would land on one row and the release on
    // another. So a mark that scrolling moved waits until the pointer has been off the list for a
    // moment. A place that the reader chose is shown at once, because its click is over.
    let pointer = StoredValue::new((false, 0_u32));
    let (shown, state) = (mark.shown, mark.state);
    crate::views::util::effect(move || {
        shown.track();
        if !pointer.get_value().0 || state.with_value(ScrollMark::is_chosen) {
            request_animation_frame(reveal);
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
                    // A swipe also sends pointerleave. Keep the open panel where the
                    // reader scrolled it. Only the desktop column needs to catch up.
                    if !open.get_untracked() {
                        reveal();
                    }
                }
            },
            AFTER_TAP,
        );
    };
    let dismiss = move || {
        if open.get_untracked() {
            open.set(false);
            focus_without_scroll(BUTTON_ID);
        }
    };
    let toggle = move |_| {
        if open.get_untracked() {
            dismiss();
            return;
        }
        open.set(true);
        // The panel is drawn in the next frame. A reader who has moved on by then keeps the focus.
        let ticket = FocusTicket::take();
        request_animation_frame(move || {
            let Some(list) = list.try_get_untracked().flatten() else {
                return;
            };
            reveal_current(&list);
            if !ticket.reader_moved_focus()
                && let Ok(Some(row)) = list.query_selector("a[aria-current]")
                && let Some(row) = row.dyn_ref::<web_sys::HtmlElement>()
            {
                let options = web_sys::FocusOptions::new();
                options.set_prevent_scroll(true);
                let _ = row.focus_with_options(&options);
            }
        });
    };
    // On iPhone a press can focus <main> before the click. That focusout would hide
    // the panel and leave the click with no link. Let the jump move focus instead.
    let keep_focus = move |event: web_sys::MouseEvent| {
        if open.get_untracked() && super::spellcasting::plain_click(&event) {
            event.prevent_default();
        }
    };
    // Each index builds its list once. Its mark and links update in place through signals.
    let link = {
        let (rows, mark) = (rows.clone(), mark.clone());
        move |at: usize| {
            let row = &rows[at];
            let stop = row.stop.clone();
            let target = {
                let (page, stop) = (page.clone(), stop.clone());
                move || page.at(stop.clone(), current)
            };
            let href = {
                let target = target.clone();
                move || target().href()
            };
            // The first row is current until the page reaches the first place.
            let is_current = move || shown.get().unwrap_or(0) == at;
            let mark = mark.clone();
            let choose = move |event: leptos::ev::MouseEvent| {
                let plain = event.button() == 0
                    && !event.ctrl_key()
                    && !event.meta_key()
                    && !event.shift_key()
                    && !event.alt_key();
                if !plain {
                    return;
                }
                mark.choose(stop.is_some().then_some(at));
                // Same-address rows need their own stop (all Legal rows share a URL).
                // Only a cart underneath defers the jump until both entries have closed.
                let here = current.get_untracked() == untrack(&target)
                    && !(open.get_untracked() && route::layer_level(super::cart::BAR_ID) > 0);
                if here {
                    event.prevent_default();
                }
                match &stop {
                    None => {
                        dismiss();
                        if here {
                            route::scroll_to_top();
                        }
                    }
                    Some(stop) => {
                        // The jump puts the focus on the heading of the place.
                        open.set(false);
                        match stop {
                            _ if !here => {}
                            Stop::Section(section) => {
                                route::scroll_to_section(*section);
                            }
                            Stop::Anchor(anchor) => {
                                route::scroll_to_anchor_with(anchor, true);
                            }
                        }
                    }
                }
            };
            let tag = row
                .tag
                .clone()
                .map(|tag| view! { " "<span class="ability-tag">{tag}</span> });
            let note = row.note.as_ref().map(|note| {
                let (level, text) = match note {
                    Note::Level(level) => (true, level.to_string()),
                    Note::Count(count) => (false, count.clone()),
                };
                let level = level.then(|| view! { <span class="sr-only">"Level "</span> });
                view! { <span class="jump-count">{level}{text}</span> }
            });
            view! {
                <a href=href class:is-chosen=row.chosen aria-current=move || is_current().then_some("true")
                    on:mousedown=keep_focus on:click=choose>
                    <span>{row.name.clone()}{tag}</span>
                    " "
                    {note}
                </a>
            }
            .into_fresh()
        }
    };
    let parts: Vec<usize> = (0..rows.len()).filter(|&at| !rows[at].nested).collect();
    let items = parts
        .iter()
        .enumerate()
        .map(|(n, &at)| {
            let end = parts.get(n + 1).copied().unwrap_or(rows.len());
            let features: Vec<AnyView> = (at + 1..end)
                .map(|at| view! { <li>{link(at)}</li> }.into_fresh())
                .collect();
            let features = (!features.is_empty()).then(|| view! { <ol>{features}</ol> });
            view! { <li>{link(at)}{features}</li> }.into_fresh()
        })
        .collect_view();
    let out = out.map(|out| {
        view! {
            <li>
                <a class="page-index-out" href=out.href on:mousedown=keep_focus>
                    <span>{out.name}</span>
                    " "
                    <span class="jump-count">{out.count}</span>
                    {icons::chevron_right_large()}
                </a>
            </li>
        }
    });
    let place = move || {
        let (part, feature) = place_name(&rows, shown.get().unwrap_or(0));
        // The sign goes with the part, so the bar hides both where the feature needs the room.
        let sign = feature.is_some().then(|| {
            view! {
                <span aria-hidden="true">" › "</span>
                <span class="sr-only">", "</span>
            }
        });
        let feature =
            feature.map(|feature| view! { <span class="page-index-feature">{feature}</span> });
        view! { <span class="page-index-part"><span>{part}</span>{sign}</span>{feature} }
    };
    view! {
        <nav
            class="page-index"
            class:is-open=move || open.get()
            aria-label="Sections"
            node_ref=nav
            on:keydown=move |event| {
                if event.key() == "Escape" && open.get_untracked() {
                    event.prevent_default();
                    dismiss();
                }
            }
            on:focusout=move |event| {
                let to = event
                    .related_target()
                    .and_then(|to| to.dyn_into::<web_sys::Node>().ok());
                if let Some(to) = to
                    && let Some(nav) = nav.get_untracked()
                    && !nav.contains(Some(&to))
                {
                    open.set(false);
                }
            }
        >
            // The press must not move the focus out of the index: that would close it before the click.
            <div
                class="page-index-shade"
                on:mousedown=|event| event.prevent_default()
                on:click=move |_| dismiss()
            ></div>
            <div class="page-index-bar">
                <button
                    type="button"
                    id=BUTTON_ID
                    aria-expanded=move || open.get().to_string()
                    aria-controls=PANEL_ID
                    on:click=toggle
                >
                    {icons::list()}
                    <span class="page-index-place">
                        <span class="sr-only">"Sections: "</span>
                        {place}
                    </span>
                    {icons::chevron_down("page-index-chevron")}
                </button>
            </div>
            <div
                id=PANEL_ID
                class="page-index-list"
                node_ref=list
                on:click=follow_link
                on:pointerenter=pointer_on
                on:pointerleave=pointer_off
            >
                <ol>{items}{out}</ol>
            </div>
        </nav>
    }
    .into_fresh()
}
