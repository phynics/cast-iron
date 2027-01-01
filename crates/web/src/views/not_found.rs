use crate::route::Route;
use crate::ui_language::label;
use leptos::prelude::*;

/// An address that no page owns. The address itself is not printed: it may carry text that
/// means nothing to the reader.
#[component]
pub fn NotFound() -> impl IntoView {
    view! {
        <h1>{label("Page not found", "Seite nicht gefunden")}</h1>
        <p class="error" role="alert">{label("There is nothing at this address. The link may be old or mistyped.", "Unter dieser Adresse gibt es keine Seite. Der Link ist möglicherweise veraltet oder enthält einen Tippfehler.")}</p>
        <p>
            <a href=Route::search("").href()>{label("Search the rules", "Regeln durchsuchen")}</a>{label(" or ", " oder ")}
            <a href=Route::Home.href()>{label("go to Home", "zur Startseite")}</a>"."
        </p>
    }
}
