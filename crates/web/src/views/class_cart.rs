//! The class page's cart (#1105). The address holds the picks. Showing the printed class
//! changes only the view, so a reader can compare it without losing a selection.

use super::cart::{self, Cart, Held, Left, Picked};
use super::fresh::IntoFresh;
use super::page_index::{OutLink, Page, PageIndex};
use super::tool::{Notice, Opener, button, derive, live, memo, on, pressed, words};
use super::{icons, rich};
use crate::archetypes::Row;
use crate::class_build::{self, Addition, Class, Place};
use crate::class_sections::Section;
use crate::fmt::pluralize;
use crate::focus_guard::{FocusTicket, focus_by_id};
use crate::outline::Level;
use crate::page_index::Row as IndexRow;
use crate::route::{self, Route};
use cast_iron_schema::{Block, EntryId, Inline, RuleEntry};
use leptos::prelude::*;
use std::sync::Arc;

#[derive(Clone, Copy)]
pub struct ClassPage {
    data: StoredValue<Arc<Class>>,
    current: ReadSignal<Route>,
    pub picks: Memo<Vec<usize>>,
    shown: Memo<Vec<usize>>,
    places: Memo<Vec<Place>>,
    pub fits: Memo<bool>,
    printed: RwSignal<bool>,
    open: RwSignal<bool>,
    expected: StoredValue<Vec<usize>>,
    notice: RwSignal<Option<Notice>>,
    copied: RwSignal<Option<(String, bool)>>,
}

impl ClassPage {
    pub fn new(
        entry: &RuleEntry,
        rows: &[Row],
        body: &[Block],
        index: &[IndexRow],
        mut texts: Vec<(EntryId, Vec<Addition>)>,
    ) -> Self {
        let additions = rows
            .iter()
            .map(|r| {
                texts
                    .iter_mut()
                    .find(|(id, _)| id == &r.id)
                    .map(|(_, adds)| std::mem::take(adds))
                    .unwrap_or_default()
            })
            .collect();
        let data = StoredValue::new(Arc::new(Class {
            id: entry.id.clone(),
            title: entry.title.to_lowercase(),
            rows: rows.to_vec(),
            features: class_build::features(index, body),
            additions,
        }));
        let current = route::use_route();
        let picks = memo(move || {
            current.with(|route| {
                let data = data.get_value();
                match route {
                    Route::Entry { id, arch, .. } if *id == data.id => {
                        class_build::accepted(&data.rows, &arch.cart.picks)
                    }
                    _ => Vec::new(),
                }
            })
        });
        let printed = RwSignal::new(false);
        let shown = memo(move || {
            if printed.get() {
                Vec::new()
            } else {
                picks.get()
            }
        });
        let places = memo(move || shown.with(|picks| data.get_value().places(picks)));
        let fits = memo(move || !picks.with(Vec::is_empty) && current.with(|r| r.arch().cart.fits));
        let expected = StoredValue::new(picks.get_untracked());
        let notice = RwSignal::new(None);
        let copied = RwSignal::new(None);
        // Back and Forward can restore a different cart without rebuilding the class.
        // A local edit records the expected picks before replacing the address.
        super::util::effect(move || {
            let now = picks.get();
            if expected.with_value(|last| *last != now) {
                expected.set_value(now);
                notice.set(None);
                copied.set(None);
                printed.set(false);
            }
        });
        Self {
            data,
            current,
            picks,
            shown,
            places,
            fits,
            printed,
            open: RwSignal::new(false),
            expected,
            notice,
            copied,
        }
    }

    pub fn title(self) -> String {
        self.data().title.clone()
    }

    fn data(self) -> Arc<Class> {
        self.data.get_value()
    }

    fn address(self, key: Option<String>) -> String {
        let mut route = self.current.get();
        if let Route::Entry {
            anchor, section, ..
        } = &mut route
        {
            *section = key.is_none().then_some(Section::Archetypes);
            *anchor = key;
        }
        route.href()
    }

    fn settle(self, held: Held) {
        held.settle();
        let ticket = FocusTicket::take();
        if ticket.had_focus() {
            request_animation_frame(move || {
                if ticket.has_lost_focus() {
                    let _ = [cart::TITLE_ID, cart::BAR_ID, "class-archetypes"]
                        .iter()
                        .any(|id| focus_by_id(id));
                }
            });
        }
    }

