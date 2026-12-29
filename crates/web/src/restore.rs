//! Who moves the page, and where the reader was on it (#1033).
//!
//! After Back and Forward the app puts the page back where the reader left it. The page is rarely
//! whole at that moment: rows come in parts, above and below the place. One rule covers it: the app
//! owns the scroll from the arrival until the page is whole or the reader does something, whichever
//! comes first. From then on the scroll is the reader's, and only then is it recorded.
//!
//! [`Restore`] is that rule as a state machine. It knows no browser: `route` tells it what happened
//! and does what it answers, so an order of events that a browser rarely produces is a native test.
//! The decision is docs/decisions/2026-12-24-one-owner-for-the-place-after-back.md.

use crate::reading_place::Place;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, VecDeque};

/// How many history entries are remembered.
const LIMIT: usize = 100;

/// How long after the arrival a scroll that nobody asked for can be the browser's own, in
/// milliseconds. The browser scrolls once by itself on Back and Forward, within a few frames. A
/// scrollbar and a screen reader also scroll without a wheel, touch or key event, so a later scroll
/// of that kind, or a second one, is the reader's.
const BROWSER_SCROLLS: f64 = 1000.0;

/// The form of [`Saved`]. A record in another form is ignored, so raise it with any change to what
/// [`Left`] or [`Control`] mean.
const FORMAT: u32 = 2;

/// The most bytes that a record takes. The oldest entries go first.
const SAVED_BYTES: usize = 100_000;

/// What a reload keeps. An entry is known by the mark in its history state, which lives as long.
#[derive(Serialize, Deserialize)]
struct Saved {
    format: u32,
    /// The entry on screen and its address. An address that is not the same after the reload is
    /// another page.
    on_screen: Option<(u32, String)>,
    /// From least to most recently reached.
    entries: Vec<(u32, Left)>,
}

/// The link or control that the reader left a page by.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Control {
    /// A CSS selector: the id of the control, or the address of a link without one.
    pub selector: String,
    /// Which one of the elements with that selector it is.
    pub nth: u32,
    /// How many of them the page had.
    pub of: u32,
    /// Where its top was in the view. `None` for one in a box that was itself scrolled: that box
    /// opens at its start again, so the distance says nothing about the page.
    pub top: Option<f64>,
    /// A mouse or a finger pressed it, so it shows no focus ring when the focus returns to it.
    pub quiet: bool,
}

/// How the reader left one history entry. It is plain data, and [`Restore::save`] keeps it over a
/// reload.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Left {
    /// The scroll offset.
    pub y: Option<f64>,
    /// What the reader left by. `None` after Back, Forward or an address that was typed.
    pub control: Option<Control>,
    /// How much of a list the page showed, in the page's own unit.
    pub shown: Option<u32>,
    /// The disclosures that the reader opened or closed, by the path of their identifiers, and
    /// whether each is open.
    pub disclosures: Vec<(String, bool)>,
}

/// Where an arrival takes the page.
#[derive(Debug, Clone, PartialEq)]
pub enum Target {
    /// A new visit: the top, or the place that the address names.
    Start { named: bool },
    /// A new visit at the place that Continue reading asked for.
    Place(Place),
    /// Back or Forward: the offset that the entry was left at. The [`Control`] that the reader left
    /// by goes back to its place in the view, which corrects the offset when a line has come above.
    Offset(f64),
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Phase {
    /// The arrival frame has still to come.
    Staged,
    /// The app owns the scroll. It left the page at `at`.
    Holding { at: f64, until: f64, unasked: bool },
    /// The reader owns the scroll.
    Reading,
}

/// Safari can briefly report the Search position again as the entry loads.
struct SearchReplay {
    y: f64,
    until: f64,
    mounted: bool,
}

/// The history entry on screen.
struct Page {
    entry: u32,
    to: Target,
    phase: Phase,
    search_replay: Option<SearchReplay>,
}

/// Every history entry of this session that the reader can come back to, and the one on screen.
/// Times are in milliseconds and offsets in pixels.
#[derive(Default)]
pub struct Restore {
    left: HashMap<u32, Left>,
    /// Entries from least to most recently reached. The oldest is dropped past the limit.
    order: VecDeque<u32>,
    page: Option<Page>,
    /// The entry that was on screen before this one.
    before: Option<u32>,
    /// How many parts of a page are still to come.
    parts: u32,
    /// The last thing that the reader pressed, until they do something else.
    pressed: Option<Control>,
}

impl Restore {
    /// Makes `entry` the one on screen. What the reader pressed last is how they left the entry
    /// before it, unless they came back to a page that they know: Back presses nothing on the page.
    fn reach(&mut self, entry: u32, to: Target, phase: Phase) {
        let pressed = self.pressed.take();
        if let Some(before) = self.page.as_ref().map(|page| page.entry)
            && before != entry
        {
            let is_new = !self.left.contains_key(&entry);
            self.left(before).control = pressed.filter(|_| is_new);
            self.before = Some(before);
        }
        self.page = Some(Page {
            entry,
            to,
            phase,
            search_replay: None,
        });
        self.order.retain(|&known| known != entry);
        self.order.push_back(entry);
        self.left(entry);
        while self.order.len() > LIMIT {
            if let Some(oldest) = self.order.pop_front() {
                self.left.remove(&oldest);
            }
        }
    }

    /// The record that a reload of the page at `address` reads back. `row` is a link in view: it
    /// brings the page on screen back to its place, as the link that was pressed does on Back.
    /// `None` when there is nothing to keep, or too much.
    pub fn save(&self, address: &str, row: Option<Control>) -> Option<String> {
        let reading = self
            .page
            .as_ref()
            .filter(|page| page.phase == Phase::Reading)
            .map(|page| page.entry);
        let mut saved = Saved {
            format: FORMAT,
            on_screen: self.entry().map(|entry| (entry, address.into())),
            entries: Vec::new(),
        };
        for id in &self.order {
            let mut left = self.known(*id)?.clone();
            // The control of an entry on screen says how the reader left it the time before. While
            // the app still brings the page back, that is also where it goes.
            if reading == Some(*id) {
                left.control = row.clone().filter(|_| left.y.is_some_and(|y| y > 0.0));
            }
            saved.entries.push((*id, left));
        }
        while !saved.entries.is_empty() {
            let text = serde_json::to_string(&saved).ok()?;
            if text.len() <= SAVED_BYTES {
                return Some(text);
            }
            let half = saved.entries.len().div_ceil(2);
            saved.entries.drain(..half);
        }
        None
    }

