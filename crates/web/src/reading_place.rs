//! Where the reader is in a long entry, for Continue reading (#921).
//!
//! A place names the nearest heading above the top of the view, the block after it that the top of
//! the view cuts, and how much of that block is above the top. It holds no pixels, so it means the
//! same text at another text size or width. A library update can remove a heading, so a place also
//! names a few headings before it. The choice and the search are arithmetic on [`Page`]; the rest
//! of this module reads the page and keeps the place of the entry on screen.
//!
//! Scrolling writes nothing. The place goes to the store when the reader leaves the entry and when
//! the app goes to the background. A page that closes has no time for the store, whose writes need
//! the page to live on, so it leaves the place in `localStorage` and the next start stores it.

use crate::route;
use crate::store;
use cast_iron_schema::EntryId;
use leptos::prelude::*;
use serde::{Deserialize, Serialize};
use std::cell::{Cell, RefCell};

/// How many headings a place names. The nearest is the place; the others are the way back when a
/// library update has removed it.
const HEADINGS: usize = 8;

/// An entry that is scrolled by less than this share of the view is at its top. An entry that fits
/// on about one screen cannot scroll further, so it has no place either.
const NEAR_TOP: f64 = 0.5;

/// The unit of [`Place::share`].
const WHOLE: f64 = 10_000.0;

/// A place in the text of an entry.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Place {
    /// The DOM ids of the headings at and above the place, nearest first. Empty for a place above
    /// the first heading.
    pub headings: Vec<String>,
    /// The block, counted from the nearest heading (which is 0), or from the start of the text.
    pub block: usize,
    /// How much of the block is above the top of the view, in ten-thousandths.
    pub share: u32,
}

/// One block of the entry's text as it is laid out.
#[derive(Debug, Clone, PartialEq)]
struct Piece {
    /// The id of the heading, when the block is one.
    heading: Option<String>,
    /// The top in the document, in pixels.
    top: f64,
    height: f64,
}

/// The layout of an entry page, in pixels.
#[derive(Debug, Clone, PartialEq)]
struct Page {
    pieces: Vec<Piece>,
    /// How much of the top of the view the sticky bars cover.
    covered: f64,
    /// The height of the view.
    view: f64,
    /// The furthest that the page scrolls.
    end: f64,
}

impl Page {
    fn is_near_top(&self, y: f64) -> bool {
        y < (self.view - self.covered) * NEAR_TOP
    }

    /// The place at the scroll offset `y`, or `None` for the top.
    fn place_at(&self, y: f64) -> Option<Place> {
        if self.is_near_top(y) {
            return None;
        }
        let line = y + self.covered;
        let at = self.pieces.iter().rposition(|piece| piece.top <= line)?;
        let piece = &self.pieces[at];
        let share = if piece.height > 0.0 {
            ((line - piece.top) / piece.height).min(1.0)
        } else {
            0.0
        };
        let above = &self.pieces[..=at];
        let nearest = above.iter().rposition(|piece| piece.heading.is_some());
        Some(Place {
            headings: above
                .iter()
                .rev()
                .filter_map(|piece| piece.heading.clone())
                .take(HEADINGS)
                .collect(),
            block: at - nearest.unwrap_or(0),
            share: (share * WHOLE) as u32,
        })
    }

    /// The scroll offset of `place`. `None` is the top: none of its headings is left, or the place
    /// is near the top in this layout.
    fn offset_of(&self, place: &Place) -> Option<f64> {
        let line = if place.headings.is_empty() {
            self.line_in(0, place)?
        } else {
            place.headings.iter().enumerate().find_map(|(n, wanted)| {
                let at = self
                    .pieces
                    .iter()
                    .position(|piece| piece.heading.as_ref() == Some(wanted))?;
                if n == 0 {
                    self.line_in(at, place)
                } else {
                    Some(self.pieces[at].top)
                }
            })?
        };
        let y = (line - self.covered).min(self.end);
        (!self.is_near_top(y)).then_some(y)
    }

    /// The line of `place` in the part of the text that starts at the piece `start` and ends before
    /// the next heading. A part that has lost blocks since ends the search at its own end.
    fn line_in(&self, start: usize, place: &Place) -> Option<f64> {
        let first = self.pieces.get(start)?;
        let mut last = first;
        let mut steps = 0;
        for piece in &self.pieces[start + 1..] {
            if steps == place.block || piece.heading.is_some() {
                break;
            }
            last = piece;
            steps += 1;
        }
        let share = if steps == place.block {
            f64::from(place.share) / WHOLE
        } else {
            1.0
        };
        Some(last.top + last.height * share)
    }
}

