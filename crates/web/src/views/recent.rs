//! Recently viewed entries, kept in the `meta` store under `recent`.
//!
//! Updates go through the `recents` signal that [`crate::app::AppCtx`] holds for the whole page.
//! The entry screen records a visit, and the empty search and Home show the list. All use that one
//! signal, so a visit whose write lands later still appears there, without a reload.
//!
//! The stored list is never replaced with the signal's. Each write reads it and applies the changes
//! in one transaction, so a failed read loses no history.

use crate::library::Library;
use crate::store;
pub use crate::store::Recent;
use crate::views::continue_reading::live_target;
use crate::views::util::kind_name;
use cast_iron_schema::EntryId;
use leptos::prelude::*;
use serde::Deserialize;
use serde_json::Value;
use std::cell::RefCell;

pub const KEY: &str = store::KEY_RECENT;
pub const MAX_RECENT: usize = 12;

/// A stored row. One that this version cannot read is not shown, and is written back as it is.
type Row = Value;

/// One change to the history that the store may not have yet.
enum Change {
    Visit(Recent),
    Clear,
}

/// The changes that wait for the store, oldest first. A change leaves only when a write has taken
/// it, so a visit made while the stored history cannot be read joins it at the next write that
/// works. At most one writer runs at a time.
#[derive(Default)]
struct Queue {
    pending: Vec<Change>,
    writing: bool,
    /// Writes that worked. The startup read compares it, so that an older answer cannot replace
    /// the list of a later write.
    written: u64,
}

thread_local! {
    static QUEUE: RefCell<Queue> = RefCell::new(Queue::default());
}

fn apply(list: &mut Vec<Recent>, change: &Change) {
    match change {
        Change::Visit(item) => push_recent(list, item.clone()),
        Change::Clear => list.clear(),
    }
}

/// The visits that this version can show, without duplicates and capped.
fn from_stored(rows: &[Row]) -> Vec<Recent> {
    let mut list: Vec<Recent> = Vec::new();
    for item in rows.iter().filter_map(|row| Recent::deserialize(row).ok()) {
        if !list.iter().any(|earlier| earlier.id == item.id) {
            list.push(item);
        }
    }
    list.truncate(MAX_RECENT);
    list
}

/// The stored value after `changes`, and the visits in it. The rows that cannot be read stay,
/// after the others, until a clear. A value that is no list is left alone, until a clear.
fn edited(stored: Option<Value>, changes: &[Change]) -> (Value, Vec<Recent>) {
    let cleared = changes.iter().any(|change| matches!(change, Change::Clear));
    let rows = match stored {
        Some(Value::Array(rows)) if !cleared => rows,
        Some(other) if !cleared => return (other, Vec::new()),
        _ => Vec::new(),
    };
    let mut list = from_stored(&rows);
    for change in changes {
        apply(&mut list, change);
    }
    let next = list
        .iter()
        .filter_map(|item| serde_json::to_value(item).ok())
        .chain(
            rows.into_iter()
                .filter(|row| Recent::deserialize(row).is_err()),
        )
        .collect();
    (Value::Array(next), list)
}

/// Writes the waiting changes in one transaction. Returns how many it took and the stored list,
/// or `None` when the store could not be read or written, which changes nothing.
async fn write() -> (usize, Option<Vec<Recent>>) {
    let (count, clears) = QUEUE.with_borrow(|queue| {
        let clears = queue.pending.iter().any(|c| matches!(c, Change::Clear));
        (queue.pending.len(), clears)
    });
    // A clear needs no read, so it works while the stored list cannot be read.
    let written = if clears {
        let (next, list) = QUEUE.with_borrow(|queue| edited(None, &queue.pending[..count]));
        store::set_meta(KEY, &next).await.map(|()| list)
    } else {
        store::update_meta(KEY, |stored| {
            QUEUE.with_borrow(|queue| edited(stored, &queue.pending[..count]))
        })
        .await
    };
    (count, written.ok())
}