    /// Reads [`Self::save`] back, on a page that opens at `address`. A record that is damaged or in
    /// another form gives nothing.
    pub fn load(text: &str, address: &str) -> Self {
        let mut restore = Self::default();
        let Ok(saved) = serde_json::from_slice::<Saved>(text.as_bytes()) else {
            return restore;
        };
        if saved.format != FORMAT || saved.entries.len() > LIMIT {
            return restore;
        }
        for (id, left) in saved.entries {
            let is_other = matches!(&saved.on_screen, Some((on, at)) if *on == id && at != address);
            if !is_other {
                restore.order.push_back(id);
                restore.left.insert(id, left);
            }
        }
        restore
    }

    /// What is remembered of `entry`.
    pub fn left(&mut self, entry: u32) -> &mut Left {
        self.left.entry(entry).or_default()
    }

    /// [`Self::left`], for a question that must not add an entry.
    pub fn known(&self, entry: u32) -> Option<&Left> {
        self.left.get(&entry)
    }

    /// The history entry on screen, from its arrival on.
    pub fn entry(&self) -> Option<u32> {
        self.page.as_ref().map(|page| page.entry)
    }

    /// Whether the arrival frame of `entry` has scrolled the page.
    pub fn has_arrived(&self, entry: u32) -> bool {
        self.page
            .as_ref()
            .is_some_and(|page| page.entry == entry && page.phase != Phase::Staged)
    }

    /// Whether the app owns the scroll: nothing else may then move the page.
    pub fn is_holding(&self) -> bool {
        self.page
            .as_ref()
            .is_some_and(|page| matches!(page.phase, Phase::Holding { .. }))
    }

    /// Whether the page on screen was reached by Back or Forward.
    pub fn returned(&self) -> bool {
        self.page
            .as_ref()
            .is_some_and(|page| matches!(page.to, Target::Offset(_)))
    }

    /// The place that Continue reading asked for, on the page that it opened.
    pub fn place(&self) -> Option<Place> {
        match &self.page.as_ref()?.to {
            Target::Place(place) => Some(place.clone()),
            _ => None,
        }
    }

    /// A route change reached `entry`. It returns the offset that Back or Forward goes to.
    ///
    /// That offset wins over the place that the address names (#956). An address that is rewritten
    /// on the entry on screen is no return: the place that it names is new, and the page goes there.
    /// Without such a place it stays at its offset, and the app holds it only when it did before.
    /// A view that rewrites its address can scroll to what it did, such as `Use this set`.
    pub fn arrive(&mut self, entry: u32, named: bool, asked: Option<Place>) -> Option<f64> {
        let rewritten = self.entry() == Some(entry);
        let y = self
            .known(entry)
            .and_then(|left| left.y)
            .filter(|_| !(rewritten && named));
        let held = self
            .page
            .as_ref()
            .filter(|page| page.phase != Phase::Reading && y.is_some())
            .map(|page| page.to.clone());
        let to = match (y, asked) {
            (Some(_), _) if rewritten => held.unwrap_or(Target::Start { named }),
            (Some(y), _) => Target::Offset(y),
            (None, Some(place)) => Target::Place(place),
            (None, None) => Target::Start { named },
        };
        self.reach(entry, to, Phase::Staged);
        y
    }

    /// A route change that keeps the page on screen, such as a choice in a filter menu, while it is
    /// at `y`. It returns an offset when the entry is one that the reader left earlier, or when the
    /// frame of its arrival has still to come; the page then goes there. Otherwise the page stays
    /// where it is (#945).
    pub fn stay(&mut self, entry: u32, y: f64) -> Option<f64> {
        match &self.page {
            Some(page) if page.entry == entry => match (page.phase, &page.to) {
                (Phase::Staged, Target::Offset(wanted)) => return Some(*wanted),
                (Phase::Holding { .. }, _) => return None,
                _ => {}
            },
            _ => {
                if let Some(wanted) = self.known(entry).and_then(|left| left.y) {
                    self.reach(entry, Target::Offset(wanted), Phase::Staged);
                    return Some(wanted);
                }
            }
        }
        self.reach(entry, Target::Start { named: false }, Phase::Reading);
        self.left(entry).y = Some(y);
        None
    }

    /// The arrival frame has scrolled the page, to `y`. A new visit is the reader's from here on.
    pub fn framed(&mut self, y: f64, now: f64) {
        let Some(page) = self
            .page
            .as_mut()
            .filter(|page| page.phase == Phase::Staged)
        else {
            return;
        };
        // A reader who leaves before the place of Continue reading has settled comes back to here.
        if let Target::Place(_) = page.to {
            self.left.entry(page.entry).or_default().y = Some(y);
        }
        let Target::Start { named } = page.to else {
            page.phase = Phase::Holding {
                at: y,
                until: now + BROWSER_SCROLLS,
                unasked: false,
            };
            return;
        };
        page.phase = Phase::Reading;
        if let Some(replay) = &mut page.search_replay {
            replay.until = now + BROWSER_SCROLLS;
        }
        // A page that has yet to draw the place in its address is not at that place.
        if !named {
            let entry = page.entry;
            self.left(entry).y = Some(y);
        }
    }

    /// A view says that rows are still to come.
    pub fn part_added(&mut self) {
        self.parts += 1;
    }

    /// The rows of one part are on the page, or will never come.
    pub fn part_done(&mut self) {
        self.parts = self.parts.saturating_sub(1);
    }

