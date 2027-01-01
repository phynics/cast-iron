//! The `Refers to` and `Mentioned in` panels of an entry (#1012): what its text links to, and the
//! entries whose text links to it. A kind with few names is one run-in line of links. A longer
//! kind is one row, which opens the results page limited to exactly those entries.
//!
//! The reverse index is optional. A library without it, or without a row for this target,
//! renders nothing; a read error is logged and also renders nothing, so the entry itself
//! stays readable.

use crate::fmt;
use crate::library::Library;
use crate::linked::{self, Destination, Link, Name, Way};
use crate::route::Route;
use crate::views::icons;
use crate::views::rich::plain_text;
use crate::views::source_variants::number_repeated;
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
    let catalog = library.clone();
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
        let links = match way {
            Way::Mentions => linked::source_links(&library, links).await,
            Way::MentionedIn => linked::active_links(&library, links),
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
            let total: usize = kinds.iter().map(|line| line.count).sum();
            let (long, short): (Vec<_>, Vec<_>) =
                kinds.iter().partition(|line| line.names.is_empty());
            let lines = short
                .into_iter()
                .map(|line| {
                    let names = line
                        .names
                        .iter()
                        .enumerate()
                        .map(|(at, name)| name_link(&catalog, way, name, at + 1 < line.names.len()));
                    run_in(
                        format!("{dom_id}-{}", line.kind.slug()),
                        line.kind.label(),
                        names.collect(),
                    )
                })
                .collect_view();
            let sections = (!sections.is_empty()).then(|| {
                let links = sections.iter().enumerate().map(|(at, (anchor, text))| {
                    let href = at_anchor(&id, Some(anchor.clone()));
                    single(href, text.clone(), at + 1 < sections.len())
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
                <details class="ref-block ref-fold" id=dom_id data-keep=dom_id open=move || open.get()>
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

/// A heading lives in the target, never in the entry that mentions it.
fn destination(way: Way, entry: &Destination) -> String {
    let anchor = match way {
        Way::MentionedIn => entry.anchor.clone(),
        Way::Mentions => None,
    };
    at_anchor(&entry.id, anchor)
}

fn single(href: String, title: String, comma: bool) -> AnyView {
    view! { <li><a href=href>{title}</a>{comma.then_some(",")}</li> }.into_any()
}

/// Offer exactly the entries that contributed to the count. A text search for the title
/// would also match other names and passages in the body.
fn name_link(library: &Library, way: Way, name: &Name, comma: bool) -> AnyView {
    if let [entry] = name.entries.as_slice() {
        return single(destination(way, entry), name.title.clone(), comma);
    }
    let books = name.entries.iter().map(|entry| {
        let book = if entry.revised_by.is_empty() {
            library.entry_row_book(&entry.id)
        } else {
            Some(entry.revised_by.as_str())
        };
        book.and_then(|id| library.source(id))
            .map_or_else(|| "Other".to_string(), |source| source.title.clone())
    });
    let choices = number_repeated(books.collect())
        .into_iter()
        .zip(&name.entries)
        .map(|(book, entry)| {
            let label = format!("{book}, {}", name.title);
            view! { <a href=destination(way, entry) aria-label=label>{book}</a> }
        })
        .collect_view();
    let title = format!("{} ({})", name.title, fmt::count(name.entries.len()));
    view! {
        <li>
            <details class="ref-choices" data-keep=name.entries[0].id.to_string()>
                <summary>
                    {icons::chevron_right("disclosure-chevron")}
                    <span>{title}{comma.then(|| view! { <span aria-hidden="true">","</span> })}</span>
                </summary>
                {choices}
            </details>
        </li>
    }.into_any()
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
        chain: None,
        section: None,
        arch: Default::default(),
    }
    .href()
}

/// A bold label and its names in one running line: `Feats Craft Poppet, Master Craftsman`.
fn run_in(id: String, label: &'static str, names: Vec<AnyView>) -> AnyView {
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
        <details class="backlink-more" data-keep="more" on:toggle=move |event| {
            let open = event
                .target()
                .and_then(|target| target.dyn_into::<web_sys::HtmlDetailsElement>().ok())
                .is_some_and(|details| details.open());
            // `set` notifies even for an equal value, and the rows must not render twice for
            // one opening (they may be a view that is replaced when rendered again).
            if open != opened.get_untracked() {
                opened.set(open);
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
    fn only_outgoing_links_take_their_destination_to_a_heading() {
        let entry = Destination {
            id: id("ref/rule/overview"),
            anchor: Some("casting".into()),
            revised_by: String::new(),
        };
        assert_eq!(
            destination(Way::MentionedIn, &entry),
            "#/entry/ref/rule/overview?a=casting"
        );
        assert_eq!(
            destination(Way::Mentions, &entry),
            "#/entry/ref/rule/overview"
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
