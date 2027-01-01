//! Interface language is a device preference, available before the library opens.

use leptos::prelude::*;

const KEY: &str = "cast-iron-ui-language";

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum UiLanguage {
    #[default]
    English,
    German,
}

impl UiLanguage {
    pub fn text<'a>(self, english: &'a str, german: &'a str) -> &'a str {
        match self {
            Self::English => english,
            Self::German if german.is_empty() => english,
            Self::German => german,
        }
    }

    pub fn code(self) -> &'static str {
        self.text("en", "de")
    }

    fn from_code(code: Option<&str>) -> Self {
        match code {
            Some("de") => Self::German,
            _ => Self::English,
        }
    }
}

fn storage() -> Option<web_sys::Storage> {
    web_sys::window()?.local_storage().ok().flatten()
}

fn saved() -> UiLanguage {
    let code = storage().and_then(|storage| storage.get_item(KEY).ok().flatten());
    UiLanguage::from_code(code.as_deref())
}

#[derive(Clone, Copy)]
struct Preference(RwSignal<UiLanguage>);

pub(crate) fn provide_ui_language() {
    let preference = RwSignal::new(saved());
    provide_context(Preference(preference));
    let apply = move |language: UiLanguage| {
        if let Some(root) = document().document_element() {
            let _ = root.set_attribute("lang", language.code());
        }
    };
    apply(preference.get_untracked());
    crate::views::util::effect(move || apply(preference.get()));
    let storage_handle = window_event_listener_untyped("storage", move |_| {
        let language = saved();
        if preference.get_untracked() != language {
            preference.set(language);
        }
    });
    on_cleanup(move || storage_handle.remove());
}

pub fn use_ui_language() -> ReadSignal<UiLanguage> {
    expect_context::<Preference>().0.read_only()
}

/// Reactive text for view children and attributes. Keeping both versions at the call site makes
/// the English default explicit and lets each sentence be translated as a whole.
pub(crate) fn label(
    english: &'static str,
    german: &'static str,
) -> impl Fn() -> &'static str + Clone + Send + Sync + use<> {
    let language = use_ui_language();
    move || language.get().text(english, german)
}

/// For shared rows that accept a text signal.
pub(crate) fn words(english: &'static str, german: &'static str) -> Signal<String> {
    let text = label(english, german);
    Signal::derive(move || text().to_owned())
}

#[component]
pub(crate) fn LanguageChoice() -> impl IntoView {
    let preference = expect_context::<Preference>().0;
    view! {
        <label class="tool-row tool-entry ui-language-choice">
            <span class="tool-row-name">{label("Interface language", "Sprache der Oberfläche")}</span>
            <select id="ui-language" prop:value=move || preference.get().code()
                on:change=move |event| {
                    let value = event_target::<web_sys::HtmlSelectElement>(&event).value();
                    let language = UiLanguage::from_code(Some(&value));
                    preference.set(language);
                    if let Some(storage) = storage() {
                        let _ = storage.set_item(KEY, language.code());
                    }
                }>
                <option value="en" lang="en">"English"</option>
                <option value="de" lang="de">"Deutsch"</option>
            </select>
        </label>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unknown_or_missing_choices_and_missing_translations_fall_back_to_english() {
        assert_eq!(UiLanguage::from_code(None), UiLanguage::English);
        assert_eq!(UiLanguage::from_code(Some("fr")), UiLanguage::English);
        assert_eq!(UiLanguage::from_code(Some("en")), UiLanguage::English);
        let german = UiLanguage::from_code(Some("de"));
        assert_eq!(german, UiLanguage::German);
        assert_eq!(german.text("Settings", "Einstellungen"), "Einstellungen");
        assert_eq!(german.text("Settings", ""), "Settings");
        assert_eq!(
            UiLanguage::default().text("Settings", "Einstellungen"),
            "Settings"
        );
    }
}
