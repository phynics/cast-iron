//! Which stop of the class page's section switcher is marked while the page scrolls (#918).
//!
//! The mark is the section under the *reading line*, a line a little below the sticky bar. A stop
//! that the reader chose (a tap, a `?s=` address, Back) is *held*: it is marked at once and stays
//! marked through the scroll that the jump causes, also when its section is too short to reach the
//! top of the view. The first scroll that moves the page away from where the jump left it ends the
//! hold, and the mark follows the reading line again.
//!
//! This module only does arithmetic on positions; `views::section_switcher` reads them.

use crate::class_sections::Section;

/// How far below the bar the reading line is, as a share of the view that the bar leaves free.
const LINE: f64 = 0.2;

/// A scroll of less than this, in pixels, is rounding and not the reader.
const STILL: f64 = 2.0;

/// The positions of one layout, in pixels. They change only when the layout does.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Layout {
    /// The top of each section in the document, in document order. Overview has no row: it is
    /// everything above the first one.
    pub starts: Vec<(Section, f64)>,
    /// How much of the top of the view the masthead and the bar cover.
    pub covered: f64,
    /// The height of the view.
    pub view: f64,
    /// The height of the document.
    pub document: f64,
}

impl Layout {
    /// The section under the reading line when the page is scrolled to `y`. `None` is Overview.
    ///
    /// Over the last screen of the page the line slides from its place to the bottom of the view,
    /// so the last sections, which can be too short to reach the top, are each marked in turn.
    fn section_at(&self, y: f64) -> Option<Section> {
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
            .map(|(section, _)| *section)
    }

