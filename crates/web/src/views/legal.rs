//! Legal and attribution, and the coverage report. Both render the files of the active library.
//!
//! The Community Use notice and the Product Identity declaration are always open. The licence
//! texts start closed but stay in the page. The coverage report is large (thousands of upstream
//! paths), so its overview is a set of counts, and everything made for the maintainers sits in one
//! closed disclosure that builds its tables only when it opens.

use crate::fmt;
use crate::library::use_library;
use crate::page_index::Row;
use crate::route::{Route, Stop};
use crate::ui_language::label;
use crate::views::fresh::IntoFresh as _;
use crate::views::icons;
use crate::views::page_index::{Page, PageIndex};
use crate::views::settings::way_back;
use crate::views::util::{Shared, local_resource};
use cast_iron_schema::{
    CRATE_LICENSES_FILE, CoverageReport, EntryId, Exclusion, LegalNotices, PublicationLicense,
    Rejection, RelationCoverage,
};
use leptos::prelude::*;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

#[component]
pub fn Legal() -> impl IntoView {
    let library = use_library();
    let legal = local_resource({
        let library = library.clone();
        async move { library.legal().await }
    });
    let coverage = local_resource(async move { library.coverage().await });
    view! {
        <div class="wide legal-page">
        {way_back(Route::Settings, crate::ui_language::words("Settings", "Einstellungen"))}
        <h1>{label("Legal and attribution", "Rechtliches und Quellenangaben")}</h1>
        {move || legal.with(|state| match state {
            None => view! { <p class="status" role="status">{label("Loading…", "Wird geladen…")}</p> }.into_fresh(),
            Some(Err(error)) => super::util::unreadable(error.to_string()),
            Some(Ok(legal)) => legal_view(legal, true).into_fresh(),
        })}
        <section aria-labelledby="software">
            <h2 id="software" tabindex="-1">{label("App libraries", "App-Bibliotheken")}</h2>
            <p>{label("The app is built with open-source Rust libraries.", "Die App verwendet quelloffene Rust-Bibliotheken.")}</p>
            {lazy_details("crate-licenses", "License notices of the libraries".to_string(), || {
                view! { <CrateLicenses /> }.into_any()
            })}
        </section>
        <h2 id="coverage" tabindex="-1">"Coverage"</h2>
        {move || coverage.with(|state| match state {
            None => view! { <p class="status" role="status">{label("Loading…", "Wird geladen…")}</p> }.into_fresh(),
            Some(Err(error)) => super::util::unreadable(error.to_string()),
            Some(Ok(report)) => coverage_view(report).into_fresh(),
        })}
        {move || {
            let datasets = legal.with(|state| match state {
                None => None,
                Some(Ok(legal)) => Some(
                    legal
                        .datasets
                        .iter()
                        .map(|dataset| (dataset.id.clone(), dataset.commit.clone()))
                        .collect::<Vec<_>>(),
                ),
                Some(Err(_)) => Some(Vec::new()),
            });
            let report = coverage.with(|state| match state {
                None => None,
                Some(Ok(report)) => Some(Some(Shared::from_rc(report.clone()))),
                Some(Err(_)) => Some(None),
            });
            // Both files have settled, so the disclosure is built once and keeps its state.
            datasets.zip(report).and_then(|(datasets, report)| maintainer_details(datasets, report))
        }}
        <p>
            "Questions, corrections and licensing concerns: "
            <a href="https://github.com/phynics/cast-iron/issues">"GitHub Issues"</a>"."
        </p>
        </div>
    }
}

/// The notices file of the app shell. The worker has it, so it opens offline.
#[component]
fn CrateLicenses() -> impl IntoView {
    let text = local_resource(crate::content_cache::shell_text(CRATE_LICENSES_FILE));
    view! {
        {move || text.with(|state| match state {
            None => view! { <p class="status" role="status">{label("Loading…", "Wird geladen…")}</p> }.into_any(),
            Some(Ok(text)) => view! { <pre class="legal-text">{text.clone()}</pre> }.into_any(),
            Some(Err(error)) => view! {
                <p class="error" role="alert">"Could not open the license notices."</p>
                {crate::views::util::recovery_details(error.clone())}
            }.into_any(),
        })}
    }
}

/// Text with addresses, which may break after a slash and nowhere in a word.
fn breakable(text: &str) -> AnyView {
    text.split_inclusive('/')
        .map(|part| view! { {part.to_string()}<wbr /> })
        .collect_view()
        .into_any()
}

pub(super) fn visitor_notices(legal: Shared<LegalNotices>) -> impl IntoView {
    lazy_details(
        "entry-notices",
        { label("Legal and attribution", "Rechtliches und Quellenangaben") }.to_string(),
        move || legal_view(&legal, false).into_fresh(),
    )
}

