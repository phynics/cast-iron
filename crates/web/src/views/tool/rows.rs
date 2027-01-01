//! The rows of a tool: a list of named lines, each with one control.

use super::ui;
use std::sync::atomic::{AtomicU32, Ordering};

use leptos::prelude::*;
use wasm_bindgen::JsCast;

use super::state::{live, memo};
use crate::views::fresh::IntoFresh;
use crate::views::icons;

/// What a press started from. The focus goes back to it when a sheet closes.
pub(crate) type Opener = Option<web_sys::HtmlElement>;

/// Text that stands or follows a signal.
#[derive(Clone)]
pub(crate) enum Words {
    Fixed(String),
    Live(Signal<String>),
}

impl Words {
    fn get(&self) -> String {
        match self {
            Self::Fixed(text) => text.clone(),
            Self::Live(text) => text.get(),
        }
    }
}

/// A name that nothing else on the page has: the id of a note, or the name of a list of choices.
/// Two sheets, or two rows of a list, can show the same row at the same time.
pub(crate) fn own_id() -> String {
    static LAST: AtomicU32 = AtomicU32::new(0);
    format!("tool-{}", LAST.fetch_add(1, Ordering::Relaxed))
}

impl From<&str> for Words {
    fn from(text: &str) -> Self {
        Self::Fixed(text.into())
    }
}

impl From<String> for Words {
    fn from(text: String) -> Self {
        Self::Fixed(text)
    }
}

impl From<Signal<String>> for Words {
    fn from(text: Signal<String>) -> Self {
        Self::Live(text)
    }
}

pub(crate) fn words(text: impl Into<Words>) -> AnyView {
    fn view(text: Words) -> AnyView {
        match text {
            Words::Fixed(text) => text.into_any(),
            Words::Live(text) => (move || text.get()).into_any(),
        }
    }
    view(text.into())
}

/// The control that was pressed. WebKit gives a pressed button no focus, so the event says it.
pub(crate) fn pressed(event: &web_sys::MouseEvent) -> Opener {
    event
        .current_target()
        .and_then(|node| node.dyn_into::<web_sys::HtmlElement>().ok())
}

enum Control {
    Press {
        press: Callback<Opener>,
        /// The row leads to a sheet, which its chevron says.
        opens: bool,
        id: Option<String>,
    },
    /// The row leads to another page.
    Link {
        href: String,
        click: Option<Callback<web_sys::MouseEvent>>,
    },
    Switch(Signal<bool>, Callback<bool>),
    Pick {
        /// The same for every choice of one list, and for no other list: see [`own_id`].
        group: String,
        checked: Signal<bool>,
        pick: Callback<()>,
        edit: Option<Callback<Opener>>,
    },
}

/// A row whose name can have a note below it and a value at the end.
pub(crate) struct Row {
    name: Words,
    note: Words,
    value: Words,
    calls: Option<Signal<bool>>,
    control: Control,
}

impl Row {
    fn new(name: Words, control: Control) -> Self {
        Self {
            name,
            note: "".into(),
            value: "".into(),
            calls: None,
            control,
        }
    }

    /// A row that opens something.
    pub(crate) fn open(name: impl Into<Words>, press: Callback<Opener>) -> Self {
        let id = None;
        let opens = true;
        Self::new(name.into(), Control::Press { press, opens, id })
    }

    /// A row that does something at once.
    pub(crate) fn act(name: impl Into<Words>, press: Callback<Opener>) -> Self {
        let id = None;
        let opens = false;
        Self::new(name.into(), Control::Press { press, opens, id })
    }

    /// A row that goes to another page.
    pub(crate) fn link(name: impl Into<Words>, href: String) -> Self {
        Self::new(name.into(), Control::Link { href, click: None })
    }

    /// What a press on a link does besides going there.
    pub(crate) fn click(mut self, run: Callback<web_sys::MouseEvent>) -> Self {
        if let Control::Link { click, .. } = &mut self.control {
            *click = Some(run);
        }
        self
    }

