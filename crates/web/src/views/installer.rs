//! The library installer: a reusable panel and the first-run screen around it.

use crate::app::{Boot, boot_check, use_app};
use crate::fmt;
use crate::focus_guard::focus_main;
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

/// Why the installer is on screen when a library was expected.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstallNotice {
    pub text: &'static str,
    /// The technical text, for a bug report.
    pub detail: Option<String>,
}

/// The masthead, heading and footer that the screens before the first library share.
#[component]
fn InstallerFrame(heading: &'static str, children: Children) -> impl IntoView {
    view! {
        <div class="app app-install">
            <header class="app-header">
                <span class="brand">
                    <span class="brand-mark" aria-hidden="true"></span>
                    <span class="sr-only">"Cast Iron"</span>
                </span>
            </header>
            <main id="main" tabindex="-1" class="install-main">
                <h1>{heading}</h1>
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

/// The first-run screen. An address or a browser that cannot finish an install gets the reason
/// and no word of a download (#1048, #1187).
#[component]
pub fn InstallerScreen(
    notice: Option<InstallNotice>,
    #[prop(optional)] review: Option<RwSignal<bool>>,
) -> impl IntoView {
    let app = use_app();
    let idle = RwSignal::new(notice.is_none());
    let current = crate::route::use_route();
    // A new link or Back to rule can leave setup only before Download. Recheck storage
    // because another tab could have started, interrupted or finished an installation.
    let revisit = move |route| {
        spawn_local(async move {
            let boot = boot_check().await;
            if idle.try_get_untracked() == Some(true) && current.get_untracked() == route {
                // Claim the transition before the old screen unmounts. Its manifest check
                // or a second click may still be in flight.
                idle.set(false);
                if let Some(review) = review
                    && matches!(boot, Boot::Visitor)
                {
                    review.set(false);
                } else {
                    app.boot.set(boot);
                }
            }
        });
    };
    let initial = current.get_untracked();
    super::util::effect(move || {
        if idle.get() {
            let route = current.get();
            if route != initial && super::visitor::destination(&route).is_some() {
                revisit(route);
            }
        }
    });
    let back = move || {
        (review.is_some() && idle.get()).then(|| view! {
            <button type="button" class="text-btn" on:click=move |_| revisit(current.get_untracked())>
                "Back to rule"
            </button>
        })
    };
    if let Some(reason) = plan::install_blocker(js::browser_features()) {
        return view! {
            <InstallerFrame heading="Cast Iron can't be installed here">
                <p class="error" role="alert" data-testid="install-blocked">{reason}</p>
                {back}
            </InstallerFrame>
        }
        .into_any();
    }
    view! {
        <InstallerFrame heading="Install the rules library">
            <p class="lede">
                "Cast Iron is an offline reference for the Pathfinder First Edition rules. "
                "Download the library once to use it offline. Keep this page open until setup finishes."
            </p>
            {notice.map(|notice| view! {
                <p class="notice" role="status">{notice.text}</p>
                {notice.detail.map(recovery_details)}
            })}
            <InstallPanel idle visiting=review.is_some() />
            {back}
        </InstallerFrame>
    }
    .into_any()
}

/// The first-run screen of a second tab while the first one downloads. It offers no download of
/// its own and goes on by itself when the other tab is done or gone.
#[component]
pub fn OtherTabScreen() -> impl IntoView {
    use_app().from_installer.set_value(true);
    use_app().follow_other_tab();
    view! {
        <InstallerFrame heading="Download in progress">
            <p class="notice" role="status" data-testid="install-other-tab">
                "Another tab is downloading the library. Keep that tab open. This page continues on its own when the download ends."
            </p>
        </InstallerFrame>
    }
}

const IOS_GUIDANCE: &str = "In Safari, use Share, then Add to Home Screen, and open Cast Iron from your Home Screen before downloading. The Home Screen app may need its own library download, and stars saved in Safari may not carry over.";

/// Fetches the manifest, offers the download, runs it, and reports progress.
#[component]
fn InstallPanel(idle: RwSignal<bool>, visiting: bool) -> impl IntoView {
    let app = use_app();
    let phase = RwSignal::new(Phase::Checking);
    let progress = RwSignal::new(Progress::default());
    let manifest = RwSignal::new(None::<ContentManifest>);
    // What an interrupted first download left behind.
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
                    if phase.try_get_untracked() != Some(Phase::Checking) {
                        return;
                    }
                    // A visitor may have been reading while another tab started or finished.
                    // Let startup distinguish a held lock from an interrupted install before
                    // offering Download. The recovery screen below must not boot itself again.
                    if visiting && idle.try_get_untracked() == Some(true) {
                        let boot = boot_check().await;
                        if idle.try_get_untracked() != Some(true) {
                            return;
                        }
                        if !matches!(boot, Boot::Visitor) {
                            idle.set(false);
                            app.boot.set(boot);
                            request_animation_frame(focus_main);
                            return;
                        }
                    } else if matches!(store::pending_install().await, Ok(Some(_))) {
                        // A damaged installed library also has files, but no pending marker.
                        let _ = idle.try_set(false);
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
    load_manifest();

    let start = move || {
        if let Some(status) = status_ref.get_untracked() {
            let _ = status.focus();
        }
        let Some(found) = manifest.get_untracked() else {
            load_manifest();
            return;
        };
        idle.set(false);
        app.from_installer.set_value(true);
        crate::updates::start_download(app, phase, progress, found);
    };

    let status = move || match phase.get() {
        Phase::Checking | Phase::Offer | Phase::Failed(_) => String::new(),
        Phase::Done => Phase::Done.label().to_string(),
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
        Phase::Done => Phase::Done.label().to_string(),
        Phase::Checking | Phase::Offer | Phase::Failed(_) => String::new(),
        other => other.label().to_string(),
    });

    view! {
        <section class="install-panel" aria-label="Library installer">
            {move || manifest.get().map(|m| view! {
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
                Phase::Offer => {
                        let kept = kept.get();
                        let resume = kept.files_done > 0;
                        // In Safari on iPhone the advice decides where to download, so it comes
                        // first. Elsewhere it is an aside, and an installed app is past it.
                        let before = !device.standalone() && device.ios_safari();
                        let aside = !device.standalone() && !device.ios_safari();
                        view! {
                            {resume.then(|| view! {
                                <p data-testid="install-kept">{format!(
                                    "{} of {} files ({}) are already on this device.",
                                    kept.files_done,
                                    kept.files_total,
                                    fmt::bytes(kept.bytes_done)
                                )}</p>
                            })}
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
                        <button class="btn btn-primary" type="button" on:click=move |_| {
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
}