fn legal_view(legal: &LegalNotices, with_index: bool) -> impl IntoView + use<> {
    let licenses = legal
        .licenses
        .iter()
        .map(|license| {
            view! {
                <details class="legal-license">
                    <summary>{icons::chevron_right("disclosure-chevron")}{license.title.clone()}</summary>
                    <pre class="legal-text">{breakable(&license.text)}</pre>
                </details>
            }
        })
        .collect_view();
    let section_15 = legal
        .section_15
        .iter()
        .map(|notice| {
            view! {
                <li>
                    <strong>{notice.title.clone()}</strong>
                    <span class="legal-notice">{format!(" {}", notice.notice)}</span>
                </li>
            }
        })
        .collect_view();
    let notice_pending = pending_titles(legal)
        .into_iter()
        .map(|title| {
            view! {
                <li>
                    <strong>{title.to_string()}</strong>
                </li>
            }
        })
        .collect_view();
    let notice_pending_section = (!legal.notice_pending.is_empty()).then(|| {
        view! {
            <section aria-labelledby="notice-pending">
                <h2 id="notice-pending" tabindex="-1">"Section 15 notice pending"</h2>
                <p>
                    "These publications have no Section 15 notice in any pinned source. Their records ship as assumed Open Game Content under the Open Game License; the project tracks their notice coverage as open work. A record whose own licence line names only the Community Use Policy is not covered by this assumption."
                </p>
                <ul class="legal-list">{notice_pending}</ul>
            </section>
        }
    });
    let community_use_sources = community_use_rows(legal)
        .into_iter()
        .map(|(title, also_ogl)| {
            let basis = match also_ogl {
                true => " Open Game License and Community Use Policy.",
                false => " Community Use Policy only.",
            };
            view! { <li><strong>{title.to_string()}</strong><span class="legal-notice">{basis}</span></li> }
        })
        .collect_view();
    let community_use_sources_section = legal
        .publication_licenses
        .iter()
        .any(names_community_use)
        .then(|| {
        view! {
            <section aria-labelledby="community-use-sources">
                <h2 id="community-use-sources" tabindex="-1">"Sources using the Community Use Policy"</h2>
                <p>"These Paizo sources are used under the Community Use notice above. A source marked \"Community Use Policy only\" carries no Open Game License text and no Section 15 notice; its per-source basis is recorded in the corpus."</p>
                <ul class="legal-list">{community_use_sources}</ul>
            </section>
        }
    });
    let datasets = legal
        .datasets
        .iter()
        .map(|dataset| {
            view! {
                <li>
                    <strong>{dataset.id.clone()}</strong>
                    " ("{breakable(&dataset.repository)}"). "{breakable(&dataset.note)}
                </li>
            }
        })
        .collect_view();
    let mut links = vec![("community-use", "Community Use notice")];
    if community_use_sources_section.is_some() {
        links.push((
            "community-use-sources",
            "Sources using the Community Use Policy",
        ));
    }
    links.push(("product-identity", "Product Identity declaration"));
    links.push(("licenses", "Open Game License"));
    links.push(("section-15", "Section 15: copyright notices"));
    if notice_pending_section.is_some() {
        links.push(("notice-pending", "Section 15 notice pending"));
    }
    links.push(("dataset", "Dataset"));
    links.push(("software", { label("App libraries", "App-Bibliotheken") }));
    links.push(("coverage", "Coverage"));
    let index = links
        .into_iter()
        .map(|(id, name)| Row::part(Some(Stop::Anchor(id.to_string())), name, None))
        .collect::<Vec<_>>();
    view! {
        {with_index.then(|| view! { <PageIndex page=Page::Legal rows=index /> })}
        <section aria-labelledby="community-use">
            <h2 id="community-use" tabindex="-1">"Community Use notice"</h2>
            <pre class="legal-text">{breakable(&legal.community_use_notice)}</pre>
        </section>
        {community_use_sources_section}
        <section aria-labelledby="product-identity">
            <h2 id="product-identity" tabindex="-1">"Product Identity declaration"</h2>
            <pre class="legal-text">{breakable(&legal.product_identity)}</pre>
        </section>
        <section aria-labelledby="licenses">
            <h2 id="licenses" tabindex="-1">"Open Game License"</h2>
            {licenses}
        </section>
        <section aria-labelledby="section-15">
            <h2 id="section-15" tabindex="-1">"Section 15: copyright notices"</h2>
            <ul class="legal-list">{section_15}</ul>
        </section>
        {notice_pending_section}
        <section aria-labelledby="dataset">
            <h2 id="dataset" tabindex="-1">"Dataset"</h2>
            <ul class="legal-list">{datasets}</ul>
        </section>
    }
}

/// A collapsed disclosure whose content is built only when it first opens. Coverage detail can
/// run to thousands of rows, so a closed disclosure must not put any of them in the DOM. After the
/// first open the rows stay mounted, so closing and reopening does not rebuild them.
fn lazy_details<F>(kind: &'static str, summary: String, detail: F) -> impl IntoView
where
    F: Fn() -> AnyView + Send + Sync + 'static,
{
    let opened = RwSignal::new(false);
    let built = RwSignal::new(false);
    let on_toggle = move |event: leptos::ev::Event| {
        let open = event_target::<web_sys::HtmlDetailsElement>(&event).open();
        if open && !built.get_untracked() {
            built.set(true);
        }
        // The signal sets the attribute too; only the reader's own toggle changes it here.
        if open != opened.get_untracked() {
            opened.set(open);
        }
    };
    view! {
        <details class="coverage-more" data-detail=kind prop:open=move || opened.get() on:toggle=on_toggle>
            <summary>{icons::chevron_right("disclosure-chevron")}{summary}</summary>
            {move || built.get().then(&detail)}
        </details>
    }
}

/// One row of an exclusion or rejection summary, grouped by the reason it gives.
#[derive(Debug, Clone, PartialEq, Eq)]
struct ReasonSummary {
    reason: String,
    rows: usize,
    records: u32,
}

/// The stable part of a reason. Converter and rights rows carry a per-record detail after the
/// group name; the detail stays in the full table below, and the summary counts the group.
fn reason_group(reason: &str) -> String {
    for group in ["converter derived exclusion", "converter native exclusion"] {
        if reason.starts_with(group) {
            return group.to_string();
        }
    }
    const PENDING: &str = "no publication with a Section 15 notice";
    if reason.starts_with(PENDING) {
        return "no publication with a Section 15 notice or a notice-pending decision".to_string();
    }
    if reason.starts_with("converter coverage [")
        && let Some(end) = reason.find(']')
    {
        return reason[..=end].to_string();
    }
    const RIGHTS: &str = "rights basis `";
    if reason.starts_with(RIGHTS)
        && let Some(end) = reason[RIGHTS.len()..].find('`')
    {
        return reason[..=RIGHTS.len() + end].to_string();
    }
    reason.to_string()
}

/// The converter categories that only describe the pages of the upstream site.
const LAYOUT: [&str; 9] = [
    "jump-list-metadata",
    "layout-container",
    "layout-separator",
    "ability-order-metadata",
    "ability-structure-metadata",
    "presentation-icon",
    "presentation-strike",
    "optional-rules-container",
    "addendum-reminder-omitted",
];

/// The converter categories of a link whose target is not an entry of the library.
const LINKS: [&str; 6] = [
    "reference-to-failed-record",
    "reference-outside-sample",
    "external-link",
    "external-class-options",
    "non-entry-link",
    "source-reference",
];

/// The reason group that a reader sees (#995). The recorded reasons hold record ids, issue numbers
/// and converter terms, so they show only under `Details for maintainers`. A reason that no group
/// names is counted under `Other reasons`; its text never shows here. `None` marks a row whose
/// content is in the library, taken from an earlier data source: nothing is left out there.
fn plain_reason(reason: &str) -> Option<&'static str> {
    if reason.starts_with("PSRD carry-over") || reason.starts_with("legacy alias") {
        return None;
    }
    Some(left_out_reason(reason))
}

