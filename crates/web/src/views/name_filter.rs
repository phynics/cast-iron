//! The name field of a list page: it narrows the list by title while the reader types.
//!
//! The text is route state (`?name=`). Typing replaces the history entry, so no key makes an entry
//! of its own, and the write waits for the next animation frame, so a fast typist rebuilds the list
//! once per frame, not once per key. The field keeps focus and caret: the frame writes the text it
//! already shows.

use crate::route::{Route, replace, use_route};
use leptos::prelude::*;

/// The labelled field. `text` is the name the route holds. `with_name` gives the route that the
/// new text belongs to, from the route as it is at that moment, not as it was when the field was
/// drawn: a link pushes the address before the list leaves, so a stale field could otherwise type
/// into the next page. `None` says that the reader has left the list.
pub fn name_field(text: Signal<String>, with_name: fn(Route, String) -> Option<Route>) -> AnyView {
    let route = use_route();
    let typed: StoredValue<Option<String>> = StoredValue::new(None);
    let on_name = move |text: String| {
        let waiting = typed.with_value(Option::is_some);
        typed.set_value(Some(text));
        if waiting {
            return;
        }
        request_animation_frame(move || {
            let Some(text) = typed.try_update_value(Option::take).flatten() else {
                return;
            };
            if let Some(next) = with_name(route.get_untracked(), text) {
                replace(&next);
            }
        });
    };
    view! {
        <form class="search-form list-filter" role="search" on:submit=|ev| ev.prevent_default()>
            <label class="sr-only" for="list-filter">"Filter this list by name"</label>
            <input
                id="list-filter"
                type="search"
                placeholder="Filter this list by name"
                autocomplete="off"
                autocapitalize="off"
                spellcheck="false"
                prop:value=move || text.get()
                on:input=move |ev| on_name(event_target_value(&ev))
            />
        </form>
    }
    .into_any()
}
