//! The sheets over the page of a tool. They stand in one modal dialog, each on the one that opened
//! it. Every level has a history entry, so Back closes one sheet and stays in the tool.

use super::ui;
use std::sync::Arc;

use leptos::prelude::*;
use wasm_bindgen::JsCast;

use super::rows::{Notice, Opener, Words, button, keyed, new_toasts, words};
use super::state::on;
use crate::route;
use crate::views::dialog_entries::DialogEntries;
use crate::views::fresh::IntoFresh;

/// How a sheet closes.
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Close {
    /// The reader is done with it or drops its input.
    Done,
    /// Back, which can be a mistake.
    Back,
}

/// What stands on one level.
#[derive(Clone)]
pub(crate) struct Sheet {
    view: Arc<dyn Fn() -> AnyView + Send + Sync>,
    asks: bool,
    /// Not a `Callback`: that belongs to the view whose press opened the sheet, such as a notice, and
    /// goes away with it.
    closed: Option<Arc<dyn Fn(Close) + Send + Sync>>,
}

impl Sheet {
    pub(crate) fn new(view: impl Fn() -> AnyView + Send + Sync + 'static) -> Self {
        Self {
            view: Arc::new(view),
            asks: false,
            closed: None,
        }
    }

    /// A form or a question, which a press beside the sheet leaves open.
    pub(crate) fn asks(mut self) -> Self {
        self.asks = true;
        self
    }

    pub(crate) fn closed(mut self, run: impl Fn(Close) + Send + Sync + 'static) -> Self {
        self.closed = Some(Arc::new(run));
        self
    }
}

#[derive(Clone, Copy)]
pub(crate) struct Sheets {
    /// The open sheets from the lowest, each with a number of its own.
    stack: RwSignal<Vec<(u32, Sheet)>>,
    openers: StoredValue<Vec<Place>, LocalStorage>,
    /// Each open or close cancels pending focus restores. An open uses its revision as the sheet id.
    revision: StoredValue<u32>,
    entries: DialogEntries,
    /// A page may have changed its address in place, for example after a spell level jump.
    opened_at: StoredValue<String>,
    /// The id of the element that takes the focus when the opener of a sheet has gone.
    home: &'static str,
    /// Runs after sheets have closed.
    after: Callback<()>,
}

impl Sheets {
    /// Create them with the page.
    pub(crate) fn new(home: &'static str, after: Callback<()>) -> Self {
        Self::keeping(home, after, &[])
    }

