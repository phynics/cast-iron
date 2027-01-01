//! Search: query box, live ranked results, kind/source/facet filters. The route holds the whole
//! state, so a search is deep-linkable and back works. Typing replaces the history entry after
//! a short pause; a choice of a kind or a filter pushes one. The field itself is in the frame of
//! the app ([`crate::views::search_field`]).

use crate::facets::{drop_unindexed, facet_fields_for, facet_label, prune_facets};
use crate::fmt;
use crate::focus_guard::{FocusTicket, Verdict};
use crate::js;
use crate::library::use_library;
use crate::linked::{self, Limit, Linked, NoLimit};
use crate::route::{self, Route, navigate, replace, use_route};
use crate::search_run::{
    Found, Options, RunCache, SearchHit, find, materialize_search_hits, next_hits, section_rows,
};
use crate::ui_language::{UiLanguage, use_ui_language};
use crate::views::book_series::adventure_sections;
use crate::views::book_tier::Tier;
use crate::views::categories as menus;
use crate::views::discovery_language::label as ui_label;
use crate::views::discovery_language::{facet as ui_facet, translate as ui_text};
use crate::views::filter_menu::{
    FilterMenuButton, MenuSpec, MenuState, MultiFilterMenuPanel, MultiOption, button_id,
    focus_without_scroll, multi_trigger_text, one_open, panel_id,
};
use crate::views::icons;
use crate::views::list_controls::{LIST_ID, strip_frame};
use crate::views::scope::Scope;
use crate::views::search_field::{Wired, use_search_field};
use crate::views::search_start::SearchStart;
use crate::views::tool::{Sheets, on};
use crate::views::util::{
    addon_name, kind_and_book, kind_name, local_resource, scroll_nearest, set_title, typing_pause,
};
use cast_iron_schema::{EntryId, EntryKind, SourceInfo, SpellLists};
use cast_iron_search::{
    FilterCounts, Filters, Hit, HitSummary, Query, SearchIndex, Snippet, normalize,
};
use leptos::prelude::*;
use leptos::task::spawn_local;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;
use wasm_bindgen::JsCast;

const PAGE: usize = 50;
/// How long after a choice of a publication its results can still move its box.
const TICK_SETTLES_MS: f64 = 3000.0;
/// How long after the last key a search starts, unless searches are fast or the text is one letter.
const DEBOUNCE_MS: u32 = 80;
/// The pause while searches are fast. A held key repeats faster than this, so it runs one search,
/// and writes one address: Safari refuses more than 100 in 30 seconds.
const FAST_DEBOUNCE_MS: u32 = 40;
/// The pause after a text of one letter. Its search is the slowest, because the letter starts words of
/// most entries, and the next letter usually follows.
pub const ONE_LETTER_MS: u32 = 250;
/// How long the rows stand before the rules among them are read. A search before that reads none.
const RULE_NOTES_MS: u32 = 250;
/// How long the count stands still before a screen reader hears it.
const ANNOUNCE_MS: u32 = 700;
/// Publications shown before the reader asks for the rest.
const PUBLICATION_TOP: usize = 12;

// ---- pure helpers -----------------------------------------------------------------------

/// Splits `text` into `(start, end, highlighted)` pieces from byte ranges. Ranges that are out
/// of bounds or not on character boundaries are ignored; overlapping ranges merge.
pub fn highlight_segments(text: &str, ranges: &[(usize, usize)]) -> Vec<(usize, usize, bool)> {
    let mut valid: Vec<(usize, usize)> = ranges
        .iter()
        .copied()
        .filter(|&(a, b)| {
            a < b && b <= text.len() && text.is_char_boundary(a) && text.is_char_boundary(b)
        })
        .collect();
    cast_iron_sort::sort(&mut valid);
    let mut merged: Vec<(usize, usize)> = Vec::new();
    for (a, b) in valid {
        match merged.last_mut() {
            Some(last) if a <= last.1 => last.1 = last.1.max(b),
            _ => merged.push((a, b)),
        }
    }
    let mut out = Vec::new();
    let mut at = 0;
    for (a, b) in merged {
        if a > at {
            out.push((at, a, false));
        }
        out.push((a, b, true));
        at = b;
    }
    if at < text.len() {
        out.push((at, text.len(), false));
    }
    out
}

pub fn toggled<T: PartialEq + Clone>(list: &[T], item: &T) -> Vec<T> {
    if list.contains(item) {
        list.iter().filter(|x| *x != item).cloned().collect()
    } else {
        let mut next = list.to_vec();
        next.push(item.clone());
        next
    }
}

/// The count a chip shows: the latest result's, or `total` until the first result arrives.
fn chip_count(
    counts: RwSignal<Option<FilterCounts>>,
    total: usize,
    pick: impl Fn(&FilterCounts) -> u32,
) -> usize {
    counts.with(|c| c.as_ref().map_or(total, |c| pick(c) as usize))
}

/// The menu of a facet field and the noun its row counts name: `CR 10, 4 creatures`. The specs of
/// the list pages are reused, so the words match; a field that no list page filters has its own.
/// A search can be of several kinds, so a group names its kind (`Creature type`). [`menu_name`] is the
/// short one.
fn facet_menu_spec(field: &str) -> Option<(MenuSpec, (&'static str, &'static str))> {
    const SPELLS: (&str, &str) = ("spell", "spells");
    const CREATURES: (&str, &str) = ("creature", "creatures");
    const ITEMS: (&str, &str) = ("item", "items");
    const DEITIES: (&str, &str) = ("deity", "deities");
    // The list label of a list-page menu is its kind-scoped name: `Creature type`.
    let scoped = |spec: MenuSpec| MenuSpec {
        group: spec.list_label,
        ..spec
    };
    Some(match field {
        "school" => (menus::SCHOOL_MENU, SPELLS),
        "class" => (menus::SPELL_CLASS_MENU, SPELLS),
        "spell_level" => (menus::SPELL_LEVEL_MENU, SPELLS),
        "feat_type" => (scoped(menus::FEAT_TYPE_MENU), ("feat", "feats")),
        "creature_type" => (scoped(menus::CREATURE_TYPE_MENU), CREATURES),
        "cr" => (menus::CR_MENU, CREATURES),
        "creature_group" => (scoped(menus::CREATURE_GROUP_MENU), CREATURES),
        "size" => (menus::CREATURE_SIZE_MENU, CREATURES),
        "alignment" => (menus::CREATURE_ALIGNMENT_MENU, CREATURES),
        "creature_subtype" => (menus::CREATURE_SUBTYPE_MENU, CREATURES),
        "item_category" => (scoped(menus::ITEM_CATEGORY_MENU), ITEMS),
        "slot" => (menus::ITEM_SLOT_MENU, ITEMS),
        "race_group" => (scoped(menus::RACE_GROUP_MENU), ("race", "races")),
        "class_type" => (menus::SEARCH_CLASS_TYPE_MENU, ("class", "classes")),
        "trait_category" => (scoped(menus::TRAIT_CATEGORY_MENU), ("trait", "traits")),
        "archetype_class" => (
            scoped(menus::ARCHETYPE_CLASS_MENU),
            ("archetype", "archetypes"),
        ),
        "group" => (
            menus::CLASS_OPTION_GROUP_MENU,
            ("class option", "class options"),
        ),
        "racial_trait_race" => (
            menus::RACIAL_TRAIT_RACE_MENU,
            ("racial trait", "racial traits"),
        ),
        "affliction_type" => (
            scoped(menus::AFFLICTION_TYPE_MENU),
            ("affliction", "afflictions"),
        ),
        "price_band" => (menus::ITEM_PRICE_MENU, ITEMS),
        "affliction_save" => (menus::AFFLICTION_SAVE_MENU, ("affliction", "afflictions")),
        "trap_type" => (scoped(menus::TRAP_TYPE_MENU), ("trap", "traps")),
        "deity_alignment" => (scoped(menus::DEITY_ALIGNMENT_MENU), DEITIES),
        "domain" => (scoped(menus::DEITY_DOMAIN_MENU), DEITIES),
        "pantheon" => (menus::PANTHEON_MENU, DEITIES),
        "template_type" => (scoped(menus::TEMPLATE_TYPE_MENU), ("template", "templates")),
        "template_cr" => (scoped(menus::TEMPLATE_CR_MENU), ("template", "templates")),
        _ => return None,
    })
}

/// The name of a menu while one kind is chosen: the strip says which, so `Spell level` is `Level`.
fn menu_name(spec: &MenuSpec) -> &'static str {
    match spec.field {
        "spell_level" => "Level",
        "class" | "archetype_class" => "Class",
        "feat_type" | "class_type" | "creature_type" | "affliction_type" | "trap_type"
        | "template_type" => "Type",
        "item_category" | "trait_category" => "Category",
        "race_group" => "Group",
        _ => spec.group,
    }
}

/// What the button of a menu says: `Level: All levels`, `Level 3`, `Level: 2 chosen`.
fn menu_text(language: UiLanguage, spec: &MenuSpec, labels: &[String]) -> String {
    let text = multi_trigger_text(language, spec, labels);
    match labels {
        [] => text,
        _ if labels.len() > 1
            && (spec.field != "cr" || crate::rating::range_label(labels).is_none()) =>
        {
            text
        }
        _ => text.replacen(": ", " ", 1),
    }
}

/// `facets` with the values of `field` replaced by `values`, in the order given. The other
/// fields keep their place; the field's values go last.
fn set_field_values(
    facets: &[(String, String)],
    field: &str,
    values: &[String],
) -> Vec<(String, String)> {
    let mut next: Vec<(String, String)> = facets
        .iter()
        .filter(|(name, _)| name != field)
        .cloned()
        .collect();
    next.extend(
        values
            .iter()
            .map(|value| (field.to_string(), value.clone())),
    );
    next
}

/// The accessible name of a chip with its count.
fn chip_name(language: UiLanguage, label: &str, count: usize) -> String {
    format!(
        "{label}, {}",
        fmt::pluralize(
            count,
            ui_text(language, "entry"),
            ui_text(language, "entries")
        )
    )
}

/// The publications a reader can see, grouped by product-line tier, and the counts for the
/// controls around them.
///
/// A publication with no match is absent unless it is already selected, so it can be cleared.
/// Groups follow [`Tier::ALL`]: Rulebooks first. A tier with no result and no selection is
/// absent; every other tier is present, even when none of its chips fit the budget, so its
/// heading can say how many publications it holds.
///
/// The first page spends a budget of [`PUBLICATION_TOP`] chips in group order. Selected
/// publications are always listed and spend the budget first; the rest are listed group by
/// group, so a Rulebook is never hidden while a lower-tier publication that nobody chose shows.
/// A tier that is collapsed by default (Adventures) takes no budget: its chips would sit in a
/// closed disclosure. Every tier but Rulebooks is a disclosure. A reader who opens one, or asks
/// for all publications, or types in the name box, gets all of that tier's publications; those
/// do not spend the budget. A group's count is the publications with results that it holds.
/// Inside a group the order is selected first, then results by count, then title.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
struct PublicationPage {
    groups: Vec<PublicationGroup>,
    /// Publications with at least one match for the current query and filters.
    with_results: usize,
    /// Listed publications with at least one match inside a group that is open. A chip in a
    /// closed disclosure is not visible, so it is not counted.
    shown_with_results: usize,
    /// Publications with results that are not visible, while the reader has not asked for all.
    more: usize,
    /// Publications with results whose title matches the name box.
    matches: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct PublicationGroup {
    tier: Tier,
    /// The chips to mount, in tab order.
    ids: Vec<String>,
    /// Publications in this tier with at least one match: the count the heading shows.
    with_results: usize,
    /// How many of those are in [`PublicationGroup::ids`].
    listed_with_results: usize,
    /// The group holds a selected publication, so it must be open.
    holds_selected: bool,
    /// Whether the chips are visible: always for Rulebooks, otherwise the disclosure's state.
    open: bool,
    /// The Adventures group splits its chips by series line (#159). Empty for every other
    /// tier, which lists one flat group.
    series: Vec<PublicationSeriesGroup>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct PublicationSeriesGroup {
    label: String,
    ids: Vec<String>,
}

impl PublicationGroup {
    /// Publications with results that a reader can see in this group right now.
    fn shown_with_results(&self) -> usize {
        if self.open {
            self.listed_with_results
        } else {
            0
        }
    }

    /// The heading: the tier and how many publications with results it holds. An open group
    /// that lists only some of them says so, so the number never claims chips that are absent.
    fn heading(&self, language: UiLanguage) -> String {
        let label = ui_text(language, self.tier.label());
        if self.open && self.listed_with_results < self.with_results {
            format!(
                "{label} ({} {} {})",
                self.listed_with_results,
                language.text("of", "von"),
                self.with_results
            )
        } else {
            format!("{label} ({})", self.with_results)
        }
    }
}

impl PublicationPage {
    /// Every mounted publication id in the order a reader tabs through them.
    #[cfg(test)]
    fn ids(&self) -> Vec<&str> {
        self.groups
            .iter()
            .flat_map(|group| group.ids.iter().map(String::as_str))
            .collect()
    }

    fn group(&self, tier: Tier) -> Option<&PublicationGroup> {
        self.groups.iter().find(|group| group.tier == tier)
    }
}

/// What a disclosure's toggle event does with the reader's answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ToggleAction {
    /// The tier is forced open by a selection or the name box: reopen it, record nothing.
    ForceOpen,
    /// Store the reader's answer.
    Record(bool),
    /// The event agrees with the page already; nothing to store.
    Ignore,
}

/// A selection or a non-empty name box forces its tier open, so a close click on such a tier is
/// not the reader's choice: it is answered by reopening the tier and recording nothing. This
/// keeps the answer the reader gave before the force, which clearing the box restores.
fn publication_toggle_action(
    holds_selected: bool,
    name_box: bool,
    open_now: bool,
    open_after_click: bool,
) -> ToggleAction {
    if (holds_selected || name_box) && !open_after_click {
        ToggleAction::ForceOpen
    } else if open_after_click != open_now {
        ToggleAction::Record(open_after_click)
    } else {
        ToggleAction::Ignore
    }
}

/// Splits listed Adventures chips the way the Books tier does: Adventure Paths by name,
/// Modules in one group, Society by season, and the publications with no series last. Only the
/// ids already listed for the tier appear, and every one of them appears once.
fn publication_series_groups(
    sources: &[SourceInfo],
    ids: &[String],
) -> Vec<PublicationSeriesGroup> {
    let books: Vec<&SourceInfo> = ids
        .iter()
        .filter_map(|id| sources.iter().find(|source| &source.id == id))
        .collect();
    let sections = adventure_sections(&books);
    let selected = |indices: &[usize]| -> Vec<String> {
        indices
            .iter()
            .map(|&index| books[index].id.clone())
            .collect()
    };
    let mut groups = Vec::new();
    for group in &sections.paths {
        groups.push(PublicationSeriesGroup {
            label: group.name.clone(),
            ids: selected(&group.books),
        });
    }
    if !sections.modules.is_empty() {
        groups.push(PublicationSeriesGroup {
            label: "Modules".to_string(),
            ids: selected(&sections.modules),
        });
    }
    for group in &sections.seasons {
        groups.push(PublicationSeriesGroup {
            label: format!("Season {}", group.season),
            ids: selected(&group.books),
        });
    }
    if !sections.other.is_empty() {
        groups.push(PublicationSeriesGroup {
            label: "Other".to_string(),
            ids: selected(&sections.other),
        });
    }
    groups
}

/// `choices` holds the reader's own open (`true`) or closed (`false`) answer per tier. A
/// selected publication forces its tier open, so a chosen filter is never hidden, and so does a
/// non-empty name box, so its matches are seen. Otherwise the reader's answer applies, then the
/// default: open when the tier has chips and is not collapsed by default. "Show all" opens a
/// collapsed-by-default tier too, because it lists everything. A page whose only results are in
/// one collapsed tier opens that tier and spends the budget on it, because a page of closed
/// headings looks empty (#142). Adventures and third-party books are the collapsed tiers.
fn publication_page(
    sources: &[SourceInfo],
    selected: &[String],
    count_of: impl Fn(&str) -> usize,
    filter: &str,
    show_all: bool,
    choices: &BTreeMap<Tier, bool>,
) -> PublicationPage {
    let filter = normalize(filter);
    let selected_set: BTreeSet<&str> = cast_iron_sort::set_of(selected.iter().map(String::as_str));
    let mut with_results = 0usize;
    let mut matches = 0;
    let mut tiers = BTreeSet::new();
    let mut candidates = Vec::new();
    for source in sources {
        let count = count_of(&source.id);
        let pinned = selected_set.contains(source.id.as_str());
        if count == 0 && !pinned {
            continue;
        }
        let tier = Tier::of(source);
        let matched =
            count > 0 && (filter.is_empty() || normalize(&source.title).contains(&filter));
        if count > 0 {
            with_results += 1;
            tiers.insert(tier);
            matches += usize::from(matched);
        }
        if pinned || matched {
            candidates.push((tier, source, count, pinned, matched));
        }
    }
    let only_tier = tiers.first().copied().filter(|_| tiers.len() == 1);
    let name_box = !filter.is_empty();
    // A name box is an explicit request to see every match. So is "Show all publications".
    let unlimited = show_all || name_box;
    // A tier lists every publication when asked: by the reader opening its disclosure, or by
    // one of the page-wide requests above. Rulebooks have no disclosure.
    let expanded = |tier: Tier| {
        unlimited || (tier.is_disclosure() && choices.get(&tier).copied() == Some(true))
    };
    // A single collapsed tier with results opens and spends the budget, unless the reader
    // closed it.
    let one_tier_default = only_tier
        .filter(|tier| tier.collapsed_by_default())
        .filter(|tier| choices.get(tier).copied() != Some(false));
    let takes_budget = |tier: Tier| !tier.collapsed_by_default() || Some(tier) == one_tier_default;

    // Within each tier, pinned selections come first, then count, then title.
    cast_iron_sort::sort_by_cached_key(&mut candidates, |&(tier, source, count, pinned, _)| {
        (
            tier,
            !pinned,
            std::cmp::Reverse(count),
            source.title.to_lowercase(),
            &source.id,
        )
    });

    // Selected publications with results spend the budget first, unless their tier lists
    // everything anyway. Then the rest are taken in group order, which is what keeps a Rulebook
    // ahead of every lower tier.
    let mut budget = PUBLICATION_TOP.saturating_sub(
        candidates
            .iter()
            .filter(|(tier, _, count, pinned, _)| *pinned && *count > 0 && !expanded(*tier))
            .count(),
    );
    let mut groups: Vec<PublicationGroup> = Vec::new();
    for (tier, source, _, pinned, counted) in candidates {
        if groups.last().is_none_or(|group| group.tier != tier) {
            groups.push(PublicationGroup {
                tier,
                ids: Vec::new(),
                with_results: 0,
                listed_with_results: 0,
                holds_selected: false,
                open: false,
                series: Vec::new(),
            });
        }
        let group = groups.last_mut().expect("a group was just pushed");
        let listed = if pinned || expanded(tier) {
            true
        } else if takes_budget(tier) && budget > 0 {
            budget -= 1;
            true
        } else {
            false
        };
        group.with_results += usize::from(counted);
        group.holds_selected |= pinned;
        if listed {
            group.ids.push(source.id.clone());
            group.listed_with_results += usize::from(counted);
        }
    }
    for group in &mut groups {
        let tier = group.tier;
        group.open = !tier.is_disclosure()
            || group.holds_selected
            || name_box
            || choices
                .get(&tier)
                .copied()
                .unwrap_or(!group.ids.is_empty() && (show_all || takes_budget(tier)));
        if tier == Tier::Adventures {
            group.series = publication_series_groups(sources, &group.ids);
        }
    }
    let shown_with_results = groups
        .iter()
        .map(PublicationGroup::shown_with_results)
        .sum();
    let more = if !name_box && !show_all {
        with_results.saturating_sub(shown_with_results)
    } else {
        0
    };
    PublicationPage {
        groups,
        with_results,
        shown_with_results,
        more,
        matches,
    }
}

/// The line above the publication chips. A pinned publication that the name box does not match
/// is not counted, so the numbers never read like "1 of 0". A chip inside a closed disclosure
/// is not counted as shown either, so the line never claims a chip the reader cannot see.
/// While matches in inactive books are hidden, a miss says which results it looked at (#974).
fn publication_summary_line(
    language: UiLanguage,
    page: &PublicationPage,
    filter: &str,
    show_all: bool,
    hidden: bool,
) -> String {
    let filter = filter.trim();
    if language == UiLanguage::German {
        if !filter.is_empty() {
            return match page.matches {
                0 if hidden => format!("Keine aktive Publikation mit Treffern für „{filter}“."),
                0 => format!("Keine Publikation für „{filter}“ gefunden."),
                n => format!(
                    "{} mit Treffern für „{filter}“",
                    fmt::pluralize(n, "Publikation", "Publikationen")
                ),
            };
        }
        let total = fmt::pluralize(page.with_results, "Publikation", "Publikationen");
        return if show_all && page.shown_with_results == page.with_results {
            format!("Alle {total} mit Treffern")
        } else {
            format!(
                "{} von {total} mit Treffern",
                fmt::count(page.shown_with_results)
            )
        };
    }
    if !filter.is_empty() {
        return match page.matches {
            0 if hidden => format!("No publication in your active results matches “{filter}”."),
            0 => format!("No publication matches “{filter}”."),
            1 => "Showing the one matching publication with results.".to_string(),
            n => format!(
                "Showing all {} matching publications with results.",
                fmt::count(n)
            ),
        };
    }
    if show_all && page.shown_with_results == page.with_results {
        format!(
            "Showing all {} with results.",
            fmt::pluralize(page.with_results, "publication", "publications")
        )
    } else {
        format!(
            "Showing {} of {} with results.",
            fmt::count(page.shown_with_results),
            fmt::pluralize(page.with_results, "publication", "publications")
        )
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
struct SearchState {
    q: String,
    kinds: Vec<EntryKind>,
    sources: Vec<String>,
    facets: Vec<(String, String)>,
    /// The entry whose references limit the search (#1012).
    linked: Option<Linked>,
    /// The list of book sections is open. It is a choice beside the kinds.
    sections: bool,
}

impl SearchState {
    fn from_route(route: &Route) -> Self {
        match route {
            Route::Search {
                q,
                kinds,
                sources,
                facets,
                linked,
                sections,
            } => Self {
                q: q.clone(),
                kinds: kinds.clone(),
                sources: sources.clone(),
                facets: facets.clone(),
                linked: linked.clone(),
                // An address with a kind was made for its entries.
                sections: *sections && kinds.is_empty(),
            },
            _ => Self::default(),
        }
    }

    fn route(&self) -> Route {
        Route::Search {
            q: self.q.clone(),
            kinds: self.kinds.clone(),
            sources: self.sources.clone(),
            facets: self.facets.clone(),
            linked: self.linked.clone(),
            sections: self.sections,
        }
    }

    fn query(&self, limit: usize) -> Query {
        Query {
            text: self.q.clone(),
            filters: Filters {
                kinds: self.kinds.iter().map(|k| k.slug().to_string()).collect(),
                sources: self.sources.clone(),
                facets: self.facets.clone(),
            },
            limit,
        }
    }

    fn filter_count(&self) -> usize {
        self.kinds.len()
            + self.sources.len()
            + self.facets.len()
            + usize::from(self.linked.is_some())
    }

    /// The hint in the field. A limited search looks through the entries that the page lists.
    fn placeholder(&self, language: UiLanguage) -> String {
        match (&self.linked, self.kinds.as_slice()) {
            (None, _) => language
                .text("Search or paste a link", "Suchen oder Link einfügen")
                .to_string(),
            (Some(_), [kind]) => match language {
                UiLanguage::English => format!("Search these {}", kind.label().to_lowercase()),
                UiLanguage::German => format!("{} durchsuchen", ui_text(language, kind.label())),
            },
            (Some(_), _) => language
                .text("Search these entries", "Diese Einträge durchsuchen")
                .to_string(),
        }
    }
}

/// The scope of a results page, with the book's name.
fn search_scope(library: &crate::library::Library, state: &SearchState) -> Option<Scope> {
    Scope::of_search(&state.kinds, &state.facets, &state.sources).map(|scope| {
        let title = scope
            .source
            .as_deref()
            .and_then(|id| library.source(id))
            .map(|source| source.title.clone());
        scope.with_source_title(title)
    })
}

/// "Did you mean magic missile?": one link that runs the corrected text. It keeps the kinds,
/// books and facets of the search it corrects, so the scope survives the tap.
fn did_you_mean(state: &SearchState, fixed: &str) -> impl IntoView + use<> {
    let mut next = state.clone();
    next.q = fixed.to_owned();
    let href = next.route().href();
    view! {
        <p class="did-you-mean" data-testid="did-you-mean">
            {crate::ui_language::label("Did you mean ", "Meintest du ")}
            <a class="count-action" href=href>{fixed.to_owned()}</a>
            "?"
        </p>
    }
}

/// The filter that every entry passes, for a limited search without a filter of its own.
fn every_kind() -> Vec<String> {
    EntryKind::ALL
        .iter()
        .map(|kind| kind.slug().to_string())
        .collect()
}

/// The kinds whose class features are search aliases with a deep link (#540).
pub fn feature_alias_kind(kind: &str) -> bool {
    [
        EntryKind::Archetype,
        EntryKind::ClassOption,
        EntryKind::Class,
    ]
    .iter()
    .any(|candidate| candidate.slug() == kind)
}

#[derive(Clone)]
enum Phase {
    Idle,
    LoadingIndex,
    Done {
        hits: Vec<SearchHit>,
        active_shown: usize,
        groups: usize,
        /// A corrected spelling of the query, when it found little and a near name exists.
        correction: Option<String>,
    },
    /// The address limits the search to the references of an entry, and there are none to list.
    NoLimit {
        message: String,
        no_index: bool,
    },
    Failed(String),
}

/// What a row learns from the text of its rule, which is in a file of the library: the heading that
/// the link opens, and an excerpt with the match when the text in the index ends before it.
#[derive(Clone, PartialEq)]
struct RuleNote {
    anchor: Option<String>,
    excerpt: Option<Snippet>,
}

/// The notes on the rules of a list, which are few, by entry id.
type RuleNotes = Vec<(EntryId, RuleNote)>;

fn note_on<'a>(notes: &'a RuleNotes, id: &str) -> Option<&'a RuleNote> {
    let (_, note) = notes.iter().find(|(noted, _)| noted.as_str() == id)?;
    Some(note)
}

/// What to try when nothing matches. A correction already says to check the spelling, and hidden
/// matches show that the words are spelled right. A filter is named only while one is on.
fn empty_advice(corrected: bool, hidden: bool, filtered: bool) -> &'static str {
    match (hidden, corrected, filtered) {
        (true, _, true) => "Show the inactive matches, use fewer words, or clear a filter.",
        (true, _, false) => "Show the inactive matches, or use fewer words.",
        (false, true, true) => "Use fewer words, or clear a filter.",
        (false, true, false) => "Use fewer words.",
        (false, false, true) => "Check the spelling, use fewer words, or clear a filter.",
        (false, false, false) => "Check the spelling, or use fewer words.",
    }
}

