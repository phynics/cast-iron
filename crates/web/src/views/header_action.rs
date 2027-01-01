//! The one quiet action in the Reader header, and the dialog that Install can open.
//!
//! The header shows at most one action. An update takes priority over Install, because it is the
//! one the reader can act on right away. The action opens Settings → Updates; it never applies
//! an update by itself.

use crate::app::use_app;
use crate::pwa::{InstallCtx, restore_focus, use_install};
use crate::ui_language::{UiLanguage, label, use_ui_language};
use crate::updates::use_updates;
use crate::views::icons;
use crate::views::settings::open_updates;
use leptos::prelude::*;
use wasm_bindgen::JsCast;

/// What the header action does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HeaderActionKind {
    Install,
    UpdatingLibrary,
    /// A library update that the reader started has finished.
    LibraryUpdated,
    /// An update is waiting. `app` and `library` say which; at least one of them is true.
    /// `paused` means the library update was started and stopped; it needs `library`.
    Update {
        app: bool,
        library: bool,
        paused: bool,
    },
}

impl HeaderActionKind {
    /// Visible status where space permits. The accessible name always stays on the button.
    fn label(self, language: UiLanguage) -> &'static str {
        match self {
            Self::Install => language.text("Install", "Installieren"),
            Self::UpdatingLibrary => language.text("Updating", "Update läuft"),
            Self::LibraryUpdated => language.text("Updated", "Aktualisiert"),
            Self::Update {
                app: false,
                paused: true,
                ..
            } => language.text("Update paused", "Update pausiert"),
            Self::Update { .. } => language.text("Update ready", "Update verfügbar"),
        }
    }

    /// The accessible name, which says more than the label. It names what is waiting and where
    /// the action goes.
    fn aria_label(self, language: UiLanguage) -> &'static str {
        match self {
            Self::Install => language.text(
                "Install Cast Iron as an app",
                "Cast Iron als App installieren",
            ),
            Self::UpdatingLibrary => language.text(
                "Updating library. Open Settings",
                "Bibliothek wird aktualisiert. Einstellungen öffnen",
            ),
            Self::LibraryUpdated => language.text(
                "Library updated. Open Settings",
                "Bibliothek aktualisiert. Einstellungen öffnen",
            ),
            Self::Update {
                app: true,
                library: false,
                ..
            } => language.text(
                "App update ready. Open Settings",
                "App-Update verfügbar. Einstellungen öffnen",
            ),
            Self::Update {
                app: false,
                library: true,
                paused: true,
            } => language.text(
                "Library update paused. Open Settings",
                "Bibliotheksupdate pausiert. Einstellungen öffnen",
            ),
            Self::Update {
                app: false,
                library: true,
                paused: false,
            } => language.text(
                "Library update ready. Open Settings",
                "Bibliotheksupdate verfügbar. Einstellungen öffnen",
            ),
            Self::Update { .. } => language.text(
                "Updates available. Open Settings",
                "Updates verfügbar. Einstellungen öffnen",
            ),
        }
    }

    /// Announced once when the action appears. The button is not a live region.
    fn status(self, language: UiLanguage) -> Option<&'static str> {
        match self {
            Self::Install => None,
            Self::UpdatingLibrary => {
                Some(language.text("Updating library.", "Bibliothek wird aktualisiert."))
            }
            Self::LibraryUpdated => {
                Some(language.text("Library updated.", "Bibliothek aktualisiert."))
            }
            Self::Update {
                app: true,
                library: false,
                ..
            } => Some(language.text("App update ready.", "App-Update verfügbar.")),
            Self::Update {
                app: false,
                library: true,
                paused: true,
            } => Some(language.text("Library update paused.", "Bibliotheksupdate pausiert.")),
            Self::Update {
                app: false,
                library: true,
                paused: false,
            } => Some(language.text("Library update ready.", "Bibliotheksupdate verfügbar.")),
            Self::Update { .. } => Some(language.text("Updates ready.", "Updates verfügbar.")),
        }
    }

    fn activate(self, install: InstallCtx, opener: Option<web_sys::HtmlElement>) {
        match self {
            Self::Install => install.request(opener),
            // The header never applies an update by surprise: it opens the controls that do.
            Self::Update { .. } | Self::UpdatingLibrary | Self::LibraryUpdated => open_updates(),
        }
    }
}