    /// Keep the page's history marks that still apply while a sheet is open.
    pub(crate) fn keeping(
        home: &'static str,
        after: Callback<()>,
        keep: &'static [&'static str],
    ) -> Self {
        Self {
            stack: RwSignal::new(Vec::new()),
            openers: StoredValue::new_local(Vec::new()),
            revision: StoredValue::new(0),
            entries: DialogEntries::of_tool(keep),
            opened_at: StoredValue::new(String::new()),
            home,
            after,
        }
    }

    fn next_revision(self) -> u32 {
        self.revision.update_value(|revision| *revision += 1);
        self.revision.get_value()
    }

    pub(crate) fn open(self, sheet: Sheet, opener: Opener) {
        self.push(sheet, opener);
        self.entries.set(self.depth());
    }

    /// Rebuild a lower level on return from a link. Only the final `open` should
    /// reconcile history, or the first level would step back over the others.
    pub(crate) fn push(self, sheet: Sheet, opener: Opener) {
        if self.depth() == 0 {
            self.opened_at.set_value(address());
        }
        let id = self.next_revision();
        (self.openers).update_value(|openers| openers.push(Place::of(opener)));
        self.stack.update(|stack| stack.push((id, sheet)));
    }

    pub(crate) fn depth(self) -> u32 {
        self.stack.try_with_untracked(Vec::len).unwrap_or(0) as u32
    }

    /// Closes the sheet on top.
    pub(crate) fn close(self, how: Close) {
        self.close_to(self.depth().saturating_sub(1), how);
    }

    /// Closes the sheet on top and the one below it, such as a form with a choice over it.
    pub(crate) fn close_two(self, how: Close) {
        self.close_to(self.depth().saturating_sub(2), how);
    }

    pub(crate) fn close_all(self, how: Close) {
        self.close_to(0, how);
    }

    /// The focus goes back to what opened the lowest sheet that closes.
    fn close_to(self, depth: u32, how: Close) {
        // Work that a sheet began can end after the reader has left the page, and closes nothing.
        if self.stack.is_disposed() {
            return;
        }
        // A number field reports its value when it loses the focus.
        leave_field();
        let revision = self.next_revision();
        let depth = depth as usize;
        let opener = self
            .openers
            .try_update_value(|openers| {
                let opener = openers.get(depth).cloned();
                openers.truncate(depth);
                opener
            })
            .flatten();
        let gone = self
            .stack
            .try_update(|stack| stack.split_off(depth.min(stack.len())));
        if depth == 0 && how == Close::Done {
            self.entries.keep_page();
        }
        self.entries.set(self.depth());
        for (_, sheet) in gone.into_iter().flatten() {
            if let Some(closed) = sheet.closed {
                closed(how);
            }
        }
        self.after.run(());
        request_animation_frame(move || {
            // Choosing a spell from its rules closes two sheets before the next frame.
            // Only the last close may restore focus, and only while this tool is mounted.
            if self.revision.try_get_value() != Some(revision) {
                return;
            }
            // The reader can already be typing in the sheet that just came back.
            if !focus_in_sheet() && !opener.is_some_and(|opener| opener.focus()) {
                self.focus_title();
            }
        });
    }

    /// Closes the sheet that this is called in, with those over it, when what it shows is gone, such
    /// as after a change in another tab.
    pub(crate) fn needs(self, there: Signal<bool>) {
        let Level(own) = expect_context();
        crate::views::util::effect(move || {
            if there.get() {
                return;
            }
            // The press that took it away can have closed the sheet already.
            let at = (self.stack)
                .with_untracked(|stack| stack.iter().position(|(open, _)| *open == own));
            if let Some(at) = at {
                self.close_to(at as u32, Close::Done);
            }
        });
    }

    /// Moves the focus to the title of the sheet on top, or of the page: for a button that goes
    /// away with its own press. The page keeps its place.
    pub(crate) fn focus_title(self) {
        let top = |stack: &Vec<(u32, Sheet)>| stack.last().map(|(id, _)| title_id(*id));
        // A second Back can leave the page before the frame after the first.
        if let Some(top) = self.stack.try_with_untracked(top) {
            focus_id(top.as_deref().unwrap_or(self.home));
        }
    }

    /// Shows the sheet on top from its first row and gives its title the focus, when other rows take
    /// the place of a list.
    pub(crate) fn to_top(self) {
        let body = document().query_selector(".tool-sheet:not([hidden]) .tool-sheet-body");
        if let Ok(Some(body)) = body {
            body.set_scroll_top(0);
        }
        self.focus_title();
    }

    /// For a control that can go away with its own press: the focus then goes to the nearest one of a
    /// row. Call it before the change.
    pub(crate) fn keep_focus(self, control: Opener) {
        let place = Place::of(control);
        request_animation_frame(move || {
            if !place.focus() {
                self.focus_title();
            }
        });
    }

    /// Whether the page opens on a history entry that a sheet has left, such as with Back from a
    /// page that a link in the sheet led to. A sheet that opens before the dialog is built takes the
    /// entry; else the dialog goes back over it.
    pub(crate) fn come_back(self) -> bool {
        route::layer_level(route::DIALOG_FIELD) > 0
    }

    /// Another page opened this one for the sheet that opens next: Back returns there, and `Done`,
    /// `Cancel` and `Save` stay on this page.
    pub(crate) fn take_page(self) {
        self.entries.take_page();
    }

    /// The dialog. `forward` can open a sheet again on the history entry that it left, and returns
    /// false when there is none.
    #[allow(dead_code, reason = "for a tool without notices")]
    pub(crate) fn dialog(self, forward: impl Fn() -> bool + 'static) -> AnyView {
        self.dialog_with(Vec::new(), forward)
    }

    /// The dialog of a page that has notices. While a sheet is open the page is out of reach, so the
    /// sheet shows the new ones too, over its last line.
    pub(crate) fn dialog_with(
        self,
        notices: Vec<Signal<Option<Notice>>>,
        forward: impl Fn() -> bool + 'static,
    ) -> AnyView {
        let dialog = NodeRef::<leptos::html::Dialog>::new();
        let returning = StoredValue::new(self.depth() > 0 && self.come_back());
        let back = move |level| {
            // A link in a sheet leaves the page. That is no Back, and the sheet goes with the page.
            if self.opened_at.with_value(|page| address() == *page) {
                self.close_to(level, Close::Back);
            }
        };
        self.entries.watch(back, forward);
        crate::views::util::effect(move || {
            let top = self.stack.with(|stack| stack.last().map(|(id, _)| *id));
            let Some(dialog) = dialog.get() else { return };
            match top {
                Some(id) => {
                    let _ = dialog.set_attribute("aria-labelledby", &title_id(id));
                    if !dialog.open() {
                        // Let the browser focus the rebuilt link as it opens the dialog. There
                        // is no later focus move that could take over from the reader.
                        let link = returning.try_update_value(std::mem::take).unwrap_or(false);
                        let link = link
                            .then(route::returning_sheet_link)
                            .flatten()
                            .filter(|link| dialog.contains(Some(link)));
                        if let Some(link) = &link {
                            let _ = link.set_attribute("autofocus", "");
                        }
                        let _ = dialog.show_modal();
                        if let Some(link) = link {
                            let _ = link.remove_attribute("autofocus");
                        }
                    }
                    request_animation_frame(move || focus_into(id));
                }
                None if dialog.open() => dialog.close(),
                None => {}
            }
        });
        let level = move |id: u32| {
            provide_context(Level(id));
            provide_context(Notices(notices.clone()));
            let view = self.stack.with_untracked(|stack| {
                let sheet = stack.iter().find(|(open, _)| *open == id);
                sheet.map(|(_, sheet)| sheet.view.clone())
            });
            let below = move || {
                self.stack
                    .with(|stack| stack.last().is_none_or(|(top, _)| *top != id))
            };
            view! { <section class="tool-sheet" hidden=below>{view.map(|view| view())}</section> }
                .into_fresh()
        };
        let ids = super::read(self.stack, |stack| {
            stack.iter().map(|(id, _)| *id).collect()
        });
        view! {
            <dialog node_ref=dialog class="tool-sheets"
                on:cancel=move |event: web_sys::Event| {
                    event.prevent_default();
                    self.close(Close::Back);
                }
                on:keydown=move |event: web_sys::KeyboardEvent| {
                    if event.key() == "Escape" && !event.default_prevented() {
                        event.prevent_default();
                        self.close(Close::Done);
                    }
                }
                on:click=move |event: web_sys::MouseEvent| {
                    let outside = event.target() == event.current_target();
                    let asks = self.stack.with_untracked(|stack| stack.last().is_some_and(|(_, sheet)| sheet.asks));
                    if outside && !asks {
                        self.close_all(Close::Done);
                    }
                }
                on:close=move |_| {
                    // A browser can close the dialog on a second close request without asking.
                    if self.depth() > 0 && dialog.get_untracked().is_some_and(|dialog| !dialog.open()) {
                        self.close_all(Close::Back);
                    }
                }>
                {keyed(ids, level)}
            </dialog>
        }
        .into_fresh()
    }

    /// The parts of a sheet. The title and the last line keep their place; what is between scrolls.
    pub(crate) fn frame(
        self,
        title: AnyView,
        result: AnyView,
        body: Vec<AnyView>,
        foot: Vec<AnyView>,
    ) -> AnyView {
        let id = title_id(expect_context::<Level>().0);
        let notices = use_context::<Notices>().filter(|notices| !notices.0.is_empty());
        let notices = notices.map(|notices| new_toasts(notices.0));
        view! {
            <div class="tool-sheet-head">
                <h2 id=id tabindex="-1">{title}</h2>
                <span class="tool-sheet-result">{result}</span>
            </div>
            <div class="tool-sheet-body">{body}</div>
            {notices}
            <div class="tool-sheet-foot">{foot}</div>
            {super::announcer::spoken_here()}
        }
        .into_any()
    }

    /// A sheet that takes effect with `save`.
    pub(crate) fn form(
        self,
        title: AnyView,
        result: AnyView,
        body: Vec<AnyView>,
        save: Callback<()>,
    ) -> AnyView {
        let foot = vec![
            button("btn", ui("Cancel", "Abbrechen"), on(move |_| self.close(Close::Done))),
            view! { <button type="submit" class="btn btn-primary tool-sheet-end">{words(ui("Save", "Speichern"))}</button> }
                .into_any(),
        ];
        let frame = self.frame(title, result, body, foot);
        view! {
            <form novalidate class="tool-sheet-form" on:submit=move |event: leptos::ev::SubmitEvent| {
                event.prevent_default();
                save.run(());
            }>{frame}</form>
        }
        .into_fresh()
    }

    /// Asks before something that has no way back. `action` names the button that does it.
    pub(crate) fn ask(
        self,
        title: impl Into<Words>,
        question: impl Into<Words>,
        action: impl Into<Words>,
        run: impl Fn() + Send + Sync + 'static,
        opener: Opener,
    ) {
        let (title, question, action) = (title.into(), question.into(), action.into());
        // Not a `Callback`, for the reason that `Sheet::closed` gives.
        let run: Arc<dyn Fn() + Send + Sync> = Arc::new(run);
        let view = move || {
            let run = run.clone();
            let act = move |_| {
                run();
                self.close_all(Close::Done);
            };
            let foot = vec![
                button(
                    "btn",
                    ui("Cancel", "Abbrechen"),
                    on(move |_| self.close(Close::Done)),
                ),
                button("btn btn-primary tool-sheet-end", action.clone(), on(act)),
            ];
            let question = view! { <p>{words(question.clone())}</p> }.into_any();
            self.frame(words(title.clone()), ().into_any(), vec![question], foot)
        };
        self.open(Sheet::new(view).asks(), opener);
    }

    /// The last line of a sheet whose rows act at once.
    pub(crate) fn done(self) -> Vec<AnyView> {
        vec![button(
            "btn tool-sheet-end",
            ui("Done", "Fertig"),
            on(move |_| self.close(Close::Done)),
        )]
    }

    /// The last line of a choice that another sheet asked for.
    pub(crate) fn back(self) -> Vec<AnyView> {
        vec![button(
            "btn",
            ui("Back", "Zurück"),
            on(move |_| self.close(Close::Done)),
        )]
    }
}

