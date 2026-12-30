//! The inline SVG icon set. Every icon uses the same 24 px grid, a 1.8 px round stroke and
//! `currentColor`, so it follows the theme in light and dark. Icons are always `aria-hidden`:
//! the control around them carries the accessible name. There is no remote asset and no icon
//! font (AGENTS.md rule 1), and no raw HTML (rule 2).
//!
//! The star reuses the path already drawn on an entry and in the Home list. The chevrons match
//! the filter menu and the book rows.

use crate::dice::Die;
use leptos::prelude::*;

/// An outlined star: nothing is bookmarked.
pub fn star() -> impl IntoView {
    view! {
        <svg viewBox="0 0 24 24" width="20" height="20" fill="none" stroke="currentColor"
            stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
            <path d="m12 3 2.8 5.7 6.2.9-4.5 4.4 1.1 6.2-5.6-3-5.6 3 1.1-6.2L3 9.6l6.2-.9z"/>
        </svg>
    }
}

/// A box with an arrow leaving it: the link opens in another app, the device browser. The
/// control around it keeps the accessible name.
pub fn external_link() -> impl IntoView {
    view! {
        <svg class="external-link-icon" viewBox="0 0 24 24" width="16" height="16" fill="none"
            stroke="currentColor" stroke-width="1.8" stroke-linecap="round"
            stroke-linejoin="round" aria-hidden="true">
            <path d="M14 4h6v6"/>
            <path d="m20 4-9 9"/>
            <path d="M18 14v5a1 1 0 0 1-1 1H5a1 1 0 0 1-1-1V7a1 1 0 0 1 1-1h5"/>
        </svg>
    }
}

/// A down chevron for a filter toggle. Its open state rotates it in CSS.
pub fn chevron_down(class: &'static str) -> impl IntoView {
    view! {
        <svg class=class viewBox="0 0 24 24" width="20" height="20" fill="none"
            stroke="currentColor" stroke-width="1.8" stroke-linecap="round"
            stroke-linejoin="round" aria-hidden="true">
            <path d="m6 9 6 6 6-6"/>
        </svg>
    }
}

/// Rows with a mark before each: the button that opens the index of a page.
pub fn list() -> impl IntoView {
    view! {
        <svg viewBox="0 0 24 24" width="20" height="20" fill="none" stroke="currentColor"
            stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
            <path d="M8 6h12M8 12h12M8 18h12M4 6h.01M4 12h.01M4 18h.01"/>
        </svg>
    }
}

/// A right chevron for a disclosure that opens downwards. The open state rotates it in CSS.
pub fn chevron_right(class: &'static str) -> impl IntoView {
    view! {
        <svg class=class viewBox="0 0 24 24" width="16" height="16" fill="none"
            stroke="currentColor" stroke-width="1.8" stroke-linecap="round"
            stroke-linejoin="round" aria-hidden="true">
            <path d="m9 6 6 6-6 6"/>
        </svg>
    }
}

/// A right chevron for a page link: the larger size, with no class of its own.
pub fn chevron_right_large() -> impl IntoView {
    view! {
        <svg viewBox="0 0 24 24" width="20" height="20" fill="none" stroke="currentColor"
            stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
            <path d="m9 6 6 6-6 6"/>
        </svg>
    }
}

/// The chevron at the end of a book row. CSS sizes it.
pub fn book_chevron() -> impl IntoView {
    view! {
        <svg class="book-chevron" viewBox="0 0 24 24" fill="none" stroke="currentColor"
            stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
            <path d="m9 6 6 6-6 6"/>
        </svg>
    }
}

/// The chevron of a book tier heading. Its open state rotates it in CSS.
pub fn tier_chevron() -> impl IntoView {
    view! {
        <svg class="tier-chevron" viewBox="0 0 24 24" width="16" height="16" fill="none"
            stroke="currentColor" stroke-width="1.8" stroke-linecap="round"
            stroke-linejoin="round" aria-hidden="true">
            <path d="m9 6 6 6-6 6"/>
        </svg>
    }
}

/// A left arrow, for going back.
pub fn arrow_left(class: &'static str) -> impl IntoView {
    view! {
        <svg class=class viewBox="0 0 24 24" width="16" height="16" fill="none"
            stroke="currentColor" stroke-width="1.8" stroke-linecap="round"
            stroke-linejoin="round" aria-hidden="true">
            <path d="M19 12H5"/><path d="m11 6-6 6 6 6"/>
        </svg>
    }
}

/// An arrow that turns back up, for the link from a note to the text that cites it.
pub fn note_back() -> impl IntoView {
    view! {
        <svg class="note-back-icon" viewBox="0 0 24 24" width="14" height="14" fill="none"
            stroke="currentColor" stroke-width="1.8" stroke-linecap="round"
            stroke-linejoin="round" aria-hidden="true">
            <path d="M9 14 4 9l5-5"/><path d="M20 20v-7a4 4 0 0 0-4-4H4"/>
        </svg>
    }
}

