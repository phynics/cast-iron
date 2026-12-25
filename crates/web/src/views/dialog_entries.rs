//! The history entries of a layer that covers the page: Quick search, and the full-screen dialog of
//! a tool.
//!
//! An open layer has one history entry over the page's own, and a step inside it has one more, so
//! Back closes one level at a time and the reader stays on the page (#971). A layer that closes by
//! a button goes back over its entries, so they never pile up.

use crate::{js, route};
use leptos::prelude::*;

/// How long a step back that the layer asked for can take. The browser reports it with `popstate`.
const STEP_MS: f64 = 1000.0;

#[derive(Clone, Copy)]
pub struct DialogEntries {
    /// The history state field that holds the level of an entry.
    field: &'static str,
    /// The fields of the page's entry that the layer's entries copy.
    keep: &'static [&'static str],
    /// Whether the layer belongs to one page: that page scrolls to what a save changed, and it
    /// removes the entry of a dialog that is gone, such as after a reload.
    of_page: bool,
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
    /// The entries of Quick search, which can open over every page.
    pub fn over_any_page(field: &'static str) -> Self {
        Self {
            field,
            keep: &[],
            of_page: false,
            levels: StoredValue::new(0),
            stepping: StoredValue::new(None),
            first: StoredValue::new(First::Own),
        }
    }

    /// The entries of the dialog of one tool. Create them with the page.
    pub fn of_tool(keep: &'static [&'static str]) -> Self {
        Self {
            keep,
            of_page: true,
            ..Self::over_any_page(route::DIALOG_FIELD)
        }
    }

    /// Says how many levels the layer shows now. The history follows.
    pub fn set(self, levels: u32) {
        self.levels.set_value(levels);
        self.follow();
    }

    /// Opens the layer with an entry of its own, also over an entry that a closed layer left.
    pub fn open_new(self) {
        self.set(route::layer_level(self.field) + 1);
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

    /// Whether Back from the current history entry closes a level of the open layer.
    pub fn holds_current(self) -> bool {
        let levels = self.levels.get_value();
        levels > 0 && route::layer_level(self.field) == levels
    }

    /// Ends the layer and leaves the history as it is, for a page that takes the entry over.
    pub fn forget(self) {
        self.levels.set_value(0);
        if self.of_page {
            route::browser_restores_scroll(true);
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
            if entry == 0 && self.of_page {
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
        if self.of_page {
            if route::layer_level(self.field) == 0 {
                route::browser_restores_scroll(true);
            }
            self.follow();
        }
        let popstate = window_event_listener(leptos::ev::popstate, move |_| {
            let own = self.is_stepping();
            self.stepping.set_value(None);
            let entry = route::layer_level(self.field);
            if own {
                self.follow();
            } else {
                match step(self.levels.get_value(), entry) {
                    Step::None => {}
                    Step::Push => {
                        self.levels.set_value(entry);
                        back_to(entry);
                    }
                    Step::Back(_) => {
                        if !forward() {
                            self.follow();
                        }
                    }
                }
            }
            if self.of_page && self.levels.get_value() == 0 {
                // The browser scrolls about now, if it does.
                request_animation_frame(|| route::browser_restores_scroll(true));
            }
        });
        on_cleanup(move || popstate.remove());
    }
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
