//! The rows of a tool: a list of named lines, each with one control. The styles (`tool-row` in
//! `web/styles.css`) belong to no single tool.

use super::*;
use crate::attack_routine::signed;

/// The control that was pressed. WebKit gives a pressed button no focus, so the event says it.
fn pressed(event: &web_sys::MouseEvent) -> Option<web_sys::HtmlElement> {
    event
        .current_target()
        .and_then(|node| node.dyn_into::<web_sys::HtmlElement>().ok())
}

/// A row that opens something, or does something at once.
#[component]
pub(super) fn Row(
    #[prop(into)] name: Signal<String>,
    #[prop(into, default = Signal::from(""))] value: Signal<String>,
    #[prop(into, default = Signal::from(""))] note: Signal<String>,
    /// The row does something and leads nowhere, so it has no chevron.
    #[prop(default = false)]
    acts: bool,
    /// The value or the name in the accent color: something is to be done.
    #[prop(into, default = Signal::from(false))]
    calls: Signal<bool>,
    press: Callback<Option<web_sys::HtmlElement>>,
) -> impl IntoView {
    view! {
        <button type="button" class="tool-row" data-calls=move || (acts || calls.get()).then_some("")
            on:click=move |ev| press.run(pressed(&ev))>
            <span class="tool-row-name">{move || name.get()}<small>{move || note.get()}</small></span>
            <span class="tool-row-value">{move || value.get()}</span>
            {(!acts).then(|| icons::chevron_right("tool-row-chevron"))}
        </button>
    }
    .into_fresh()
}

/// A row that is on or off.
#[component]
pub(super) fn Switch(
    name: &'static str,
    #[prop(into, default = Signal::from(""))] note: Signal<String>,
    #[prop(into)] value: Signal<bool>,
    set: Callback<bool>,
) -> impl IntoView {
    let id = format!("switch-{}", name.replace(' ', "-").to_lowercase());
    view! {
        <label class="tool-row">
            <span class="tool-row-name"><span>{name}</span><small id=id.clone()>{move || note.get()}</small></span>
            <input type="checkbox" role="switch" class="tool-switch" aria-label=name aria-describedby=id
                prop:checked=move || value.get() on:change=move |ev| set.run(event_target_checked(&ev)) />
        </label>
    }
    .into_fresh()
}

/// A row with a number between a minus and a plus. The number can also be typed.
#[component]
pub(super) fn Step(
    name: &'static str,
    value: Signal<i32>,
    set: Callback<i32>,
    #[prop(default = -99)] min: i32,
    #[prop(default = 99)] max: i32,
    /// A count or a level has no sign.
    #[prop(default = true)]
    has_sign: bool,
) -> impl IntoView {
    let nudge = move |by: i32| set.run((value.get_untracked() + by).clamp(min, max));
    view! {
        <div class="tool-row tool-step">
            <span class="tool-row-name" aria-hidden="true">{name}</span>
            // The number takes the arrow keys, so Tab goes past the two buttons.
            <button type="button" tabindex="-1" aria-label=format!("{name}: one less") on:click=move |_| nudge(-1)>"−"</button>
            <span class="tool-number">
                <span aria-hidden="true">{move || (has_sign && value.get() >= 0).then_some("+")}</span>
                <input type="number" min=min max=max step="1" inputmode=(min >= 0).then_some("numeric") aria-label=name
                    style:inline-size=move || format!("{}ch", value.get().to_string().len())
                    prop:value=move || value.get()
                    on:input=move |ev| {
                        if let Ok(number) = event_target_value(&ev).parse::<i32>() {
                            set.run(number.clamp(min, max));
                        }
                    }
                    on:change=move |ev| {
                        let target: web_sys::HtmlInputElement = event_target(&ev);
                        // An empty field is 0. Text that is no number leaves the last number.
                        let number = match target.value().parse::<i32>() {
                            Ok(number) => number,
                            Err(_) if target.check_validity() => 0,
                            Err(_) => value.get_untracked(),
                        }
                        .clamp(min, max);
                        set.run(number);
                        target.set_value(&number.to_string());
                    } />
            </span>
            <button type="button" tabindex="-1" aria-label=format!("{name}: one more") on:click=move |_| nudge(1)>"+"</button>
        </div>
    }
    .into_fresh()
}

/// One choice of a list. `edit` adds a button beside it.
#[component]
pub(super) fn Pick(
    /// The same for every choice of the list.
    group: &'static str,
    #[prop(into)] name: Signal<String>,
    #[prop(into, default = Signal::from(""))] note: Signal<String>,
    #[prop(into, default = Signal::from(""))] value: Signal<String>,
    #[prop(into)] checked: Signal<bool>,
    pick: Callback<()>,
    #[prop(optional)] edit: Option<Callback<Option<web_sys::HtmlElement>>>,
) -> impl IntoView {
    view! {
        <div class="tool-row tool-pick">
            <label>
                <input type="radio" name=group prop:checked=move || checked.get() on:change=move |_| pick.run(()) />
                <span class="tool-row-name">{move || name.get()}<small>{move || note.get()}</small></span>
                <span class="tool-row-value">{move || value.get()}</span>
            </label>
            {edit.map(|edit| view! {
                <button type="button" aria-label=move || format!("Edit {}", name.get())
                    on:click=move |ev| edit.run(pressed(&ev))>"Edit"</button>
            })}
        </div>
    }
    .into_fresh()
}

/// Two to four short choices in one bar, under their name.
#[component]
pub(super) fn Segments(
    name: &'static str,
    #[prop(into)] choices: Vec<&'static str>,
    value: Signal<usize>,
    set: Callback<usize>,
) -> impl IntoView {
    view! {
        <fieldset class="tool-row tool-segments">
            <legend>{name}</legend>
            <div>
                {choices.into_iter().enumerate().map(|(index, choice)| view! {
                    <label>
                        <input type="radio" name=name prop:checked=move || value.get() == index
                            on:change=move |_| set.run(index) />
                        <span>{choice}</span>
                    </label>
                }).collect_view()}
            </div>
        </fieldset>
    }
    .into_fresh()
}

/// A row with a text field.
#[component]
pub(super) fn Entry(
    name: &'static str,
    placeholder: &'static str,
    value: Signal<String>,
    set: Callback<String>,
) -> impl IntoView {
    view! {
        <label class="tool-row tool-entry">
            <span class="tool-row-name">{name}</span>
            <input type="text" maxlength="80" autocomplete="off" placeholder=placeholder
                prop:value=move || value.get() on:input=move |ev| set.run(event_target_value(&ev)) />
        </label>
    }
    .into_fresh()
}

/// `BAB +6 · STR +4 · DEX +2`, with the monk level before it.
pub(super) fn values_line(sheet: &Worksheet) -> String {
    let level = match sheet.who.flurry {
        Flurry::None => String::new(),
        _ => format!("Monk {} · ", sheet.who.flurry_level()),
    };
    format!(
        "{level}BAB {} · STR {} · DEX {}",
        signed(sheet.base_attack()),
        signed(sheet.who.strength),
        signed(sheet.who.dexterity)
    )
}
