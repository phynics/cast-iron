//! What is left: one line of numbers for each class, and the short form of it that stays on top
//! while the levels scroll.

use super::*;
use crate::ui_language::use_ui_language;
use crate::views::tool::move_ui;

/// The numbers of each class at each level. The bar is a copy of the numbers for the eye.
pub(super) fn numbers(page: Page, bar: bool) -> AnyView {
    let columns = page.of(|sheet| {
        let numbers = sheet.numbers().into_iter().filter(|number| *number > 0);
        numbers.map(u32::from).collect::<Vec<_>>()
    });
    let classes = page.of(|sheet| {
        let with_slots = sheet
            .classes
            .iter()
            .filter(|class| (1..=9).any(|number| sheet.slots(class.id, number).is_some()));
        with_slots.map(|class| class.id).collect::<Vec<_>>()
    });
    let count = derive(move || columns.with(Vec::len));
    let language = use_ui_language();
    let head = move |number: u32| {
        view! { <span>{move || ordinal_in(number as u8, language.get())}</span> }.into_any()
    };
    let line = move |class_id: u32| {
        let name = page.of_class(class_id, CasterClass::summary_label);
        view! {
            <div class="cast-line" role="group" aria-label=move || name.get()>
                <span class="cast-line-name" aria-hidden="true">{words(name)}</span>
                {keyed(columns, move |number| cell(page, class_id, number as u8, bar))}
            </div>
        }
        .into_fresh()
    };
    view! {
        <section class="cast-numbers" aria-label=move_ui("Slots left", "Verbleibende Zauberplätze")
            data-classes=move || classes.with(Vec::len).min(4).to_string()
            data-many=move || (count.get() > 4).then_some("")
            style:--levels=move || count.get().to_string()
            style:--half=move || count.get().div_ceil(2).to_string()>
            <div class="cast-heads" aria-hidden="true"><span></span>{keyed(columns, head)}</div>
            {keyed(classes, line)}
        </section>
    }
    .into_fresh()
}

/// What is left at a level. A press goes to the level.
fn cell(page: Page, class_id: u32, number: u8, bar: bool) -> AnyView {
    let slots = page.of(move |sheet| sheet.slots(class_id, number));
    let language = use_ui_language();
    let left = move || {
        slots
            .get()
            .map_or_else(String::new, |slots| slots.left.to_string())
    };
    let total = move || {
        slots.get().map_or_else(String::new, |slots| {
            let of = language.get().text("of", "von");
            format!(" {of} {}", slots.total)
        })
    };
    let name = move || {
        let slots = slots.get().unwrap_or_default();
        let language = language.get();
        let level = level_name_in(number, language);
        let left = slots.left;
        let total = slots.total;
        match language {
            UiLanguage::English => format!("{level}: {left} of {total} left"),
            UiLanguage::German => format!("{level}: {left} von {total} übrig"),
        }
    };
    let go = move |_| {
        go_to(&level_id(number));
    };
    view! {
        <button type="button" class="cast-cell" tabindex=bar.then_some("-1") aria-label=name
            data-none=move || slots.get().is_none().then_some("")
            data-empty=move || slots.get().is_some_and(|slots| slots.left == 0).then_some("")
            disabled=move || slots.get().is_none() on:click=go>
            <small>{move || ordinal_in(number, language.get())}</small>
            <span><b>{left}</b><small>{total}</small></span>
        </button>
    }
    .into_fresh()
}

/// The id of the heading of a level.
pub(super) fn level_id(number: u8) -> String {
    format!("cast-level-{number}")
}

/// Shows a heading and gives it the focus.
fn go_to(id: &str) {
    if let Some(heading) = document().get_element_by_id(id) {
        heading.scroll_into_view();
        focus_id(id);
    }
}