/// Writes until nothing waits, and shows the stored history with each write that works. A failed
/// write is tried again with the next change.
async fn persist(recents: RwSignal<Vec<Recent>>) {
    if QUEUE.with_borrow_mut(|queue| std::mem::replace(&mut queue.writing, true)) {
        return;
    }
    loop {
        if QUEUE.with_borrow(|queue| queue.pending.is_empty()) {
            break;
        }
        match write().await {
            (count, Some(mut list)) => {
                QUEUE.with_borrow_mut(|queue| {
                    queue.pending.drain(..count);
                    queue.written += 1;
                    for change in &queue.pending {
                        apply(&mut list, change);
                    }
                });
                show(recents, list);
            }
            // Another change arrived during the write: try once more with it.
            (count, None) if QUEUE.with_borrow(|queue| queue.pending.len() > count) => {}
            _ => break,
        }
    }
    QUEUE.with_borrow_mut(|queue| queue.writing = false);
}

fn show(recents: RwSignal<Vec<Recent>>, list: Vec<Recent>) {
    if recents.with_untracked(|current| *current != list) {
        recents.set(list);
    }
}

/// Puts `item` first, drops an older copy of it, and keeps at most [`MAX_RECENT`].
pub fn push_recent(list: &mut Vec<Recent>, item: Recent) {
    list.retain(|r| r.id != item.id);
    list.insert(0, item);
    list.truncate(MAX_RECENT);
}

/// Reads the stored history into `recents`. The app calls this once, at startup. The changes that
/// still wait for the store are applied to the answer, so a visit or a clear made during the read
/// holds. A read that fails changes nothing.
pub async fn load_into(recents: RwSignal<Vec<Recent>>) {
    let before = QUEUE.with_borrow(|queue| queue.written);
    let Ok(stored) = store::get_meta::<Vec<Row>>(KEY).await else {
        return;
    };
    let mut list = from_stored(&stored.unwrap_or_default());
    let current = QUEUE.with_borrow(|queue| {
        for change in &queue.pending {
            apply(&mut list, change);
        }
        queue.written == before
    });
    if current {
        show(recents, list);
    }
    persist(recents).await;
}

/// Shows a change at once and asks for it to be written.
async fn change(recents: RwSignal<Vec<Recent>>, change: Change) {
    recents.update(|list| apply(list, &change));
    QUEUE.with_borrow_mut(|queue| queue.pending.push(change));
    persist(recents).await;
}

pub async fn record(recents: RwSignal<Vec<Recent>>, id: EntryId, title: String) {
    change(recents, Change::Visit(Recent { id, title })).await;
}

/// Empties the history, so the clear survives a reload.
pub async fn clear(recents: RwSignal<Vec<Recent>>) {
    change(recents, Change::Clear).await;
}

/// The visits to show, newest first. `resolve` maps a stored id to the entry that it opens now, and
/// drops one that is gone. Two stored ids of one entry are one row, with the entry's own title.
pub fn visible<T>(
    recents: &[Recent],
    resolve: impl Fn(&EntryId) -> Option<(EntryId, T)>,
) -> Vec<(EntryId, T)> {
    let mut seen = std::collections::BTreeSet::new();
    recents
        .iter()
        .filter_map(|item| {
            let row = resolve(&item.id)?;
            seen.insert(row.0.clone()).then_some(row)
        })
        .collect()
}