    /// The page that the reader reads at `y` is about to be built again, such as after a choice of
    /// books in another tab. It goes back to `y`, and to `row`, a link in view. Returns false when
    /// the page is not the reader's yet: then it has a place to go to already.
    pub fn hold(&mut self, y: f64, row: Option<Control>, now: f64) -> bool {
        let Some(page) = self
            .page
            .as_mut()
            .filter(|page| page.phase == Phase::Reading)
        else {
            return false;
        };
        page.search_replay = None;
        page.to = Target::Offset(y);
        page.phase = Phase::Holding {
            at: y,
            until: now + BROWSER_SCROLLS,
            unasked: false,
        };
        let entry = page.entry;
        let left = self.left(entry);
        left.y = Some(y);
        left.control = row.filter(|_| y > 0.0);
        true
    }

    /// Rows have come. While the app owns the scroll it returns where the page, now at `y`, has to
    /// go; the caller moves it and calls [`Self::settled`].
    pub fn target(&mut self, y: f64, now: f64) -> Option<(Target, Option<Control>)> {
        let page = self.page.as_mut()?;
        let Phase::Holding { at, until, .. } = page.phase else {
            return None;
        };
        if now > until && (y - at).abs() > 1.0 {
            page.phase = Phase::Reading;
            return None;
        }
        let (to, entry) = (page.to.clone(), page.entry);
        Some((to, self.known(entry).and_then(|left| left.control.clone())))
    }

    /// The app has moved the page to `y`. Returns true when the page is whole: the scroll is then
    /// the reader's, and `y` is their place.
    pub fn settled(&mut self, y: f64) -> bool {
        let whole = self.parts == 0;
        let Some(page) = &mut self.page else {
            return false;
        };
        let Phase::Holding { at, .. } = &mut page.phase else {
            return false;
        };
        *at = y;
        if whole {
            page.phase = Phase::Reading;
        }
        // The offset of a return is kept until the page is high enough for it.
        if whole || matches!(page.to, Target::Place(_)) {
            let entry = page.entry;
            self.left(entry).y = Some(y);
        }
        whole
    }

    /// Check the same pre-draw offset on both sides of a render. A change of
    /// books in another tab can replace the control without a new arrival.
    pub fn follows_link(&mut self, link: &Control, before: f64, now: f64) -> bool {
        self.target(before, now)
            .is_some_and(|(_, current)| current.as_ref() == Some(link))
    }

    /// A chapter can keep drawing far from the link long after Back has put it
    /// in place. From then on only the moves made by the draws are ours. Even
    /// one scroll without an input event can be the reader moving on (#1361).
    pub fn link_drawn(&mut self, wanted: f64, at: f64) {
        let Some(page) = self.page.as_mut() else {
            return;
        };
        if page.phase == Phase::Reading || !matches!(page.to, Target::Offset(_)) {
            return;
        }
        if (wanted - at).abs() <= 1.0 {
            // This can be the arrival frame itself. Do not start a fresh grace
            // period in framed() when the link has already reached its place.
            page.phase = Phase::Holding {
                at,
                until: 0.0,
                unasked: true,
            };
        } else if let Phase::Holding { at: previous, .. } = &mut page.phase {
            *previous = at;
        }
        self.place_at(wanted);
    }

    /// Only for a new, untargeted entry reached from Search. On iPhone the two
    /// scrolls to the top can both succeed, then the exact Search offset returns
    /// for one event before WebKit clamps it to the end of the entry (#1320).
    pub fn watch_search_offset(&mut self) {
        let y = self.before.and_then(|id| self.known(id)?.y);
        if let Some(page) = &mut self.page {
            page.search_replay = y.filter(|y| *y > 1.0).map(|y| SearchReplay {
                y,
                until: 0.0, // The arrival frame starts the interval.
                mounted: false,
            });
        }
    }

    /// The arrival frame may have shown only the loading message. Start the
    /// interval for the actual text before Safari can deliver a queued scroll.
    pub fn search_hit_mounted(&mut self, now: f64) -> Option<u32> {
        let page = self.page.as_mut()?;
        let replay = page.search_replay.as_mut()?;
        if replay.mounted {
            return None;
        }
        replay.mounted = true;
        replay.until = now + BROWSER_SCROLLS;
        Some(page.entry)
    }

    /// Ignore notifications of the initial move to zero. The first movement
    /// away from it consumes the check, even when it belongs to the reader.
    pub fn replayed_search(&mut self, entry: Option<u32>, y: f64, now: f64) -> bool {
        let Some(page) = &mut self.page else {
            return false;
        };
        if Some(page.entry) != entry || page.phase != Phase::Reading || y.abs() <= 1.0 {
            return false;
        }
        page.search_replay
            .take()
            .is_some_and(|replay| now <= replay.until && (replay.y - y).abs() <= 1.0)
    }

    /// The page has scrolled to `y`, and the browser is on the history entry `entry`. Returns
    /// whether that is the reader's place now.
    ///
    /// On Back and Forward the browser also scrolls by itself, and can do so while the page on
    /// screen is still the one being left (#941). The browser's entry tells.
    pub fn scrolled(&mut self, entry: Option<u32>, y: f64, now: f64) -> bool {
        let Some(page) = self.page.as_mut().filter(|page| Some(page.entry) == entry) else {
            return false;
        };
        match &mut page.phase {
            Phase::Staged => return false,
            Phase::Holding { at, until, unasked } => {
                if (y - *at).abs() <= 1.0 {
                    return false;
                }
                if !*unasked && now <= *until {
                    *unasked = true;
                    return false;
                }
                page.phase = Phase::Reading;
            }
            Phase::Reading => {}
        }
        let entry = page.entry;
        self.left(entry).y = Some(y);
        true
    }

    /// The reader has used the wheel, a finger, a key or the mouse. `pressed` is the control that
    /// they pressed, if it was one.
    pub fn reader_acts(&mut self, pressed: Option<Control>) {
        self.pressed = pressed;
        if let Some(page) = &mut self.page {
            page.search_replay = None;
            if matches!(page.phase, Phase::Holding { .. }) {
                page.phase = Phase::Reading;
            }
        }
    }

