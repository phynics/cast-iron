use crate::focus_guard::{self, FocusTicket};
use crate::spellcasting::{Change, ImportBackup, Saved, Transfer, Worksheet};
use crate::views::saved_record::{self, Failure};
use leptos::{prelude::*, task::spawn_local};

const KEY: &str = "spellcasting_worksheet";

#[derive(Clone)]
struct Snapshot {
    raw: Option<String>,
    saved: Saved,
}

#[derive(Clone)]
struct Proposal {
    expected: Option<String>,
    saved: Saved,
    message: String,
    focus: Option<String>,
    undo: bool,
}

#[derive(Clone)]
struct Undo {
    transfer: Transfer,
    focus: Option<String>,
}

#[derive(Clone, Copy)]
pub struct Session {
    snapshot: RwSignal<Option<Snapshot>>,
    pending: RwSignal<Option<Proposal>>,
    undo: RwSignal<Option<Undo>>,
    pub busy: RwSignal<bool>,
    /// Whether the work that runs was started by Retry, which stays on the page for it.
    retrying: RwSignal<bool>,
    failure: RwSignal<Option<Failure>>,
    pub status: RwSignal<String>,
    pub focus: RwSignal<Option<String>>,
}

impl Session {
    pub fn provide() {
        provide_context(Self {
            snapshot: RwSignal::new(None),
            pending: RwSignal::new(None),
            undo: RwSignal::new(None),
            busy: RwSignal::new(false),
            retrying: RwSignal::new(false),
            failure: RwSignal::new(None),
            status: RwSignal::new(String::new()),
            focus: RwSignal::new(None),
        });
    }

    pub fn current(self) -> Option<Worksheet> {
        if self.read_failed() {
            return None;
        }
        self.snapshot.with(|snapshot| {
            snapshot
                .as_ref()?
                .saved
                .current
                .as_ref()
                .map(|item| item.worksheet.clone())
        })
    }

    pub fn ready(self) -> bool {
        !self.read_failed() && self.snapshot.with(Option::is_some)
    }

    fn read_failed(self) -> bool {
        self.failure
            .with(|failure| matches!(failure, Some(Failure::Read(_))))
    }

    pub fn refresh_on_mount(self) {
        self.status.set(String::new());
        self.focus.set(None);
        if self.busy.get_untracked() {
            let mut waiting = true;
            crate::views::util::effect(move || {
                if waiting && !self.busy.get() {
                    waiting = false;
                    self.refresh();
                }
            });
        } else {
            self.refresh();
        }
    }

    fn refresh(self) {
        // A failed save must retry against the original snapshot.
        if !untrack(|| self.can_retry()) {
            self.load();
        }
    }

    pub fn global_undo(self) -> bool {
        self.ready()
            && self.undo.with(|undo| {
                undo.as_ref()
                    .is_some_and(|undo| row_focus(undo.focus.as_deref()).is_none())
            })
    }

    pub fn row_undo(self, key: u32) -> bool {
        self.undo.with(|undo| {
            undo.as_ref()
                .is_some_and(|undo| row_focus(undo.focus.as_deref()) == Some(key))
        })
    }

    pub fn has_backup(self) -> bool {
        self.snapshot.with(|state| {
            state
                .as_ref()
                .is_some_and(|state| state.saved.before_import.is_some())
        })
    }

    /// The classes of the kept copy, such as `Cleric 5`. `None` without a copy, and for the copy
    /// of a page that had no worksheet.
    pub fn backup_roster(self) -> Option<String> {
        self.snapshot.with(|state| {
            let backup = state.as_ref()?.saved.before_import.as_ref()?;
            Some(backup.worksheet.as_ref()?.worksheet.roster_summary())
        })
    }

    pub fn error(self) -> Option<String> {
        self.failure.with(|failure| match failure {
            Some(
                Failure::Validation(message) | Failure::Read(message) | Failure::Retryable(message),
            ) => Some(message.clone()),
            Some(Failure::Corrupt { .. }) => Some("Cast Iron couldn't read your saved spellcasting worksheet. It may be damaged or from a newer version.".into()),
            None => None,
        })
    }

    pub fn is_corrupt(self) -> bool {
        self.failure
            .with(|failure| matches!(failure, Some(Failure::Corrupt { .. })))
    }

    pub fn corrupt(self) -> Option<(String, String)> {
        self.failure.with(|failure| match failure {
            Some(Failure::Corrupt { message, raw }) => Some((message.clone(), raw.clone())),
            _ => None,
        })
    }

