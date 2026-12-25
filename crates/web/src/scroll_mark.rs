//! Which row of a page's index is marked while the page scrolls (#918, #1083).
//!
//! The mark is the place under the *reading line*, a line a little below the sticky bar. A place
//! that the reader chose (a tap, a `?s=` or `?a=` address, Back) is *held*: it is marked at once and
//! stays marked through the scroll that the jump causes, also when its text is too short to reach
//! the top of the view. The first scroll that moves the page away from where the jump left it, by
//! more than a nudge, ends the hold, and the mark follows the reading line again.
//!
//! This module only does arithmetic on positions; `views::page_index` reads them. A place is the
//! number of its row, and `None` is the top of the page.

/// How far below the bar the reading line is, as a share of the view that the bar leaves free.
const LINE: f64 = 0.2;

/// A scroll of no more than this, in pixels, is a nudge: the reader has not left the section that
/// they chose. It is about one line of text.
pub const NUDGE: f64 = 24.0;

/// The positions of one layout, in pixels. They change only when the layout does.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Layout {
    /// The row and the top in the document of each place, in document order. The top of the page is
    /// everything above the first one.
    pub starts: Vec<(usize, f64)>,
    /// How much of the top of the view the masthead and the bar cover.
    pub covered: f64,
    /// The height of the view.
    pub view: f64,
    /// The height of the document.
    pub document: f64,
}

impl Layout {
    /// The place under the reading line when the page is scrolled to `y`.
    ///
    /// Over the last screen of the page the line slides from its place to the bottom of the view,
    /// so the last places, which can be too short to reach the top, are each marked in turn.
    fn place_at(&self, y: f64) -> Option<usize> {
        if y <= 0.0 {
            return None;
        }
        let free = (self.view - self.covered).max(0.0);
        let left = (self.document - self.view - y).max(0.0);
        let at_end = if left < free { 1.0 - left / free } else { 0.0 };
        let line = y + self.covered + free * (LINE + (1.0 - LINE) * at_end);
        self.starts
            .iter()
            .take_while(|(_, top)| *top <= line)
            .last()
            .map(|(row, _)| *row)
    }

    fn top(&self, row: usize) -> Option<f64> {
        self.starts
            .iter()
            .find(|(found, _)| *found == row)
            .map(|(_, top)| *top)
    }
}

/// Where a jump to a place left the page. It can stop short of the place at the end of the page.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Landed {
    pub row: usize,
    /// The scroll offset.
    pub y: f64,
    /// How far the page is scrolled past the start of the place.
    pub past: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Hold {
    /// No place is held: the mark follows the reading line.
    Free,
    /// The place is chosen and the jump to it has not scrolled the page yet.
    Waiting(Option<usize>),
    /// Where the jump left the page. Content that arrives above the place pushes it down, and
    /// the page is scrolled after it a moment later. Between the two the page is still at the same
    /// offset, and afterwards it is as far past the place as before, so neither ends the hold.
    At(Landed),
}

/// The state of the mark.
#[derive(Debug, Clone, PartialEq)]
pub struct ScrollMark {
    layout: Layout,
    hold: Hold,
}

impl ScrollMark {
    /// `chosen` is the place that the address names when the page opens.
    pub fn new(chosen: Option<usize>) -> Self {
        Self {
            layout: Layout::default(),
            hold: match chosen {
                Some(row) => Hold::Waiting(Some(row)),
                None => Hold::Free,
            },
        }
    }

    /// The reader chose a place, and a jump to it is due.
    pub fn choose(&mut self, place: Option<usize>) {
        self.hold = Hold::Waiting(place);
    }

    /// The address stopped naming a place, so none is held. A tap on the first row is the one choice
    /// that such an address can still carry out.
    pub fn leave(&mut self) {
        if self.hold != Hold::Waiting(None) {
            self.hold = Hold::Free;
        }
    }

    pub fn measured(&mut self, layout: Layout) {
        self.layout = layout;
    }

    /// The app scrolled the page: to a place, with the landing of that jump, or for another reason.
    ///
    /// The landing names the place, whatever the mark was waiting for. When Back follows a tap at
    /// once, the two choices and their jumps overlap, and the last jump decides (#953).
    pub fn arrived(&mut self, landing: Option<Landed>) {
        self.hold = landing.map_or(Hold::Free, Hold::At);
    }

    /// Whether the marked place is one that the reader chose, not one that scrolling reached.
    pub fn is_chosen(&self) -> bool {
        self.hold != Hold::Free
    }

