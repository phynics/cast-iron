//! The name field of a list page: it narrows the list by title while the reader types.
//!
//! The text is route state (`?name=`). Typing replaces the history entry, so no key makes an entry
//! of its own, and the write waits for the next animation frame, so a fast typist rebuilds the list
//! once per frame, not once per key. The field keeps focus and caret: the frame writes the text it
//! already shows.

use crate::route::{Route, is_leaving, replace, use_route};
use crate::ui_language::use_ui_language;
use crate::views::discovery_language::translate as ui_text;
use crate::views::util::Shared;
use leptos::prelude::*;

/// What the field of a list page says.
pub const FILTER_BY_NAME: &str = "Find by name";

/// Name matching for a list whose rows and canonical IDs are fixed.
pub(super) struct RuleNames {
    names: crate::list_filter::Names,
    #[cfg(not(feature = "single-file"))]
    ids: Vec<cast_iron_schema::EntryId>,
    #[cfg(not(feature = "single-file"))]
    language: crate::rules_language::RulesLanguage,
}

impl RuleNames {
    pub(super) fn new<'a>(
        entries: impl Iterator<Item = (&'a cast_iron_schema::EntryId, &'a str)> + Clone,
    ) -> Self {
        Self {
            names: crate::list_filter::Names::new(entries.clone().map(|(_, title)| title)),
            #[cfg(not(feature = "single-file"))]
            ids: entries.map(|(id, _)| id.clone()).collect(),
            #[cfg(not(feature = "single-file"))]
            language: crate::rules_language::use_rules_language(),
        }
    }

    pub(super) fn matching(&self, needle: &str) -> Vec<bool> {
        let matching = self.names.matching(needle);
        #[cfg(not(feature = "single-file"))]
        let matching = {
            let mut matching = matching;
            crate::list_filter::include_localized_names(
                self.language,
                needle,
                false,
                &mut matching,
                self.ids.iter().map(|id| (id, None)),
            );
            matching
        };
        matching
    }
}

/// The labelled field; `label` is also its placeholder. `text` is the name the route holds. `with_name` gives the route that the
/// new text belongs to, from the route as it is at that moment, not as it was when the field was
/// drawn: a link pushes the address before the list leaves, so a stale field could otherwise type
/// into the next page. `None` says that the reader has left the list.
pub fn name_field(
    label: String,
    text: Signal<String>,
    with_name: impl Fn(Route, String) -> Option<Route> + 'static,
) -> AnyView {
    NameEdit::new(with_name).field(label, text)
}

type WithName = Box<dyn Fn(Route, String) -> Option<Route>>;

/// A filter sheet and its list share the edit. Commit it to the list before
/// pushing history, even if the reader opens a sheet before the next frame.
#[derive(Clone, Copy)]
pub(super) struct NameEdit {
    typed: RwSignal<Option<String>>,
    write: Callback<String>,
}

impl NameEdit {
    pub(super) fn new(with_name: impl Fn(Route, String) -> Option<Route> + 'static) -> Self {
        let route = use_route();
        let with_name: Shared<WithName> = Shared::new(Box::new(with_name));
        Self {
            typed: RwSignal::new(None),
            write: Callback::new(move |text| {
                if route.with_untracked(is_leaving) {
                    return;
                }
                if let Some(next) = with_name(route.get_untracked(), text) {
                    replace(&next);
                }
            }),
        }
    }

    pub(super) fn pending(self) -> bool {
        self.typed.with(Option::is_some)
    }

    pub(super) fn flush(self) {
        if let Some(text) = self.typed.try_update(Option::take).flatten() {
            self.write.run(text);
        }
    }

    pub(super) fn field(self, label: String, text: Signal<String>) -> AnyView {
        let on_name = move |text| {
            let waiting = self.typed.with_untracked(Option::is_some);
            self.typed.set(Some(text));
            if !waiting {
                request_animation_frame(move || self.flush());
            }
        };
        name_input(label, text, Callback::new(on_name))
    }
}

/// A sheet can keep its text locally without replacing a history entry.
pub(super) fn name_input(
    label: String,
    text: Signal<String>,
    on_name: Callback<String>,
) -> AnyView {
    let language = use_ui_language();
    let label = move || ui_text(language.get(), &label).to_owned();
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
