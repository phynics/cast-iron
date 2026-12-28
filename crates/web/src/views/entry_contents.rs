//! The sections of an entry: its index (`views::page_index`), the fallback contents list, and
//! heading-aware search matching.

use crate::class_sections::Section;
use crate::fmt;
use crate::library::{Library, use_library};
use crate::page_index::{Note, Row};
use crate::route::{Route, Stop};
use crate::views::footnotes;
use crate::views::icons;
use crate::views::rich::{keyed_headings, plain_text};
use cast_iron_schema::headings::feature_heads;
use cast_iron_schema::power::split_ability_tag;
use cast_iron_schema::stat_layout;
use cast_iron_schema::{Block, EntryId, EntryKind, FeatureFact, RuleEntry};
use leptos::prelude::*;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Heading {
    pub(super) level: u8,
    pub(crate) title: String,
    pub(crate) anchor: String,
}

pub(crate) fn headings(body: &[Block]) -> Vec<Heading> {
    keyed_headings(body)
        .into_iter()
        .filter_map(|(block, key)| {
            let Block::Heading { level, content, .. } = block else {
                return None;
            };
            // A footnote is not a section: the page shows it in its Notes group.
            if footnotes::is_note_heading(block) {
                return None;
            }
            let key = key?;
            let title = plain_text(content);
            (!title.trim().is_empty()).then_some(Heading {
                level: *level,
                title,
                anchor: key,
            })
        })
        .collect()
}

/// The share picker is flat. Give repeated names their nearest enclosing heading, and
/// number any that still coincide (including siblings). Leave the route keys untouched.
pub(super) fn share_labels(headings: &[Heading]) -> Vec<String> {
    let mut labels = Vec::with_capacity(headings.len());
    for (i, heading) in headings.iter().enumerate() {
        let repeated = headings
            .iter()
            .any(|other| other.title == heading.title && other.anchor != heading.anchor);
        let label = if repeated
            && let Some(parent) = headings[..i].iter().rfind(|h| h.level < heading.level)
        {
            format!("{} › {}", parent.title, heading.title)
        } else {
            heading.title.clone()
        };
        labels.push(label);
    }
    for i in (0..labels.len()).rev() {
        let n = labels[..i].iter().filter(|s| **s == labels[i]).count();
        if n > 0 {
            labels[i] = format!("{} ({})", labels[i], n + 1);
        }
    }
    labels
}

/// A heading that names a publication repeats the entry's attribution, not a section.
fn is_publication_heading(heading: &Heading, publication_titles: &[String]) -> bool {
    let title = heading.title.trim();
    publication_titles
        .iter()
        .any(|publication| publication.trim().eq_ignore_ascii_case(title))
}

/// The keys of the headings that the page does not draw, because the strip of a stat block took
/// all that stood under them.
fn emptied(body: &[Block]) -> Vec<String> {
    if !body
        .iter()
        .any(|block| matches!(block, Block::StatBlock { .. }))
    {
        return Vec::new();
    }
    let layouts = stat_layout::layouts(body);
    let gone = |block: &Block| {
        layouts
            .iter()
            .any(|(index, layout)| layout.draws_nothing() && std::ptr::eq(&body[*index], block))
    };
    keyed_headings(body)
        .into_iter()
        .filter_map(|(block, key)| key.filter(|_| gone(block)))
        .collect()
}

/// Link targets keep even the deepest headings. A stat block may absorb a
/// heading completely, leaving no element for a link to land on.
pub(super) fn destinations(body: &[Block]) -> Vec<Heading> {
    let mut items = headings(body);
    let gone = emptied(body);
    items.retain(|h| !gone.contains(&h.anchor));
    items
}

/// The outline stops: body headings minus publication names and headings without text, and on a
/// very long page minus its deepest levels. The filtered list keeps the renderer's keys, so every
/// remaining link still reaches its heading, and a heading that the list leaves out keeps its
/// address.
fn contents(body: &[Block], publication_titles: &[String]) -> Vec<Heading> {
    limit_depth(
        destinations(body)
            .into_iter()
            .filter(|heading| !is_publication_heading(heading, publication_titles))
            .collect(),
    )
}

/// The most headings the list shows. A list with more drops its deepest level, and the next one,
/// until it fits: Effect Words has 225 headings, and 39 of its links read only `Boost` (#985).
const CONTENTS_MAX: usize = 80;