#[derive(Clone, PartialEq)]
struct FacetGroup {
    field: &'static str,
    label: &'static str,
    values: Vec<String>,
}

fn now() -> f64 {
    web_sys::window()
        .and_then(|w| w.performance())
        .map_or_else(js::now_ms, |p| p.now())
}

fn pointer_is_fine() -> bool {
    web_sys::window()
        .and_then(|w| w.match_media("(pointer: fine)").ok().flatten())
        .is_some_and(|m| m.matches())
}

// ---- view -------------------------------------------------------------------------------

/// Text with `<mark>` around the given byte ranges.
pub fn marked(text: &str, ranges: &[(usize, usize)]) -> Vec<AnyView> {
    highlight_segments(text, ranges)
        .into_iter()
        .map(|(a, b, on)| {
            let piece = text[a..b].to_string();
            if on {
                view! { <mark>{piece}</mark> }.into_any()
            } else {
                piece.into_any()
            }
        })
        .collect()
}

/// The hint under the result count when the address names a book that the library does not hold.
pub const MISSING_BOOK_LINE: &str =
    "A book in this link isn't in your library, so it can't match anything.";

#[derive(Clone)]
struct CachedPageResults {
    seq: u64,
    sections: Vec<HitSummary>,
    index: Rc<SearchIndex>,
    query: Query,
    grouped: Vec<SearchHit>,
    active_groups: usize,
}

impl CachedPageResults {
    /// Whether the reader typed something. A list by filters alone has no match to show, so its
    /// rules need no notes.
    fn has_words(&self) -> bool {
        self.query.text.contains(char::is_alphanumeric)
    }
}

/// Whether a row shows no match at all, because the text of its rule in the index ends before it.
/// Its note brings the excerpt.
fn awaits_excerpt(hit: &Hit) -> bool {
    hit.kind == EntryKind::Rule.slug()
        && hit.snippet.matches.is_empty()
        && hit.title_matches.is_empty()
        && hit.alias.is_none()
}

/// The rules among the rows, each with whether it [awaits its excerpt](awaits_excerpt).
fn listed_rules(hits: &[SearchHit]) -> Vec<(EntryId, bool)> {
    hits.iter()
        .flat_map(|result| std::iter::once(&result.hit).chain(&result.variants))
        .filter(|hit| hit.kind == EntryKind::Rule.slug())
        .filter_map(|hit| Some((EntryId::parse(hit.id.clone()).ok()?, awaits_excerpt(hit))))
        .collect()
}

/// Writes a note on each rule that a list shows, from the texts that the library keeps or from the
/// rule's file. The rows are on screen by then. A file takes longer to read and parse than the
/// search, so the reading starts after a pause, goes file by file, and stops when `newest` says that
/// another search or another reading has started.
async fn note_rules(
    library: crate::library::Library,
    newest: StoredValue<u64>,
    of: u64,
    idx: Rc<SearchIndex>,
    query: Query,
    mut rules: Vec<(EntryId, bool)>,
    notes: RwSignal<RuleNotes>,
) {
    js::sleep(RULE_NOTES_MS).await;
    let highlighter = idx.highlighter(&query);
    let file = |id: &EntryId| library.stub(id).map(|stub| stub.shard.as_str());
    while let Some(path) = rules.first().map(|(id, _)| file(id)) {
        let (now, later): (Vec<_>, Vec<_>) =
            rules.into_iter().partition(|(id, _)| file(id) == path);
        rules = later;
        if newest.try_get_value() != Some(of) {
            return;
        }
        let Ok(texts) = library.rule_texts(path.unwrap_or_default()).await else {
            continue;
        };
        if newest.try_get_value() != Some(of) {
            return;
        }
        let mut read = RuleNotes::new();
        for rule in texts.iter() {
            let Some((_, unmarked)) = now.iter().find(|(id, _)| *id == rule.id) else {
                continue;
            };
            let excerpt = unmarked.then(|| idx.snippet_for(&highlighter, &rule.text));
            let note = RuleNote {
                anchor: crate::views::entry_contents::matching_heading_in(
                    &rule.headings,
                    &query.text,
                ),
                excerpt: excerpt.filter(|excerpt| !excerpt.matches.is_empty()),
            };
            read.push((rule.id.clone(), note));
        }
        notes.update(|notes| notes.extend(read));
        // The browser answers a key press or a tap before the next file.
        js::sleep(0).await;
    }
}