/// The address of the page on screen, without its choices.
fn address() -> String {
    let hash = route::current_hash();
    hash.split('?').next().unwrap_or_default().to_string()
}

fn title_id(id: u32) -> String {
    format!("tool-sheet-{id}")
}

#[derive(Clone, Copy)]
struct Level(u32);

#[derive(Clone)]
struct Notices(Vec<Signal<Option<Notice>>>);

/// Where a press started: the control, and its number among the controls of all rows, which finds
/// its neighbor when it is gone.
#[derive(Clone)]
pub(crate) struct Place {
    control: Opener,
    number: Option<usize>,
}

impl Place {
    /// Take it before the change that can remove the control.
    pub(crate) fn of(control: Opener) -> Self {
        let number = (control.as_ref())
            .and_then(|control| row_controls().iter().position(|other| other == control));
        Self { control, number }
    }

    /// Gives the focus to the control, or to the nearest one of a row. The page keeps its place.
    /// Returns false when nothing took it.
    pub(crate) fn focus(&self) -> bool {
        // What is behind the dialog does not take the focus.
        if (self.control.as_ref()).is_some_and(|control| has_size(control) && focus_still(control))
        {
            return true;
        }
        let Some(number) = self.number else {
            return false;
        };
        let controls = row_controls();
        let (before, after) = controls.split_at(number.min(controls.len()));
        let mut before = before.iter().rev();
        let mut after = after.iter();
        loop {
            // The next row has moved to the place of the one that is gone.
            let pair = [after.next(), before.next()];
            if pair.iter().flatten().any(|control| focus_still(control)) {
                return true;
            }
            if pair == [None, None] {
                return false;
            }
        }
    }
}

