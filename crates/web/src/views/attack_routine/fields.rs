use leptos::prelude::*;

pub(super) fn read<T: Send + Sync + 'static, V: Send + Sync + 'static>(
    state: RwSignal<T>,
    get: impl Fn(&T) -> V + Send + Sync + 'static,
) -> Signal<V> {
    Signal::derive(move || state.with(&get))
}

pub(super) fn write<T: Send + Sync + 'static, V: Send + Sync + 'static>(
    state: RwSignal<T>,
    set: impl Fn(&mut T, V) + Send + Sync + 'static,
) -> Callback<V> {
    Callback::new(move |value| state.update(|data| set(data, value)))
}

#[component]
pub(super) fn Number(
    label: &'static str,
    value: Signal<i32>,
    set: Callback<i32>,
    #[prop(default = -99)] min: i32,
    #[prop(default = 99)] max: i32,
    #[prop(optional)] described_by: Option<&'static str>,
) -> impl IntoView {
    view! {
        <label class="attack-field">
            {label}
            <input type="number" min=min max=max aria-describedby=described_by prop:value=move || value.get()
                on:input=move |ev| {
                    let text = event_target_value(&ev);
                    if let Ok(number) = text.parse::<i32>() {
                        set.run(number.clamp(min, max));
                    }
                }
                on:change=move |ev| {
                    let target: web_sys::HtmlInputElement = event_target(&ev);
                    let number = target.value().parse::<i32>().unwrap_or(0).clamp(min, max);
                    set.run(number);
                    target.set_value(&number.to_string());
                }
            />
        </label>
    }
}

#[component]
pub(super) fn Text(
    label: &'static str,
    value: Signal<String>,
    set: Callback<String>,
    #[prop(default = "")] placeholder: &'static str,
    #[prop(default = false)] required: bool,
    #[prop(default = false)] autofocus: bool,
) -> impl IntoView {
    view! {
        <label class="attack-field">
            {label}
            <input type="text" maxlength="80" autocomplete="off" placeholder=placeholder
                required=required autofocus=autofocus
                prop:value=move || value.get() on:input=move |ev| set.run(event_target_value(&ev)) />
        </label>
    }
}

#[component]
pub(super) fn Check(
    label: &'static str,
    value: Signal<bool>,
    set: Callback<bool>,
    #[prop(optional)] unavailable: Option<Signal<&'static str>>,
) -> impl IntoView {
    let reason = move || unavailable.map(|reason| reason.get()).unwrap_or("");
    view! {
        <label class="attack-check">
            <input type="checkbox" prop:checked=move || value.get() && reason().is_empty()
                disabled=move || !reason().is_empty() on:change=move |ev| set.run(event_target_checked(&ev)) />
            <span>{label}<small>{reason}</small></span>
        </label>
    }
}

#[component]
pub(super) fn Select(
    label: &'static str,
    choices: &'static [&'static str],
    value: Signal<usize>,
    set: Callback<usize>,
) -> impl IntoView {
    view! {
        <label class="attack-field">
            {label}
            <select on:change=move |ev| {
                if let Ok(index) = event_target_value(&ev).parse() {
                    set.run(index);
                }
            }>
                {choices.iter().enumerate().map(|(index, label)| view! {
                    <option value=index prop:selected=move || value.get() == index>{*label}</option>
                }).collect_view()}
            </select>
        </label>
    }
}

macro_rules! number {
    ($state:expr, $label:literal, $($field:ident).+ $(, $min:expr, $max:expr)?) => {
        view! { <Number label=$label value=read($state, |data| data.$($field).+)
            set=write($state, |data, value| data.$($field).+ = value) $(min=$min max=$max)? /> }
    };
}

macro_rules! text_field {
    ($state:expr, $label:literal, $($field:ident).+ $(, $prop:ident=$value:expr)*) => {
        view! { <Text label=$label value=read($state, |data| data.$($field).+.clone())
            set=write($state, |data, value| data.$($field).+ = value) $($prop=$value)* /> }
    };
}

macro_rules! check {
    ($state:expr, $label:literal, $($field:ident).+ $(, $reason:expr)?) => {
        view! { <Check label=$label value=read($state, |data| data.$($field).+)
            set=write($state, |data, value| data.$($field).+ = value) $(unavailable=$reason)? /> }
    };
}

macro_rules! select {
    ($state:expr, $label:literal, $type:ident, $get:expr, $set:expr) => {{
        const LABELS: &[&str] = &{
            let mut labels = [""; $type::ALL.len()];
            let mut index = 0;
            while index < labels.len() {
                labels[index] = $type::ALL[index].label();
                index += 1;
            }
            labels
        };
        view! { <Select label=$label choices=LABELS
        value=read($state, |data| ($get)(data) as usize)
        set=write($state, |data, index| {
            if let Some(value) = $type::ALL.get(index) {
                ($set)(data, *value);
            }
        }) /> }
    }};
}

pub(super) use {check, number, select, text_field};
