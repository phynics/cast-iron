//! Small helpers shared by views.

use crate::route::{LatePart, Route, late_part};
use crate::single_file::{APP_NAME, SINGLE_FILE};
use cast_iron_schema::{EntryKind, RelationLabel};
use leptos::prelude::*;
use leptos::task::spawn_local;
use send_wrapper::SendWrapper;
use std::future::Future;
use std::ops::Deref;
use std::rc::Rc;
use wasm_bindgen::JsCast;

/// An `Rc` that reactive closures may capture. Leptos asks closures in views to be `Send + Sync`;
/// the browser runs this app on one thread, so the wrapper never panics. `Library` does the same.
pub struct Shared<T>(SendWrapper<Rc<T>>);

impl<T> Shared<T> {
    pub fn new(value: T) -> Self {
        Self(SendWrapper::new(Rc::new(value)))
    }

    pub fn from_rc(value: Rc<T>) -> Self {
        Self(SendWrapper::new(value))
    }
}

impl<T> Clone for Shared<T> {
    fn clone(&self) -> Self {
        Self(self.0.clone())
    }
}

impl<T: Default> Default for Shared<T> {
    fn default() -> Self {
        Self::new(T::default())
    }
}

impl<T> Deref for Shared<T> {
    type Target = T;
    fn deref(&self) -> &T {
        &self.0
    }
}

/// Keeps the current link of a row that scrolls sideways in sight, now and whenever `track` says
/// that another one is current: an address can open a part whose link is out of sight.
pub fn reveal_current(row: NodeRef<leptos::html::Ul>, track: impl Fn() + 'static) {
    effect(move || {
        track();
        request_animation_frame(move || {
            if let Some(row) = row.try_get_untracked().flatten()
                && let Ok(Some(link)) = row.query_selector("a[aria-current]")
                && let Some(link) = link.dyn_ref::<web_sys::HtmlElement>()
            {
                reveal_link(&row, link);
            }
        });
    });
}

/// The positioned row is the offset parent of each link. Leave page scrolling to the browser.
pub fn reveal_link(row: &web_sys::HtmlElement, link: &web_sys::HtmlElement) {
    let left = link.offset_left();
    let right = left + link.offset_width();
    if left < row.scroll_left() || right > row.scroll_left() + row.client_width() {
        row.set_scroll_left(left - (row.client_width() - link.offset_width()) / 2);
    }
}

/// Runs a future once and exposes its result: `None` while loading. Works for results that are
/// not `Send`, such as `Rc` values, because the signal is local to the browser thread. Back and
/// Forward keep the page at its place until the result is drawn (see [`crate::route::LatePart`]).
pub fn local_resource<T: 'static>(
    future: impl Future<Output = T> + 'static,
) -> ReadSignal<Option<T>, LocalStorage> {
    let (read, write) = signal_local(None::<T>);
    let part = late_part();
    spawn_local(async move {
        write.try_set(Some(future.await));
        drop(part);
    });
    read
}

/// A search that takes at most this long, with the drawing of its rows, is done before a fast typist
/// presses the next key. It runs on every key press, so that its results come with the letter. A
/// slower one waits for a pause in the typing, so that it holds up no key.
const FAST_SEARCH_MS: f64 = 120.0;

/// The pause between a key press and its search, after a search that took `last_ms`: `short` after a
/// fast one, else `long`.
pub fn typing_pause(last_ms: f64, short: u32, long: u32) -> u32 {
    if last_ms <= FAST_SEARCH_MS {
        short
    } else {
        long
    }
}

/// How many of the `all` parts of a long list are drawn: one more in each frame, so that the first
/// screen does not wait for the rest. `whole` draws them at once, for a page that has to be as high
/// as it was before it can scroll to its place.
pub fn drawn_in_frames(all: usize, whole: bool) -> RwSignal<usize> {
    fn next(drawn: RwSignal<usize>, all: usize, part: LatePart) {
        request_animation_frame(move || {
            // A list that is gone has no signal to update.
            let now = drawn.try_update(|drawn| {
                *drawn += 1;
                *drawn
            });
            if now.is_some_and(|now| now < all) {
                next(drawn, all, part);
            } else {
                // The last rows are there, or the list is gone.
                drop(part);
            }
        });
    }
    let drawn = RwSignal::new(if whole { all } else { 1 });
    if !whole && all > 1 {
        next(drawn, all, late_part());
    }
    drawn
}

