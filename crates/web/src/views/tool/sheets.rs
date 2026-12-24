//! The sheets over the page of a tool. They stand in one modal dialog, each on the one that opened
//! it. Every level has a history entry, so Back closes one sheet and stays in the tool.

use std::sync::Arc;

use leptos::prelude::*;
use wasm_bindgen::JsCast;

use super::rows::{Opener, button, keyed};
use super::state::on;
use crate::focus_guard::focus_by_id;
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
    openers: StoredValue<Vec<Opener>, LocalStorage>,
    last: StoredValue<u32>,
    entries: DialogEntries,
    /// The id of the element that takes the focus when the opener of a sheet has gone.
    home: &'static str,
    /// Runs after sheets have closed.
    after: Callback<()>,
}

impl Sheets {
    /// Create them with the page.
    pub(crate) fn new(home: &'static str, after: Callback<()>) -> Self {
        Self {
            stack: RwSignal::new(Vec::new()),
            openers: StoredValue::new_local(Vec::new()),
            last: StoredValue::new(0),
            entries: DialogEntries::of_tool(&[]),
            home,
            after,
        }
    }

    pub(crate) fn open(self, sheet: Sheet, opener: Opener) {
        self.last.update_value(|last| *last += 1);
        self.openers.update_value(|openers| openers.push(opener));
        self.stack
            .update(|stack| stack.push((self.last.get_value(), sheet)));
        self.entries.set(self.depth());
    }

    fn depth(self) -> u32 {
        self.stack.with_untracked(Vec::len) as u32
    }

    /// Closes the sheet on top.
    pub(crate) fn close(self, how: Close) {
        self.close_to(self.depth().saturating_sub(1), how);
    }

    pub(crate) fn close_all(self, how: Close) {
        self.close_to(0, how);
    }

    /// The focus goes back to what opened the lowest sheet that closes.
    fn close_to(self, depth: u32, how: Close) {
        // A number field reports its value when it loses the focus.
        leave_field();
        let depth = depth as usize;
        let opener = self
            .openers
            .try_update_value(|openers| {
                let opener = openers.get(depth).cloned().flatten();
                openers.truncate(depth);
                opener
            })
            .flatten();
        let gone = self
            .stack
            .try_update(|stack| stack.split_off(depth.min(stack.len())));
        self.entries.set(self.depth());
        for (_, sheet) in gone.into_iter().flatten() {
            if let Some(closed) = sheet.closed {
                closed(how);
            }
        }
        self.after.run(());
        request_animation_frame(move || {
            // A hidden element does not take the focus.
            let took = opener.is_some_and(|opener| {
                let _ = opener.focus();
                document().active_element().as_ref() == Some(&opener)
            });
            if !took && depth == 0 {
                focus_by_id(self.home);
            }
        });
    }

    /// The dialog. `forward` can open a sheet again on the history entry that it left, and returns
    /// false when there is none.
    pub(crate) fn dialog(self, forward: impl Fn() -> bool + 'static) -> AnyView {
        let dialog = NodeRef::<leptos::html::Dialog>::new();
        self.entries
            .watch(move |level| self.close_to(level, Close::Back), forward);
        crate::views::util::effect(move || {
            let top = self.stack.with(|stack| stack.last().map(|(id, _)| *id));
            let Some(dialog) = dialog.get() else { return };
            match top {
                Some(id) => {
                    if !dialog.open() {
                        let _ = dialog.show_modal();
                    }
                    let _ = dialog.set_attribute("aria-labelledby", &title_id(id));
                    request_animation_frame(move || focus_into(id));
                }
                None if dialog.open() => dialog.close(),
                None => {}
            }
        });
        let level = move |id: u32| {
            provide_context(Level(id));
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
                    if event.key() == "Escape" {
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
        view! {
            <div class="tool-sheet-head">
                <h2 id=id tabindex="-1">{title}</h2>
                <span class="tool-sheet-result">{result}</span>
            </div>
            <div class="tool-sheet-body">{body}</div>
            <div class="tool-sheet-foot">{foot}</div>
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
            button("btn", "Cancel", on(move |_| self.close(Close::Done))),
            view! { <button type="submit" class="btn btn-primary tool-sheet-end">"Save"</button> }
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

    /// The last line of a sheet whose rows act at once.
    pub(crate) fn done(self) -> Vec<AnyView> {
        vec![button(
            "btn tool-sheet-end",
            "Done",
            on(move |_| self.close(Close::Done)),
        )]
    }

    /// The last line of a choice that another sheet asked for.
    pub(crate) fn back(self) -> Vec<AnyView> {
        vec![button("btn", "Back", on(move |_| self.close(Close::Done)))]
    }
}

fn title_id(id: u32) -> String {
    format!("tool-sheet-{id}")
}

#[derive(Clone, Copy)]
struct Level(u32);

/// The focus goes to the field that asks for it, else to the title. It stays where it is inside
/// the sheet, so that a row keeps it when the sheet that it opened closes.
fn focus_into(id: u32) {
    let inside = document().active_element().is_some_and(|node| {
        node.closest(".tool-sheet:not([hidden])")
            .is_ok_and(|sheet| sheet.is_some())
    });
    if !inside && !focus_field(".tool-sheet:not([hidden]) [autofocus]") {
        focus_by_id(&title_id(id));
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