    pub fn can_retry(self) -> bool {
        self.failure
            .with(|failure| matches!(failure, Some(Failure::Read(_) | Failure::Retryable(_))))
    }

    /// Whether the page shows Retry. A second failure finds the button, and the focus, in place.
    pub fn shows_retry(self) -> bool {
        self.can_retry() || self.retrying.get()
    }

    /// `aria-disabled` for a button that has to wait while the session reads or saves. The button
    /// keeps the focus, and `ignore_waiting_press` drops a press on it (#991). `disabled` is for
    /// the reasons that stay after the work.
    pub fn waits(self) -> impl Fn() -> Option<&'static str> + Copy + Send + Sync + 'static {
        move || self.busy.get().then_some("true")
    }

    pub fn can_configure(self, blank: bool) -> bool {
        self.ready()
            && self.snapshot.with(|state| {
                state
                    .as_ref()
                    .is_some_and(|state| state.saved.current.is_none() == blank)
            })
    }

    pub fn retry(self) {
        if self.busy.get_untracked() || !untrack(|| self.can_retry()) {
            return;
        }
        self.retrying.set(true);
        if let Some(next) = self.pending.get_untracked() {
            self.save(next);
        } else {
            self.load();
        }
    }

    fn load(self) {
        if self.busy.get_untracked() {
            return;
        }
        // Only Retry is a press. The page that opens has its own rule for the focus.
        let ticket = self.retrying.get_untracked().then(|| {
            focus_guard::begin_work();
            FocusTicket::take()
        });
        self.busy.set(true);
        self.failure.set(None);
        spawn_local(async move {
            match saved_record::read(KEY, "worksheet").await {
                Ok(raw) => self.accept_saved(raw),
                Err(failure) => {
                    self.failure.try_set(Some(failure));
                }
            }
            self.finish(ticket);
        });
    }

    /// Ends a read or a save. `ticket` is there when nothing else moves the focus: a button that
    /// the result took away, such as Retry, then hands it to the error or to the heading.
    fn finish(self, ticket: Option<FocusTicket>) {
        self.retrying.try_set(false);
        self.busy.try_set(false);
        if let Some(ticket) = ticket {
            let failed = self.failure.try_with_untracked(Option::is_some) == Some(true);
            ticket.focus_if_lost(if failed {
                "worksheet-error"
            } else {
                "worksheet-heading"
            });
        }
    }

    fn accept_saved(self, raw: Option<String>) {
        let changed = self.snapshot.try_with_untracked(|current| {
            current.as_ref().is_none_or(|current| current.raw != raw)
        });
        if changed != Some(true) {
            return;
        }
        self.clear_edit_state();
        match Saved::parse(raw.as_deref()) {
            Ok(saved) => {
                self.snapshot.try_set(Some(Snapshot { raw, saved }));
            }
            Err(message) => {
                self.snapshot.try_set(None);
                self.failure.try_set(Some(Failure::Corrupt {
                    message,
                    raw: raw.unwrap_or_default(),
                }));
            }
        }
    }

    fn clear_edit_state(self) {
        self.pending.try_set(None);
        self.undo.try_set(None);
        self.focus.try_set(None);
        self.status.try_set(String::new());
    }

    fn submit(
        self,
        build: impl FnOnce(&mut Saved) -> Result<(), &'static str>,
        message: String,
        focus: Option<String>,
        undo: bool,
    ) {
        if self.busy.get_untracked() || !untrack(|| self.ready()) {
            return;
        }
        let Some(mut snapshot) = self.snapshot.get_untracked() else {
            return;
        };
        // A new edit replaces any unsaved proposal. Its validation failure cannot be retried.
        self.pending.set(None);
        match build(&mut snapshot.saved) {
            Ok(()) => self.save(Proposal {
                expected: snapshot.raw,
                saved: snapshot.saved,
                message,
                focus,
                undo,
            }),
            Err(error) => self.failure.set(Some(Failure::Validation(error.into()))),
        }
    }