    fn top(&self, section: Section) -> Option<f64> {
        self.starts
            .iter()
            .find(|(found, _)| *found == section)
            .map(|(_, top)| *top)
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Hold {
    /// No stop is held: the mark follows the reading line.
    Free,
    /// The stop is chosen and the jump to it has not scrolled the page yet.
    Waiting(Option<Section>),
    /// The jump left the page scrolled this far past the start of the section. The distance is
    /// relative, so content that arrives above the section and pushes it down ends no hold.
    At(Section, f64),
}

/// The state of the mark.
#[derive(Debug, Clone, PartialEq)]
pub struct ScrollMark {
    layout: Layout,
    hold: Hold,
}

impl ScrollMark {
    /// `chosen` is the stop that the address names when the page opens.
    pub fn new(chosen: Option<Section>) -> Self {
        Self {
            layout: Layout::default(),
            hold: match chosen {
                Some(section) => Hold::Waiting(Some(section)),
                None => Hold::Free,
            },
        }
    }

    /// The reader chose a stop (`None` is Overview), and a jump to it is due.
    pub fn choose(&mut self, stop: Option<Section>) {
        self.hold = Hold::Waiting(stop);
    }

    /// The address stopped naming a section, so no section is held. A tap on Overview is the one
    /// choice that such an address can still carry out.
    pub fn leave(&mut self) {
        if self.hold != Hold::Waiting(None) {
            self.hold = Hold::Free;
        }
    }

    pub fn measured(&mut self, layout: Layout) {
        self.layout = layout;
    }

    /// The app scrolled the page to `y`, for the stop that is waiting or for another reason.
    pub fn arrived(&mut self, y: f64) {
        self.hold = match self.hold {
            Hold::Waiting(Some(section)) => match self.layout.top(section) {
                Some(top) => Hold::At(section, y - top),
                None => Hold::Free,
            },
            _ => Hold::Free,
        };
    }

    /// The time for the jump is over. A choice that caused none (an archetype filter writes its
    /// section to the address and leaves the page where it is) is not held.
    pub fn expire(&mut self) {
        if matches!(self.hold, Hold::Waiting(_)) {
            self.hold = Hold::Free;
        }
    }

    /// The marked stop after a scroll to `y`; it ends a hold that the scroll has left.
    pub fn scrolled(&mut self, y: f64) -> Option<Section> {
        if let Hold::At(section, offset) = self.hold
            && self
                .layout
                .top(section)
                .is_none_or(|top| (y - top - offset).abs() > STILL)
        {
            self.hold = Hold::Free;
        }
        self.at(y)
    }

    /// The marked stop at `y`, when the layout changed and the reader did not scroll.
    pub fn at(&self, y: f64) -> Option<Section> {
        match self.hold {
            Hold::Free => self.layout.section_at(y),
            Hold::Waiting(stop) => stop,
            Hold::At(section, _) => Some(section),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Section::{Archetypes, Features, Spells, Table};

    /// A view of 800 px with 100 px covered: the reading line is 240 px below the view's top.
    /// The page ends 200 px after Spells starts, so Spells and Archetypes never reach the top.
    fn layout() -> Layout {
        Layout {
            starts: vec![
                (Table, 1000.0),
                (Features, 2000.0),
                (Archetypes, 9500.0),
                (Spells, 9800.0),
            ],
            covered: 100.0,
            view: 800.0,
            document: 10_000.0,
        }
    }

    fn mark(chosen: Option<Section>) -> ScrollMark {
        let mut mark = ScrollMark::new(chosen);
        mark.measured(layout());
        mark
    }

    #[test]
    fn the_mark_follows_the_reading_line_in_both_directions() {
        let mut mark = mark(None);
        assert_eq!(mark.scrolled(0.0), None);
        assert_eq!(mark.scrolled(759.0), None);
        assert_eq!(mark.scrolled(760.0), Some(Table));
        assert_eq!(mark.scrolled(1759.0), Some(Table));
        assert_eq!(mark.scrolled(1760.0), Some(Features));
        assert_eq!(mark.scrolled(5000.0), Some(Features));
        assert_eq!(mark.scrolled(1000.0), Some(Table));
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
                Some(Table),
                Some(Features),
                Some(Archetypes),
                Some(Spells)
            ]
        );
    }

    #[test]
    fn a_page_that_does_not_scroll_opens_at_overview() {
        let mut mark = ScrollMark::new(None);
        mark.measured(Layout {
            starts: vec![(Features, 200.0)],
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
        mark.choose(Some(Archetypes));
        // Before the jump, and a stray scroll event that is still in the queue.
        assert_eq!(mark.at(5000.0), Some(Archetypes));
        assert_eq!(mark.scrolled(5010.0), Some(Archetypes));
        // The page ends before Archetypes reaches the top. Without the hold this is Spells.
        mark.arrived(9200.0);
        assert_eq!(mark.scrolled(9200.0), Some(Archetypes));
        assert_eq!(mark.scrolled(9201.0), Some(Archetypes));
        // The reader scrolls: the line takes over.
        assert_eq!(mark.scrolled(9190.0), Some(Spells));
        assert_eq!(mark.scrolled(9200.0), Some(Spells));
    }

    #[test]
    fn a_hold_survives_content_that_arrives_above_the_section() {
        let mut mark = mark(Some(Archetypes));
        mark.arrived(9200.0);
        let mut later = layout();
        for (_, top) in &mut later.starts[2..] {
            *top += 3000.0;
        }
        later.document += 3000.0;
        mark.measured(later);
        assert_eq!(mark.at(9200.0), Some(Archetypes));
        assert_eq!(mark.scrolled(12_200.0), Some(Archetypes));
    }

    #[test]
    fn a_choice_without_a_jump_is_not_held() {
        let mut mark = mark(None);
        mark.scrolled(5000.0);
        mark.choose(Some(Archetypes));
        mark.expire();
        assert_eq!(mark.at(5000.0), Some(Features));
        // After a jump the time limit changes nothing.
        mark.choose(Some(Archetypes));
        mark.arrived(9200.0);
        mark.expire();
        assert_eq!(mark.at(9200.0), Some(Archetypes));
    }

    #[test]
    fn overview_and_another_jump_release_the_hold() {
        let mut mark = mark(Some(Features));
        mark.arrived(1900.0);
        // Back to the plain address returns the reader to an offset, which decides the mark.
        mark.leave();
        assert_eq!(mark.at(1100.0), Some(Table));
        // A tap on Overview is marked before the page moves, and `leave` keeps it.
        mark.choose(None);
        mark.leave();
        assert_eq!(mark.at(5000.0), None);
        mark.arrived(0.0);
        assert_eq!(mark.at(0.0), None);
        assert_eq!(mark.scrolled(1100.0), Some(Table));
        // A link in the text scrolls the page while a stop is held.
        mark.choose(Some(Features));
        mark.arrived(1900.0);
        mark.arrived(1000.0);
        assert_eq!(mark.at(1000.0), Some(Table));
    }
}