/// The action that applies right now, if any. An update outranks Install: it is the one the
/// reader can apply now, and the header has room for only one button. An update that just finished
/// comes between them.
fn choose_action(
    app_update: bool,
    library_update: bool,
    library_paused: bool,
    library_updated: bool,
    install_should_show: bool,
) -> Option<HeaderActionKind> {
    if app_update || library_update {
        Some(HeaderActionKind::Update {
            app: app_update,
            library: library_update,
            paused: library_update && library_paused,
        })
    } else if library_updated {
        Some(HeaderActionKind::LibraryUpdated)
    } else {
        install_should_show.then_some(HeaderActionKind::Install)
    }
}

#[component]
pub fn HeaderAction() -> impl IntoView {
    let app = use_app();
    let install = use_install();
    let updates = use_updates();
    let language = use_ui_language();
    let current = Memo::new(move |_| {
        let ready = app.shell_update.with(Option::is_some);
        if !ready && updates.phase.with(crate::install::plan::Phase::is_busy) {
            return Some(HeaderActionKind::UpdatingLibrary);
        }
        let (available, paused) = updates.library_update.with(|offer| {
            (
                offer.is_some(),
                offer.as_ref().is_some_and(|update| update.paused.is_some()),
            )
        });
        choose_action(
            ready,
            available,
            paused,
            updates.updated.get(),
            install.show_in_header(),
        )
    });
    view! {
        // Announced once, when the update becomes ready. The button is not a live region, so it
        // cannot re-announce itself.
        <span class="sr-only" role="status">
            {move || current.get().and_then(|kind| kind.status(language.get())).unwrap_or_default()}
        </span>
        {move || current.get().map(|kind| view! { <ActionButton kind /> })}
    }
}