#[component]
pub fn Search() -> impl IntoView {
    let language = use_ui_language();
    let library = use_library();
    let route = use_route();
    set_title("Search");

    let state = Memo::new(move |_| SearchState::from_route(&route.get()));
    let field = use_search_field();
    let text = field.text;
    text.set(state.with_untracked(|s| s.q.clone()));
    crate::views::util::effect(move || {
        field
            .placeholder
            .set(state.with(|state| state.placeholder(language.get())))
    });
    // The last text that this screen wrote to the route. A route change with another text came
    // from outside (back or forward) and replaces the box.
    let written = StoredValue::new(text.get_untracked());
    let typing_gen = RwSignal::new(0u64);
    // How many pages of results the history entry showed, so Back finds the rows it left (#956).
    let left_pages = || route::kept_shown().map_or(1, |pages| pages.max(1) as usize);
    let pages = RwSignal::new(left_pages());
    let phase = RwSignal::new(Phase::Idle);
    let search_ms = RwSignal::new(None::<f64>);
    // How long the last search kept the page busy, which decides the pause before the next one.
    let run_ms = StoredValue::new(0.0);
    let rule_notes = RwSignal::new(RuleNotes::new());
    // Numbers the readings of the rules, so that a new search or a longer list stops the last one.
    let reading = StoredValue::new(0u64);
    let index_ms = RwSignal::new(None::<f64>);
    let index = RwSignal::new_local(None::<Rc<SearchIndex>>);
    let eligible_facets = RwSignal::new(Vec::<(String, Vec<String>)>::new());
    // The values of the filters and the rows of each kind, which most runs share.
    let run_cache = StoredValue::new(RunCache::default());
    // The rows of each kind for these words. `None` before the reader has asked for something.
    let kind_rows = RwSignal::new(None::<Vec<(EntryKind, usize)>>);
    let section_total = RwSignal::new(0usize);
    // The entries that the last limit named. What an entry refers to can change with the active
    // books, so the selection is part of the key.
    let limit_cache = StoredValue::new_local(None::<((u64, Linked), Rc<Limit>)>);
    // The title in the label of the limit, once the page knows it. `None` inside: no such entry.
    let limit_title = RwSignal::new(None::<(Linked, Option<String>)>);
    // One effective revision state per active-book set. The chip totals, the facet values and
    // every count predicate read it, so the revision graph is not rebuilt per keystroke.
    let revisions = {
        let library = library.clone();
        let revision = library.selection_revision();
        local_resource(async move {
            let _ = revision.get();
            library.revisions().await.ok().flatten()
        })
    };
    // The add-on labels of result rows. The whole graph, so a mythic row keeps its label while
    // its base's book is inactive; a hit is only shown when its own book is active.
    let addon_labels = {
        let library = library.clone();
        local_resource(async move { library.relations().await.ok().flatten() })
    };
    // Share the optional list read with the picker and previews. A slow or
    // missing list never holds up the index or the first results.
    let spell_lists = {
        let library = library.clone();
        local_resource(async move { library.spell_lists().await.ok().flatten() })
    };
    // A class-option row names its group's singular label, which lives in `option-groups.json`.
    let option_groups = {
        let library = library.clone();
        local_resource(async move { library.option_groups().await.ok().flatten() })
    };
    // Counts for the chips. They change only when a result arrives, so a debounced or running
    // search keeps showing the previous numbers. `None` until the first result: chips then show
    // the totals for the active books, which is what an empty search counts anyway.
    let counts = RwSignal::new(None::<FilterCounts>);
    // How many rows the inactive books hold, and whether they stand after the others.
    let reveal = RwSignal::new(false);
    let inactive = RwSignal::new(0usize);
    let seq = StoredValue::new(0u64);
    let cached_pages = StoredValue::new_local(None::<CachedPageResults>);
    let publication_filter = RwSignal::new(String::new());
    let publications_open = RwSignal::new(false);

    crate::views::util::effect(move || {
        let q = state.with(|s| s.q.clone());
        if q != written.get_value() && q != text.get_untracked() {
            written.set_value(q.clone());
            text.set(q);
        }
    });

    // Back to an offset further down waits with the focus until the rows are there: WebKit keeps a
    // focused field in view while the page grows, also after a focus that must not scroll (#949).
    let late_focus = StoredValue::new_local(None::<FocusTicket>);
    if pointer_is_fine() {
        if route::restores_offset() {
            late_focus.set_value(Some(FocusTicket::take()));
        } else {
            field.focus();
        }
    }
    let focus_late = move || {
        if let Some(ticket) = late_focus.try_update_value(Option::take).flatten() {
            // The frame that finishes the restore, after its scroll.
            request_animation_frame(move || {
                if ticket.verdict() == Verdict::Proceed {
                    field.focus();
                }
            });
        }
    };

    #[cfg(not(feature = "single-file"))]
    let rules_language = crate::rules_language::use_rules_language();
    let dropped_filter = RwSignal::new(None::<Route>);
    // The search itself. Stale answers are dropped by sequence number.
    {
        let library = library.clone();
        Effect::new(move |previous: Option<SearchState>| {
            #[cfg(not(feature = "single-file"))]
            let pack = rules_language.installed();
            let revision = library.selection_revision().get();
            let discovery = library.discovery();
            let revision_state = revisions.get().flatten();
            let counts_state = revision_state.clone();
            let counts_row =
                move |id: &str| counts_state.as_ref().is_none_or(|state| !state.hides(id));
            let current = state.get();
            let previous_value = current.clone();
            let retyped = previous.as_ref().is_some_and(|old| old.q != current.q);
            if retyped {
                reveal.set(false);
            }
            let include = reveal.get();
            if previous.as_ref() != Some(&current) {
                pages.update_untracked(|p| *p = left_pages());
            }
            let page_limit = pages.get_untracked() * PAGE;
            let id = seq.get_value() + 1;
            seq.set_value(id);
            reading.update_value(|n| *n += 1);
            let library = library.clone();
            let query = current.query(usize::MAX);
            // The requested page is sliced only after eligible hits have been ranked and counted.
            let has_revisions = u64::from(revision_state.is_some());
            let runs = !current.q.trim().is_empty() || current.filter_count() > 0;
            // The hits on screen belong to the previous query until this run ends. The region
            // must not name the new query and a finished time together before that (#927).
            search_ms.set(None);
            let part = route::late_part();
            spawn_local(async move {
                // A search that outlives the screen must not read its signals: the owner is
                // disposed when the reader leaves, and reading a disposed value panics. Finish
                // the run only while it is still the current one.
                let alive = || {
                    seq.try_get_value() == Some(id)
                        && library.selection_revision().get_untracked() == revision
                };
                if !runs {
                    cached_pages.update_value(|slot| *slot = None);
                    phase.set(Phase::Idle);
                    inactive.set(0);
                    kind_rows.set(None);
                    section_total.set(0);
                    focus_late();
                    // Warm the index so the first keystroke does not wait for it.
                    ensure_index(&library, index, index_ms, phase, false, &alive).await;
                    if let Ok(ready) = discovery.ready().await
                        && alive()
                    {
                        counts.set(Some(ready.filter_counts_counted_cached(
                            "",
                            &Filters::default(),
                            &[],
                            has_revisions,
                            counts_row,
                        )));
                    }
                    return;
                }
                let search_began = now();
                let loaded = ensure_index(&library, index, index_ms, phase, true, &alive).await;
                if !alive() {
                    return;
                }
                if loaded.is_none() {
                    return;
                }
                // A limited search runs over the references that the library holds. Without them it
                // must say so: a search over everything would answer another question.
                let limit = match current.linked.clone() {
                    None => None,
                    Some(wanted) => {
                        let key = (revision, wanted.clone());
                        let known = limit_cache.with_value(|slot| {
                            slot.as_ref()
                                .filter(|(cached, _)| *cached == key)
                                .map(|(_, limit)| Rc::clone(limit))
                        });
                        let found = match known {
                            Some(limit) => Ok(limit),
                            None => linked::limit(&library, &wanted).await,
                        };
                        if !alive() {
                            return;
                        }
                        let title = match &found {
                            Ok(limit) => Some(limit.title.clone()),
                            Err(none) => none.title().map(str::to_owned),
                        };
                        let way = wanted.way;
                        limit_title.set(Some((wanted, title)));
                        match found {
                            Ok(limit) => {
                                limit_cache.set_value(Some((key, Rc::clone(&limit))));
                                Some(limit)
                            }
                            Err(none) => {
                                cached_pages.set_value(None);
                                inactive.set(0);
                                counts.set(Some(FilterCounts::default()));
                                phase.set(match none {
                                    NoLimit::Failed(error) => Phase::Failed(error.to_string()),
                                    none => Phase::NoLimit {
                                        message: none.message(way),
                                        no_index: matches!(none, NoLimit::NoIndex { .. }),
                                    },
                                });
                                focus_late();
                                return;
                            }
                        }
                    }
                };
                // The index lists nothing for a query without words and filters. The limit is a
                // choice too, so it stands as the choice of every kind.
                let mut query = query;
                if limit.is_some() && query.filters.is_empty() {
                    query.filters.kinds = every_kind();
                }
                let ready = discovery.within(limit).ready().await;
                if !alive() {
                    return;
                }
                let ready = match ready {
                    Ok(ready) => ready,
                    Err(error) => {
                        inactive.set(0);
                        phase.set(Phase::Failed(error.to_string()));
                        return;
                    }
                };
                // An address from a newer library names a facet this index lacks: show the
                // search without it.
                let mut without = current.clone();
                if drop_unindexed(&mut without.facets, &current.kinds, &ready.index) {
                    dropped_filter.set(Some(without.route()));
                    replace(&without.route());
                    return;
                }
                let began = now();
                let index_wait_ms = began - search_began;
                #[cfg(not(feature = "single-file"))]
                let (names, promote_names) = {
                    let same_title = |title: &str| {
                        title
                            .split_whitespace()
                            .map(str::to_lowercase)
                            .eq(query.text.split_whitespace().map(str::to_lowercase))
                    };
                    let mut promote = false;
                    let mut names = Vec::new();
                    if let Some(pack) = &pack {
                        for id in pack.lookup(&query.text) {
                            let ordinals = ready.index.ordinals(id.as_str());
                            if pack
                                .overlay(id)
                                .and_then(|content| content.title.as_deref())
                                .is_some_and(same_title)
                                && ready
                                    .index
                                    .doc(ordinals.start)
                                    .is_some_and(|doc| !same_title(doc.title))
                            {
                                promote = true;
                            }
                            names.extend(ordinals);
                        }
                    }
                    // Each mode yields IDs in order, but their ordinals can interleave.
                    cast_iron_sort::sort(&mut names);
                    names.dedup();
                    (names, promote)
                };
                let options = Options {
                    kinds: &current.kinds,
                    include_inactive: include,
                    #[cfg(not(feature = "single-file"))]
                    names: &names,
                    #[cfg(feature = "single-file")]
                    names: &[],
                    #[cfg(not(feature = "single-file"))]
                    promote_names,
                    #[cfg(feature = "single-file")]
                    promote_names: false,
                };
                let Some(found) = run_cache.try_update_value(|cache| {
                    find(
                        &ready,
                        revision_state.as_deref(),
                        &query,
                        options,
                        cache,
                        now,
                    )
                }) else {
                    return;
                };
                let Found {
                    rows,
                    active_rows,
                    total,
                    inactive_count,
                    sections,
                    correction,
                    kind_rows: of_kinds,
                    counts: fresh_counts,
                    facets,
                    engine_ms,
                } = found;
                let groups = rows.len();
                let (mut hits, active_shown) = next_hits(&rows, active_rows, 0, 0, page_limit);
                let found_ms = now() - began;
                run_ms.set_value(found_ms);
                // Keys that came during the search go first. The search for the text that they leave
                // takes the place of this one before the rows are drawn, which costs more than finding
                // them. The longest pause before that search fits in the waits.
                for pause in [0, DEBOUNCE_MS, DEBOUNCE_MS, DEBOUNCE_MS, DEBOUNCE_MS] {
                    if !retyped {
                        break;
                    }
                    js::sleep(pause).await;
                    if !alive() {
                        return;
                    }
                    if text.with_untracked(|text| *text == current.q) {
                        break;
                    }
                }
                let drawing = now();
                materialize_search_hits(&ready.index, &query, &mut hits);
                section_total.set(sections.len());
                kind_rows.set(Some(of_kinds));
                cached_pages.set_value(Some(CachedPageResults {
                    seq: id,
                    sections,
                    index: ready.index,
                    query,
                    grouped: rows,
                    active_groups: active_rows,
                }));
                inactive.set(inactive_count);
                eligible_facets.set(facets);
                if let Some(fresh) = fresh_counts {
                    counts.set(Some(fresh));
                }
                search_ms.set(Some(engine_ms));
                // Recorded two frames after the results are shown, if no newer run replaced this one.
                crate::diagnostics::record_search_painted(
                    crate::diagnostics::SearchSample {
                        query_chars: u32::try_from(current.q.chars().count()).unwrap_or(u32::MAX),
                        hits: u32::try_from(total).unwrap_or(u32::MAX),
                        index_wait_ms,
                        engine_ms,
                        ..Default::default()
                    },
                    search_began,
                    move || seq.try_get_value() == Some(id),
                );
                rule_notes.set(RuleNotes::new());
                phase.set(Phase::Done {
                    hits,
                    active_shown,
                    groups,
                    correction,
                });
                // The page was one line high when Back restored its offset. The focus goes in the
                // same frame, after the scroll.
                drop(part);
                focus_late();
                // The rows are drawn before this timer runs, so the time includes them.
                js::sleep(0).await;
                run_ms.try_set_value(found_ms + now() - drawing);
            });
            previous_value
        });
    }

    // The rows are on screen: read the rules among them that have no note yet.
    {
        let library = library.clone();
        crate::views::util::effect(move || {
            let mut rules = phase.with(|phase| match phase {
                Phase::Done { hits, .. } => listed_rules(hits),
                _ => Vec::new(),
            });
            rule_notes.with_untracked(|notes| {
                rules.retain(|(id, _)| note_on(notes, id.as_str()).is_none());
            });
            let searched = cached_pages.with_value(|slot| {
                let cached = slot.as_ref().filter(|cached| cached.has_words())?;
                Some((Rc::clone(&cached.index), cached.query.clone()))
            });
            if let Some((idx, query)) = searched
                && !rules.is_empty()
            {
                let library = library.clone();
                let of = reading.get_value() + 1;
                reading.set_value(of);
                spawn_local(note_rules(
                    library, reading, of, idx, query, rules, rule_notes,
                ));
            }
        });
    }

    // "Show more results" materializes only the newly revealed slice from the cached grouped
    // results instead of re-running the search (#790).
    crate::views::util::effect(move || {
        let limit = pages.get() * PAGE;
        let current_len = phase.with_untracked(|p| match p {
            Phase::Done {
                hits, active_shown, ..
            } => Some((*active_shown, hits.len() - active_shown)),
            _ => None,
        });
        let Some((active, inactive)) = current_len else {
            return;
        };
        if limit <= active.max(inactive) {
            return;
        }
        let next_slice = cached_pages.with_value(|slot| {
            let cached = slot.as_ref()?;
            if seq.try_get_value() != Some(cached.seq) {
                return None;
            }
            let (mut next, added_active) = next_hits(
                &cached.grouped,
                cached.active_groups,
                active,
                inactive,
                limit,
            );
            materialize_search_hits(&cached.index, &cached.query, &mut next);
            Some((next, added_active))
        });
        let Some((mut extra, added_active)) = next_slice else {
            return;
        };
        phase.update(|p| {
            if let Phase::Done {
                hits, active_shown, ..
            } = p
            {
                // Append each page to its own set, keeping all active rows first.
                let new_inactive = extra.split_off(added_active);
                let old_inactive = hits.split_off(active);
                hits.extend(extra);
                *active_shown = hits.len();
                hits.extend(old_inactive);
                hits.extend(new_inactive);
            }
        });
    });

    let write = move |next: SearchState, push: bool| {
        written.set_value(next.q.clone());
        let route = next.route();
        if push {
            navigate(&route);
        } else {
            // Another search in the same history entry starts at its first page.
            route::keep_shown(1);
            replace(&route);
        }
    };
    let flush = move || {
        // A debounce can outlive the screen: the column is gone after the reader leaves Search.
        let Some(mut next) = state.try_get_untracked() else {
            return;
        };
        let Some(typed) = text.try_get_untracked() else {
            return;
        };
        if route.with_untracked(route::is_leaving) {
            return;
        }
        if next.q != typed {
            next.q = typed;
            write(next, false);
        }
    };
    // Commit typing on the Search entry before a picker pushes its own history entry.
    let flush_now = move || {
        typing_gen.update_untracked(|g| *g += 1);
        flush();
    };
    let schedule = move || {
        route::forget_restore();
        let id = typing_gen.get_untracked() + 1;
        typing_gen.set(id);
        let pause = match text.with_untracked(|text| text.chars().count()) {
            1 => ONE_LETTER_MS,
            _ => typing_pause(run_ms.get_value(), FAST_DEBOUNCE_MS, DEBOUNCE_MS),
        };
        spawn_local(async move {
            js::sleep(pause).await;
            if typing_gen.try_get_untracked() == Some(id) {
                flush();
            }
        });
    };
    // A filter changed while the reader is further down starts the new results at their top (#976).
    // The scroll waits for the new history entry, so Back still finds the place on the old one.
    let refiltered = StoredValue::new(false);
    crate::views::util::effect(move || {
        state.track();
        if refiltered.try_update_value(std::mem::take) == Some(true) {
            request_animation_frame(results_to_start);
        }
    });
    let change_filters = move |edit: &dyn Fn(&mut SearchState)| {
        typing_gen.update_untracked(|g| *g += 1);
        let mut next = state.get_untracked();
        next.q = text.get_untracked();
        edit(&mut next);
        // A kind is a choice in the place of the sections.
        next.sections &= next.kinds.is_empty();
        next.facets = prune_facets(&next.facets, &next.kinds);
        // A choice that changes nothing brings no new results, and must not move a later page.
        refiltered.set_value(next != state.get_untracked());
        write(next, true);
    };

    let facet_library = library.clone();
    let facet_groups = Memo::new(move |_: Option<&Vec<FacetGroup>>| {
        let _revision = facet_library.selection_revision().get();
        let kinds = state.with(|s| s.kinds.clone());
        let mut groups: Vec<FacetGroup> = eligible_facets.with(|facets| {
            facet_fields_for(&kinds)
                .into_iter()
                .map(|(field, label)| {
                    let values = facets
                        .iter()
                        .find(|(name, _)| name == field)
                        .map(|(_, values)| values.clone())
                        .unwrap_or_default();
                    FacetGroup {
                        field,
                        label,
                        values,
                    }
                })
                .filter(|g| !g.values.is_empty())
                .collect()
        });
        // A level is what a reader of spells looks for first.
        cast_iron_sort::sort_by_key(&mut groups, |group| {
            ["spell_level", "school", "class"]
                .iter()
                .position(|field| *field == group.field)
        });
        groups
    });

    let count_library = library.clone();
    let kind_counts = Memo::new(move |_: Option<&Vec<(EntryKind, usize)>>| {
        count_library.selection_revision().track();
        let state = revisions.get().flatten();
        count_library.discovery().kind_counts(state.as_deref())
    });
    // One pass over the eligible entries for every publication chip. Computing this inside
    // each chip's count closure rebuilt the whole discovery set once per source, which is
    // seconds of work on a library with hundreds of publications.
    let source_totals_library = library.clone();
    let source_totals = Memo::new(move |_| {
        source_totals_library.selection_revision().track();
        let state = revisions.get().flatten();
        // An entry counts once under every member book, like the index chips do.
        crate::membership::count_by_book(source_totals_library.discovery().entries().filter(
            |stub| {
                state
                    .as_ref()
                    .is_none_or(|state| !state.hides(stub.id.as_str()))
            },
        ))
    });
    // Every publication chip is kept out of the DOM until its publication matches. The list is
    // rendered in the same order a reader sees, so keyboard focus follows the page.
    let publication_sources = library.sources().to_vec();
    let publication_titles: BTreeMap<String, String> = cast_iron_sort::map_of(
        publication_sources
            .iter()
            .map(|source| (source.id.clone(), source.title.clone())),
    );
    // The reader's open or closed answer per tier. It lives outside the keyed group list, so it
    // survives a result refresh, and a group that drops out and returns keeps it.
    let group_choice = RwSignal::new(BTreeMap::<Tier, bool>::new());
    let publication_view = Memo::new(move |_| {
        let selected = state.with(|s| s.sources.clone());
        let filter = publication_filter.get();
        let show_all = publications_open.get();
        group_choice.with(|choices| {
            counts.with(|counts| {
                source_totals.with(|totals| {
                    publication_page(
                        &publication_sources,
                        &selected,
                        |id| {
                            counts.as_ref().map_or_else(
                                || totals.get(id).copied().unwrap_or(0),
                                |counts| counts.source(id) as usize,
                            )
                        },
                        &filter,
                        show_all,
                        choices,
                    )
                })
            })
        })
    });
    // A chosen publication moves to the head of its group, and a box that moves in the page loses the
    // focus. It gets the focus back after each move that the choice causes (#976).
    let ticked = StoredValue::new_local(None::<(web_sys::HtmlElement, f64)>);
    crate::views::util::effect(move || {
        publication_view.track();
        if let Some((input, at)) = ticked.get_value()
            && now() - at < TICK_SETTLES_MS
        {
            request_animation_frame(move || keep_focus(&input));
        }
    });
    let publication_chips = {
        let titles = publication_titles;
        let library = library.clone();
        let revision = library.selection_revision();
        move |id: String| {
            let title = titles.get(&id).cloned().unwrap_or_else(|| id.clone());
            // An entry of an active book counts for every book that prints it, so a book that is
            // off is listed too. The chip says so (#974).
            let off = {
                let (library, id) = (library.clone(), id.clone());
                Memo::new(move |_| {
                    let _ = revision.get();
                    !library.book_active(&id)
                })
            };
            let count_id = id.clone();
            let count_id2 = id.clone();
            let change_id = id.clone();
            // The active-book total is the chip count before any search; the search's own
            // counts replace it when a result arrives.
            let total = Signal::derive(move || {
                source_totals.with(|totals| totals.get(&count_id).copied().unwrap_or(0))
            });
            let n =
                Signal::derive(move || chip_count(counts, total.get(), |c| c.source(&count_id2)));
            let checked = Signal::derive(move || state.with(|s| s.sources.contains(&id)));
            let name_title = title.clone();
            view! {
                <label class="chip" class:chip-empty=move || n.get() == 0 && !checked.get()>
                    <input
                        type="checkbox"
                        prop:checked=checked
                        aria-label=move || {
                            let language = language.get();
                            let off = if off.get() { language.text(", inactive", ", inaktiv") } else { "" };
                            chip_name(language, &format!("{name_title}{off}"), n.get())
                        }
                        on:change=move |ev| {
                            ticked.set_value(focused_target(&ev).map(|input| (input, now())));
                            change_filters(&|s| s.sources = toggled(&s.sources, &change_id));
                        }
                    />
                    <span aria-hidden="true">{title}{move || off.get().then_some(" · Inactive")}<small class="chip-count">{move || fmt::count(n.get())}</small></span>
                </label>
            }
        }
    };
    // One product-line group. The keyed lists keep every chip and group mounted while counts
    // refresh, so focus and an open group survive a new result. Every tier but Rulebooks is a
    // native disclosure whose open state and chip list come from `publication_page`, which reads
    // signals that outlive the group.
    let group_open = move |tier: Tier| {
        publication_view.with(|page| page.group(tier).is_some_and(|group| group.open))
    };
    let group_heading = move |tier: Tier| {
        publication_view.with(|page| {
            page.group(tier).map_or_else(
                || ui_text(language.get(), tier.label()).to_string(),
                |group| group.heading(language.get()),
            )
        })
    };
    let group_ids = move |tier: Tier| {
        publication_view.with(|page| page.group(tier).map(|g| g.ids.clone()).unwrap_or_default())
    };
    let group_series = move |tier: Tier| {
        publication_view.with(|page| {
            page.group(tier)
                .map(|group| group.series.clone())
                .unwrap_or_default()
        })
    };
    let publication_group = move |tier: Tier| {
        let label = tier.label();
        let title_id = format!(
            "publication-group-{}",
            label.to_lowercase().replace(' ', "-")
        );
        let flat_chips = view! {
            <For each=move || group_ids(tier) key=|id| id.clone() children=publication_chips.clone() />
        };
        let chips = if tier == Tier::Adventures {
            let series_chips = publication_chips.clone();
            view! {
                <For each=move || group_series(tier) key=|group| group.label.clone()
                    children=move |group| {
                        let count = group.ids.len();
                        let ids = group.ids;
                        let series_label = group.label;
                        let title = format!(
                            "publication-series-{}",
                            series_label.to_lowercase().replace(' ', "-")
                        );
                        let label_id = format!("{title}-label");
                        let label_text = format!("{series_label} ({count})");
                        let chips = view! {
                            <For each=move || ids.clone() key=|id| id.clone()
                                children=series_chips.clone() />
                        };
                        view! {
                            <div class="publication-series" role="group"
                                aria-labelledby=label_id.clone() data-series=series_label>
                                <p class="publication-series-title" id=label_id.clone()>{label_text}</p>
                                <div class="chips">{chips}</div>
                            </div>
                        }
                    } />
            }
            .into_any()
        } else {
            flat_chips.into_any()
        };
        if !tier.is_disclosure() {
            return view! {
                <div class="publication-group" role="group" aria-labelledby=title_id.clone() data-tier=label>
                    <p class="publication-group-title" id=title_id.clone()>{move || group_heading(tier)}</p>
                    <div class="chips">{chips}</div>
                </div>
            }
            .into_any();
        }
        let on_toggle = move |ev: web_sys::Event| {
            let details = event_target::<web_sys::HtmlDetailsElement>(&ev);
            let (holds_selected, open_now) = publication_view.with_untracked(|page| {
                page.group(tier)
                    .map_or((false, false), |group| (group.holds_selected, group.open))
            });
            let name_box = publication_filter.with_untracked(|filter| !filter.trim().is_empty());
            match publication_toggle_action(holds_selected, name_box, open_now, details.open()) {
                ToggleAction::ForceOpen => details.set_open(true),
                ToggleAction::Record(open) => {
                    group_choice.update(|choices| {
                        choices.insert(tier, open);
                    });
                }
                ToggleAction::Ignore => {}
            }
        };
        view! {
            <details class="publication-group publication-details" data-tier=label
                prop:open=move || group_open(tier) on:toggle=on_toggle>
                <summary class="publication-group-summary">
                    {icons::chevron_right("disclosure-chevron")}
                    <span class="publication-group-title" id=title_id.clone()>
                        {move || group_heading(tier)}
                    </span>
                </summary>
                <div class="chips" role="group" aria-labelledby=title_id>{chips}</div>
            </details>
        }
        .into_any()
    };
    let publication_summary = move || {
        let page = publication_view.get();
        let filter = publication_filter.with(|filter| filter.clone());
        let hidden = !reveal.get() && inactive.get() > 0;
        publication_summary_line(
            language.get(),
            &page,
            &filter,
            publications_open.get(),
            hidden,
        )
    };
    let publication_tools = view! {
        <label class="publication-filter">
            <span class="sr-only">{ui_label("Filter publications by name")}</span>
            <input
                type="search"
                placeholder=ui_label("Find a publication")
                autocomplete="off"
                spellcheck="false"
                prop:value=move || publication_filter.get()
                aria-controls="publication-chips"
                aria-describedby="publication-summary"
                on:input=move |ev| publication_filter.set(event_target_value(&ev))
            />
        </label>
        <p class="publication-summary" id="publication-summary">{publication_summary}</p>
        <div id="publication-chips" class="publication-groups">
            <For
                each=move || publication_view.with(|page| page.groups.iter().map(|group| group.tier).collect::<Vec<_>>())
                key=|tier| *tier
                children=move |tier: Tier| publication_group(tier)
            />
        </div>
        <Show when=move || {
            publication_view.with(|page| page.more > 0)
                || (publications_open.get() && publication_filter.with(|filter| filter.trim().is_empty()))
        }>
            <button
                class="btn publication-more"
                type="button"
                aria-expanded=move || publications_open.get().to_string()
                aria-controls="publication-chips"
                on:click=move |_| publications_open.update(|open| *open = !*open)
            >
                {move || {
                    if publications_open.get() {
                        language.get().text("Show fewer publications", "Weniger Publikationen anzeigen").to_string()
                    } else {
                        let more = publication_view.with(|page| page.more);
                        match language.get() {
                            UiLanguage::English => format!("Show all publications ({more} more)"),
                            UiLanguage::German => format!("Alle Publikationen anzeigen ({more} weitere)"),
                        }
                    }
                }}
            </button>
        </Show>
    };

    // The label of the limit. The title of an entry under its own id is known at once; a legacy id
    // waits for the search to resolve it.
    let limit_label = move |library: &crate::library::Library| -> Option<String> {
        let wanted = state.with(|s| s.linked.clone())?;
        let known = EntryId::parse(wanted.id.clone())
            .ok()
            .and_then(|id| library.stub(&id).map(|stub| stub.title.clone()));
        let title = known.map(Some).or_else(|| {
            limit_title.with(|found| {
                let (linked, title) = found.as_ref()?;
                (*linked == wanted).then(|| title.clone())
            })
        })?;
        Some(
            wanted
                .way
                .label(title.as_deref().unwrap_or("a missing entry")),
        )
    };
    // The kinds of the strip, in the order of Home. Before the reader asks for something they are
    // those that the active books hold; then those with a row, and the chosen ones.
    let strip_kinds = Memo::new(move |_: Option<&Vec<EntryKind>>| {
        let held: Vec<EntryKind> = match kind_rows.get() {
            Some(rows) => rows.into_iter().map(|(kind, _)| kind).collect(),
            None => kind_counts.with(|counts| {
                let held = counts.iter().filter(|(_, count)| *count > 0);
                held.map(|(kind, _)| *kind).collect()
            }),
        };
        state.with(|s| {
            let kinds = strip_order().into_iter();
            kinds
                .filter(|kind| held.contains(kind) || s.kinds.contains(kind))
                .collect()
        })
    });
    let all_rows = Memo::new(move |_| {
        kind_rows.with(|rows| Some(rows.as_ref()?.iter().map(|(_, count)| count).sum::<usize>()))
    });
    // Words that only the book sections hold show them without a choice.
    let shows_sections = Memo::new(move |_| {
        section_total.get() > 0
            && state.with(|s| s.sections || s.filter_count() == 0 && all_rows.get() == Some(0))
    });
    let book_menu = MenuState::new();
    // Another choice of the strip keeps the words, the books and the limit.
    let stop_href = move |kinds: Vec<EntryKind>, sections: bool| {
        Signal::derive(move || {
            let mut next = state.get();
            next.q = text.get();
            next.facets = prune_facets(&next.facets, &kinds);
            next.kinds = kinds.clone();
            next.sections = sections;
            next.route().href()
        })
    };
    let stop = move |label: &'static str,
                     count: Signal<Option<usize>>,
                     href: Signal<String>,
                     current: Signal<bool>| {
        view! {
            <a class="jump" href=move || href.get()
                aria-current=move || current.get().then_some("true")
                on:click=move |_| {
                    // The address of the link has the words as they are typed.
                    typing_gen.update_untracked(|g| *g += 1);
                    refiltered.set_value(true);
                    book_menu.open.set(false);
                }>
                <span>{ui_label(label)}</span>" "
                {move || count.get().map(|count| view! {
                    <span class="jump-count">{fmt::count(count)}</span>
                })}
            </a>
        }
    };
    let links = move || {
        let first = stop(
            "All",
            all_rows.into(),
            stop_href(Vec::new(), false),
            Signal::derive(move || state.with(|s| s.kinds.is_empty()) && !shows_sections.get()),
        );
        let kinds = view! {
            <For each=move || strip_kinds.get() key=|kind| *kind children=move |kind| {
                let count = Signal::derive(move || {
                    kind_rows.with(|rows| {
                        let row = rows.as_ref()?.iter().find(|(known, _)| *known == kind);
                        Some(row.map_or(0, |(_, count)| *count))
                    })
                });
                let current = Signal::derive(move || state.with(|s| s.kinds.contains(&kind)));
                view! { <li>{stop(kind.label(), count, stop_href(vec![kind], false), current)}</li> }
            } />
        };
        let sections = move || {
            (section_total.get() > 0).then(|| {
                let count = Signal::derive(move || Some(section_total.get()));
                view! {
                    <li>{stop("Book sections", count, stop_href(Vec::new(), true), shows_sections.into())}</li>
                }
            })
        };
        view! { <li class="book-strip-chapters">{first}</li>{kinds}{sections} }.into_any()
    };
    let wide = crate::views::util::at_least_64rem();
    let kinds = Sheets::keeping("search-input", on(|()| {}), &[route::SEARCH_STEPS_FIELD]);
    let strip = move || {
        if !wide.get() {
            let value = Signal::derive(move || {
                if shows_sections.get() {
                    return format!(
                        "{} {}",
                        ui_text(language.get(), "Book sections"),
                        fmt::count(section_total.get())
                    );
                }
                let kinds = state.with(|s| s.kinds.clone());
                let (label, count) = if kinds.is_empty() {
                    (
                        ui_text(language.get(), "All kinds").to_string(),
                        all_rows.get(),
                    )
                } else {
                    // Older addresses may name more than one kind.
                    let names = kinds
                        .iter()
                        .map(|k| ui_text(language.get(), k.label()))
                        .collect::<Vec<_>>()
                        .join(", ");
                    let count = kind_rows.with(|rows| {
                        Some(
                            rows.as_ref()?
                                .iter()
                                .filter(|(kind, _)| kinds.contains(kind))
                                .map(|(_, n)| *n)
                                .sum(),
                        )
                    });
                    (names, count)
                };
                match count {
                    Some(n) => format!("{label} {}", fmt::count(n)),
                    None => label,
                }
            });
            return super::list_choices::single(kinds, "Kind", "Kinds", value, flush_now, links);
        }
        let items = links();
        let track = Signal::derive(move || {
            state.track();
            strip_kinds.track();
        });
        strip_frame(
            ui_text(language.get(), "Kinds").into(),
            "search-strip",
            items.into_any(),
            track,
        )
    };

    // One button of the row: the menu, and a cross that takes its choice away.
    let menu_cell = move |spec: MenuSpec,
                          menu: MenuState,
                          button_text: Signal<Option<String>>,
                          narrowed: Signal<bool>,
                          clear: Callback<()>| {
        view! {
            <div class="search-menu" class:search-menu-on=move || narrowed.get()>
                <FilterMenuButton spec state=menu text=button_text narrowed focus=false short=true />
                {move || narrowed.get().then(|| {
                    let filter = button_text.get_untracked().unwrap_or_default();
                    let name = match language.get() {
                        UiLanguage::English => format!("Clear {filter}"),
                        UiLanguage::German => format!("Filter entfernen: {filter}"),
                    };
                    view! {
                        <button type="button" class="search-menu-clear" aria-label=name on:click=move |_| {
                            clear.run(());
                            // The cross goes away with the choice.
                            focus_without_scroll(&button_id(&spec));
                        }>{icons::close()}</button>
                    }
                })}
            </div>
        }
        .into_any()
    };
    // One menu for each filter. Values of one field combine with OR, as the engine does.
    // The route stays the state: a tick replaces the field's values in the address and the page
    // reads them back without rebuilding, so the panel stays open and the tick keeps focus.
    // Every read of `state` and `counts` is inside a closure below, never in the builder itself.
    let facet_menu = move |group: FacetGroup,
                           spec: MenuSpec,
                           menu: MenuState,
                           noun: (&'static str, &'static str)| {
        let field = group.field;
        let options: Vec<MultiOption> = group
            .values
            .into_iter()
            .map(|value| MultiOption {
                label: facet_label(field, &value),
                value,
                count: 0,
            })
            .collect();
        let labelled: Vec<(String, String)> = options
            .iter()
            .map(|option| (option.value.clone(), option.label.clone()))
            .collect();
        let chosen = Signal::derive(move || {
            state.with(|s| {
                s.facets
                    .iter()
                    .filter(|(name, _)| name == field)
                    .map(|(_, value)| value.clone())
                    .collect::<Vec<_>>()
            })
        });
        let button_text = Signal::derive(move || {
            let names: Vec<String> = chosen.with(|values| {
                values
                    .iter()
                    .map(|value| {
                        labelled
                            .iter()
                            .find(|(known, _)| known.eq_ignore_ascii_case(value))
                            .map_or_else(|| facet_label(field, value), |(_, label)| label.clone())
                    })
                    .collect()
            });
            Some(menu_text(language.get(), &spec, &names))
        });
        let narrowed = Signal::derive(move || chosen.with(|values| !values.is_empty()));
        // `All` keeps the typed text and every other field's choices.
        let all_href = Signal::derive(move || {
            let mut next = state.get();
            next.q = text.get();
            next.facets = set_field_values(&next.facets, field, &[]);
            next.route().href()
        });
        let on_change = Callback::new(move |values: Vec<String>| {
            change_filters(&|s| s.facets = set_field_values(&s.facets, field, &values));
        });
        // Without a result yet there is no count to show.
        let count_of = Callback::new(move |value: String| {
            counts.with(|c| c.as_ref().map(|c| c.facet(field, &value) as usize))
        });
        let clear = Callback::new(move |()| on_change.run(Vec::new()));
        let panel = view! {
            <MultiFilterMenuPanel spec state=menu options chosen all_href count_noun=noun
                on_change count_of />
        };
        (
            menu_cell(spec, menu, button_text, narrowed, clear),
            panel.into_any(),
        )
    };
    let book_spec = MenuSpec {
        field: "book",
        group: "Book",
        all_label: "All books",
        find_label: "Find a book",
        list_label: "Book",
        singular: "book",
        plural: "books",
    };
    let book_library = library.clone();
    let book_text = Signal::derive(move || {
        let names: Vec<String> = state.with(|s| {
            let title = |id: &String| book_library.source(id).map(|book| book.title.clone());
            s.sources.iter().filter_map(title).collect()
        });
        Some(match names.as_slice() {
            // The title of a book needs no word before it.
            [title] => title.clone(),
            names => menu_text(language.get(), &book_spec, names),
        })
    });
    let book_cell = move || {
        let narrowed = Signal::derive(move || state.with(|s| !s.sources.is_empty()));
        let clear = Callback::new(move |()| change_filters(&|s| s.sources.clear()));
        menu_cell(book_spec, book_menu, book_text, narrowed, clear)
    };
    let book_panel = view! {
        <div id=panel_id(&book_spec) class="filter-panel search-books" role="group" aria-label=ui_label("Book")
            hidden=move || !book_menu.open.get()
            on:keydown=move |event| {
                if event.key() == "Escape" {
                    event.prevent_default();
                    book_menu.dismiss(&book_spec);
                }
            }>
            {publication_tools}
        </div>
    };
    let menu_row = {
        let library = library.clone();
        move || {
            option_groups.track();
            let groups = facet_groups.get();
            let kinds = state.with_untracked(|s| s.kinds.clone());
            let mut menus = vec![book_menu];
            let (cells, panels): (Vec<_>, Vec<_>) = groups
                .into_iter()
                .filter_map(|group| {
                    let (mut spec, mut noun) = facet_menu_spec(group.field)?;
                    if let [_] = kinds[..] {
                        spec.group = menu_name(&spec);
                    }
                    // Traps and haunts have ratings too, so a rating does not count creatures alone.
                    let others = |kind| matches!(kind, EntryKind::Trap | EntryKind::Haunt);
                    if group.field == "cr" && kinds.iter().copied().any(others) {
                        noun = match kinds[..] {
                            [kind] => menus::count_noun(kind),
                            _ => ("entry", "entries"),
                        };
                    }
                    let menu = MenuState::new();
                    menus.push(menu);
                    Some(facet_menu(group, spec, menu, noun))
                })
                .unzip();
            one_open(&menus);
            // The limit of the search goes first: the entry whose references are listed.
            let limit = {
                let library = library.clone();
                move || {
                    let name = limit_label(&library)?;
                    let remove = match language.get() {
                        UiLanguage::English => format!("Remove limit: {name}"),
                        UiLanguage::German => format!("Einschränkung entfernen: {name}"),
                    };
                    Some(view! {
                        <button type="button" class="filter-btn filter-btn-on search-limit"
                            aria-label=remove
                            on:click=move |_| {
                                change_filters(&|s| s.linked = None);
                                focus_search_element(".search-strip a, .part-choice button");
                            }>
                            <span>{name}</span>{icons::close()}
                        </button>
                    })
                }
            };
            view! {
                <div class="search-menus">{limit}{cells}{book_cell()}</div>
                {panels}
            }
        }
    };

    let hits_library = library.clone();
    let results = move || match phase.get() {
        Phase::Idle => view! { <SearchStart /> }.into_any(),
        Phase::LoadingIndex => ().into_any(),
        Phase::Failed(detail) => super::util::unreadable(detail),
        Phase::NoLimit { message, no_index } => {
            let mut whole = state.get_untracked();
            whole.linked = None;
            view! {
                <div class="search-none" data-testid="no-limit">
                    <p>{message}</p>
                    {no_index.then(super::util::update_link)}
                    <p><a class="count-action" href=whole.route().href()>{ui_label("Search without this limit")}</a></p>
                </div>
            }
            .into_any()
        }
        Phase::Done { .. } if shows_sections.get() => {
            let limit = pages.get() * PAGE;
            let rows = cached_pages.with_value(|slot| {
                let cached = slot.as_ref()?;
                let rows = section_rows(&cached.index, &cached.query, &cached.sections, limit);
                let rows = rows.into_iter();
                Some(
                    rows.map(|section| {
                        section_hit_view(
                            &hits_library,
                            &section.hit,
                            &section.chapter,
                            &section.anchor,
                        )
                    })
                    .collect_view(),
                )
            });
            view! {
                <ol class="results" data-testid="book-sections">{rows}</ol>
                {more_rows(limit, section_total.get_untracked(), pages)}
            }
            .into_any()
        }
        Phase::Done {
            hits, correction, ..
        } if hits.is_empty() => {
            let hidden = inactive.get_untracked() > 0;
            let current = state.get_untracked();
            let advice = empty_advice(correction.is_some(), hidden, current.filter_count() > 0);
            let did_you_mean = correction.map(|fixed| did_you_mean(&current, &fixed));
            view! {
                <div class="search-none">{did_you_mean}<p>{ui_label(advice)}</p></div>
            }
            .into_any()
        }
        Phase::Done {
            hits,
            groups,
            correction,
            ..
        } => {
            let did_you_mean = correction.map(|fixed| did_you_mean(&state.get_untracked(), &fixed));
            let shown = hits.len();
            let all_relations = addon_labels.with(|state| state.clone().flatten());
            let all_groups = option_groups.with(|state| state.clone().flatten());
            let kinds = state.with_untracked(|s| s.kinds.clone());
            let chosen = state.with_untracked(|s| s.sources.clone());
            let only = match kinds[..] {
                [kind] => Some(kind),
                _ => None,
            };
            let searched = cached_pages
                .with_value(|slot| slot.as_ref().is_some_and(CachedPageResults::has_words));
            let rows = Rows {
                library: hits_library.clone(),
                chosen,
                notes: searched.then_some(rule_notes),
                #[cfg(not(feature = "single-file"))]
                installed: rules_language.installed(),
                #[cfg(not(feature = "single-file"))]
                index: cached_pages
                    .with_value(|slot| slot.as_ref().map(|cache| cache.index.clone())),
                #[cfg(not(feature = "single-file"))]
                prefer_localized: rules_language.active().is_some(),
                spell_lists,
            };
            // An add-on names its label where the kind would stand, and a class option its group.
            let kind_label = |hit: &Hit| -> String {
                let id = EntryId::parse(hit.id.clone()).ok();
                let id = id.as_ref();
                let addon = id.and_then(|id| all_relations.as_ref()?.addon_label(id));
                let group = id.and_then(|id| {
                    crate::class_options::group_of(all_groups.as_ref()?, id)
                        .map(|group| group.singular.clone())
                });
                addon
                    .map(|label| addon_name(label).to_string())
                    .or(group)
                    .unwrap_or_else(|| {
                        let language = language.get();
                        EntryKind::from_slug(&hit.kind)
                            .map_or("", |kind| match language {
                                UiLanguage::English => kind_name(kind),
                                UiLanguage::German => ui_text(language, menus::count_noun(kind).0),
                            })
                            .to_string()
                    })
            };
            let label = |result: &SearchHit| -> String {
                let hit = &result.hit;
                let parent = EntryId::parse(hit.id.clone())
                    .ok()
                    .and_then(|id| row_parent(&rows.library, &id));
                match only {
                    Some(EntryKind::Spell) => result.school.as_ref().map_or_else(
                        || kind_label(hit),
                        |school| ui_facet(language.get(), "school", school).to_owned(),
                    ),
                    // The printings under the row name their books.
                    Some(_) if !result.variants.is_empty() => String::new(),
                    Some(_) => parent.unwrap_or_else(|| rows.book(hit)),
                    None => match parent {
                        Some(parent) => format!("{} · {parent}", kind_label(hit)),
                        None => kind_label(hit),
                    },
                }
            };
            let labels: Vec<(String, String)> = hits
                .iter()
                .map(|result| (result.hit.title.to_lowercase(), label(result)))
                .collect();
            let doubles = repeated(&labels);
            let items = hits
                .iter()
                .zip(&labels)
                .map(|(result, named)| {
                    let mut label = named.1.clone();
                    // Two rows of one name and kind: the book tells them apart.
                    if doubles.contains(named) && result.variants.is_empty() {
                        label = kind_and_book(&label, Some(&rows.book(&result.hit)));
                    }
                    match result.variants.is_empty() {
                        true => rows.row(&result.hit, &label, result.spell_title),
                        false => rows.group(result, &label),
                    }
                })
                .collect_view();
            view! {
                {did_you_mean}
                <ol class="results">{items}</ol>
                {more_rows(shown, groups, pages)}
            }
            .into_any()
        }
    };

    // The number of rows, above a narrowed list. For a search over everything the strip has it, and
    // the line is for a screen reader alone.
    let count_text = Memo::new(move |_| match phase.get() {
        Phase::LoadingIndex => ui_text(language.get(), "Loading search index…").to_string(),
        Phase::NoLimit { .. } => ui_text(language.get(), "No results").to_string(),
        Phase::Done { groups, .. } => {
            let n = match shows_sections.get() {
                true => section_total.get(),
                false => groups,
            };
            match n {
                0 => ui_text(language.get(), "No results").to_string(),
                n => fmt::pluralize(
                    n,
                    ui_text(language.get(), "result"),
                    ui_text(language.get(), "results"),
                ),
            }
        }
        _ => String::new(),
    });
    let count_shows = move || {
        state.with(|s| s.filter_count() > 0 || s.sections)
            || phase.with(|phase| match phase {
                Phase::Done { groups, .. } => *groups == 0,
                Phase::Idle => false,
                _ => true,
            })
    };
    // A screen reader hears the count once, after the typing.
    let announced = RwSignal::new(String::new());
    {
        let library = library.clone();
        let turn = StoredValue::new(0u32);
        crate::views::util::effect(move || {
            option_groups.track();
            let line = count_text.get();
            let language = language.get();
            let scope = state.with(|s| search_scope(&library, s));
            // The same number for other words is news too.
            state.track();
            let id = turn.get_value().wrapping_add(1);
            turn.set_value(id);
            spawn_local(async move {
                js::sleep(ANNOUNCE_MS).await;
                if turn.try_get_value() == Some(id) {
                    announced.try_set(match scope {
                        Some(scope) if !line.is_empty() && language == UiLanguage::German => {
                            format!("{line} · {}", scope.localized_label(language))
                        }
                        Some(scope) if !line.is_empty() => scope.results_line(&line),
                        _ => line,
                    });
                }
            });
        });
    }

    // A link that names a book the library does not hold (an old or mistyped `source=`) matches
    // nothing. Say so in plain words, and give the one action that fixes it: drop the book.
    let missing_library = library.clone();
    let missing_book_hint = move || {
        let known = missing_library.clone();
        let missing = state.with(|s| s.sources.iter().any(|id| known.source(id).is_none()));
        missing.then(move || {
            view! {
                <p class="search-hint" role="status" data-testid="missing-book-hint">
                    <span>{crate::ui_language::label(MISSING_BOOK_LINE, "Ein Buch in diesem Link fehlt in deiner Bibliothek. Deshalb gibt es keine Treffer.")}</span>" "
                    <button class="count-action" type="button"
                        aria-label=ui_label("Remove the missing book from this search")
                        on:click=move |_| {
                            change_filters(&|s| {
                                s.sources.retain(|id| known.source(id).is_some());
                            });
                            // The hint goes away with the book (#983).
                            focus_search_element(".result-count");
                        }>
                        {crate::ui_language::label("Remove it", "Buchfilter entfernen")}
                    </button>
                </p>
            }
        })
    };

    let inactive_action = move || {
        let count = inactive.get();
        (count > 0 && !shows_sections.get()).then(|| {
            let shown = reveal.get();
            let label = match shown {
                true => ui_text(language.get(), "Hide inactive books").to_string(),
                false => match language.get() {
                    UiLanguage::English => format!("+{} in inactive books", fmt::count(count)),
                    UiLanguage::German => format!("+{} in inaktiven Büchern", fmt::count(count)),
                },
            };
            // They stand after the rows of the active books, which can be far below.
            let below = shown
                && phase.with(|p| {
                    matches!(p, Phase::Done { hits, active_shown, .. }
                        if *active_shown > 0 && *active_shown < hits.len())
                });
            view! {
                <button class="count-action" type="button" id="inactive-matches"
                    aria-expanded=shown.to_string()
                    on:click=move |_| {
                        reveal.update(|show| *show = !*show);
                        // The button is built again with its new words.
                        request_animation_frame(|| focus_without_scroll("inactive-matches"));
                    }>
                    {label}
                </button>
                {below.then(|| view! {
                    <button class="count-action" type="button" aria-label=ui_label("Jump to inactive matches")
                        on:click=move |_| focus_search_element(".results .inactive-hit > :is(a, details > summary)")>
                        "Go to them"
                    </button>
                })}
            }
        })
    };

    // A search is remembered when the reader uses it: Enter, or a row that they open. One among the
    // references of an entry is left out, because a scope cannot hold it and a later library may lack
    // the entry.
    let remember = {
        let library = library.clone();
        Callback::new(move |()| {
            if state.with_untracked(|s| s.linked.is_none()) {
                let scope = state.with_untracked(|s| search_scope(&library, s));
                let words = text.get_untracked();
                spawn_local(async move {
                    crate::views::recent_searches::record(&words, scope).await;
                });
            }
        })
    };
    let editing_link = Memo::new(move |_| field.link.with(Option::is_some));
    let invalid_link = RwSignal::new(false);
    // Back and Forward can switch between local and shared results for the same query.
    // Track the route because those history entries have identical SearchState values.
    crate::views::util::effect(move || {
        route.track();
        field.link.set(None);
        invalid_link.set(false);
    });
    field.wire(Wired {
        typed: Callback::new(move |()| {
            invalid_link.set(false);
            if field.link.with_untracked(Option::is_some) {
                typing_gen.update_untracked(|g| *g += 1);
            } else {
                schedule();
            }
        }),
        flush: Callback::new(move |()| flush_now()),
        submit: Callback::new(move |()| {
            if let Some(link) = field.link.get_untracked() {
                let Some(hash) =
                    super::share_entry::pasted(&link, &super::share_set::page_address())
                else {
                    invalid_link.set(true);
                    field.focus();
                    return;
                };
                // Otherwise WebKit can scroll back to the selection after jumping to a heading.
                if let Some(input) = field.input.get_untracked() {
                    let _ = input.blur();
                }
                text.set(state.with_untracked(|s| s.q.clone()));
                field.link.set(None);
                route::navigate_hash(&hash);
                return;
            }
            flush_now();
            remember.run(());
            if pointer_is_fine() {
                // Enter ends the typing: the next Tab stop after the count is the first result.
                focus_search_element(".result-count");
            } else if let Some(input) = field.input.get_untracked() {
                // A phone puts its keyboard away.
                let _ = input.blur();
            }
        }),
        to_rows: Callback::new(move |()| {
            if editing_link.get_untracked() {
                focus_search_element("#open-search-link");
            } else {
                step_rows(true);
            }
        }),
    });
    // Escape leaves the search from anywhere on the page. A menu that is open takes the first one.
    let escape = window_event_listener(leptos::ev::keydown, move |ev| {
        if ev.key() == "Escape"
            && !ev.default_prevented()
            && !ev.is_composing()
            && document()
                .query_selector("dialog[open]")
                .ok()
                .flatten()
                .is_none()
        {
            ev.prevent_default();
            route::leave_search();
        }
    });
    on_cleanup(move || escape.remove());

    let missing_filter = Signal::derive(move || {
        if dropped_filter.with(|lost| {
            lost.as_ref()
                .is_some_and(|target| route.with(|r| r == target))
        }) {
            return true;
        }
        search_ms.get().is_some()
            && state.with(|s| {
                s.facets.iter().any(|(field, value)| {
                    eligible_facets.with(|all| {
                        !all.iter().any(|(key, values)| {
                            key == field && values.iter().any(|v| v.eq_ignore_ascii_case(value))
                        })
                    })
                })
            })
    });
    let idle = move || phase.with(|phase| matches!(phase, Phase::Idle));
    let has_strip = Memo::new(move |_| {
        idle()
            || all_rows.get().is_none_or(|rows| rows > 0)
            || section_total.get() > 0
            || state.with(|s| s.filter_count() > 0)
    });
    // The menus narrow entries, so the list of sections has none.
    let has_menus = Memo::new(move |_| {
        !idle()
            && !shows_sections.get()
            && (all_rows.get().is_some_and(|rows| rows > 0) || state.with(|s| s.filter_count() > 0))
    });
    let narrowed = move || state.with(|s| !s.kinds.is_empty() || s.linked.is_some());
    view! {
        <div class="search-page">
            <h1 class="sr-only">{ui_label("Search")}</h1>
            <Show when=move || editing_link.get()>
                <div class="open-link">
                    <button type="submit" form="search-form" id="open-search-link" class="btn btn-primary">{ui_label("Open link")}</button>
                    {move || invalid_link.get().then(|| view! {
                        <p class="error" role="alert">{ui_label("Use a Cast Iron link to a rule, heading or filtered list.")}</p>
                    })}
                </div>
            </Show>
            <div class="search-parts" hidden=move || editing_link.get() class:search-alone=move || !has_strip.get()
                on:keydown=tab_in_kinds>
                <Show when=move || has_strip.get()>{strip}</Show>
                {kinds.dialog(|| false)}
                <section
                    class="results-region"
                    id=LIST_ID
                    aria-label=ui_label("Results")
                    data-search-loading=move || phase.with(|p| matches!(p, Phase::LoadingIndex).then_some(""))
                    data-search-ms=move || search_ms.get().map(|ms| format!("{ms:.2}"))
                    data-index-ms=move || index_ms.get().map(|ms| format!("{ms:.1}"))
                    data-query=move || state.with(|s| s.q.clone())
                >
                    <div class="search-tools" class:search-narrowed=narrowed>
                        // Hidden, not taken away: a panel that the reader has open stays.
                        <div class="search-filters" hidden=move || !has_menus.get()>
                            {menu_row}
                            {book_panel}
                        </div>
                        {super::saved_searches::actions(
                            Callback::new(move |()| flush_now()),
                            Signal::derive(move || state.with(|s| text.with(|typed| *typed != s.q))),
                            missing_filter,
                        )}
                        <p class="result-count" tabindex="-1" hidden=idle>
                            <span class:sr-only=move || !count_shows()>{move || count_text.get()}</span>
                            {inactive_action}
                        </p>
                    </div>
                    <p class="sr-only" role="status">{move || announced.get()}</p>
                    {missing_book_hint}
                    <div
                        on:keydown=move |ev: web_sys::KeyboardEvent| {
                            let down = ev.key() == "ArrowDown";
                            if (down || ev.key() == "ArrowUp") && step_rows(down) {
                                ev.prevent_default();
                            }
                        }
                        on:click=move |ev| {
                            let link = event_target::<web_sys::Element>(&ev).closest(".hit a");
                            if link.is_ok_and(|link| link.is_some()) && !idle() {
                                // The link follows after this. Back then finds the words that were typed.
                                flush_now();
                                remember.run(());
                            }
                        }>
                        {results}
                    </div>
                </section>
            </div>
        </div>
    }
}