fn left_out_reason(reason: &str) -> &'static str {
    if let Some(category) = reason
        .strip_prefix("converter coverage [")
        .and_then(|rest| rest.split_once(']'))
        .map(|(category, _)| category)
    {
        return if LAYOUT.contains(&category) {
            "Page layout and navigation of the source files"
        } else if LINKS.contains(&category) {
            "Links to pages that are not in this library"
        } else if matches!(
            category,
            "unattributed-aggregate-record" | "publication-derived"
        ) {
            "No publication or licence named"
        } else {
            "Other reasons"
        };
    }
    const STARTS: [(&str, &str); 7] = [
        ("out of scope", "Outside the scope of this library"),
        ("Paizo Blog", "Outside the scope of this library"),
        (
            "no publication with a Section 15 notice",
            "No publication or licence named",
        ),
        ("rights basis `", "Not covered by a licence"),
        (
            "references to legally excluded",
            "Links to pages that are not in this library",
        ),
        (
            "Product Identity and outbound-link",
            "Links to pages that are not in this library",
        ),
        ("converter ", "Could not be converted cleanly"),
    ];
    // `1 footnote that …, removed`: the corpus counts the notes that it took out of an entry.
    if reason.starts_with(|c: char| c.is_ascii_digit()) {
        return NOTES;
    }
    STARTS
        .iter()
        .find(|(start, _)| reason.starts_with(*start))
        .map_or("Other reasons", |(_, plain)| *plain)
}

/// The notes that the corpus removed: no other copy of the rules prints them, or they repeat.
const NOTES: &str = "Notes that no other source confirms, and repeated notes";

fn summarize<'a>(rows: impl Iterator<Item = (&'a str, u32)>) -> Vec<ReasonSummary> {
    let mut counts: BTreeMap<String, (usize, u32)> = BTreeMap::new();
    for (reason, records) in rows {
        let entry = counts.entry(reason_group(reason)).or_default();
        entry.0 += 1;
        entry.1 = entry.1.saturating_add(records);
    }
    let mut summary: Vec<ReasonSummary> = counts
        .into_iter()
        .map(|(reason, (rows, records))| ReasonSummary {
            reason,
            rows,
            records,
        })
        .collect();
    cast_iron_sort::sort_by(&mut summary, |a, b| {
        b.records
            .cmp(&a.records)
            .then_with(|| b.rows.cmp(&a.rows))
            .then_with(|| a.reason.cmp(&b.reason))
    });
    summary
}

fn exclusion_summary(rows: &[Exclusion]) -> Vec<ReasonSummary> {
    summarize(rows.iter().map(|row| (row.reason.as_str(), row.records)))
}

/// A path can occur several times, even across reason groups. Count it once across
/// the reader's selection while keeping every row and record in the reason totals.
fn plain_exclusion_summary(rows: &[Exclusion]) -> (Vec<ReasonSummary>, usize) {
    let mut paths = BTreeSet::new();
    let groups = summarize(rows.iter().filter_map(|row| {
        let reason = plain_reason(&row.reason)?;
        paths.insert(row.path.as_str());
        Some((reason, row.records))
    }));
    (groups, paths.len())
}

fn rejection_summary(rows: &[Rejection]) -> Vec<ReasonSummary> {
    summarize(rows.iter().map(|row| (row.reason.as_str(), 1)))
}