    /// The time for the jump is over. A choice that caused none (an archetype filter writes its
    /// section to the address and leaves the page where it is) is not held.
    pub fn expire(&mut self) {
        if matches!(self.hold, Hold::Waiting(_)) {
            self.hold = Hold::Free;
        }
    }

    /// Whether the page at `y` is as far past the start of the held place as the jump left it.
    fn is_at(&self, landing: Landed, y: f64) -> bool {
        self.layout
            .top(landing.row)
            .is_some_and(|top| (y - top - landing.past).abs() <= NUDGE)
    }

    /// Whether a scroll to `y` ends a hold, by the positions known so far. They can be out of date:
    /// a scroll that follows late rows can be reported before the new layout is. So the caller
    /// measures again before [`Self::scrolled`] decides.
    pub fn is_leaving(&self, y: f64) -> bool {
        match self.hold {
            Hold::At(landing) => !self.is_at(landing, y) && (y - landing.y).abs() > NUDGE,
            _ => false,
        }
    }

    /// The marked place after a scroll to `y`; it ends a hold that the scroll has left.
    pub fn scrolled(&mut self, y: f64) -> Option<usize> {
        if self.is_leaving(y) {
            self.hold = Hold::Free;
        } else if let Hold::At(landing) = self.hold
            && self.is_at(landing, y)
        {
            self.hold = Hold::At(Landed { y, ..landing });
        }
        self.at(y)
    }