/// A native dialog can send Tab to the browser toolbar, where Escape no longer closes
/// the sheet (#1284). Leave the order between the links to the browser.
fn tab_in_kinds(event: web_sys::KeyboardEvent) {
    if event.key() != "Tab"
        || event.default_prevented()
        || event.alt_key()
        || event.ctrl_key()
        || event.meta_key()
    {
        return;
    }
    let target = event_target::<web_sys::Element>(&event);
    let (from, to) = if event.shift_key() {
        // The heading takes focus on opening but is outside the Tab order.
        (
            ".tool-sheet-head h2, .single-choices > li:first-child a",
            ".search-parts dialog[open] .tool-sheet-foot button",
        )
    } else {
        (
            ".tool-sheet-foot button",
            ".search-parts dialog[open] .single-choices a",
        )
    };
    if target.matches(from).unwrap_or(false) && super::tool::focus_field(to) {
        event.prevent_default();
    }
}

/// The kinds of the strip: the order of Home, with the rules after the feats.
fn strip_order() -> Vec<EntryKind> {
    let mut order = Vec::with_capacity(EntryKind::ALL.len());
    for kind in menus::PRIMARY.into_iter().chain(menus::MORE) {
        order.push(kind);
        if kind == EntryKind::Feat {
            order.push(EntryKind::Rule);
        }
    }
    let rest = EntryKind::ALL.into_iter();
    let rest: Vec<EntryKind> = rest.filter(|kind| !order.contains(kind)).collect();
    order.extend(rest);
    order
}