fn coverage_view(report: &Rc<CoverageReport>) -> impl IntoView + use<> {
    let shared = Shared::from_rc(report.clone());
    let contributing = report
        .by_publication
        .iter()
        .filter(|row| row.included_entries > 0)
        .count();
    let publication_count = fmt::count(report.by_publication.len());
    let upstream_records: u64 = report
        .by_publication
        .iter()
        .map(|p| u64::from(p.upstream_records))
        .sum();

    let (exclusions, distinct_paths) = plain_exclusion_summary(&report.excluded);
    let exclusion_count: usize = exclusions.iter().map(|row| row.rows).sum();
    let excluded_records: u64 = exclusions.iter().map(|row| u64::from(row.records)).sum();
    let labels = report
        .by_kind
        .iter()
        .map(|(kind, n)| {
            let label = cast_iron_schema::EntryKind::from_slug(kind)
                .map(crate::views::util::kind_name)
                .map(str::to_string)
                .unwrap_or_else(|| kind.clone());
            view! { <tr><th scope="row">{label}</th><td class="num">{*n}</td></tr> }
        })
        .collect_view();
    let exclusion_table = reasons_table("Exclusions by reason", exclusions);
    let publications_detail = {
        let report = shared.clone();
        move || publications_table(&report)
    };
    view! {
        <div class="coverage-summary" data-coverage-summary>
            <p>"This library holds a selection of the published rules."</p>
            <section aria-labelledby="coverage-publications">
                <h3 id="coverage-publications">"Publications"</h3>
                <p>{format!(
                    "Entries from {}. The full list includes earlier imports ({}).",
                    fmt::pluralize(contributing, "publication", "publications"),
                    fmt::pluralize(upstream_records, "upstream record", "upstream records"),
                )}</p>
                {lazy_details("publications", format!("All publications ({publication_count})"), publications_detail)}
            </section>
            <section aria-labelledby="coverage-categories">
                <h3 id="coverage-categories">"Entries by category"</h3>
                <table class="data-table">
                    <caption>"By category"</caption>
                    <thead><tr><th scope="col">"Category"</th><th scope="col" class="num">"Entries"</th></tr></thead>
                    <tbody>{labels}</tbody>
                </table>
            </section>
            <section aria-labelledby="coverage-excluded">
                <h3 id="coverage-excluded">"Excluded from this library"</h3>
                <p>{format!(
                    "{} across {}. The counts below cover {}. A path can appear more than once.",
                    fmt::pluralize(exclusion_count, "exclusion", "exclusions"),
                    fmt::pluralize(distinct_paths, "distinct source path", "distinct source paths"),
                    fmt::pluralize(excluded_records, "record", "records"),
                )}</p>
                {exclusion_table}
            </section>
        </div>
    }
}

/// The rows and the records of each reason, in the order of `rows`.
fn reasons_table(caption: &'static str, rows: Vec<ReasonSummary>) -> AnyView {
    let rows = rows
        .into_iter()
        .map(|row| {
            view! {
                <tr>
                    <th scope="row">{row.reason}</th>
                    <td class="num">{fmt::count(row.rows)}</td>
                    <td class="num">{fmt::count(row.records)}</td>
                </tr>
            }
        })
        .collect_view();
    view! {
        <div class="table-wrap" role="region" tabindex="0" aria-label=caption>
            <table class="data-table">
                <caption>{caption}</caption>
                <thead>
                    <tr><th scope="col">"Reason"</th><th scope="col" class="num">"Exclusions"</th><th scope="col" class="num">"Records"</th></tr>
                </thead>
                <tbody>{rows}</tbody>
            </table>
        </div>
    }
    .into_fresh()
}

/// The disclosure for the people who maintain the corpus: the dataset commits and the record-level
/// coverage tables. It exists when at least one of the two files could be read. Nothing in it is
/// built before it first opens.
fn maintainer_details(
    datasets: Vec<(String, String)>,
    report: Option<Shared<CoverageReport>>,
) -> Option<AnyView> {
    if datasets.is_empty() && report.is_none() {
        return None;
    }
    Some(
        lazy_details(
            "maintainers",
            "Details for maintainers".to_string(),
            move || maintainer_content(&datasets, report.as_ref()),
        )
        .into_fresh(),
    )
}

fn maintainer_content(
    datasets: &[(String, String)],
    report: Option<&Shared<CoverageReport>>,
) -> AnyView {
    let dataset_section = (!datasets.is_empty()).then(|| {
        let rows = datasets
            .iter()
            .map(|(id, commit)| {
                view! { <li><strong>{id.clone()}</strong>{format!(" commit {commit}")}</li> }
            })
            .collect_view();
        view! {
            <section aria-labelledby="coverage-datasets">
                <h3 id="coverage-datasets">"Dataset commits"</h3>
                <ul class="legal-list">{rows}</ul>
            </section>
        }
    });
    let report_sections = report.map(coverage_maintainer_sections);
    view! {
        {dataset_section}
        {report_sections}
    }
    .into_fresh()
}

/// The coverage tables that list single records and single links.
fn coverage_maintainer_sections(shared: &Shared<CoverageReport>) -> AnyView {
    let report: &CoverageReport = shared;
    let log_rows = fmt::count(report.excluded.len());
    let rejections = rejection_summary(&report.rejected);
    let rejection_section = (!report.rejected.is_empty()).then(|| {
        let rows = rejections
            .iter()
            .map(|row| {
                view! {
                    <tr>
                        <th scope="row">{row.reason.clone()}</th>
                        <td class="num">{row.records}</td>
                    </tr>
                }
            })
            .collect_view();
        view! {
            <section aria-labelledby="coverage-rejected">
                <h3 id="coverage-rejected">"Rejected records"</h3>
                <p>
                    {format!(
                        "{} selected records were dropped before the library was built. Every record and its reason remains in the coverage report.",
                        report.rejected.len()
                    )}
                </p>
                <table class="data-table">
                    <caption>"Rejected records by reason"</caption>
                    <thead><tr><th scope="col">"Reason"</th><th scope="col" class="num">"Records"</th></tr></thead>
                    <tbody>{rows}</tbody>
                </table>
                {lazy_details("rejected", format!("All rejected records ({})", report.rejected.len()), {
                    let report = shared.clone();
                    move || rejected_table(&report)
                })}
            </section>
        }
    });
    let stripped = (!report.stripped.is_empty()).then(|| {
        let rows = report
            .stripped
            .iter()
            .map(|(what, n)| view! { <tr><th scope="row"><code>{what.clone()}</code></th><td class="num">{*n}</td></tr> })
            .collect_view();
        view! {
            <section aria-labelledby="coverage-stripped">
                <h3 id="coverage-stripped">"Upstream content removed on purpose"</h3>
                <table class="data-table">
                    <caption>"Removed content by kind"</caption>
                    <thead><tr><th scope="col">"Kind"</th><th scope="col" class="num">"Count"</th></tr></thead>
                    <tbody>{rows}</tbody>
                </table>
            </section>
        }
    });
    let links = report.links.clone();
    let excluded_detail = {
        let report = shared.clone();
        move || excluded_table(&report)
    };
    let recorded_reasons = exclusion_summary(&report.excluded);
    let recorded_count = recorded_reasons.len();
    let recorded_detail = move || reasons_table("Exclusion reasons", recorded_reasons.clone());
    let relationships = relationship_coverage(&report.relations, shared.clone());
    view! {
        <section aria-labelledby="coverage-excluded-paths">
            <h3 id="coverage-excluded-paths">"Exclusion log"</h3>
            <p>"Includes records retained from earlier sources."</p>
            {lazy_details("excluded-reasons", format!("Exclusion reasons ({recorded_count})"), recorded_detail)}
            {lazy_details("excluded", format!("All log rows ({log_rows})"), excluded_detail)}
        </section>
        {rejection_section}
        <section aria-labelledby="coverage-links">
            <h3 id="coverage-links">"Links between entries"</h3>
            <table class="data-table">
                <caption>"Link coverage"</caption>
                <tbody>
                    <tr><th scope="row">"Resolved"</th><td class="num">{links.resolved}</td></tr>
                    <tr><th scope="row">"Target outside this selection"</th><td class="num">{links.out_of_selection}</td></tr>
                    <tr><th scope="row">"Broken upstream"</th><td class="num">{links.broken}</td></tr>
                </tbody>
            </table>
        </section>
        {stripped}
        {relationships}
    }
    .into_fresh()
}

