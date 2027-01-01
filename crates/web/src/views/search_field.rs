//! The one search field of the app, and the ways to it: the button of the header, `/`, Ctrl+F and
//! Command+F.
//!
//! The field stands in the frame of the app, under the header, and shows on the Search page alone.
//! On a phone it takes the place of the header. It is built once and stays in the document, because
//! a phone shows its keyboard only when the field gets the focus in the same turn as the tap: a field
//! that comes with the page is too late for that.

use crate::route::{self, Route, use_route};
use crate::views::discovery_language::label as ui_label;
use crate::views::icons;
use crate::views::scope::Scope;
use leptos::prelude::*;
use wasm_bindgen::JsCast;

/// What the Search page does with the field.
#[derive(Clone, Copy)]
pub struct Wired {
    /// The reader changed the text.
    pub typed: Callback<()>,
    /// The search takes the text at once.
    pub flush: Callback<()>,
    pub submit: Callback<()>,
    /// Down: the first row takes the focus.
    pub to_rows: Callback<()>,
}

#[derive(Clone, Copy)]
pub struct SearchField {
    pub text: RwSignal<String>,
    // A draft address never becomes a query, even if a previous debounce fires.
    pub link: RwSignal<Option<String>>,
    pub input: NodeRef<leptos::html::Input>,
    pub placeholder: RwSignal<String>,
    bar: NodeRef<leptos::html::Form>,
    wired: StoredValue<Option<Wired>>,
    route: ReadSignal<Route>,
}

pub fn use_search_field() -> SearchField {
    expect_context::<SearchField>()
}

fn on_search(route: &Route) -> bool {
    matches!(route, Route::Search { .. })
}

impl SearchField {
    /// Creates the state and provides it to the components below. Call once, in the Reader.
    pub fn provide() -> Self {
        let field = Self {
            text: RwSignal::new(String::new()),
            link: RwSignal::new(None),
            input: NodeRef::new(),
            placeholder: RwSignal::new(String::new()),
            bar: NodeRef::new(),
            wired: StoredValue::new(None),
            route: use_route(),
        };
        provide_context(field);
        field
    }

    /// Connects the page while it is on screen.
    pub fn wire(self, wired: Wired) {
        self.wired.set_value(Some(wired));
        on_cleanup(move || {
            self.wired.try_set_value(None);
            self.link.try_set(None);
        });
    }

    fn ask(self, action: impl Fn(Wired) -> Callback<()>) {
        if let Some(wired) = self.wired.get_value() {
            action(wired).run(());
        }
    }

    /// Focuses the field with the caret at the end of its text. The page does not scroll.
    pub fn focus(self) {
        self.show();
        if let Some(input) = self.input.get_untracked() {
            let options = web_sys::FocusOptions::new();
            options.set_prevent_scroll(true);
            let _ = input.focus_with_options(&options);
            // WebKit puts the caret at the start of a value that was set before the focus.
            let end = u32::try_from(input.value().encode_utf16().count()).unwrap_or(0);
            let _ = input.set_selection_range(end, end);
        }
    }

    /// Shows the bar at once. Its attribute follows the route a moment later.
    fn show(self) {
        if let Some(bar) = self.bar.get_untracked() {
            let _ = bar.remove_attribute("hidden");
        }
    }

    /// Opens the Search page with the field ready, or goes to the field when the page is open. A
    /// list page hands its kind and filters over. Call it from the handler of the tap or the key.
    pub fn open(self) {
        let current = self.route.get_untracked();
        if on_search(&current) {
            self.focus();
            if let Some(input) = self.input.get_untracked() {
                input.select();
            }
            return;
        }
        self.text.set(String::new());
        if let Some(input) = self.input.get_untracked() {
            input.set_value("");
        }
        self.focus();
        route::push(&match Scope::of_page(&current) {
            Some(scope) => scope.route(""),
            None => Route::search(""),
        });
    }

