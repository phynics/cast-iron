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
        self.snapshot.with(Option::is_some)
    }

    pub fn load_if_needed(self) {
        if self.snapshot.with_untracked(Option::is_none) {
            self.load();
        }
    }

    pub fn global_undo(self) -> bool {
        self.undo.with(|undo| {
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
            Some(Failure::Validation(message) | Failure::Retryable(message)) => {
                Some(message.clone())
            }
            Some(Failure::Corrupt { .. }) | None => None,
        })
    }

    pub fn corrupt(self) -> Option<(String, String)> {
        self.failure.with(|failure| match failure {
            Some(Failure::Corrupt { message, raw }) => Some((message.clone(), raw.clone())),
            _ => None,
        })
    }

    pub fn validate_change(self, change: &Change) -> Result<(), &'static str> {
        if self.busy.get_untracked() {
            return Err("Saving another change. Try again in a moment.");
        }
        self.snapshot.with_untracked(|snapshot| {
            let current = snapshot
                .as_ref()
                .and_then(|snapshot| snapshot.saved.current.as_ref())
                .ok_or("Set up the worksheet first.")?;
            current.worksheet.apply(change.clone()).map(|_| ())
        })
    }

    pub fn can_retry(self) -> bool {
        self.failure
            .with(|failure| matches!(failure, Some(Failure::Retryable(_))))
    }

    pub fn can_configure(self, blank: bool) -> bool {
        !self.busy.get()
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
            let result = async {
                let raw = store::get_meta::<String>(KEY).await.map_err(|error| {
                    Failure::Retryable(format!("Could not read the saved worksheet. {error}"))
                })?;
                let saved = Saved::parse(raw.as_deref()).map_err(|message| Failure::Corrupt {
                    message,
                    raw: raw.clone().unwrap_or_default(),
                })?;
                Ok::<_, Failure>(Snapshot { raw, saved })
            }
            .await;
            match result {
                Ok(snapshot) => {
                    let changed = self.snapshot.with_untracked(|current| {
                        current
                            .as_ref()
                            .is_none_or(|current| current.raw != snapshot.raw)
                    });
                    if changed {
                        self.clear_edit_state();
                    }
                    self.snapshot.set(Some(snapshot));
                }
                Err(failure) => {
                    if matches!(failure, Failure::Validation(_) | Failure::Corrupt { .. }) {
                        self.clear_edit_state();
                        self.snapshot.set(None);
                    }
                    self.failure.set(Some(failure));
                }
            }
            self.busy.set(false);
        });
    }

    fn clear_edit_state(self) {
        self.pending.set(None);
        self.undo.set(None);
        self.focus.set(None);
        self.status.set(String::new());
    }

    fn submit(
        self,
        build: impl FnOnce(&mut Saved) -> Result<(), &'static str>,
        message: String,
        focus: Option<String>,
        undo: bool,
    ) {
        if self.busy.get_untracked() {
            return;
        }
        let Some(mut snapshot) = self.snapshot.get_untracked() else {
            return;
        };
        // A new edit replaces any unsaved proposal. Its validation failure cannot be retried.
        self.pending.set(None);
        match build(&mut snapshot.saved) {
            Ok(()) => self.save(Proposal {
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
        message: impl Into<String>,
        focus: Option<String>,
        undo: bool,
    ) {
        self.submit(
            move |saved| {
                let current = saved
                    .current
                    .as_ref()
                    .ok_or("Set up the worksheet first.")?;
                let worksheet = current.worksheet.apply(change)?;
                saved.current = Some(Transfer::new(worksheet));
                Ok(())
            },
            message.into(),
            focus,
            undo,
        );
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
        if self.busy.get_untracked() {
            return;
        }
        self.busy.set(true);
        self.pending.set(None);
        self.failure.set(None);
        self.status.set(String::new());
        spawn_local(async move {
            match store::remove_meta(KEY).await {
                Ok(()) => {
                    self.clear_edit_state();
                    self.snapshot.set(Some(Snapshot {
                        raw: None,
                        saved: Saved::default(),
                    }));
                    self.status.set("Worksheet reset.".into());
                    self.focus.set(Some("worksheet-heading".into()));
                }
                Err(error) => {
                    self.failure.set(Some(Failure::Retryable(format!(
                        "Could not reset the saved worksheet. {error}"
                    ))));
                }
            }
            self.busy.set(false);
        });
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
        let Some(snapshot) = self.snapshot.get_untracked() else {
            return;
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
                let matches = store::compare_meta(KEY, snapshot.raw.as_deref(), &raw)
                    .await
                    .map_err(|error| {
                        Failure::Retryable(format!("Could not save the worksheet. {error}"))
                    })?;
                Ok::<_, Failure>(matches.then_some(raw))
            }
            .await;
            match result {
                Ok(Some(raw)) => {
                    self.pending.set(None);
                    self.undo
                        .set(
                            snapshot
                                .saved
                                .current
                                .filter(|_| proposal.undo)
                                .map(|transfer| Undo {
                                    transfer,
                                    focus: proposal.focus.clone(),
                                }),
                        );
                    self.snapshot.set(Some(Snapshot {
                        raw: Some(raw),
                        saved: proposal.saved,
                    }));
                    self.status.set(proposal.message);
                    self.focus.set(proposal.focus);
                }
                Ok(None) => {
                    self.clear_edit_state();
                    // Block stale edits until Retry loads the latest saved worksheet.
                    self.snapshot.set(None);
                    self.failure.set(Some(Failure::Retryable(
                        "The worksheet changed in another tab. Retry to load it.".into(),
                    )));
                }
                Err(failure) => {
                    if matches!(failure, Failure::Retryable(_)) {
                        self.pending.set(Some(proposal));
                    }
                    self.failure.set(Some(failure));
                }
            }
            self.busy.set(false);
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