    /// A row that is on or off.
    pub(crate) fn switch(name: impl Into<Words>, value: Signal<bool>, set: Callback<bool>) -> Self {
        Self::new(name.into(), Control::Switch(value, set))
    }

    /// One choice of a list.
    pub(crate) fn pick(
        group: impl Into<String>,
        name: impl Into<Words>,
        checked: Signal<bool>,
        pick: Callback<()>,
    ) -> Self {
        let edit = None;
        Self::new(
            name.into(),
            Control::Pick {
                group: group.into(),
                checked,
                pick,
                edit,
            },
        )
    }

    pub(crate) fn note(mut self, note: impl Into<Words>) -> Self {
        self.note = note.into();
        self
    }

    pub(crate) fn value(mut self, value: impl Into<Words>) -> Self {
        self.value = value.into();
        self
    }

    /// Something is to be done here: the value, or the name without one, has the accent color.
    pub(crate) fn calls(mut self, calls: impl Into<Signal<bool>>) -> Self {
        self.calls = Some(calls.into());
        self
    }

    /// The id of a row that takes the focus.
    pub(crate) fn id(mut self, own: String) -> Self {
        if let Control::Press { id, .. } = &mut self.control {
            *id = Some(own);
        }
        self
    }

    /// A button beside a choice.
    pub(crate) fn edit(mut self, run: Callback<Opener>) -> Self {
        if let Control::Pick { edit, .. } = &mut self.control {
            *edit = Some(run);
        }
        self
    }

    pub(crate) fn view(self) -> AnyView {
        let Self {
            name,
            note,
            value,
            calls,
            control,
        } = self;
        match control {
            Control::Press { press, opens, id } => view! {
                <button type="button" class="tool-row" id=id
                    data-calls=move || (!opens || calls.is_some_and(|calls| calls.get())).then_some("")
                    on:click=move |event| press.run(pressed(&event))>
                    <span class="tool-row-name">{words(name)}<small>{words(note)}</small></span>
                    <span class="tool-row-value">{words(value)}</span>
                    {opens.then(|| icons::chevron_right("tool-row-chevron"))}
                </button>
            }
            .into_fresh(),
            Control::Link { href, click } => view! {
                <a class="tool-row" href=href on:click=move |event| {
                    if let Some(click) = click {
                        click.run(event);
                    }
                }>
                    <span class="tool-row-name">{words(name)}<small>{words(note)}</small></span>
                    <span class="tool-row-value">{words(value)}</span>
                    {icons::chevron_right("tool-row-chevron")}
                </a>
            }
            .into_fresh(),
            Control::Switch(on, set) => {
                let label = name.clone();
                let id = own_id();
                view! {
                    <label class="tool-row">
                        <span class="tool-row-name"><span>{words(name)}</span><small id=id.clone()>{words(note)}</small></span>
                        <input type="checkbox" role="switch" class="tool-switch" aria-label=move || label.get() aria-describedby=id
                            prop:checked=move || on.get() on:change=move |event| set.run(event_target_checked(&event)) />
                    </label>
                }
                .into_fresh()
            }
            Control::Pick {
                group,
                checked,
                pick,
                edit,
            } => {
                let edit = edit.map(|edit| {
                    let name = name.clone();
                    view! {
                        <button type="button" aria-label=move || format!("Edit {}", name.get())
                            on:click=move |event| edit.run(pressed(&event))>{words(ui("Edit", "Bearbeiten"))}</button>
                    }
                });
                view! {
                    <div class="tool-row tool-pick">
                        <label>
                            <input type="radio" name=group prop:checked=move || checked.get() on:change=move |_| pick.run(()) />
                            <span class="tool-row-name">{words(name)}<small>{words(note)}</small></span>
                            <span class="tool-row-value">{words(value)}</span>
                        </label>
                        {edit}
                    </div>
                }
                .into_fresh()
            }
        }
    }
}

