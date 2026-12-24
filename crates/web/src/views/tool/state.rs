//! Signals, memos and callbacks whose closures are boxed or function pointers. Leptos makes a copy
//! of its reactive code for every closure type; these share one for each type of value.

use leptos::prelude::*;

type Get<V> = Box<dyn Fn() -> V + Send + Sync>;

/// `Signal::derive`.
pub(crate) fn derive<V: Send + Sync + 'static>(
    get: impl Fn() -> V + Send + Sync + 'static,
) -> Signal<V> {
    fn boxed<V: Send + Sync + 'static>(get: Get<V>) -> Signal<V> {
        Signal::derive(get)
    }
    boxed(Box::new(get))
}

/// `Memo::new`.
pub(crate) fn memo<V: PartialEq + Send + Sync + 'static>(
    get: impl Fn() -> V + Send + Sync + 'static,
) -> Memo<V> {
    fn boxed<V: PartialEq + Send + Sync + 'static>(get: Get<V>) -> Memo<V> {
        Memo::new(move |_| get())
    }
    boxed(Box::new(get))
}

/// `Callback::new`.
pub(crate) fn on<V: 'static>(run: impl Fn(V) + Send + Sync + 'static) -> Callback<V> {
    fn boxed<V: 'static>(run: Box<dyn Fn(V) + Send + Sync>) -> Callback<V> {
        Callback::new(run)
    }
    boxed(Box::new(run))
}

/// One value of a state.
pub(crate) fn read<T: Send + Sync + 'static, V: Send + Sync + 'static>(
    state: RwSignal<T>,
    get: fn(&T) -> V,
) -> Signal<V> {
    Signal::derive(move || state.with(get))
}

/// The way back of `read`.
pub(crate) fn write<T: Send + Sync + 'static, V: Send + Sync + 'static>(
    state: RwSignal<T>,
    set: fn(&mut T, V),
) -> Callback<V> {
    Callback::new(move |value| state.update(|data| set(data, value)))
}

/// `read` for one item of a list.
pub(crate) fn read_for<T, V, I>(state: RwSignal<T>, item: I, get: fn(&T, I) -> V) -> Signal<V>
where
    T: Send + Sync + 'static,
    V: Send + Sync + 'static,
    I: Copy + Send + Sync + 'static,
{
    derive(move || state.with(|data| get(data, item)))
}

/// `write` for one item of a list.
pub(crate) fn write_for<T, V, I>(state: RwSignal<T>, item: I, set: fn(&mut T, V, I)) -> Callback<V>
where
    T: Send + Sync + 'static,
    V: Send + Sync + 'static,
    I: Copy + Send + Sync + 'static,
{
    on(move |value| state.update(|data| set(data, value, item)))
}

/// A view that follows what it reads.
pub(crate) fn live(view: impl Fn() -> AnyView + Send + 'static) -> AnyView {
    fn boxed(view: Box<dyn Fn() -> AnyView + Send>) -> AnyView {
        (move || view()).into_any()
    }
    boxed(Box::new(view))
}

/// `Callback::new` for a view.
pub(super) fn on_view(
    view: impl Fn(u32) -> AnyView + Send + Sync + 'static,
) -> Callback<u32, AnyView> {
    fn boxed(view: Box<dyn Fn(u32) -> AnyView + Send + Sync>) -> Callback<u32, AnyView> {
        Callback::new(view)
    }
    boxed(Box::new(view))
}
