use leptos::prelude::*;

// Share one keyed renderer for the worksheet's lists. Each row is built once per ID,
// with its own reactive fields, so it can use IntoFresh without replacing a focused row.
#[component]
pub(super) fn KeyedRows(ids: Signal<Vec<u32>>, row: Callback<u32, AnyView>) -> impl IntoView {
    view! { <For each=move || ids.get() key=|id| *id children=move |id| row.run(id) /> }
}

/// The functions are pointers, so all fields of one type share one copy of the reactive code.
pub(super) fn read<T: Send + Sync + 'static, V: Send + Sync + 'static>(
    state: RwSignal<T>,
    get: fn(&T) -> V,
) -> Signal<V> {
    Signal::derive(move || state.with(get))
}

pub(super) fn write<T: Send + Sync + 'static, V: Send + Sync + 'static>(
    state: RwSignal<T>,
    set: fn(&mut T, V),
) -> Callback<V> {
    Callback::new(move |value| state.update(|data| set(data, value)))
}

/// `read` for one item of a list.
pub(super) fn read_for<T, V, I>(state: RwSignal<T>, item: I, get: fn(&T, I) -> V) -> Signal<V>
where
    T: Send + Sync + 'static,
    V: Send + Sync + 'static,
    I: Copy + Send + Sync + 'static,
{
    Signal::derive(move || state.with(|data| get(data, item)))
}

/// `write` for one item of a list.
pub(super) fn write_for<T, V, I>(state: RwSignal<T>, item: I, set: fn(&mut T, V, I)) -> Callback<V>
where
    T: Send + Sync + 'static,
    V: Send + Sync + 'static,
    I: Copy + Send + Sync + 'static,
{
    Callback::new(move |value| state.update(|data| set(data, value, item)))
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
            <input type="number" min=min max=max step="1" inputmode=(min >= 0).then_some("numeric")
                aria-describedby=described_by prop:value=move || value.get()
                on:input=move |ev| {
                    let text = event_target_value(&ev);
                    if let Ok(number) = text.parse::<i32>() {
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
    #[prop(optional)] error: Option<Signal<Option<&'static str>>>,
    /// The id of a hint that describes the field but does not make it invalid.
    #[prop(optional)]
    hint: Option<Signal<Option<&'static str>>>,
) -> impl IntoView {
    let error_id = move || error.and_then(|error| error.get());
    let description = move || error_id().or_else(|| hint.and_then(|hint| hint.get()));
    view! {
        <label class="attack-field">
            {label}
            <input type="text" maxlength="80" autocomplete="off" placeholder=placeholder
                required=required autofocus=autofocus
                aria-invalid=move || error_id().map(|_| "true") aria-describedby=description
                prop:value=move || value.get() on:input=move |ev| set.run(event_target_value(&ev)) />
        </label>
    }
}

#[component]
pub(super) fn Check(
    label: &'static str,
    value: Signal<bool>,
    set: Callback<bool>,
    #[prop(optional)] unavailable: Option<(&'static str, Signal<&'static str>)>,
) -> impl IntoView {
    let reason = move || unavailable.map_or("", |(_, reason)| reason.get());
    view! {
        <div>
            <label class="attack-check">
                <input type="checkbox" prop:checked=move || value.get() && reason().is_empty()
                    aria-describedby=move || unavailable.filter(|_| !reason().is_empty()).map(|(id, _)| id)
                    disabled=move || !reason().is_empty() on:change=move |ev| set.run(event_target_checked(&ev)) />
                <span>{label}</span>
            </label>
            {unavailable.map(|(id, _)| view! { <small class="attack-check-reason" id=id>{reason}</small> })}
        </div>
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
            <select prop:value=move || value.get().to_string() on:change=move |ev| {
                if let Ok(index) = event_target_value(&ev).parse() {
                    set.run(index);
                }
            }>
                {choices.iter().enumerate().map(|(index, label)| view! {
                    <option value=index>{*label}</option>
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
    ($state:expr, $label:literal, $($field:ident).+ $(, $id:literal, $reason:expr)?) => {
        view! { <Check label=$label value=read($state, |data| data.$($field).+)
            set=write($state, |data, value| data.$($field).+ = value) $(unavailable=($id, $reason))? /> }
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
