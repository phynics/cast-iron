//! The text of a chapter page (#1184): the chapter reads on as one text, each section under its
//! heading, with the index of a long page (`views::page_index`).
//!
//! The page starts with every heading in its place, so the index, a heading list and the address
//! of a section work at once. The texts come after them, the ones near the reader first
//! (`chapter_text::next_piece`): a long chapter is spread over dozens of files, and drawing all of it
//! takes a phone seconds. Each frame draws a part that a slow phone can finish, until all is there,
//! because Find in page and printing need the whole text. A text that comes above the reader must
//! not move the page (#666): the heading that they read under is held where it is.
//!
//! Back returns to the place in the text, not to the offset: the offset counts what was drawn at
//! that moment.

use crate::chapter_text::{Piece, marks, may_repeat, next_piece, own_text, pieces};
use crate::library::{Library, LibraryError};
use crate::page_index::{Row, worth_an_index};
use crate::route::{self, Route, Stop, late_part};
use crate::store::ChapterStop;
use crate::views::book::unreadable_book;
use crate::views::option_list::covered_to;
use crate::views::page_index::{Page, PageIndex};
use crate::views::rich::{InChapter, chapter_text};
use crate::views::sources::page_text;
use crate::views::util::{Shared, section_label};
use cast_iron_schema::books::Hide;
use cast_iron_schema::{Block, BookNode, EntryId};
use leptos::prelude::*;
use leptos::task::{spawn_local, tick};
use std::cell::{Cell, RefCell};
use std::collections::BTreeSet;
use std::rc::Rc;

/// How long the drawing of one part may take, in milliseconds. The page answers a finger between
/// two parts.
const PART_MS: f64 = 30.0;

/// The first part, in characters of text: about two screens of a phone.
const FIRST_PART: usize = 3000;

/// How much of the page's text a part holds at least and at most.
const PART_SIZES: (usize, usize) = (800, 40_000);

/// How far under the sticky bar the reader reads, in pixels: a heading that a jump put at the top of
/// the view is the one that they read under.
const READING_LINE: f64 = 48.0;

/// The unit of the place that a history entry keeps ([`route::keep_shown`]): the piece in the high
/// bits, and the pixels from its heading to the top of the view in the low ones.
const PIXELS: u32 = 1 << 20;

/// The text of one section, as it is drawn.
struct Text {
    body: Vec<Block>,
    page: Option<String>,
}

/// What an entry gives to the page.
type Read = Rc<(Vec<Block>, Option<String>)>;

struct Chapter {
    library: Library,
    source: String,
    pieces: Vec<Piece>,
    drawn: Vec<RwSignal<Option<Shared<Text>>>>,
    read: RefCell<Vec<Option<Read>>>,
    /// The piece that the reader is at, and how far they are past its heading.
    at: Cell<(usize, f64)>,
    /// The part of a pixel that the last scroll left. Safari scrolls by whole pixels, and a chapter
    /// comes in enough parts to add them up to a line.
    rest: Cell<f64>,
}

/// The height in the view of the start of a piece. The first piece has no heading of its own.
fn top_of(piece: &Piece) -> Option<f64> {
    let id = if piece.depth == 0 {
        TEXT_ID
    } else {
        piece.id.as_str()
    };
    let element = document().get_element_by_id(id)?;
    Some(element.get_bounding_client_rect().top())
}

const TEXT_ID: &str = "chapter-text";

async fn next_frame() {
    let (tell, told) = futures::channel::oneshot::channel();
    request_animation_frame(move || {
        let _ = tell.send(());
    });
    let _ = told.await;
}

fn length(body: &[Block]) -> usize {
    // The stored form counts the links and cells of a table, which cost more than their letters.
    body.iter()
        .map(|block| match block {
            Block::Table(table) => {
                let rows = table.head.iter().chain(&table.body).chain(&table.foot);
                rows.map(|row| row.cells.len() * 60).sum()
            }
            Block::StatBlock { rows, .. } => rows.len() * 120,
            Block::List { items, .. } => items.iter().map(|item| 60 + length(item)).sum(),
            Block::Quote { content } => length(content),
            Block::Heading { content, .. } | Block::Paragraph { content, .. } => {
                60 + crate::views::rich::plain_text(content).len()
            }
            Block::EntryLink { .. } => 120,
        })
        .sum()
}

impl Chapter {
    /// The piece that the reader is at: the last one that starts above the reading line.
    fn look(&self) -> (usize, f64) {
        let line = covered_to() + READING_LINE;
        let (mut low, mut high) = (0, self.pieces.len());
        while high - low > 1 {
            let middle = low.midpoint(high);
            match top_of(&self.pieces[middle]) {
                Some(top) if top <= line => low = middle,
                _ => high = middle,
            }
        }
        (low, top_of(&self.pieces[low]).map_or(0.0, |top| -top))
    }