/// The headings of `items` without the deepest levels of a list that is too long. A cut that
/// leaves fewer than [`CONTENTS_MIN`] headings is not made: the page keeps its list.
fn limit_depth(mut items: Vec<Heading>) -> Vec<Heading> {
    while items.len() > CONTENTS_MAX {
        let deepest = items
            .iter()
            .map(|heading| heading.level)
            .max()
            .unwrap_or_default();
        let shallower = |heading: &&Heading| heading.level < deepest;
        if items.iter().filter(shallower).count() < CONTENTS_MIN {
            break;
        }
        items.retain(|heading| heading.level < deepest);
    }
    items
}

fn words(text: &str) -> Vec<String> {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .map(str::to_lowercase)
        .collect()
}

/// Find the best matching heading key in a typed rule body.
/// Exact heading matches win, then whole-word matches, then headings containing every query token.
#[cfg(test)]
fn matching_heading(body: &[Block], query: &str) -> Option<String> {
    matching_heading_in(&headings(body), query)
}

/// [`matching_heading`] over headings that were read before.
pub(crate) fn matching_heading_in(all: &[Heading], query: &str) -> Option<String> {
    let query = query.trim();
    let query_words = words(query);
    if query_words.is_empty() {
        return None;
    }
    let exact = all
        .iter()
        .find(|heading| heading.title.trim().eq_ignore_ascii_case(query));
    if let Some(heading) = exact {
        return Some(heading.anchor.clone());
    }
    let whole = all.iter().find(|heading| {
        let title_words = words(&heading.title);
        query_words
            .iter()
            .all(|word| title_words.iter().any(|title| title == word))
    });
    whole
        .or_else(|| {
            all.iter().find(|heading| {
                let title_words = words(&heading.title);
                query_words
                    .iter()
                    .all(|word| title_words.iter().any(|title| title.contains(word)))
            })
        })
        .map(|heading| heading.anchor.clone())
}

/// The anchor to scroll to for the `anchor` of an entry route. A search result that matched a
/// class feature of the entry carries the feature's name there (#540), because the results page
/// does not read the entry; the entry page resolves it here, from the entry it loaded. An anchor
/// that already is a listed feature's anchor, or that names no feature, is returned as it is, so
/// an alias that the entry no longer lists opens the entry at the top. In a rule entry every
/// heading is such a name (#974): Search opens `Weapons` at `Flaming Burst`.
pub fn resolve_anchor(entry: &RuleEntry, anchor: &str) -> String {
    let heads = feature_heads(&entry.body, entry.fields.features());
    if heads.iter().any(|head| head.anchor == anchor) {
        return anchor.to_string();
    }
    if let Some(head) = heads.into_iter().find(|head| head.name == anchor) {
        return head.anchor;
    }
    if entry.kind == EntryKind::Rule {
        let all = headings(&entry.body);
        if !all.iter().any(|heading| heading.anchor == anchor)
            && let Some(heading) = all
                .into_iter()
                .find(|heading| heading.title.trim().eq_ignore_ascii_case(anchor.trim()))
        {
            return heading.anchor;
        }
    }
    anchor.to_string()
}

/// The titles of the publications, which are no sections of an entry.
fn publication_titles(library: &Library) -> Vec<String> {
    let titles = library.sources().iter().map(|source| source.title.clone());
    titles.collect()
}

/// The article lists its sections from this many headings on. A listed feature is a heading of
/// the body, so it counts like any other (#540).
const CONTENTS_MIN: usize = 4;

/// The rows of the page's index, in the order of the text (#1185). `None` for an entry with fewer than
/// [`CONTENTS_MIN`] headings. `list` is the heading of the archetype list, with the number of its rows.
pub fn index_rows(
    library: &Library,
    entry: &RuleEntry,
    body: &[Block],
    list: Option<(&str, usize)>,
) -> Option<Vec<Row>> {
    let items = contents(body, &publication_titles(library));
    (items.len() >= CONTENTS_MIN).then(|| {
        let features = entry.fields.features();
        rows_of(&entry.title, items, features, list)
    })
}

