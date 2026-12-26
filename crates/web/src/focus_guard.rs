//! Guards for a focus move that a route change schedules for the next animation frame (#419).
//!
//! A frame has no fixed deadline. Between the navigation and the frame, a newer navigation can
//! start, and the reader can focus a control (a fast keyboard user, switch control, a slow
//! device). The frame must not take focus from either. [`FocusTicket::take`] records the
//! navigation generation and the element that had focus when the frame was scheduled;
//! [`FocusTicket::verdict`] answers when the frame fires. The decision is pure ([`decide`]) and
//! has native tests; only the two reads of the document live here.
//!
//! The same ticket serves a control that goes away or is disabled by its own press (#983). The
//! browser then drops the focus to the body, and the next Tab starts again at the top of the
//! page. The rule, in the order to try:
//!
//! 1. A control that is only busy stays: `aria-disabled` and a press that does nothing.
//! 2. When the target is on the page already, call [`focus_by_id`] before the change.
//! 3. When the change draws the target, call [`focus_after_render`] with the change, or take a
//!    ticket at the press and give it the targets when the work is done.
//! 4. When only some results of the work take the control away, take a ticket at the press and
//!    call [`FocusTicket::focus_if_lost`] when the work is done.

use std::cell::Cell;
use wasm_bindgen::JsCast;

thread_local! {
    static GENERATION: Cell<u64> = const { Cell::new(0) };
}

/// Starts a navigation: every ticket taken before this call is stale from now on.
pub fn begin_navigation() {
    GENERATION.with(|g| g.set(g.get().wrapping_add(1)));
}

/// Starts work for a press, such as a save. A focus move that an earlier result planned for a
/// later frame is stale from now on: the result of this work decides where the focus goes.
pub fn begin_work() {
    begin_navigation();
}

fn generation() -> u64 {
    GENERATION.with(Cell::get)
}

/// What a scheduled frame may do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    /// A newer navigation started. The frame does nothing, scroll included: the newer
    /// navigation's own frame scrolls.
    Stale,
    /// The reader focused another control. The frame may scroll but must leave focus alone.
    ScrollOnly,
    /// The frame may scroll and move focus.
    Proceed,
}

/// Decides what a frame may do. `at_schedule` and `now` are the focused element when the frame
/// was scheduled and when it fires; `None` means that nothing is focused (the document body).
/// Focus yields when it sits on an element other than the one it sat on at scheduling: the
/// reader moved it, or the new page took it. The element that had focus at scheduling (a link
/// that the reader just clicked, and which is still there) does not count as a move.
pub fn decide<T: PartialEq>(
    scheduled: u64,
    current: u64,
    at_schedule: Option<&T>,
    now: Option<&T>,
) -> Verdict {
    if scheduled != current {
        Verdict::Stale
    } else if now.is_some() && now != at_schedule {
        Verdict::ScrollOnly
    } else {
        Verdict::Proceed
    }
}

/// The state of a navigation when a frame was scheduled.
pub struct FocusTicket {
    generation: u64,
    focused: Option<web_sys::Element>,
}

impl FocusTicket {
    pub fn take() -> Self {
        Self {
            generation: generation(),
            focused: focused_element(),
        }
    }

    pub fn verdict(&self) -> Verdict {
        decide(
            self.generation,
            generation(),
            self.focused.as_ref(),
            focused_element().as_ref(),
        )
    }

    /// Whether a control has taken the focus since the ticket. `<main>` is not one: the shell gives
    /// it the focus of each new page, and a page can have a better place.
    pub fn reader_moved_focus(&self) -> bool {
        focused_element()
            .is_some_and(|now| now.id() != "main" && Some(&now) != self.focused.as_ref())
    }

    /// In the next frame, focuses the first of `ids` that is on the page, and scrolls it into
    /// view. A reader who has moved on since the ticket was taken keeps their place.
    pub fn focus_after_render(self, ids: Vec<String>) {
        leptos::prelude::request_animation_frame(move || {
            if self.verdict() == Verdict::Proceed {
                let _ = ids.iter().any(|id| focus_by_id(id));
            }
        });
    }

