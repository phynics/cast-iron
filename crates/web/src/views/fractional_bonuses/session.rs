//! The classes above the router, their saved record, and the reads of their class tables.

use leptos::{prelude::*, task::spawn_local};

use super::saved::{Classes, Undo};
use crate::class_summary::progression_rates;
use crate::library::Library;
use crate::views::saved_record::Keeper;
use crate::views::tool::{derive, on, read};

const KEY: &str = crate::store::KEY_FRACTIONAL_BONUSES;
const WHAT: &str = "classes";

/// What the reader has open over the page.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Open {
    Class(u32),
    Sums,
}

#[derive(Clone, Copy)]
pub(crate) struct Session {
    pub(super) classes: RwSignal<Classes>,
    undo: RwSignal<Option<Undo>>,
    pub(super) keeper: Keeper,
    /// The open sheet, and the class whose form stands below its row. Both stay while the reader
    /// follows a link.
    pub(super) sheet: RwSignal<Option<Open>>,
    pub(super) below: RwSignal<Option<u32>>,
    /// The classes whose table is being read, or could not be read.
    reads: RwSignal<Vec<(u32, bool)>>,
}

impl Session {
    pub(crate) fn provide() {
        let session = Self::new();
        provide_context(session);
        session.keeper.follow();
    }

    fn new() -> Self {
        let classes = RwSignal::new(Classes::default());
        let take = move |raw: String| {
            classes.set(Classes::parse(&raw)?);
            Ok(())
        };
        Self {
            classes,
            undo: RwSignal::new(None),
            keeper: Keeper::new(KEY, WHAT, read(classes, Classes::text), Callback::new(take)),
            sheet: RwSignal::new(None),
            below: RwSignal::new(None),
            reads: RwSignal::new(Vec::new()),
        }
    }

    /// `BAB +6`, for the Tools page. Nothing without a class that counts.
    pub(crate) fn short(self) -> String {
        self.classes.with(Classes::short)
    }

    /// Reads the record on a visit, and tries the class tables again that could not be read.
    pub(crate) fn refresh_on_mount(self) {
        self.reads
            .update(|reads| reads.retain(|(_, failed)| !failed));
        self.keeper.refresh();
    }

    /// Runs an action that removes, and keeps one step back from it.
    pub(super) fn act(self, message: String, change: impl FnOnce(&mut Classes)) {
        let before = self.classes.get_untracked();
        self.classes.update(change);
        let after = self.classes.get_untracked();
        self.undo.set(Some(Undo {
            message,
            before,
            after,
        }));
    }

    /// The message of the action that can be taken back. A later change ends it.
    pub(super) fn undo_message(self) -> Option<String> {
        self.undo.with(|undo| {
            let undo = undo.as_ref()?;
            let stands = self.classes.with(|classes| *classes == undo.after);
            stands.then(|| undo.message.clone())
        })
    }

    pub(super) fn undo(self) {
        if let Some(undo) = self.undo.try_update(Option::take).flatten() {
            self.classes.set(undo.before);
        }
    }

    /// Clears the saved classes, also when the record cannot be read.
    pub(super) fn reset(self) {
        self.classes.set(Classes::default());
        self.undo.set(None);
        self.keeper.overwrite();
    }

    /// Whether the table of a class is being read (`false`) or could not be read (`true`).
    pub(super) fn read_of(self, id: u32) -> Option<bool> {
        self.reads.with(|reads| {
            let read = reads.iter().find(|(class, _)| *class == id);
            read.map(|(_, failed)| *failed)
        })
    }

    pub(super) fn read_again(self, id: u32) {
        self.reads
            .update(|reads| reads.retain(|(class, _)| *class != id));
    }

    /// Reads the table of each class that waits for it: a class just added, one that Undo or a
    /// reload brought back, or one from another tab.
    pub(super) fn read_tables(self, library: StoredValue<Library, LocalStorage>) {
        let waiting = derive(move || {
            self.classes.with(|classes| {
                let rows = classes.rows.iter().filter(|row| row.wants_table());
                let rows = rows.filter(|row| self.read_of(row.id).is_none());
                rows.filter_map(|row| Some((row.id, row.entry()?.clone())))
                    .collect::<Vec<_>>()
            })
        });
        crate::views::util::effect(move || {
            for (id, entry) in waiting.get() {
                self.reads.update(|reads| reads.push((id, false)));
                let library = library.get_value();
                spawn_local(async move {
                    let read = library.entry(&entry).await;
                    let failed = read.is_err();
                    if let Ok(read) = read {
                        let table = progression_rates(&read.body).into();
                        // The step back takes it too, so that it stays possible.
                        self.undo.try_update(|undo| {
                            for classes in
                                undo.iter_mut().flat_map(|u| [&mut u.before, &mut u.after])
                            {
                                classes.take_table(id, &entry, table);
                            }
                        });
                        self.classes
                            .try_update(|classes| classes.take_table(id, &entry, table));
                    }
                    self.reads.try_update(|reads| {
                        reads.retain(|(class, _)| *class != id);
                        if failed {
                            reads.push((id, true));
                        }
                    });
                });
            }
        });
    }

    /// `write` for one class.
    pub(super) fn change<V: Send + Sync + 'static>(
        self,
        id: u32,
        set: fn(&mut super::saved::ClassRow, V),
    ) -> Callback<V> {
        on(move |value| {
            self.classes.update(|classes| {
                if let Some(row) = classes.row_mut(id) {
                    set(row, value);
                }
            });
        })
    }

    /// `read` for one class.
    pub(super) fn of<V: Default + Send + Sync + 'static>(
        self,
        id: u32,
        get: fn(&super::saved::ClassRow) -> V,
    ) -> Signal<V> {
        derive(move || {
            self.classes
                .with(|classes| classes.row(id).map(get).unwrap_or_default())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_removed_class_comes_back_until_the_next_change() {
        Owner::new().with(|| {
            let session = Session::new();
            let mut ids = (0, 0);
            session.classes.update(|classes| {
                ids = (classes.add(None), classes.add(None));
            });
            let remove = |id| {
                session.act("Removed".into(), |classes| {
                    classes.rows.retain(|row| row.id != id);
                });
            };
            let shown = || {
                session
                    .classes
                    .with(|classes| classes.rows.iter().map(|row| row.id).collect::<Vec<_>>())
            };
            remove(ids.0);
            assert_eq!(shown(), [ids.1]);
            assert_eq!(session.undo_message().unwrap(), "Removed");
            session.undo();
            assert_eq!(shown(), [ids.0, ids.1]);
            assert_eq!(session.undo_message(), None);

            remove(ids.0);
            session.classes.update(|classes| {
                classes.rows[0].set_levels(4);
            });
            assert_eq!(session.undo_message(), None);
        });
    }
}