    /// Notes where the reader is, for Back and for Continue reading. While the app moves the page,
    /// and while the browser is already on another entry of the history, that is not their place.
    fn follow(&self) {
        if route::has_arrived() && !route::holds_offset() {
            let (piece, past) = self.look();
            self.at.set((piece, past));
            let past = (past + f64::from(PIXELS / 2))
                .round()
                .clamp(0.0, f64::from(PIXELS - 1));
            route::keep_shown(piece as u32 * PIXELS + past as u32);
        }
    }

    /// The place that the history entry on screen was left at.
    fn left_at(&self) -> Option<(usize, f64)> {
        if !route::returns_below_top() {
            return None;
        }
        let kept = route::kept_shown()?;
        let piece = (kept / PIXELS) as usize;
        let past = f64::from(kept % PIXELS) - f64::from(PIXELS / 2);
        (piece < self.pieces.len()).then_some((piece, past))
    }

    /// The piece that holds the place an address names: its heading, or a heading or note in its
    /// text.
    fn named(&self, anchor: &str) -> Option<usize> {
        let id = anchor.trim_start_matches("fnref-");
        let id = id.split_once('~').map_or(id, |(id, _)| id);
        self.pieces.iter().position(|piece| piece.id == id)
    }

    /// Reads the entry of a piece, with the entries of the chapter that are in the same file: a
    /// file is large, so it is read once.
    async fn load(&self, at: usize) -> Result<Read, LibraryError> {
        if let Some(read) = self.read.borrow()[at].clone() {
            return Ok(read);
        }
        let shard_of = |entry: &EntryId| self.library.stub(entry).map(|stub| stub.shard.as_str());
        if let Some(path) = self.pieces[at].entry.as_ref().and_then(shard_of) {
            let entries = self.library.shard_once(path).await?;
            for (piece, slot) in self.pieces.iter().zip(self.read.borrow_mut().iter_mut()) {
                if let Some(id) = &piece.entry
                    && slot.is_none()
                    && shard_of(id) == Some(path)
                    && let Some(entry) = entries.iter().find(|entry| entry.id == *id)
                {
                    let page = entry
                        .sources
                        .iter()
                        .find(|citation| citation.publication == self.source)
                        .and_then(|citation| page_text(citation.page.as_deref()));
                    *slot = Some(Rc::new((entry.body.clone(), page)));
                }
            }
        }
        // A row without an entry, and one that the library lacks, is a heading.
        Ok(self.read.borrow_mut()[at]
            .get_or_insert_with(Default::default)
            .clone())
    }

    /// The text of a piece. An entry above others can hold a copy of their text, so a long one waits
    /// for them.
    async fn text(&self, at: usize) -> Result<Text, LibraryError> {
        let read = self.load(at).await?;
        let (body, page) = &*read;
        let under = at + 1..self.pieces[at].end;
        let mut below = BTreeSet::new();
        if !under.is_empty() && may_repeat(body) {
            for piece in under {
                below.extend(marks(&self.load(piece).await?.0));
            }
        }
        let is_printed = |id: &EntryId| {
            let mut entries = self.pieces.iter().filter_map(|piece| piece.entry.as_ref());
            entries.any(|entry| entry == id)
        };
        Ok(Text {
            body: own_text(body, &self.pieces[at].title, is_printed, &below),
            page: page.clone(),
        })
    }

    /// Draws `part`, and keeps the heading `held` where it is in the view.
    async fn draw(&self, part: Vec<(usize, Text)>, held: Option<usize>) {
        let place = |at: Option<usize>| {
            at.filter(|at| *at > 0)
                .and_then(|at| top_of(&self.pieces[at]))
        };
        let (before, scrolls) = (place(held), route::scroll_generation());
        for (at, text) in part {
            self.drawn[at].try_set(Some(Shared::new(text)));
        }
        // The signals draw in the task after this one, before the frame is painted.
        tick().await;
        if let Some(before) = before
            && scrolls == route::scroll_generation()
            && let Some(after) = place(held)
        {
            let by = after - before + self.rest.get();
            if by.abs() <= 0.1 {
                self.rest.set(by);
                return;
            }
            window().scroll_by_with_x_and_y(0.0, by);
            let left = place(held).map_or(0.0, |now| now - before + self.rest.get());
            // More than a pixel is the end of the page, which no later scroll makes good.
            self.rest.set(if left.abs() < 1.0 { left } else { 0.0 });
        }
    }

