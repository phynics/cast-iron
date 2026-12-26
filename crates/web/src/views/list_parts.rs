//! A long list in parts under headings, drawn a few rows in each frame (#1041).
//!
//! The rows at the place that the address names are drawn first, and then those nearest to the
//! reader. The rows that are still to come have a box of their height in their place, so the scroll
//! bar and every heading are where they will be. The height is a guess from the rows that are there;
//! when the rows of a box above the view arrive, the page is scrolled by the difference in the same
//! frame, so the text on screen stays. Back to a list that this session drew uses the heights that
//! its rows had, so the page is as high as the reader left it before a row is drawn.

use crate::route::{self, late_part, returns_to_place};
use crate::views::util::{Shared, effect};
use leptos::prelude::*;
use std::cell::{Cell, RefCell};
use wasm_bindgen::JsCast;

/// How many rows one frame adds. A whole list has more than a thousand, and an older phone needs
/// seconds for them.
const ROWS_PER_FRAME: usize = 40;

/// How many lists keep the heights of their rows.
const KEPT_LISTS: usize = 6;

thread_local! {
    /// The height of a row, from the last list that was measured.
    static ROW: Cell<f64> = const { Cell::new(80.0) };
    static HEIGHTS: RefCell<Vec<(String, Vec<f64>)>> = const { RefCell::new(Vec::new()) };
}

/// Rows under one heading. `anchor` is the id of the heading.
pub(super) struct Part {
    pub anchor: String,
    pub rows: Vec<usize>,
}

/// Some rows of one part, which one frame draws.
struct Chunk {
    part: usize,
    rows: Vec<usize>,
    drawn: RwSignal<bool>,
    /// The height that its rows had, or are guessed to have.
    height: RwSignal<f64>,
}

fn chunks_of(parts: &[Part], heights: Option<&[f64]>) -> Vec<Chunk> {
    let mut chunks = Vec::new();
    for (part, held) in parts.iter().enumerate() {
        for rows in held.rows.chunks(ROWS_PER_FRAME) {
            let guess = ROW.get() * rows.len() as f64;
            let known = heights.and_then(|heights| heights.get(chunks.len()).copied());
            chunks.push(Chunk {
                part,
                rows: rows.to_vec(),
                drawn: RwSignal::new(false),
                height: RwSignal::new(known.unwrap_or(guess)),
            });
        }
    }
    chunks
}

/// The chunks that one frame draws, from `first` on: as many as hold [`ROWS_PER_FRAME`] rows, so
/// that a list that a filter made short is there at once.
fn one_frame(sizes: &[usize], first: usize) -> std::ops::Range<usize> {
    let mut held = 0;
    let more = sizes[first..].iter().take_while(|size| {
        let room = held < ROWS_PER_FRAME;
        held += **size;
        room
    });
    first..first + more.count()
}