/// Runs `run` as an effect: once on the next tick, then again when a signal it read changes.
///
/// `Effect::new` is generic over the closure, so each call site compiles its own copy of the
/// effect's task. This boxes the closure first, and every caller shares one copy
/// (docs/decisions/2026-11-22-wasm-cuts-without-a-speed-cost.md).
pub fn effect(run: impl FnMut() + 'static) {
    effect_boxed(Box::new(run));
}

fn effect_boxed(mut run: Box<dyn FnMut()>) {
    Effect::new(move |_: Option<()>| run());
}

/// Scrolls the page, and any box that scrolls inside it, by the least that shows the element. An
/// element that is in view does not move.
pub fn scroll_nearest(element: &web_sys::Element) {
    let options = web_sys::ScrollIntoViewOptions::new();
    options.set_block(web_sys::ScrollLogicalPosition::Nearest);
    element.scroll_into_view_with_scroll_into_view_options(&options);
}

/// True while the viewport is at least 64 rem wide (the side-panel breakpoint of the stylesheet).
pub fn at_least_64rem() -> ReadSignal<bool> {
    matches_media("(min-width: 64rem)")
}

/// Whether the media query holds. It is read on load and followed while the owner lives.
pub fn matches_media(query: &str) -> ReadSignal<bool> {
    use wasm_bindgen::closure::Closure;
    let (wide, set_wide) = signal(false);
    let Some(query) = web_sys::window().and_then(|w| w.match_media(query).ok().flatten()) else {
        return wide;
    };
    set_wide.set(query.matches());
    let watched = query.clone();
    let callback =
        Closure::<dyn FnMut()>::new(move || set_wide.set(watched.matches())).into_js_value();
    let _ = query.add_event_listener_with_callback("change", callback.unchecked_ref());
    // `on_cleanup` needs a `Send + Sync` closure; the values stay on this thread.
    let query = SendWrapper::new(query);
    let callback = SendWrapper::new(callback);
    on_cleanup(move || {
        let _ = query.remove_event_listener_with_callback("change", callback.unchecked_ref());
    });
    wide
}

/// The `Kind · Book` line of a row. An entry that is in no book (a topic page) shows its kind alone.
pub fn kind_and_book(kind: &str, book: Option<&str>) -> String {
    match book {
        Some(book) => format!("{kind} · {book}"),
        None => kind.to_string(),
    }
}

/// Singular display name of a kind, for chips and result lines.
pub fn kind_name(kind: EntryKind) -> &'static str {
    match kind {
        EntryKind::Rule => "Rule",
        EntryKind::Spell => "Spell",
        EntryKind::Feat => "Feat",
        EntryKind::Creature => "Creature",
        EntryKind::Item => "Item",
        EntryKind::Class => "Class",
        EntryKind::PrestigeClass => "Prestige class",
        EntryKind::Race => "Race",
        EntryKind::Skill => "Skill",
        EntryKind::Affliction => "Affliction",
        EntryKind::Trap => "Trap",
        EntryKind::Haunt => "Haunt",
        EntryKind::Deity => "Deity",
        EntryKind::Template => "Template",
        EntryKind::Trait => "Trait",
        EntryKind::RacialTrait => "Racial trait",
        EntryKind::Archetype => "Archetype",
        EntryKind::ClassOption => "Class option",
    }
}

/// The `Kind · Book` line of a row that is an add-on: the add-on's label stands where the
/// entry's kind would. Unknown labels cannot come from a validated library.
pub fn addon_name(label: RelationLabel) -> &'static str {
    match label {
        RelationLabel::Mythic => "Mythic",
        RelationLabel::Stamina => "Stamina",
        RelationLabel::Changes => "Changes",
        RelationLabel::Alternate
        | RelationLabel::Merged
        | RelationLabel::Or
        | RelationLabel::Removed => "Add-on",
    }
}