/// The end of a list that goes on: how much of it is on screen, and the way to the next part.
fn more_rows(shown: usize, all: usize, pages: RwSignal<usize>) -> Option<AnyView> {
    (shown < all).then(|| {
        view! {
            <p class="search-more">
                <span class="muted">{fmt::count(shown)}{crate::ui_language::label(" of ", " von ")}{fmt::count(all)}</span>
                <button class="btn" type="button" on:click=move |_| {
                    pages.update(|p| *p += 1);
                    route::keep_shown(pages.get_untracked() as u32);
                }>
                    {crate::ui_language::label("Show more results", "Weitere Ergebnisse anzeigen")}
                </button>
            </p>
        }
        .into_any()
    })
}

/// Moves the focus one row down or up, from the field to the first row and back. False when there is
/// no row to go to.
fn step_rows(down: bool) -> bool {
    let rows = document().query_selector_all(".search-page .hit-link");
    let Ok(rows) = rows else { return false };
    // The printings of a closed row are no rows.
    let shows = |row: &web_sys::HtmlElement| {
        row.tag_name() == "SUMMARY"
            || (row.closest("details:not([open])")).is_ok_and(|closed| closed.is_none())
    };
    let rows: Vec<web_sys::HtmlElement> = (0..rows.length())
        .filter_map(|at| rows.item(at)?.dyn_into::<web_sys::HtmlElement>().ok())
        .filter(shows)
        .collect();
    let active = document().active_element();
    let at = rows.iter().position(|row| {
        active
            .as_ref()
            .is_some_and(|active| row.is_same_node(Some(active)))
    });
    let next = match (at, down) {
        (None, true) => 0,
        (Some(at), true) => at + 1,
        (Some(0), false) => {
            focus_search_element("#search-input");
            return true;
        }
        (Some(at), false) => at - 1,
        (None, false) => return false,
    };
    match rows.get(next) {
        Some(row) => row.focus().is_ok(),
        None => false,
    }
}

/// Loads the index once. With `show`, flags the loading state while waiting. `alive` is checked
/// after each wait, so a task whose screen was disposed stops before it touches a signal.
async fn ensure_index(
    library: &crate::library::Library,
    index: RwSignal<Option<Rc<SearchIndex>>, LocalStorage>,
    index_ms: RwSignal<Option<f64>>,
    phase: RwSignal<Phase>,
    show: bool,
    alive: impl Fn() -> bool,
) -> Option<Rc<SearchIndex>> {
    // A run that starts after the reader left the screen finds the signal disposed. Reading a
    // disposed signal panics, and a panic in a task that an effect started can stop the page
    // from following the address bar (#468).
    match index.try_get_untracked() {
        None => return None,
        Some(Some(idx)) => return Some(idx),
        Some(None) => {}
    }
    if show {
        phase.set(Phase::LoadingIndex);
        // Let the browser paint the message before the index decodes on this thread.
        js::sleep(0).await;
        if !alive() {
            return None;
        }
    }
    let started = now();
    let loaded = library.search_index().await;
    if !alive() {
        return None;
    }
    match loaded {
        Ok(idx) => {
            if index_ms.get_untracked().is_none() {
                index_ms.set(Some(now() - started));
            }
            index.set(Some(idx.clone()));
            Some(idx)
        }
        Err(error) => {
            if show {
                phase.set(Phase::Failed(error.to_string()));
            }
            None
        }
    }
}

/// Scrolls the page back to the start of the results when it is above the view.
fn results_to_start() {
    let Some(window) = web_sys::window() else {
        return;
    };
    let Some(status) = window
        .document()
        .and_then(|document| document.query_selector(".results-region").ok().flatten())
    else {
        return;
    };
    // Even a positive top can be behind the pinned Kind field.
    let edge = document()
        .query_selector(".search-parts .part-choice")
        .ok()
        .flatten()
        .map_or(0.0, |bar| bar.get_bounding_client_rect().bottom());
    if status.get_bounding_client_rect().top() < edge {
        route::scroll_to_anchor(LIST_ID);
    }
}

/// The control that an event came from, when it has the focus.
fn focused_target(event: &web_sys::Event) -> Option<web_sys::HtmlElement> {
    let target = event_target::<web_sys::HtmlElement>(event);
    let active = web_sys::window()?.document()?.active_element()?;
    let same = active.is_same_node(Some(target.as_ref()));
    same.then_some(target)
}

/// Gives the focus back to `input` when nothing else has taken it. The place of a keyboard reader
/// stays in view; a mouse reader's list does not move.
fn keep_focus(input: &web_sys::HtmlElement) {
    let lost = web_sys::window()
        .and_then(|window| window.document())
        .and_then(|document| document.active_element())
        .is_none_or(|active| active.tag_name() == "BODY");
    if !lost || !input.is_connected() {
        return;
    }
    let options = web_sys::FocusOptions::new();
    options.set_prevent_scroll(true);
    let _ = input.focus_with_options(&options);
    if input.matches(":focus-visible").unwrap_or(false) {
        scroll_nearest(input);
    }
}

fn focus_search_element(selector: &str) {
    if let Some(target) = web_sys::window()
        .and_then(|window| window.document())
        .and_then(|document| document.query_selector(selector).ok().flatten())
        .and_then(|element| element.dyn_into::<web_sys::HtmlElement>().ok())
    {
        let _ = target.focus();
    }
}

/// One book-section row: its title, the book, and the chapter page at the row's anchor.
fn section_hit_view(
    library: &crate::library::Library,
    hit: &Hit,
    chapter: &str,
    anchor: &str,
) -> impl IntoView + use<> {
    let href = Route::BookChapter {
        source: hit.source.clone(),
        chapter: chapter.to_string(),
        anchor: (!anchor.is_empty()).then(|| anchor.to_string()),
    }
    .href();
    let book = library
        .source(&hit.source)
        .map_or_else(|| hit.source.clone(), |source| source.title.clone());
    let title = marked(&hit.title, &hit.title_matches);
    view! {
        <li class="hit hit-section">
            <a class="hit-link section-hit-link" href=href>
                <span class="hit-title">{title}</span>
                <span class="hit-meta">{book}</span>
            </a>
        </li>
    }
}

/// The entry that an affliction or a racial trait belongs to. Many carry one title, such as
/// `Poison (Ex)`, and only their creature tells them apart (#975).
pub fn row_parent(library: &crate::library::Library, id: &EntryId) -> Option<String> {
    let stub = library.stub(id)?;
    if !matches!(stub.kind, EntryKind::Affliction | EntryKind::RacialTrait) {
        return None;
    }
    let parent = library.stub(stub.parent.as_ref()?)?;
    Some(parent.title.clone())
}

fn inactive_hit(library: &crate::library::Library, hit: &Hit) -> bool {
    EntryId::parse(hit.id.clone()).is_ok_and(|id| !library.is_entry_active(&id))
}

/// The pairs that stand in `rows` more than once.
fn repeated(rows: &[(String, String)]) -> BTreeSet<(String, String)> {
    let mut seen = BTreeSet::new();
    let mut repeated = BTreeSet::new();
    for row in rows {
        if !seen.insert(row) {
            repeated.insert(row.clone());
        }
    }
    repeated
}

/// How many letters of an excerpt stand before its match: the match must show in one line.
const LEAD: usize = 34;

/// The excerpt from a little before its first match.
fn from_match(snippet: &Snippet) -> Snippet {
    let Some(&(first, _)) = snippet.matches.first() else {
        return snippet.clone();
    };
    let Some(before) = snippet.text.get(..first) else {
        return snippet.clone();
    };
    let Some((far, _)) = before.char_indices().rev().nth(LEAD) else {
        return snippet.clone();
    };
    // At the start of a word, or at the match when it stands in a long one.
    let space = before[far..].find(char::is_whitespace);
    let cut = space.map_or(first, |at| {
        let rest = &before[far + at..];
        far + at + (rest.len() - rest.trim_start().len())
    });
    const MARK: &str = "… ";
    let shift = |at: usize| at - cut + MARK.len();
    Snippet {
        text: format!("{MARK}{}", &snippet.text[cut..]),
        matches: snippet
            .matches
            .iter()
            .map(|&(from, to)| (shift(from), shift(to)))
            .collect(),
    }
}