/// A heading of the shallowest level is a part, and a deeper one stands one step in under the part
/// before it. A listed feature has its level.
fn rows_of(
    title: &str,
    items: Vec<Heading>,
    features: &[FeatureFact],
    list: Option<(&str, usize)>,
) -> Vec<Row> {
    let top = items.iter().map(|heading| heading.level).min();
    let mut rows = vec![Row::part(None, title, None)];
    let mut in_part = false;
    for heading in items {
        in_part |= Some(heading.level) == top;
        let level = features
            .iter()
            .find(|fact| fact.anchor == heading.anchor)
            .and_then(|fact| fact.level)
            .filter(|level| *level > 0);
        let (name, tag) = match split_ability_tag(heading.title.trim()) {
            (name, Some(tag)) if !name.trim().is_empty() => (name.trim(), Some(tag.to_string())),
            _ => (heading.title.trim(), None),
        };
        let count = list.filter(|(key, _)| *key == heading.anchor);
        rows.push(Row {
            name: name.to_string(),
            tag,
            note: match count {
                Some((_, count)) => Some(Note::Count(fmt::count(count))),
                None => level.map(Note::Level),
            },
            nested: in_part && Some(heading.level) != top,
            chosen: false,
            stop: Some(match count {
                Some(_) => Stop::Section(Section::Archetypes),
                None => Stop::Anchor(heading.anchor),
            }),
        });
    }
    rows
}

/// A link to an anchor of the entry that is open. A plain click on the page's own address scrolls
/// without navigating; any other click, and a click with a modifier, follows the link.
#[component]
pub fn JumpLink(
    id: EntryId,
    anchor: String,
    book: Option<String>,
    children: Children,
) -> impl IntoView {
    let current = crate::route::use_route();
    let target = Route::Entry {
        id,
        anchor: Some(anchor.clone()),
        book,
        chain: current.with_untracked(Route::chain),
        section: None,
        arch: Default::default(),
    };
    let href = target.href();
    view! { <a href=href on:click=move |event: leptos::ev::MouseEvent| {
        if event.button() == 0 && !event.ctrl_key() && !event.meta_key() && !event.shift_key() && !event.alt_key() && current.get_untracked() == target {
            event.prevent_default();
            crate::route::scroll_to_anchor(&anchor);
        }
    }>{children()}</a> }
}

/// Show a compact disclosure only when the article has enough sections to benefit from it.
#[component]
pub fn ArticleContents(body: Vec<Block>, id: EntryId) -> impl IntoView {
    let items = contents(&body, &publication_titles(&use_library()));
    if items.len() < CONTENTS_MIN {
        return ().into_any();
    }
    let current = crate::route::use_route();
    let book = match current.get_untracked() {
        Route::Entry { book, .. } => book,
        _ => None,
    };
    let links = items
        .into_iter()
        .map(|heading| {
            let class = format!("contents-level-{}", heading.level.clamp(2, 6));
            view! { <li class=class><JumpLink id=id.clone() anchor=heading.anchor book=book.clone()>{heading.title}</JumpLink></li> }
        })
        .collect_view();
    view! {
        <details class="article-contents" data-keep="contents">
            <summary>{icons::chevron_right("disclosure-chevron")}"On this page"</summary>
            <nav aria-label="Article contents"><ol>{links}</ol></nav>
        </details>
    }
    .into_any()
}

#[cfg(test)]
mod tests {
    use super::*;
    use cast_iron_schema::Inline;

    fn h(level: u8, title: &str, anchor: &str) -> Block {
        Block::Heading {
            level,
            anchor: Some(anchor.into()),
            content: vec![Inline::text(title)],
        }
    }

    #[test]
    fn matching_prefers_exact_then_whole_words_and_skips_empty_or_missing() {
        let body = vec![
            h(2, "Greater Grapple", "greater"),
            h(3, "Grapple", "grapple"),
        ];
        assert_eq!(
            matching_heading(&body, "grapple").as_deref(),
            Some("grapple")
        );
        assert_eq!(
            matching_heading(&body, "greater grapple").as_deref(),
            Some("greater")
        );
        assert_eq!(matching_heading(&body, "   "), None);
        assert_eq!(matching_heading(&body, "unrelated"), None);
    }

    #[test]
    fn fallback_uses_the_renderer_heading_key_and_deduplicates_anchors() {
        let body = vec![
            Block::Heading {
                level: 2,
                anchor: None,
                content: vec![Inline::text("Grapple")],
            },
            h(2, "Other", "other"),
            h(2, "Duplicate", "other"),
        ];
        assert_eq!(
            matching_heading(&body, "grapple").as_deref(),
            Some("sec-grapple")
        );
        assert_eq!(
            matching_heading(&body, "duplicate").as_deref(),
            Some("other-2")
        );
    }