#[component]
fn ActionButton(kind: HeaderActionKind) -> impl IntoView {
    let install = use_install();
    let language = use_ui_language();
    let update = kind != HeaderActionKind::Install;
    view! {
        <button
            class="header-action-btn"
            class:header-update=update
            type="button"
            aria-label=move || kind.aria_label(language.get())
            on:click=move |event| {
                let opener = event
                    .current_target()
                    .and_then(|target| target.dyn_into::<web_sys::HtmlElement>().ok());
                kind.activate(install, opener);
            }
        >
            {if kind == HeaderActionKind::LibraryUpdated {
                icons::check().into_any()
            } else {
                icons::header_action(update).into_any()
            }}
            <span class="header-action-label">{move || kind.label(language.get())}</span>
        </button>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn update(app: bool, library: bool) -> HeaderActionKind {
        HeaderActionKind::Update {
            app,
            library,
            paused: false,
        }
    }

    fn paused(app: bool) -> HeaderActionKind {
        HeaderActionKind::Update {
            app,
            library: true,
            paused: true,
        }
    }

    #[test]
    fn update_outranks_install_in_the_one_header_slot() {
        assert_eq!(choose_action(false, false, false, false, false), None);
        assert_eq!(
            choose_action(false, false, false, false, true),
            Some(HeaderActionKind::Install)
        );
        assert_eq!(
            choose_action(true, false, false, false, false),
            Some(update(true, false))
        );
        assert_eq!(
            choose_action(true, false, false, false, true),
            Some(update(true, false))
        );
        assert_eq!(
            choose_action(false, true, false, false, true),
            Some(update(false, true)),
            "a library update shows even when Install would"
        );
        assert_eq!(
            choose_action(false, true, false, false, false),
            Some(update(false, true))
        );
    }

    #[test]
    fn a_finished_update_shows_until_something_waits() {
        let done = HeaderActionKind::LibraryUpdated;
        assert_eq!(choose_action(false, false, false, true, true), Some(done));
        assert_eq!(
            choose_action(true, false, false, true, true),
            Some(update(true, false))
        );
        assert_eq!(done.label(UiLanguage::English), "Updated");
        assert_eq!(
            done.aria_label(UiLanguage::English),
            "Library updated. Open Settings"
        );
        assert_eq!(done.status(UiLanguage::English), Some("Library updated."));
    }

    #[test]
    fn the_accessible_name_says_what_is_waiting_and_where_it_goes() {
        assert_eq!(
            update(true, false).aria_label(UiLanguage::English),
            "App update ready. Open Settings"
        );
        assert_eq!(
            update(false, true).aria_label(UiLanguage::English),
            "Library update ready. Open Settings"
        );
        assert_eq!(
            update(true, true).aria_label(UiLanguage::English),
            "Updates available. Open Settings"
        );
        assert_eq!(
            update(true, true).label(UiLanguage::English),
            "Update ready"
        );
        // A paused library update says so, in the label and the name, and Install still yields.
        assert_eq!(paused(false).label(UiLanguage::English), "Update paused");
        assert_eq!(
            paused(false).aria_label(UiLanguage::English),
            "Library update paused. Open Settings"
        );
        assert_eq!(
            paused(false).status(UiLanguage::English),
            Some("Library update paused.")
        );
        assert_eq!(paused(true).label(UiLanguage::English), "Update ready");
        assert_eq!(
            choose_action(false, true, true, false, true),
            Some(paused(false))
        );
        assert_eq!(HeaderActionKind::Install.status(UiLanguage::English), None);
        assert_eq!(
            update(false, true).status(UiLanguage::English),
            Some("Library update ready.")
        );
        assert_eq!(
            update(true, true).status(UiLanguage::English),
            Some("Updates ready.")
        );
    }
}

/// How to add the app to the Home Screen, for browsers that have no install prompt.
/// Opened by [`InstallCtx::request`]. Esc and Done close it, and focus returns to the control
/// that opened it.
#[component]
pub fn InstallGuide() -> impl IntoView {
    let install = use_install();
    let dialog = NodeRef::<leptos::html::Dialog>::new();
    let _ = super::dialog_entries::phone_panel(
        install.guide_open,
        super::dialog_entries::INSTALL_GUIDE,
    );

    crate::views::util::effect(move || {
        let wanted = install.guide_open.get();
        let Some(dialog) = dialog.get() else {
            return;
        };
        if wanted && !dialog.open() {
            let _ = dialog.show_modal();
        } else if !wanted && dialog.open() {
            dialog.close();
        }
    });

    view! {
        <dialog
            node_ref=dialog
            class="install-sheet"
            aria-labelledby="install-sheet-title"
            // Esc and `close()` both end here.
            on:close=move |_| {
                install.guide_open.set(false);
                restore_focus(install.take_opener());
            }
        >
            <h2 id="install-sheet-title">{label("Add Cast Iron to your Home Screen", "Cast Iron zum Home-Bildschirm hinzufügen")}</h2>
            <ol class="install-steps">
                <li>
                    {icons::install_share()}
                    <span>{label("Tap Share in Safari's toolbar.", "Tippe in der Safari-Symbolleiste auf „Teilen“.")}</span>
                </li>
                <li>
                    {icons::install_add_home()}
                    <span>{label("Choose Add to Home Screen.", "Wähle „Zum Home-Bildschirm“.")}</span>
                </li>
                <li>
                    {icons::check()}
                    <span>{label("Tap Add to finish.", "Tippe abschließend auf „Hinzufügen“.")}</span>
                </li>
            </ol>
            <button class="btn install-sheet-done" type="button"
                on:click=move |_| install.guide_open.set(false)>{label("Done", "Fertig")}</button>
        </dialog>
    }
}
