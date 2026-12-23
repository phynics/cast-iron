//! One way to type into every `input[type=number]` of the app: a tap or a Tab selects the value, so
//! typing replaces it. The listeners sit on the window, so a new number field needs no code.

use std::cell::Cell;
use std::rc::Rc;

use leptos::prelude::*;
use wasm_bindgen::JsCast;

/// Starts the listeners. The app calls it once, at its start.
pub(crate) fn listen() {
    // The pointer went down on a field that did not have the focus.
    let first_tap = Rc::new(Cell::new(false));
    for name in ["pointerdown", "focusin", "click", "beforeinput"] {
        let first_tap = first_tap.clone();
        window_event_listener_untyped(name, move |event| on_event(&event, &first_tap));
    }
}

fn on_event(event: &web_sys::Event, first_tap: &Cell<bool>) {
    let Some(input) = event
        .target()
        .and_then(|target| target.dyn_into::<web_sys::HtmlInputElement>().ok())
        .filter(|input| input.type_() == "number")
    else {
        return;
    };
    match event.type_().as_str() {
        "pointerdown" => {
            let focused = web_sys::window()
                .and_then(|window| window.document())
                .and_then(|document| document.active_element());
            first_tap.set(focused != Some(input.into()));
        }
        "focusin" => input.select(),
        // The tap that gave the focus puts the caret after the `focusin`, and drops the selection.
        // A later tap in the field that has the focus is the reader's own caret, and stays.
        "click" => {
            if first_tap.take() {
                input.select();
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