/// The sections of the list. `key` names the list with its filters. `at` is the heading that the
/// address names. `draw` gives the rows.
pub(super) fn drawn_near_reader(
    key: String,
    parts: Vec<Part>,
    heads: Vec<AnyView>,
    at: Memo<Option<String>>,
    draw: impl Fn(&[usize]) -> AnyView + 'static,
) -> AnyView {
    let list = NodeRef::<leptos::html::Div>::new();
    let width = window().inner_width().ok().and_then(|width| width.as_f64());
    let key = format!("{key} {}", width.unwrap_or_default());
    let returns = returns_to_place();
    let known = HEIGHTS.with_borrow(|all| {
        let held = all.iter().find(|(held, _)| *held == key);
        held.map(|(_, heights)| heights.clone()).filter(|_| returns)
    });
    let chunks = Shared::new(chunks_of(&parts, known.as_deref()));
    let sizes: Vec<usize> = chunks.iter().map(|chunk| chunk.rows.len()).collect();
    let first_of = {
        let anchors: Vec<String> = parts.iter().map(|part| part.anchor.clone()).collect();
        let chunks = chunks.clone();
        move |anchor: &str| {
            let part = anchors.iter().position(|held| held == anchor)?;
            chunks.iter().position(|chunk| chunk.part == part)
        }
    };
    // A page that returns to a place and does not know the heights has to draw all of it.
    let whole = returns && known.is_none();
    let start = at.get_untracked().and_then(|at| first_of(&at)).unwrap_or(0);
    let now = match whole {
        true => 0..chunks.len(),
        // The place to return to is known when the page has scrolled to it.
        false if returns => 0..0,
        false => one_frame(&sizes, start),
    };
    for chunk in &chunks[now] {
        chunk.drawn.set(true);
    }
    // A jump to a heading has its rows there before the page scrolls.
    {
        let (chunks, sizes) = (chunks.clone(), sizes.clone());
        effect(move || {
            if let Some(first) = at.get().and_then(|at| first_of(&at)) {
                for chunk in &chunks[one_frame(&sizes, first)] {
                    if !chunk.drawn.get_untracked() {
                        chunk.drawn.set(true);
                    }
                }
            }
        });
    }
    if !whole {
        let part = late_part();
        let run = Run {
            list,
            chunks: chunks.clone(),
            sizes,
            key,
            part: Shared::new(Cell::new(Some(part))),
            rest: Shared::new(Cell::new(0.0)),
        };
        // Heights that were kept are the real ones. A guess in their place would move the page.
        let guessed = known.is_none();
        request_animation_frame(move || match guessed {
            true => run.begin(),
            false => run.next(),
        });
    }
    let draw = Shared::new(draw);
    let sections = heads
        .into_iter()
        .enumerate()
        .map(|(part, head)| {
            let rows = (0..chunks.len())
                .filter(|&i| chunks[i].part == part)
                .map(|i| {
                    let (chunks, draw) = (chunks.clone(), draw.clone());
                    move || {
                        let chunk = &chunks[i];
                        if chunk.drawn.get() {
                            return draw(&chunk.rows);
                        }
                        let height = chunk.height;
                        view! {
                            <li class="rows-to-come" aria-hidden="true" data-chunk=i
                                style:height=move || format!("{}px", height.get())></li>
                        }
                        .into_any()
                    }
                })
                .collect_view();
            view! {
                <section class="level-group">
                    {head}
                    <ul class="spell-rows">{rows}</ul>
                </section>
            }
        })
        .collect_view();
    view! { <div node_ref=list class="rows-in-parts">{sections}</div> }.into_any()
}

/// What draws the rest of a list.
#[derive(Clone)]
struct Run {
    list: NodeRef<leptos::html::Div>,
    chunks: Shared<Vec<Chunk>>,
    sizes: Vec<usize>,
    key: String,
    part: Shared<Cell<Option<route::LatePart>>>,
    /// The part of a pixel by which the last scroll missed. A browser rounds each scroll, and over
    /// many of them the text would creep by some pixels.
    rest: Shared<Cell<f64>>,
}

impl Run {
    /// Takes the height of a row from the rows that are there, and gives it to the boxes.
    fn begin(self) {
        let Some(list) = self.list.try_get_untracked().flatten() else {
            return;
        };
        let known = self.chunks.iter().any(|chunk| chunk.drawn.get_untracked());
        let rows: usize = (self.chunks.iter())
            .filter(|chunk| chunk.drawn.get_untracked())
            .map(|chunk| chunk.rows.len())
            .sum();
        let sections = list.children();
        let mut drawn = 0.0;
        for at in 0..sections.length() {
            if let Some(rows) = sections
                .item(at)
                .and_then(|section| section.last_element_child())
            {
                drawn += height_of(&rows);
            }
        }
        for chunk in self.chunks.iter().filter(|c| !c.drawn.get_untracked()) {
            drawn -= chunk.height.get_untracked();
        }
        let row = drawn / rows.max(1) as f64;
        if known && row > 10.0 {
            ROW.set(row);
            self.keep_place(&list, || {
                for chunk in self.chunks.iter().filter(|c| !c.drawn.get_untracked()) {
                    chunk.height.set(row * chunk.rows.len() as f64);
                }
            });
        }
        self.next();
    }

    fn next(self) {
        request_animation_frame(move || self.step());
    }

