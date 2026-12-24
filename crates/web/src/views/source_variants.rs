//! Presentation grouping for records that are printings of one rule: the same kind, normalized
//! title and parent (race, class, option group, creature).
//!
//! Records remain independent: every variant keeps its permanent entry id and publication.
use crate::route::Route;
use crate::views::book_tier::PrintingOrder;
use crate::views::icons;
use cast_iron_schema::{EntryId, EntryKind};
use leptos::prelude::*;

/// What an entry belongs to: the race of a racial trait, the class of an archetype, the group of
/// a class option, the creature of an affliction. The key tells two parents apart; the title is
/// what a row prints. An entry with several parents has the keys and the titles joined.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Parent {
    pub key: String,
    pub title: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SourceVariant {
    pub id: EntryId,
    pub title: String,
    pub source: String,
    pub kind: EntryKind,
    pub parent: Option<Parent>,
    /// Where this printing sits among the others of its rule: the order search breaks ties by.
    pub order: PrintingOrder,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SourceGroup {
    pub title: String,
    pub kind: EntryKind,
    pub variants: Vec<SourceVariant>,
}

impl SourceGroup {
    /// The parent the printings share. The fold key includes the parent, so every variant has
    /// the same one.
    pub fn parent(&self) -> Option<&Parent> {
        self.variants.first().and_then(|v| v.parent.as_ref())
    }
}

pub fn normalized_title(title: &str) -> String {
    let mut out = String::with_capacity(title.len());
    push_normalized_title(title, &mut out);
    out
}

/// Appends [`normalized_title`] to `out`. A search folds thousands of titles for each key.
pub fn push_normalized_title(title: &str, out: &mut String) {
    for (index, word) in title.split_whitespace().enumerate() {
        if index > 0 {
            out.push(' ');
        }
        if word.is_ascii() {
            let start = out.len();
            out.push_str(word);
            out[start..].make_ascii_lowercase();
        } else {
            out.push_str(&word.to_lowercase());
        }
    }
}

/// The order in which the printings of one rule are listed: the order search gives equal
/// results, then book title, then id. A fold and the `Other printings` line both sort by it.
pub fn printing_cmp(a: &SourceVariant, b: &SourceVariant) -> std::cmp::Ordering {
    a.order
        .cmp(&b.order)
        .then_with(|| a.source.to_lowercase().cmp(&b.source.to_lowercase()))
        .then_with(|| a.id.cmp(&b.id))
}

/// What makes two entries printings of one rule: the same kind, the same parent and the same
/// normalized title. The browse folds and the `Other printings` line of an entry page both
/// decide with this key, so they cannot disagree. The kind and the parent are one string, so the
/// key keeps the shape it always had.
pub fn fold_key(kind: EntryKind, parent: Option<&Parent>, title: &str) -> (String, String) {
    (
        format!(
            "{}\u{0}{}",
            kind.slug(),
            parent.map_or("", |parent| parent.key.as_str())
        ),
        normalized_title(title),
    )
}

/// True when two titles have the same [`normalized_title`], decided without building either.
/// An entry page asks it about every entry of a kind (about 8,000), so the common case, ASCII
/// titles, allocates nothing. A title with other characters falls back to the exact text, so
/// the answer never differs from comparing the normalized strings.
pub fn same_normalized_title(a: &str, b: &str) -> bool {
    let mut left = a.split_whitespace();
    let mut right = b.split_whitespace();
    loop {
        match (left.next(), right.next()) {
            (None, None) => return true,
            (Some(x), Some(y)) => {
                let same = if x.is_ascii() && y.is_ascii() {
                    x.eq_ignore_ascii_case(y)
                } else {
                    x.to_lowercase() == y.to_lowercase()
                };
                if !same {
                    return false;
                }
            }
            _ => return false,
        }
    }
}

/// Groups identical normalized titles only within the same kind and parent: a fold joins the
/// printings of one rule, never two rules that share a name. Input should already be filtered
/// to active publications; the IDs and source labels are never collapsed.
///
/// A fold lists its printings the way search orders equal results: product line, then the
/// newest printing (undated last), then book title, then id. Its summary takes the spelling of
/// that first printing's title.
pub fn group_variants(entries: Vec<SourceVariant>) -> Vec<SourceGroup> {
    let mut groups: Vec<SourceGroup> = Vec::new();
    let mut positions = std::collections::BTreeMap::<(String, String), usize>::new();
    for entry in entries {
        let key = fold_key(entry.kind, entry.parent.as_ref(), &entry.title);
        if let Some(&position) = positions.get(&key) {
            groups[position].variants.push(entry);
        } else {
            positions.insert(key, groups.len());
            groups.push(SourceGroup {
                title: entry.title.clone(),
                kind: entry.kind,
                variants: vec![entry],
            });
        }
    }
    for group in &mut groups {
        cast_iron_sort::sort_by(&mut group.variants, printing_cmp);
        if let Some(first) = group.variants.first() {
            group.title = first.title.clone();
        }
    }
    groups
}

/// The text of each link in a fold, in order. A link names its book: the list already names the
/// kind. The fold key holds the parent, so every link of a fold shares it and the parent cannot
/// tell two links apart; a last `(n)` keeps any two that read the same apart. `with_kind` keeps
/// `, {Kind}` for a panel that is not a list of one kind.
pub fn variant_labels(variants: &[SourceVariant], with_kind: bool) -> Vec<String> {
    let mut labels: Vec<String> = variants
        .iter()
        .map(|v| {
            if with_kind {
                format!("{}, {}", v.source, v.kind.label())
            } else {
                v.source.clone()
            }
        })
        .collect();
    let repeated: Vec<bool> = labels
        .iter()
        .map(|label| labels.iter().filter(|other| *other == label).count() > 1)
        .collect();
    let mut seen = std::collections::HashMap::<String, usize>::new();
    for (label, repeated) in labels.iter_mut().zip(repeated) {
        if repeated {
            let n = seen.entry(label.clone()).or_default();
            *n += 1;
            *label = format!("{label} ({n})");
        }
    }
    labels
}

/// The prerequisites of a feat under its title: one line, cut with an ellipsis. A screen reader
/// reads the whole text once, after the title, with its name in front; a sighted reader knows it by
/// its place.
pub fn prerequisite_line(text: String) -> AnyView {
    view! {
        <span class="muted row-prereq"><span class="sr-only">"Prerequisites: "</span>{text}</span>
    }
    .into_any()
}

/// The line that every printing shares, or the lines they have one by one when they differ.
fn shared_line(mut lines: Vec<Option<String>>) -> (Option<String>, Vec<Option<String>>) {
    if lines.windows(2).all(|pair| pair[0] == pair[1]) {
        (lines.pop().flatten(), Vec::new())
    } else {
        (None, lines)
    }
}

/// A fold of printings of one rule. `with_kind` keeps the kind in each link, for a panel that
/// is not a list of one kind.
#[component]
pub fn SourceVariants(
    group: SourceGroup,
    #[prop(optional)] with_kind: bool,
    /// The muted line beside the count: what names the rule when other folds share its title,
    /// such as the race. A list that its parent's menu narrows has none.
    #[prop(optional)]
    line: String,
    /// The prerequisite line of each printing, for a fold of feats. One line that every printing
    /// shares sits in the summary; lines that differ sit under their links.
    #[prop(optional)]
    prerequisites: Vec<Option<String>>,
) -> impl IntoView {
    let count = group.variants.len();
    let (rule, title) = fold_key(group.kind, group.parent(), &group.title);
    let keep = format!("{} {title}", rule.replace('\0', " "));
    let (shared, own) = shared_line(prerequisites);
    let items = variant_labels(&group.variants, with_kind)
        .into_iter()
        .zip(&group.variants)
        .enumerate()
        .map(|(i, (label, variant))| {
            let href = Route::entry(variant.id.clone()).href();
            let own = own.get(i).cloned().flatten().map(prerequisite_line);
            view! { <li><a href=href>{label}</a>{own}</li> }
        })
        .collect_view();
    view! {
        <details class="source-variants" data-keep=keep>
            <summary>
                {icons::chevron_right("disclosure-chevron")}{group.title}
                <span class="source-variant-count">{format!(" {}", crate::fmt::pluralize(count, "publication entry", "publication entries"))}</span>
                {(!line.is_empty()).then(|| view! { <span class="muted row-source">{line}</span> })}
                {shared.map(prerequisite_line)}
            </summary>
            <ul>{items}</ul>
        </details>
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn id(s: &str) -> EntryId {
        EntryId::parse(s.to_string()).unwrap()
    }

    fn variant(entry: &str, title: &str, source: &str, kind: EntryKind) -> SourceVariant {
        SourceVariant {
            id: id(entry),
            title: title.into(),
            source: source.into(),
            kind,
            parent: None,
            order: PrintingOrder::UNKNOWN,
        }
    }

    fn ordered(mut v: SourceVariant, rank: u8, newest: u32) -> SourceVariant {
        v.order = PrintingOrder { rank, newest };
        v
    }

    fn of(parent: &str, mut v: SourceVariant) -> SourceVariant {
        v.parent = Some(Parent {
            key: format!("ref/race/{}", parent.to_lowercase()),
            title: parent.into(),
        });
        v
    }

    #[test]
    fn a_fold_shows_one_prerequisite_line_or_one_for_each_printing() {
        let some = |text: &str| Some(text.to_string());
        assert_eq!(shared_line(vec![]), (None, vec![]));
        assert_eq!(shared_line(vec![None, None]), (None, vec![]));
        assert_eq!(
            shared_line(vec![some("Dodge"), some("Dodge")]),
            (some("Dodge"), vec![])
        );
        let differ = vec![some("Dodge"), None];
        assert_eq!(shared_line(differ.clone()), (None, differ));
    }

    #[test]
    fn groups_same_title_and_kind_but_never_cross_kind() {
        let groups = group_variants(vec![
            variant(
                "trait/a",
                "Anatomist",
                "Advanced Player's Guide",
                EntryKind::Trait,
            ),
            variant(
                "trait/b",
                " anatomist ",
                "Ultimate Campaign",
                EntryKind::Trait,
            ),
            variant("feat/c", "Anatomist", "Other", EntryKind::Feat),
        ]);
        assert_eq!(groups.len(), 2);
        assert_eq!(
            groups
                .iter()
                .find(|g| g.kind == EntryKind::Trait)
                .unwrap()
                .variants
                .len(),
            2
        );
    }

    #[test]
    fn the_fold_joins_printings_of_one_parent_and_keeps_other_parents_apart() {
        let kind = EntryKind::RacialTrait;
        let groups = group_variants(vec![
            of(
                "Dwarf",
                variant(
                    "racial-trait/dwarf/attributes",
                    "Attributes",
                    "Core Rulebook",
                    kind,
                ),
            ),
            of(
                "Elf",
                variant(
                    "racial-trait/elf/attributes",
                    "Attributes",
                    "Core Rulebook",
                    kind,
                ),
            ),
            of(
                "Dwarf",
                variant(
                    "racial-trait/dwarf/attributes-2",
                    "Attributes",
                    "Advanced Race Guide",
                    kind,
                ),
            ),
            variant("racial-trait/x/attributes", "Attributes", "Other", kind),
        ]);
        assert_eq!(groups.len(), 3, "dwarf, elf, and the entry with no parent");
        let dwarf = &groups[0];
        assert_eq!(dwarf.variants.len(), 2);
        assert_eq!(dwarf.parent().map(|p| p.title.as_str()), Some("Dwarf"));
        assert_eq!(groups[1].parent().map(|p| p.title.as_str()), Some("Elf"));
        assert!(groups[2].parent().is_none());
    }

    #[test]
    fn an_entry_with_no_parent_still_folds_by_title() {
        let kind = EntryKind::Creature;
        let groups = group_variants(vec![
            variant("monster/a/acolyte", "Acolyte", "Bestiary", kind),
            variant("monster/b/acolyte", "Acolyte", "NPC Codex", kind),
        ]);
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].variants.len(), 2);
    }

    #[test]
    fn a_link_names_its_book_alone_and_the_kind_only_when_asked() {
        let kind = EntryKind::RacialTrait;
        let both = [
            variant("a/x", "Hardy", "Advanced Race Guide", kind),
            variant("a/y", "Hardy", "Core Rulebook", kind),
        ];
        assert_eq!(
            variant_labels(&both, false),
            ["Advanced Race Guide", "Core Rulebook"]
        );
        assert_eq!(
            variant_labels(&both, true),
            [
                "Advanced Race Guide, Racial traits",
                "Core Rulebook, Racial traits"
            ]
        );
    }

    #[test]
    fn two_links_that_read_the_same_get_a_number_and_the_rest_stay_plain() {
        let kind = EntryKind::RacialTrait;
        let fold = [
            of("Dwarf", variant("a/x", "Hardy", "Core Rulebook", kind)),
            of("Dwarf", variant("a/y", "Hardy", "Core Rulebook", kind)),
            of(
                "Dwarf",
                variant("a/z", "Hardy", "Advanced Race Guide", kind),
            ),
        ];
        assert_eq!(
            variant_labels(&fold, false),
            [
                "Core Rulebook (1)",
                "Core Rulebook (2)",
                "Advanced Race Guide"
            ]
        );
    }

    #[test]
    fn a_fold_lists_the_newest_printing_first_and_names_itself_by_it() {
        let kind = EntryKind::Item;
        let groups = group_variants(vec![
            ordered(
                variant("ref/item/tent-apg", "Tent", "Advanced Player's Guide", kind),
                0,
                2,
            ),
            ordered(
                variant("ref/item/tent-core", "tent", "Core Rulebook", kind),
                0,
                1,
            ),
            ordered(
                variant("ref/item/tent-ue", "TENT", "Ultimate Equipment", kind),
                0,
                3,
            ),
        ]);
        assert_eq!(groups.len(), 1);
        let sources: Vec<&str> = groups[0]
            .variants
            .iter()
            .map(|v| v.source.as_str())
            .collect();
        assert_eq!(
            sources,
            [
                "Ultimate Equipment",
                "Advanced Player's Guide",
                "Core Rulebook"
            ]
        );
        assert_eq!(groups[0].title, "TENT", "the first link's spelling");
    }

    #[test]
    fn product_line_beats_recency_and_ties_fall_to_book_title_then_id() {
        let kind = EntryKind::Item;
        let groups = group_variants(vec![
            ordered(variant("ref/item/z", "Rope", "Adventure", kind), 3, 9),
            ordered(variant("ref/item/b", "Rope", "Beta", kind), 0, 4),
            ordered(variant("ref/item/a2", "Rope", "Alpha", kind), 0, 4),
            ordered(variant("ref/item/a1", "Rope", "Alpha", kind), 0, 4),
            ordered(variant("ref/item/u", "Rope", "Aardvark", kind), 0, 0),
        ]);
        let ids: Vec<&str> = groups[0].variants.iter().map(|v| v.id.as_str()).collect();
        assert_eq!(
            ids,
            [
                "ref/item/a1",
                "ref/item/a2",
                "ref/item/b",
                "ref/item/u",
                "ref/item/z"
            ]
        );
    }

    #[test]
    fn the_title_scan_agrees_with_the_normalized_titles() {
        let titles = [
            "Tent",
            " tent ",
            "TENT",
            "Tents",
            "Fire  Bolt",
            "fire bolt",
            "Fire",
            "",
            "   ",
            "Ünïcode Étude",
            "ünïcode étude",
            "ÜNÏCODE ÉTUDE",
            "Odysseus",
            "ODYSSEUΣ",
            "odysseuς",
        ];
        for a in titles {
            for b in titles {
                assert_eq!(
                    same_normalized_title(a, b),
                    normalized_title(a) == normalized_title(b),
                    "{a:?} against {b:?}"
                );
            }
        }
    }

    #[test]
    fn the_fold_key_separates_kind_parent_and_title() {
        let dwarf = Parent {
            key: "ref/race/dwarf".into(),
            title: "Dwarf".into(),
        };
        let key = |kind, parent: Option<&Parent>, title| fold_key(kind, parent, title);
        assert_eq!(
            key(EntryKind::Item, None, " Tent "),
            key(EntryKind::Item, None, "tent")
        );
        assert_ne!(
            key(EntryKind::Item, None, "Tent"),
            key(EntryKind::Feat, None, "Tent")
        );
        assert_ne!(
            key(EntryKind::RacialTrait, Some(&dwarf), "Hardy"),
            key(EntryKind::RacialTrait, None, "Hardy")
        );
    }
}
