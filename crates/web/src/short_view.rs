//! Which bars stay at the top of a short view.
//!
//! The masthead and the bar under it (the A to Z row, the index of a class, the result line of
//! the Attack routine) stay in view while the page scrolls. They are sized in `rem`, so a phone
//! held sideways or a large text size gives them most of the screen, and the text gets what is
//! left. A view that is short in lines of text therefore lets the masthead scroll away, and a
//! shorter one the second bar too.
//!
//! No CSS query answers the question. The `rem` of a media query is the browser's default size,
//! so it follows page zoom and a larger default font but not text enlarged through the page's
//! root size (iOS Dynamic Type), and a container query would have to contain the page. [`probe`]
//! is a hidden box as high as the view and five `rem` wide. Its two sizes give the height of the
//! view in real `rem`, and it reports each change, whatever the cause. The stylesheet reads the
//! answer from `data-short` on the root element.

use leptos::prelude::*;
use send_wrapper::SendWrapper;
use wasm_bindgen::{JsCast, closure::Closure};

const ATTRIBUTE: &str = "data-short";

/// The view, in `rem`, below which the masthead scrolls away with the page.
const MASTHEAD_FROM: f64 = 22.0;

/// The view, in `rem`, below which the second bar scrolls away as well.
const SUB_BAR_FROM: f64 = 14.0;

/// The width of the probe in `rem`. One `rem` alone would round to a whole pixel.
const PROBE_REM: f64 = 5.0;

/// The bars that stay in view while the page scrolls.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pinned {
    All,
    SubBar,
    Nothing,
}

impl Pinned {
    /// The value of [`ATTRIBUTE`] that the stylesheet knows this state by.
    fn mark(self) -> Option<&'static str> {
        match self {
            Pinned::All => None,
            Pinned::SubBar => Some("header"),
            Pinned::Nothing => Some("bars"),
        }
    }
}

/// The bars that fit a view of this height at this root font size, both in pixels.
fn pinned_in(height: f64, rem: f64) -> Pinned {
    if height <= 0.0 || rem <= 0.0 {
        return Pinned::All;
    }
    let lines = height / rem;
    if lines >= MASTHEAD_FROM {
        Pinned::All
    } else if lines >= SUB_BAR_FROM {
        Pinned::SubBar
    } else {
        Pinned::Nothing
    }
}

fn root() -> Option<web_sys::Element> {
    web_sys::window()?.document()?.document_element()
}

/// What the page pins now. The attribute is the one record of it, so the stylesheet and the code
/// that measures the bars cannot disagree.
pub fn pinned() -> Pinned {
    match root()
        .and_then(|root| root.get_attribute(ATTRIBUTE))
        .as_deref()
    {
        Some("header") => Pinned::SubBar,
        Some("bars") => Pinned::Nothing,
        _ => Pinned::All,
    }
}

fn apply(next: Pinned) {
    if next == pinned() {
        return;
    }
    if let Some(root) = root() {
        let _ = match next.mark() {
            Some(mark) => root.set_attribute(ATTRIBUTE, mark),
            None => root.remove_attribute(ATTRIBUTE),
        };
    }
}

fn measure(probe: &web_sys::HtmlElement) {
    apply(pinned_in(
        f64::from(probe.offset_height()),
        f64::from(probe.offset_width()) / PROBE_REM,
    ));
}

/// The hidden box that measures the view. The app shell holds one.
pub fn probe() -> impl IntoView {
    let node = NodeRef::<leptos::html::Div>::new();
    crate::views::util::effect(move || {
        let Some(element) = node.get() else {
            return;
        };
        let element: web_sys::HtmlElement = element.into();
        measure(&element);
        let watched = element.clone();
        // In the next frame: the attribute can change the height of the page (the spell table names its
        // columns again), and a browser reports an error when a callback does that to a box that
        // another observer has already answered for.
        let changed = Closure::<dyn FnMut()>::new(move || {
            let watched = watched.clone();
            request_animation_frame(move || measure(&watched));
        });
        let observer = web_sys::ResizeObserver::new(changed.as_ref().unchecked_ref()).ok();
        if let Some(observer) = &observer {
            observer.observe(&element);
        }
        // `on_cleanup` needs a `Send + Sync` closure; the values stay on this thread.
        let held = SendWrapper::new((observer, changed));
        on_cleanup(move || {
            if let Some(observer) = &held.0 {
                observer.disconnect();
            }
        });
    });
    view! { <div class="view-probe" aria-hidden="true" node_ref=node></div> }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_view_tall_enough_in_lines_keeps_both_bars() {
        // Phones and laptops at the usual size, a phone held sideways, a phone at 200% text.
        for (height, rem) in [
            (844.0, 16.0),
            (640.0, 16.0),
            (390.0, 16.0),
            (844.0, 32.0),
            (800.0, 32.0),
        ] {
            assert_eq!(pinned_in(height, rem), Pinned::All, "{height} at {rem}");
        }
    }

    #[test]
    fn a_short_view_drops_the_masthead_first_and_then_the_second_bar() {
        assert_eq!(pinned_in(640.0, 32.0), Pinned::SubBar);
        assert_eq!(pinned_in(320.0, 16.0), Pinned::SubBar);
        assert_eq!(pinned_in(390.0, 32.0), Pinned::Nothing);
        assert_eq!(pinned_in(320.0, 32.0), Pinned::Nothing);
    }

    #[test]
    fn a_view_without_a_size_changes_nothing() {
        assert_eq!(pinned_in(0.0, 16.0), Pinned::All);
        assert_eq!(pinned_in(640.0, 0.0), Pinned::All);
    }
}
