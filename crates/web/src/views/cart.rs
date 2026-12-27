//! A cart: what the reader has picked on a page, in one box that stays in view (#1104). It knows
//! nothing of races. The page gives it rows, what is left to pick and the actions.
//!
//! On a phone it is a bar above the tab bar with the number and the names, and opens upward. From
//! 64rem it stands open above the page's index. Both are one box in the document, and the style
//! sheet says which of the two it is. Without a pick there is no cart: only the line that takes the
//! last change back stays until the next one.

use leptos::prelude::*;
use wasm_bindgen::JsCast;

use crate::fmt;
use crate::views::filter_menu::focus_without_scroll;
use crate::views::fresh::IntoFresh;
use crate::views::icons;
use crate::views::tool::{Notice, Opener, button, derive, live, memo, pressed, words};

/// The place of what is in view, so that a change above it does not move it.
pub(super) struct Held(Vec<(web_sys::Element, f64)>);

fn top_of(element: &web_sys::Element) -> f64 {
    element.get_bounding_client_rect().top()
}

impl Held {
    /// Holds the pressed control, or what is at the top of the view when the control is in the cart,
    /// which does not scroll with the page.
    pub(super) fn take(pressed: Option<&web_sys::HtmlElement>) -> Self {
        let in_page = pressed.filter(|control| !matches!(control.closest(".cart"), Ok(Some(_))));
        let mut held: Vec<(web_sys::Element, f64)> = in_page
            .map(|control| (control.clone().into(), top_of(control)))
            .into_iter()
            .collect();
        if let Ok(found) = document()
            .query_selector_all(".entry > .rich > *, .alt-list > *, .alt-list li, .arch-row")
        {
            let covered = super::option_list::covered_to();
            let parts = (0..found.length()).filter_map(|n| found.item(n)?.dyn_into().ok());
            let below = parts.map(|part: web_sys::Element| {
                let top = top_of(&part);
                (part, top)
            });
            // A part that a filter hides has no place.
            held.extend(
                below
                    .filter(|(part, top)| *top >= covered && part.client_height() > 0)
                    .take(12),
            );
        }
        Self(held)
    }

    /// Scrolls by what the first one that is still there has moved, before the page is painted.
    pub(super) fn settle(self) {
        request_animation_frame(move || {
            let still = self.0.iter().find(|(part, _)| part.is_connected());
            if let Some((part, was)) = still {
                let moved = top_of(part) - was;
                if moved.abs() > 0.5 {
                    window().scroll_by_with_x_and_y(0.0, moved);
                    crate::route::remember_scroll();
                }
            }
        });
    }
}

/// The button of the bar.
pub(crate) const BAR_ID: &str = "cart-bar";
/// The heading of the open box beside the text.
pub(crate) const TITLE_ID: &str = "cart-title";
const PANEL_ID: &str = "cart-panel";

/// A pick.
#[derive(Clone)]
pub(crate) struct Picked {
    pub(crate) name: String,
    pub(crate) note: String,
    /// Where the page shows it. A pick that does not count now stands nowhere.
    pub(crate) href: Option<String>,
    pub(crate) remove: Callback<Opener>,
}

/// Something that the reader has not picked for yet.
#[derive(Clone)]
pub(crate) struct Left {
    pub(crate) name: String,
    pub(crate) count: usize,
    pub(crate) noun: (&'static str, &'static str),
    pub(crate) href: String,
    pub(crate) go: Callback<web_sys::MouseEvent>,
}

pub(crate) struct Cart {
    /// `Your elf`
    pub(crate) title: String,
    /// Whether the bar is open.
    pub(crate) open: RwSignal<bool>,
    pub(crate) picked: Signal<Vec<Picked>>,
    /// How many of the picks count.
    pub(crate) count: Signal<usize>,
    pub(crate) left_title: &'static str,
    pub(crate) left: Signal<Vec<Left>>,
    /// The last change, with the way back.
    pub(crate) notice: Signal<Option<Notice>>,
    pub(crate) actions: Vec<AnyView>,
}