/// A row that copies a text, and what stands below its box: the text itself, with this label, when
/// the browser cannot copy. `Copied` stands until there is another text.
pub(crate) fn copy_row(
    name: &'static str,
    by_hand: &'static str,
    text: Signal<String>,
) -> [AnyView; 2] {
    // The text of the last press, and whether it was copied.
    let last = RwSignal::new(None::<(String, bool)>);
    let is_last = move |copied: bool| {
        last.with(|last| {
            (last.as_ref())
                .is_some_and(|(last, was)| *was == copied && text.with(|text| text == last))
        })
    };
    let copy = move |_| {
        let text = text.get_untracked();
        leptos::task::spawn_local(async move {
            let copied = crate::js::copy_text(&text).await.is_ok();
            last.try_set(Some((text, copied)));
        });
    };
    let copied = super::derive(move || if is_last(true) { "Copied" } else { "" }.to_string());
    let row = Row::act(name, super::on(copy)).value(copied);
    let below = view! {
        <span class="sr-only" role="status">{words(copied)}</span>
        {live(move || {
            let text = is_last(false).then(|| text.get());
            text.map(|text| view! { <pre class="tool-copy" aria-label=by_hand tabindex="0">{text}</pre> })
                .into_any()
        })}
    };
    [row.view(), below.into_fresh()]
}

/// Rows in one box.
pub(crate) fn rows(rows: Vec<AnyView>) -> AnyView {
    view! { <div class="tool-rows">{rows}</div> }.into_fresh()
}

/// The name of the box below it.
pub(crate) fn rows_title(title: impl Into<Words>) -> AnyView {
    view! { <h3 class="tool-rows-title">{words(title)}</h3> }.into_fresh()
}

/// Views that hide while `shown` is false, and keep their state.
pub(crate) fn when(shown: impl Into<Signal<bool>>, views: Vec<AnyView>) -> AnyView {
    let shown = shown.into();
    view! { <div hidden=move || !shown.get()>{views}</div> }.into_fresh()
}

/// A list that keeps the row of an id while the list changes.
pub(crate) fn keyed(
    ids: Signal<Vec<u32>>,
    row: impl Fn(u32) -> AnyView + Send + Sync + 'static,
) -> AnyView {
    let row = super::on_view(row);
    view! { <For each=move || ids.get() key=|id| *id children=move |id| row.run(id) /> }.into_any()
}

/// A line that says a value and does nothing.
pub(crate) fn fact(name: impl Into<Words>, value: impl Into<Words>) -> AnyView {
    line("tool-row", name.into(), "".into(), value.into())
}

/// What cannot be used now, with the reason.
pub(crate) fn unusable(name: impl Into<Words>, reason: impl Into<Words>) -> AnyView {
    line(
        "tool-row tool-row-off",
        name.into(),
        reason.into(),
        "".into(),
    )
}

fn line(class: &'static str, name: Words, note: Words, value: Words) -> AnyView {
    view! {
        <div class=class>
            <span class="tool-row-name">{words(name)}<small>{words(note)}</small></span>
            <span class="tool-row-value">{words(value)}</span>
        </div>
    }
    .into_fresh()
}

/// A number between a minus and a plus. The number can also be typed.
pub(crate) struct Step {
    pub(crate) name: Words,
    /// What stands in the place of the name, such as a button.
    pub(crate) head: Option<AnyView>,
    pub(crate) value: Signal<i32>,
    pub(crate) set: Callback<i32>,
    pub(crate) min: i32,
    pub(crate) max: i32,
    /// A count or a level has no sign.
    pub(crate) has_sign: bool,
    /// 0 stands for no number, and the buttons go from it to this one.
    pub(crate) first: Option<i32>,
    /// What minus does at the lowest number, such as taking the row away.
    pub(crate) below: Option<Callback<()>>,
}

/// A bonus or a penalty.
pub(crate) fn step(name: impl Into<Words>, value: Signal<i32>, set: Callback<i32>) -> Step {
    Step {
        name: name.into(),
        head: None,
        value,
        set,
        min: -99,
        max: 99,
        has_sign: true,
        first: None,
        below: None,
    }
}