/// Reads the layout of the entry on screen. `None` when no entry text is in the document.
fn measure() -> Option<Page> {
    let window = web_sys::window()?;
    let document = window.document()?;
    let text = document
        .query_selector("article.entry > .rich")
        .ok()
        .flatten()?;
    let y = window.scroll_y().ok()?;
    let children = text.children();
    let pieces = (0..children.length())
        .filter_map(|index| children.item(index))
        .filter(|child| !child.has_attribute("data-reading-place-ignore"))
        .map(|child| {
            let rect = child.get_bounding_client_rect();
            // A feature's heading sits in a row with its level.
            let heading = if child.id().starts_with("h-") {
                Some(child.id())
            } else {
                child
                    .query_selector("[id^=\"h-\"]")
                    .ok()
                    .flatten()
                    .map(|heading| heading.id())
            };
            Piece {
                heading,
                top: rect.top() + y,
                height: rect.height(),
            }
        })
        .collect();
    let view = window.inner_height().ok()?.as_f64()?;
    let height = document.document_element()?.scroll_height();
    Some(Page {
        pieces,
        covered: crate::views::option_list::covered_to(),
        view,
        end: (f64::from(height) - view).max(0.0),
    })
}

/// The scroll offset of `place` on the page that is on screen, or `None` for the top.
pub fn offset_of(place: &Place) -> Option<f64> {
    measure()?.offset_of(place)
}

/// The entry on screen that has a continue point.
#[derive(Clone, Serialize, Deserialize)]
struct Reading {
    source: String,
    entry_id: EntryId,
    place: Option<Place>,
}

/// The `localStorage` key of the [`Reading`] that a page left when it closed.
const CLOSED_KEY: &str = "cast-iron.reading-place";

thread_local! {
    static READING: RefCell<Option<Reading>> = const { RefCell::new(None) };
    /// The version of the library that the Reader shows.
    static VERSION: RefCell<String> = const { RefCell::new(String::new()) };
    /// The scroll offset of the entry on screen. On Back the browser scrolls before the page
    /// changes, so the offset of the window is not always the reader's. `None` until the page has
    /// been away from its top: a visit without reading, such as a reload, keeps the stored place.
    static READ_AT: Cell<Option<f64>> = const { Cell::new(None) };
}

/// Starts to follow an entry that has just recorded its continue point. It ends with the page.
pub fn follow(source: String, entry_id: EntryId) {
    if crate::single_file::storage_off() {
        return;
    }
    READING.set(Some(Reading {
        source,
        entry_id,
        place: None,
    }));
    READ_AT.set(None);
    // A page that opens where the page before it was scrolled to gets no scroll event.
    request_animation_frame(|| {
        request_animation_frame(|| {
            if route::has_arrived() {
                scrolled(route::scrolled_to());
            }
        });
    });
    on_cleanup(|| {
        save();
        READING.set(None);
    });
}

/// Notes the offset of the page on screen, in memory only.
pub fn scrolled(y: f64) {
    if y > 1.0 || READ_AT.get().is_some() {
        READ_AT.set(Some(y));
    }
}

/// The entry on screen with the place that the reader is at, if one is followed.
fn current() -> Option<Reading> {
    let mut reading = READING.with_borrow(Clone::clone)?;
    reading.place = measure()?.place_at(READ_AT.get()?);
    Some(reading)
}

fn storage() -> Option<web_sys::Storage> {
    web_sys::window()?.local_storage().ok().flatten()
}

fn record(reading: Reading) {
    let version = VERSION.with_borrow(Clone::clone);
    leptos::task::spawn_local(async move {
        let _ =
            store::record_place(&reading.source, &reading.entry_id, reading.place, &version).await;
    });
}

/// Writes the place of the entry on screen, if one is followed.
pub fn save() {
    if let Some(reading) = current() {
        // The one from the last time that the app was hidden is older.
        if let Some(storage) = storage() {
            let _ = storage.remove_item(CLOSED_KEY);
        }
        record(reading);
    }
}

/// Leaves the place for the next start. It is done when it returns, which no database write is.
fn leave_for_next_start() {
    if let Some(reading) = current()
        && let Some(storage) = storage()
        && let Ok(text) = serde_json::to_string(&reading)
    {
        let _ = storage.set_item(CLOSED_KEY, &text);
    }
}

