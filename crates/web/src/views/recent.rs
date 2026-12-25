//! Recently viewed entries, kept in the `meta` store under `recent`.
//!
//! Updates go through the `recents` signal that [`crate::app::AppCtx`] holds for the whole page.
//! The entry screen records a visit and Quick search shows the list; both use that one signal, so
//! a visit whose write lands after the layer has read the list still appears there, without a
//! reload.
//!
//! The stored list is never replaced with the signal's. Each write reads it and applies the changes
//! in one transaction, so a failed read loses no history.

use crate::store;
pub use crate::store::Recent;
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
    Remove(Box<dyn Fn(&EntryId) -> bool>),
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
        Change::Remove(matches) => remove_matching(list, matches),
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

/// Drops every visit that `matches` names, keeping the order of the rest.
pub fn remove_matching(list: &mut Vec<Recent>, matches: impl Fn(&EntryId) -> bool) {
    list.retain(|item| !matches(&item.id));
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

/// Drops every stored visit that `matches` names, so removing a row shown under an alias also
/// forgets the legacy id it was stored under.
pub async fn remove(recents: RwSignal<Vec<Recent>>, matches: impl Fn(&EntryId) -> bool + 'static) {
    change(recents, Change::Remove(Box::new(matches))).await;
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
    fn a_removal_drops_the_stored_visit_and_keeps_the_order_of_the_rest() {
        let remove = Change::Remove(Box::new(|id| *id == r(2).id));
        let (next, _) = edited(Some(stored(&[3, 2, 1])), &[remove]);
        assert_eq!(next, stored(&[3, 1]));
    }

    #[test]
    fn the_stored_list_is_capped() {
        let all: Vec<usize> = (0..MAX_RECENT + 5).collect();
        let (_, list) = edited(Some(stored(&all)), &[Change::Visit(r(100))]);
        assert_eq!(list.len(), MAX_RECENT);
        assert_eq!(list[0], r(100));
    }
}