impl Step {
    /// A bonus that is never a penalty.
    pub(crate) fn from(self, min: i32) -> Self {
        Self { min, ..self }
    }

    /// Shows this in the place of the name, which then only labels the number.
    pub(crate) fn head(self, head: AnyView) -> Self {
        let head = Some(head);
        Self { head, ..self }
    }

    pub(crate) fn count(self, min: i32, max: i32) -> Self {
        Self {
            min,
            max,
            has_sign: false,
            ..self
        }
    }

    /// Runs this for one less than the lowest number.
    pub(crate) fn below(self, run: Callback<()>) -> Self {
        let below = Some(run);
        Self { below, ..self }
    }

    /// Shows 0 as an empty field: the reader has not said the number. A press on a button starts at
    /// `first`.
    pub(crate) fn blank(self, first: i32) -> Self {
        let first = Some(first);
        Self { first, ..self }
    }

    pub(crate) fn view(self) -> AnyView {
        let Self {
            name,
            head,
            value,
            set,
            min,
            max,
            has_sign,
            first,
            below,
        } = self;
        let is_blank = move || first.is_some() && value.get() == 0;
        let text = move || {
            if is_blank() {
                String::new()
            } else {
                value.get().to_string()
            }
        };
        let head = head.unwrap_or_else(|| {
            let name = words(name.clone());
            view! { <span class="tool-row-name" aria-hidden="true">{name}</span> }.into_any()
        });
        // The number takes the arrow keys, so Tab goes past the two buttons.
        let nudge = |by: i32, words: &'static str, sign: &'static str| {
            let name = name.clone();
            view! {
                <button type="button" tabindex="-1" aria-label=move || format!("{}: {words}", name.get())
                    on:click=move |_| {
                        let next = match (value.get_untracked(), first) {
                            (0, Some(first)) => first,
                            (value, _) => value + by,
                        };
                        if let Some(below) = below.filter(|_| next < min) {
                            below.run(());
                            return;
                        }
                        set.run(next.clamp(min, max));
                    }>{sign}</button>
            }
        };
        let (less, more) = (nudge(-1, "one less", "−"), nudge(1, "one more", "+"));
        view! {
            <div class="tool-row tool-step">
                {head}
                <span class="tool-nudge">
                {less}
                // A finger that lands beside the digits reaches the field too.
                <label class="tool-number">
                    <span aria-hidden="true">{move || (has_sign && value.get() >= 0).then_some("+")}</span>
                    <input type="number" min=min max=max step="1" inputmode=(min >= 0).then_some("numeric") aria-label=move || name.get()
                        placeholder=first.map(|_| "—")
                        style:inline-size=move || format!("{}ch", value.get().to_string().len())
                        prop:value=text
                        on:input=move |event| {
                            if let Ok(number) = event_target_value(&event).parse::<i32>() {
                                set.run(number.clamp(min, max));
                            }
                        }
                        on:change=move |event| {
                            // A browser reports the value also when the field goes with its page.
                            let Some(last) = value.try_get_untracked() else { return };
                            let target: web_sys::HtmlInputElement = event_target(&event);
                            // An empty field is 0. Text that is no number leaves the last number.
                            let number = match target.value().parse::<i32>() {
                                Ok(number) => number,
                                Err(_) if target.check_validity() => 0,
                                Err(_) => last,
                            }
                            .clamp(min, max);
                            set.run(number);
                            let is_blank = first.is_some() && number == 0;
                            target.set_value(&if is_blank { String::new() } else { number.to_string() });
                        } />
                </label>
                {more}
                </span>
            </div>
        }
        .into_fresh()
    }
}

/// Two to four short choices in one bar, under their name.
pub(crate) fn segments(
    name: impl Into<Words>,
    choices: &[impl Clone + Into<Words>],
    value: Signal<usize>,
    set: Callback<usize>,
) -> AnyView {
    let class = "tool-row tool-segments";
    segments_view(
        class,
        name.into(),
        "".into(),
        choices.iter().cloned().map(Into::into).collect(),
        value,
        set,
    )
}