/// Every control of a row on screen that has a Tab stop, in the order of the page.
fn row_controls() -> Vec<web_sys::HtmlElement> {
    let found = document()
        .query_selector_all(".tool-rows :is(a, button:not([tabindex]), input, select)")
        .ok();
    let Some(found) = found else {
        return Vec::new();
    };
    (0..found.length())
        .filter_map(|index| found.get(index)?.dyn_into::<web_sys::HtmlElement>().ok())
        .filter(has_size)
        .collect()
}

/// Whether a control is on screen. What is hidden has no size, but it keeps the focus until the
/// browser draws the page again.
fn has_size(control: &web_sys::HtmlElement) -> bool {
    control.offset_height() > 0
}

/// Focuses without a scroll. Returns whether the element took the focus.
fn focus_still(element: &web_sys::HtmlElement) -> bool {
    let options = web_sys::FocusOptions::new();
    options.set_prevent_scroll(true);
    let _ = element.focus_with_options(&options);
    document().active_element().as_ref() == Some(element)
}

/// Focuses the element with this id and leaves the page where it is.
pub(crate) fn focus_id(id: &str) -> bool {
    let element = document().get_element_by_id(id);
    let element = element.and_then(|element| element.dyn_into().ok());
    element.is_some_and(|element| focus_still(&element))
}

fn focus_in_sheet() -> bool {
    document().active_element().is_some_and(|node| {
        node.closest(".tool-sheet:not([hidden])")
            .is_ok_and(|sheet| sheet.is_some())
    })
}

/// The focus goes to the field that asks for it, else to the title. It stays where it is inside
/// the sheet, so that a row keeps it when the sheet that it opened closes.
fn focus_into(id: u32) {
    if !focus_in_sheet() && !focus_field(".tool-sheet:not([hidden]) [autofocus]") {
        focus_id(&title_id(id));
    }
}

/// Moves the focus to the first element that the selector finds.
pub(crate) fn focus_field(selector: &str) -> bool {
    let field = document()
        .query_selector(selector)
        .ok()
        .flatten()
        .and_then(|field| field.dyn_into::<web_sys::HtmlElement>().ok());
    field.is_some_and(|field| field.focus().is_ok())
}

fn leave_field() {
    if let Some(field) = document()
        .active_element()
        .and_then(|field| field.dyn_into::<web_sys::HtmlElement>().ok())
        .filter(|field| field.tag_name() == "INPUT")
    {
        let _ = field.blur();
    }
}
