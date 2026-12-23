//! One way to type into every `input[type=number]` of the app: a tap or a Tab selects the value, so
//! typing replaces it. The listeners sit on the window, so a new number field needs no code.

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use leptos::prelude::*;
use wasm_bindgen::JsCast;

/// Starts the listeners. The app calls it once, at its start.
pub(crate) fn listen() {
    // The pointer went down on a field that did not have the focus.
    let first_tap = Rc::new(Cell::new(false));
    // The window lost the focus while a number field had it. When the reader comes back, the browser
    // reports that field again, and it must neither select nor scroll.
    let away = Rc::new(Cell::new(false));
    window_event_listener_untyped("blur", {
        let away = away.clone();
        move |_| away.set(focused().and_then(number_field).is_some())
    });
    for name in ["pointerdown", "focusin", "click", "beforeinput"] {
        let (first_tap, away) = (first_tap.clone(), away.clone());
        window_event_listener_untyped(name, move |event| {
            if name != "focusin" || !away.take() {
                on_event(&event, &first_tap);
            }
        });
    }
}

fn focused() -> Option<web_sys::Element> {
    web_sys::window()?.document()?.active_element()
}

fn number_field(element: web_sys::Element) -> Option<web_sys::HtmlInputElement> {
    element
        .dyn_into::<web_sys::HtmlInputElement>()
        .ok()
        .filter(|input| input.type_() == "number")
}

/// Selects the value now, for a key that follows at once, and again after the browser has finished
/// with the event, because WebKit puts the caret after the `click`. A selection can also stop
/// WebKit's own scroll to a field that gets the focus out of view, so the field is brought into
/// view here.
fn select(input: web_sys::HtmlInputElement) {
    input.select();
    let value = input.value();
    set_timeout(
        move || {
            // A key that came first has the caret where it left it.
            if focused().as_ref() == Some(input.as_ref()) && input.value() == value {
                input.select();
                crate::views::util::scroll_nearest(&input);
            }
        },
        Duration::ZERO,
    );
}

fn on_event(event: &web_sys::Event, first_tap: &Cell<bool>) {
    let Some(input) = event
        .target()
        .and_then(|target| target.dyn_into::<web_sys::Element>().ok())
        .and_then(number_field)
    else {
        return;
    };
    match event.type_().as_str() {
        "pointerdown" => {
            first_tap.set(focused() != Some(input.into()));
        }
        "focusin" => select(input),
        // The tap that gave the focus puts the caret after the `focusin`, and drops the selection.
        // A later tap in the field that has the focus is the reader's own caret, and stays.
        "click" => {
            if first_tap.take() {
                select(input);
            }
        }
        // A number field does not read `+2` as a number. The sign says nothing, so it is left out.
        _ => {
            let typed = js_sys::Reflect::get(event, &"data".into()).ok();
            if typed.and_then(|data| data.as_string()).as_deref() == Some("+") {
                event.prevent_default();
            }
        }
    }
}