fn publications_table(report: &CoverageReport) -> AnyView {
    let rows = report
        .by_publication
        .iter()
        .map(|p| {
            view! {
                <tr>
                    <th scope="row">{p.title.clone()}</th>
                    <td class="num">{fmt::count(p.upstream_records)}</td>
                    <td class="num">{fmt::count(p.included_entries)}</td>
                </tr>
            }
        })
        .collect_view();
    view! {
        <table class="data-table">
            <caption>"By publication"</caption>
            <thead>
                <tr><th scope="col">"Publication"</th><th scope="col" class="num">"Upstream records"</th><th scope="col" class="num">"Included entries"</th></tr>
            </thead>
            <tbody>{rows}</tbody>
        </table>
    }
    .into_fresh()
}

fn excluded_table(report: &CoverageReport) -> AnyView {
    let rows = report
        .excluded
        .iter()
        .map(|e| {
            view! {
                <tr>
                    <th scope="row"><code>{e.path.clone()}</code></th>
                    <td class="num">{e.records}</td>
                    <td>{e.reason.clone()}</td>
                </tr>
            }
        })
        .collect_view();
    view! {
        <table class="data-table coverage-detail">
            <caption>"Excluded from this library"</caption>
            <thead>
                <tr><th scope="col">"Upstream path"</th><th scope="col" class="num">"Records"</th><th scope="col">"Reason"</th></tr>
            </thead>
            <tbody>{rows}</tbody>
        </table>
    }
    .into_fresh()
}

fn rejected_table(report: &CoverageReport) -> AnyView {
    let rows = report
        .rejected
        .iter()
        .map(|r| view! { <tr><th scope="row"><code>{r.path.clone()}</code></th><td>{r.reason.clone()}</td></tr> })
        .collect_view();
    view! {
        <table class="data-table coverage-detail">
            <caption>"Rejected records"</caption>
            <thead><tr><th scope="col">"Record"</th><th scope="col">"Reason"</th></tr></thead>
            <tbody>{rows}</tbody>
        </table>
    }
    .into_fresh()
}

fn unread_table(report: &CoverageReport) -> AnyView {
    let rows = report
        .relations
        .prerequisites
        .unread
        .iter()
        .map(|u| view! { <tr><th scope="row">{entry_link(u.feat.as_str())}</th><td>{u.text.clone()}</td></tr> })
        .collect_view();
    view! {
        <table class="data-table">
            <caption>"Prerequisites left as printed text"</caption>
            <thead><tr><th scope="col">"Feat"</th><th scope="col">"Wording"</th></tr></thead>
            <tbody>{rows}</tbody>
        </table>
    }
    .into_fresh()
}

fn unplaced_parts_table(report: &CoverageReport) -> AnyView {
    let rows = report
        .relations
        .unplaced_parts
        .iter()
        .map(|u| view! { <tr><th scope="row">{entry_link(&u.entry)}</th><td>{u.reason.clone()}</td></tr> })
        .collect_view();
    view! {
        <table class="data-table">
            <caption>"Racial traits and archetypes without a parent"</caption>
            <thead><tr><th scope="col">"Entry"</th><th scope="col">"Reason"</th></tr></thead>
            <tbody>{rows}</tbody>
        </table>
    }
    .into_fresh()
}

fn unpromoted_table(report: &CoverageReport) -> AnyView {
    let rows = report
        .relations
        .unpromoted
        .iter()
        .map(|u| view! { <tr><th scope="row"><code>{u.path.clone()}</code></th><td>{u.reason.clone()}</td></tr> })
        .collect_view();
    view! {
        <table class="data-table">
            <caption>"Records that stay ordinary rules text"</caption>
            <thead><tr><th scope="col">"Record"</th><th scope="col">"Reason"</th></tr></thead>
            <tbody>{rows}</tbody>
        </table>
    }
    .into_fresh()
}