/// How an add-on's own page names its base in the metadata line. `book` is the add-on's own
/// publication title, which only a `changes` add-on puts inside the phrase. `None` for a label
/// this app does not yet phrase, so the line never invents a sentence.
pub fn addon_base_phrase(label: RelationLabel, book: &str) -> Option<String> {
    match label {
        RelationLabel::Mythic => Some("Mythic version of".to_string()),
        RelationLabel::Stamina => Some("Stamina rules for".to_string()),
        RelationLabel::Changes => Some(format!("Changes {book} makes to")),
        RelationLabel::Alternate
        | RelationLabel::Merged
        | RelationLabel::Or
        | RelationLabel::Removed => None,
    }
}

/// Reviewed navigation labels. Canonical titles and rich rule content remain verbatim.
pub fn section_label(title: &str) -> String {
    match title {
        "Actions In Combat" => "Actions in Combat",
        "Big And Little Creatures In Combat" => "Big and Little Creatures in Combat",
        _ => title,
    }
    .to_string()
}

/// Both editions can verify the library. Only the installed app can update it in place.
pub fn verify_link() -> AnyView {
    view! { <a href=Route::About.href()>{crate::ui_language::label("Verify library in About", "Bibliothek unter „Über Cast Iron“ prüfen")}</a> }.into_any()
}

pub fn update_link() -> AnyView {
    let label = if SINGLE_FILE {
        crate::ui_language::label(
            "Look for a newer file in About",
            "Unter „Über Prepared Cast Iron“ nach einer neueren Datei suchen",
        )
    } else {
        crate::ui_language::label(
            "Check now for updates in About",
            "Unter „Über Cast Iron“ nach Updates suchen",
        )
    };
    view! { <a href=Route::About.href()>{label}</a> }.into_any()
}

/// The manifest lacks a feature that a newer library may have.
pub fn old_library(message: (&'static str, &'static str)) -> AnyView {
    view! { <p class="notice">{crate::ui_language::label(message.0, message.1)}</p><p>{update_link()}</p> }.into_any()
}

/// A file the manifest promised could not be read.
pub fn library_error(message: (&'static str, &'static str), detail: String) -> AnyView {
    view! {
        <p class="error" role="alert">{crate::ui_language::label(message.0, message.1)}</p>
        <p>{verify_link()}</p>
        {recovery_details(detail)}
    }
    .into_any()
}

pub fn unreadable(detail: String) -> AnyView {
    library_error(
        (crate::library::UNREADABLE, crate::library::UNREADABLE_DE),
        detail,
    )
}

/// The engine's own text for a bug report, behind a closed disclosure under a recovery message.
pub fn recovery_details(text: String) -> impl IntoView {
    view! {
        <details class="recovery-details">
            <summary>{super::icons::chevron_right("disclosure-chevron")}{crate::ui_language::label("Details for a bug report", "Details für einen Fehlerbericht")}</summary>
            <p class="muted"><code lang="en">{text}</code></p>
        </details>
    }
}

/// Sets `document.title`. Every screen calls this so that history entries read well.
pub fn set_title(title: &str) {
    if let Some(document) = web_sys::window().and_then(|w| w.document()) {
        document.set_title(&if title.is_empty() {
            APP_NAME.to_string()
        } else {
            format!("{title} · {APP_NAME}")
        });
    }
}

/// The first letter of a title for A to Z grouping: an uppercase ASCII letter, else `#`.
pub fn group_letter(title: &str) -> char {
    title
        .chars()
        .find(|c| c.is_alphanumeric())
        .map(|c| c.to_ascii_uppercase())
        .filter(char::is_ascii_uppercase)
        .unwrap_or('#')
}

/// Case-insensitive sort key for titles.
pub fn sort_key(title: &str) -> String {
    title.to_lowercase()
}

fn count_noun(n: usize) -> &'static str {
    if n == 1 { "entry" } else { "entries" }
}

/// The line above a source page's kind groups. It counts the active entries those groups list.
pub fn active_count_line(n: usize) -> String {
    format!(
        "{} {} in your active books",
        crate::fmt::count(n),
        count_noun(n)
    )
}

/// The two events of one return to the page arrive within this time.
const SAME_RETURN_MS: f64 = 200.0;

/// Whether an event is a new return, after one that ran at `last`. `None` since the page was left.
fn is_new_return(last: Option<f64>, now: f64) -> bool {
    last.is_none_or(|last| now - last > SAME_RETURN_MS)
}