    pub fn change(
        self,
        change: Change,
        message: impl FnOnce(&Worksheet) -> String,
        focus: Option<String>,
        undo: bool,
    ) -> Result<(), &'static str> {
        if self.busy.get_untracked() {
            return Err("Saving another change. Try again in a moment.");
        }
        if untrack(|| self.read_failed()) {
            return Err("Retry reading the worksheet before editing.");
        }
        let (worksheet, before_import, expected) = self.snapshot.with_untracked(|snapshot| {
            let snapshot = snapshot.as_ref().ok_or("Set up the worksheet first.")?;
            let saved = &snapshot.saved;
            let current = saved
                .current
                .as_ref()
                .ok_or("Set up the worksheet first.")?;
            Ok::<_, &'static str>((
                current.worksheet.apply(change)?,
                saved.before_import.clone(),
                snapshot.raw.clone(),
            ))
        })?;
        let message = message(&worksheet);
        self.save(Proposal {
            expected,
            saved: Saved {
                current: Some(Transfer::new(worksheet)),
                before_import,
            },
            message,
            focus,
            undo,
        });
        Ok(())
    }

    pub fn report_validation(self, result: Result<(), &'static str>) {
        if let Err(error) = result {
            self.pending.set(None);
            self.failure.set(Some(Failure::Validation(error.into())));
        }
    }

    pub fn create(self, worksheet: Worksheet) {
        self.submit(
            move |saved| {
                if saved.current.is_some() {
                    return Err("A worksheet already exists.");
                }
                saved.current = Some(Transfer::new(worksheet));
                Ok(())
            },
            "Worksheet created.".into(),
            Some("worksheet-prepare".into()),
            false,
        );
    }

    pub fn import(self, transfer: Transfer) {
        self.submit(
            move |saved| {
                saved.before_import = Some(ImportBackup {
                    worksheet: saved.current.replace(transfer),
                });
                Ok(())
            },
            "Worksheet imported.".into(),
            Some("worksheet-heading".into()),
            false,
        );
    }

    /// Exchanges the worksheet and the copy that the latest reset, import or restore kept, so the
    /// worksheet that leaves the page is never lost.
    pub fn restore_previous(self) {
        self.submit(
            exchange_backup,
            "Previous worksheet restored.".into(),
            Some("worksheet-heading".into()),
            false,
        );
    }

    pub fn reset(self, backup: bool) {
        if backup {
            self.submit(
                |saved| {
                    let current = saved.current.take().ok_or("Set up the worksheet first.")?;
                    saved.before_import = Some(ImportBackup {
                        worksheet: Some(current),
                    });
                    Ok(())
                },
                "Worksheet reset.".into(),
                Some("worksheet-heading".into()),
                false,
            );
            return;
        }
        if let Some((_, raw)) = untrack(|| self.corrupt()) {
            self.save(Proposal {
                expected: Some(raw),
                saved: Saved::default(),
                message: "Worksheet reset.".into(),
                focus: Some("worksheet-heading".into()),
                undo: false,
            });
        }
    }

    pub fn undo(self) {
        let Some(previous) = self.undo.get_untracked() else {
            return;
        };
        let focus = row_focus(previous.focus.as_deref())
            .map(super::read_id)
            .or(previous.focus)
            .or_else(|| Some("worksheet-heading".into()));
        self.submit(
            move |saved| {
                let mut transfer = previous.transfer;
                if let Some(current) = &saved.current {
                    transfer.worksheet.keep_row_keys_from(&current.worksheet);
                }
                saved.current = Some(transfer);
                Ok(())
            },
            "Previous worksheet restored.".into(),
            focus,
            false,
        );
    }

    fn save(self, proposal: Proposal) {
        if self.busy.get_untracked() {
            return;
        }
        let undo = if proposal.undo {
            self.snapshot.with_untracked(|snapshot| {
                let transfer = snapshot.as_ref()?.saved.current.clone()?;
                Some(Undo {
                    transfer,
                    focus: proposal.focus.clone(),
                })
            })
        } else {
            None
        };
        focus_guard::begin_work();
        let mut ticket = Some(FocusTicket::take());
        self.busy.set(true);
        self.pending.set(None);
        self.failure.set(None);
        self.status.set(String::new());
        spawn_local(async move {
            let result = saved_record::commit(
                KEY,
                "worksheet",
                proposal.expected.as_deref(),
                &proposal.saved,
            )
            .await;
            match result {
                Ok(Some(raw)) => {
                    self.undo.try_set(undo);
                    self.snapshot.try_set(Some(Snapshot {
                        raw: Some(raw),
                        saved: proposal.saved,
                    }));
                    self.status.try_set(proposal.message);
                    if proposal.focus.is_some() {
                        ticket = None;
                    }
                    self.focus.try_set(proposal.focus);
                }
                Ok(None) => {
                    self.clear_edit_state();
                    // Block stale edits until Retry loads the latest saved worksheet.
                    self.snapshot.try_set(None);
                    self.failure.try_set(Some(Failure::Retryable(
                        "The worksheet changed in another tab. Retry to load it.".into(),
                    )));
                }
                Err(failure) => {
                    if matches!(failure, Failure::Retryable(_)) {
                        self.pending.try_set(Some(proposal));
                    }
                    self.failure.try_set(Some(failure));
                }
            }
            self.finish(ticket);
        });
    }
}

