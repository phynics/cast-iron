//! Which entries refer to one another: the lines of the `Refers to` and `Mentioned in` panels,
//! and the search limit that a long kind of either panel opens (#1012).
//!
//! The panel and the results page count the same rows, because both take the entries of the
//! active books, show a revision and its base once, and fold matching printings into one
//! row ([`crate::revisions::effective_hits`], [`crate::search_run::fold_key`]).

use crate::graph::Relations;
use crate::library::{Library, Resolution};
use crate::revisions::{self, RevisionView};
use crate::search_run::fold_key;
use crate::views::entry::unique_targets;
use crate::views::related::needs;
use crate::views::source_variants::{normalized_title, same_normalized_title};
use cast_iron_schema::{BacklinkSource, EntryId, EntryKind, RelationKind, RuleEntry};
use cast_iron_search::HitSummary;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

/// The most search results of one kind shown inline. A longer kind is one row that opens a search.
pub const LISTED: usize = 12;

/// Which end of a reference the entries of a search are on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Way {
    /// They refer to the entry.
    Mentions,
    /// The entry refers to them.
    MentionedIn,
}

impl Way {
    pub const ALL: [Way; 2] = [Way::Mentions, Way::MentionedIn];

    /// The key of the pair in a search address.
    pub fn key(self) -> &'static str {
        match self {
            Way::Mentions => "mentions",
            Way::MentionedIn => "mentioned-in",
        }
    }

    /// The label of the limit: `Mentions Fireball`.
    pub fn label(self, title: &str) -> String {
        match self {
            Way::Mentions => format!("Mentions {title}"),
            Way::MentionedIn => format!("Mentioned in {title}"),
        }
    }
}

/// The limit of a search as its address has it. The id is the text of the address: a legacy id
/// resolves on the page, and one that names no entry gives a message, never every entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Linked {
    pub way: Way,
    pub id: String,
}

/// The limit with its entries.
#[derive(Debug, PartialEq, Eq)]
pub struct Limit {
    /// The address, with the id that the catalog has.
    pub linked: Linked,
    pub title: String,
    pub ids: BTreeSet<String>,
}

/// Why an address limits a search to nothing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NoLimit {
    /// The id names no entry of this library.
    Unknown,
    /// The entry has no references in this direction.
    Nothing { title: String },
    /// An older library, which does not say what refers to an entry.
    NoIndex { title: String },
    /// A file of the library cannot be read.
    Failed(crate::library::LibraryError),
}

impl NoLimit {
    pub fn message(&self, way: Way) -> String {
        match self {
            NoLimit::Unknown => "The entry in this link isn't in your library. The link may come \
                                 from another version of Cast Iron."
                .to_string(),
            NoLimit::Nothing { title } => match way {
                Way::Mentions => format!("No entry in your library mentions {title}."),
                Way::MentionedIn => format!("{title} mentions no other entry."),
            },
            NoLimit::NoIndex { title } => {
                format!("This version of the rules library can't list what mentions {title}.")
            }
            NoLimit::Failed(error) => error.reader_message().to_string(),
        }
    }

    /// The title for the label, when the entry is known.
    pub fn title(&self) -> Option<&str> {
        match self {
            NoLimit::Nothing { title } | NoLimit::NoIndex { title } => Some(title),
            NoLimit::Unknown | NoLimit::Failed(_) => None,
        }
    }
}

/// A referring or referenced entry, and the heading that the reference names.
pub type Link = (EntryId, Option<String>);

/// One row per source. The compiler already collapses a source's several anchors; this repeats
/// the rule for a library that an older compiler wrote.
pub fn collapse(sources: &[BacklinkSource]) -> Vec<Link> {
    let mut by_source: BTreeMap<EntryId, Option<String>> = BTreeMap::new();
    for BacklinkSource(source, anchor) in sources {
        match by_source.get_mut(source) {
            Some(existing) => {
                if existing.as_deref() != anchor.as_deref() {
                    *existing = None;
                }
            }
            None => {
                by_source.insert(source.clone(), anchor.clone());
            }
        }
    }
    by_source.into_iter().collect()
}

/// The links whose source entry is in an active book, before either panel filters them. This
/// keeps the "Sections of this page" row in step with the rows of the Mentioned in panel.
pub fn active_links(library: &Library, links: Vec<Link>) -> Vec<Link> {
    keep_active(links, |id| {
        library
            .stub(id)
            .is_some_and(|stub| library.is_stub_active(stub))
    })
}

fn keep_active(links: Vec<Link>, active: impl Fn(&EntryId) -> bool) -> Vec<Link> {
    links.into_iter().filter(|(id, _)| active(id)).collect()
}