    /// Ctrl+F, Command+F and `/`.
    pub fn install_shortcuts(self) {
        let handle = window_event_listener(leptos::ev::keydown, move |ev| {
            if ev.is_composing() {
                return;
            }
            // Exactly one modifier: Control+Command+F belongs to macOS.
            let find = ev.ctrl_key() != ev.meta_key()
                && !ev.alt_key()
                && !ev.shift_key()
                && ev.key().eq_ignore_ascii_case("f");
            // Match the character, not Shift: some layouts (German, French) need Shift for `/`.
            let slash = ev.key() == "/"
                && !(ev.ctrl_key() || ev.meta_key() || ev.alt_key())
                && !ev.target().is_some_and(|target| is_text_entry(&target));
            if find || slash {
                ev.prevent_default();
                self.open();
            }
        });
        on_cleanup(move || handle.remove());
    }
}

/// True when the event target is a text field or sits inside a contenteditable region, where
/// `/` is a character rather than a shortcut.
fn is_text_entry(target: &web_sys::EventTarget) -> bool {
    target.dyn_ref::<web_sys::Element>().is_some_and(|element| {
        element.matches("input, textarea, select").unwrap_or(false)
            || element
                .dyn_ref::<web_sys::HtmlElement>()
                .is_some_and(web_sys::HtmlElement::is_content_editable)
    })
}

/// The search button of the header.
#[component]
pub fn SearchButton() -> impl IntoView {
    let field = use_search_field();
    view! {
        <button class="header-search-btn" id="header-search" type="button" aria-label=ui_label("Search")
            on:click=move |_| field.open()>
            {icons::search()}
        </button>
    }
}

/// The field with its clear button, and `Cancel` on a phone.
#[component]
pub fn SearchBar() -> impl IntoView {
    let field = use_search_field();
    let text = field.text;
    let leave = move || {
        if !route::leave_search() {
            route::navigate(&Route::Home);
        }
    };
    view! {
        <form id="search-form" class="search-bar" role="search" node_ref=field.bar
            hidden=move || !field.route.with(on_search)
            on:submit=move |ev| {
                ev.prevent_default();
                field.ask(|wired| wired.submit);
            }>
            <label class="sr-only" for="search-input">{ui_label("Search the rules")}</label>
            <div class="search-field">
                {icons::search_field()}
                <input
                    id="search-input"
                    node_ref=field.input
                    type="search"
                    placeholder=move || field.placeholder.get()
                    autocomplete="off"
                    autocapitalize="off"
                    spellcheck="false"
                    enterkeyhint=move || if field.link.with(Option::is_some) { "go" } else { "search" }
                    prop:value=move || field.link.get().unwrap_or_else(|| text.get())
                    on:input=move |ev| {
                        let value = event_target_value(&ev);
                        if super::share_entry::looks_like_link(&value) {
                            field.link.set(Some(value));
                        } else {
                            text.set(value);
                            field.link.set(None);
                        }
                        field.ask(|wired| wired.typed);
                    }
                    on:keydown=move |ev| {
                        if ev.is_composing() {
                            return;
                        }
                        match ev.key().as_str() {
                            // A browser clears a search field on Escape, and with it the results
                            // and the address. "Clear search" does that (#974).
                            "Escape" => {
                                ev.prevent_default();
                                route::leave_search();
                            }
                            "ArrowDown" => {
                                ev.prevent_default();
                                field.ask(|wired| wired.to_rows);
                            }
                            _ => {}
                        }
                    }
                />
                <Show when=move || field.link.with(Option::is_some) || text.with(|text| !text.is_empty())>
                    <button class="search-clear" type="button" aria-label=ui_label("Clear search")
                        on:click=move |_| {
                            text.set(String::new());
                            field.link.set(None);
                            field.ask(|wired| wired.flush);
                            field.focus();
                        }>
                        {icons::close()}
                    </button>
                </Show>
            </div>
            <button class="search-cancel" type="button" aria-label=ui_label("Cancel") on:click=move |_| leave()>
                <span>{ui_label("Cancel")}</span>
                {icons::arrow_left("search-cancel-icon")}
            </button>
        </form>
    }
}