    /// Draws the rows nearest to the reader.
    fn step(self) {
        let Some(list) = self.list.try_get_untracked().flatten() else {
            // The list is gone.
            self.part.take();
            return;
        };
        let view = window().inner_height().ok().and_then(|h| h.as_f64());
        let view = view.unwrap_or_default();
        let mut nearest: Option<(f64, usize, bool)> = None;
        let boxes = list.query_selector_all(".rows-to-come").ok();
        for at in 0..boxes.as_ref().map_or(0, |boxes| boxes.length()) {
            let found = boxes.as_ref().and_then(|boxes| boxes.item(at));
            let Some(found) = found.and_then(|node| node.dyn_into::<web_sys::Element>().ok())
            else {
                continue;
            };
            let Some(i) = found
                .get_attribute("data-chunk")
                .and_then(|i| i.parse::<usize>().ok())
            else {
                continue;
            };
            let place = found.get_bounding_client_rect();
            // Rows below come before rows as far above: most readers go down.
            let away = if place.bottom() < 0.0 {
                -place.bottom() * 2.0
            } else {
                (place.top() - view).max(0.0)
            };
            if nearest.is_none_or(|(held, _, _)| away < held) {
                nearest = Some((away, i, place.bottom() <= 0.0));
            }
        }
        let Some((_, first, above)) = nearest else {
            self.keep_heights(&list);
            self.part.take();
            return;
        };
        let these = match above {
            // One box at a time, from the lowest up.
            true => first..first + 1,
            false => one_frame(&self.sizes, first),
        };
        self.keep_place(&list, || {
            for chunk in &self.chunks[these] {
                if !chunk.drawn.get_untracked() {
                    chunk.drawn.set(true);
                }
            }
        });
        self.next();
    }

    /// Makes a change to the rows and keeps the first text of the view where it is.
    fn keep_place(&self, list: &web_sys::HtmlElement, change: impl FnOnce()) {
        let held = first_in_view(list);
        let before = held.as_ref().map(top_of);
        change();
        let (Some(held), Some(before)) = (held, before) else {
            return;
        };
        let rest = self.rest.clone();
        // The rows are in the document when the effects have run, which is before the paint.
        leptos::task::spawn_local(async move {
            leptos::task::tick().await;
            let by = top_of(&held) - before + rest.get();
            if by.abs() > 0.1 {
                window().scroll_by_with_x_and_y(0.0, by);
                let left = top_of(&held) - before + rest.get();
                // More than a pixel is the end of the page, which no later scroll makes good.
                rest.set(if left.abs() < 1.0 { left } else { 0.0 });
            } else {
                rest.set(by);
            }
        });
    }

    /// Keeps the heights of the drawn list for Back.
    fn keep_heights(&self, list: &web_sys::HtmlElement) {
        // The rows of a chunk stand in one list with those of the others, so each height is the
        // distance to the first row of the next chunk.
        let sections = list.children();
        let mut heights = vec![0.0; self.chunks.len()];
        for (i, chunk) in self.chunks.iter().enumerate() {
            let Some(rows) = sections
                .item(chunk.part as u32)
                .and_then(|section| section.last_element_child())
            else {
                return;
            };
            let first = self.chunks.iter().position(|held| held.part == chunk.part);
            let at = (i - first.unwrap_or(i)) * ROWS_PER_FRAME;
            let mains = rows.query_selector_all(":scope > :not(.mythic-row)").ok();
            let start_of =
                |at: usize| element_at(mains.as_ref()?, at as u32).map(|row| top_of(&row));
            let end = start_of(at + ROWS_PER_FRAME)
                .unwrap_or_else(|| rows.get_bounding_client_rect().bottom());
            heights[i] = start_of(at).map_or(0.0, |top| end - top);
        }
        HEIGHTS.with_borrow_mut(|all| {
            all.retain(|(held, _)| *held != self.key);
            if all.len() >= KEPT_LISTS {
                all.remove(0);
            }
            all.push((self.key.clone(), heights));
        });
    }
}

fn top_of(element: &web_sys::Element) -> f64 {
    element.get_bounding_client_rect().top()
}

fn element_at(list: &web_sys::NodeList, at: u32) -> Option<web_sys::Element> {
    list.item(at)?.dyn_into().ok()
}

/// The first group or row that starts in the view or below it. A pinned heading would move
/// independently of its rows, so measure its group. They are in the order of the page,
/// so a few reads find it among a thousand.
fn first_in_view(list: &web_sys::HtmlElement) -> Option<web_sys::Element> {
    let all = list.query_selector_all(".level-group, .spell-row").ok()?;
    let (mut low, mut high) = (0, all.length());
    while low < high {
        let at = (low + high) / 2;
        if top_of(&element_at(&all, at)?) < 0.0 {
            low = at + 1;
        } else {
            high = at;
        }
    }
    element_at(&all, low)
}

fn height_of(element: &web_sys::Element) -> f64 {
    element.get_bounding_client_rect().height()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_frame_draws_a_long_part_alone_and_several_short_ones_together() {
        assert_eq!(one_frame(&[40, 40, 5], 0), 0..1);
        assert_eq!(one_frame(&[3, 4, 36, 40], 0), 0..3);
        assert_eq!(one_frame(&[40, 3, 4], 1), 1..3);
        assert_eq!(one_frame(&[], 0), 0..0);
    }
}