/// The sources of a reverse panel whose active book and effective text still refer to the
/// target. A base whose single revised text is in force leaves its old printed-body row to the
/// revision's own row.
pub async fn source_links(library: &Library, links: Vec<Link>) -> Vec<Link> {
    let links = active_links(library, links);
    drop_revised_bases(library, links).await
}

/// Drops the printed-body rows of bases whose single revised text is in force, while keeping
/// inactive rows so a search limit can still reveal them. Removed, merged, competing, and
/// inactive revisions keep the base rows.
async fn drop_revised_bases(library: &Library, links: Vec<Link>) -> Vec<Link> {
    if !links.iter().any(|(id, _)| {
        library
            .stub(id)
            .is_some_and(|stub| stub.kind == EntryKind::Feat)
    }) {
        return links;
    }
    let state = library.revisions().await.ok().flatten();
    keep_revised_bodies(links, state.as_deref().map(|state| state.view()))
}

fn keep_revised_bodies(links: Vec<Link>, view: Option<&RevisionView>) -> Vec<Link> {
    match view {
        Some(view) => links
            .into_iter()
            .filter(|(id, _)| !view.replaces_body(id))
            .collect(),
        None => links,
    }
}

/// What an entry refers to: each target of its links once, without the entry itself and without
/// the parts and archetypes that its relation panels list.
pub fn refers_to(entry: &RuleEntry, relations: Option<&Relations>) -> Vec<Link> {
    let listed: BTreeSet<&EntryId> = relations
        .map(|relations| {
            cast_iron_sort::set_of(
                [RelationKind::Part, RelationKind::Archetype]
                    .into_iter()
                    .flat_map(|kind| relations.sources_of(&entry.id, kind)),
            )
        })
        .unwrap_or_default();
    unique_targets(&entry.links)
        .into_iter()
        .filter(|link| link.target != entry.id && !listed.contains(&link.target))
        .map(|link| (link.target, link.anchor))
        .collect()
}

/// One name of a line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Name {
    pub title: String,
    pub entries: Vec<Destination>,
}

/// An entry under a name, after applying active feat revisions.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Destination {
    pub id: EntryId,
    pub anchor: Option<String>,
    /// Only an effective revision overrides the book the catalog would name.
    pub revised_by: String,
}

/// The references of one kind.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KindNames {
    pub kind: EntryKind,
    /// Search rows, including distinct results that share a display name.
    pub count: usize,
    /// A to Z. Empty when the kind has more than [`LISTED`] results.
    pub names: Vec<Name>,
}

/// The references of a panel by kind: first the kinds with few names, in the order of the kinds,
/// then the long ones, the longest first. `links` are entries of active books.
pub fn by_kind(
    links: Vec<(HitSummary, Option<String>)>,
    revisions: Option<&RevisionView>,
    is_eligible: impl Fn(&str) -> bool,
    version: impl Fn(&str) -> Option<crate::printings::Version>,
) -> Vec<KindNames> {
    // The position of a link stands in `ord`, so its anchor is found again after the rewrite.
    let mut anchors = Vec::with_capacity(links.len());
    let mut hits = Vec::with_capacity(links.len());
    for (mut hit, anchor) in links {
        hit.ord = anchors.len() as u32;
        anchors.push(anchor);
        hits.push(hit);
    }
    if let Some(view) = revisions {
        hits = revisions::effective_hits(hits, view, is_eligible);
    }
    let mut kinds = EntryKind::ALL.map(|kind| (kind, BTreeMap::<String, Name>::new()));
    for hit in hits {
        let (kind, title) = fold_key(&hit.kind, &hit.title, version(&hit.id));
        let Some((_, names)) = kinds.iter_mut().find(|(known, _)| known.slug() == kind) else {
            continue;
        };
        let Ok(id) = EntryId::parse(hit.id) else {
            continue;
        };
        // Once a kind needs a search link, only its result count matters.
        let listed = names.len() <= LISTED;
        let name = names.entry(title).or_insert_with(|| Name {
            title: hit.title,
            entries: Vec::new(),
        });
        if listed {
            name.entries.push(Destination {
                id,
                anchor: anchors[hit.ord as usize].take(),
                revised_by: hit.source,
            });
        }
    }
    let mut out: Vec<KindNames> = kinds
        .into_iter()
        .filter(|(_, names)| !names.is_empty())
        .map(|(kind, names)| KindNames {
            kind,
            count: names.len(),
            names: if names.len() > LISTED {
                Vec::new()
            } else {
                names.into_values().collect()
            },
        })
        .collect();
    for line in &mut out {
        cast_iron_sort::sort_by_cached_key(&mut line.names, |name| normalized_title(&name.title));
        // Distinct results can have the same label. Offer one chooser with all their links.
        line.names.dedup_by(|later, first| {
            if !same_normalized_title(&first.title, &later.title) {
                return false;
            }
            first.entries.append(&mut later.entries);
            true
        });
    }
    cast_iron_sort::sort_by_key(&mut out, |line| {
        if line.names.is_empty() {
            usize::MAX - line.count
        } else {
            0
        }
    });
    out
}