    fn save(self, next: Vec<usize>, removed: Option<String>, control: Opener) {
        let data = self.data();
        let before = self.picks.get_untracked();
        let held = Held::take(control.as_ref());
        let mut route = self.current.get_untracked();
        let Route::Entry { arch, .. } = &mut route else {
            return;
        };
        arch.cart.picks = next.iter().map(|&p| data.rows[p].id.to_string()).collect();
        if next.is_empty() {
            arch.cart.fits = false;
        }
        self.expected.set_value(next);
        self.printed.set(false);
        self.copied.set(None);
        route::replace(&route);
        self.notice.set(removed.map(|text| Notice {
            text,
            actions: vec![(
                "Undo",
                on(move |control| self.save(before.clone(), None, control)),
            )],
        }));
        self.settle(held);
    }

    fn press(self, at: usize, control: Opener) {
        let data = self.data();
        if !data.rows[at].is_checked() {
            return;
        }
        let mut next = self.picks.get_untracked();
        let out = if next.contains(&at) {
            vec![at]
        } else {
            let out = class_build::fit(&data.rows, &next, at).out;
            next.push(at);
            out
        };
        next.retain(|p| !out.contains(p));
        let removed = (!out.is_empty()).then(|| format!("{} removed", self.names(&out)));
        self.save(next, removed, control);
    }

    fn names(self, picks: &[usize]) -> String {
        let data = self.data();
        picks
            .iter()
            .map(|&p| data.rows[p].title.as_str())
            .collect::<Vec<_>>()
            .join(" and ")
    }

    pub fn fits_row(self, at: usize) -> bool {
        let data = self.data();
        self.picks.with(|picks| {
            !picks.contains(&at)
                && data.rows[at].is_checked()
                && class_build::fit(&data.rows, picks, at).out.is_empty()
        })
    }

    pub fn action(self, at: usize) -> AnyView {
        let data = self.data();
        let row = &data.rows[at];
        if !row.is_checked() {
            let reason = if row.has_data() {
                format!(
                    "No class feature is recorded for {}.",
                    row.unresolved.join(", ")
                )
            } else {
                "The library does not say which features this archetype changes.".into()
            };
            return view! { <p class="arch-reason">"Not checked: "{reason}</p> }.into_fresh();
        }
        let fit = memo(move || {
            self.picks
                .with(|picks| class_build::fit(&self.data().rows, picks, at))
        });
        let added = memo(move || self.picks.with(|picks| picks.contains(&at)));
        let swap = memo(move || fit.with(|fit| !fit.out.is_empty()));
        let name = row.title.clone();
        let label = move || {
            if added.get() {
                format!("Added: {name}")
            } else if swap.get() {
                format!("Swap {} for {name}", self.names(&fit.get().out))
            } else {
                format!("Add {name}")
            }
        };
        let way = move || {
            if added.get() {
                "added"
            } else if swap.get() {
                "swap"
            } else {
                "add"
            }
        };
        let word = derive(move || {
            if added.get() {
                "Added"
            } else if swap.get() {
                "Swap"
            } else {
                "Add"
            }
            .to_string()
        });
        let note = live(move || {
            let fit = fit.get();
            let text = if swap.get() {
                format!("In place of {}", self.names(&fit.out))
            } else {
                fit.notes.join(" ")
            };
            if text.is_empty() {
                return ().into_any();
            }
            view! { <p class="arch-note">{text}</p> }.into_any()
        });
        view! {
            {note}
            <button type="button" class="btn alt-btn" data-way=way aria-label=label
              aria-pressed=move || added.get().to_string()
              on:click=move |event| self.press(at,pressed(&event))>{icons::check()}{words(word)}</button>
        }.into_fresh()
    }

    fn toggle(self, control: Opener) {
        let held = Held::take(control.as_ref());
        self.printed.update(|on| *on = !*on);
        self.open.set(false);
        self.settle(held);
    }

    fn switch(self) -> AnyView {
        let title = self.data().title.clone();
        let label = derive(move || {
            if self.printed.get() {
                format!("Show your {title}")
            } else {
                "Show as printed".into()
            }
        });
        button("text-btn", label, on(move |control| self.toggle(control)))
    }

