//! The sheets over the page. They stand in one modal dialog, each on the one that opened it. Every
//! level has a history entry, so Back closes one sheet and stays in the tool.

use super::*;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Sheet {
    Roll,
    RollWeapon,
    Change,
    Named,
    Routine,
    Spellstrike,
    Grip,
    Weapons(Hand),
    WeaponForm,
    Character,
    Size,
    Fighting,
    Flurry,
    More,
    Reset,
}

#[derive(Clone, Copy)]
pub(super) struct Sheets {
    /// The open sheets from the lowest, each with a number of its own.
    stack: RwSignal<Vec<(u32, Sheet)>>,
    openers: StoredValue<Vec<Option<web_sys::HtmlElement>>, LocalStorage>,
    last: StoredValue<u32>,
    entries: DialogEntries,
}

/// How a sheet closes.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Close {
    /// The reader is done with it or drops its input.
    Done,
    /// Back, which can be a mistake. The input of the weapon form stays.
    Back,
}

impl Sheets {
    pub(super) fn new() -> Self {
        Self {
            stack: RwSignal::new(Vec::new()),
            openers: StoredValue::new_local(Vec::new()),
            last: StoredValue::new(0),
            entries: DialogEntries::of_tool(&[]),
        }
    }

    pub(super) fn has(self, sheet: Sheet) -> bool {
        self.stack
            .with(|stack| stack.iter().any(|(_, open)| *open == sheet))
    }

    /// What a row does that opens a sheet.
    pub(super) fn opens(self, sheet: Sheet) -> Callback<Option<web_sys::HtmlElement>> {
        Callback::new(move |opener| self.open(sheet, opener))
    }

    pub(super) fn open(self, sheet: Sheet, opener: Option<web_sys::HtmlElement>) {
        self.last.update_value(|last| *last += 1);
        self.openers.update_value(|openers| openers.push(opener));
        self.stack
            .update(|stack| stack.push((self.last.get_value(), sheet)));
        self.entries.set(self.depth());
    }

    fn depth(self) -> u32 {
        self.stack.with_untracked(Vec::len) as u32
    }

    /// The focus goes back to what opened the lowest sheet that closes.
    fn close_to(self, depth: u32) {
        let depth = depth as usize;
        let opener = self
            .openers
            .try_update_value(|openers| {
                let opener = openers.get(depth).cloned().flatten();
                openers.truncate(depth);
                opener
            })
            .flatten();
        self.stack.update(|stack| stack.truncate(depth));
        self.entries.set(self.depth());
        request_animation_frame(move || {
            if let Some(opener) = opener
                && opener.is_connected()
            {
                let _ = opener.focus();
            }
        });
    }
}

impl Page {
    /// Closes the sheet on top.
    pub(super) fn close(self, how: Close) {
        self.close_sheets(self.sheets.depth().saturating_sub(1), how);
    }

