//! The library installer: a reusable panel and the first-run screen around it.

use crate::app::use_app;
use crate::fmt;
use crate::install::{
    self,
    plan::{self, FailureKind, Phase, Progress},
};
use crate::js;
use crate::pwa::use_install;
use crate::store;
use crate::views::icons;
use crate::views::util::recovery_details;
use cast_iron_schema::ContentManifest;
use leptos::prelude::*;
use leptos::task::spawn_local;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InstallMode {
    /// No usable library yet.
    Fresh,
    /// A library is active and a newer one is available.
    Update,
}

/// Why the installer is on screen when a library was expected.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstallNotice {
    pub text: &'static str,
    /// The technical text, for a bug report.
    pub detail: Option<String>,
}

/// The masthead, heading and footer that the screens before the first library share.
#[component]
fn InstallerFrame(children: Children) -> impl IntoView {
    view! {
        <div class="app app-install">
            <header class="app-header">
                <span class="brand">
                    <span class="brand-mark" aria-hidden="true"></span>
                    <span class="sr-only">"Cast Iron"</span>
                </span>
            </header>
            <main id="main" tabindex="-1" class="install-main">
                <h1>"Install the rules library"</h1>
                <p class="lede">
                    "Cast Iron is an offline reference for the Pathfinder First Edition rules. "
                    "It needs to download its library once. After that it works without a connection."
                </p>
                {children()}
            </main>
            <footer class="app-footer">
                <p>
                    "Cast Iron is an unofficial fan project. It is not published, endorsed, or approved by Paizo Inc."
                </p>
            </footer>
        </div>
    }
}

/// The first-run screen.
#[component]
pub fn InstallerScreen(notice: Option<InstallNotice>) -> impl IntoView {
    view! {
        <InstallerFrame>
            {notice.map(|notice| view! {
                <p class="notice" role="status">{notice.text}</p>
                {notice.detail.map(recovery_details)}
            })}
            <InstallPanel mode=InstallMode::Fresh />
        </InstallerFrame>
    }
}

/// The first-run screen of a second tab while the first one downloads. It offers no download of
/// its own and goes on by itself when the other tab is done or gone.
#[component]
pub fn OtherTabScreen() -> impl IntoView {
    use_app().follow_other_tab();
    view! {
        <InstallerFrame>
            <p class="notice" role="status" data-testid="install-other-tab">
                "Another tab is downloading the library. Keep that tab open. This page continues on its own when the download ends."
            </p>
        </InstallerFrame>
    }
}

const IOS_GUIDANCE: &str = "In Safari, use Share, then Add to Home Screen, and open Cast Iron from your Home Screen before downloading. The Home Screen app may need its own library download, and stars saved in Safari may not carry over.";