    pub fn mode(self) -> AnyView {
        let text = derive(move || {
            if self.printed.get() {
                "As printed".into()
            } else {
                format!(
                    "With {}",
                    pluralize(self.picks.with(Vec::len), "archetype", "archetypes")
                )
            }
        });
        let warning = live(move || {
            let data = self.data();
            let mut notes = Vec::new();
            if self.current.with(|r| r.arch().cart.picks.len()) > self.picks.with(Vec::len) {
                notes.push("Some picks in the link are unavailable, unchecked or conflict with another pick.".to_string());
            }
            for p in self.shown.get() {
                let row = &data.rows[p];
                for t in &row.trades {
                    if data.applies(t)
                        && !data.features.iter().any(|f| f.anchor == t.feature.anchor)
                    {
                        notes.push(format!(
                            "{} {} {}. The class shows the printed values.",
                            row.title,
                            t.op.slug(),
                            t.printed
                        ));
                    }
                }
            }
            if notes.is_empty() {
                return ().into_any();
            }
            view! { <p class="hint">{notes.join(" ")}</p> }.into_any()
        });
        view! { <p class="cart-mode" hidden=move || self.picks.with(Vec::is_empty)><span>{words(text)}</span>{self.switch()}</p>{warning} }.into_fresh()
    }

    pub fn side(self, page: Page, index: Vec<IndexRow>, out: Option<OutLink>) -> AnyView {
        let index = live(move || {
            let rows = self.places.with(|places| self.data().index(&index, places));
            view! { <PageIndex page=page.clone() rows out=out.clone() /> }.into_fresh()
        });
        let picked = derive(move || {
            let data = self.data();
            self.picks
                .get()
                .into_iter()
                .map(|p| {
                    let row = &data.rows[p];
                    let key = self.places.with(|places| {
                        places
                            .iter()
                            .flat_map(|place| &place.here)
                            .find(|(pick, _)| *pick == p)
                            .map(|&(_, i)| data.additions[p][i].key.clone())
                    });
                    Picked {
                        name: row.title.clone(),
                        note: [row.replaces.clone(), row.alters.clone()]
                            .into_iter()
                            .flatten()
                            .collect::<Vec<_>>()
                            .join(" · "),
                        href: Some(self.address(key)),
                        remove: on(move |control| self.press(p, control)),
                    }
                })
                .collect()
        });
        let left = derive(move || {
            let data = self.data();
            let picks = self.picks.get();
            data.features
                .iter()
                .filter_map(|f| {
                    if picks.iter().any(|&p| data.rows[p].touches(&f.anchor)) {
                        return None;
                    }
                    let count = data
                        .rows
                        .iter()
                        .filter(|row| row.touches(&f.anchor))
                        .count();
                    (count > 0).then(|| Left {
                        name: f.name.clone(),
                        count,
                        noun: (" archetype", " archetypes"),
                        href: self.address(None),
                        go: on(move |_| {
                            self.open.set(false);
                            request_animation_frame(|| {
                                route::arrive_at_section(Section::Archetypes, true)
                            });
                        }),
                    })
                })
                .collect()
        });
        let copy = derive(move || {
            if matches!(self.copied.get(), Some((_, true))) {
                "Link copied"
            } else {
                "Copy link"
            }
            .to_string()
        });
        let fallback = live(move || match self.copied.get() {
            Some((link, false)) => {
                view! { <pre class="tool-copy" aria-label="Link" tabindex="0">{link}</pre> }
                    .into_any()
            }
            _ => ().into_any(),
        });
        let count = derive(move || self.picks.with(Vec::len));
        let cart = cart::cart(Cart {
            title: format!("Your {}", self.data().title),
            open: self.open,
            picked,
            count,
            left_title: "Still standard",
            left,
            notice: derive(move || self.notice.get()),
            actions: vec![
                self.switch(),
                button("text-btn", copy, on(move |_| self.copy())),
                button(
                    "text-btn",
                    "Remove all",
                    on(move |control| {
                        let many = pluralize(count.get_untracked(), "archetype", "archetypes");
                        self.save(Vec::new(), Some(format!("{many} removed")), control);
                    }),
                ),
                fallback,
            ],
        });
        view! { <div class="page-side"><div class="page-side-in">{cart}{index}</div></div> }
            .into_fresh()
    }