/// The lines of a panel for the books that are active now.
pub async fn lines(library: &Library, links: &[Link]) -> Vec<KindNames> {
    let mut rows = Vec::with_capacity(links.len());
    let mut feats = false;
    for (id, anchor) in links {
        let Some(stub) = library.stub(id).filter(|stub| library.is_stub_active(stub)) else {
            continue;
        };
        feats |= stub.kind == EntryKind::Feat;
        rows.push((
            HitSummary {
                ord: 0,
                id: stub.id.to_string(),
                title: stub.title.clone(),
                kind: stub.kind.slug().to_string(),
                source: String::new(),
                score: 0.0,
            },
            anchor.clone(),
        ));
    }
    // Only a feat has revisions, so another page does not read the relation graph for them.
    let state = if feats {
        library.revisions().await.ok().flatten()
    } else {
        None
    };
    by_kind(
        rows,
        state.as_ref().map(|state| state.view()),
        |id| EntryId::parse(id).is_ok_and(|id| library.is_entry_active(&id)),
        |id| library.printing_version(id, &[]),
    )
}

/// The entries that `linked` limits a search to, whether or not their books are active.
pub async fn limit(library: &Library, linked: &Linked) -> Result<Rc<Limit>, NoLimit> {
    let id = EntryId::parse(linked.id.clone()).map_err(|_| NoLimit::Unknown)?;
    if library.stub(&id).is_none() {
        let _ = library.ensure_aliases().await;
    }
    let id = match library.resolve(&id) {
        Resolution::Canonical(id) | Resolution::Aliased { canonical: id, .. } => id,
        Resolution::Retired { .. } | Resolution::Unknown(_) => return Err(NoLimit::Unknown),
    };
    let title = library
        .stub(&id)
        .map(|stub| stub.title.clone())
        .ok_or(NoLimit::Unknown)?;
    let ids: BTreeSet<String> = match linked.way {
        Way::Mentions => {
            if !library.has_backlinks() {
                return Err(NoLimit::NoIndex { title });
            }
            let sources = library.backlinks(&id).await.map_err(NoLimit::Failed)?;
            let links: Vec<Link> = sources
                .unwrap_or_default()
                .into_iter()
                .map(|BacklinkSource(source, anchor)| (source, anchor))
                .collect();
            let links = drop_revised_bases(library, links).await;
            cast_iron_sort::set_of(links.into_iter().map(|(source, _)| source.to_string()))
        }
        Way::MentionedIn => {
            let (entry, relations) = shown_entry(library, &id).await.map_err(NoLimit::Failed)?;
            cast_iron_sort::set_of(
                refers_to(&entry, relations.as_deref())
                    .into_iter()
                    .map(|(target, _)| target.to_string()),
            )
        }
    };
    if ids.is_empty() {
        return Err(NoLimit::Nothing { title });
    }
    Ok(Rc::new(Limit {
        linked: Linked {
            way: linked.way,
            id: id.to_string(),
        },
        title,
        ids,
    }))
}

