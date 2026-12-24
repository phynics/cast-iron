//! The spoken result of a tool.

use std::time::Duration;

use leptos::leptos_dom::helpers::{TimeoutHandle, set_timeout_with_handle};
use leptos::prelude::*;

use super::state::read;
use super::words;
use crate::views::fresh::IntoFresh;

/// How long the result must stand still before it is announced: a number is typed digit by digit.
const ANNOUNCE_DELAY: Duration = Duration::from_millis(900);

/// Says a new result, at every width. `ready` is false until the saved work is read.
pub(crate) fn announcer(
    id: &'static str,
    ready: Signal<bool>,
    headline: Memo<Option<String>>,
) -> AnyView {
    let spoken = RwSignal::new(String::new());
    let known = StoredValue::new(None::<Option<String>>);
    let timer = StoredValue::new_local(None::<TimeoutHandle>);
    let stop = move || {
        timer.try_update_value(|timer| {
            if let Some(timer) = timer.take() {
                timer.clear();
            }
        });
    };
    on_cleanup(stop);
    crate::views::util::effect(move || {
        let next = headline.get();
        let ready = ready.get();
        stop();
        // What the page opens with, saved work included, is no change.
        if !ready || known.with_value(Option::is_none) {
            known.set_value(ready.then_some(next));
            return;
        }
        let handle = set_timeout_with_handle(
            move || {
                if known.try_with_value(|known| known.as_ref() == Some(&next)) != Some(false) {
                    return;
                }
                spoken.try_set(next.clone().unwrap_or_default());
                known.try_set_value(Some(next));
            },
            ANNOUNCE_DELAY,
        );
        timer.set_value(handle.ok());
    });
    view! {
        <p class="sr-only" role="status" id=id>{words(read(spoken, String::clone))}</p>
    }
    .into_fresh()
}
