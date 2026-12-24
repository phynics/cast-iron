//! The `Refers to` and `Mentioned in` panels of an entry (#1012): what its text links to, and the
//! entries whose text links to it. A kind with few names is one run-in line of links. A longer
//! kind is one row, which opens the results page limited to exactly those entries.
//!
//! The reverse index is optional. A library without it, or without a row for this target,
//! renders nothing; a read error is logged and also renders nothing, so the entry itself
//! stays readable.

use crate::fmt;
use crate::library::Library;
use crate::linked::{self, KindNames, Link, Name, Way};
use crate::route::Route;
use crate::views::icons;
use crate::views::rich::plain_text;
use crate::views::util::local_resource;
use cast_iron_schema::{Block, EntryId};
use leptos::prelude::*;
use std::collections::BTreeMap;
use std::rc::Rc;
use wasm_bindgen::JsCast;

/// Rows shown before a relationship list offers "Show all".
pub const GROUP_PREVIEW: usize = 8;

/// Heading anchor to heading text, so an anchor row shows words rather than a slug.
pub fn heading_text(body: &[Block]) -> BTreeMap<String, String> {
    fn walk(blocks: &[Block], out: &mut BTreeMap<String, String>) {
        for block in blocks {
            match block {
                Block::Heading {
                    anchor: Some(anchor),
                    content,
                    ..
                } => {
                    let text = plain_text(content);
                    if !text.is_empty() {
                        out.insert(anchor.clone(), text);
                    }
                }
                Block::List { items, .. } => {
                    for item in items {
                        walk(item, out);
                    }
                }
                Block::Quote { content } => walk(content, out),
                _ => {}
            }
        }
    }
    let mut out = BTreeMap::new();
    walk(body, &mut out);
    out
}

/// One of the two panels. `way` says which end of a reference the listed entries are on, and `links`
/// are the references when the entry itself holds them; otherwise the reverse index is read.
#[component]
pub fn LinkPanel(
    library: Library,
    id: EntryId,
    way: Way,
    links: Option<Vec<Link>>,
    /// The headings of this entry, for the sections that others link to.
    headings: BTreeMap<String, String>,
    /// Whether the row is open. It starts closed; the entry page opens it in the side panel.
    #[prop(into)]
    open: Signal<bool>,
) -> impl IntoView {
    let (name, dom_id) = match way {
        Way::MentionedIn => ("Refers to", "entry-references"),
        Way::Mentions => ("Mentioned in", "entry-backlinks"),
    };
    let target = id.clone();
    let data = local_resource(async move {
        let links = match links {
            Some(links) => links,
            None => match library.backlinks(&target).await {
                Ok(sources) => linked::collapse(&sources.unwrap_or_default()),
                Err(error) => {
                    leptos::logging::warn!("backlinks are off: {error}");
                    Vec::new()
                }
            },
        };
        let kinds = linked::lines(&library, &links).await;
        let sections = match way {
            Way::Mentions => sections(&links, &headings),
            Way::MentionedIn => Vec::new(),
        };
        (kinds, sections)
    });
    move || {
        data.with(|state| {
            // Render nothing until the index answers. A heading here flashes and then disappears
            // for entries with no rows (#116).
            let (kinds, sections) = state.as_ref()?;
            if kinds.is_empty() {
                return None;
            }
            // Back can wait for this block, which the reader left open (#971).
            crate::route::finish_restore();
            let total: usize = kinds.iter().map(|line| line.count).sum();
            let (long, short): (Vec<_>, Vec<_>) =
                kinds.iter().partition(|line| line.names.is_empty());
            let lines = short
                .into_iter()
                .map(|line| {
                    let names = line
                        .names
                        .iter()
                        .map(|name| name_link(&id, way, line, name));
                    run_in(
                        format!("{dom_id}-{}", line.kind.slug()),
                        line.kind.label(),
                        names.collect(),
                    )
                })
                .collect_view();
            let sections = (!sections.is_empty()).then(|| {
                let links = sections.iter().map(|(anchor, text)| {
                    let href = at_anchor(&id, Some(anchor.clone()));
                    (href, text.clone(), 1)
                });
                run_in(
                    format!("{dom_id}-sections"),
                    "Sections of this page",
                    links.collect(),
                )
            });
            let rows = long
                .into_iter()
                .map(|line| {
                    let name = more_name(way, line.kind.label(), line.count);
                    view! {
                        <a class="ref-more" href=Route::linked(&id, way, line.kind, "").href() aria-label=name>
                            <span>{line.kind.label()}</span>
                            <span class="rel-count">{fmt::count(line.count)}</span>
                            {icons::chevron_right("ref-more-chevron")}
                        </a>
                    }
                })
                .collect_view();
            Some(view! {
                <details class="ref-block ref-fold" id=dom_id open=move || open.get()>
                    <summary>
                        {icons::chevron_right("disclosure-chevron")}
                        <span class="ref-fold-name">{name}</span>
                        <span class="rel-count">{fmt::count(total)}</span>
                    </summary>
                    {lines}
                    {sections}
                    {rows}
                </details>
            })
        })
    }
}