/// A right arrow, for going forward.
pub fn arrow_right(class: &'static str) -> impl IntoView {
    view! {
        <svg class=class viewBox="0 0 24 24" width="16" height="16" fill="none"
            stroke="currentColor" stroke-width="1.8" stroke-linecap="round"
            stroke-linejoin="round" aria-hidden="true">
            <path d="M5 12h14"/><path d="m13 6 6 6-6 6"/>
        </svg>
    }
}

/// A check mark, for a finished step.
pub fn check() -> impl IntoView {
    view! {
        <svg viewBox="0 0 24 24" width="20" height="20" fill="none" stroke="currentColor"
            stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
            <path d="m5 12.5 4.5 4.5L19 7.5"/>
        </svg>
    }
}

/// The check mark of the preset that matches the active set.
pub fn preset_check() -> impl IntoView {
    view! {
        <svg class="preset-check" viewBox="0 0 24 24" width="20" height="20" fill="none"
            stroke="currentColor" stroke-width="1.8" stroke-linecap="round"
            stroke-linejoin="round" aria-hidden="true">
            <path d="m5 12.5 4.5 4.5L19 7.5"/>
        </svg>
    }
}

/// The check mark of the current filter choice.
pub fn choice_check() -> impl IntoView {
    view! {
        <svg class="choice-check" viewBox="0 0 24 24" width="20" height="20" fill="none"
            stroke="currentColor" stroke-width="1.8" stroke-linecap="round"
            stroke-linejoin="round" aria-hidden="true">
            <path d="m5 12.5 4.5 4.5L19 7.5"/>
        </svg>
    }
}

/// A magnifier, for opening search. CSS sizes it.
pub fn search() -> impl IntoView {
    view! {
        <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8"
            stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
            <circle cx="11" cy="11" r="7"/><path d="m16 16 4 4"/>
        </svg>
    }
}

/// A magnifier that sits inside a search field.
pub fn search_field() -> impl IntoView {
    view! {
        <svg class="search-field-icon" viewBox="0 0 24 24" fill="none" stroke="currentColor"
            stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
            <circle cx="11" cy="11" r="7"/><path d="m16 16 4 4"/>
        </svg>
    }
}

/// Lines that get shorter, for the button of the filters.
pub fn filter() -> impl IntoView {
    view! {
        <svg class="filter-icon" viewBox="0 0 24 24" width="20" height="20" fill="none" stroke="currentColor"
            stroke-width="2" stroke-linecap="round" aria-hidden="true">
            <path d="M4 7h16M7 12h10M10 17h4"/>
        </svg>
    }
}

/// A close cross, for clearing a field or removing a value. CSS sizes it.
pub fn close() -> impl IntoView {
    view! {
        <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8"
            stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
            <path d="m7 7 10 10M17 7 7 17"/>
        </svg>
    }
}

/// The chain marker: a root joined to two feats. The title is for screen readers; the icon is
/// for the rest.
pub fn chain_mark(suffix: &str) -> impl IntoView + use<> {
    let title = suffix.trim_start_matches(", ").to_string();
    view! {
        <svg class="chain-mark" viewBox="0 0 24 24" width="16" height="16" fill="none"
            stroke="currentColor" stroke-width="1.8" stroke-linecap="round"
            stroke-linejoin="round" aria-hidden="true">
            <title>{title}</title>
            <circle cx="5.5" cy="12" r="2.2"/><circle cx="18.5" cy="6" r="2.2"/>
            <circle cx="18.5" cy="18" r="2.2"/><path d="M7.7 12H11l3.4-4.5M11 12l3.4 4.5"/>
        </svg>
    }
}

/// The Share icon of the Add to Home Screen guide.
pub fn install_share() -> impl IntoView {
    view! {
        <svg viewBox="0 0 24 24" width="20" height="20" fill="none" stroke="currentColor"
            stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
            <path d="M12 15V4"/><path d="m8 8 4-4 4 4"/><path d="M7 11H5.5v9h13v-9H17"/>
        </svg>
    }
}

/// The Add to Home Screen icon of the guide.
pub fn install_add_home() -> impl IntoView {
    view! {
        <svg viewBox="0 0 24 24" width="20" height="20" fill="none" stroke="currentColor"
            stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
            <rect x="4" y="4" width="16" height="16" rx="3"/><path d="M12 8v8M8 12h8"/>
        </svg>
    }
}

/// A circled up arrow for updates, a download arrow for Install.
pub fn header_action(update: bool) -> impl IntoView {
    view! {
        <svg viewBox="0 0 24 24" fill="none" stroke="currentColor"
            stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
            {if update {
                view! {
                    <circle cx="12" cy="12" r="9.5"/>
                    <path d="M12 17V7m-4 4 4-4 4 4"/>
                }.into_any()
            } else {
                view! {
                    <path d="M12 4v10"/><path d="m8 10 4 4 4-4"/><path d="M5 19h14"/>
                }.into_any()
            }}
        </svg>
    }
}