/// Fetches the manifest (unless given one), offers the download, runs it, and reports progress.
#[component]
pub fn InstallPanel(
    mode: InstallMode,
    #[prop(optional)] manifest: Option<ContentManifest>,
) -> impl IntoView {
    // A first install that this address or browser cannot finish is not offered (#1048). An
    // update stays as it is: its library was installed here.
    if mode == InstallMode::Fresh
        && let Some(reason) = plan::install_blocker(js::browser_features())
    {
        return view! {
            <section class="install-panel" aria-label="Library installer">
                <p class="error" role="alert" data-testid="install-blocked">{reason}</p>
            </section>
        }
        .into_any();
    }
    let app = use_app();
    let updates = (mode == InstallMode::Update).then(crate::updates::use_updates);
    let (phase, progress) = match updates {
        Some(ctx) => (ctx.phase, ctx.progress),
        None => (
            RwSignal::new(Phase::Checking),
            RwSignal::new(Progress::default()),
        ),
    };
    // `aria-disabled`, so that a check that starts by itself does not take the focus (#983).
    let disabled = move || updates.is_some_and(|ctx| ctx.checking.get() || !app.online.get());
    let primary = move || updates.is_none() || app.shell_update.get().is_none();
    let manifest = RwSignal::new(manifest);
    // What an interrupted first download left behind. An update shows its own in Settings.
    let kept = RwSignal::new(Progress::default());
    let device = use_install();
    // Pressing Download or Retry unmounts the button that had focus, so the status line (always
    // mounted) takes it, and so does the error on a failure (#12).
    let status_ref = NodeRef::<leptos::html::Div>::new();
    let error_ref = NodeRef::<leptos::html::P>::new();
    Effect::new(move |_| {
        if let Some(error) = error_ref.get() {
            let _ = error.focus();
        }
    });

    let load_manifest = move || {
        phase.set(Phase::Checking);
        spawn_local(async move {
            match install::fetch_manifest().await {
                Ok(found) => {
                    // Only an interrupted download leaves a marker. An installed library that is
                    // damaged has its files by name too, and is downloaded again, not resumed.
                    if mode == InstallMode::Fresh
                        && matches!(store::pending_install().await, Ok(Some(_)))
                    {
                        let _ = kept.try_set(install::kept_progress(&found).await);
                    }
                    let _ = manifest.try_set(Some(found));
                    let _ = phase.try_set(Phase::Offer);
                }
                Err(failure) => {
                    let _ = phase.try_set(Phase::Failed(failure));
                }
            }
        });
    };
    if manifest.get_untracked().is_none() {
        load_manifest();
    }

    let start = move || {
        if untrack(disabled) {
            return;
        }
        if let Some(status) = status_ref.get_untracked() {
            let _ = status.focus();
        }
        let Some(found) = manifest.get_untracked() else {
            load_manifest();
            return;
        };
        crate::updates::start_download(app, phase, progress, found);
    };

    let status = move || match phase.get() {
        Phase::Checking | Phase::Offer | Phase::Failed(_) => String::new(),
        Phase::Done => "The library is installed and ready for offline use.".to_string(),
        other => format!("{}: {}", other.label(), progress.get().summary()),
    };

    // What a screen reader announces: the phase, and the percentage only in tens, so a download
    // of many files says about ten things, not one per progress tick (#12). The memo drops a
    // value equal to the last one.
    let announce = Memo::new(move |_| match phase.get() {
        Phase::Downloading => match progress.get().percent() / 10 * 10 {
            0 => Phase::Downloading.label().to_string(),
            // The last bytes still have to verify, so 100% waits for the next phase.
            tens => format!("{}: {}%", Phase::Downloading.label(), tens.min(90)),
        },
        Phase::Done => "The library is installed and ready for offline use.".to_string(),
        Phase::Checking | Phase::Offer | Phase::Failed(_) => String::new(),
        other => other.label().to_string(),
    });

    view! {
        <section class="install-panel" aria-label="Library installer">
            // The facts belong to the first install. In Settings the update row already names the
            // version and the size, so the update form says neither again (#584).
            {move || (mode == InstallMode::Fresh).then(|| manifest.get()).flatten().map(|m| view! {
                <dl class="facts">
                    <div><dt>"Library version"</dt><dd data-testid="install-version">{
                        fmt::corpus_label(m.corpus_tag.as_deref(), &m.content_version)
                    }</dd></div>
                    {m.corpus_date.as_deref().and_then(fmt::day_month_year).map(|date| view! {
                        <div><dt>"Released"</dt><dd>{date}</dd></div>
                    })}
                    <div><dt>"Download size"</dt><dd data-testid="download-size">{fmt::bytes(m.total_bytes)}</dd></div>
                    <div><dt>"Entries"</dt><dd>{fmt::count(m.entry_count)}</dd></div>
                </dl>
            })}
            {move || match phase.get() {
                Phase::Checking => view! { <p class="status" role="status">"Checking the library…"</p> }.into_any(),
                Phase::Offer => match mode {
                    InstallMode::Fresh => {
                        let kept = kept.get();
                        let resume = kept.files_done > 0;
                        // In Safari on iPhone the advice decides where to download, so it comes
                        // first. Elsewhere it is an aside, and an installed app is past it.
                        let before = !device.standalone() && device.ios_safari();
                        let aside = !device.standalone() && !device.ios_safari();
                        view! {
                            {if resume {
                                view! {
                                    <p data-testid="install-kept">{format!(
                                        "{} of {} files ({}) are already on this device.",
                                        kept.files_done,
                                        kept.files_total,
                                        fmt::bytes(kept.bytes_done)
                                    )}</p>
                                }.into_any()
                            } else {
                                view! {
                                    <p>"Download the library once. After that, you can use it offline."</p>
                                }.into_any()
                            }}
                            {before.then(|| view! {
                                <p class="install-guidance"><strong>"On iPhone?"</strong>" "{IOS_GUIDANCE}</p>
                            })}
                            <button class="btn btn-primary" type="button" on:click=move |_| start()>
                                {if resume { "Resume" } else { "Download" }}
                            </button>
                            {aside.then(|| view! {
                                <details class="recovery-details install-ios-note">
                                    <summary>
                                        {icons::chevron_right("disclosure-chevron")}
                                        <span>"On iPhone?"</span>
                                    </summary>
                                    <p class="install-guidance">{IOS_GUIDANCE}</p>
                                </details>
                            })}
                        }.into_any()
                    }
                    // Settings keeps the guidance visible when the button becomes progress.
                    InstallMode::Update => view! {
                        <button class="btn" class:btn-primary=primary aria-disabled=move || disabled().then_some("true") type="button" on:click=move |_| start()>"Download library update"</button>
                    }.into_any(),
                },
                Phase::Failed(failure) => {
                    let listed = manifest.with(Option::is_some);
                    let label = if failure.kind == FailureKind::Schema || !listed {
                        "Check again"
                    } else {
                        "Retry"
                    };
                    let keeps = listed && failure.keeps_files();
                    let detail = failure.detail;
                    view! {
                        <p class="error" role="alert" tabindex="-1" node_ref=error_ref>{failure.message}</p>
                        {keeps.then(|| view! {
                            <p>"Files that were verified are kept, so a retry continues where it stopped."</p>
                        })}
                        <button class="btn" class:btn-primary=primary aria-disabled=move || disabled().then_some("true") type="button" on:click=move |_| {
                            if untrack(disabled) {
                                return;
                            }
                            if matches!(phase.get_untracked(), Phase::Failed(ref f) if f.kind == FailureKind::Schema) {
                                manifest.set(None);
                            }
                            start();
                        }>{label}</button>
                        {(!detail.is_empty()).then(|| recovery_details(detail))}
                    }.into_any()
                }
                Phase::Done => ().into_any(),
                _ => view! {
                    <progress
                        max="100"
                        prop:value=move || progress.get().percent() as f64
                        aria-label="Download progress"
                    ></progress>
                }.into_any(),
            }}
            // The detailed line changes on every progress tick, so it is not a live region; the
            // announcement is the visually hidden line after it.
            <div class="status" tabindex="-1" data-testid="install-status" node_ref=status_ref>{status}</div>
            <div class="sr-only" role="status" aria-live="polite" data-testid="install-announce">{announce}</div>
        </section>
    }
    .into_any()
}