/// Draws the rows of a list.
struct Rows {
    library: crate::library::Library,
    /// The books that the reader chose.
    chosen: Vec<String>,
    notes: Option<RwSignal<RuleNotes>>,
    #[cfg(not(feature = "single-file"))]
    installed: Option<crate::rules_language::PackView>,
    #[cfg(not(feature = "single-file"))]
    index: Option<Rc<SearchIndex>>,
    #[cfg(not(feature = "single-file"))]
    prefer_localized: bool,
    spell_lists: ReadSignal<Option<Option<Rc<SpellLists>>>, LocalStorage>,
}

impl Rows {
    fn title(&self, hit: &Hit) -> AnyView {
        let english = marked(&hit.title, &hit.title_matches);
        #[cfg(not(feature = "single-file"))]
        if let Some(pack) = &self.installed {
            let printing = self
                .index
                .as_deref()
                .and_then(|index| crate::search_run::printing_id(index, hit));
            let localized = printing
                .as_ref()
                .and_then(|id| pack.overlay(id))
                .and_then(|overlay| overlay.title.clone());
            let provisional = printing
                .as_ref()
                .is_some_and(|id| pack.shows_provisional(id));
            let locale = pack.locale().to_owned();
            return match (self.prefer_localized, localized) {
                (true, Some(title)) => view! {
                    <span lang=locale.clone()>{title}</span>
                    <small class="hit-other-name" lang="en">{english}</small>
                    {provisional.then(super::translated::provisional_label)}
                }
                .into_any(),
                (false, Some(title)) => view! {
                    {english}
                    <small class="hit-other-name" lang=locale.clone()>{title}</small>
                    {provisional.then(super::translated::provisional_label)}
                }
                .into_any(),
                (true, None) => view! {
                    <span lang="en">{english}</span>
                    {super::translated::fallback("English fallback")}
                }
                .into_any(),
                (false, None) => english.into_any(),
            };
        }
        english.into_any()
    }

    /// The title of the book of a row: the book that revised it, else the one that the reader chose,
    /// else one member book, the first while it is active, else the best active one
    /// (`Library::row_book`). The entry header applies the same rule to the full `source_ids`.
    fn book(&self, hit: &Hit) -> String {
        let library = &self.library;
        let stub = EntryId::parse(hit.id.clone())
            .ok()
            .and_then(|id| library.stub(&id));
        let id = match stub {
            Some(stub) => crate::membership::listed_book(
                crate::membership::revision_source(stub, &hit.source),
                stub,
                &self.chosen,
                || library.row_book(stub),
            ),
            None => Some(hit.source.as_str()),
        };
        let title = |id: &str| library.source(id).map(|source| source.title.clone());
        id.map_or_else(String::new, |id| {
            title(id).unwrap_or_else(|| id.to_string())
        })
    }

    /// A complete spell title match can show the effect in place of the
    /// excerpt. Keep its text out of the accessible name in either case.
    fn excerpt(
        &self,
        hit: &Hit,
        heading: Option<&Snippet>,
        spell_title: bool,
    ) -> (Option<String>, Option<AnyView>) {
        let lists = self.spell_lists;
        let notes = self.notes.filter(|_| hit.kind == EntryKind::Rule.slug());
        // The row has its full height from the start, so a late excerpt moves no row under a finger.
        let awaited = notes.is_some() && awaits_excerpt(hit);
        let stored = heading.unwrap_or(&hit.snippet).clone();
        if !awaited && !spell_title && stored.text.is_empty() {
            return (None, None);
        }
        let (id, note_id) = (format!("hit-snippet-{}", hit.id), hit.id.clone());
        // The text and its wrapping change together when a line arrives.
        // Share the lookup and leave ordinary excerpts out of the list load.
        let effect = spell_title.then(|| {
            let id = note_id.clone();
            Memo::new(move |_| {
                lists.with(|lists| crate::spell_row::effect(lists.as_ref()?.as_deref()?, &id))
            })
        });
        let has_effect = move || effect.is_some_and(|line| line.with(Option::is_some));
        let words = move || {
            if let Some(text) = effect.and_then(|line| line.get()) {
                return marked(&text, &[]);
            }
            let noted = notes.and_then(|notes| {
                notes.with(|notes| note_on(notes, &note_id).and_then(|note| note.excerpt.clone()))
            });
            let shown = from_match(noted.as_ref().unwrap_or(&stored));
            marked(&shown.text, &shown.matches)
        };
        let view = view! {
            <span class="hit-snippet" class:hit-gist=has_effect id=id.clone() aria-hidden="true">{words}</span>
        };
        (Some(id), Some(view.into_any()))
    }

    // A spell found partly by its title and partly by its text still
    // needs the actual matching excerpt on a phone.
    fn show_text(hit: &Hit, spell_title: bool) -> bool {
        hit.title_matches.is_empty()
            || (!spell_title
                && crate::spell_row::is_spell(&hit.kind, &hit.id)
                && !hit.snippet.matches.is_empty())
    }

    /// One result. A rule, and a feature that the words matched, open at their place in the page.
    fn row(&self, hit: &Hit, label: &str, spell_title: bool) -> AnyView {
        let id = EntryId::parse(hit.id.clone()).ok();
        let is_rule = hit.kind == EntryKind::Rule.slug();
        let link = {
            let alias = hit
                .alias
                .clone()
                .filter(|_| is_rule || feature_alias_kind(&hit.kind));
            move |note: Option<&RuleNote>| match &id {
                Some(id) => Route::Entry {
                    id: id.clone(),
                    anchor: note
                        .and_then(|note| note.anchor.clone())
                        .or_else(|| alias.clone()),
                    book: None,
                    chain: None,
                    section: None,
                    arch: Default::default(),
                }
                .href(),
                None => Route::Home.href(),
            }
        };
        let (notes, note_id) = (self.notes.filter(|_| is_rule), hit.id.clone());
        let href = move || match notes {
            Some(notes) => notes.with(|notes| link(note_on(notes, &note_id))),
            None => link(None),
        };
        let title = self.title(hit);
        let (described_by, excerpt) = self.excerpt(hit, None, spell_title);
        let inactive = inactive_hit(&self.library, hit);
        let label = with_inactive(label, inactive);
        view! {
            <li class="hit" class:inactive-hit=inactive class:hit-text=Self::show_text(hit, spell_title)>
                <a class="hit-link" id=format!("hit-{}", hit.id) href=href aria-describedby=described_by>
                    <span class="hit-title">{title}</span>
                    <span class="hit-meta">{label}</span>
                    {excerpt}
                </a>
            </li>
        }
        .into_any()
    }

    /// The printings of one name and kind: a row that opens in place.
    fn group(&self, result: &SearchHit, label: &str) -> AnyView {
        let hit = &result.hit;
        let inactive = inactive_hit(&self.library, hit);
        let title = self.title(hit);
        // The heading that matches says why a title without the typed word is here (#975), unless the
        // words of the text say it.
        let heading = result.heading.as_ref();
        let heading = heading.filter(|_| hit.snippet.matches.is_empty());
        let (described_by, excerpt) = self.excerpt(hit, heading, result.spell_title);
        let count = result.variants.len() + 1;
        let printings = std::iter::once(hit).chain(&result.variants);
        let printings = printings.map(|hit| self.row(hit, &self.book(hit), result.spell_title));
        let printings = printings.collect_view();
        let label = with_inactive(label, inactive);
        view! {
            <li class="hit hit-group" class:inactive-hit=inactive class:hit-text=Self::show_text(hit, result.spell_title)>
                <details class="source-variants">
                    <summary class="hit-link" aria-describedby=described_by>
                        <span class="hit-title">{title}</span>
                        <span class="hit-meta">
                            {label}" "
                            <span class="hit-more">
                                <span aria-hidden="true">{fmt::count(count)}</span>
                                <span class="sr-only">
                                    {fmt::pluralize(count, "publication entry", "publication entries")}
                                </span>
                                {icons::chevron_down("hit-chevron")}
                            </span>
                        </span>
                        {excerpt}
                    </summary>
                    <ul>{printings}</ul>
                </details>
            </li>
        }
        .into_any()
    }
}

