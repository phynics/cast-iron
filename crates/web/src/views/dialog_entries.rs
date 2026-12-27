//! The history entries of a layer that covers the page: a tool dialog or a phone panel.
//!
//! An open layer has one history entry over the page's own, and a step inside it has one more, so
//! Back closes one level at a time and the reader stays on the page (#971). A layer that closes by
//! a button goes back over its entries, so they never pile up.

use crate::{js, route};
use leptos::prelude::*;
use wasm_bindgen::JsCast;

/// How long a step back that the layer asked for can take. The browser reports it with `popstate`.
const STEP_MS: f64 = 1000.0;

#[derive(Clone, Copy)]
pub struct DialogEntries {
    /// The history state field that holds the level of an entry.
    field: &'static str,
    /// The fields of the page's entry that the layer's entries copy.
    keep: &'static [&'static str],
    /// How many levels the layer shows. Zero is closed.
    levels: StoredValue<u32>,
    /// When the layer asked for a step back that the browser has yet to report.
    stepping: StoredValue<Option<f64>>,
    first: StoredValue<First>,
}

/// What the first level stands on.
#[derive(Clone, Copy, PartialEq)]
enum First {
    /// An entry of its own, over that of the page.
    Own,
    /// The entry of the page: another page opened this one for the layer, and Back returns there.
    Page,
    /// The same, and the layer closes by a button: the entry goes to the page, which stays.
    Left,
}

/// What brings the history to the level that the layer shows.
#[derive(Debug, PartialEq)]
enum Step {
    None,
    Push,
    Back(u32),
}

fn step(shown: u32, entry: u32) -> Step {
    match entry.checked_sub(shown) {
        None => Step::Push,
        Some(0) => Step::None,
        Some(over) => Step::Back(over),
    }
}

impl DialogEntries {
    /// The entries of the dialog of one tool. Create them with the page.
    pub fn of_tool(keep: &'static [&'static str]) -> Self {
        Self::new(route::DIALOG_FIELD, keep)
    }

    fn new(field: &'static str, keep: &'static [&'static str]) -> Self {
        Self {
            field,
            keep,
            levels: StoredValue::new(0),
            stepping: StoredValue::new(None),
            first: StoredValue::new(First::Own),
        }
    }

    /// Says how many levels the layer shows now. The history follows.
    pub fn set(self, levels: u32) {
        self.levels.set_value(levels);
        self.follow();
    }

    /// Makes the entry of the page the first level. Call it before the layer opens.
    pub fn take_page(self) {
        route::take_entry_for_layer(self.field);
        self.first.set_value(First::Page);
    }

    /// The layer is about to close by a button, and the page stays also when its entry was the first
    /// level.
    pub fn keep_page(self) {
        if self.first.get_value() == First::Page {
            self.first.set_value(First::Left);
        }
    }

    fn is_stepping(self) -> bool {
        self.stepping
            .get_value()
            .is_some_and(|since| js::now_ms() - since < STEP_MS)
    }

    fn follow(self) {
        if self.is_stepping() {
            // `popstate` comes back here.
            return;
        }
        let shown = self.levels.get_value();
        let mut entry = route::layer_level(self.field);
        if shown == 0 && self.first.get_value() == First::Left && entry > 0 {
            entry -= 1;
            if entry == 0 {
                self.first.set_value(First::Own);
                route::leave_entry_to_page(self.field);
            }
        }
        while step(shown, entry) == Step::Push {
            if entry == 0 {
                // The page must not jump back from what a save scrolled to.
                route::browser_restores_scroll(false);
            }
            entry += 1;
            if !route::push_layer_entry(self.field, entry, self.keep) {
                return;
            }
        }
        if let Step::Back(steps) = step(shown, entry) {
            self.stepping.set_value(Some(js::now_ms()));
            route::go_back_by(steps);
        }
    }

    /// Follows Back and Forward while the component is mounted. `back_to` closes the levels above
    /// the one it gets. `forward` can open the layer again on an entry that it left, and returns
    /// false when the reader is to stay where they are.
    pub fn watch(self, back_to: impl Fn(u32) + 'static, forward: impl Fn() -> bool + 'static) {
        self.listen(
            Box::new(move |level, own| {
                if !own {
                    back_to(level);
                }
            }),
            Box::new(forward),
        );
    }

    // A tool has already handled its own close. A panel can still have a link to follow
    // when its requested step back arrives. Both share the guard against a second step.
    fn listen(self, back_to: Box<dyn Fn(u32, bool)>, forward: Box<dyn Fn() -> bool>) {
        if self.field == route::DIALOG_FIELD && route::layer_level(self.field) == 0 {
            route::browser_restores_scroll(true);
        }
        // The entry of a dialog that is gone, such as after a reload, goes.
        self.follow();
        let popstate = window_event_listener(leptos::ev::popstate, move |_| {
            let own = self.is_stepping();
            self.stepping.set_value(None);
            let entry = route::layer_level(self.field);
            if own {
                self.follow();
                if entry == 0 && self.levels.get_value() == 0 {
                    back_to(entry, true);
                }
            } else {
                match step(self.levels.get_value(), entry) {
                    Step::None => {}
                    Step::Push => {
                        self.levels.set_value(entry);
                        back_to(entry, false);
                    }
                    Step::Back(_) => {
                        if !forward() {
                            self.follow();
                        }
                    }
                }
            }
            if self.levels.get_value() == 0 {
                // The browser scrolls about now, if it does.
                request_animation_frame(|| route::browser_restores_scroll(true));
            }
        });
        on_cleanup(move || popstate.remove());
    }
}

