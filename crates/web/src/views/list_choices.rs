//! Named fields on a phone (#1230). Single choices use the links of the wide column in
//! a sheet, so their counts and addresses follow the same rules at either width.

use crate::route;
use crate::views::fresh::IntoFresh as _;
use crate::views::icons;
use crate::views::list_controls::on_page_entry;
use crate::views::tool::{Close, Opener, Sheet, Sheets, button, on, pressed};
use leptos::prelude::*;

pub(crate) fn field(
    name: &'static str,
    value: Signal<String>,
    active: Signal<bool>,
    selected: Option<Signal<bool>>,
    open: Callback<Opener>,
) -> AnyView {
    view! {
        <button type="button" class="named-field" class:field-on=move || active.get()
            aria-haspopup=selected.is_none().then_some("dialog")
            aria-pressed=move || selected.map(|s| s.get().to_string()) on:click=move |event| open.run(pressed(&event))>
            <small>{name}</small>
            <span>{move || value.get()}</span>
            {icons::chevron_down("filter-btn-chevron")}
        </button>
    }
    .into_fresh()
}

/// A kind of result or a part of a book. Build the links only while the picker is open.
pub(crate) fn single(
    name: &'static str,
    title: &'static str,
    value: Signal<String>,
    links: impl Fn() -> AnyView + Send + Sync + 'static,
) -> AnyView {
    let sheets = Sheets::new("part-choice", on(|()| {}));
    let sheet = Sheet::new(move || {
        let choose = move |event: web_sys::MouseEvent| {
            if event.button() != 0
                || event.ctrl_key()
                || event.meta_key()
                || event.shift_key()
                || event.alt_key()
            {
                return;
            }
            let target = event_target::<web_sys::Element>(&event);
            let Ok(Some(link)) = target.closest("a") else {
                return;
            };
            let Some(href) = link.get_attribute("href") else {
                return;
            };
            event.prevent_default();
            sheets.close_all(Close::Done);
            on_page_entry(move || route::navigate_hash(&href), 60);
        };
        let list = view! { <ul class="single-choices" on:click=choose>{links()}</ul> }.into_any();
        sheets.frame(title.into_any(), ().into_any(), vec![list], close(sheets))
    });
    let open = on(move |opener| sheets.open(sheet.clone(), opener));
    view! {
        <nav class="part-choice" id="part-choice" tabindex="-1" aria-label=title>
            {field(name, value, Signal::derive(|| false), None, open)}
        </nav>
        {sheets.dialog(|| false)}
    }
    .into_fresh()
}

pub(crate) fn close(sheets: Sheets) -> Vec<AnyView> {
    vec![button(
        "text-btn",
        "Close",
        on(move |_| sheets.close(Close::Done)),
    )]
}