    /// Draws the whole chapter. `start` is the piece that the page opens at.
    async fn run(&self, start: usize, back_to: Option<(usize, f64)>) -> Result<(), LibraryError> {
        let mut waits = vec![true; self.pieces.len()];
        // The heading that opened an entry can be well below the reading line.
        // Text between them can still grow or shrink after the view first fills.
        let heading = route::ReturnLink::chapter_heading();
        let mut late = back_to
            .filter(|_| heading.is_none())
            .map(|place| (place, late_part()));
        let mut size = FIRST_PART;
        let mut here = start;
        while let Some(first) = next_piece(&waits, here) {
            let (mut part, mut length_of_part, mut next) = (Vec::new(), 0, Some(first));
            while let Some(at) = next {
                let text = self.text(at).await?;
                waits[at] = false;
                length_of_part += length(&text.body);
                part.push((at, text));
                // Another file would take the time of this part.
                next = next_piece(&waits, here)
                    .filter(|&at| length_of_part < size && self.read.borrow()[at].is_some());
            }
            next_frame().await;
            // The page can be gone by now.
            if self.drawn[0].try_with_untracked(|_| ()).is_none() {
                return Ok(());
            }
            let began = crate::diagnostics::now();
            let returning = heading.as_ref().and_then(|link| {
                let before = route::scrolled_to();
                link.held_at(before).then_some((link, before))
            });
            let held = if late.is_some() || returning.is_some() {
                None
            } else {
                Some(self.look().0)
            };
            self.draw(part, held).await;
            if let Some((link, before)) = returning {
                link.keep(before);
            }
            // The next part is as much as this phone draws in the time.
            let took = (crate::diagnostics::now() - began).max(1.0);
            let fits = length_of_part as f64 * (PART_MS / took).min(2.0);
            size = (fits as usize).clamp(PART_SIZES.0, PART_SIZES.1);
            if let Some((place, _)) = &late {
                // The arrival scrolls the page first.
                while !route::has_arrived() && route::is_current_arrival() {
                    next_frame().await;
                }
                let is_there = self.fills_view(&waits, *place);
                if route::holds_offset() {
                    if let Some(top) = top_of(&self.pieces[place.0]) {
                        route::put_place(route::scrolled_to() + top + place.1);
                    }
                    if is_there {
                        late = None;
                    }
                } else {
                    late = None;
                }
            }
            here = match &late {
                Some((place, _)) => place.0,
                None => self.look().0,
            };
        }
        Ok(())
    }

    /// Whether the text that the view shows is drawn, when the reader is at `place`.
    fn fills_view(&self, waits: &[bool], (piece, past): (usize, f64)) -> bool {
        let Some(next) = (piece..waits.len()).find(|&at| waits[at]) else {
            return true;
        };
        let view = window()
            .inner_height()
            .ok()
            .and_then(|height| height.as_f64());
        match (
            top_of(&self.pieces[next]),
            top_of(&self.pieces[piece]),
            view,
        ) {
            (Some(end), Some(start), Some(view)) => next > piece && end - start - past > view,
            _ => true,
        }
    }

    /// Keeps where the reader stopped, for `Continue reading` of the book. A reader who has only
    /// looked at the start of the chapter keeps the place that they had.
    fn save(&self, chapter: &str) {
        let (at, _) = self.at.get();
        let entry = self.pieces[..=at]
            .iter()
            .rev()
            .find_map(|piece| piece.entry.clone());
        if let Some(entry) = entry.filter(|_| at > 0) {
            let (source, version) = (self.source.clone(), self.library.version().to_string());
            let stop = ChapterStop {
                chapter: chapter.to_string(),
                anchor: self.pieces[at].id.clone(),
            };
            spawn_local(async move {
                let now = js_sys::Date::now();
                let _ =
                    crate::store::record_chapter_point(&source, &entry, stop, now, &version).await;
            });
        }
    }
}

/// The rows of the index: the sections, and the ones under them.
fn index_rows(pieces: &[Piece]) -> Vec<Row> {
    let shown = pieces.iter().filter(|piece| matches!(piece.depth, 1 | 2));
    shown
        .map(|piece| Row {
            nested: piece.depth > 1,
            ..Row::part(
                Some(Stop::Anchor(piece.id.clone())),
                section_label(&piece.title),
                None,
            )
        })
        .collect()
}