/// Saves the place when the app goes to the background or the page closes, and stores the one that
/// the last page left when it closed. Neither event comes when the system ends the app at once;
/// the place is then the one from the last time.
pub fn install(version: &str) {
    // Prepared can still read with damaged metadata. Keep the last good
    // position for the next start that can store it.
    if crate::single_file::storage_off() {
        return;
    }
    VERSION.set(version.to_string());
    if let Some(storage) = storage()
        && let Ok(Some(left)) = storage.get_item(CLOSED_KEY)
    {
        let _ = storage.remove_item(CLOSED_KEY);
        if let Ok(reading) = serde_json::from_slice(left.as_bytes()) {
            record(reading);
        }
    }
    let hidden = window_event_listener_untyped("visibilitychange", |_| {
        if document().visibility_state() == web_sys::VisibilityState::Hidden {
            save();
            // A page that closes is hidden too, before or after `pagehide`.
            leave_for_next_start();
        }
    });
    let closed = window_event_listener_untyped("pagehide", |_| leave_for_next_start());
    on_cleanup(move || {
        hidden.remove();
        closed.remove();
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A page of 600 px views with a 100 px bar. Each block is `(heading id or "", height)`.
    fn page(blocks: &[(&str, f64)]) -> Page {
        let mut top = 200.0;
        let pieces = blocks
            .iter()
            .map(|(id, height)| {
                let piece = Piece {
                    heading: (!id.is_empty()).then(|| id.to_string()),
                    top,
                    height: *height,
                };
                top += height;
                piece
            })
            .collect();
        Page {
            pieces,
            covered: 100.0,
            view: 600.0,
            end: (top + 300.0 - 600.0).max(0.0),
        }
    }

    fn long() -> Page {
        page(&[
            ("", 400.0),
            ("h-a", 50.0),
            ("", 400.0),
            ("", 600.0),
            ("h-b", 50.0),
            ("", 1000.0),
        ])
    }

    /// The same text with every height changed by a factor of its own.
    fn larger() -> Page {
        page(&[
            ("", 900.0),
            ("h-a", 100.0),
            ("", 800.0),
            ("", 1500.0),
            ("h-b", 100.0),
            ("", 2400.0),
        ])
    }

    #[test]
    fn a_place_is_the_same_text_in_another_layout() {
        // The top of the view is at 1350: 300 of the 600 px of the second block after `a`.
        let place = long().place_at(1250.0).unwrap();
        assert_eq!(place.headings, ["h-a"]);
        assert_eq!((place.block, place.share), (2, 5000));
        assert_eq!(long().offset_of(&place), Some(1250.0));
        // 200 + 900 + 100 + 800 is the top of that block; half of it is 750.
        assert_eq!(larger().offset_of(&place), Some(2000.0 + 750.0 - 100.0));
    }

    #[test]
    fn a_place_above_the_first_heading_counts_from_the_start_of_the_text() {
        let place = long().place_at(400.0).unwrap();
        assert!(place.headings.is_empty());
        assert_eq!((place.block, place.share), (0, 7500));
        assert_eq!(larger().offset_of(&place), Some(200.0 + 675.0 - 100.0));
    }

    #[test]
    fn a_removed_heading_opens_at_the_nearest_earlier_one_and_then_at_the_top() {
        let place = long().place_at(1900.0).unwrap();
        assert_eq!(place.headings, ["h-b", "h-a"]);
        let without_b = page(&[("", 400.0), ("h-a", 50.0), ("", 400.0), ("", 2000.0)]);
        assert_eq!(without_b.offset_of(&place), Some(500.0));
        let without_both = page(&[("", 400.0), ("h-c", 50.0), ("", 3000.0)]);
        assert_eq!(without_both.offset_of(&place), None);
        assert_eq!(page(&[]).offset_of(&place), None);
    }

    #[test]
    fn a_part_that_lost_blocks_opens_at_its_end_and_not_in_the_next_part() {
        let place = long().place_at(1250.0).unwrap();
        let shorter = page(&[("", 400.0), ("h-a", 50.0), ("", 400.0), ("h-b", 3000.0)]);
        assert_eq!(shorter.offset_of(&place), Some(1050.0 - 100.0));
    }

    #[test]
    fn near_the_top_there_is_no_place() {
        assert_eq!(long().place_at(0.0), None);
        assert_eq!(long().place_at(249.0), None);
        assert!(long().place_at(250.0).is_some());
        // The text starts below the view, such as under a long summary card.
        let mut below = long();
        for piece in &mut below.pieces {
            piece.top += 5000.0;
        }
        assert_eq!(below.place_at(1000.0), None);
        // An entry that now fits on about one screen opens at the top.
        let place = long().place_at(1250.0).unwrap();
        let mut short = long();
        short.end = 200.0;
        assert_eq!(short.offset_of(&place), None);
    }

    #[test]
    fn an_entry_read_to_its_end_opens_at_its_end() {
        let page = long();
        // Below the text, among the related entries.
        let place = page.place_at(3000.0).unwrap();
        assert_eq!((place.block, place.share), (1, 10_000));
        assert_eq!(page.offset_of(&place), Some(page.end));
    }

    #[test]
    fn a_place_names_a_limited_number_of_headings() {
        let ids: Vec<String> = (0..20).map(|n| format!("h-{n}")).collect();
        let blocks: Vec<(&str, f64)> = ids.iter().map(|id| (id.as_str(), 100.0)).collect();
        let place = page(&blocks).place_at(1500.0).unwrap();
        assert_eq!(place.headings.len(), HEADINGS);
        assert_eq!(place.headings[0], "h-14");
    }
}
