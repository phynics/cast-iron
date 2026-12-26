//! The name field of a list page: it narrows the list by title while the reader types.
//!
//! The text is route state (`?name=`). Typing replaces the history entry, so no key makes an entry
//! of its own, and the write waits for the next animation frame, so a fast typist rebuilds the list
//! once per frame, not once per key. The field keeps focus and caret: the frame writes the text it
//! already shows.

use crate::route::{Route, replace, use_route};
use crate::views::util::Shared;
use leptos::prelude::*;

/// What the field of a list page says.
pub const FILTER_BY_NAME: &str = "Find by name";

/// The labelled field; `label` is also its placeholder. `text` is the name the route holds. `with_name` gives the route that the
/// new text belongs to, from the route as it is at that moment, not as it was when the field was
/// drawn: a link pushes the address before the list leaves, so a stale field could otherwise type
/// into the next page. `None` says that the reader has left the list.
pub fn name_field(
    label: String,
    text: Signal<String>,
    with_name: impl Fn(Route, String) -> Option<Route> + 'static,
) -> AnyView {
    // One boxed callback, so the field is compiled once, not once per caller.
    field(label, text, Shared::new(Box::new(with_name)))
}

type WithName = Box<dyn Fn(Route, String) -> Option<Route>>;

fn field(label: String, text: Signal<String>, with_name: Shared<WithName>) -> AnyView {
    let route = use_route();
    let typed: StoredValue<Option<String>> = StoredValue::new(None);
    let on_name = move |text: String| {
        let waiting = typed.with_value(Option::is_some);
        typed.set_value(Some(text));
        if waiting {
            return;
        }
        let with_name = with_name.clone();
        request_animation_frame(move || {
            let Some(text) = typed.try_update_value(Option::take).flatten() else {
                return;
            };
            if let Some(next) = with_name(route.get_untracked(), text) {
                replace(&next);
            }
        });
    };
    name_input(label, text, Callback::new(on_name))
}

/// A sheet can keep its text locally without replacing a history entry.
pub(super) fn name_input(
    label: String,
    text: Signal<String>,
    on_name: Callback<String>,
) -> AnyView {
    view! {
        <form class="search-form list-filter" role="search" on:submit=|ev| ev.prevent_default()>
            <label class="sr-only" for="list-filter">{label.clone()}</label>
            {crate::views::icons::search_field()}
            <input
                id="list-filter"
                type="search"
                placeholder=label
                autocomplete="off"
                autocapitalize="off"
                spellcheck="false"
                prop:value=move || text.get()
                on:input=move |ev| on_name.run(event_target_value(&ev))
            />
        </form>
    }
    .into_any()
}