/// A signal with a slash: the device has no connection. CSS sizes it.
pub fn offline() -> impl IntoView {
    view! {
        <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8"
            stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
            <path d="m4 4 16 16"/><path d="M8.5 15.5a5 5 0 0 1 3-1.4"/>
            <path d="M4.5 10.5a10 10 0 0 1 3.4-2.1M14 8.1a10 10 0 0 1 5.5 2.4"/>
            <path d="M12 19h.01"/>
        </svg>
    }
}

/// The outline behind a rolled face.
pub fn die(die: Die) -> web_sys::Element {
    outline(match die {
        Die::D4 => "M12 2.5 22 20.5H2z",
        Die::D6 => {
            "M6 3.5h12A2.5 2.5 0 0 1 20.5 6v12a2.5 2.5 0 0 1-2.5 2.5H6A2.5 2.5 0 0 1 3.5 18V6A2.5 2.5 0 0 1 6 3.5z"
        }
        Die::D8 => "M12 2 21 12l-9 10-9-10z",
        Die::D10 => "M12 2 22 9.5l-3.5 7L12 22l-6.5-5.5L2 9.5z",
        Die::D12 => "M12 2 22 9.5 18 21H6L2 9.5z",
        Die::D20 => "M12 2 21 7v10l-9 5-9-5V7z",
        Die::D100 => "M7 3.5h10L22 12l-5 8.5H7L2 12z",
    })
}

/// A minus, for a press that takes one away.
pub fn minus() -> web_sys::Element {
    outline("M6 12h12")
}

/// One path of the icon set, built outside a view.
fn outline(path_data: &str) -> web_sys::Element {
    use leptos::tachys::renderer::Rndr;
    const SVG: &str = "http://www.w3.org/2000/svg";
    let svg = Rndr::create_element("svg", Some(SVG));
    for (name, value) in [
        ("viewBox", "0 0 24 24"),
        ("fill", "none"),
        ("stroke", "currentColor"),
        ("stroke-width", "1.8"),
        ("stroke-linecap", "round"),
        ("stroke-linejoin", "round"),
        ("aria-hidden", "true"),
    ] {
        let _ = svg.set_attribute(name, value);
    }
    let path = Rndr::create_element("path", Some(SVG));
    let _ = path.set_attribute("d", path_data);
    let _ = path.set_attribute("vector-effect", "non-scaling-stroke");
    let _ = svg.append_child(&path);
    svg
}

/// The shell navigation icon for `label`.
pub fn nav(label: &'static str) -> impl IntoView {
    view! {
        <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8"
            stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
            {match label {
                "Home" => view! {
                    <path d="M3 10.5 12 3l9 7.5v9a1.5 1.5 0 0 1-1.5 1.5h-15A1.5 1.5 0 0 1 3 19.5z"/>
                    <path d="M9 21v-7h6v7"/>
                }.into_any(),
                "Books" => view! {
                    <path d="M12 6c-2-2-5-2.5-9-2v15c4-.5 7 0 9 2m0-15c2-2 5-2.5 9-2v15c-4-.5-7 0-9 2m0-15v15"/>
                }.into_any(),
                // A die: the Tools tab, for what a table looks up in play.
                "Tools" => view! {
                    <rect x="4" y="4" width="16" height="16" rx="3"/>
                    <path d="M8.5 8.5h.01M15.5 8.5h.01M12 12h.01M8.5 15.5h.01M15.5 15.5h.01"/>
                }.into_any(),
                _ => view! {
                    <circle cx="12" cy="12" r="3"/>
                    <path d="M19.4 13.5a7.7 7.7 0 0 0 0-3l2-1.5-2-3.5-2.4 1a8 8 0 0 0-2.6-1.5L14 2h-4l-.4 3a8 8 0 0 0-2.6 1.5l-2.4-1-2 3.5 2 1.5a7.7 7.7 0 0 0 0 3l-2 1.5 2 3.5 2.4-1a8 8 0 0 0 2.6 1.5l.4 3h4l.4-3a8 8 0 0 0 2.6-1.5l2.4 1 2-3.5z"/>
                }.into_any(),
            }}
        </svg>
    }
}

/// Open book with a bookmark for the original printing.
#[cfg(not(feature = "single-file"))]
pub fn original_text() -> impl IntoView {
    view! {
        <svg viewBox="0 0 24 24" width="18" height="18" fill="none" stroke="currentColor"
            stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
            <path d="M12 6Q7 3 2 5v14q5-2 10 1 5-3 10-1V5q-5-2-10 1v14"/>
            <path d="M16 4.5v8l2-1.5 2 1.5v-8"/>
        </svg>
    }
}