    #[test]
    fn publication_titles_do_not_become_article_contents() {
        let body = vec![
            h(2, "Advanced Player's Guide", "apg"),
            h(2, "Class Features", "features"),
            h(3, "Blood of Shadows", "blood"),
            h(2, "Archetypes", "archetypes"),
        ];
        let titles = [
            "Advanced Player's Guide".to_string(),
            "Blood of Shadows".to_string(),
        ];
        let found = contents(&body, &titles);
        assert_eq!(
            found
                .iter()
                .map(|heading| heading.title.as_str())
                .collect::<Vec<_>>(),
            ["Class Features", "Archetypes"]
        );
        // Matching ignores case and surrounding spaces.
        assert!(contents(&[h(2, "  blood of shadows ", "b")], &titles).is_empty());
        // With no publication list the outline is unchanged.
        assert_eq!(contents(&body, &[]).len(), 4);
    }

    #[test]
    fn a_heading_whose_rows_moved_into_the_strip_is_no_section() {
        let stats = |rows: &[(&str, &str)]| Block::StatBlock {
            title: None,
            rows: rows
                .iter()
                .map(|(label, value)| cast_iron_schema::StatRow {
                    label: (*label).into(),
                    value: vec![Inline::text(*value)],
                })
                .collect(),
        };
        let body = vec![
            stats(&[("CR", "1"), ("Init", "+0")]),
            h(3, "Defense", "defense"),
            stats(&[("AC", "10"), ("hp", "13"), ("Fort", "+1")]),
            h(3, "Offense", "offense"),
            stats(&[("Speed", "30 ft.")]),
        ];
        let titles: Vec<String> = contents(&body, &[]).into_iter().map(|h| h.title).collect();
        assert_eq!(titles, ["Offense"]);
        // Its address stays, so a saved link to it still opens the statistics.
        assert_eq!(headings(&body)[0].anchor, "defense");
    }

    #[test]
    fn a_very_long_contents_list_drops_its_deepest_levels() {
        // Ten groups of ten words, and a `Boost` under each word: only the groups fit.
        let mut body = Vec::new();
        for group in 0..10 {
            body.push(h(2, &format!("Group {group}"), &format!("g{group}")));
            for word in 0..10 {
                let anchor = format!("g{group}-w{word}");
                body.push(h(3, &format!("Word {word}"), &anchor));
                body.push(h(4, "Boost", &format!("{anchor}-boost")));
            }
        }
        let found = contents(&body, &[]);
        assert_eq!(found.len(), 10);
        assert!(found.iter().all(|heading| heading.level == 2));
        // The links keep the keys of the page, and a heading that is left out keeps its own.
        assert_eq!(found[9].anchor, "g9");
        assert_eq!(headings(&body).len(), 210);
        // The list cuts no more than it must: 7 groups with their words are 77 headings.
        assert_eq!(contents(&body[..147], &[]).len(), 77);
        // A list that fits keeps every level.
        assert_eq!(contents(&body[..21], &[]).len(), 21);
        // A page with one level has nothing to drop, and two headings are no list.
        let flat: Vec<Block> = (0..100)
            .map(|n| h(3, &format!("Section {n}"), &format!("s{n}")))
            .collect();
        assert_eq!(contents(&flat, &[]).len(), 100);
        let mut lopsided = vec![h(2, "One", "one"), h(2, "Two", "two")];
        lopsided.extend(flat);
        assert_eq!(contents(&lopsided, &[]).len(), 102);
    }

    #[test]
    fn listed_features_count_as_headings_of_the_contents_list() {
        // Two sections and two features: four headings list the page, and a feature keeps its
        // anchor, its printed name and its place (#540).
        let body = vec![
            h(2, "Class Skills", "skills"),
            h(3, "Shattering Strike (Ex)", "shattering-strike"),
            h(3, "Piledriver (Ex)", "piledriver"),
            h(2, "Alternate Racial Traits", "traits"),
        ];
        let found = contents(&body, &[]);
        assert_eq!(found[1].anchor, "shattering-strike");
        assert_eq!(found[1].title, "Shattering Strike (Ex)");
    }

