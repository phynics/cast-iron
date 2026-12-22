use crate::spellcasting::{Change, ImportBackup, Saved, Transfer, Worksheet};
use crate::store;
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

#[derive(Clone)]
enum Failure {
    Validation(String),
    Read(String),
    Retryable(String),
    Corrupt { message: String, raw: String },
}

#[derive(Clone, Copy)]
pub struct Session {
    snapshot: RwSignal<Option<Snapshot>>,
    pending: RwSignal<Option<Proposal>>,
    undo: RwSignal<Option<Undo>>,
    pub busy: RwSignal<bool>,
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

    pub fn can_configure(self, blank: bool) -> bool {
        !self.busy.get()
            && self.ready()
            && self.snapshot.with(|state| {
                state
                    .as_ref()
                    .is_some_and(|state| state.saved.current.is_none() == blank)
            })
    }

    pub fn retry(self) {
        if !untrack(|| self.can_retry()) {
            return;
        }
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
        self.busy.set(true);
        self.failure.set(None);
        spawn_local(async move {
            match store::get_meta::<String>(KEY).await {
                Ok(raw) => self.accept_saved(raw),
                Err(error) => {
                    self.failure.try_set(Some(Failure::Read(format!(
                        "Could not read the saved worksheet. {error}"
                    ))));
                }
            }
            self.busy.try_set(false);
        });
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

    pub fn undo_import(self) {
        self.submit(
            |saved| {
                let backup = saved.before_import.take().ok_or("No import to undo.")?;
                saved.current = backup.worksheet;
                Ok(())
            },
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
        self.busy.set(true);
        self.pending.set(None);
        self.failure.set(None);
        self.status.set(String::new());
        spawn_local(async move {
            let result = async {
                let raw = serde_json::to_string(&proposal.saved).map_err(|error| {
                    Failure::Validation(format!("Could not encode the worksheet. {error}"))
                })?;
                let matches = store::compare_meta(KEY, proposal.expected.as_deref(), &raw)
                    .await
                    .map_err(|error| {
                        Failure::Retryable(format!("Could not save the worksheet. {error}"))
                    })?;
                Ok::<_, Failure>(matches.then_some(raw))
            }
            .await;
            match result {
                Ok(Some(raw)) => {
                    self.undo.try_set(undo);
                    self.snapshot.try_set(Some(Snapshot {
                        raw: Some(raw),
                        saved: proposal.saved,
                    }));
                    self.status.try_set(proposal.message);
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
            self.busy.try_set(false);
        });
    }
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