/// The entry as its page shows it, with the text of the revision that is in force, and the
/// relation graph that its panels read.
async fn shown_entry(
    library: &Library,
    id: &EntryId,
) -> Result<(RuleEntry, Option<Rc<Relations>>), crate::library::LibraryError> {
    let entry = library.entry(id).await?;
    if !needs(entry.kind).relations {
        return Ok((entry, None));
    }
    let Some(state) = library.revisions().await.ok().flatten() else {
        return Ok((entry, None));
    };
    let view = state.view();
    if view.for_revision(id).is_none()
        && let Some(active) = view.in_force(id).filter(|active| active.is_revised())
    {
        let revision = library.entry(&active.revision).await?;
        return Ok((
            revisions::effective_entry(&entry, &revision),
            Some(state.graph()),
        ));
    }
    Ok((entry, Some(state.graph())))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::search_run::grouped_hits;
    use cast_iron_schema::{RelationEdge, RelationIndex, RelationLabel};

    fn source(id: &str, anchor: Option<&str>) -> BacklinkSource {
        BacklinkSource(EntryId::parse(id).unwrap(), anchor.map(str::to_string))
    }

    fn hit(id: &str, title: &str, kind: EntryKind) -> HitSummary {
        HitSummary {
            ord: 0,
            id: id.into(),
            title: title.into(),
            kind: kind.slug().into(),
            source: String::new(),
            score: 0.0,
        }
    }

    fn plain(hits: Vec<HitSummary>) -> Vec<(HitSummary, Option<String>)> {
        hits.into_iter().map(|hit| (hit, None)).collect()
    }

    #[test]
    fn one_row_per_source_and_several_anchors_drop_the_anchor() {
        let collapsed = collapse(&[
            source("ref/rule/a", Some("one")),
            source("ref/rule/a", Some("two")),
            source("ref/rule/b", Some("one")),
            source("ref/rule/b", Some("one")),
        ]);
        assert_eq!(
            collapsed,
            vec![
                (EntryId::parse("ref/rule/a").unwrap(), None),
                (
                    EntryId::parse("ref/rule/b").unwrap(),
                    Some("one".to_string())
                ),
            ]
        );
    }

    #[test]
    fn inactive_sources_drop_their_section_anchors_too() {
        let link = |id: &str, anchor: Option<&str>| {
            (EntryId::parse(id).unwrap(), anchor.map(str::to_string))
        };
        let links = vec![
            link("ref/rule/active", Some("kept")),
            link("ref/rule/inactive", Some("hidden")),
        ];
        assert_eq!(
            keep_active(links, |id| id.as_str() == "ref/rule/active"),
            vec![link("ref/rule/active", Some("kept"))]
        );
    }

    fn revision_view(
        edges: &[(&str, Option<&str>, &str)],
        active: impl Fn(&str) -> bool,
    ) -> RevisionView {
        let relations = Relations::new(RelationIndex {
            counts: BTreeMap::new(),
            edges: edges
                .iter()
                .map(|(revision, label, base)| {
                    RelationEdge(
                        EntryId::parse(*revision).unwrap(),
                        RelationKind::Revision,
                        EntryId::parse(*base).unwrap(),
                        label.map(|slug| RelationLabel::from_slug(slug).unwrap()),
                    )
                })
                .collect(),
        });
        RevisionView::build(&relations, |id| active(id.as_str()), |_| None)
    }

    fn link(id: &str) -> Link {
        (EntryId::parse(id).unwrap(), None)
    }

    #[test]
    fn a_revised_base_row_yields_to_its_active_revision_row() {
        let view = revision_view(&[("ref/feat/base/eitr", None, "ref/feat/base")], |_| true);
        let links = vec![
            link("ref/feat/base"),
            link("ref/feat/base/eitr"),
            link("ref/rule/other"),
        ];
        assert_eq!(
            keep_revised_bodies(links, Some(&view)),
            vec![link("ref/feat/base/eitr"), link("ref/rule/other")]
        );
    }

    #[test]
    fn removed_merged_competing_and_inactive_revisions_keep_base_rows() {
        for label in [Some("removed"), Some("merged")] {
            let view = revision_view(&[("ref/feat/base/eitr", label, "ref/feat/base")], |_| true);
            let links = vec![link("ref/feat/base"), link("ref/feat/base/eitr")];
            assert_eq!(keep_revised_bodies(links.clone(), Some(&view)), links);
        }
        let competing = revision_view(
            &[
                ("ref/feat/base/a", None, "ref/feat/base"),
                ("ref/feat/base/b", None, "ref/feat/base"),
            ],
            |_| true,
        );
        let links = vec![
            link("ref/feat/base"),
            link("ref/feat/base/a"),
            link("ref/feat/base/b"),
        ];
        assert_eq!(keep_revised_bodies(links.clone(), Some(&competing)), links);
        let inactive = revision_view(&[("ref/feat/base/eitr", None, "ref/feat/base")], |_| false);
        let links = vec![link("ref/feat/base")];
        assert_eq!(keep_revised_bodies(links.clone(), Some(&inactive)), links);
        assert_eq!(keep_revised_bodies(links.clone(), None), links);
    }

    #[test]
    fn short_kinds_are_named_a_to_z_and_long_ones_only_counted() {
        let mut links = plain(
            (0..LISTED + 1)
                .map(|i| {
                    hit(
                        &format!("ref/rule/{i}"),
                        &format!("Rule {i}"),
                        EntryKind::Rule,
                    )
                })
                .chain((0..40).map(|i| {
                    hit(
                        &format!("ref/item/{i}"),
                        &format!("Item {i}"),
                        EntryKind::Item,
                    )
                }))
                .chain((0..LISTED).map(|i| {
                    hit(
                        &format!("ref/trait/{i}"),
                        &format!("Trait {i}"),
                        EntryKind::Trait,
                    )
                }))
                .collect(),
        );
        links.push((hit("ref/feat/z", "zeal", EntryKind::Feat), None));
        links.push((
            hit("ref/feat/a", "Aim", EntryKind::Feat),
            Some("aiming".into()),
        ));
        let lines = by_kind(links, None, |_| true, |_| None);
        let shape: Vec<_> = lines
            .iter()
            .map(|line| (line.kind, line.count, line.names.len()))
            .collect();
        assert_eq!(
            shape,
            [
                (EntryKind::Feat, 2, 2),
                (EntryKind::Trait, LISTED, LISTED),
                (EntryKind::Item, 40, 0),
                (EntryKind::Rule, LISTED + 1, 0),
            ]
        );
        assert_eq!(lines[0].names[0].title, "Aim");
        assert_eq!(
            lines[0].names[0].entries[0].anchor.as_deref(),
            Some("aiming")
        );
        assert_eq!(lines[0].names[1].title, "zeal");
    }

    #[test]
    fn distinct_results_with_one_label_share_a_chooser_but_keep_their_count() {
        let hits = plain(vec![
            hit("ref/rule/a", "Trip", EntryKind::Rule),
            hit("ref/rule/b", "Trip", EntryKind::Rule),
            hit("ref/rule/c", "Trip", EntryKind::Rule),
        ]);
        let lines = by_kind(
            hits,
            None,
            |_| true,
            |id| {
                let family = if id == "ref/rule/c" { 2 } else { 1 };
                Some(crate::printings::Version {
                    family,
                    text: family,
                    rank: (std::cmp::Reverse(None), family),
                })
            },
        );
        assert_eq!(lines[0].count, 2);
        assert_eq!(lines[0].names.len(), 1);
        let links = &lines[0].names[0].entries;
        assert_eq!(links.len(), 3);
        for (link, expected) in links.iter().zip(["ref/rule/a", "ref/rule/b", "ref/rule/c"]) {
            assert_eq!(link.id.as_str(), expected);
        }
    }

    #[test]
    fn the_panel_counts_the_rows_that_the_results_page_shows() {
        // Two printings of one feat, one title in two kinds, and a feat with its revision.
        let hits = vec![
            hit("ref/feat/a", "Alertness", EntryKind::Feat),
            hit("ref/feat/a-2", "alertness ", EntryKind::Feat),
            hit("ref/spell/a", "Alertness", EntryKind::Spell),
            hit("ref/feat/base", "Power Attack", EntryKind::Feat),
            hit(
                "ref/feat/revision",
                "Power Attack (Revised)",
                EntryKind::Feat,
            ),
        ];
        let relations = Relations::new(RelationIndex {
            counts: BTreeMap::new(),
            edges: vec![RelationEdge(
                EntryId::parse("ref/feat/revision").unwrap(),
                RelationKind::Revision,
                EntryId::parse("ref/feat/base").unwrap(),
                None,
            )],
        });
        for active in [true, false] {
            let view = RevisionView::build(&relations, |_| active, |_| None);
            let rows = grouped_hits(
                revisions::effective_hits(hits.clone(), &view, |_| true),
                |_| None,
            );
            let lines = by_kind(plain(hits.clone()), Some(&view), |_| true, |_| None);
            assert_eq!(
                lines.iter().map(|line| line.count).sum::<usize>(),
                rows.len()
            );
            assert_eq!(rows.len(), if active { 3 } else { 4 });
            let alertness = &lines
                .iter()
                .find(|line| line.kind == EntryKind::Feat)
                .unwrap()
                .names[0];
            assert_eq!(alertness.title, "Alertness");
            assert_eq!(
                alertness
                    .entries
                    .iter()
                    .map(|entry| entry.id.as_str())
                    .collect::<Vec<_>>(),
                ["ref/feat/a", "ref/feat/a-2"]
            );
        }
    }

    #[test]
    fn a_limit_that_lists_nothing_says_why() {
        let nothing = NoLimit::Nothing {
            title: "Aim".into(),
        };
        assert_eq!(
            nothing.message(Way::Mentions),
            "No entry in your library mentions Aim."
        );
        assert_eq!(
            nothing.message(Way::MentionedIn),
            "Aim mentions no other entry."
        );
        assert_eq!(nothing.title(), Some("Aim"));
        assert_eq!(NoLimit::Unknown.title(), None);
        assert!(
            NoLimit::Unknown
                .message(Way::Mentions)
                .contains("isn't in your library")
        );
    }
}