fn book_placements_table(report: &CoverageReport) -> AnyView {
    let rows = report
        .relations
        .book_order
        .by_publication
        .iter()
        .map(|b| {
            view! {
                <tr>
                    <th scope="row">{b.source_id.clone()}</th>
                    <td class="num">{b.placed}</td>
                    <td class="num">{b.unplaced}</td>
                </tr>
            }
        })
        .collect_view();
    view! {
        <table class="data-table">
            <caption>"Entries placed in books"</caption>
            <thead>
                <tr><th scope="col">"Publication"</th><th scope="col" class="num">"Placed"</th><th scope="col" class="num">"Not placed"</th></tr>
            </thead>
            <tbody>{rows}</tbody>
        </table>
    }
    .into_fresh()
}

fn book_unplaced_table(report: &CoverageReport) -> AnyView {
    let rows = report
        .relations
        .book_order
        .unplaced
        .iter()
        .map(|u| view! { <tr><th scope="row">{entry_link(&u.entry)}</th><td>{u.reason.clone()}</td></tr> })
        .collect_view();
    view! {
        <table class="data-table">
            <caption>"Entries without a place in a book"</caption>
            <thead><tr><th scope="col">"Entry"</th><th scope="col">"Reason"</th></tr></thead>
            <tbody>{rows}</tbody>
        </table>
    }
    .into_fresh()
}

fn spell_unmapped_table(report: &CoverageReport) -> AnyView {
    let rows = report
        .relations
        .spell_lists
        .unmapped
        .iter()
        .map(|c| view! { <tr><th scope="row">{c.name.clone()}</th><td class="num">{c.spells}</td></tr> })
        .collect_view();
    view! {
        <table class="data-table">
            <caption>"Spell lists whose class has no class entry"</caption>
            <thead><tr><th scope="col">"Class name in the spells"</th><th scope="col" class="num">"Spells"</th></tr></thead>
            <tbody>{rows}</tbody>
        </table>
    }
    .into_fresh()
}

/// A code-styled entry id that links to the entry when the id is valid.
fn entry_link(id: &str) -> AnyView {
    match EntryId::parse(id) {
        Ok(parsed) => {
            let href = Route::entry(parsed).href();
            view! { <a href=href><code>{id.to_string()}</code></a> }.into_fresh()
        }
        Err(_) => view! { <code>{id.to_string()}</code> }.into_fresh(),
    }
}

/// Relations, spell lists, prerequisites, and book order: what was linked, and what was not.
/// Reports of schema 1 and 2 have none of it, and then nothing shows.
fn relationship_coverage(r: &RelationCoverage, report: Shared<CoverageReport>) -> Option<AnyView> {
    if *r == RelationCoverage::default() {
        return None;
    }
    let edges = r
        .edges
        .iter()
        .map(|(kind, n)| view! { <tr><th scope="row">{kind.clone()}</th><td class="num">{*n}</td></tr> })
        .collect_view();
    let p = &r.prerequisites;
    let readings = p
        .by_reading
        .iter()
        .map(|(reading, n)| view! { <tr><th scope="row">{reading.replace('_', " ")}</th><td class="num">{*n}</td></tr> })
        .collect_view();
    let unread_count = p.unread.len();
    let unread_detail = (unread_count > 0).then(|| {
        lazy_details(
            "prerequisites-unread",
            format!("Prerequisites left as printed text ({unread_count})"),
            {
                let report = report.clone();
                move || unread_table(&report)
            },
        )
        .into_fresh()
    });
    let lists = &r.spell_lists;
    let unmapped_count = lists.unmapped.len();
    let unmapped_detail = (unmapped_count > 0).then(|| {
        lazy_details(
            "spell-unmapped",
            format!("Spell lists whose class has no class entry ({unmapped_count})"),
            {
                let report = report.clone();
                move || spell_unmapped_table(&report)
            },
        )
        .into_fresh()
    });
    let unplaced_parts_count = r.unplaced_parts.len();
    let unplaced_parts = if unplaced_parts_count == 0 {
        view! { <p class="hint">"Every racial trait and archetype has a race or class."</p> }
            .into_fresh()
    } else {
        view! {
            <p>{format!("{unplaced_parts_count} racial traits and archetypes have no parent.")}</p>
            {lazy_details(
                "unplaced-parts",
                format!("Racial traits and archetypes without a parent ({unplaced_parts_count})"),
                {
                    let report = report.clone();
                    move || unplaced_parts_table(&report)
                },
            )}
        }
        .into_fresh()
    };
    let unpromoted_count = r.unpromoted.len();
    let unpromoted = (unpromoted_count > 0).then(|| {
        view! {
            <p>{format!("{unpromoted_count} typed-family records stay ordinary rules text.")}</p>
            {lazy_details(
                "unpromoted",
                format!("Records that stay ordinary rules text ({unpromoted_count})"),
                {
                    let report = report.clone();
                    move || unpromoted_table(&report)
                },
            )}
        }
        .into_fresh()
    });
    let order = &r.book_order;
    let book_unplaced_count = order.unplaced.len();
    let book_unplaced = (book_unplaced_count > 0).then(|| {
        lazy_details(
            "book-unplaced",
            format!("Entries without a place in a book ({book_unplaced_count})"),
            {
                let report = report.clone();
                move || book_unplaced_table(&report)
            },
        )
        .into_fresh()
    });
    let placement_count = order.by_publication.len();
    let placements = lazy_details(
        "book-placements",
        format!("Book placements by publication ({placement_count})"),
        {
            let report = report.clone();
            move || book_placements_table(&report)
        },
    );
    Some(
        view! {
            <section aria-labelledby="coverage-relationships">
                <h3 id="coverage-relationships">"Relationships, spell lists, and book order"</h3>
                <p>
                    "These counts say what the links between entries rest on, and what they could not cover. "
                    "The chapter lists behind the book view are drafts; see the note on each book."
                </p>
                <table class="data-table">
                    <caption>"Links between entries"</caption>
                    <thead><tr><th scope="col">"Kind"</th><th scope="col" class="num">"Links"</th></tr></thead>
                    <tbody>{edges}</tbody>
                </table>
                {unplaced_parts}
                {unpromoted}
                <table class="data-table">
                    <caption>"Feat prerequisites, read from their wording"</caption>
                    <thead><tr><th scope="col">"Reading"</th><th scope="col" class="num">"Requirements"</th></tr></thead>
                    <tbody>
                        <tr><th scope="row">"Feats"</th><td class="num">{p.feats}</td></tr>
                        <tr><th scope="row">"With prerequisite text"</th><td class="num">{p.feats_with_text}</td></tr>
                        <tr><th scope="row">"Naming at least one feat that exists"</th><td class="num">{p.feats_with_resolved_feat}</td></tr>
                        <tr><th scope="row">"Names that match more than one feat"</th><td class="num">{p.ambiguous}</td></tr>
                        {readings}
                    </tbody>
                </table>
                {unread_detail}
                <table class="data-table">
                    <caption>"Spell lists"</caption>
                    <tbody>
                        <tr><th scope="row">"Spells with a class list"</th><td class="num">{lists.spells}</td></tr>
                        <tr><th scope="row">"Classes named by the lists"</th><td class="num">{lists.classes}</td></tr>
                        <tr><th scope="row">"Class and level pairs upstream"</th><td class="num">{lists.pairs_upstream}</td></tr>
                        <tr><th scope="row">"Distinct class and level pairs"</th><td class="num">{lists.pairs_distinct}</td></tr>
                        <tr><th scope="row">"Classes with a class entry"</th><td class="num">{lists.classes_with_entry.len()}</td></tr>
                    </tbody>
                </table>
                {unmapped_detail}
                <table class="data-table">
                    <caption>"Book order"</caption>
                    <tbody>
                        <tr><th scope="row">"Entries placed in a book"</th><td class="num">{order.placed}</td></tr>
                        <tr><th scope="row">"Entries without a place"</th><td class="num">{book_unplaced_count}</td></tr>
                        <tr><th scope="row">"Publications with placements"</th><td class="num">{placement_count}</td></tr>
                    </tbody>
                </table>
                {book_unplaced}
                {placements}
            </section>
        }
        .into_fresh(),
    )
}

