//! What the forms of the page have in common. Back can be a mistake, so it puts a form with input
//! away, and a notice offers it again. Cancel and Escape drop the input.

use super::*;

/// The input of one kind of form.
pub(super) trait Form: Clone + Default + Send + Sync + 'static {
    fn state(page: Page) -> RwSignal<Self>;
    fn view(page: Page) -> AnyView;
    /// Whether the form is on screen.
    fn is_open(&self) -> bool;
    fn set_open(&mut self, open: bool);
    /// Whether there is input to lose.
    fn is_changed(&self) -> bool;
    fn name(&self) -> String;
    /// Whether the worksheet still has what the form changes.
    fn stands(&self, sheet: &Worksheet) -> bool;
    /// Whether both forms are for the same thing.
    fn is_like(&self, other: &Self) -> bool;

    /// Closes the form. Only Back keeps its input.
    fn put_away(&mut self, how: Close) {
        self.set_open(false);
        if how == Close::Done || !self.is_changed() {
            *self = Self::default();
        }
    }

    /// Whether the form is put away with input.
    fn is_kept(&self, sheet: &Worksheet) -> bool {
        !self.is_open() && self.is_changed() && self.stands(sheet)
    }
}

impl Page {
    /// Opens a form, or the one of its kind that Back put away.
    pub(super) fn open_form<F: Form>(self, form: F, opener: Opener) {
        let state = F::state(self);
        let kept = untrack(|| self.kept::<F>().is_some());
        // The reader asked for another, and has to hear why this one opens.
        self.form_waits
            .set(kept && !state.with_untracked(|kept| kept.is_like(&form)));
        if !kept {
            state.set(form);
        }
        self.show_form::<F>(opener);
    }

    fn show_form<F: Form>(self, opener: Opener) {
        let state = F::state(self);
        state.update(|form| form.set_open(true));
        let closed = move |how| state.update(|form| form.put_away(how));
        let sheet = Sheet::new(move || F::view(self)).asks().closed(closed);
        self.sheets.open(sheet, opener);
    }

    /// The name of the form that Back put away with input.
    fn kept<F: Form>(self) -> Option<String> {
        F::state(self).with(|form| {
            let kept = self.session.sheet.with(|s| form.is_kept(s));
            kept.then(|| form.name())
        })
    }

    fn resume<F: Form>(self) -> bool {
        let kept = untrack(|| self.kept::<F>().is_some());
        if kept {
            self.form_waits.set(false);
            self.show_form::<F>(None);
        }
        kept
    }

    /// Shows a form that Back put away. Returns false when there is none.
    pub(super) fn resume_any(self) -> bool {
        self.resume::<editor::Draft>()
            || self.resume::<roll::ChangeDraft>()
            || self.resume::<roll::NamedDraft>()
    }

    pub(super) fn kept_notice<F: Form>(self) -> Signal<Option<Notice>> {
        derive(move || {
            let name = self.kept::<F>()?;
            let discard = move |_| {
                F::state(self).set(F::default());
                self.sheets.focus_title();
            };
            let resume = move |_| {
                self.resume::<F>();
            };
            Some(Notice {
                text: format!("{name} not saved"),
                actions: vec![("Discard", on(discard)), ("Continue", on(resume))],
            })
        })
    }

    /// Why a form that was put away stands here in place of the one that the reader asked for.
    pub(super) fn form_note(self) -> AnyView {
        let note = "Save or cancel this before you open another.";
        when(
            self.form_waits,
            vec![view! { <p class="tool-note">{note}</p> }.into_any()],
        )
    }
}
