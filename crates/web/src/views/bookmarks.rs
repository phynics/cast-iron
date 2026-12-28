//! Stars on an entry and on Home. The saved title identifies a star even after
//! its entry or heading disappears from the library.

use super::{entry_contents, icons, util::Shared};
use crate::library::{Library, use_library};
use crate::single_file::storage_off;
use crate::store::{self, Bookmark, BookmarkKey};
use crate::{js, route};
use cast_iron_schema::{EntryId, EntryKind, RuleEntry};
use leptos::prelude::*;
use leptos::task::spawn_local;

/// One row per saved item, newest first. An aliased row collapses onto its canonical target
/// and shows the target's id, while a retired or unknown row keeps its own id and snapshot.
pub fn shown_items(
    bookmarks: &[Bookmark],
    target_of: impl Fn(&EntryId) -> EntryId,
) -> Vec<Bookmark> {
    let mut out: Vec<Bookmark> = Vec::new();
    for bookmark in bookmarks {
        let target = bookmark.key.with_id(target_of(&bookmark.key.id));
        if !out.iter().any(|shown| shown.key == target) {
            out.push(Bookmark {
                key: target,
                ..bookmark.clone()
            });
        }
    }
    out
}

/// The title and the heading picker share one read and one write at a time.
#[derive(Clone, Copy)]
pub(super) struct EntryStars {
    id: StoredValue<EntryId>,
    kind: EntryKind,
    rows: RwSignal<Option<Vec<Bookmark>>>,
    writing: RwSignal<bool>,
    error: RwSignal<Option<String>>,
}

impl EntryStars {
    pub(super) fn load(entry: &RuleEntry) -> Self {
        let stars = Self {
            id: StoredValue::new(entry.id.clone()),
            kind: entry.kind,
            rows: RwSignal::new(None),
            writing: RwSignal::new(false),
            error: RwSignal::new(None),
        };
        spawn_local(stars.refresh(use_library(), entry.id.clone()));
        stars
    }

    async fn refresh(self, library: Library, id: EntryId) {
        let matches = |stored: &BookmarkKey| library.resolves_to(&stored.id, &id);
        let rows = match store::bookmarks_matching(matches).await {
            Ok(rows) => rows,
            Err(e) => {
                if !storage_off() {
                    self.error.try_set(Some(e.to_string()));
                }
                Vec::new()
            }
        };
        self.rows.try_set(Some(rows));
    }

    pub(super) fn button(self, anchor: Option<String>, title: String) -> impl IntoView {
        let library = use_library();
        let whole = anchor.is_none();
        let saved_anchor = anchor.clone();
        let pressed = Signal::derive(move || {
            self.rows.with(|rows| {
                rows.as_ref()
                    .is_some_and(|rows| rows.iter().any(|row| row.key.anchor == saved_anchor))
            })
        });
        let label = format!("Star {title}");
        let busy = move || self.writing.get() || self.rows.with(Option::is_none);
        let toggle = move |_| {
            if self.writing.get_untracked() || self.rows.with_untracked(Option::is_none) {
                return;
            }
            self.writing.set(true);
            self.error.set(None);
            let key = BookmarkKey {
                id: self.id.get_value(),
                anchor: anchor.clone(),
            };
            let title = title.clone();
            let library = library.clone();
            let remove = pressed.get_untracked();
            spawn_local(async move {
                let matches = |stored: &BookmarkKey| library.resolves_bookmark(stored, &key);
                let result = if remove {
                    store::delete_bookmarks_matching(matches).await.map(|_| ())
                } else {
                    let fresh = Bookmark::new(key.clone(), title, self.kind, js::now_ms());
                    store::put_bookmark_unless_matching(&fresh, matches)
                        .await
                        .map(|_| ())
                };
                match result {
                    Ok(()) => self.refresh(library, key.id).await,
                    Err(e) => {
                        self.error
                            .try_set(Some(format!("Could not update starred status: {e}")));
                    }
                }
                self.writing.try_set(false);
            });
        };
        view! {
            <div class="bookmark-control">
                <button class="btn star-btn" class:bookmark-toggle=whole type="button"
                    aria-label=label aria-pressed=move || pressed.get().to_string()
                    aria-disabled=move || busy().then_some("true") on:click=toggle>
                    {icons::star()}
                </button>
                {whole.then_some(move || self.error.get().map(|message| view! { <p class="error" role="alert">{message}</p> }))}
            </div>
        }
    }

    pub(super) fn heading_picker(
        self,
        entry: &RuleEntry,
        headings: Shared<Vec<entry_contents::Heading>>,
        race_page: Option<super::race_cart::RacePage>,
    ) -> Option<impl IntoView + use<>> {
        if headings.is_empty() {
            return None;
        }
        let title = entry.title.clone();
        let current = route::use_route();
        let open = RwSignal::new(false);
        let trigger = NodeRef::<leptos::html::Button>::new();
        Some(view! {
            <button class="text-btn heading-star-trigger" type="button" node_ref=trigger
                aria-expanded=move || open.get().to_string()
                on:click=move |_| open.update(|value| *value = !*value)>"Star a heading"</button>
            {move || open.get().then(|| {
                let mut headings = headings.to_vec();
                if let Some(page) = race_page {
                    page.append_shown(&mut headings);
                }
                let selected = current.with(|route| {
                    let anchor = route.anchor()?;
                    headings.iter().position(|h| h.anchor == anchor || h.title == anchor)
                }).unwrap_or(0);
                let labels = entry_contents::share_labels(&headings);
                let choices = headings.iter().zip(&labels).enumerate().map(|(i, (h, label))| view! {
                    <option value=h.anchor.clone() selected=i == selected prop:selected=i == selected>{label.clone()}</option>
                }).collect_view();
                let choice = RwSignal::new(headings[selected].anchor.clone());
                let title = title.clone();
                view! {
                    <div class="heading-star" on:keydown=move |event| {
                        if event.key() == "Escape" {
                            open.set(false);
                            if let Some(node) = trigger.get_untracked() { let _ = node.focus(); }
                        }
                    }>
                        <select aria-label="Heading to star" on:change=move |event| {
                            choice.set(event_target_value(&event));
                        }>{choices}</select>
                        {move || {
                            let anchor = choice.get();
                            headings.iter().position(|h| h.anchor == anchor).map(|i| {
                                self.button(Some(anchor), format!("{title} › {}", labels[i]))
                            })
                        }}
                    </div>
                }
            })}
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(entry: &str, title: &str, at: f64) -> Bookmark {
        Bookmark::new(EntryId::parse(entry).unwrap(), title, EntryKind::Spell, at)
    }

    #[test]
    fn shown_items_collapse_aliases_and_keep_retired_rows_under_their_own_id() {
        let rows = vec![
            row("legacy/a", "Old", 3.0),
            row("ref/rule/a", "New", 2.0),
            row("legacy/retired", "Gone", 1.0),
        ];
        let target_of = |stored: &EntryId| {
            if stored.as_str() == "legacy/a" {
                EntryId::parse("ref/rule/a").unwrap()
            } else {
                stored.clone()
            }
        };
        let shown = shown_items(&rows, target_of);
        assert_eq!(shown.len(), 2);
        assert_eq!(shown[0].key.id, EntryId::parse("ref/rule/a").unwrap());
        assert_eq!(shown[0].title_snapshot, "Old"); // the newest row of the group
        assert_eq!(shown[1].key.id, EntryId::parse("legacy/retired").unwrap());
        assert_eq!(shown[1].title_snapshot, "Gone");
    }
}