/// The address, the text and the number of entries of one name. A title that several entries of the
/// kind have opens the results page with the title as the text. That is a text search inside the
/// limit: it finds those entries, and also others that hold the same words.
fn name_link(id: &EntryId, way: Way, line: &KindNames, name: &Name) -> (String, String, usize) {
    let href = match EntryId::parse(name.id.clone()) {
        Ok(entry) if name.entries == 1 => {
            // The heading of a reference is in the entry that it points to.
            let anchor = match way {
                Way::MentionedIn => name.anchor.clone(),
                Way::Mentions => None,
            };
            at_anchor(&entry, anchor)
        }
        _ => Route::linked(id, way, line.kind, name.title.clone()).href(),
    };
    (href, name.title.clone(), name.entries)
}

/// The accessible name of a long kind. It starts with the visible words, and says what the link opens
/// to a reader who meets it in a list of links, where both panels can have a row `Rules 30`.
fn more_name(way: Way, label: &str, count: usize) -> String {
    let which = match way {
        Way::Mentions => "that mention this one",
        Way::MentionedIn => "that this one refers to",
    };
    format!("{label} {}, search the entries {which}", fmt::count(count))
}

fn at_anchor(id: &EntryId, anchor: Option<String>) -> String {
    Route::Entry {
        id: id.clone(),
        anchor,
        book: None,
        section: None,
        arch: Default::default(),
    }
    .href()
}

/// A bold label and its names in one running line: `Feats Craft Poppet, Master Craftsman`.
fn run_in(id: String, label: &'static str, names: Vec<(String, String, usize)>) -> AnyView {
    let last = names.len() - 1;
    let names = names
        .into_iter()
        .enumerate()
        .map(|(at, (href, title, entries))| {
            let several = (entries > 1).then(|| format!(" ({})", fmt::count(entries)));
            view! { <li><a href=href>{title}</a>{several}{(at < last).then_some(",")}</li> }
        })
        .collect_view();
    view! {
        <div class="ref-line">
            <span class="ref-kind" id=id.clone()>{label}</span>
            <ul role="list" aria-labelledby=id>{names}</ul>
        </div>
    }
    .into_any()
}

/// The headings of this entry that others link to, each once, A to Z by its words.
fn sections(links: &[Link], headings: &BTreeMap<String, String>) -> Vec<(String, String)> {
    let mut found: Vec<(String, String)> = Vec::new();
    for anchor in links.iter().filter_map(|(_, anchor)| anchor.as_ref()) {
        if !found.iter().any(|(known, _)| known == anchor) {
            let text = headings.get(anchor).unwrap_or(anchor);
            found.push((anchor.clone(), text.clone()));
        }
    }
    cast_iron_sort::sort_by_key(&mut found, |(_, text)| text.to_lowercase());
    found
}