    #[test]
    fn the_index_has_parts_and_one_step_of_subheadings_with_tags_and_levels() {
        let body = vec![
            h(3, "Details", "details"),
            h(2, "Trick Shot (Su)", "trick-shot"),
            h(3, "Range", "range"),
            h(4, "Bows", "bows"),
            h(2, "Archetypes", "archetypes"),
        ];
        let features = [FeatureFact {
            anchor: "trick-shot".into(),
            level: Some(11),
        }];
        let rows = rows_of(
            "Zen Archer",
            contents(&body, &[]),
            &features,
            Some(("archetypes", 20)),
        );
        let drawn: Vec<(String, bool)> =
            rows.iter().map(|row| (row.printed(), row.nested)).collect();
        let row = |name: &str, nested| (name.to_string(), nested);
        assert_eq!(
            drawn,
            [
                row("Zen Archer", false),
                // No part stands before it, so it is one itself.
                row("Details", false),
                row("Trick Shot (Su)", false),
                row("Range", true),
                row("Bows", true),
                row("Archetypes", false),
            ]
        );
        assert_eq!(rows[2].tag.as_deref(), Some("(Su)"));
        assert_eq!(rows[2].note, Some(Note::Level(11)));
        assert_eq!(rows[5].stop, Some(Stop::Section(Section::Archetypes)));
        assert_eq!(rows[5].note, Some(Note::Count("20".into())));
    }

    #[test]
    fn a_feature_name_in_the_anchor_resolves_to_the_feature_that_prints_it() {
        use cast_iron_schema::{ArchetypeFields, FeatureFact, Provenance, TypedFields};
        let entry = RuleEntry {
            id: EntryId::parse("ref/arc-fighter/two-handed-fighter").unwrap(),
            kind: EntryKind::Archetype,
            title: "Two-Handed Fighter".into(),
            aon: None,
            source_ids: vec![],
            sources: vec![],
            expanded_in: vec![],
            stat_sets: vec![],
            stat_terms: vec![],
            section: vec![],
            parent: None,
            body: vec![
                h(2, "Shattering Strike (Ex)", "shattering-strike"),
                h(2, "Piledriver (Ex)", "piledriver"),
            ],
            fields: TypedFields::Archetype(ArchetypeFields {
                features: vec![FeatureFact {
                    anchor: "shattering-strike".into(),
                    level: Some(2),
                }],
                ..Default::default()
            }),
            tags: vec![],
            race_group: None,
            affliction: None,
            trap: None,
            weapon: None,
            armor: None,
            price_cp: None,
            links: vec![],
            provenance: Vec::<Provenance>::new(),
            license_refs: vec![],
            relations: vec![],
        };
        assert_eq!(
            resolve_anchor(&entry, "Shattering Strike"),
            "shattering-strike"
        );
        // A real anchor stays. A heading that the data does not list is not a feature, and a
        // printed name with its tag is not the alias: both stay as written.
        assert_eq!(
            resolve_anchor(&entry, "shattering-strike"),
            "shattering-strike"
        );
        assert_eq!(resolve_anchor(&entry, "Piledriver"), "Piledriver");
        assert_eq!(
            resolve_anchor(&entry, "Shattering Strike (Ex)"),
            "Shattering Strike (Ex)"
        );

        // Every heading of a rule is a name that a search result can carry (#974).
        let mut rule = entry;
        rule.kind = EntryKind::Rule;
        rule.fields = TypedFields::None;
        assert_eq!(resolve_anchor(&rule, "Piledriver (Ex)"), "piledriver");
        assert_eq!(resolve_anchor(&rule, "piledriver"), "piledriver");
        assert_eq!(resolve_anchor(&rule, "Gone"), "Gone");
    }

    #[test]
    fn duplicate_headings_both_appear_in_the_contents_with_distinct_keys() {
        let body = vec![
            Block::Heading {
                level: 2,
                anchor: None,
                content: vec![Inline::text("Grapple")],
            },
            h(2, "Other", "other"),
            Block::Heading {
                level: 3,
                anchor: None,
                content: vec![Inline::text("Grapple")],
            },
        ];
        let found = headings(&body);
        assert_eq!(found.len(), 3);
        assert_eq!(found[0].anchor, "sec-grapple");
        assert_eq!(found[2].anchor, "sec-grapple-2");
        assert_eq!(found[2].title, "Grapple");
        assert_eq!(
            share_labels(&found),
            ["Grapple", "Other", "Other › Grapple"]
        );
    }

    #[test]
    fn repeated_siblings_in_the_share_picker_keep_their_order() {
        let found = headings(&[
            h(2, "Part", "part"),
            h(4, "Bonus", "bonus"),
            h(4, "Bonus", "bonus-2"),
            h(4, "Bonus", "bonus-3"),
        ]);
        assert_eq!(
            share_labels(&found),
            [
                "Part",
                "Part › Bonus",
                "Part › Bonus (2)",
                "Part › Bonus (3)"
            ]
        );
    }
}