pub(super) const INSTALL_GUIDE: &str = "install-guide";

/// The page index can cover the cart. When both are open, the cart owns the last step
/// back to the page and must finish any jump the index started.
#[derive(Clone, Copy)]
struct CartPanel {
    open: RwSignal<bool>,
    link: StoredValue<Option<String>>,
}

/// A panel has one entry on a phone. A link in it leaves from the page underneath, so a
/// subsequent Back goes straight to the old place. The install dialog restores its own opener.
pub(super) fn phone_panel(
    open: RwSignal<bool>,
    field: &'static str,
) -> impl Fn(web_sys::MouseEvent) + Copy {
    let wide = super::util::at_least_64rem();
    let current = route::use_route();
    let link = StoredValue::new(None::<String>);
    let cart = if field == super::cart::BAR_ID {
        provide_context(CartPanel { open, link });
        None
    } else {
        use_context::<CartPanel>()
    };
    // Reload or Back from another page can mount the cart on its edited entry. Treat
    // that as an open session too. A later Forward to an expired entry is not one.
    let editing = StoredValue::new(field == super::cart::BAR_ID && route::layer_level(field) > 0);
    // Sections and Install can cover an open cart.
    let entries = DialogEntries::new(field, &[super::cart::BAR_ID]);
    let returned = move |_, own: bool| {
        if !own {
            open.set(false);
        }
        let target = link.try_update_value(Option::take).flatten();
        let carry_edits = editing.try_update_value(std::mem::take).unwrap_or_default();
        if !route::is_current_arrival() {
            return;
        }
        // Removing an archetype replaces the address while the cart is open. Keep those
        // edits on the page entry before hashchange can bring the old picks back.
        if carry_edits {
            let address = current.with_untracked(|route| route.href());
            if address != route::current_hash()
                && let Ok(history) = window().history()
            {
                route::replace_url_keeping_state(&history, &address);
            }
        }
        if let Some(hash) = target {
            if let Some(cart) = cart
                && cart.open.get_untracked()
            {
                cart.link.set_value(Some(hash));
                cart.open.set(false);
                return;
            }
            // Setting location.hash inside popstate can synchronously fire another popstate.
            let target = route::Route::parse(&hash);
            let from = current.get_untracked();
            if from != target {
                route::push(&target);
            }
            // Repeating a link or changing only a trait filter has no arrival scroll.
            // A cart link still asks to focus the named heading.
            if from == target || from.only_cart_differs(&target) {
                request_animation_frame(move || {
                    if let Some(anchor) = target.anchor() {
                        route::scroll_to_anchor_with(&anchor, true);
                    } else if let Some(section) = target.section() {
                        route::scroll_to_section(section);
                    } else {
                        route::scroll_to_top();
                    }
                });
            }
        } else if !own && field != INSTALL_GUIDE {
            super::filter_menu::focus_without_scroll(field);
        }
    };
    entries.listen(Box::new(returned), Box::new(|| false));
    super::util::effect(move || {
        let shown = open.get();
        if shown && wide.get() {
            // A phone bar has become a desktop column. Install has no desktop column.
            if field != INSTALL_GUIDE {
                open.set(false);
            }
            entries.set(0);
        } else {
            if shown && field == super::cart::BAR_ID {
                editing.set_value(true);
            }
            entries.set(u32::from(shown));
        }
    });

    let follow = move |event: web_sys::MouseEvent, selector: &str| {
        // A row may already have closed the panel before this click bubbles up. Its
        // history entry still owns the click until the browser reports the step back.
        if super::spellcasting::plain_click(&event)
            && let Some(element) = event
                .target()
                .and_then(|e| e.dyn_into::<web_sys::Element>().ok())
            && let Ok(Some(anchor)) = element.closest(selector)
            && route::layer_level(field) > 0
            && (field != super::cart::BAR_ID
                || route::layer_level(super::page_index::BUTTON_ID) == 0)
            && let Some(href) = anchor.get_attribute("href")
        {
            event.prevent_default();
            link.set_value(Some(href));
            open.set(false);
        }
    };
    // Leaving via a primary tab must also consume the panel entry. Otherwise that
    // expired entry blocks Forward to the tab after returning to this page.
    if field != INSTALL_GUIDE {
        let tab = window_event_listener(leptos::ev::click, move |event| {
            if open.get_untracked() || entries.is_stepping() {
                follow(event, "a.nav-link[href]");
            }
        });
        on_cleanup(move || tab.remove());
    }
    move |event| follow(event, "a[href]")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_history_follows_the_levels_that_the_layer_shows() {
        assert_eq!(step(0, 0), Step::None);
        assert_eq!(step(1, 0), Step::Push);
        assert_eq!(step(2, 1), Step::Push);
        assert_eq!(step(2, 2), Step::None);
        // The second level closes, and then the layer.
        assert_eq!(step(1, 2), Step::Back(1));
        assert_eq!(step(0, 1), Step::Back(1));
        // Escape or a save closes both at once.
        assert_eq!(step(0, 2), Step::Back(2));
    }
}