    pub(super) fn close_sheets(self, depth: u32, how: Close) {
        let had_form = untrack(|| self.sheets.has(Sheet::WeaponForm));
        // A number field reports its value when it loses the focus.
        leave_field();
        self.sheets.close_to(depth);
        if had_form && !untrack(|| self.sheets.has(Sheet::WeaponForm)) {
            self.draft.update(|draft| match how {
                Close::Done => *draft = Draft::default(),
                Close::Back => draft.put_away(),
            });
        }
        self.settle_values();
    }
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

/// The dialog. A press on the page behind it is `Done`, except over a form, which has input.
#[component]
pub(super) fn SheetHost() -> impl IntoView {
    let page = expect_context::<Page>();
    let sheets = page.sheets;
    let dialog = NodeRef::<leptos::html::Dialog>::new();
    sheets.entries.watch(
        move |level| page.close_sheets(level, Close::Back),
        move || page.resume(None),
    );
    crate::views::util::effect(move || {
        let top = sheets.stack.with(|stack| stack.last().copied());
        let Some(dialog) = dialog.get() else { return };
        match top {
            Some((id, _)) => {
                if !dialog.open() {
                    let _ = dialog.show_modal();
                }
                let _ = dialog.set_attribute("aria-labelledby", &title_id(id));
                request_animation_frame(move || {
                    let first = dialog
                        .query_selector(".tool-sheet:not([hidden]) [autofocus]")
                        .ok()
                        .flatten()
                        .and_then(|field| field.dyn_into::<web_sys::HtmlElement>().ok());
                    let inside = document().active_element().is_some_and(|node| {
                        node.closest(".tool-sheet:not([hidden])")
                            .is_ok_and(|n| n.is_some())
                    });
                    if inside && first.is_none() {
                        return;
                    }
                    match first {
                        Some(field) => {
                            let _ = field.focus();
                        }
                        None => {
                            focus_by_id(&title_id(id));
                        }
                    }
                });
            }
            None if dialog.open() => dialog.close(),
            None => {}
        }
    });
    view! {
        <dialog node_ref=dialog class="tool-sheets"
            on:cancel=move |event: web_sys::Event| {
                event.prevent_default();
                page.close(Close::Back);
            }
            on:keydown=move |event: web_sys::KeyboardEvent| {
                if event.key() == "Escape" {
                    event.prevent_default();
                    page.close(Close::Done);
                }
            }
            on:click=move |event: web_sys::MouseEvent| {
                let outside = event.target() == event.current_target();
                let form = sheets.stack.with_untracked(|stack| {
                    matches!(stack.last(), Some((_, Sheet::Change | Sheet::Named | Sheet::WeaponForm | Sheet::Reset)))
                });
                if outside && !form {
                    page.close_sheets(0, Close::Done);
                }
            }
            on:close=move |_| {
                // A browser can close the dialog on a second close request without asking.
                if sheets.depth() > 0 && dialog.get_untracked().is_some_and(|dialog| !dialog.open()) {
                    page.close_sheets(0, Close::Back);
                }
            }>
            <For each=move || sheets.stack.get() key=|(id, _)| *id children=move |(id, sheet)| {
                let below = move || sheets.stack.with(|stack| stack.last().is_none_or(|(top, _)| *top != id));
                view! {
                    <section class="tool-sheet" hidden=below>{content(page, sheet, id)}</section>
                }.into_fresh()
            } />
        </dialog>
    }
}

fn title_id(id: u32) -> String {
    format!("attack-sheet-{id}")
}

fn content(page: Page, sheet: Sheet, id: u32) -> AnyView {
    provide_context(Level(id));
    match sheet {
        Sheet::Roll => roll::roll_sheet(page),
        Sheet::RollWeapon => roll::weapon_sheet(page),
        Sheet::Change => roll::change_sheet(page),
        Sheet::Named => roll::named_sheet(page),
        Sheet::Routine => turn::routine_sheet(page),
        Sheet::Spellstrike => turn::spellstrike_sheet(page),
        Sheet::Grip => turn::grip_sheet(page),
        Sheet::Weapons(hand) => turn::weapons_sheet(page, hand),
        Sheet::WeaponForm => editor::weapon_form(page),
        Sheet::Character => character::character_sheet(page),
        Sheet::Size => character::size_sheet(page),
        Sheet::Fighting => character::fighting_sheet(page),
        Sheet::Flurry => character::flurry_sheet(page),
        Sheet::More => turn::more_sheet(page),
        Sheet::Reset => turn::reset_sheet(page),
    }
}

#[derive(Clone, Copy)]
struct Level(u32);

/// The parts of a sheet. The title keeps its place and the last line too; what is between scrolls.
pub(super) fn frame(
    title: impl IntoView + 'static,
    result: impl IntoView + 'static,
    body: impl IntoView + 'static,
    foot: impl IntoView + 'static,
) -> AnyView {
    let id = title_id(expect_context::<Level>().0);
    view! {
        <div class="tool-sheet-head">
            <h2 id=id tabindex="-1">{title.into_any()}</h2>
            <span class="tool-sheet-result">{result.into_any()}</span>
        </div>
        <div class="tool-sheet-body">{body.into_any()}</div>
        <div class="tool-sheet-foot">{foot.into_any()}</div>
    }
    .into_any()
}

/// The last line of a sheet whose rows act at once.
pub(super) fn done(page: Page) -> AnyView {
    view! { <button type="button" class="btn tool-sheet-end" on:click=move |_| page.close(Close::Done)>"Done"</button> }
        .into_any()
}

/// The last line of a choice that another sheet asked for.
pub(super) fn back(page: Page) -> AnyView {
    view! { <button type="button" class="btn" on:click=move |_| page.close(Close::Done)>"Back"</button> }
        .into_any()
}

/// The last line of a form.
pub(super) fn cancel_or(page: Page, save: &'static str) -> AnyView {
    view! {
        <button type="button" class="btn" on:click=move |_| page.close(Close::Done)>"Cancel"</button>
        <button type="submit" class="btn btn-primary tool-sheet-end">{save}</button>
    }
    .into_any()
}