/// Runs `run` once each time the reader comes back to the page: the window gets the focus, as
/// between two windows side by side, or the page is visible again. Leaving runs nothing. The
/// listeners go with the owner.
pub fn on_return(run: impl Fn() + 'static) {
    let run = std::rc::Rc::new(run);
    let last = std::rc::Rc::new(std::cell::Cell::new(None));
    let back = {
        let (run, last) = (run.clone(), last.clone());
        move || {
            let now = crate::js::now_ms();
            if is_new_return(last.replace(Some(now)), now) {
                run();
            }
        }
    };
    let focused = back.clone();
    let focus = window_event_listener(leptos::ev::focus, move |_| focused());
    let left = last.clone();
    let blur = window_event_listener(leptos::ev::blur, move |_| left.set(None));
    // It fires on the document and bubbles to the window.
    let visibility = window_event_listener_untyped("visibilitychange", move |_| {
        let hidden = web_sys::window()
            .and_then(|window| window.document())
            .is_some_and(|document| document.hidden());
        if hidden {
            last.set(None);
        } else {
            back();
        }
    });
    on_cleanup(move || {
        focus.remove();
        blur.remove();
        visibility.remove();
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_two_events_of_one_return_run_once_and_a_later_return_runs_again() {
        assert!(is_new_return(None, 0.0));
        assert!(!is_new_return(Some(0.0), 1.0));
        assert!(is_new_return(Some(0.0), SAME_RETURN_MS + 1.0));
    }

    #[test]
    fn only_a_slow_search_waits_for_the_next_key() {
        assert_eq!(typing_pause(0.0, 0, 100), 0);
        assert_eq!(typing_pause(FAST_SEARCH_MS, 40, 80), 40);
        assert_eq!(typing_pause(FAST_SEARCH_MS + 1.0, 40, 80), 80);
    }

    #[test]
    fn a_row_of_no_book_shows_its_kind_alone() {
        assert_eq!(
            kind_and_book("Rule", Some("Ultimate Combat")),
            "Rule · Ultimate Combat"
        );
        assert_eq!(kind_and_book("Rule", None), "Rule");
    }

    #[test]
    fn count_lines_say_which_set_they_count() {
        assert_eq!(active_count_line(12), "12 entries in your active books");
        assert_eq!(
            active_count_line(31106),
            "31,106 entries in your active books"
        );
        assert_eq!(active_count_line(1), "1 entry in your active books");
        assert_eq!(active_count_line(0), "0 entries in your active books");
    }

    #[test]
    fn letters_group_titles() {
        assert_eq!(group_letter("Fireball"), 'F');
        assert_eq!(group_letter("  acid arrow"), 'A');
        assert_eq!(group_letter("1st Level"), '#');
        assert_eq!(group_letter("(Special)"), 'S');
        assert_eq!(group_letter("Éclair"), '#');
    }

    #[test]
    fn an_add_on_names_its_label_and_its_base_phrase() {
        assert_eq!(addon_name(RelationLabel::Stamina), "Stamina");
        assert_eq!(addon_name(RelationLabel::Mythic), "Mythic");
        assert_eq!(addon_name(RelationLabel::Changes), "Changes");
        assert_eq!(
            addon_base_phrase(RelationLabel::Stamina, "Pathfinder Unchained").as_deref(),
            Some("Stamina rules for")
        );
        assert_eq!(
            addon_base_phrase(RelationLabel::Mythic, "Mythic Adventures").as_deref(),
            Some("Mythic version of")
        );
        // A third-party change names its own book inside the phrase.
        assert_eq!(
            addon_base_phrase(
                RelationLabel::Changes,
                "The Elephant in the Room: Feat Taxes in Pathfinder"
            )
            .as_deref(),
            Some("Changes The Elephant in the Room: Feat Taxes in Pathfinder makes to")
        );
        // A label that is not an add-on label leaves the metadata line alone.
        for label in [
            RelationLabel::Alternate,
            RelationLabel::Merged,
            RelationLabel::Or,
            RelationLabel::Removed,
        ] {
            assert_eq!(addon_base_phrase(label, "Any Book"), None);
            assert_eq!(addon_name(label), "Add-on");
        }
    }
}