/// `segments` with a note below the name. `beside` puts the bar at the end of the line where there is
/// room, for two short choices.
pub(crate) fn segments_noted(
    name: impl Into<Words>,
    note: impl Into<Words>,
    beside: bool,
    choices: &[impl Clone + Into<Words>],
    value: Signal<usize>,
    set: Callback<usize>,
) -> AnyView {
    let class = if beside {
        "tool-row tool-segments tool-segments-beside"
    } else {
        "tool-row tool-segments"
    };
    segments_view(
        class,
        name.into(),
        note.into(),
        choices.iter().cloned().map(Into::into).collect(),
        value,
        set,
    )
}

fn segments_view(
    class: &'static str,
    name: Words,
    note: Words,
    choices: Vec<Words>,
    value: Signal<usize>,
    set: Callback<usize>,
) -> AnyView {
    let group = own_id();
    let choices: Vec<_> = choices
        .into_iter()
        .enumerate()
        .map(|(index, choice)| {
            view! {
                <label>
                    <input type="radio" name=group.clone() prop:checked=move || value.get() == index
                        on:change=move |_| set.run(index) />
                    <span>{words(choice)}</span>
                </label>
            }
        })
        .collect();
    let id = own_id();
    let label = name.clone();
    view! {
        // The note describes the choices and is no part of their name.
        <fieldset class=class aria-label=move || label.get() aria-describedby=id>
            <legend>{words(name.clone())}<small id=id.clone()>{words(note)}</small></legend>
            <div>{choices}</div>
        </fieldset>
    }
    .into_fresh()
}

/// A choice from a longer list in a row, with the list of the system. A choice is its place in the
/// type and its label.
#[allow(dead_code, reason = "for a tool with long lists")]
pub(crate) fn choice(
    name: impl Into<Words>,
    choices: impl Into<Signal<Vec<(usize, String)>>>,
    value: Signal<usize>,
    set: Callback<usize>,
) -> AnyView {
    choice_view(name.into(), choices.into(), value, set)
}

#[allow(dead_code, reason = "for a tool with long lists")]
fn choice_view(
    name: Words,
    choices: Signal<Vec<(usize, String)>>,
    value: Signal<usize>,
    set: Callback<usize>,
) -> AnyView {
    let label = name.clone();
    view! {
        <label class="tool-row tool-entry">
            <span class="tool-row-name">{words(name.clone())}</span>
            // The text of the label takes in the options, so the list has its name for itself.
            <select aria-label=move || label.get() on:change=move |event| {
                if let Ok(index) = event_target_value(&event).parse() {
                    set.run(index);
                }
            }>
                {move || {
                    let chosen = value.get();
                    let options = choices.get().into_iter().map(|(index, label)| view! {
                        <option value=index selected=index == chosen prop:selected=index == chosen>{label}</option>
                    });
                    options.collect::<Vec<_>>()
                }}
            </select>
        </label>
    }
    .into_fresh()
}