    fn copy(self) {
        let data = self.data();
        let mut route = Route::entry(data.id.clone());
        let picks = self.picks.get_untracked();
        if let Route::Entry { arch, .. } = &mut route {
            arch.cart.picks = picks.iter().map(|&p| data.rows[p].id.to_string()).collect();
        }
        let link = format!("{}{}", super::share_set::page_address(), route.href());
        leptos::task::spawn_local(async move {
            let copied = crate::js::copy_text(&link).await.is_ok();
            if self.picks.try_get_untracked().as_ref() == Some(&picks) {
                self.copied.try_set(Some((link, copied)));
            }
        });
    }

    /// The old heading keeps its address, even after a trade removes its text.
    pub fn feature(
        self,
        block: &Block,
        level: Level,
        gained: Option<Option<u8>>,
    ) -> Option<(usize, AnyView, AnyView)> {
        let Block::Heading {
            anchor: Some(anchor),
            content,
            ..
        } = block
        else {
            return None;
        };
        let data = self.data();
        let at = data.features.iter().position(|f| &f.anchor == anchor)?;
        let place = memo(move || self.places.with(|places| places[at].clone()));
        let content = content.clone();
        let view = live(move || {
            let data = self.data();
            let feature = &data.features[at];
            let place = place.get();
            let mut parts = vec![rich::class_head(
                level,
                &feature.anchor,
                gained,
                &content,
                place.replaced,
            )];
            for note in place.notes {
                parts.push(view! { <p class="pick-by">{note}</p> }.into_any());
            }
            if !place.replaced {
                parts.extend(rich::feature_prose(&feature.text));
            }
            parts.into_fresh()
        });
        let gains = live(move || {
            let data = self.data();
            let mut parts = Vec::new();
            for (p, i) in place.get().here {
                let add = &data.additions[p][i];
                let row = &data.rows[p];
                parts.push(rich::class_head(
                    level,
                    &add.key,
                    Some(add.head.level),
                    &[Inline::text(&add.head.printed)],
                    false,
                ));
                parts.push(view! { <p class="pick-by"><a href=Route::entry(row.id.clone()).href()>{row.title.clone()}</a>" · "{row.book.clone()}</p> }.into_any());
                parts.extend(rich::feature_prose(&add.body));
            }
            parts.into_fresh()
        });
        Some((data.features[at].text.len(), view, gains))
    }

    pub(super) fn special(self, level: u8, cell: rich::SpecialCell) -> AnyView {
        live(move || {
            let data = self.data();
            let picks = self.shown.get();
            let text = &cell.text;
            if picks.is_empty() {
                return cell.render(0..text.len()).into_fresh();
            }
            let mut out = Vec::new();
            let mut cursor = 0;
            for item in data.special(&picks, level, text) {
                if !item.replaced && !item.changed && item.new.is_empty() {
                    continue;
                }
                let beside = item.printed.is_some();
                if let Some(span) = item.printed {
                    let end = item.name_end;
                    out.extend(cell.render(cursor..span.start));
                    let name = cell.render(span.start..end);
                    if item.replaced {
                        out.push(
                            view! { <s>{name}</s><span class="sr-only">" (replaced)"</span> }
                                .into_any(),
                        );
                    } else {
                        out.extend(name);
                    }
                    out.extend(cell.render(end..span.end));
                    cursor = span.end;
                    if item.changed && !item.replaced {
                        out.push(view! { <span class="muted">" (changed)"</span> }.into_any());
                    }
                } else {
                    if !matches!(text.as_str(), "" | "-" | "—") {
                        out.extend(cell.render(cursor..text.len()));
                    }
                    cursor = text.len();
                    if !out.is_empty() {
                        out.push(", ".into_any());
                    }
                }
                for (p, i) in item.new {
                    let add = &data.additions[p][i];
                    let key = add.key.clone();
                    if beside {
                        out.push(" ".into_any());
                    }
                    out.push(view! { <a href=move || {self.address(Some(key.clone()))}>{add.head.name.clone()}</a> }.into_any());
                }
            }
            out.extend(cell.render(cursor..text.len()));
            out.into_fresh()
        })
    }
}
