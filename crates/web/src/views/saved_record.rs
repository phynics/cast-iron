//! What the tools share to keep a record of the reader's own: read it, replace it only when no
//! other tab has changed it, and never overwrite one that cannot be read.

use leptos::prelude::*;
use serde::Serialize;

use crate::store;

#[derive(Clone)]
pub enum Failure {
    Validation(String),
    Read(String),
    Retryable(String),
    Corrupt { message: String, raw: String },
}

/// Reads the stored text. `what` names the record in a failure: `worksheet`.
pub async fn read(key: &str, what: &str) -> Result<Option<String>, Failure> {
    store::get_meta::<String>(key)
        .await
        .map_err(|error| Failure::Read(format!("Could not read the saved {what}. {error}")))
}

/// Writes the record if the stored text is still `expected`, and gives the text it wrote. `None`
/// says that another tab has changed the record, and that nothing was written.
pub async fn commit<T: Serialize>(
    key: &str,
    what: &str,
    expected: Option<&str>,
    record: &T,
) -> Result<Option<String>, Failure> {
    let raw = serde_json::to_string(record)
        .map_err(|error| Failure::Validation(format!("Could not encode the {what}. {error}")))?;
    let matches = store::compare_meta(key, expected, &raw)
        .await
        .map_err(|error| Failure::Retryable(format!("Could not save the {what}. {error}")))?;
    Ok(matches.then_some(raw))
}

/// The page for a record that cannot be read: what happened, the way out, and the stored text.
pub fn recovery(
    title: &'static str,
    help: &'static str,
    actions: AnyView,
    message: &str,
    raw: &str,
) -> AnyView {
    view! {
        <section class="recovery-main">
            <h2>{title}</h2>
            <p>{help}</p>
            {actions}
            {crate::views::util::recovery_details(format!("{message}\n{raw}"))}
        </section>
    }
    .into_any()
}
