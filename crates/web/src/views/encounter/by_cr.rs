//! The form that adds a trap, a hazard or a creature of the reader's own by its rating.

use super::*;
use crate::views::tool::{ui, words};

/// What the reader has entered.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Draft {
    name: String,
    cr: Cr,
    number: i32,
}

impl Default for Draft {
    fn default() -> Self {
        Self {
            name: String::new(),
            cr: Cr::ONE,
            number: 1,
        }
    }
}

impl Draft {
    /// The name, else the rating.
    fn shown_name(&self) -> String {
        match self.name.trim() {
            "" => format!("CR {}", self.cr.label()),
            name => name.into(),
        }
    }
}

/// A form that closed with input. Back can be a mistake, so it keeps the input until the reader
/// decides. Cancel and Escape drop it, and the way back ends with the next change.
#[derive(Clone)]
pub(crate) struct PutAway {
    draft: Draft,
    how: Close,
}

impl PutAway {
    pub(super) fn is_kept(&self) -> bool {
        self.how == Close::Back
    }
}

impl Page {
    /// Opens the form, with the input that Back has put away.
    pub(super) fn add_by_cr(self, opener: Opener) {
        let kept = (self.session.put_away).with_untracked(|away| {
            away.as_ref()
                .filter(|away| away.is_kept())
                .map(|away| away.draft.clone())
        });
        self.show_form(kept.unwrap_or_default(), opener);
    }

    /// Opens the form with the input that it closed with. Returns false when there is none.
    pub(super) fn resume_form(self) -> bool {
        let away = self.session.put_away.get_untracked();
        let resumes = away.is_some();
        if let Some(away) = away {
            self.show_form(away.draft, None);
        }
        resumes
    }

    fn show_form(self, draft: Draft, opener: Opener) {
        let away = self.session.put_away;
        away.set(None);
        self.draft.set(draft);
        let closed = move |how| {
            let draft = self.draft.get_untracked();
            away.set((draft != Draft::default()).then_some(PutAway { draft, how }));
        };
        let sheet = Sheet::new(move || form(self)).asks().closed(closed);
        self.sheets.open(sheet, opener);
    }

    pub(super) fn form_notice(self) -> Signal<Option<Notice>> {
        let away = self.session.put_away;
        derive(move || {
            let PutAway { draft, how } = away.get()?;
            let name = draft.shown_name();
            let resume = on(move |_| {
                self.resume_form();
            });
            let discard = on(move |_| {
                self.sheets.focus_title();
                away.set(None);
            });
            let (text, actions) = match how {
                Close::Done => (format!("{name} discarded."), vec![("Undo", resume)]),
                Close::Back => (
                    format!("{name} not added"),
                    vec![("Discard", discard), ("Continue", resume)],
                ),
            };
            Some(Notice { text, actions })
        })
    }
}

fn form(page: Page) -> AnyView {
    let draft = page.draft;
    let fields = rows(vec![
        entry(
            "Name",
            "",
            read(draft, |draft| draft.name.clone()),
            write(draft, |draft, name| draft.name = name),
        )
        .first()
        .view(),
        creature::cr_step(
            "".into(),
            read(draft, |draft| Some(draft.cr)),
            write(draft, |draft, cr| draft.cr = cr),
        ),
        step(
            ui("Number", "Anzahl"),
            read(draft, |draft| draft.number),
            write(draft, |draft, number| draft.number = number),
        )
        .count(1, MAX_NUMBER.into())
        .view(),
    ]);
    let add = move |event: leptos::ev::SubmitEvent| {
        event.prevent_default();
        let Draft { name, cr, number } = draft.get_untracked();
        // Its input has its place now, so nothing is put away.
        draft.set(Draft::default());
        (page.session.saved).update(|saved| saved.add_by_cr(&name, cr, number));
        page.sheets.close(Close::Done);
    };
    let foot = vec![
        button("btn", ui("Cancel", "Abbrechen"), on(move |_| page.sheets.close(Close::Done))),
        view! { <button type="submit" class="btn btn-primary tool-sheet-end">{words(ui("Add", "Hinzufügen"))}</button> }
            .into_any(),
    ];
    let xp = read(draft, |draft| {
        format!("{} XP", count(draft.cr.xp() * draft.number as u64))
    });
    let frame = (page.sheets).frame(
        words(ui("Add by CR", "Nach HG hinzufügen")),
        words(xp),
        vec![fields],
        foot,
    );
    view! { <form novalidate class="tool-sheet-form" on:submit=add>{frame}</form> }.into_fresh()
}