    /// The page knows the place that it returns to better than by its offset: it is at `y` now.
    pub fn place_at(&mut self, y: f64) {
        if let Some(page) = &mut self.page
            && matches!(page.to, Target::Offset(_))
        {
            page.to = Target::Offset(y);
            let entry = page.entry;
            self.left(entry).y = Some(y);
        }
    }

    /// The reader has started something else on the page, such as another search, so the place that
    /// they came back to is history.
    pub fn forget(&mut self) {
        if let Some(page) = &mut self.page {
            page.to = Target::Start { named: false };
            if page.phase != Phase::Staged {
                page.phase = Phase::Reading;
            }
        }
    }

    /// The disclosures of the page before, for a new entry of a page that stays built.
    pub fn disclosed_before(&self) -> Vec<(String, bool)> {
        self.before
            .and_then(|entry| self.known(entry))
            .map(|left| left.disclosures.clone())
            .unwrap_or_default()
    }

    /// Keeps whether the disclosure `key` is open, for the entry that the browser is on. A page that
    /// Back builds with it open (`drawn`) says nothing about how the reader left it.
    pub fn disclose(&mut self, entry: Option<u32>, key: String, open: bool, drawn: bool) {
        let Some(page) = self.page.as_ref().filter(|page| Some(page.entry) == entry) else {
            return;
        };
        let drawn = drawn && page.phase != Phase::Reading && self.returned();
        let id = page.entry;
        let known = &mut self.left(id).disclosures;
        match known.iter_mut().find(|(name, _)| *name == key) {
            Some(_) if drawn => {}
            Some((_, was)) => *was = open,
            None => known.push((key, open)),
        }
    }
}

/// Whether a key press is the reader's work on the page. A key of its own is not, and neither is a
/// combination that belongs to the browser, such as the one for Back.
pub fn is_page_key(key: &str, combined: bool) -> bool {
    match key {
        "Alt" | "Control" | "Meta" | "Shift" => false,
        "ArrowUp" | "ArrowDown" | "Home" | "End" => true,
        _ => !combined,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const A: u32 = 1;
    const B: u32 = 2;

    fn control(selector: &str) -> Control {
        Control {
            selector: selector.into(),
            nth: 0,
            of: 1,
            top: Some(300.0),
            quiet: true,
        }
    }

    /// A new visit to `entry` that is read down to `y`.
    fn read(restore: &mut Restore, entry: u32, y: f64) {
        assert_eq!(restore.arrive(entry, false, None), None);
        restore.framed(0.0, 0.0);
        assert!(restore.scrolled(Some(entry), y, 0.0));
    }

    fn fresh_search_hit() -> Restore {
        let mut restore = Restore::default();
        read(&mut restore, A, 5041.0);
        assert_eq!(restore.arrive(B, false, None), None);
        restore.watch_search_offset();
        restore.framed(0.0, 669.0);
        restore
    }

    #[test]
    fn only_the_first_unsolicited_replay_of_the_search_offset_returns_to_the_top() {
        let mut restore = fresh_search_hit();
        assert!(!restore.replayed_search(Some(B), 0.0, 670.0));
        assert!(restore.replayed_search(Some(B), 5041.0, 894.0));
        assert_eq!(y(&restore, A), Some(5041.0));
        assert_eq!(y(&restore, B), Some(0.0));
        assert!(!restore.replayed_search(Some(B), 5041.0, 930.0));
    }

    #[test]
    fn a_cold_search_hit_accepts_a_replay_between_mount_and_the_first_frame() {
        let mut restore = fresh_search_hit();
        assert_eq!(restore.search_hit_mounted(4097.0), Some(B));
        assert!(restore.replayed_search(Some(B), 5041.0, 4098.0));
        assert!(!restore.replayed_search(Some(B), 5041.0, 4114.0));

        let mut restore = fresh_search_hit();
        assert_eq!(restore.search_hit_mounted(4097.0), Some(B));
        assert_eq!(restore.search_hit_mounted(6000.0), None);
        assert!(!restore.replayed_search(Some(B), 5041.0, 6001.0));
    }

    #[test]
    fn mounting_the_entry_cannot_revive_a_cancelled_replay_check() {
        let mut restore = fresh_search_hit();
        restore.reader_acts(None);
        assert_eq!(restore.search_hit_mounted(4097.0), None);

        let mut restore = fresh_search_hit();
        assert!(!restore.replayed_search(Some(B), 120.0, 800.0));
        assert_eq!(restore.search_hit_mounted(4097.0), None);

        let mut restore = fresh_search_hit();
        assert!(restore.hold(0.0, None, 4000.0));
        restore.settled(0.0);
        assert_eq!(restore.search_hit_mounted(4097.0), None);
        assert!(!restore.replayed_search(Some(B), 5041.0, 4300.0));
    }

    #[test]
    fn input_other_scrolls_time_and_navigation_end_the_search_replay_check() {
        let mut restore = fresh_search_hit();
        restore.reader_acts(None);
        assert!(!restore.replayed_search(Some(B), 5041.0, 894.0));

        let mut restore = fresh_search_hit();
        assert!(!restore.replayed_search(Some(B), 90.0, 800.0));
        assert!(!restore.replayed_search(Some(B), 5041.0, 894.0));

        let mut restore = fresh_search_hit();
        assert!(!restore.replayed_search(Some(B), 5041.0, 670.0 + BROWSER_SCROLLS));

        let mut restore = fresh_search_hit();
        assert_eq!(restore.arrive(A, false, None), Some(5041.0));
        assert_eq!(restore.arrive(B, false, None), Some(0.0));
        restore.framed(0.0, 800.0);
        restore.settled(0.0);
        assert!(!restore.replayed_search(Some(B), 5041.0, 894.0));
    }

    /// A was read to 1500 and the reader has come back to it from B. The page is 265 px high.
    fn back_to_a_short_page(parts: u32) -> Restore {
        let mut restore = Restore::default();
        read(&mut restore, A, 1500.0);
        read(&mut restore, B, 40.0);
        for _ in 0..parts {
            restore.part_added();
        }
        assert_eq!(restore.arrive(A, false, None), Some(1500.0));
        restore.framed(265.0, 0.0);
        restore
    }

    /// The scroll is the reader's.
    fn is_read(restore: &Restore, entry: u32) -> bool {
        restore.has_arrived(entry) && !restore.is_holding()
    }

    fn y(restore: &Restore, entry: u32) -> Option<f64> {
        restore.known(entry).and_then(|left| left.y)
    }

    fn goes_to(restore: &mut Restore, y: f64, now: f64) -> Option<Target> {
        restore.target(y, now).map(|(to, _)| to)
    }

    #[test]
    fn late_rows_below_and_above_bring_the_page_back_until_it_is_whole() {
        let mut restore = back_to_a_short_page(2);
        // The first rows come below the place, and the page can reach it.
        restore.part_done();
        assert_eq!(
            goes_to(&mut restore, 265.0, 20.0),
            Some(Target::Offset(1500.0))
        );
        assert!(!restore.settled(1500.0));
        assert!(!restore.scrolled(Some(A), 1500.0, 30.0));
        assert!(restore.is_holding());
        // The last ones come above it, much later. The offset was reached long ago, and still counts.
        restore.part_done();
        assert_eq!(
            goes_to(&mut restore, 1500.0, 9000.0),
            Some(Target::Offset(1500.0))
        );
        assert!(restore.settled(1540.0));
        // The page is whole. The place that the row is at now is the reader's.
        assert!(is_read(&restore, A));
        assert_eq!(y(&restore, A), Some(1540.0));
        assert!(restore.returned());
    }

    #[test]
    fn a_page_without_late_rows_is_the_readers_after_one_frame() {
        let mut restore = back_to_a_short_page(0);
        assert!(restore.target(265.0, 16.0).is_some());
        assert!(restore.settled(1500.0));
        assert!(restore.scrolled(Some(A), 1600.0, 20.0));
        assert_eq!(y(&restore, A), Some(1600.0));
    }

    #[test]
    fn the_browsers_own_scroll_ends_nothing_and_is_not_recorded() {
        let mut restore = Restore::default();
        read(&mut restore, A, 5000.0);
        read(&mut restore, B, 40.0);
        // Back: the browser is on A already, and scrolls the page of B.
        assert!(!restore.scrolled(Some(A), 1748.0, 0.0));
        assert_eq!((y(&restore, A), y(&restore, B)), (Some(5000.0), Some(40.0)));
        restore.part_added();
        restore.arrive(A, false, None);
        // Before the arrival frame, and once after it.
        assert!(!restore.scrolled(Some(A), 1748.0, 5.0));
        restore.framed(5000.0, 16.0);
        assert!(!restore.scrolled(Some(A), 4800.0, 30.0));
        assert_eq!(
            goes_to(&mut restore, 4800.0, 40.0),
            Some(Target::Offset(5000.0))
        );
        assert_eq!(y(&restore, A), Some(5000.0));
    }

    // Back from Touch of Combustion (#1272). Neither the arrival nor the next
    // frame scrolls the empty Search placeholder. The saved offset stays put.
    fn back_to_pending_hits() -> Restore {
        let mut restore = Restore::default();
        read(&mut restore, A, 2416.0);
        restore.reader_acts(Some(control("hit")));
        read(&mut restore, B, 0.0);
        restore.part_added();
        assert_eq!(restore.arrive(A, false, None), Some(2416.0));
        restore.framed(0.0, 72.0);
        assert_eq!(
            goes_to(&mut restore, 0.0, 102.0),
            Some(Target::Offset(2416.0))
        );
        assert!(!restore.settled(0.0));
        restore
    }

    #[test]
    fn the_first_scroll_can_wait_for_the_hit_even_when_results_take_over_a_second() {
        for drawn in [258.0, 738.0, 1296.0] {
            let mut restore = back_to_pending_hits();
            restore.part_done();
            assert_eq!(
                restore.target(0.0, drawn),
                Some((Target::Offset(2416.0), Some(control("hit"))))
            );
            assert!(restore.settled(2416.0));
            // After the handoff even a scroll with no preceding input is the reader's.
            assert!(restore.scrolled(Some(A), 0.0, drawn + 50.0));
            assert_eq!(y(&restore, A), Some(0.0));
        }
    }

    #[test]
    fn a_reader_can_take_over_before_the_results_or_between_two_parts() {
        let mut restore = back_to_pending_hits();
        restore.reader_acts(None);
        restore.part_done();
        assert_eq!(restore.target(0.0, 738.0), None);

        let mut restore = back_to_pending_hits();
        restore.part_added();
        restore.part_done();
        // The first part made the offset reachable. A second movement, as
        // from a scrollbar, must stand when the remaining rows arrive.
        assert!(!restore.scrolled(Some(A), 2416.0, 118.0));
        assert!(!restore.settled(2416.0));
        assert!(restore.scrolled(Some(A), 0.0, 140.0));
        restore.part_done();
        assert_eq!(restore.target(0.0, 738.0), None);
        assert_eq!(y(&restore, A), Some(0.0));
    }

    #[test]
    fn a_reader_who_acts_during_a_restore_is_not_moved_again() {
        let mut restore = back_to_a_short_page(1);
        restore.reader_acts(None);
        assert!(restore.scrolled(Some(A), 20.0, 50.0));
        restore.part_done();
        assert_eq!(restore.target(20.0, 60.0), None);
        assert_eq!(y(&restore, A), Some(20.0));
        // Without a scroll the place that they left stays saved.
        let mut restore = back_to_a_short_page(1);
        restore.reader_acts(None);
        assert_eq!(restore.target(265.0, 60.0), None);
        assert_eq!(y(&restore, A), Some(1500.0));
    }

    #[test]
    fn a_reader_who_scrolls_without_an_event_wins_at_the_second_scroll_or_after_the_limit() {
        // A scrollbar that is dragged gives one scroll after the other.
        let mut restore = back_to_a_short_page(1);
        assert!(!restore.scrolled(Some(A), 200.0, 100.0));
        assert!(restore.scrolled(Some(A), 120.0, 116.0));
        assert_eq!(restore.target(120.0, 130.0), None);
        // A screen reader can scroll once.
        let mut restore = back_to_a_short_page(1);
        assert!(restore.scrolled(Some(A), 200.0, BROWSER_SCROLLS + 1.0));
        assert_eq!(restore.target(200.0, BROWSER_SCROLLS + 20.0), None);
        // It can also do so within the limit, and the rows come after it.
        let mut restore = back_to_a_short_page(1);
        assert!(!restore.scrolled(Some(A), 200.0, 900.0));
        assert_eq!(restore.target(200.0, BROWSER_SCROLLS + 1.0), None);
        assert!(is_read(&restore, A));
    }

    #[test]
    fn a_shorter_chapter_clamps_the_scroll_during_a_draw() {
        let mut restore = back_to_a_short_page(1);
        let link = control("heading");
        restore.left(A).control = Some(link.clone());
        let before = 1500.0;
        restore.link_drawn(before, before);
        assert!(restore.follows_link(&link, before, 20.0));

        // The last 100 px below the view vanish as a section shrinks by 300 px.
        // The browser moves up 200 px and the heading is still 100 px too high.
        let clamped = 1300.0;
        assert!(restore.follows_link(&link, before, 35.0));
        let wanted = clamped + 200.0 - link.top.unwrap();
        restore.link_drawn(wanted, wanted);
        assert!(!restore.scrolled(Some(A), 1200.0, 40.0));
        assert_eq!(y(&restore, A), Some(1200.0));
        assert!(restore.scrolled(Some(A), 1160.0, 50.0));
        assert!(!restore.follows_link(&link, 1160.0, 60.0));
        assert!(restore.hold(1160.0, Some(control("another")), 70.0));
        assert!(!restore.follows_link(&link, 1160.0, 80.0));
    }

    #[test]
    fn a_heading_aligned_on_arrival_yields_before_the_first_text_draw() {
        let mut restore = Restore::default();
        read(&mut restore, A, 1500.0);
        read(&mut restore, B, 40.0);
        restore.part_added();
        restore.arrive(A, false, None);
        restore.link_drawn(1100.0, 1100.0);
        restore.framed(1100.0, 10.0);
        assert!(restore.scrolled(Some(A), 1060.0, 20.0));
        assert_eq!(restore.target(1060.0, 30.0), None);
    }

    #[test]
    fn a_drawn_link_follows_the_text_but_yields_to_the_first_scroll() {
        let mut restore = back_to_a_short_page(1);
        restore.link_drawn(1500.0, 1500.0);
        assert!(!restore.scrolled(Some(A), 1500.0, 20.0));
        restore.link_drawn(1170.5, 1171.0);
        assert!(!restore.scrolled(Some(A), 1171.0, 40.0));
        assert!(restore.scrolled(Some(A), 1131.0, 60.0));
        assert_eq!(restore.target(1131.0, 70.0), None);
        assert_eq!(y(&restore, A), Some(1131.0));
    }

    #[test]
    fn a_clamped_link_still_allows_the_browser_to_scroll_once() {
        let mut restore = back_to_a_short_page(1);
        restore.link_drawn(1500.0, 265.0);
        assert!(!restore.scrolled(Some(A), 0.0, 20.0));
        assert_eq!(
            restore.target(0.0, 40.0),
            Some((Target::Offset(1500.0), None))
        );
    }

    #[test]
    fn a_part_that_never_answers_leaves_the_page_at_its_place_and_the_scroll_to_the_reader() {
        let mut restore = back_to_a_short_page(2);
        restore.part_done();
        assert!(restore.target(265.0, 20.0).is_some());
        assert!(!restore.settled(1500.0));
        assert!(restore.scrolled(Some(A), 1700.0, 60_000.0));
        assert_eq!(y(&restore, A), Some(1700.0));
        // The next page counts it too, and is the reader's at once all the same.
        assert_eq!(restore.arrive(3, false, None), None);
        restore.framed(0.0, 0.0);
        assert!(is_read(&restore, 3));
    }

    #[test]
    fn a_page_left_in_the_middle_of_its_restore_keeps_its_place() {
        let mut restore = back_to_a_short_page(1);
        assert_eq!(restore.arrive(B, false, None), Some(40.0));
        // The rows of A come while B waits for its frame, and after it.
        restore.part_done();
        assert_eq!(restore.target(265.0, 20.0), None);
        restore.framed(40.0, 30.0);
        assert_eq!(
            goes_to(&mut restore, 40.0, 40.0),
            Some(Target::Offset(40.0))
        );
        assert!(restore.settled(40.0));
        assert_eq!((y(&restore, A), y(&restore, B)), (Some(1500.0), Some(40.0)));
    }

    #[test]
    fn two_fast_backs_restore_the_second_page() {
        let mut restore = Restore::default();
        read(&mut restore, A, 1000.0);
        read(&mut restore, B, 2000.0);
        read(&mut restore, 3, 10.0);
        // The frame of B never runs: the second Back comes first.
        assert_eq!(restore.arrive(B, false, None), Some(2000.0));
        assert_eq!(restore.arrive(A, false, None), Some(1000.0));
        restore.framed(1000.0, 16.0);
        assert!(restore.settled(1000.0));
        assert_eq!(
            (y(&restore, A), y(&restore, B)),
            (Some(1000.0), Some(2000.0))
        );
    }

    #[test]
    fn a_new_visit_is_the_readers_from_its_frame_on() {
        let mut restore = Restore::default();
        restore.part_added();
        restore.arrive(A, false, None);
        assert!(!restore.scrolled(Some(A), 900.0, 0.0));
        restore.framed(0.0, 0.0);
        assert_eq!((restore.is_holding(), y(&restore, A)), (false, Some(0.0)));
        // An address that names a place: the page has not drawn it yet, so there is no offset.
        restore.arrive(B, true, None);
        restore.framed(0.0, 0.0);
        assert_eq!(y(&restore, B), None);
        assert!(restore.scrolled(Some(B), 700.0, 0.0));
        assert_eq!(y(&restore, B), Some(700.0));
    }

    #[test]
    fn continue_reading_holds_its_place_while_rows_come() {
        let place = Place {
            block: 3,
            ..Default::default()
        };
        let mut restore = Restore::default();
        restore.part_added();
        assert_eq!(restore.arrive(A, false, Some(place.clone())), None);
        restore.framed(0.0, 0.0);
        restore.part_done();
        assert_eq!(
            goes_to(&mut restore, 0.0, 9000.0),
            Some(Target::Place(place.clone()))
        );
        assert!(restore.settled(4000.0));
        assert!(!restore.returned());
        // Back to that entry goes to the offset, whatever is asked.
        restore.arrive(B, false, None);
        assert_eq!(restore.arrive(A, false, Some(place)), Some(4000.0));
    }

    #[test]
    fn a_link_that_is_tapped_while_continue_reading_loads_leaves_its_place_to_back() {
        let mut restore = Restore::default();
        restore.part_added();
        restore.arrive(A, false, Some(Place::default()));
        restore.framed(700.0, 0.0);
        assert_eq!(y(&restore, A), Some(700.0));
        // The place moves down with the first rows, and more are still to come.
        restore.part_added();
        restore.part_done();
        assert!(restore.target(700.0, 100.0).is_some());
        assert!(!restore.settled(1200.0));
        restore.reader_acts(None);
        restore.arrive(B, false, None);
        assert_eq!(restore.arrive(A, false, None), Some(1200.0));
    }

    #[test]
    fn back_wins_over_the_place_in_the_address_and_a_rewritten_address_does_not_lose_to_it() {
        let mut restore = Restore::default();
        restore.arrive(A, true, None);
        restore.framed(0.0, 0.0);
        restore.scrolled(Some(A), 9000.0, 0.0);
        restore.arrive(B, false, None);
        restore.framed(0.0, 0.0);
        assert_eq!(restore.arrive(A, true, None), Some(9000.0));
        restore.framed(9000.0, 0.0);
        // The app writes another address on the entry on screen, such as an old id's new one.
        assert_eq!(restore.arrive(A, true, None), None);
        assert_eq!(restore.arrive(A, false, None), Some(9000.0));
    }

    #[test]
    fn a_choice_does_not_move_the_page_and_back_from_it_does() {
        let mut restore = Restore::default();
        read(&mut restore, A, 300.0);
        // A choice adds entry B and the page stays. Left without a scroll, it has 300.
        assert_eq!(restore.stay(B, 300.0), None);
        assert_eq!(y(&restore, B), Some(300.0));
        restore.scrolled(Some(B), 3000.0, 0.0);
        // The rows change under the page, so the offset can be out of reach until they are there.
        restore.part_added();
        assert_eq!(restore.stay(A, 3000.0), Some(300.0));
        restore.framed(300.0, 0.0);
        restore.part_done();
        assert!(restore.target(300.0, 20.0).is_some());
        assert!(restore.settled(300.0));
        assert_eq!(restore.stay(B, 300.0), Some(3000.0));
        assert_eq!(
            (y(&restore, A), y(&restore, B)),
            (Some(300.0), Some(3000.0))
        );
    }

    #[test]
    fn an_address_that_changes_on_the_entry_keeps_a_restore_and_ends_a_new_visit() {
        let mut restore = back_to_a_short_page(1);
        assert_eq!(restore.stay(A, 265.0), None);
        assert!(restore.is_holding());
        // Its frame was cancelled by the change, so the change scrolls instead.
        restore.arrive(B, false, None);
        assert_eq!(restore.stay(B, 0.0), Some(40.0));
        restore.arrive(3, false, None);
        assert_eq!(restore.stay(3, 0.0), None);
        assert!(is_read(&restore, 3));
        // Typing in a page that was restored: it is another list now.
        restore.arrive(B, false, None);
        restore.framed(40.0, 0.0);
        restore.reader_acts(None);
        assert_eq!(restore.stay(B, 40.0), None);
        assert!(!restore.returned());
    }

    #[test]
    fn an_address_that_is_rewritten_on_the_entry_on_screen_is_no_return() {
        let mut restore = Restore::default();
        restore.arrive(A, false, None);
        restore.framed(0.0, 0.0);
        // `Use this set` on Manage books: the page stays at its offset and is not held there, so
        // the scroll to the answer counts.
        assert_eq!(restore.arrive(A, false, None), Some(0.0));
        assert!(!restore.returned());
        restore.framed(0.0, 100.0);
        assert!(!restore.is_holding());
        assert!(restore.scrolled(Some(A), 322.0, 110.0));
        assert_eq!(y(&restore, A), Some(322.0));
        // A rewrite during a return leaves the return as it is.
        let mut restore = back_to_a_short_page(1);
        assert_eq!(restore.arrive(A, false, None), y(&restore, A));
        assert!(restore.returned());
    }

    #[test]
    fn the_control_that_was_pressed_is_how_the_page_was_left() {
        let mut restore = Restore::default();
        read(&mut restore, A, 300.0);
        restore.reader_acts(Some(control("a")));
        restore.arrive(B, false, None);
        restore.framed(0.0, 0.0);
        // A press on B that leads nowhere, and then Back by the browser's button.
        restore.reader_acts(Some(control("button")));
        restore.arrive(A, false, None);
        restore.framed(300.0, 0.0);
        assert_eq!(restore.target(300.0, 0.0).unwrap().1, Some(control("a")));
        assert_eq!(restore.known(B).unwrap().control, None);
        // Forward from A: the reader did not leave it by the link this time.
        restore.arrive(B, false, None);
        assert_eq!(restore.known(A).unwrap().control, None);
        // Something else in between: the page was not left by the link.
        restore.reader_acts(Some(control("a")));
        restore.reader_acts(None);
        restore.arrive(3, false, None);
        assert_eq!(restore.known(B).unwrap().control, None);
    }

    #[test]
    fn a_disclosure_is_kept_for_the_entry_that_the_browser_is_on() {
        let key = || "contents".to_string();
        let mut restore = Restore::default();
        read(&mut restore, A, 300.0);
        restore.disclose(Some(A), key(), true, true);
        restore.disclose(Some(A), key(), false, false);
        assert_eq!(restore.known(A).unwrap().disclosures, [(key(), false)]);
        // The page being left can still report a toggle.
        restore.disclose(Some(B), key(), true, false);
        assert_eq!(restore.known(B), None);
        // Back builds the page with the block open, before the app closes it.
        read(&mut restore, B, 40.0);
        restore.arrive(A, false, None);
        restore.disclose(Some(A), key(), true, true);
        assert_eq!(restore.known(A).unwrap().disclosures, [(key(), false)]);
    }

    #[test]
    fn a_page_that_is_built_again_under_the_reader_goes_back_to_their_row() {
        let mut restore = Restore::default();
        restore.arrive(A, true, None);
        // Before the arrival frame the page has a place to go to already.
        assert!(!restore.hold(0.0, None, 0.0));
        restore.framed(0.0, 0.0);
        restore.scrolled(Some(A), 1200.0, 0.0);
        assert!(restore.hold(1200.0, Some(control("row")), 5000.0));
        restore.part_added();
        // Without its rows the page is short, and the browser moves it.
        assert!(!restore.scrolled(Some(A), 0.0, 5010.0));
        assert_eq!(
            restore.target(0.0, 5020.0),
            Some((Target::Offset(1200.0), Some(control("row"))))
        );
        assert!(!restore.settled(0.0));
        restore.part_done();
        assert!(restore.target(0.0, 5100.0).is_some());
        assert!(restore.settled(1180.0));
        assert_eq!(restore.known(A).unwrap().y, Some(1180.0));
    }

    #[test]
    fn a_new_entry_of_the_page_on_screen_knows_the_disclosures_before_it() {
        let mut restore = Restore::default();
        read(&mut restore, A, 300.0);
        assert!(restore.disclosed_before().is_empty());
        restore.disclose(Some(A), "contents".into(), true, false);
        restore.stay(B, 300.0);
        assert_eq!(restore.disclosed_before(), [("contents".into(), true)]);
    }

    #[test]
    fn a_saved_place_can_be_written_down() {
        let left = Left {
            y: Some(12.5),
            control: Some(control("a")),
            shown: Some(2),
            disclosures: vec![("contents".into(), true)],
        };
        let text = serde_json::to_string(&left).unwrap();
        assert_eq!(serde_json::from_str::<Left>(&text).unwrap(), left);
    }

    #[test]
    fn a_reload_brings_back_the_page_on_screen_and_those_before_it() {
        let mut restore = Restore::default();
        read(&mut restore, A, 1500.0);
        restore.reader_acts(Some(control("a")));
        restore.arrive(B, false, None);
        restore.framed(0.0, 0.0);
        restore.scrolled(Some(B), 900.0, 0.0);
        // A return that the reload cuts short goes where it went.
        let mut cut = Restore::load(&restore.save("#/b", None).unwrap(), "#/b");
        assert_eq!(cut.arrive(A, false, None), Some(1500.0));
        cut.part_added();
        cut.framed(200.0, 0.0);
        let mut cut = Restore::load(&cut.save("#/a", Some(control("row"))).unwrap(), "#/a");
        assert_eq!(cut.arrive(A, false, None), Some(1500.0));
        assert_eq!(cut.known(A).unwrap().control, Some(control("a")));

        let text = restore.save("#/b", Some(control("row"))).unwrap();
        let mut after = Restore::load(&text, "#/b");
        assert_eq!(after.arrive(B, true, None), Some(900.0));
        assert!(after.returned());
        assert_eq!(after.known(B).unwrap().control, Some(control("row")));
        after.framed(900.0, 0.0);
        assert!(after.settled(900.0));
        assert_eq!(after.arrive(A, false, None), Some(1500.0));
        assert_eq!(after.known(A).unwrap().control, Some(control("a")));
        // A new visit is one: nothing is known of it.
        assert_eq!(after.arrive(3, false, None), None);

        // The same entry with another address is another page. The ones before it stay.
        let mut after = Restore::load(&text, "#/c");
        assert_eq!(after.arrive(B, false, None), None);
        assert_eq!(after.arrive(A, false, None), Some(1500.0));
    }

    #[test]
    fn a_page_at_its_top_keeps_no_row() {
        let mut restore = Restore::default();
        restore.arrive(A, false, None);
        restore.framed(0.0, 0.0);
        let after = Restore::load(&restore.save("#/", Some(control("row"))).unwrap(), "#/");
        assert_eq!(after.known(A).unwrap().control, None);
    }

    #[test]
    fn a_record_that_is_damaged_foreign_or_too_large_is_not_used() {
        let mut restore = Restore::default();
        assert_eq!(restore.save("#/", None), None);
        read(&mut restore, A, 1500.0);
        let text = restore.save("#/", None).unwrap();
        let other = text.replace("\"format\":2", "\"format\":1");
        assert_ne!(text, other);
        for damaged in ["", "{}", "[1]", &text[..text.len() / 2], &other] {
            assert!(Restore::load(damaged, "#/").known(A).is_none(), "{damaged}");
        }
        // The oldest entries go first.
        for entry in 10..60 {
            restore.arrive(entry, false, None);
            restore.disclose(Some(entry), "x".repeat(4000), true, false);
        }
        let text = restore.save("#/", None).unwrap();
        assert!(text.len() <= SAVED_BYTES);
        let after = Restore::load(&text, "#/");
        assert!(after.known(A).is_none());
        assert!(after.known(59).is_some());
    }

    #[test]
    fn a_key_of_the_browser_is_not_the_readers() {
        assert!(is_page_key("Tab", false));
        assert!(is_page_key("ArrowDown", true));
        for (key, combined) in [
            ("ArrowLeft", true),
            ("[", true),
            ("Alt", true),
            ("Shift", false),
        ] {
            assert!(!is_page_key(key, combined), "{key}");
        }
    }
}