/// The last entries that the reader opened, while one of their books is active: the id, the title
/// and the kind.
pub fn viewed(library: &Library, recents: &[Recent]) -> Vec<(EntryId, (String, &'static str))> {
    visible(recents, |stored| {
        let id = live_target(library, stored)?;
        let stub = library.stub(&id)?;
        (library.is_entry_active(&id)).then(|| (id, (stub.title.clone(), kind_name(stub.kind))))
    })
}

/// Loads the aliases when a visit has an id that the catalog lacks. It answers once they are there.
pub async fn ready(library: &Library, recents: RwSignal<Vec<Recent>>) {
    let unknown = |list: &Vec<Recent>| list.iter().any(|item| library.stub(&item.id).is_none());
    if !library.aliases_loaded() && recents.with_untracked(unknown) {
        let _ = library.ensure_aliases().await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn r(n: usize) -> Recent {
        Recent {
            id: EntryId::parse(format!("a/e-{n}")).unwrap(),
            title: format!("E{n}"),
        }
    }

    #[test]
    fn a_stored_legacy_visit_resolves_to_the_kept_entry() {
        let stored = |id: &str| Recent {
            id: EntryId::parse(id).unwrap(),
            title: "Old".to_owned(),
        };
        let recents = [
            stored("ref/tech-misc/silverdisk"),
            stored("ref/rule/hierophant"),
            // The same kept entry twice is one row.
            stored("ref/rule/hierophant"),
            // Nothing keeps this one, so it is dropped.
            stored("ref/rule/gone"),
        ];
        let rows = visible(&recents, |entry| {
            let (id, title) = match entry.as_str() {
                "ref/tech-misc/silverdisk" => ("ref/tech-misc/battery", "Battery"),
                "ref/rule/hierophant" => ("ref/rule/mythic/hierophant", "Hierophant"),
                _ => return None,
            };
            Some((EntryId::parse(id).unwrap(), title))
        });
        assert_eq!(
            rows.iter()
                .map(|(id, title)| (id.as_str(), *title))
                .collect::<Vec<_>>(),
            [
                ("ref/tech-misc/battery", "Battery"),
                ("ref/rule/mythic/hierophant", "Hierophant"),
            ]
        );
    }

    fn stored(list: &[usize]) -> Value {
        json!(list.iter().map(|n| r(*n)).collect::<Vec<_>>())
    }

    #[test]
    fn newest_first_without_duplicates_and_capped() {
        let mut list = Vec::new();
        for n in 0..20 {
            push_recent(&mut list, r(n));
        }
        assert_eq!(list.len(), MAX_RECENT);
        assert_eq!(list[0], r(19));
        push_recent(&mut list, r(10));
        assert_eq!(list[0], r(10));
        assert_eq!(list.iter().filter(|x| x.id == r(10).id).count(), 1);
        assert_eq!(list.len(), MAX_RECENT);
    }

    #[test]
    fn waiting_visits_join_the_stored_history_and_do_not_replace_it() {
        // The first visit's write failed, so it waits for this one.
        let changes = [Change::Visit(r(3)), Change::Visit(r(4))];
        let (next, list) = edited(Some(stored(&[2, 1])), &changes);
        assert_eq!(list, [r(4), r(3), r(2), r(1)]);
        assert_eq!(next, stored(&[4, 3, 2, 1]));
    }

    #[test]
    fn a_row_that_cannot_be_read_hides_no_other_and_is_written_back() {
        let unknown = json!({"id": 7});
        let rows = json!([unknown, r(1)]);
        let (next, list) = edited(Some(rows), &[Change::Visit(r(2))]);
        assert_eq!(list, [r(2), r(1)]);
        assert_eq!(next, json!([r(2), r(1), unknown]));
    }

    #[test]
    fn a_stored_value_that_is_no_list_stays_until_a_clear() {
        let other = json!({"version": 9});
        let (next, list) = edited(Some(other.clone()), &[Change::Visit(r(1))]);
        assert_eq!(next, other);
        assert!(list.is_empty());
        assert_eq!(edited(Some(other), &[Change::Clear]).0, json!([]));
    }

    #[test]
    fn a_clear_empties_the_history_and_a_later_visit_stays() {
        let changes = [Change::Visit(r(1)), Change::Clear, Change::Visit(r(2))];
        let (next, list) = edited(Some(json!([{"id": 7}, r(3)])), &changes);
        assert_eq!(list, [r(2)]);
        assert_eq!(next, stored(&[2]));
    }

    #[test]
    fn the_stored_list_is_capped() {
        let all: Vec<usize> = (0..MAX_RECENT + 5).collect();
        let (_, list) = edited(Some(stored(&all)), &[Change::Visit(r(100))]);
        assert_eq!(list.len(), MAX_RECENT);
        assert_eq!(list[0], r(100));
    }
}