fn exchange_backup(saved: &mut Saved) -> Result<(), &'static str> {
    let backup = saved
        .before_import
        .take()
        .ok_or("There is no previous worksheet.")?;
    let replaced = std::mem::replace(&mut saved.current, backup.worksheet);
    saved.before_import = replaced.map(|worksheet| ImportBackup {
        worksheet: Some(worksheet),
    });
    Ok(())
}

fn row_focus(id: Option<&str>) -> Option<u32> {
    let id = id?;
    id.strip_prefix("worksheet-read-")
        .or_else(|| id.strip_prefix("worksheet-action-"))?
        .parse()
        .ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::spellcasting::Style;

    #[test]
    fn saved_snapshot_keeps_undo_until_the_record_changes() {
        Owner::new().with(|| {
            Session::provide();
            let session = expect_context::<Session>();
            let transfer = Transfer::new(
                Worksheet::new_simple(Style::Individual, "Wizard".into(), true, 1, 2, false)
                    .unwrap(),
            );
            let raw = serde_json::to_string(&Saved {
                current: Some(transfer.clone()),
                before_import: None,
            })
            .unwrap();
            session.accept_saved(Some(raw.clone()));
            session.undo.set(Some(Undo {
                transfer,
                focus: None,
            }));
            session.accept_saved(Some(raw));
            assert!(session.global_undo());
            assert!(session.current().is_some());

            session.accept_saved(None);
            assert!(!session.global_undo());
            assert!(session.ready());
            assert!(session.current().is_none());
        });
    }

    #[test]
    fn retry_stays_on_the_page_while_it_runs_and_buttons_wait() {
        Owner::new().with(|| {
            Session::provide();
            let session = expect_context::<Session>();
            let waits = session.waits();
            assert!(!session.shows_retry());
            assert_eq!(waits(), None);

            session
                .failure
                .set(Some(Failure::Retryable("Could not save.".into())));
            assert!(session.shows_retry());

            // What Retry does before the store answers.
            session.retrying.set(true);
            session.busy.set(true);
            session.failure.set(None);
            assert!(session.shows_retry());
            assert_eq!(waits(), Some("true"));

            // A press while it runs starts nothing and keeps no error.
            session.reset(true);
            session.undo();
            session.retry();
            assert!(session.pending.get().is_none());
            assert_eq!(session.error(), None);

            session.finish(None);
            assert!(!session.shows_retry());
            assert_eq!(waits(), None);
        });
    }

    #[test]
    fn restoring_the_previous_worksheet_keeps_the_replaced_one() {
        let transfer = |list: &str| {
            Transfer::new(
                Worksheet::new_simple(Style::Individual, list.into(), false, 1, 2, false).unwrap(),
            )
        };
        let backup = |worksheet| Some(ImportBackup { worksheet });
        let (cleric, sorcerer) = (transfer("Cleric"), transfer("Sorcerer"));
        let mut saved = Saved {
            current: Some(sorcerer.clone()),
            before_import: backup(Some(cleric.clone())),
        };
        exchange_backup(&mut saved).unwrap();
        assert_eq!(saved.current, Some(cleric.clone()));
        assert_eq!(saved.before_import, backup(Some(sorcerer.clone())));
        exchange_backup(&mut saved).unwrap();
        assert_eq!(saved.current, Some(sorcerer.clone()));

        // After a reset the page is empty, so there is nothing to keep.
        let mut saved = Saved {
            current: None,
            before_import: backup(Some(cleric.clone())),
        };
        exchange_backup(&mut saved).unwrap();
        assert_eq!(saved.current, Some(cleric));
        assert_eq!(saved.before_import, None);
        assert!(exchange_backup(&mut saved).is_err());

        // The copy of a first import is an empty page.
        let mut saved = Saved {
            current: Some(sorcerer.clone()),
            before_import: backup(None),
        };
        exchange_backup(&mut saved).unwrap();
        assert_eq!(saved.current, None);
        assert_eq!(saved.before_import, backup(Some(sorcerer)));
    }

    #[test]
    fn accepting_a_finished_read_after_disposal_is_safe() {
        let owner = Owner::new();
        let session = owner.with(|| {
            Session::provide();
            expect_context::<Session>()
        });
        owner.cleanup();
        session.accept_saved(Some("{invalid".into()));
        assert!(session.snapshot.try_get_untracked().is_none());
    }
}