    /// Whether a control had the focus. Safari gives a tapped button none.
    pub fn had_focus(&self) -> bool {
        self.focused.is_some()
    }

    /// Whether nothing has it now, on the same page.
    pub fn has_lost_focus(&self) -> bool {
        self.generation == generation() && focused_element().is_none()
    }

    /// Focuses `id` when the control that had the focus at the ticket has lost it to the page
    /// body. The second frame is the first one in which a control that the change disabled has
    /// given it up. Does nothing when no control had the focus: Safari gives a tapped button none.
    pub fn focus_if_lost(self, id: &'static str) {
        if self.focused.is_none() {
            return;
        }
        leptos::prelude::request_animation_frame(move || {
            leptos::prelude::request_animation_frame(move || {
                if self.generation == generation() && focused_element().is_none() {
                    let _ = focus_by_id(id);
                }
            });
        });
    }
}

/// Focuses `id` in the next frame, when the change that is being made has been drawn.
pub fn focus_after_render(id: String) {
    FocusTicket::take().focus_after_render(vec![id]);
}

/// Focuses the element with this id. False when the page has none, or when it cannot take the
/// focus.
pub fn focus_by_id(id: &str) -> bool {
    let Some(element) = web_sys::window()
        .and_then(|window| window.document())
        .and_then(|document| document.get_element_by_id(id))
        .and_then(|element| element.dyn_into::<web_sys::HtmlElement>().ok())
    else {
        return false;
    };
    let _ = element.focus();
    element
        .owner_document()
        .and_then(|document| document.active_element())
        .is_some_and(|active| active == *element)
}

/// Focuses `<main>` without a scroll, so that a screen reader announces the page.
pub fn focus_main() {
    if let Some(main) = web_sys::window()
        .and_then(|window| window.document())
        .and_then(|document| document.get_element_by_id("main"))
        .and_then(|main| main.dyn_into::<web_sys::HtmlElement>().ok())
    {
        let options = web_sys::FocusOptions::new();
        options.set_prevent_scroll(true);
        let _ = main.focus_with_options(&options);
    }
}

/// The element that has focus, or `None` when nothing has (the body or the document element).
fn focused_element() -> Option<web_sys::Element> {
    let document = web_sys::window()?.document()?;
    let active = document.active_element()?;
    let tag = active.tag_name();
    (!tag.eq_ignore_ascii_case("body") && !tag.eq_ignore_ascii_case("html")).then_some(active)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_frame_proceeds_when_nothing_moved_focus() {
        assert_eq!(decide::<&str>(3, 3, None, None), Verdict::Proceed);
        // The control that was focused at scheduling is still focused: the reader clicked it.
        assert_eq!(decide(3, 3, Some(&"nav"), Some(&"nav")), Verdict::Proceed);
        // The focused control left the page and focus fell to the body.
        assert_eq!(decide(3, 3, Some(&"link"), None), Verdict::Proceed);
    }

    #[test]
    fn a_control_focused_since_scheduling_keeps_focus() {
        assert_eq!(decide(3, 3, None, Some(&"filter")), Verdict::ScrollOnly);
        assert_eq!(
            decide(3, 3, Some(&"link"), Some(&"filter")),
            Verdict::ScrollOnly
        );
    }

    #[test]
    fn a_newer_navigation_cancels_the_frame() {
        assert_eq!(decide::<&str>(3, 4, None, None), Verdict::Stale);
        // Stale wins over a focus move: the newer navigation owns scroll and focus.
        assert_eq!(decide(3, 4, None, Some(&"filter")), Verdict::Stale);
    }

    #[test]
    fn begin_navigation_makes_earlier_generations_stale() {
        let before = generation();
        begin_navigation();
        assert_ne!(before, generation());
        assert_eq!(
            decide::<&str>(before, generation(), None, None),
            Verdict::Stale
        );
    }
}
