//! The same scoped query in Creatures and Encounter. A change of scope is a choice in
//! history, typing is still a replacement, and switching scope never clears the field.

use super::name_filter::{FILTER_BY_NAME, name_field};
use super::search::marked;
use super::tool::{derive, on, segments};
use super::util::{Shared, effect};
use crate::library::{Library, LibraryError};
use crate::route::{Route, late_part, push, use_route};
use crate::stat_search::{StatIndex, Terms};
use cast_iron_schema::{EntryId, EntryKind, EntryStub};
use leptos::prelude::*;

#[derive(Clone, Copy)]
pub struct Scope {
    route: ReadSignal<Route>,
    pub active: Memo<bool>,
    wanted: Memo<String>,
    loaded: ReadSignal<Option<Result<Shared<StatIndex>, LibraryError>>, LocalStorage>,
}

impl Scope {
    pub fn new(library: &Library, wanted: Memo<String>) -> Self {
        let route = use_route();
        let active = Memo::new(move |_| {
            route.with(|r| {
                matches!(
                    r,
                    Route::BrowseKind {
                        stat_blocks: true,
                        ..
                    }
                )
            })
        });
        let (loaded, write) = signal_local(None);
        let library = library.clone();
        let mut started = false;
        effect(move || {
            // Only a scope change retries a failure. Leave an in-flight load or a
            // successful result alone when the reader switches back.
            if !active.get() || (started && !loaded.with_untracked(|r| matches!(r, Some(Err(_))))) {
                return;
            }
            started = true;
            write.set(None);
            let part = late_part();
            let library = library.clone();
            leptos::task::spawn_local(async move {
                write.try_set(Some(library.creature_stats().await.map(Shared::from_rc)));
                drop(part);
            });
        });
        Self {
            route,
            active,
            wanted,
            loaded,
        }
    }

    pub fn searching(self) -> bool {
        self.active.get() && self.wanted.with(|n| !n.is_empty())
    }

    pub fn pending(self) -> bool {
        self.searching() && self.loaded.with(Option::is_none)
    }

    pub fn error(self) -> Option<String> {
        self.searching().then(|| {
            self.loaded
                .with(|r| r.as_ref()?.as_ref().err().map(ToString::to_string))
        })?
    }

    pub fn matches(self) -> Option<Matches> {
        if !self.searching() {
            return None;
        }
        let index = self.loaded.with(|r| r.as_ref()?.as_ref().ok().cloned())?;
        Some(Matches {
            index,
            terms: self.wanted.with(|n| Terms::new(n)),
        })
    }

    fn switch(self, on: bool) {
        if self.active.get_untracked() != on {
            push(
                &self
                    .route
                    .get_untracked()
                    .with_group(None)
                    .with_stat_blocks(on),
            );
        }
    }

    pub fn field(self, name: Memo<String>) -> AnyView {
        let scope = segments(
            "Search creatures by",
            &["Name", "Stat block"],
            derive(move || usize::from(self.active.get())),
            on(move |index| self.switch(index == 1)),
        );
        let field = move || {
            let label = if self.active.get() {
                "Find in stat blocks"
            } else {
                FILTER_BY_NAME
            };
            name_field(label.to_string(), name.into(), |route, name| {
                let Route::BrowseKind {
                    kind: EntryKind::Creature,
                    stat_blocks,
                    name: previous,
                    ..
                } = &route
                else {
                    return None;
                };
                // Typing reuses the history entry. Removing old results does not
                // send closing toggles for their expanded fields.
                if *stat_blocks && *previous != name {
                    crate::route::forget_disclosures_under("stat-fields");
                }
                Some(route.with_group(None).with_name(name))
            })
        };
        view! {
            <div class="creature-query">
                {scope}
                {field}
            </div>
        }
        .into_any()
    }

    pub fn suggestion(self) -> Option<AnyView> {
        (!self.active.get() && self.wanted.with(|n| !n.is_empty())).then(|| {
            view! {
                <button type="button" class="count-action" on:click=move |_| self.switch(true)>
                    "Search stat blocks"
                </button>
            }
            .into_any()
        })
    }
}

pub struct Matches {
    index: Shared<StatIndex>,
    terms: Terms,
}

impl Matches {
    pub fn mask(&self, all: &[EntryStub]) -> Vec<bool> {
        all.iter()
            .map(|stub| self.index.matching(&stub.id, &self.terms).next().is_some())
            .collect()
    }

    pub fn lines(&self, id: &EntryId) -> AnyView {
        let mut lines = Vec::new();
        for set in self.index.matching(id, &self.terms) {
            let mut fields = Vec::new();
            for excerpt in set.excerpts(&self.terms) {
                let before = if excerpt.before { "… " } else { "" };
                let after = if excerpt.after { " …" } else { "" };
                fields.push(
                    view! {
                        <span class="stat-excerpt">
                            <b>{marked(excerpt.label, &excerpt.label_marks)}</b>" "
                            {before}{marked(excerpt.value, &excerpt.marks)}{after}
                        </span>
                    }
                    .into_any(),
                );
            }
            // Keep the disclosure outside the link, with just one link per named set.
            let rest = if fields.len() > 2 {
                fields.split_off(2)
            } else {
                Vec::new()
            };
            if let Some((title, anchor)) = &set.heading {
                lines.push(
                    view! {
                        <a href=Route::entry_at(id.clone(), Some(anchor.clone())).href()>
                            <strong>{title.clone()}</strong>" · "{fields}
                        </a>
                    }
                    .into_any(),
                );
            } else {
                lines.append(&mut fields);
            }
            if !rest.is_empty() {
                let label = crate::fmt::pluralize(rest.len(), "more field", "more fields");
                let anchor = set
                    .heading
                    .as_ref()
                    .map_or("", |(_, anchor)| anchor.as_str());
                let key = format!("{id}:{anchor}");
                lines.push(
                    view! {
                        <details data-keep=key><summary>{label}</summary>{rest}</details>
                    }
                    .into_any(),
                );
            }
        }
        view! { <div class="stat-matches" data-keep="stat-fields">{lines}</div> }.into_any()
    }
}