/// The index and the text of `chapter`. `node` is its row of the book tree, at `path`. `kinds` links
/// the lists of what the text leaves out, and is all that a chapter without rules has.
pub(super) fn chapter_body(
    library: &Library,
    source: &str,
    chapter: &str,
    node: &BookNode,
    path: &[usize],
    hide: Hide<'_>,
    kinds: Option<AnyView>,
) -> AnyView {
    let pieces = pieces(node, path, hide);
    if pieces.len() == 1 && pieces[0].entry.is_none() {
        return kinds.into_any();
    }
    let page = Shared::new(Chapter {
        library: library.clone(),
        source: source.to_string(),
        drawn: pieces.iter().map(|_| RwSignal::new(None)).collect(),
        read: RefCell::new(vec![None; pieces.len()]),
        at: Cell::new((0, 0.0)),
        rest: Cell::new(0.0),
        pieces,
    });
    let rows = index_rows(&page.pieces);
    let has_index = worth_an_index(&rows);
    let index = has_index.then(|| {
        let of = Page::Chapter {
            source: source.to_string(),
            chapter: chapter.to_string(),
        };
        view! { <PageIndex page=of rows /> }
    });
    let failed = RwSignal::new(None::<String>);
    let sections: Vec<AnyView> = (0..page.pieces.len())
        .map(|at| section(&page, at, chapter))
        .collect();
    let back_to = page.left_at();
    let anchor = route::use_route()
        .get_untracked()
        .anchor()
        .and_then(|anchor| page.named(&anchor));
    let start = back_to.map(|(piece, _)| piece).or(anchor).unwrap_or(0);
    {
        let page = page.clone();
        // Back must not show the place before the text around it is there.
        let part = late_part();
        spawn_local(async move {
            let done = page.run(start, back_to).await;
            drop(part);
            if let Err(error) = done {
                failed.try_set(Some(error.to_string()));
            }
        });
    }
    let scroll = {
        let page = page.clone();
        window_event_listener(leptos::ev::scroll, move |_| page.follow())
    };
    let hidden = {
        let (page, chapter) = (page.clone(), chapter.to_string());
        window_event_listener_untyped("visibilitychange", move |_| {
            if document().visibility_state() == web_sys::VisibilityState::Hidden {
                page.save(&chapter);
            }
        })
    };
    let left = chapter.to_string();
    on_cleanup(move || {
        scroll.remove();
        hidden.remove();
        page.save(&left);
    });
    view! {
        <div class="chapter-read" class:has-index=has_index>
            {index}
            <div id=TEXT_ID class="chapter-text" lang="en">
                {kinds}
                {move || failed.get().map(unreadable_book)}
                {super::link_preview::prose(sections.into_any(), false, false)}
            </div>
        </div>
    }
    .into_any()
}

/// One section: its heading, which opens the entry, with the printed page beside it, and the text.
fn section(chapter: &Shared<Chapter>, at: usize, of: &str) -> AnyView {
    let piece = &chapter.pieces[at];
    let drawn = chapter.drawn[at];
    let level = (piece.depth + 1).min(6) as u8;
    let head = (piece.depth > 0).then(|| {
        let title = section_label(&piece.title);
        let id = piece.id.clone();
        let title = match &piece.entry {
            Some(entry) => {
                let href = Route::Entry {
                    id: entry.clone(),
                    anchor: piece.anchor.clone(),
                    book: Some(chapter.source.clone()),
                    chain: None,
                    section: None,
                    arch: Default::default(),
                }
                .href();
                view! { <a href=href>{title}</a> }.into_any()
            }
            None => title.into_any(),
        };
        let heading = match level {
            2 => view! { <h2 id=id>{title}</h2> }.into_any(),
            3 => view! { <h3 id=id>{title}</h3> }.into_any(),
            4 => view! { <h4 id=id>{title}</h4> }.into_any(),
            5 => view! { <h5 id=id>{title}</h5> }.into_any(),
            _ => view! { <h6 id=id>{title}</h6> }.into_any(),
        };
        let page = move || {
            drawn.with(|text| {
                let page = text.as_ref()?.page.clone()?;
                Some(view! { <span class="muted">{page}</span> })
            })
        };
        view! { <div class="chapter-head">{heading}{page}</div> }
    });
    let (entry, id) = (piece.entry.clone(), piece.id.clone());
    let (source, of) = (chapter.source.clone(), of.to_string());
    let text = move || {
        drawn.with(|text| match (text, &entry) {
            (Some(text), Some(entry)) => {
                let place = InChapter {
                    source: &source,
                    chapter: &of,
                    id: &id,
                    level,
                };
                chapter_text(&text.body, entry, &place).into_any()
            }
            (None, Some(_)) => view! { <div class="chapter-wait"></div> }.into_any(),
            _ => ().into_any(),
        })
    };
    view! { {head}{text} }.into_any()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::page_index::Row;

    #[test]
    fn the_index_lists_two_levels_and_the_text_the_rest() {
        let piece = |id: &str, depth| Piece {
            id: id.into(),
            title: id.into(),
            depth,
            entry: None,
            anchor: None,
            end: 0,
        };
        let pieces = [
            piece("", 0),
            piece("sec-a", 1),
            piece("sec-b", 2),
            piece("sec-c", 3),
            piece("sec-d", 1),
        ];
        let rows: Vec<(String, bool)> = index_rows(&pieces)
            .into_iter()
            .map(|Row { name, nested, .. }| (name, nested))
            .collect();
        assert_eq!(
            rows,
            [
                ("sec-a".to_string(), false),
                ("sec-b".into(), true),
                ("sec-d".into(), false)
            ]
        );
    }
}