/// A row with a text field.
pub(crate) struct Entry {
    name: Words,
    placeholder: Words,
    value: Signal<String>,
    set: Callback<String>,
    /// What is wrong or unusual with the text, and whether the form refuses it.
    message: Option<Signal<(&'static str, bool)>>,
    first: bool,
}

pub(crate) fn entry(
    name: impl Into<Words>,
    placeholder: impl Into<Words>,
    value: Signal<String>,
    set: Callback<String>,
) -> Entry {
    Entry {
        name: name.into(),
        placeholder: placeholder.into(),
        value,
        set,
        message: None,
        first: false,
    }
}

impl Entry {
    pub(crate) fn message(mut self, message: Signal<(&'static str, bool)>) -> Self {
        self.message = Some(message);
        self
    }

    /// The field that takes the focus when the sheet opens.
    pub(crate) fn first(mut self) -> Self {
        self.first = true;
        self
    }

    pub(crate) fn view(self) -> AnyView {
        let Self {
            name,
            placeholder,
            value,
            set,
            message,
            first,
        } = self;
        let id = own_id();
        let label = name.clone();
        let message = move || message.map(|message| message.get()).unwrap_or_default();
        view! {
            <label class="tool-row tool-entry">
                <span class="tool-row-name">{words(name.clone())}
                    <small id=id.clone() data-error=move || message().1.then_some("")>{move || message().0}</small>
                </span>
                <input type="text" maxlength="80" autocomplete="off" placeholder=move || placeholder.get() autofocus=first
                    aria-label=move || label.get() aria-describedby=id aria-invalid=move || message().1.then_some("true")
                    prop:value=move || value.get() on:input=move |event| set.run(event_target_value(&event)) />
            </label>
        }
        .into_fresh()
    }
}

/// Rows that most readers do not need, behind their name.
#[allow(dead_code, reason = "for a tool with rows that few readers need")]
pub(crate) fn fold(
    title: impl Into<Words>,
    note: impl Into<Words>,
    open: bool,
    content: Vec<AnyView>,
) -> AnyView {
    fold_view(title.into(), note.into(), open, content)
}

#[allow(dead_code, reason = "for a tool with rows that few readers need")]
fn fold_view(title: Words, note: Words, open: bool, content: Vec<AnyView>) -> AnyView {
    view! {
        <details class="tool-fold" open=open>
            <summary>{icons::chevron_right("disclosure-chevron")}<span>{words(title)}</span><small>{words(note)}</small></summary>
            {content}
        </details>
    }
    .into_fresh()
}

/// A button with the classes of the app.
pub(crate) fn button(
    class: &'static str,
    label: impl Into<Words>,
    press: Callback<Opener>,
) -> AnyView {
    button_view(class, label.into(), press)
}

fn button_view(class: &'static str, label: Words, press: Callback<Opener>) -> AnyView {
    view! {
        <button type="button" class=class on:click=move |event| press.run(pressed(&event))>{words(label)}</button>
    }
    .into_fresh()
}

/// What just happened, with what the reader can do about it.
#[derive(Clone)]
pub(crate) struct Notice {
    pub(crate) text: String,
    pub(crate) actions: Vec<(&'static str, Callback<Opener>)>,
}

/// The line for a notice, at the bottom of the view.
#[allow(dead_code, reason = "for a tool with one notice")]
pub(crate) fn toast(notice: Signal<Option<Notice>>) -> AnyView {
    toasts(vec![notice])
}

/// A line for each notice that there is.
pub(crate) fn toasts(notices: Vec<Signal<Option<Notice>>>) -> AnyView {
    toast_lines(notices, false)
}

/// The lines of a sheet. A notice from before the sheet opened stays on the page: in the sheet it
/// takes the room of the rows, and has nothing to do with them.
pub(super) fn new_toasts(notices: Vec<Signal<Option<Notice>>>) -> AnyView {
    toast_lines(notices, true)
}

fn toast_lines(notices: Vec<Signal<Option<Notice>>>, only_new: bool) -> AnyView {
    let lines = notices.into_iter().map(|notice| {
        let read = move || notice.with(|notice| notice.as_ref().map(|n| n.text.clone()));
        let old = StoredValue::new(only_new.then(|| untrack(read)).flatten());
        // A line stands until its text changes, so that it is said once.
        let text = memo(move || {
            let text = read();
            if old.with_value(|old| old.is_some() && *old == text) {
                return None;
            }
            old.set_value(None);
            text
        });
        live(move || {
            let Some(text) = text.get() else {
                return ().into_any();
            };
            let actions = untrack(|| notice.get()).map(|notice| notice.actions);
            let actions: Vec<_> = (actions.into_iter().flatten())
                .map(|(label, run)| button("text-btn", label, run))
                .collect();
            view! { <p><span>{text}</span>{actions}</p> }.into_any()
        })
    });
    let lines: Vec<_> = lines.collect();
    view! { <div class="tool-toast" role="status">{lines}</div> }.into_fresh()
}