fn names_license(basis: &PublicationLicense, wanted: &str) -> bool {
    basis
        .license_refs
        .iter()
        .any(|reference| reference == wanted)
}

fn names_community_use(basis: &PublicationLicense) -> bool {
    names_license(basis, "legal#community-use")
}

/// The Section 15 pending titles that still rest on the Open Game License. A title whose
/// publication has a reviewed basis without `ogl-1.0a` is a Community Use source, so it is
/// listed with those and not as an assumed OGL publication.
fn pending_titles(legal: &LegalNotices) -> Vec<&str> {
    legal
        .notice_pending
        .iter()
        .map(String::as_str)
        .filter(|title| {
            !legal
                .publication_licenses
                .iter()
                .any(|basis| basis.title == *title && !names_license(basis, "ogl-1.0a"))
        })
        .collect()
}

/// Each source that names the Community Use Policy: its title, and whether it also names the
/// Open Game License.
fn community_use_rows(legal: &LegalNotices) -> Vec<(&str, bool)> {
    legal
        .publication_licenses
        .iter()
        .filter(|basis| names_community_use(basis))
        .map(|basis| (basis.title.as_str(), names_license(basis, "ogl-1.0a")))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn exclusion(reason: &str, records: u32) -> Exclusion {
        Exclusion {
            path: format!("path/{reason}"),
            records,
            reason: reason.into(),
        }
    }

    fn rejection(reason: &str) -> Rejection {
        Rejection {
            path: format!("record/{reason}"),
            reason: reason.into(),
        }
    }

    #[test]
    fn converter_reasons_group_by_category() {
        assert_eq!(
            reason_group("converter coverage [jump-list-metadata] heading_jump_list: jl"),
            "converter coverage [jump-list-metadata]"
        );
        assert_eq!(
            reason_group("converter derived exclusion: ::aff block has no name"),
            "converter derived exclusion"
        );
        assert_eq!(
            reason_group("converter native exclusion (ref/rule/x): unsupported"),
            "converter native exclusion"
        );
        assert_eq!(
            reason_group(
                "no publication with a Section 15 notice or a notice-pending decision (comic); redistribution cannot be established"
            ),
            "no publication with a Section 15 notice or a notice-pending decision"
        );
        assert_eq!(
            reason_group("rights basis `excluded`: art"),
            "rights basis `excluded`"
        );
    }

    #[test]
    fn unrelated_reasons_stay_whole() {
        let reason = "out of scope: Comic publication. Comics are out of scope permanently.";
        assert_eq!(reason_group(reason), reason);
    }

    #[test]
    fn a_reader_sees_plain_reasons_and_never_the_recorded_text() {
        for (reason, plain) in [
            (
                "converter coverage [jump-list-metadata] heading_jump_list: jl",
                "Page layout and navigation of the source files",
            ),
            (
                "converter coverage [external-link] https: x",
                "Links to pages that are not in this library",
            ),
            (
                "references to legally excluded records were flattened or dropped (body 13)",
                "Links to pages that are not in this library",
            ),
            (
                "converter coverage [unattributed-aggregate-record] json/a.json#b: x",
                "No publication or licence named",
            ),
            (
                "out of scope: Comic publication. Tracked in #34.",
                "Outside the scope of this library",
            ),
            (
                "converter findings, by severity: high 523, medium 335",
                "Could not be converted cleanly",
            ),
            (
                "1 footnote that no copy carries, removed. Entry ref/drug/x, marker 1",
                NOTES,
            ),
            (
                "converter coverage [new-category] ref/x/y: z",
                "Other reasons",
            ),
            ("some new reason about ref/x/y", "Other reasons"),
        ] {
            assert_eq!(plain_reason(reason), Some(plain), "{reason}");
            // A plain reason is a group of its own.
            assert_eq!(reason_group(plain), plain);
        }
    }

    #[test]
    fn the_plain_summary_counts_each_path_once_but_keeps_all_exclusions() {
        let rows = vec![
            exclusion("converter coverage [layout-container] x: one", 7),
            exclusion("converter coverage [presentation-icon] y: two", 1),
            exclusion("1 footnote removed. Entry ref/a/b", 0),
            exclusion("1 paragraph removed. Entry ref/c/d", 0),
            exclusion("not seen before", 3),
            // The library holds these two.
            exclusion("PSRD carry-over; no record replaces the legacy entry", 70),
            exclusion("legacy alias targets were planned", 4),
        ];
        let (summary, distinct) = plain_exclusion_summary(&rows);
        assert_eq!(distinct, 5);
        let counts: Vec<_> = summary
            .iter()
            .map(|row| (row.reason.as_str(), row.rows, row.records))
            .collect();
        assert_eq!(
            counts,
            [
                ("Page layout and navigation of the source files", 2, 8),
                ("Other reasons", 1, 3),
                (NOTES, 2, 0),
            ]
        );
    }

    #[test]
    fn the_same_path_can_have_multiple_reasons_and_multiple_rows_per_reason() {
        let mut rows = [
            exclusion("out of scope: one", 3),
            exclusion("legacy alias", 7),
            exclusion("out of scope: two", 1),
            exclusion("1 footnote removed", 0),
        ];
        rows[2].path = rows[0].path.clone();
        rows[3].path = rows[0].path.clone();
        let (groups, distinct) = plain_exclusion_summary(&rows);
        assert_eq!(distinct, 1);
        assert_eq!(groups.len(), 2);
        assert_eq!((groups[0].rows, groups[0].records), (2, 4));
        assert_eq!((groups[1].rows, groups[1].records), (1, 0));
        assert_eq!(plain_exclusion_summary(&rows[1..2]), (vec![], 0));
    }

    #[test]
    fn summaries_count_rows_and_records_per_group() {
        let rows = vec![
            exclusion("converter coverage [a] x: one", 2),
            exclusion("converter coverage [a] y: two", 3),
            exclusion("converter coverage [b] z: three", 1),
            exclusion("out of scope: comic", 4),
        ];
        let summary = exclusion_summary(&rows);
        assert_eq!(summary.len(), 3);
        assert_eq!(
            summary[0],
            ReasonSummary {
                reason: "converter coverage [a]".into(),
                rows: 2,
                records: 5,
            }
        );
        assert_eq!(
            summary[1],
            ReasonSummary {
                reason: "out of scope: comic".into(),
                rows: 1,
                records: 4,
            }
        );
        assert_eq!(
            summary[2],
            ReasonSummary {
                reason: "converter coverage [b]".into(),
                rows: 1,
                records: 1,
            }
        );
    }

    #[test]
    fn rejection_summaries_count_one_record_per_row_and_sort_by_count() {
        let rows = vec![
            rejection("converter native exclusion (a): x"),
            rejection("converter native exclusion (b): y"),
            rejection("converter derived exclusion: z"),
        ];
        let summary = rejection_summary(&rows);
        assert_eq!(summary.len(), 2);
        assert_eq!(summary[0].reason, "converter native exclusion");
        assert_eq!(summary[0].records, 2);
        assert_eq!(summary[1].reason, "converter derived exclusion");
        assert_eq!(summary[1].records, 1);
    }

    #[test]
    fn summary_totals_match_the_rows() {
        let rows = vec![
            exclusion("converter coverage [a] x: one", 7),
            exclusion("converter coverage [a] y: two", 0),
            exclusion("converter coverage [b] z: three", 11),
        ];
        let summary = exclusion_summary(&rows);
        assert_eq!(
            summary.iter().map(|row| row.rows).sum::<usize>(),
            rows.len()
        );
        assert_eq!(
            summary.iter().map(|row| row.records).sum::<u32>(),
            rows.iter().map(|row| row.records).sum::<u32>()
        );
    }

    fn legal(pending: &[&str], bases: &[(&str, &[&str])]) -> LegalNotices {
        LegalNotices {
            product_identity: String::new(),
            community_use_notice: String::new(),
            licenses: vec![],
            section_15: vec![],
            notice_pending: pending.iter().map(|title| title.to_string()).collect(),
            publication_licenses: bases
                .iter()
                .map(|(title, refs)| PublicationLicense {
                    publication_id: title.to_lowercase(),
                    title: title.to_string(),
                    license_refs: refs.iter().map(|reference| reference.to_string()).collect(),
                })
                .collect(),
            datasets: vec![],
        }
    }

    #[test]
    fn a_community_use_only_source_is_not_listed_as_pending_open_game_content() {
        let notices = legal(
            &["Blog Post", "Mixed Post", "Book"],
            &[
                ("Blog Post", &["legal#community-use"]),
                ("Mixed Post", &["ogl-1.0a", "legal#community-use"]),
            ],
        );
        assert_eq!(pending_titles(&notices), vec!["Mixed Post", "Book"]);
        assert_eq!(
            community_use_rows(&notices),
            vec![("Blog Post", false), ("Mixed Post", true)]
        );
    }

    #[test]
    fn a_library_without_bases_lists_every_pending_title_and_no_community_use_sources() {
        let notices = legal(&["Book"], &[]);
        assert_eq!(pending_titles(&notices), vec!["Book"]);
        assert!(community_use_rows(&notices).is_empty());
    }
}