fn picked_row(pick: Picked) -> AnyView {
    let Picked {
        name,
        note,
        href,
        remove,
    } = pick;
    let label = format!("Remove {name}");
    let rests = href.is_none();
    let text = view! { <b>{name}</b><small>{note}</small> };
    // This link or label is built once with its fresh row.
    let text = match href {
        Some(href) => view! { <a href=href>{text}</a> }.into_fresh(),
        None => view! { <span>{text}</span> }.into_fresh(),
    };
    view! {
        <li class:cart-rests=rests>
            {text}
            <button type="button" class="cart-remove" aria-label=label
                on:click=move |event| remove.run(pressed(&event))>{icons::close()}</button>
        </li>
    }
    .into_fresh()
}

fn left_row(left: Left) -> AnyView {
    let go = left.go;
    view! {
        <li>
            <a href=left.href on:click=move |event| go.run(event)>
                <span>{left.name}</span>
                <span class="jump-count">
                    {fmt::count(left.count)}
                    <span class="sr-only">{if left.count == 1 { left.noun.0 } else { left.noun.1 }}</span>
                </span>
                {icons::chevron_right_large()}
            </a>
        </li>
    }
    .into_fresh()
}

pub(crate) fn cart(cart: Cart) -> AnyView {
    let Cart {
        title,
        open,
        picked,
        count,
        left_title,
        left,
        notice,
        actions,
    } = cart;
    let follow_link = super::dialog_entries::phone_panel(open, BAR_ID);
    let is_empty = memo(move || picked.with(Vec::is_empty));
    // The last pick took the panel with it: the next first pick starts closed.
    crate::views::util::effect(move || {
        if is_empty.get() && open.get_untracked() {
            open.set(false);
        }
    });
    let names = derive(move || {
        picked.with(|picked| {
            let names: Vec<_> = picked.iter().map(|pick| pick.name.as_str()).collect();
            names.join(", ")
        })
    });
    let number = derive(move || fmt::count(count.get()));
    let label = title.clone();
    let text =
        memo(move || notice.with(|notice| notice.as_ref().map(|notice| notice.text.clone())));
    let line = live(move || {
        let Some(text) = text.get() else {
            return ().into_any();
        };
        let actions = untrack(|| notice.get()).map(|notice| notice.actions);
        let actions: Vec<_> = actions
            .into_iter()
            .flatten()
            .map(|(label, run)| button("text-btn", label, run))
            .collect();
        view! { <p><span>{text}</span>{actions}</p> }.into_any()
    });
    let rows = live(move || {
        let rows: Vec<_> = picked.get().into_iter().map(picked_row).collect();
        view! { <ul class="cart-items">{rows}</ul> }.into_fresh()
    });
    let rest = live(move || {
        let rows: Vec<_> = left.get().into_iter().map(left_row).collect();
        if rows.is_empty() {
            return ().into_any();
        }
        view! {
            <div class="cart-left"><h3>{left_title}</h3><ul>{rows}</ul></div>
        }
        .into_fresh()
    });
    view! {
        <section
            class="cart"
            class:is-open=move || open.get()
            class:is-empty=move || is_empty.get()
            aria-label=label
            on:keydown=move |event| {
                if event.key() == "Escape" && open.get_untracked() {
                    event.prevent_default();
                    open.set(false);
                    focus_without_scroll(BAR_ID);
                }
            }
        >
            <h2 class="cart-title" id=TITLE_ID tabindex="-1" hidden=move || is_empty.get()>
                {title.clone()}" "<span class="rel-count">{words(number)}</span>
            </h2>
            <div class="cart-notice" role="status">{line}</div>
            <button type="button" class="cart-bar" id=BAR_ID hidden=move || is_empty.get()
                aria-expanded=move || open.get().to_string() aria-controls=PANEL_ID
                on:click=move |_| {
                    open.update(|open| *open = !*open);
                    focus_without_scroll(BAR_ID);
                }>
                <b>{title}</b>
                <span class="cart-count">{words(number)}</span>
                <span class="cart-names">{words(names)}</span>
                {icons::chevron_down("cart-chevron")}
            </button>
            <div class="cart-panel" id=PANEL_ID on:click=follow_link hidden=move || is_empty.get()>
                {rows}
                {rest}
                <div class="cart-actions">{actions}</div>
            </div>
        </section>
    }
    .into_fresh()
}
