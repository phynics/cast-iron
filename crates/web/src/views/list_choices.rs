//! Named fields on a phone (#1230). Single choices use the links of the wide column in
//! a sheet, so their counts and addresses follow the same rules at either width.

use crate::route;
use crate::views::discovery_language::label as ui_label;
use crate::views::fresh::IntoFresh as _;
use crate::views::icons;
use crate::views::list_controls::on_page_entry;
use crate::views::tool::{Close, Opener, Sheet, Sheets, button, on, pressed};
use leptos::prelude::*;
use send_wrapper::SendWrapper;
use wasm_bindgen::{JsCast, closure::Closure};

/// A long selection or larger text can wrap the fields. Leave them in the flow if they
/// would cover over a fifth of the view. Otherwise clear their actual height on Shift+Tab.
pub(crate) fn measure_bar(node: impl Fn() -> Option<web_sys::HtmlElement> + 'static) {
    super::util::effect(move || {
        let Some(bar) = node() else { return };
        // Each spell level clears its own heading. The other headings can be different heights.
        let Ok(Some(scope)) = bar.closest(".level-group, .list-main, .book-parts, .search-parts")
        else {
            return;
        };
        let Ok(Some(probe)) = document().query_selector(".view-probe") else {
            return;
        };
        let level = scope.class_list().contains("level-group");
        let watched = (bar.clone(), probe.clone());
        let measure = move || {
            let (bar, probe) = &watched;
            let height = bar.offset_height();
            // A compact level heading is one arrow high plus its bottom border. Check
            // the rendered height so a wrapped label and a second row of arrows both unpin.
            let wrapped = level
                && bar
                    .last_element_child()
                    .is_some_and(|arrow| height > arrow.client_height() + 2);
            let tall = wrapped || height * 5 > probe.client_height();
            if tall {
                let _ = bar.set_attribute("data-unpinned", "");
            } else {
                let _ = bar.remove_attribute("data-unpinned");
            }
            let height = if tall { 0 } else { height };
            if let Some(scope) = scope.dyn_ref::<web_sys::HtmlElement>() {
                let property = if level { "--level-h" } else { "--fields-h" };
                let _ = scope.style().set_property(property, &format!("{height}px"));
            }
        };
        measure();
        let changed = Closure::<dyn FnMut()>::new(measure);
        let Ok(observer) = web_sys::ResizeObserver::new(changed.as_ref().unchecked_ref()) else {
            return;
        };
        observer.observe(&bar);
        observer.observe(&probe);
        let held = SendWrapper::new((observer, changed));
        on_cleanup(move || held.0.disconnect());
    });
}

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
            <small>{ui_label(name)}</small>
            <span>{move || value.get()}</span>
            {icons::chevron_down("filter-btn-chevron")}
        </button>
    }
    .into_fresh()
}

/// A kind of result or a part of a book. Build the links only while the picker is open.
/// The page owns the dialog so switching to the wide column keeps its history listener.
pub(crate) fn single(
    sheets: Sheets,
    name: &'static str,
    title: &'static str,
    value: Signal<String>,
    before_open: impl Fn() + Send + Sync + 'static,
    links: impl Fn() -> AnyView + Send + Sync + 'static,
) -> AnyView {
    // Keep one copy of the sheet and its link handler for all the pickers.
    single_picker(
        sheets,
        name,
        title,
        value,
        Box::new(before_open),
        Box::new(links),
    )
}

fn single_picker(
    sheets: Sheets,
    name: &'static str,
    title: &'static str,
    value: Signal<String>,
    before_open: Box<dyn Fn() + Send + Sync>,
    links: Box<dyn Fn() -> AnyView + Send + Sync>,
) -> AnyView {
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
        sheets.frame(
            ui_label(title).into_any(),
            ().into_any(),
            vec![list],
            close(sheets),
        )
    });
    let open = on(move |opener| {
        before_open();
        sheets.open(sheet.clone(), opener);
    });
    let bar = NodeRef::<leptos::html::Nav>::new();
    measure_bar(move || bar.get());
    view! {
        <nav class="part-choice" node_ref=bar id="part-choice" tabindex="-1" aria-label=ui_label(title)>
            {field(name, value, Signal::derive(|| false), None, open)}
        </nav>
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