/// A `Show all {count}` row under a list that shows its first rows. `rows` runs only once the
/// row opens, so a long list builds nothing while closed. Opening keeps focus on the summary.
pub fn show_all(count: usize, rows: Rc<dyn Fn() -> AnyView>) -> AnyView {
    let opened = RwSignal::new(false);
    // A reactive closure must be `Send`; the rows stay on this thread.
    let rows = send_wrapper::SendWrapper::new(rows);
    view! {
        <details class="backlink-more" on:toggle=move |event| {
            let open = event
                .target()
                .and_then(|target| target.dyn_into::<web_sys::HtmlDetailsElement>().ok())
                .is_some_and(|details| details.open());
            // `set` notifies even for an equal value, and the rows must not render twice for
            // one opening (they may be a view that is replaced when rendered again).
            if open != opened.get_untracked() {
                opened.set(open);
                crate::route::finish_restore();
            }
        }>
            <summary>{icons::chevron_right("disclosure-chevron")}{format!("Show all {}", fmt::count(count))}</summary>
            {move || opened.get().then(|| (**rows)())}
        </details>
    }
    .into_any()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id(text: &str) -> EntryId {
        EntryId::parse(text).unwrap()
    }

    #[test]
    fn a_name_opens_its_entry_and_a_shared_title_opens_the_results() {
        let here = id("ref/feat/dodge");
        let line = KindNames {
            kind: cast_iron_schema::EntryKind::Rule,
            count: 1,
            names: Vec::new(),
        };
        let mut name = Name {
            id: "ref/rule/overview".into(),
            title: "Overview".into(),
            anchor: Some("casting".into()),
            entries: 1,
        };
        let href = |way, name: &Name| name_link(&here, way, &line, name).0;
        assert_eq!(
            href(Way::MentionedIn, &name),
            "#/entry/ref/rule/overview?a=casting"
        );
        // The heading belongs to this entry, not to the one that names it.
        assert_eq!(href(Way::Mentions, &name), "#/entry/ref/rule/overview");
        name.entries = 2;
        assert_eq!(
            href(Way::Mentions, &name),
            "#/search?q=Overview&kind=rule&mentions=ref/feat/dodge"
        );
    }

    #[test]
    fn a_long_kind_says_its_direction_after_the_visible_words() {
        assert_eq!(
            more_name(Way::Mentions, "Items", 2625),
            "Items 2,625, search the entries that mention this one"
        );
        assert_eq!(
            more_name(Way::MentionedIn, "Rules", 30),
            "Rules 30, search the entries that this one refers to"
        );
    }

    #[test]
    fn a_linked_section_is_named_once_by_its_heading() {
        let headings = BTreeMap::from([("bull-rush".to_string(), "Bull Rush".to_string())]);
        let link = |anchor: Option<&str>| (id("ref/rule/a"), anchor.map(str::to_string));
        let links = [
            link(Some("trip")),
            link(None),
            link(Some("bull-rush")),
            link(Some("trip")),
        ];
        assert_eq!(
            sections(&links, &headings),
            [
                ("bull-rush".to_string(), "Bull Rush".to_string()),
                ("trip".to_string(), "trip".to_string())
            ]
        );
    }

    #[test]
    fn heading_text_maps_anchor_slugs_to_their_words() {
        let body = vec![
            Block::Heading {
                level: 2,
                anchor: Some("casting".into()),
                content: vec![cast_iron_schema::Inline::text("Casting Spells")],
            },
            Block::Quote {
                content: vec![Block::Heading {
                    level: 3,
                    anchor: Some("nested".into()),
                    content: vec![cast_iron_schema::Inline::text("Nested")],
                }],
            },
        ];
        let headings = heading_text(&body);
        assert_eq!(headings["casting"], "Casting Spells");
        assert_eq!(headings["nested"], "Nested");
    }
}