    /// The marked place at `y`, when the layout changed and the reader did not scroll.
    pub fn at(&self, y: f64) -> Option<usize> {
        match self.hold {
            Hold::Free => self.layout.place_at(y),
            Hold::Waiting(place) => place,
            Hold::At(landing) => Some(landing.row),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TABLE: usize = 1;
    const FEATURES: usize = 2;
    const ARCHETYPES: usize = 7;
    const LAST: usize = 8;

    /// A view of 800 px with 100 px covered: the reading line is 240 px below the view's top.
    /// The page ends 200 px after Spells starts, so Spells and Archetypes never reach the top.
    fn layout() -> Layout {
        Layout {
            starts: vec![
                (TABLE, 1000.0),
                (FEATURES, 2000.0),
                (ARCHETYPES, 9500.0),
                (LAST, 9800.0),
            ],
            covered: 100.0,
            view: 800.0,
            document: 10_000.0,
        }
    }

    fn at(row: usize, y: f64, top: f64) -> Option<Landed> {
        Some(Landed {
            row,
            y,
            past: y - top,
        })
    }

    fn mark(chosen: Option<usize>) -> ScrollMark {
        let mut mark = ScrollMark::new(chosen);
        mark.measured(layout());
        mark
    }

    #[test]
    fn the_mark_follows_the_reading_line_in_both_directions() {
        let mut mark = mark(None);
        assert_eq!(mark.scrolled(0.0), None);
        assert_eq!(mark.scrolled(759.0), None);
        assert_eq!(mark.scrolled(760.0), Some(TABLE));
        assert_eq!(mark.scrolled(1759.0), Some(TABLE));
        assert_eq!(mark.scrolled(1760.0), Some(FEATURES));
        assert_eq!(mark.scrolled(5000.0), Some(FEATURES));
        assert_eq!(mark.scrolled(1000.0), Some(TABLE));
        assert_eq!(mark.scrolled(0.0), None);
    }

    #[test]
    fn every_section_is_marked_in_turn_down_to_the_end_of_the_page() {
        let mut mark = mark(None);
        let mut seen = vec![None];
        for y in 0..=9200 {
            let now = mark.scrolled(f64::from(y));
            if seen.last() != Some(&now) {
                seen.push(now);
            }
        }
        assert_eq!(
            seen,
            [
                None,
                Some(TABLE),
                Some(FEATURES),
                Some(ARCHETYPES),
                Some(LAST)
            ]
        );
    }

    #[test]
    fn a_page_that_does_not_scroll_opens_at_overview() {
        let mut mark = ScrollMark::new(None);
        mark.measured(Layout {
            starts: vec![(FEATURES, 200.0)],
            covered: 100.0,
            view: 800.0,
            document: 700.0,
        });
        assert_eq!(mark.at(0.0), None);
    }

    #[test]
    fn a_chosen_stop_is_marked_at_once_and_through_its_jump() {
        let mut mark = mark(None);
        mark.scrolled(5000.0);
        mark.choose(Some(ARCHETYPES));
        // Before the jump, and a stray scroll event that is still in the queue.
        assert_eq!(mark.at(5000.0), Some(ARCHETYPES));
        assert_eq!(mark.scrolled(5010.0), Some(ARCHETYPES));
        // The page ends before Archetypes reaches the top. Without the hold this is Spells.
        mark.arrived(at(ARCHETYPES, 9200.0, 9500.0));
        assert!(mark.is_chosen());
        assert_eq!(mark.scrolled(9200.0), Some(ARCHETYPES));
        // A nudge is not a move to another section.
        assert_eq!(mark.scrolled(9196.0), Some(ARCHETYPES));
        // The reader scrolls: the line takes over.
        assert_eq!(mark.scrolled(9170.0), Some(LAST));
        assert!(!mark.is_chosen());
        assert_eq!(mark.scrolled(9200.0), Some(LAST));
    }

    #[test]
    fn a_hold_survives_content_that_arrives_above_the_section() {
        let mut mark = mark(Some(ARCHETYPES));
        // The rows arrive before the first look at the page after the jump, as in a slow load.
        mark.arrived(at(ARCHETYPES, 9200.0, 9500.0));
        let mut later = layout();
        for (_, top) in &mut later.starts[2..] {
            *top += 3000.0;
        }
        later.document += 3000.0;
        mark.measured(later);
        // The scroll event of the jump comes after the rows and before the page follows them.
        assert_eq!(mark.scrolled(9200.0), Some(ARCHETYPES));
        assert_eq!(mark.scrolled(12_200.0), Some(ARCHETYPES));
        // From there the reader's own scroll ends the hold, back to the old offset too.
        assert_eq!(mark.scrolled(9200.0), Some(FEATURES));
    }

    #[test]
    fn a_scroll_that_is_reported_before_the_new_layout_asks_for_a_measurement() {
        let mut mark = mark(Some(ARCHETYPES));
        assert!(!mark.is_leaving(9200.0));
        mark.arrived(at(ARCHETYPES, 9200.0, 9500.0));
        // The rows pushed the section down by 3000 and the page followed; the layout is old.
        assert!(mark.is_leaving(12_200.0));
        let mut later = layout();
        for (_, top) in &mut later.starts[2..] {
            *top += 3000.0;
        }
        later.document += 3000.0;
        mark.measured(later);
        assert!(!mark.is_leaving(12_200.0));
        assert_eq!(mark.scrolled(12_200.0), Some(ARCHETYPES));
        // The reader's own scroll is one with the new layout too.
        assert!(mark.is_leaving(12_000.0));
    }

    #[test]
    fn a_choice_without_a_jump_is_not_held() {
        let mut mark = mark(None);
        mark.scrolled(5000.0);
        mark.choose(Some(ARCHETYPES));
        mark.expire();
        assert_eq!(mark.at(5000.0), Some(FEATURES));
        // After a jump the time limit changes nothing.
        mark.choose(Some(ARCHETYPES));
        mark.arrived(at(ARCHETYPES, 9200.0, 9500.0));
        mark.expire();
        assert_eq!(mark.at(9200.0), Some(ARCHETYPES));
    }

    #[test]
    fn the_last_jump_decides_when_two_choices_overlap() {
        // Back to Archetypes comes a moment after a tap on Features. The time limit of Features
        // ends the wait for ARCHETYPES, whose jump has not run yet.
        let mut mark = mark(None);
        mark.choose(Some(FEATURES));
        mark.arrived(at(FEATURES, 1900.0, 2000.0));
        mark.choose(Some(ARCHETYPES));
        mark.expire();
        mark.arrived(at(ARCHETYPES, 9200.0, 9500.0));
        assert_eq!(mark.scrolled(9200.0), Some(ARCHETYPES));
        // The address was back before the tap reached the page, so Features is still waiting.
        mark.choose(Some(FEATURES));
        mark.arrived(at(ARCHETYPES, 9200.0, 9500.0));
        assert_eq!(mark.scrolled(9200.0), Some(ARCHETYPES));
    }

    #[test]
    fn overview_and_another_jump_release_the_hold() {
        let mut mark = mark(Some(FEATURES));
        mark.arrived(at(FEATURES, 1900.0, 2000.0));
        // Back to the plain address returns the reader to an offset, which decides the mark.
        mark.leave();
        assert_eq!(mark.at(1100.0), Some(TABLE));
        // A tap on Overview is marked before the page moves, and `leave` keeps it.
        mark.choose(None);
        mark.leave();
        assert_eq!(mark.at(5000.0), None);
        mark.arrived(None);
        assert_eq!(mark.at(0.0), None);
        assert_eq!(mark.scrolled(1100.0), Some(TABLE));
        // A link in the text scrolls the page while a stop is held.
        mark.choose(Some(FEATURES));
        mark.arrived(at(FEATURES, 1900.0, 2000.0));
        mark.arrived(None);
        assert_eq!(mark.at(1000.0), Some(TABLE));
    }
}