fn with_inactive(label: &str, inactive: bool) -> String {
    match (inactive, label) {
        (false, _) => label.to_string(),
        (true, "") => "Inactive".to_string(),
        (true, _) => format!("{label} · Inactive"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::facets::*;

    #[test]
    fn highlight_splits_on_ranges() {
        let text = "Fire the fireball";
        let segs = highlight_segments(text, &[(0, 4), (9, 13)]);
        assert_eq!(
            segs,
            vec![(0, 4, true), (4, 9, false), (9, 13, true), (13, 17, false)]
        );
        let joined: String = segs.iter().map(|&(a, b, _)| &text[a..b]).collect();
        assert_eq!(joined, text);
    }

    #[test]
    fn highlight_ignores_bad_ranges_and_merges_overlaps() {
        let text = "héllo wörld";
        // (1,2) splits the two-byte é; (50,60) is out of bounds; (3,3) is empty.
        let segs = highlight_segments(text, &[(1, 2), (50, 60), (3, 3), (0, 3), (3, 6)]);
        assert_eq!(segs[0], (0, 6, true));
        assert_eq!(highlight_segments("", &[(0, 1)]), vec![]);
        assert_eq!(highlight_segments("abc", &[]), vec![(0, 3, false)]);
    }

    #[test]
    fn facets_follow_the_selected_kinds() {
        assert!(facet_fields_for(&[]).is_empty());
        let spell = facet_fields_for(&[EntryKind::Spell]);
        assert_eq!(
            spell.iter().map(|f| f.0).collect::<Vec<_>>(),
            ["school", "class", "spell_level"]
        );
        let both = facet_fields_for(&[EntryKind::Spell, EntryKind::Feat, EntryKind::Spell]);
        assert_eq!(both.len(), 4);
        let facets = vec![
            ("school".to_string(), "evocation".to_string()),
            ("cr".to_string(), "5".to_string()),
        ];
        assert_eq!(
            prune_facets(&facets, &[EntryKind::Spell]),
            vec![("school".to_string(), "evocation".to_string())]
        );
        assert!(prune_facets(&facets, &[]).is_empty());
    }

    #[test]
    fn new_kinds_offer_their_facets() {
        for (kind, field) in [
            (EntryKind::Race, "race_group"),
            (EntryKind::Trait, "trait_category"),
            (EntryKind::Archetype, "archetype_class"),
            (EntryKind::ClassOption, "group"),
            (EntryKind::RacialTrait, "racial_trait_race"),
            (EntryKind::Affliction, "affliction_type"),
        ] {
            assert_eq!(facet_fields_for(&[kind])[0].0, field);
        }
    }

    #[test]
    fn a_list_page_keeps_the_facets_that_its_kind_offers() {
        let facet = |f: &str, v: &str| (f.to_string(), v.to_string());
        let url = [
            facet("feat_type", "Combat"),
            facet("school", "evocation"),
            facet("feat_type", "General"),
        ];
        assert_eq!(
            prune_facets(&url, &[EntryKind::Spell]),
            [facet("school", "evocation")]
        );
        assert!(prune_facets(&url, &[EntryKind::Trap]).is_empty());
        // A class option's group and a racial trait's race are index facets like the others.
        let group = [facet("group", "rage-power")];
        assert_eq!(prune_facets(&group, &[EntryKind::ClassOption]), group);
        assert!(prune_facets(&group, &[EntryKind::Feat]).is_empty());
        let race = [facet("racial_trait_race", "dwarf")];
        assert_eq!(prune_facets(&race, &[EntryKind::RacialTrait]), race);
        assert_eq!(facet_label("affliction_type", "poison"), "Poison");
    }

    #[test]
    fn a_group_and_a_race_read_by_the_title_the_library_registered() {
        // Before the library has read its data the slug reads as words.
        assert_eq!(facet_label("group", "arcane-discovery"), "Arcane Discovery");
        assert_eq!(facet_label("racial_trait_race", "half-elf"), "Half Elf");
        register_facet_titles(
            "group",
            [(
                "arcane-discovery".to_string(),
                "Arcane discoveries".to_string(),
            )],
        );
        register_facet_titles(
            "racial_trait_race",
            [("half-elf".to_string(), "Half-Elf".to_string())],
        );
        assert_eq!(
            facet_label("group", "arcane-discovery"),
            "Arcane discoveries"
        );
        assert_eq!(facet_label("racial_trait_race", "half-elf"), "Half-Elf");
        // A title belongs to its field.
        assert_eq!(facet_label("cr", "half-elf"), "half-elf");
    }

    #[test]
    fn facet_labels_read_well_and_leave_values_alone() {
        assert_eq!(facet_label("race_group", "monster_race"), "Monster races");
        assert_eq!(facet_label("race_group", "other_race"), "Other races");
        assert_eq!(facet_label("class_type", "npc"), "NPC");
        // Every lowercase creature type reads as a title, not as its index value.
        for (value, label) in [
            ("aberration", "Aberration"),
            ("animal", "Animal"),
            ("construct", "Construct"),
            ("dragon", "Dragon"),
            ("fey", "Fey"),
            ("humanoid", "Humanoid"),
            ("magical beast", "Magical Beast"),
            ("monstrous humanoid", "Monstrous Humanoid"),
            ("ooze", "Ooze"),
            ("outsider", "Outsider"),
            ("plant", "Plant"),
            ("undead", "Undead"),
            ("vermin", "Vermin"),
        ] {
            assert_eq!(facet_label("creature_type", value), label);
        }
        assert_eq!(facet_label("size", "gargantuan"), "Gargantuan");
        assert_eq!(facet_label("class_type", "base"), "Base");
        assert_eq!(facet_label("trait_category", "combat"), "Combat");
        assert_eq!(
            facet_label("archetype_class", "arcane archer"),
            "Arcane Archer"
        );
        assert_eq!(
            facet_label("archetype_class", "knight of the road"),
            "Knight of the Road"
        );
        assert_eq!(
            facet_label("archetype_class", "Knight Of The Road"),
            "Knight of the Road"
        );
        assert_eq!(facet_label("archetype_class", "the road"), "The Road");
        // The index holds the slug of the class (#976).
        assert_eq!(
            facet_label("archetype_class", "unchained-summoner"),
            "Unchained Summoner"
        );
        // Two pages that are no class have archetypes (#1064).
        assert_eq!(facet_label("archetype_class", "familiar"), "Familiar");
        assert_eq!(
            facet_label("archetype_class", "animal-companion"),
            "Animal Companion"
        );
        // Fields that already read well are not touched.
        assert_eq!(facet_label("school", "evocation"), "Evocation");
        assert_eq!(facet_label("cr", "1/2"), "1/2");
        assert_eq!(facet_label("race_group", "unheard_of"), "unheard_of");
        // Spell level 0 reads as the word the rest of the app uses; other values stay numeric.
        assert_eq!(facet_label("spell_level", "0"), "Cantrips");
        assert_eq!(facet_label("spell_level", "5"), "5");
    }

    #[test]
    fn sizes_sort_from_fine_to_colossal() {
        let mut values: Vec<String> = [
            "medium",
            "colossal",
            "tiny",
            "Huge",
            "fine",
            "large",
            "gargantuan",
            "small",
            "diminutive",
        ]
        .map(String::from)
        .to_vec();
        sort_facet_values("size", &mut values);
        assert_eq!(
            values,
            [
                "fine",
                "diminutive",
                "tiny",
                "small",
                "medium",
                "large",
                "Huge",
                "gargantuan",
                "colossal"
            ]
        );
    }

    #[test]
    fn facet_pairs_sort_with_their_counts() {
        let mut pairs: Vec<(String, u32)> =
            vec![("10".into(), 1), ("2".into(), 5), ("1/2".into(), 7)];
        sort_facet_pairs("cr", &mut pairs);
        assert_eq!(pairs[0], ("1/2".to_string(), 7));
        assert_eq!(pairs[2], ("10".to_string(), 1));
    }

    #[test]
    fn challenge_ratings_sort_numerically_from_eighths_to_thirty() {
        // The corpus order is alphabetical (1/2, 1/3, 1/4, 1/6, 1/8, 1, 10, 2), which would
        // put a tenth above a second and every fraction before the whole numbers.
        let mut pairs: Vec<(String, u32)> = [
            "30", "3", "1/8", "20", "1/2", "10", "1/6", "2", "1/4", "1", "1/3", "12",
        ]
        .into_iter()
        .map(|value| (value.to_string(), 1))
        .collect();
        sort_facet_pairs("cr", &mut pairs);
        let order: Vec<&str> = pairs.iter().map(|(value, _)| value.as_str()).collect();
        assert_eq!(
            order,
            [
                "1/8", "1/6", "1/4", "1/3", "1/2", "1", "2", "3", "10", "12", "20", "30"
            ]
        );
    }

    #[test]
    fn the_page_passes_its_words_and_filters_to_the_engine() {
        let state = SearchState {
            q: "fire".into(),
            kinds: vec![EntryKind::Spell, EntryKind::Feat],
            sources: vec!["apg".into()],
            facets: vec![("school".into(), "evocation".into())],
            ..Default::default()
        };
        let query = state.query(usize::MAX);
        assert_eq!(query.text, state.q);
        assert_eq!(query.limit, usize::MAX);
        assert_eq!(query.filters.kinds, ["spell", "feat"]);
        assert_eq!(query.filters.sources, state.sources);
        assert_eq!(query.filters.facets, state.facets);
        assert!(SearchState::default().query(0).filters.is_empty());
    }

    #[test]
    fn every_facet_field_has_a_menu_that_names_it() {
        for kind in EntryKind::ALL {
            for (field, _) in facet_fields_of(kind) {
                let (spec, (singular, plural)) = facet_menu_spec(field)
                    .unwrap_or_else(|| panic!("{field} of {kind:?} has no menu"));
                assert_eq!(spec.field, *field);
                assert_ne!(singular, plural, "{field}");
                assert!(spec.all_label.starts_with("All "), "{field}");
            }
        }
        assert!(facet_menu_spec("no_such_field").is_none());
        // Kinds chosen together show their menus together: no two buttons read the same.
        let mut groups: Vec<&str> = EntryKind::ALL
            .into_iter()
            .flat_map(facet_fields_of)
            .filter_map(|(field, _)| facet_menu_spec(field))
            .map(|(spec, _)| spec.group)
            .collect();
        groups.sort_unstable();
        let total = groups.len();
        groups.dedup();
        // `class_type` is offered by two kinds and `cr` by three, and each is one field.
        assert_eq!(groups.len(), total - 3, "{groups:?}");
        assert_eq!(
            facet_menu_spec("creature_type").map(|(spec, _)| spec.group),
            Some("Creature type")
        );
        assert_eq!(
            facet_menu_spec("cr").map(|(spec, _)| spec.group),
            Some("CR")
        );
    }

    #[test]
    fn the_strip_has_every_kind_once_with_the_rules_after_the_feats() {
        let order = strip_order();
        assert_eq!(
            order[..5],
            [
                EntryKind::Spell,
                EntryKind::Creature,
                EntryKind::Feat,
                EntryKind::Rule,
                EntryKind::Item
            ]
        );
        for kind in EntryKind::ALL {
            assert_eq!(order.iter().filter(|known| **known == kind).count(), 1);
        }
    }

    #[test]
    fn an_excerpt_starts_a_little_before_its_match() {
        let text = "The caster chooses one target within range and it takes fire damage at once";
        let at = text.find("fire").unwrap();
        let cut = from_match(&Snippet {
            text: text.into(),
            matches: vec![(at, at + 4)],
        });
        assert!(cut.text.starts_with("… "), "{}", cut.text);
        let (from, to) = cut.matches[0];
        assert_eq!(&cut.text[from..to], "fire");
        assert!(cut.text[..from].chars().count() <= LEAD + 2);
        // One near the start stays whole.
        let near = Snippet {
            text: "A fire burns".into(),
            matches: vec![(2, 6)],
        };
        assert_eq!(from_match(&near).text, near.text);
    }

    #[test]
    fn choosing_values_of_a_field_leaves_the_other_fields_alone() {
        let facet = |f: &str, v: &str| (f.to_string(), v.to_string());
        let facets = vec![facet("cr", "10"), facet("size", "large"), facet("cr", "11")];
        let values = ["12".to_string(), "1/2".to_string()];
        assert_eq!(
            set_field_values(&facets, "cr", &values),
            [
                facet("size", "large"),
                facet("cr", "12"),
                facet("cr", "1/2")
            ]
        );
        assert_eq!(
            set_field_values(&facets, "cr", &[]),
            [facet("size", "large")]
        );
        assert_eq!(
            set_field_values(&[], "cr", &values[..1]),
            [facet("cr", "12")]
        );
    }

    #[test]
    fn chip_names_carry_their_counts() {
        assert_eq!(
            chip_name(UiLanguage::English, "Spells", 12),
            "Spells, 12 entries"
        );
        assert_eq!(chip_name(UiLanguage::English, "Feats", 1), "Feats, 1 entry");
        assert_eq!(
            chip_name(UiLanguage::English, "Rules", 0),
            "Rules, 0 entries"
        );
        assert_eq!(
            chip_name(UiLanguage::English, "Feats", 1324),
            "Feats, 1,324 entries"
        );
    }

    #[test]
    fn an_empty_search_with_hidden_matches_does_not_ask_to_check_the_spelling() {
        for filtered in [true, false] {
            assert!(empty_advice(false, false, filtered).starts_with("Check the spelling"));
            for advice in [
                empty_advice(true, false, filtered),
                empty_advice(false, true, filtered),
            ] {
                assert!(!advice.contains("spelling"), "{advice}");
            }
            assert!(empty_advice(true, true, filtered).starts_with("Show the inactive matches"));
        }
    }

    #[test]
    fn an_empty_search_names_a_filter_only_while_one_is_on() {
        for corrected in [true, false] {
            for hidden in [true, false] {
                assert!(empty_advice(corrected, hidden, true).contains("clear a filter"));
                assert!(!empty_advice(corrected, hidden, false).contains("filter"));
            }
        }
    }

    #[test]
    fn slots_and_changes_of_the_cr_have_their_own_order_and_words() {
        let sorted = |field: &str, values: &[&str]| -> Vec<String> {
            let mut pairs: Vec<(String, u32)> = values.iter().map(|v| (v.to_string(), 1)).collect();
            sort_facet_pairs(field, &mut pairs);
            pairs.iter().map(|(v, _)| facet_label(field, v)).collect()
        };
        assert_eq!(
            sorted("slot", &["other", "wrists", "belt"]),
            ["Belt", "Wrists", "Other slots"]
        );
        assert_eq!(
            sorted("template_cr", &["Varies", "+3", "+0", "-1", "-2"]),
            ["-2", "-1", "+0", "+3", "Varies"]
        );
        assert_eq!(
            sorted("ability_type", &["Sp", "Su", "Ex"]),
            ["Extraordinary (Ex)", "Supernatural (Su)", "Spell-Like (Sp)"]
        );
        assert_eq!(template_cr_text("+0 or +1"), "CR +0 or +1");
        assert_eq!(template_cr_text("Varies"), "CR varies");
    }

    #[test]
    fn an_older_library_knows_no_trap_rating() {
        use EntryKind::{Creature, Haunt, Trap};
        assert_eq!(newer_facet("cr", &[Trap]), Some("cr"));
        assert_eq!(newer_facet("cr", &[Haunt]), Some("cr"));
        assert_eq!(newer_facet("cr", &[Creature]), None);
        assert_eq!(newer_facet("trap_type", &[]), Some("trap_type"));
        assert_eq!(newer_facet("school", &[]), None);
    }

    fn source(id: &str, title: &str) -> SourceInfo {
        SourceInfo {
            share_slot: None,
            id: id.into(),
            title: title.into(),
            aon: None,
            entry_count: 0,
            copyright: None,
            category: None,
            publication_date: None,
            printing: None,
            series_kind: None,
            series: None,
            series_number: None,
            season: None,
            third_party: false,
        }
    }

    fn page_of(
        sources: &[SourceInfo],
        counts: &[(&str, usize)],
        selected: &[&str],
        filter: &str,
        show_all: bool,
    ) -> PublicationPage {
        page_choosing(sources, counts, selected, filter, show_all, &[])
    }

    /// A page where the reader has opened (`true`) or closed (`false`) some tiers.
    fn page_choosing(
        sources: &[SourceInfo],
        counts: &[(&str, usize)],
        selected: &[&str],
        filter: &str,
        show_all: bool,
        choices: &[(Tier, bool)],
    ) -> PublicationPage {
        let selected: Vec<String> = selected.iter().map(|id| (*id).to_string()).collect();
        let choices: BTreeMap<Tier, bool> = choices.iter().copied().collect();
        publication_page(
            sources,
            &selected,
            |id| {
                counts
                    .iter()
                    .find(|(source, _)| *source == id)
                    .map_or(0, |(_, count)| *count)
            },
            filter,
            show_all,
            &choices,
        )
    }

    #[test]
    fn the_adventures_chips_group_by_series_line() {
        use cast_iron_schema::SeriesKind;

        let mut runelords_one = source("runelords-1", "Pathfinder #1: Burnt Offerings");
        runelords_one.category = Some("Adventure Path".into());
        runelords_one.series_kind = Some(SeriesKind::AdventurePath);
        runelords_one.series = Some("Rise of the Runelords".into());
        runelords_one.series_number = Some("1".into());
        let mut runelords_two = source("runelords-2", "Pathfinder #2: The Skinsaw Murders");
        runelords_two.category = Some("Adventure Path".into());
        runelords_two.series_kind = Some(SeriesKind::AdventurePath);
        runelords_two.series = Some("Rise of the Runelords".into());
        runelords_two.series_number = Some("2".into());
        let mut curse = source("curse-1", "Pathfinder #7: Edge of Anarchy");
        curse.category = Some("Adventure Path".into());
        curse.series_kind = Some(SeriesKind::AdventurePath);
        curse.series = Some("Curse of the Crimson Throne".into());
        curse.series_number = Some("1".into());
        let mut module = source("module", "Pathfinder Module: Academy of Secrets");
        module.category = Some("Module".into());
        module.series_kind = Some(SeriesKind::Module);
        let mut society = source(
            "society",
            "Pathfinder Society S03-10 The Immortal Connundrum",
        );
        society.series_kind = Some(SeriesKind::Society);
        society.series_number = Some("3-10".into());
        society.season = Some(3);
        let mut players_guide = source("guide", "Rise of the Runelords Player's Guide");
        players_guide.category = Some("Adventure Path".into());

        let sources = [
            runelords_two,
            society,
            curse,
            players_guide,
            runelords_one,
            module,
        ];
        let counts = [
            ("runelords-1", 1),
            ("runelords-2", 1),
            ("curse-1", 1),
            ("module", 1),
            ("society", 1),
            ("guide", 1),
        ];
        let page = page_choosing(
            &sources,
            &counts,
            &[],
            "",
            false,
            &[(Tier::Adventures, true)],
        );
        let adventures = page.group(Tier::Adventures).expect("an Adventures group");
        let groups: Vec<_> = adventures
            .series
            .iter()
            .map(|group| (group.label.as_str(), group.ids.clone()))
            .collect();
        assert_eq!(
            groups,
            [
                ("Curse of the Crimson Throne", vec!["curse-1".to_string()]),
                (
                    "Rise of the Runelords",
                    vec!["runelords-1".to_string(), "runelords-2".to_string()]
                ),
                ("Modules", vec!["module".to_string()]),
                ("Season 3", vec!["society".to_string()]),
                ("Other", vec!["guide".to_string()]),
            ]
        );
        // Every listed chip appears in exactly one series group.
        let mut grouped: Vec<&str> = adventures
            .series
            .iter()
            .flat_map(|group| group.ids.iter().map(String::as_str))
            .collect();
        grouped.sort_unstable();
        let mut listed: Vec<&str> = adventures.ids.iter().map(String::as_str).collect();
        listed.sort_unstable();
        assert_eq!(grouped, listed);
    }

    #[test]
    fn publications_with_no_matches_are_not_listed() {
        let sources = [
            source("a", "Alpha"),
            source("b", "Beta"),
            source("c", "Gamma"),
        ];
        let page = page_of(&sources, &[("a", 5), ("b", 0), ("c", 2)], &[], "", false);
        assert_eq!(page.ids(), ["a", "c"]);
        assert_eq!(page.with_results, 2);
        assert_eq!(page.shown_with_results, 2);
        assert_eq!(page.more, 0);
    }

    #[test]
    fn the_first_page_keeps_the_twelve_largest_publications() {
        let sources: Vec<SourceInfo> = (0..20)
            .map(|n| source(&format!("s{n:02}"), &format!("Source {n:02}")))
            .collect();
        let counts: Vec<(&str, usize)> = sources
            .iter()
            .enumerate()
            .map(|(n, source)| (source.id.as_str(), n + 1))
            .collect();
        let page = page_of(&sources, &counts, &[], "", false);
        assert_eq!(page.ids().len(), PUBLICATION_TOP);
        assert_eq!(page.ids()[0], "s19");
        assert_eq!(page.ids()[PUBLICATION_TOP - 1], "s08");
        assert_eq!(page.with_results, 20);
        assert_eq!(page.shown_with_results, PUBLICATION_TOP);
        assert_eq!(page.more, 20 - PUBLICATION_TOP);
    }

    #[test]
    fn a_selected_publication_stays_visible_with_no_matches() {
        let sources = [
            source("a", "Alpha"),
            source("b", "Beta"),
            source("c", "Gamma"),
        ];
        let page = page_of(&sources, &[("a", 5), ("b", 0), ("c", 2)], &["b"], "", false);
        assert_eq!(page.ids()[0], "b");
        assert_eq!(page.ids(), ["b", "a", "c"]);
        assert_eq!(page.shown_with_results, 2);
        assert_eq!(page.more, 0);
    }

    #[test]
    fn a_name_filter_shows_every_match_and_no_zero_count_row() {
        let sources = [
            source("core", "Core Rulebook"),
            source("apg", "Advanced Player's Guide"),
            source("bestiary", "Bestiary"),
        ];
        let counts = [("core", 5), ("apg", 3), ("bestiary", 0)];
        let page = page_of(&sources, &counts, &[], "player", false);
        assert_eq!(page.ids(), ["apg"]);
        assert_eq!(page.matches, 1);
        assert_eq!(page.more, 0);
        // A phone types a curly apostrophe; the title prints a straight one (#975).
        for typed in ["player's", "player\u{2019}s", "players guide"] {
            let page = page_of(&sources, &counts, &[], typed, false);
            assert_eq!(page.ids(), ["apg"], "{typed}");
        }
        let none = page_of(&sources, &counts, &[], "bestiary", false);
        assert!(
            none.ids().is_empty(),
            "a zero-count publication stays hidden"
        );
    }

    #[test]
    fn show_all_lists_every_publication_with_results() {
        let sources: Vec<SourceInfo> = (0..20)
            .map(|n| source(&format!("s{n:02}"), &format!("Source {n:02}")))
            .collect();
        let counts: Vec<(&str, usize)> = sources
            .iter()
            .enumerate()
            .map(|(n, source)| (source.id.as_str(), n + 1))
            .collect();
        let page = page_of(&sources, &counts, &[], "", true);
        assert_eq!(page.ids().len(), 20);
        assert_eq!(page.shown_with_results, 20);
        assert_eq!(page.more, 0);
    }

    #[test]
    fn equal_counts_sort_by_title_and_the_selected_set_is_not_repeated() {
        let sources = [
            source("z", "Zebra"),
            source("a", "Alpha"),
            source("b", "Beta"),
        ];
        let counts = [("z", 2), ("a", 2), ("b", 0)];
        let page = page_of(&sources, &counts, &["z"], "", false);
        assert_eq!(page.ids(), ["z", "a"]);
        assert_eq!(page.with_results, 2);
    }

    #[test]
    fn a_pinned_publication_outside_the_name_box_is_not_counted() {
        let sources = [source("a", "Alpha"), source("b", "Beta")];
        let counts = [("a", 5), ("b", 0)];
        let page = page_of(&sources, &counts, &["b"], "alpha", false);
        // Beta stays visible so it can be cleared, but the name box has one match, not zero.
        assert_eq!(page.ids(), ["b", "a"]);
        assert_eq!(page.matches, 1);
        assert_eq!(
            publication_summary_line(UiLanguage::English, &page, "alpha", false, false),
            "Showing the one matching publication with results."
        );
        let none = page_of(&sources, &counts, &["b"], "gamma", false);
        assert_eq!(none.matches, 0);
        assert_eq!(
            publication_summary_line(UiLanguage::English, &none, "gamma", false, false),
            "No publication matches “gamma”."
        );
        assert_eq!(
            publication_summary_line(UiLanguage::English, &none, "gamma", false, true),
            "No publication in your active results matches “gamma”."
        );
    }

    #[test]
    fn the_summary_counts_what_is_visible() {
        let sources: Vec<SourceInfo> = (0..20)
            .map(|n| source(&format!("s{n:02}"), &format!("Source {n:02}")))
            .collect();
        let counts: Vec<(&str, usize)> = sources
            .iter()
            .enumerate()
            .map(|(n, source)| (source.id.as_str(), n + 1))
            .collect();
        let page = page_of(&sources, &counts, &[], "", false);
        assert_eq!(
            publication_summary_line(UiLanguage::English, &page, "", false, false),
            "Showing 12 of 20 publications with results."
        );
        // The wording follows the page it describes: a page with chips left out never says "all".
        let all = page_of(&sources, &counts, &[], "", true);
        assert_eq!(
            publication_summary_line(UiLanguage::English, &all, "", true, false),
            "Showing all 20 publications with results."
        );
    }

    fn in_tier(id: &str, title: &str, category: &str) -> SourceInfo {
        SourceInfo {
            category: Some(category.into()),
            ..source(id, title)
        }
    }

    fn group_ids(page: &PublicationPage, tier: Tier) -> Vec<&str> {
        page.group(tier)
            .map(|group| group.ids.iter().map(String::as_str).collect())
            .unwrap_or_default()
    }

    #[test]
    fn groups_follow_the_tier_order_and_skip_empty_ones() {
        let sources = [
            in_tier("ap", "Adventure", "Adventure Path"),
            in_tier("misc", "Odds and Ends", "Miscellaneous"),
            in_tier("setting", "Setting", "Campaign Setting"),
            in_tier("core", "Core", "RPG"),
            in_tier("pc", "Companion", "Player Companion"),
            source("none", "No category"),
            in_tier("quiet", "Quiet Rulebook", "RPG"),
        ];
        let counts = [
            ("ap", 9),
            ("misc", 1),
            ("setting", 2),
            ("core", 3),
            ("pc", 4),
            ("none", 6),
            ("quiet", 0),
        ];
        let page = page_of(&sources, &counts, &[], "", false);
        let tiers: Vec<Tier> = page.groups.iter().map(|group| group.tier).collect();
        assert_eq!(
            tiers,
            [
                Tier::Rulebooks,
                Tier::PlayerCompanions,
                Tier::CampaignSetting,
                Tier::Adventures,
                Tier::Other
            ]
        );
        // The publication with no category is Other, after Miscellaneous only by count.
        assert_eq!(group_ids(&page, Tier::Other), ["none", "misc"]);
        // Adventures are closed by default and take no budget, but the group is present.
        assert_eq!(page.ids(), ["core", "pc", "setting", "none", "misc"]);
        assert!(group_ids(&page, Tier::Adventures).is_empty());
        assert_eq!(page.group(Tier::Adventures).unwrap().with_results, 1);
        let only_rulebooks = page_of(&sources, &[("core", 3)], &[], "", false);
        assert_eq!(only_rulebooks.groups.len(), 1, "empty groups are absent");
    }

    #[test]
    fn a_marked_book_is_its_own_group_after_every_paizo_tier() {
        let sources = [
            in_tier("core", "Core", "RPG"),
            SourceInfo {
                share_slot: None,
                id: "indie".into(),
                title: "Indie".into(),
                aon: None,
                entry_count: 0,
                copyright: None,
                // The marker wins over a Paizo category.
                category: Some("RPG".into()),
                publication_date: None,
                printing: None,
                series_kind: None,
                series: None,
                series_number: None,
                season: None,
                third_party: true,
            },
        ];
        let counts = [("core", 3), ("indie", 2)];
        let page = page_of(&sources, &counts, &[], "", true);
        let tiers: Vec<Tier> = page.groups.iter().map(|group| group.tier).collect();
        assert_eq!(tiers, [Tier::Rulebooks, Tier::ThirdParty]);
        assert_eq!(group_ids(&page, Tier::ThirdParty), ["indie"]);
        assert_eq!(
            page.group(Tier::ThirdParty)
                .unwrap()
                .heading(UiLanguage::English),
            "Third party (1)"
        );
    }

    #[test]
    fn a_selected_publication_leads_its_own_tier_only() {
        let sources = [
            in_tier("big", "Big Rulebook", "RPG"),
            in_tier("small", "Small Rulebook", "RPG"),
            in_tier("pc", "Companion", "Player Companion"),
        ];
        let counts = [("big", 9), ("small", 1), ("pc", 5)];
        let page = page_of(&sources, &counts, &["small"], "", false);
        assert_eq!(group_ids(&page, Tier::Rulebooks), ["small", "big"]);
        assert_eq!(group_ids(&page, Tier::PlayerCompanions), ["pc"]);
        // A selection at zero is pinned inside its tier, and it does not count as a result.
        let pinned = page_of(&sources, &[("big", 9)], &["pc"], "", false);
        assert_eq!(group_ids(&pinned, Tier::PlayerCompanions), ["pc"]);
        assert_eq!(
            pinned.group(Tier::PlayerCompanions).unwrap().with_results,
            0
        );
        assert_eq!(pinned.shown_with_results, 1);
    }

    fn many(prefix: &str, category: &str, n: usize) -> Vec<SourceInfo> {
        (0..n)
            .map(|i| {
                in_tier(
                    &format!("{prefix}{i:02}"),
                    &format!("{prefix} {i:02}"),
                    category,
                )
            })
            .collect()
    }

    fn ranked_counts(sources: &[SourceInfo], base: usize) -> Vec<(&str, usize)> {
        sources
            .iter()
            .enumerate()
            .map(|(i, source)| (source.id.as_str(), base + i))
            .collect()
    }

    #[test]
    fn the_limit_is_spent_in_group_order_so_a_rulebook_is_never_hidden_for_a_lower_tier() {
        // Fifteen rulebooks with few results and ten companions with many: counts alone
        // would put the companions first.
        let mut sources = many("rb", "RPG", 15);
        sources.extend(many("pc", "Player Companion", 10));
        let mut counts = ranked_counts(&sources[..15], 1);
        counts.extend(ranked_counts(&sources[15..], 500));
        let page = page_of(&sources, &counts, &[], "", false);
        assert_eq!(page.ids().len(), PUBLICATION_TOP);
        assert_eq!(group_ids(&page, Tier::Rulebooks).len(), PUBLICATION_TOP);
        // The companions have no chip, but their group is there to say how many they hold.
        let companions = page.group(Tier::PlayerCompanions).expect("a heading");
        assert!(companions.ids.is_empty());
        assert_eq!(companions.with_results, 10);
        assert!(!companions.open, "a group with no chip starts closed");
        assert_eq!(
            companions.heading(UiLanguage::English),
            "Player Companions (10)"
        );
        assert_eq!(page.more, 25 - PUBLICATION_TOP);
        // The largest rulebooks come first inside the group.
        assert_eq!(group_ids(&page, Tier::Rulebooks)[0], "rb14");
        // With room left over, the next tier fills the rest of the budget.
        let mut few = ranked_counts(&sources[..5], 1);
        few.extend(ranked_counts(&sources[15..], 500));
        let page = page_of(&sources, &few, &[], "", false);
        assert_eq!(group_ids(&page, Tier::Rulebooks).len(), 5);
        assert_eq!(group_ids(&page, Tier::PlayerCompanions).len(), 7);
        assert_eq!(page.more, 3);
        // Open, with seven of ten listed, the heading says so.
        let companions = page.group(Tier::PlayerCompanions).unwrap();
        assert!(companions.open);
        assert_eq!(
            companions.heading(UiLanguage::English),
            "Player Companions (7 of 10)"
        );
    }

    #[test]
    fn adventures_take_no_budget_and_the_tier_after_them_uses_it() {
        let mut sources = many("rb", "RPG", 4);
        sources.extend(many("ap", "Adventure Path", 10));
        sources.extend(many("mod", "Module", 5));
        sources.extend(many("misc", "Miscellaneous", 12));
        let counts = ranked_counts(&sources, 1);
        let page = page_of(&sources, &counts, &[], "", false);
        assert_eq!(group_ids(&page, Tier::Rulebooks).len(), 4);
        // A closed disclosure would hide the chips, so the budget goes to the next tier.
        let adventures = page.group(Tier::Adventures).expect("adventures group");
        assert!(adventures.ids.is_empty());
        assert_eq!(adventures.with_results, 15);
        assert_eq!(adventures.heading(UiLanguage::English), "Adventures (15)");
        assert_eq!(group_ids(&page, Tier::Other).len(), PUBLICATION_TOP - 4);
        assert_eq!(page.more, 31 - PUBLICATION_TOP);
        // "Show all" lists them and opens the group, so nothing it lists is hidden.
        let all = page_of(&sources, &counts, &[], "", true);
        let adventures = all.group(Tier::Adventures).unwrap();
        assert_eq!(adventures.ids.len(), 15);
        assert!(adventures.open);
        assert_eq!(all.shown_with_results, 31);
        assert_eq!(all.more, 0);
    }

    #[test]
    fn a_selected_publication_is_shown_even_when_it_is_beyond_the_limit() {
        let mut sources = many("rb", "RPG", 15);
        sources.extend(many("pc", "Player Companion", 3));
        let counts = ranked_counts(&sources, 1);
        // pc02 is the largest companion, rb14 the largest rulebook.
        let page = page_of(&sources, &counts, &["pc00"], "", false);
        let rulebooks = group_ids(&page, Tier::Rulebooks);
        // The selection spends one slot of the budget, so eleven rulebooks remain.
        assert_eq!(rulebooks.len(), PUBLICATION_TOP - 1);
        assert_eq!(group_ids(&page, Tier::PlayerCompanions), ["pc00"]);
        assert_eq!(page.ids().len(), PUBLICATION_TOP);
    }

    /// Fifteen rulebooks that spend the whole budget, then companions, a setting and
    /// adventures, none of which gets a chip.
    fn broad_query() -> (Vec<SourceInfo>, Vec<(String, usize)>) {
        let mut sources = many("rb", "RPG", 15);
        sources.extend(many("pc", "Player Companion", 6));
        sources.extend(many("cs", "Campaign Setting", 3));
        sources.extend(many("ap", "Adventure Path", 8));
        sources.extend(many("misc", "Miscellaneous", 2));
        let counts = sources
            .iter()
            .enumerate()
            .map(|(i, source)| (source.id.clone(), i + 1))
            .collect();
        (sources, counts)
    }

    fn broad_page(
        selected: &[&str],
        filter: &str,
        show_all: bool,
        choices: &[(Tier, bool)],
    ) -> PublicationPage {
        let (sources, counts) = broad_query();
        let counts: Vec<(&str, usize)> = counts.iter().map(|(id, n)| (id.as_str(), *n)).collect();
        page_choosing(&sources, &counts, selected, filter, show_all, choices)
    }

    #[test]
    fn a_broad_query_shows_rulebook_chips_and_a_closed_heading_for_every_other_tier() {
        let page = broad_page(&[], "", false, &[]);
        let tiers: Vec<Tier> = page.groups.iter().map(|group| group.tier).collect();
        // This library has no third-party book, so that group is absent.
        assert_eq!(tiers, Tier::ALL[..5].to_vec());
        let headings: Vec<String> = page
            .groups
            .iter()
            .map(|group| group.heading(UiLanguage::English))
            .collect();
        assert_eq!(
            headings,
            [
                "Rulebooks (12 of 15)",
                "Player Companions (6)",
                "Campaign Setting (3)",
                "Adventures (8)",
                "Other (2)",
            ]
        );
        assert_eq!(group_ids(&page, Tier::Rulebooks).len(), PUBLICATION_TOP);
        for tier in &Tier::ALL[1..5] {
            let group = page.group(*tier).unwrap();
            assert!(group.ids.is_empty(), "{tier:?} has no chip");
            assert!(!group.open, "{tier:?} starts closed");
        }
        // The rule holds: nothing from a lower tier shows while a Rulebook is hidden.
        assert_eq!(page.ids().len(), PUBLICATION_TOP);
        assert!(page.ids().iter().all(|id| id.starts_with("rb")));
        // The numbers reconcile: shown plus the rest is every publication with results.
        assert_eq!(page.with_results, 34);
        assert_eq!(page.shown_with_results, PUBLICATION_TOP);
        assert_eq!(page.more, 34 - PUBLICATION_TOP);
        let held: usize = page.groups.iter().map(|group| group.with_results).sum();
        assert_eq!(held, page.with_results);
        assert_eq!(
            publication_summary_line(UiLanguage::English, &page, "", false, false),
            "Showing 12 of 34 publications with results."
        );
    }

    #[test]
    fn a_tier_with_no_result_stays_hidden() {
        let (sources, mut counts) = broad_query();
        for (id, n) in &mut counts {
            if id.starts_with("cs") || id.starts_with("misc") {
                *n = 0;
            }
        }
        let counts: Vec<(&str, usize)> = counts.iter().map(|(id, n)| (id.as_str(), *n)).collect();
        let page = page_of(&sources, &counts, &[], "", false);
        let tiers: Vec<Tier> = page.groups.iter().map(|group| group.tier).collect();
        assert_eq!(
            tiers,
            [Tier::Rulebooks, Tier::PlayerCompanions, Tier::Adventures]
        );
    }

    #[test]
    fn opening_a_tier_lists_all_of_its_publications_without_show_all() {
        let page = broad_page(&[], "", false, &[(Tier::PlayerCompanions, true)]);
        let companions = page.group(Tier::PlayerCompanions).unwrap();
        assert!(companions.open);
        assert_eq!(companions.ids.len(), 6);
        assert_eq!(
            companions.heading(UiLanguage::English),
            "Player Companions (6)"
        );
        // The other tiers and the Rulebook budget are untouched.
        assert_eq!(group_ids(&page, Tier::Rulebooks).len(), PUBLICATION_TOP);
        assert!(page.group(Tier::Adventures).unwrap().ids.is_empty());
        assert_eq!(page.shown_with_results, PUBLICATION_TOP + 6);
        assert_eq!(page.more, 34 - PUBLICATION_TOP - 6);
        assert_eq!(
            publication_summary_line(UiLanguage::English, &page, "", false, false),
            "Showing 18 of 34 publications with results."
        );
        // Closing it again hides the chips from the count.
        let closed = broad_page(&[], "", false, &[(Tier::PlayerCompanions, false)]);
        assert_eq!(closed.shown_with_results, PUBLICATION_TOP);
        // Rulebooks have no disclosure: a stored answer does not change them.
        let stale = broad_page(&[], "", false, &[(Tier::Rulebooks, true)]);
        assert_eq!(group_ids(&stale, Tier::Rulebooks).len(), PUBLICATION_TOP);
    }

    #[test]
    fn chips_in_a_closed_disclosure_are_not_counted_as_shown() {
        let sources = [
            in_tier("core", "Core", "RPG"),
            in_tier("pc", "Companion", "Player Companion"),
            in_tier("pc2", "Another", "Player Companion"),
        ];
        let counts = [("core", 3), ("pc", 2), ("pc2", 1)];
        let open = page_of(&sources, &counts, &[], "", false);
        assert_eq!(open.shown_with_results, 3);
        assert_eq!(open.more, 0);
        // The reader closes the companions: their chips stay mounted but are not shown.
        let closed = page_choosing(
            &sources,
            &counts,
            &[],
            "",
            false,
            &[(Tier::PlayerCompanions, false)],
        );
        assert_eq!(group_ids(&closed, Tier::PlayerCompanions).len(), 2);
        assert_eq!(closed.shown_with_results, 1);
        assert_eq!(closed.more, 2);
        assert_eq!(
            closed
                .group(Tier::PlayerCompanions)
                .unwrap()
                .heading(UiLanguage::English),
            "Player Companions (2)"
        );
        assert_eq!(
            publication_summary_line(UiLanguage::English, &closed, "", false, false),
            "Showing 1 of 3 publications with results."
        );
        // "Show all" does not claim everything while a group the reader closed hides chips.
        let all_closed = page_choosing(
            &sources,
            &counts,
            &[],
            "",
            true,
            &[(Tier::PlayerCompanions, false)],
        );
        assert_eq!(
            publication_summary_line(UiLanguage::English, &all_closed, "", true, false),
            "Showing 1 of 3 publications with results."
        );
        assert_eq!(all_closed.more, 0, "the button reads 'Show fewer'");
    }

    #[test]
    fn show_all_lists_and_opens_every_tier() {
        let page = broad_page(&[], "", true, &[]);
        assert!(page.groups.iter().all(|group| group.open));
        assert_eq!(page.shown_with_results, 34);
        assert_eq!(page.more, 0);
        assert_eq!(
            publication_summary_line(UiLanguage::English, &page, "", true, false),
            "Showing all 34 publications with results."
        );
        let headings: Vec<String> = page
            .groups
            .iter()
            .map(|group| group.heading(UiLanguage::English))
            .collect();
        assert_eq!(headings[0], "Rulebooks (15)");
        // A tier's own answer still wins.
        let reader = broad_page(&[], "", true, &[(Tier::Adventures, false)]);
        assert!(!reader.group(Tier::Adventures).unwrap().open);
    }

    #[test]
    fn a_selected_publication_forces_its_tier_open() {
        let page = broad_page(&["ap03"], "", false, &[(Tier::Adventures, false)]);
        let adventures = page.group(Tier::Adventures).unwrap();
        assert!(adventures.holds_selected);
        assert!(adventures.open, "a selection overrides the reader's answer");
        assert_eq!(adventures.ids, ["ap03"]);
        assert_eq!(
            adventures.heading(UiLanguage::English),
            "Adventures (1 of 8)"
        );
        // The selection spends one slot of the budget, as before.
        assert_eq!(group_ids(&page, Tier::Rulebooks).len(), PUBLICATION_TOP - 1);
        // Opened by the reader, the tier lists everything and the selection spends no slot.
        let opened = broad_page(&["ap03"], "", false, &[(Tier::Adventures, true)]);
        assert_eq!(opened.group(Tier::Adventures).unwrap().ids.len(), 8);
        assert_eq!(group_ids(&opened, Tier::Rulebooks).len(), PUBLICATION_TOP);
        // A selection at zero still holds the group open.
        let sources = [
            in_tier("core", "Core", "RPG"),
            in_tier("ap", "Adventure", "Adventure Path"),
        ];
        let zero = page_of(&sources, &[("core", 3)], &["ap"], "", false);
        let adventures = zero.group(Tier::Adventures).unwrap();
        assert_eq!(adventures.with_results, 0);
        assert!(adventures.open);
    }

    #[test]
    fn the_name_box_opens_every_tier_it_matches() {
        let page = broad_page(&[], "ap 0", false, &[(Tier::Adventures, false)]);
        let adventures = page.group(Tier::Adventures).unwrap();
        assert!(adventures.open);
        assert_eq!(adventures.ids.len(), 8);
        assert!(page.group(Tier::PlayerCompanions).is_none());
        assert_eq!(page.more, 0);
    }

    #[test]
    fn the_name_box_lifts_the_limit_in_every_group() {
        let mut sources = many("rb", "RPG", 20);
        sources.extend(many("pc", "Player Companion", 20));
        let counts = ranked_counts(&sources, 1);
        let page = page_of(&sources, &counts, &[], "0", false);
        // Titles containing "0": rb 00-09, rb 10, 20.. and so on; the point is no limit.
        assert!(page.ids().len() > PUBLICATION_TOP);
        assert_eq!(page.more, 0);
        assert_eq!(page.ids().len(), page.matches);
    }

    #[test]
    fn a_close_click_while_the_name_box_forces_a_tier_open_records_no_choice() {
        // The steps of #141: the reader opens a tier, then the name box forces it open, then a
        // close click is answered by reopening and must not replace the earlier answer.
        let action = publication_toggle_action(false, true, true, false);
        assert_eq!(action, ToggleAction::ForceOpen);
        let sources = [
            in_tier("core", "Core", "RPG"),
            in_tier("pc", "Companion", "Player Companion"),
        ];
        let counts = [("core", 3), ("pc", 2)];
        let opened = page_choosing(
            &sources,
            &counts,
            &[],
            "",
            false,
            &[(Tier::PlayerCompanions, true)],
        );
        assert!(opened.group(Tier::PlayerCompanions).unwrap().open);
        // The box that forced it open is gone; the stored open answer still applies.
        let restored = page_choosing(
            &sources,
            &counts,
            &[],
            "",
            false,
            &[(Tier::PlayerCompanions, true)],
        );
        assert!(restored.group(Tier::PlayerCompanions).unwrap().open);
        // A close click with no force is the reader's choice and is recorded.
        assert_eq!(
            publication_toggle_action(false, false, true, false),
            ToggleAction::Record(false)
        );
        // A selection behaves the same way as the name box.
        assert_eq!(
            publication_toggle_action(true, false, true, false),
            ToggleAction::ForceOpen
        );
    }

    #[test]
    fn an_adventures_only_page_opens_adventures_and_spends_the_budget() {
        let sources = many("ap", "Adventure Path", 15);
        let counts = ranked_counts(&sources, 1);
        let page = page_of(&sources, &counts, &[], "", false);
        let adventures = page.group(Tier::Adventures).expect("an adventures group");
        assert!(adventures.open, "the only tier with results opens");
        assert_eq!(adventures.ids.len(), PUBLICATION_TOP);
        assert_eq!(
            adventures.heading(UiLanguage::English),
            "Adventures (12 of 15)"
        );
        assert_eq!(page.shown_with_results, PUBLICATION_TOP);
        assert_eq!(page.more, 15 - PUBLICATION_TOP);
        assert_eq!(
            publication_summary_line(UiLanguage::English, &page, "", false, false),
            "Showing 12 of 15 publications with results."
        );
    }

    #[test]
    fn a_reader_who_closed_adventures_keeps_them_closed_on_an_adventures_only_page() {
        let sources = many("ap", "Adventure Path", 15);
        let counts = ranked_counts(&sources, 1);
        let page = page_choosing(
            &sources,
            &counts,
            &[],
            "",
            false,
            &[(Tier::Adventures, false)],
        );
        let adventures = page.group(Tier::Adventures).unwrap();
        assert!(!adventures.open);
        assert!(adventures.ids.is_empty());
        assert_eq!(page.shown_with_results, 0);
        assert_eq!(page.more, 15);
    }

    #[test]
    fn a_third_party_only_page_opens_third_party_and_spends_the_budget() {
        let mut sources = many("tp", "RPG", 15);
        for source in &mut sources {
            source.third_party = true;
        }
        let counts = ranked_counts(&sources, 1);
        let page = page_of(&sources, &counts, &[], "", false);
        let third_party = page.group(Tier::ThirdParty).expect("a third-party group");
        assert!(third_party.open, "the only tier with results opens");
        assert_eq!(third_party.ids.len(), PUBLICATION_TOP);
        assert_eq!(
            third_party.heading(UiLanguage::English),
            "Third party (12 of 15)"
        );
        assert_eq!(page.shown_with_results, PUBLICATION_TOP);
        // A reader who closed the group keeps it closed.
        let page = page_choosing(
            &sources,
            &counts,
            &[],
            "",
            false,
            &[(Tier::ThirdParty, false)],
        );
        let third_party = page.group(Tier::ThirdParty).unwrap();
        assert!(!third_party.open);
        assert!(third_party.ids.is_empty());
    }

    #[test]
    fn adventures_stay_collapsed_and_take_no_budget_when_another_tier_has_results() {
        let mut sources = many("rb", "RPG", 3);
        sources.extend(many("ap", "Adventure Path", 10));
        let counts = ranked_counts(&sources, 1);
        let page = page_of(&sources, &counts, &[], "", false);
        let adventures = page.group(Tier::Adventures).unwrap();
        assert!(!adventures.open);
        assert!(adventures.ids.is_empty(), "no chip sits in a closed tier");
        // The rulebooks keep the whole budget, as before.
        assert_eq!(group_ids(&page, Tier::Rulebooks).len(), 3);
        assert_eq!(page.more, 10);
    }

    #[test]
    fn the_summary_line_counts_what_the_groups_show() {
        let mut sources = many("rb", "RPG", 9);
        sources.extend(many("misc", "Miscellaneous", 11));
        let counts = ranked_counts(&sources, 1);
        let page = page_of(&sources, &counts, &[], "", false);
        // Nine rulebooks and three others, of twenty.
        assert_eq!(page.shown_with_results, PUBLICATION_TOP);
        assert_eq!(page.with_results, 20);
        assert_eq!(page.more, 20 - PUBLICATION_TOP);
        assert_eq!(
            publication_summary_line(UiLanguage::English, &page, "", false, false),
            "Showing 12 of 20 publications with results."
        );
        let all = page_of(&sources, &counts, &[], "", true);
        assert_eq!(
            publication_summary_line(UiLanguage::English, &all, "", true, false),
            "Showing all 20 publications with results."
        );
        // A pinned selection at zero is not counted, so the line never reads "1 of 0".
        let pinned = page_of(&sources, &[], &["rb00"], "", false);
        assert_eq!(pinned.shown_with_results, 0);
        assert_eq!(pinned.with_results, 0);
    }

    #[test]
    fn toggled_adds_and_removes() {
        let a = toggled(&[1, 2], &3);
        assert_eq!(a, vec![1, 2, 3]);
        assert_eq!(toggled(&a, &2), vec![1, 3]);
    }

    #[test]
    fn facet_values_sort_by_meaning() {
        let mut levels: Vec<String> = ["10", "2", "0", "9"].map(String::from).to_vec();
        sort_facet_values("spell_level", &mut levels);
        assert_eq!(levels, ["0", "2", "9", "10"]);
        let mut cr: Vec<String> = ["10", "1/2", "1", "1/8"].map(String::from).to_vec();
        sort_facet_values("cr", &mut cr);
        assert_eq!(cr, ["1/8", "1/2", "1", "10"]);
        let mut names: Vec<String> = ["fire", "Acid", "cold"].map(String::from).to_vec();
        sort_facet_values("school", &mut names);
        assert_eq!(names, ["Acid", "cold", "fire"]);
    }
}
