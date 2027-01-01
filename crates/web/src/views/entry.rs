//! The entry screen: title, chips, breadcrumb, rich body, references, copyright, provenance.

use crate::also_available;
use crate::animal_companion;
use crate::archetypes;
use crate::attack_routine::Found;
use crate::bold_features::{self, Named};
use crate::class_options;
use crate::class_sections::{Drawn, Section, Sections, index_rows};
use crate::class_summary;
use crate::facets::facet_label;
use crate::favored_options;
use crate::fmt;
use crate::focus_guard::{FocusTicket, Verdict};
use crate::js;
use crate::library::{Library, Resolution, use_library};
use crate::linked::Way;
use crate::membership::preferred_book;
use crate::option_list;
use crate::page_index;
use crate::powers;
use crate::printings;
use crate::race_sections;
use crate::race_summary;
use crate::revisions::{self, ActiveRevision, EffectiveRevisions, RevisionLabel};
use crate::route::{self, Route};
use crate::spell_table;
use crate::store;
use crate::ui_language::{UiLanguage, label, use_ui_language};
use crate::views::archetype_card::{combines_line, trade_card};
use crate::views::archetype_list::{self, ArchetypeList};
use crate::views::backlinks::{LinkPanel, heading_text};
use crate::views::book::BookPosition;
use crate::views::book_tier::Tier;
use crate::views::bookmarks::EntryStars;
use crate::views::class_card::{class_card, spell_box};
use crate::views::class_cart::ClassPage;
use crate::views::continue_reading;
use crate::views::crumbs::{Crumb, EntryCrumbs, EntryFacts};
use crate::views::entry_contents::{self, ArticleContents, resolve_anchor};
use crate::views::favored_options::FavoredOptions;
use crate::views::fresh::IntoFresh as _;
use crate::views::icons;
use crate::views::option_list::{self as option_view, OptionsLink, OptionsSection};
use crate::views::page_index::{OutLink, Page, PageIndex};
use crate::views::race_card::{CardName, race_card};
use crate::views::race_cart::{self, RacePage};
use crate::views::race_traits;
use crate::views::recent;
use crate::views::related::{Indexes, RACE_PANEL, Related, needs};
use crate::views::rich::{
    self, RELATED_ANCHOR, RichBody, blocks, is_favored_placeholder, muted_line, plain_text,
};
use crate::views::sources::{aon_line, expanded_line, printings_line, source_line};
use crate::views::spell_table::SpellTable;
use crate::views::stat_note;
use crate::views::stat_sets::{self, StatSetList};
use crate::views::util::{
    Shared, addon_base_phrase, addon_name, kind_name, local_resource, recovery_details, set_title,
};
use cast_iron_schema::headings::feature_heads;
use cast_iron_schema::{
    Block, EntryId, EntryKind, EntryReference, Inline, RelationKind, RetirementReason, RuleEntry,
    SpellLevel, TypedFields,
};
use leptos::prelude::*;
use leptos::task::spawn_local;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

/// A class name as the drift check compares it: case, spacing, and trailing punctuation do not
/// decide whether the printed row and the typed levels are the same set.
fn normalized_class(text: &str) -> String {
    text.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
        .trim_end_matches(['.', ';'])
        .to_string()
}

/// `(class, level)` pairs of a printed `Level` row, in the order the row lists them. Lines
/// read `<level>: <class>, <class>`.
fn printed_levels(value: &[Inline]) -> Vec<(String, u8)> {
    let mut lines: Vec<String> = vec![String::new()];
    for inline in value {
        match inline {
            Inline::Break => lines.push(String::new()),
            _ => lines
                .last_mut()
                .expect("one line is always present")
                .push_str(&plain_text(std::slice::from_ref(inline))),
        }
    }
    let mut pairs = Vec::new();
    for line in lines {
        let Some((level, classes)) = line.split_once(':') else {
            continue;
        };
        let Ok(level) = level.trim().parse::<u8>() else {
            continue;
        };
        for class in classes.split(',') {
            let class = class.trim();
            if !class.is_empty() {
                pairs.push((class.to_string(), level));
            }
        }
    }
    pairs
}

/// The typed levels as the rows a reader sees, grouped by level ascending. Level 0 is
/// `Cantrips`; classes keep the order the printed row used, so the replacement reads as a
/// correction of the word, not a re-sort of the list.
fn typed_level_values(levels: &[SpellLevel], printed: &[(String, u8)]) -> Vec<Inline> {
    let printed_rank: BTreeMap<(String, u8), usize> = cast_iron_sort::map_of(
        printed
            .iter()
            .enumerate()
            .map(|(at, (class, level))| ((normalized_class(class), *level), at)),
    );
    let mut by_level: BTreeMap<u8, Vec<&str>> = BTreeMap::new();
    for level in levels {
        by_level.entry(level.level).or_default().push(&level.class);
    }
    let mut out = Vec::new();
    for (at, (level, classes)) in by_level.iter_mut().enumerate() {
        // The typed list is the source; the printed row only supplies the order. A class the
        // printed row did not name (impossible when the sets agree) sorts last.
        cast_iron_sort::sort_by_key(classes, |class| {
            printed_rank
                .get(&(normalized_class(class), *level))
                .copied()
                .unwrap_or(usize::MAX)
        });
        classes.dedup_by(|a, b| normalized_class(a) == normalized_class(b));
        if at > 0 {
            out.push(Inline::Break);
        }
        let label = if *level == 0 {
            crate::fmt::spell_level(0)
        } else {
            level.to_string()
        };
        out.push(Inline::Text {
            v: format!("{label}: {}", classes.join(", ")),
        });
    }
    out
}

/// The body as a spell page renders it. The printed `Level` stat row is replaced with a typed
/// rendering so level 0 reads as `Cantrips`. A missing typed list, a row without any pair, a
/// row whose classes differ from the typed set, or a row with styling or links keeps the
/// corpus text unchanged.
pub fn spell_level_body(body: &[Block], fields: &TypedFields) -> Vec<Block> {
    let TypedFields::Spell(spell) = fields else {
        return body.to_vec();
    };
    if spell.levels.is_empty() {
        return body.to_vec();
    }
    let typed: BTreeSet<(String, u8)> = cast_iron_sort::set_of(
        spell
            .levels
            .iter()
            .map(|level| (normalized_class(&level.class), level.level)),
    );
    let mut blocks = body.to_vec();
    let mut rewrote = false;
    for block in &mut blocks {
        let Block::StatBlock { rows, .. } = block else {
            continue;
        };
        for row in rows.iter_mut() {
            if !row.label.eq_ignore_ascii_case("Level") {
                continue;
            }
            // The replacement is plain text. A row that carries formatting would lose it, so
            // it stays as printed.
            if row
                .value
                .iter()
                .any(|inline| !matches!(inline, Inline::Text { .. } | Inline::Break))
            {
                continue;
            }
            let printed = printed_levels(&row.value);
            if printed.is_empty() {
                continue;
            }
            let stated: BTreeSet<(String, u8)> = cast_iron_sort::set_of(
                printed
                    .iter()
                    .map(|(class, level)| (normalized_class(class), *level)),
            );
            if stated != typed {
                continue;
            }
            row.value = typed_level_values(&spell.levels, &printed);
            rewrote = true;
        }
    }
    if rewrote { blocks } else { body.to_vec() }
}

/// The parent chain of a stub, root first, stopping at a missing stub or a cycle.
pub fn parent_chain(library: &Library, id: &EntryId) -> Vec<(EntryId, String)> {
    let mut chain = Vec::new();
    let mut next = library.stub(id).and_then(|s| s.parent.clone());
    while let Some(parent) = next {
        if chain.len() >= 8 || chain.iter().any(|(p, _)| *p == parent) || parent == *id {
            break;
        }
        let Some(stub) = library.stub(&parent) else {
            break;
        };
        chain.push((stub.id.clone(), stub.title.clone()));
        next = stub.parent.clone();
    }
    chain.reverse();
    chain
}

/// One reference per target entry; anchors are kept only when the target appears once.
pub fn unique_targets(links: &[EntryReference]) -> Vec<EntryReference> {
    let mut out: Vec<EntryReference> = Vec::new();
    for link in links {
        match out.iter_mut().find(|l| l.target == link.target) {
            Some(existing) => existing.anchor = None,
            None => out.push(link.clone()),
        }
    }
    out
}

/// The design 6.2 retirement reason, in reader-facing words. The category stays explicit so
/// that a dead link never looks like a generic missing page.
fn retirement_reason_label(reason: RetirementReason, language: UiLanguage) -> &'static str {
    match reason {
        RetirementReason::Rights => language.text(
            "removed for licensing reasons",
            "aus Lizenzgründen entfernt",
        ),
        RetirementReason::OutOfScope => language.text(
            "outside the scope of this library",
            "außerhalb des Umfangs dieser Bibliothek",
        ),
        RetirementReason::NoSource => language.text(
            "no matching entry exists in this library",
            "kein passender Eintrag in dieser Bibliothek",
        ),
        RetirementReason::Unrepresentable => language.text(
            "cannot be represented in this format",
            "in diesem Format nicht darstellbar",
        ),
    }
}

/// The revision that is in force on this page. `original` is the entry the route opened, so the
/// page can disclose its text; `revision_entry` supplies the revised text or the printed
/// sentence for a removal or merge.
#[derive(Clone)]
struct RevisionPage {
    active: ActiveRevision,
    book: String,
    original: RuleEntry,
    revision_entry: RuleEntry,
    changed: Vec<&'static str>,
}

/// One row of the two-or-more-revisions list: the original stays, and every revision is named
/// with its book.
#[derive(Clone)]
struct CollisionRow {
    id: EntryId,
    book: String,
}

/// Both the page and Home check the same text. A revision keeps its own text,
/// and two competing revisions leave the original in force.
async fn resolve_revision(
    library: &Library,
    entry: &mut RuleEntry,
    revisions: Option<&EffectiveRevisions>,
) -> Result<(Option<RevisionPage>, Vec<CollisionRow>), crate::library::LibraryError> {
    let Some(view) = revisions
        .map(EffectiveRevisions::view)
        .filter(|view| view.for_revision(&entry.id).is_none())
    else {
        return Ok((None, Vec::new()));
    };
    let book = |active: &ActiveRevision| {
        active
            .source
            .as_deref()
            .and_then(|source| library.source(source))
            .map_or_else(|| "Other".to_string(), |source| source.title.clone())
    };
    match view.active_for(&entry.id) {
        [active] => {
            let revision_entry = library.entry(&active.revision).await?;
            let changed = revisions::changed_fields(&entry.fields, &revision_entry.fields);
            let original = if active.is_revised() {
                let effective = revisions::effective_entry(entry, &revision_entry);
                std::mem::replace(entry, effective)
            } else {
                entry.clone()
            };
            Ok((
                Some(RevisionPage {
                    active: active.clone(),
                    book: book(active),
                    original,
                    revision_entry,
                    changed,
                }),
                Vec::new(),
            ))
        }
        others => Ok((
            None,
            others
                .iter()
                .map(|active| CollisionRow {
                    id: active.revision.clone(),
                    book: book(active),
                })
                .collect(),
        )),
    }
}

/// Everything the entry screen needs after one resource pass: the effective entry, the index
/// files, and the revision state.
#[derive(Clone)]
struct LoadedEntry {
    entry: RuleEntry,
    indexes: Indexes,
    revision: Option<RevisionPage>,
    collision: Vec<CollisionRow>,
    /// Attack routine can fill in its weapon form from the entry.
    is_weapon: bool,
}

/// The title of the book that prints an entry, for notices and disclosures. `Other` when the
/// catalog does not name it.
fn book_title(library: &Library, entry: &RuleEntry) -> String {
    entry
        .source_ids
        .first()
        .and_then(|id| library.source(id))
        .map_or_else(|| "Other".to_string(), |source| source.title.clone())
}

/// The other printings of `entry` for its `Other printings:` line (#650). The catalog finds the
/// candidates by title alone, so a page whose title no other entry of its kind shares reads no
/// index file for this. Only when a candidate exists does the page read the parent source
/// (`relations.json` always, for the revision edges; `option-groups.json` for a class option),
/// and a library that lacks one shows no line.
async fn other_printings(
    library: &Library,
    entry: &RuleEntry,
    indexes: &Indexes,
) -> Vec<printings::Printing> {
    let Some(stub) = library.stub(&entry.id) else {
        return Vec::new();
    };
    let found = printings::candidates(library.entries_of_kind(stub.kind), stub);
    if found.is_empty() {
        return Vec::new();
    }
    let relations = match indexes.all_relations.clone() {
        Some(relations) => Some(relations),
        None => library.relations().await.ok().flatten(),
    };
    let Some(relations) = relations else {
        return Vec::new();
    };
    let groups = match indexes.option_groups.clone() {
        Some(groups) => Some(groups),
        None if stub.kind == EntryKind::ClassOption => library.option_groups().await.ok().flatten(),
        None => None,
    };
    let title_of = |id: &EntryId| library.stub(id).map(|stub| stub.title.clone());
    let Some(parents) =
        printings::parents_of(stub, &found, &relations, groups.as_deref(), &title_of)
    else {
        return Vec::new();
    };
    printings::others(
        stub,
        &found,
        &parents,
        &|a, b| {
            relations
                .revision_base(a)
                .is_some_and(|(base, _)| base == b)
                || relations
                    .revision_base(b)
                    .is_some_and(|(base, _)| base == a)
        },
        &|other| printings::Described {
            book: library
                .row_book(other)
                .and_then(|book| library.source(book))
                .map_or_else(|| other.source.clone(), |source| source.title.clone()),
            order: library.printing_order(other),
            active: library.is_stub_active(other),
        },
    )
}

#[component]
pub fn Entry(id: EntryId, anchor: Option<String>, book: Option<String>) -> impl IntoView {
    let library = use_library();
    if library.stub(&id).is_none() && !library.aliases_loaded() {
        let alias_library = library.clone();
        let ready = crate::views::util::local_resource(async move {
            let _ = alias_library.ensure_aliases().await;
        });
        return view! {
            {move || ready.get().map(|()| view! { <EntryInner id=id.clone() anchor=anchor.clone() book=book.clone() /> })}
        }
        .into_any();
    }
    view! { <EntryInner id=id anchor=anchor book=book /> }.into_any()
}

#[component]
fn EntryInner(id: EntryId, anchor: Option<String>, book: Option<String>) -> impl IntoView {
    let language = use_ui_language();
    let library = use_library();
    // An old bookmark or link resolves in one step. The address bar becomes canonical without
    // a Back entry; the fetch below uses the canonical id immediately.
    let resolution = library.resolve(&id);
    let retired_reason = match &resolution {
        Resolution::Retired { reason, .. } => Some(*reason),
        _ => None,
    };
    let (id, aliased) = match resolution {
        Resolution::Aliased { canonical, .. } => (canonical, true),
        _ => (id, false),
    };
    if aliased {
        // The route that the page keys on has no section (see `RouteView`), so the section of
        // the address is read from the live route and kept.
        let live = route::use_route().get_untracked();
        let route = Route::Entry {
            id: id.clone(),
            anchor: anchor.clone(),
            book: book.clone(),
            chain: live.chain(),
            section: live.section(),
            arch: live.arch(),
        };
        crate::views::util::effect(move || route::replace(&route));
    }
    // A retired id has no canonical record and is never redirected to a guessed article.
    // Show the standard "not in this library" state with its reason category.
    if let Some(reason) = retired_reason {
        let heading = label("Not in this library", "Nicht in dieser Bibliothek");
        set_title(untrack(&heading));
        return view! {
            <article class="entry">
                <h1 data-testid="entry-title">{heading}</h1>
                <p class="notice">
                    {move || {
                        let ui = language.get();
                        let reason = retirement_reason_label(reason, ui);
                        let sentence = ui.text("This saved entry is not part of the current library", "Dieser gespeicherte Eintrag ist nicht Teil der aktuellen Bibliothek");
                        format!("{sentence} ({reason}).")
                    }}
                </p>
                <p><a href=Route::Home.href()>{label("Go to Home", "Zur Startseite")}</a></p>
            </article>
        }
        .into_fresh();
    }
    let stub_title = library.stub(&id).map(|s| s.title.clone());
    set_title(
        stub_title
            .as_deref()
            .unwrap_or_else(|| language.get_untracked().text("Entry", "Eintrag")),
    );
    let fetch_id = id.clone();
    let fetch_library = library.clone();
    // The page is built before its arrival has run, so `restores_offset` would still answer for the
    // page before it (#1033).
    let at_place = anchor.is_some() || route::returns_below_top();
    // The address can name a place at or below the race list of a class page: a jump there needs
    // the rows in the page. Read here, because the context is gone after the first `await`.
    let needs_race_list = at_place
        || matches!(
            route::use_route().get_untracked().section(),
            Some(Section::FavoredClassBonuses)
        );
    // The index files that this kind of entry shows panels from load with it, so that the panels
    // arrive with the text and nothing above the body moves afterwards. A file that is missing
    // or damaged only costs the panels.
    let race_session = use_context::<race_cart::Session>();
    let link = route::use_route().get_untracked().arch().cart.picks;
    let entry = local_resource(async move {
        let entry = fetch_library.entry(&fetch_id).await?;
        // Start the optional note read alongside the page, never on the first tap.
        if entry.kind == EntryKind::Creature {
            let library = fetch_library.clone();
            leptos::task::spawn_local(async move {
                let _ = library.stat_texts().await;
                let _ = library.revisions().await;
            });
        }
        let wanted = needs(entry.kind);
        let mut indexes = Indexes::default();
        let revisions = if wanted.relations {
            fetch_library.revisions().await.ok().flatten()
        } else {
            None
        };
        if let Some(revisions) = revisions.as_ref() {
            indexes.relations = Some(revisions.graph());
        }
        if wanted.relations {
            match fetch_library.relations().await {
                Ok(Some(all)) => {
                    if indexes.relations.is_none() {
                        let discovery = fetch_library.discovery();
                        indexes.relations = Some(Rc::new(
                            all.filtered(|id| discovery.is_eligible(id.as_str())),
                        ));
                    }
                    indexes.all_relations = Some(all);
                }
                Ok(None) => {}
                Err(error) => leptos::logging::warn!("relation panels are off: {error}"),
            }
        }
        // Few prestige classes have a list of their own or cast from the list of a class.
        let casts_from_list = entry.kind == EntryKind::PrestigeClass
            && crate::graph::printed_list(&entry.body).is_some();
        if wanted.spell_lists || casts_from_list {
            match fetch_library.discovery().spell_lists().await {
                Ok(found) => indexes.spell_lists = found,
                Err(error) => leptos::logging::warn!("the spell list box is off: {error}"),
            }
        }
        if wanted.option_groups {
            match fetch_library.option_groups().await {
                Ok(found) => indexes.option_groups = found,
                Err(error) => leptos::logging::warn!("class-option groups are off: {error}"),
            }
        }
        // The pages of the familiar and the animal companion list their archetypes too (#1064).
        let lists_archetypes = entry.kind == EntryKind::Rule
            && indexes.relations.as_deref().is_some_and(|relations| {
                !relations
                    .sources_of(&entry.id, RelationKind::Archetype)
                    .is_empty()
            });
        if wanted.trades || lists_archetypes {
            match fetch_library.trades().await {
                Ok(found) => indexes.trades = found,
                Err(error) => leptos::logging::warn!("replacement lines are off: {error}"),
            }
        }
        if entry.kind == EntryKind::Class
            && let Some(relations) = indexes.relations.as_deref()
        {
            let ids: Vec<_> = relations
                .sources_of(&entry.id, RelationKind::Archetype)
                .into_iter()
                .cloned()
                .collect();
            if !ids.is_empty() {
                match fetch_library
                    .read_entries(&ids, crate::class_build::additions)
                    .await
                {
                    Ok(texts) => indexes.archetype_texts = texts,
                    Err(error) => {
                        leptos::logging::warn!("the archetype texts could not be read: {error}")
                    }
                }
            }
        }
        if entry.kind == EntryKind::Class && also_available::has_line(&entry.body) {
            // The names resolve against the capstones the shared entry prints. Like a link in the
            // body, they stay links when the shared entry's book is off: its page says so. A
            // library without the entry, or one that cannot load it, leaves the line plain.
            let shared = also_available::capstones_id();
            if fetch_library.stub(&shared).is_some() {
                match fetch_library.entry(&shared).await {
                    Ok(found) => indexes.capstone_names = also_available::names_in(&found.body),
                    Err(error) => leptos::logging::warn!("capstone links are off: {error}"),
                }
            }
        }
        if entry.kind == EntryKind::Class {
            match fetch_library.favored_class_options().await {
                Ok(found) => indexes.favored = found,
                Err(error) => leptos::logging::warn!("favored class options are off: {error}"),
            }
            // Such an arrival reads the races first, so that the list has its height when the
            // page moves to the place.
            if let Some(index) = indexes.favored.as_deref().filter(|_| needs_race_list) {
                for (race, _) in index.of(&entry.id) {
                    // Only the shards are wanted; the list reports a failure.
                    let _ = fetch_library.entry(race).await;
                }
            }
        }
        indexes.printings = other_printings(&fetch_library, &entry, &indexes).await;
        if entry.kind == EntryKind::Race {
            indexes.listed = race_traits::read_listed(&fetch_library, &entry).await;
            match fetch_library.race_facts().await {
                Ok(facts) => indexes.race = facts.and_then(|facts| facts.of(&entry.id).cloned()),
                Err(error) => leptos::logging::warn!("the cart of the race is off: {error}"),
            }
            if let (Some(record), Some(session)) = (&indexes.race, race_session)
                && (session.refreshed(&fetch_library, &entry.id, &link).await || at_place)
            {
                let ids = race_cart::text_ids(record);
                indexes.race_texts = race_traits::read_bodies(&fetch_library, &ids).await;
            }
            if at_place {
                let relations = indexes.relations.as_deref();
                let ids = race_traits::panel_traits(&entry.id, relations, indexes.listed.as_ref());
                race_traits::warm(&fetch_library, &ids).await;
            }
        }
        let weapon = fetch_library.weapon(&entry.id).await.ok().flatten();
        let mut entry = entry;
        let (revision, collision) =
            resolve_revision(&fetch_library, &mut entry, revisions.as_deref()).await?;
        Ok::<_, crate::library::LibraryError>(LoadedEntry {
            is_weapon: weapon.and_then(Found::new).is_some(),
            entry,
            indexes,
            revision,
            collision,
        })
    });
    // The page is on screen two frames after its text arrives. The time and the size of the page
    // go to the diagnostics (#423); nothing else reads them.
    let opened = crate::diagnostics::now();
    let sampled = StoredValue::new(false);
    let sample_title = stub_title.clone().unwrap_or_else(|| "Entry".to_string());
    crate::views::util::effect(move || {
        if entry.with(|state| matches!(state, Some(Ok(_)))) && !sampled.get_value() {
            sampled.set_value(true);
            route::entry_rendered();
            crate::diagnostics::sample_page(sample_title.clone(), opened);
        }
    });
    let shown_id = id.clone();
    view! {
        <article class="entry" lang=move || entry.with(|state| matches!(state, Some(Ok(_))).then_some("en"))>
            {super::spellcasting::back_link()}
            {move || entry.with(|state| match state {
                None => view! {
                    <h1>{stub_title.clone().map(|title| view! { <span lang="en">{title}</span> }.into_any())
                        .unwrap_or_else(|| label("Entry", "Eintrag").into_any())}</h1>
                    <p class="status" role="status">{label("Loading entry…", "Eintrag wird geladen…")}</p>
                }.into_fresh(),
                Some(Err(error)) => {
                    let unknown = matches!(error, crate::library::LibraryError::UnknownEntry(_));
                    let title = stub_title.clone().map(|title| view! { <span lang="en">{title}</span> }.into_any())
                        .unwrap_or_else(|| label("Entry unavailable", "Eintrag nicht verfügbar").into_any());
                    let english = error.reader_message();
                    let german = if unknown {
                        "Dieser Eintrag ist nicht in deiner Bibliothek. Der Link stammt möglicherweise aus einer anderen Version von Cast Iron."
                    } else {
                        crate::library::UNREADABLE_DE
                    };
                    let search = Route::search(search_words(&shown_id)).href();
                    view! {
                        <h1>{title}</h1>
                        <p class="error" role="alert">{label(english, german)}</p>
                        {unknown.then(|| view! {
                            <p><a href=search.clone()>{label("Search for it", "Danach suchen")}</a>{label(" or ", " oder ")}<a href=Route::Home.href()>{label("go to Home", "zur Startseite")}</a>"."</p>
                            <p>{super::util::update_link()}</p>
                        })}
                        {(!unknown).then(|| view! {
                            <p>{super::util::verify_link()}{label(" or ", " oder ")}<a href=Route::Home.href()>{label("go to Home", "zur Startseite")}</a>"."</p>
                            {recovery_details(error.to_string())}
                        })}
                    }.into_fresh()
                }
                Some(Ok(loaded)) => view! {
                    <EntryView
                        library=library.clone()
                        entry=loaded.entry.clone()
                        indexes=loaded.indexes.clone()
                        revision=loaded.revision.clone()
                        collision=loaded.collision.clone()
                        is_weapon=loaded.is_weapon
                        anchor=anchor.clone()
                        book=book.clone()
                    />
                }.into_fresh(),
            })}
        </article>
    }
    .into_fresh()
}

#[component]
fn EntryView(
    library: Library,
    entry: RuleEntry,
    indexes: Indexes,
    revision: Option<RevisionPage>,
    collision: Vec<CollisionRow>,
    is_weapon: bool,
    anchor: Option<String>,
    book: Option<String>,
) -> impl IntoView {
    let mut indexes = indexes;
    set_title(&entry.title);
    {
        let (id, title) = (entry.id.clone(), entry.title.clone());
        let recents = crate::app::use_app().recents;
        spawn_local(async move { recent::record(recents, id, title).await });
    }
    // Only a visit that carries the book in its route is reading inside that book. A search hit,
    // a Home row without context, or a direct entry URL leaves every continue point alone.
    // An old book-qualified address of an entry that the book no longer holds (#543) records no
    // point; the visit still shows under Recently viewed, which has no book.
    if let Some(source) =
        continue_reading::recordable_book(book.as_deref(), &entry.id, |id, source| {
            continue_reading::entry_in_book(&library, id, source)
        })
        .map(str::to_string)
    {
        let id = entry.id.clone();
        crate::reading_place::follow(source.clone(), id.clone());
        let library = library.clone();
        let app = crate::app::use_app();
        spawn_local(async move {
            if library.source(&source).is_some() {
                // Another tab may have activated a replacement since this one loaded its
                // library. The store writes nothing then, and the Reader reopens on the active
                // library before it offers Continue links. A library that fails to load leaves
                // this Reader in place.
                if let Ok(store::ContinueWrite::Stale(Some(active))) =
                    store::record_continue_point(&source, &id, js::now_ms(), library.version())
                        .await
                {
                    app.refresh(library.version().to_string(), active);
                }
            }
        });
    }
    let chain = parent_chain(&library, &entry.id);
    // The breadcrumb names pages only: the kind list and the parent entries. A printed section
    // (a creature's Monsters > Dragon > Chromatic > Red included) is not a page (#571).
    let parent_crumbs: Vec<Crumb> = chain
        .iter()
        .map(|(id, title)| Crumb::new(title.clone(), Route::entry(id.clone())))
        .collect();

    let has_books = library.has_books();
    // The first book shows in the metadata line; the rest open on demand, so a rule printed in
    // many books does not wrap the header. `source_ids` order is the compiler's primary order,
    // but an inactive first source is replaced by the highest-priority active source, so the line
    // never names a book that the reader turned off while another book still shows the entry.
    let tier_of = |id: &str| library.source(id).map_or(Tier::Other, Tier::of);
    // A revised page names the book that revised it, as the mockup's meta line does. The
    // original book stays named by the notice and the original-text disclosure.
    let meta_source_ids: Vec<String> = revision
        .as_ref()
        .filter(|page| page.active.is_revised())
        .and_then(|page| page.active.source.clone())
        .map(|source| vec![source])
        .filter(|ids| !ids.is_empty())
        .unwrap_or_else(|| entry.source_ids.clone());
    let preferred = meta_source_ids.first().map(|first| {
        preferred_book(
            first,
            meta_source_ids.iter().map(String::as_str),
            |id| library.book_active(id),
            tier_of,
        )
    });
    let mut ordered_ids: Vec<&String> = meta_source_ids.iter().collect();
    if let Some(preferred) = preferred {
        cast_iron_sort::sort_by_key(&mut ordered_ids, |id| id.as_str() != preferred);
    }
    let mut source_links = ordered_ids
        .into_iter()
        .map(|id| {
            let title = library
                .source(id)
                .map_or_else(|| id.clone(), |s| s.title.clone());
            // A library with a book order opens the book; an older one has only the old page.
            let route = if has_books {
                Route::Book {
                    source: id.clone(),
                    chapter: None,
                }
            } else {
                Route::BrowseSource(id.clone())
            };
            (route.href(), title)
        })
        .collect::<Vec<_>>()
        .into_iter();
    // The separators are real, hidden text: generated content would become part of each link's
    // accessible name.
    let first_source = source_links.next().map(|(href, title)| {
        view! {
            <span class="meta-sep" aria-hidden="true">"·"</span>
            <a class="meta-link" href=href>{title}</a>
        }
    });
    let more_sources: Vec<_> = source_links.collect();
    let more_sources = (!more_sources.is_empty()).then(|| {
        let n = more_sources.len();
        let rows = more_sources
            .into_iter()
            .map(|(href, title)| view! { <li><a class="meta-link" href=href>{title}</a></li> })
            .collect_view();
        view! {
            <span class="meta-sep" aria-hidden="true">"·"</span>
            <details class="meta-more" data-keep="sources">
                <summary>{format!("+{} more", crate::fmt::count(n))}</summary>
                <ul>{rows}</ul>
            </details>
        }
    });

    let references = crate::linked::refers_to(&entry, indexes.relations.as_deref());
    let headings = heading_text(&entry.body);

    let copyrights = entry
        .source_ids
        .iter()
        .filter_map(|id| library.source(id).and_then(|s| s.copyright.clone()))
        .map(|line| view! { <p class="copyright">{line}</p> })
        .collect_view();

    // The licence line follows the entry's own `license_refs`: an entry whose only basis is the
    // Community Use Policy (a Paizo blog or web post) must not claim Open Game License content.
    let licence_line = licence_line(&entry.license_refs);

    let has_provenance = !entry.provenance.is_empty();
    let provenance = entry
        .provenance
        .iter()
        .map(|p| {
            view! {
                <div>
                    <dt>"Dataset"</dt><dd>{p.dataset.clone()}</dd>
                    <dt>"Upstream record"</dt><dd><code>{p.record.clone()}</code></dd>
                    <dt>"Upstream file"</dt><dd><code>{p.path.clone()}</code></dd>
                </div>
            }
        })
        .collect_view();

    let kind: EntryKind = entry.kind;
    let stars = EntryStars::load(&entry);
    // The add-on's own book, for the `changes` phrase. An add-on has one publication.
    let addon_book = entry
        .source_ids
        .first()
        .map(|id| {
            library
                .source(id)
                .map_or_else(|| id.clone(), |source| source.title.clone())
        })
        .unwrap_or_default();
    // An add-on or variant names its base once, at the end of the metadata line. The base
    // stays linked when its book is inactive, followed by the plain `Inactive` label.
    let addon_of = entry.relations.iter().find_map(|relation| {
        let phrase = match relation.kind {
            RelationKind::Addon => addon_base_phrase(relation.label?, &addon_book)?,
            RelationKind::Variant => "Variant of".to_string(),
            // The revision's own page names the feat it revises. A base page never shows
            // this: its effective entry drops the revision edge.
            RelationKind::Revision => "Revision of".to_string(),
            _ => return None,
        };
        Some((phrase, relation.target.clone()))
    });
    // An add-on has no breadcrumb outside a book or a chain.
    let is_addon = addon_of.is_some();
    let addon_base = addon_of.map(|(phrase, base)| {
        let title = library
            .stub(&base)
            .map_or_else(|| base.to_string(), |stub| stub.title.clone());
        let href = Route::entry(base.clone()).href();
        let inactive = !library.is_entry_active(&base);
        view! {
            <span class="meta-sep" aria-hidden="true">"·"</span>
            <a class="meta-link" href=href>{format!("{phrase} {title}")}</a>
            {inactive.then(|| view! { <span class="tag">"Inactive"</span> })}
        }
    });
    // A class option's metadata line names its group, and links the class when the group has
    // exactly one. A group shared by several classes has no single class to link. A group of a
    // higher tier says from which class level its options can be chosen (#993).
    let class_option_group = indexes
        .option_groups
        .as_ref()
        .and_then(|index| class_options::group_of(index, &entry.id))
        .cloned();
    let kind_meta = match &class_option_group {
        Some(group) => {
            let route = Route::browse_kind_facets(
                EntryKind::ClassOption,
                vec![("group".to_string(), group.slug.clone())],
            );
            let class_link = (group.classes.len() == 1)
                .then(|| {
                    let class = group.classes.first()?;
                    let title = library
                        .stub(class)
                        .map_or_else(|| class.to_string(), |stub| stub.title.clone());
                    Some(view! {
                        <span class="meta-sep" aria-hidden="true">"·"</span>
                        <a class="meta-link" href=Route::entry(class.clone()).href()>{title}</a>
                    })
                })
                .flatten();
            let from_level = group.level.map(|level| {
                view! {
                    <span class="meta-sep" aria-hidden="true">"·"</span>
                    <span>{class_options::from_level(level)}</span>
                }
            });
            view! {
                <a class="meta-link" href=route.href()>{group.singular.clone()}</a>
                {class_link}
                {from_level}
            }
            .into_fresh()
        }
        None => {
            let (route, label) = kind_link(&entry);
            // A racial trait names its race and an archetype its class, each as a link. A parent
            // whose book is off keeps its link and shows the plain `Inactive` label.
            let parent = match kind {
                EntryKind::RacialTrait => Some(RelationKind::Part),
                EntryKind::Archetype => Some(RelationKind::Archetype),
                _ => None,
            };
            let parents = parent
                .into_iter()
                .flat_map(|wanted| entry.relations.iter().filter(move |r| r.kind == wanted))
                .map(|relation| {
                    let target = relation.target.clone();
                    let title = library
                        .stub(&target)
                        .map_or_else(|| target.to_string(), |stub| stub.title.clone());
                    let inactive = !library.is_entry_active(&target);
                    view! {
                        <span class="meta-sep" aria-hidden="true">"·"</span>
                        <a class="meta-link" href=Route::entry(target).href()>{title}</a>
                        {inactive.then(|| view! { <span class="tag">"Inactive"</span> })}
                    }
                })
                .collect_view();
            // A rule has no list to open, so its kind is plain text.
            let kind_text = match route {
                Some(route) => {
                    view! { <a class="meta-link" href=route.href()>{label}</a> }.into_any()
                }
                None => view! { <span>{label}</span> }.into_any(),
            };
            view! {
                {kind_text}
                {parents}
            }
            .into_fresh()
        }
    };
    // The displayed text and fields belong to the effective printing. Keep the base ID
    // for the route and stars even when a revision supplies the language overlay.
    let printing = revision.as_ref().filter(|page| page.active.is_revised());
    let overlay_id = printing.map_or(&entry.id, |page| &page.revision_entry.id);
    let reading = super::translated::Reading::new(overlay_id.clone());
    let translated_body = reading
        .clone()
        .filter(|_| revision.is_none() || printing.is_some());
    let title = super::translated::name(reading.clone(), entry.title.clone());
    let language_control = reading.as_ref().map(super::translated::Reading::control);
    let inline_spell =
        kind == EntryKind::Spell && matches!(entry.body.first(), Some(Block::StatBlock { .. }));
    let translated_fields = translated_body
        .clone()
        .map(|reading| super::translated::display(reading, &entry.fields, inline_spell));
    let disabled_book = !library.is_entry_active(&entry.id);
    // The line follows the text on screen. A revision in force supplies its own citations;
    // an unconverted revision with none keeps the base's rows. The original-text disclosure
    // always ends with the base's own line.
    let body_sources = match &revision {
        Some(page) => {
            revisions::effective_sources(&page.original.sources, &page.revision_entry.sources)
                .to_vec()
        }
        None => entry.sources.clone(),
    };
    // A revision in force keeps the original text for a collapsed disclosure. A removal or
    // merge shows the printed sentence instead of the old body; a revised text shows the
    // revision's body in place.
    let original_disclosure = revision.as_ref().map(|page| {
        let book = book_title(&library, &page.original);
        let body = page.original.body.clone();
        let original_sources = source_line(&page.original.sources, &library, None);
        view! {
            <details class="rel-disclosure rel-original" data-keep="original">
                <summary>{icons::chevron_right("disclosure-chevron")}{move || {
                    let german = super::rules_labels::german();
                    let label = super::rules_labels::text(german, "Original text", "Originaltext");
                    format!("{label} · {book}")
                }}</summary>
                <div class="rich">{blocks(&body)}</div>
                {original_sources}
            </details>
        }
    });
    let revision_notice = revision.as_ref().map(|page| {
        let book = page.book.clone();
        match page.active.label {
            RevisionLabel::Revised => {
                let changed = revisions::changed_phrase(&page.changed);
                view! {
                    <p class="notice revision-notice">
                        "Revised by "{book}". Changed: "{changed}"."
                    </p>
                }
                .into_fresh()
            }
            RevisionLabel::Removed => view! {
                <p class="notice revision-notice">"Removed by "{book}"."</p>
                <div class="rich revision-sentence">{blocks(&page.revision_entry.body)}</div>
            }
            .into_fresh(),
            RevisionLabel::Merged => {
                let merged = page.revision_entry.links.first().map(|reference| {
                    let title = library
                        .stub(&reference.target)
                        .map_or_else(|| reference.target.to_string(), |stub| stub.title.clone());
                    let href = Route::entry(reference.target.clone()).href();
                    let inactive = !library.is_entry_active(&reference.target);
                    view! {
                        <a href=href>{title}</a>
                        {inactive.then(|| view! { <span class="tag">"Inactive"</span> })}
                    }
                    .into_fresh()
                });
                match merged {
                    Some(link) => view! {
                        <p class="notice revision-notice">
                            "Merged by "{book}" into "{link}"."
                        </p>
                    }
                    .into_fresh(),
                    None => view! {
                        <p class="notice revision-notice">"Merged by "{book}"."</p>
                    }
                    .into_fresh(),
                }
            }
        }
    });
    // Two or more revisions in force mean no substitution: the original stays, and the page
    // lists each revision rather than picking one.
    let collision_block = (!collision.is_empty()).then(|| {
        let rows = collision
            .iter()
            .map(|row| {
                let title = library
                    .stub(&row.id)
                    .map_or_else(|| row.id.to_string(), |stub| stub.title.clone());
                view! {
                    <li>
                        <a href=Route::entry(row.id.clone()).href()>{title}</a>
                        <span class="muted">" · "{row.book.clone()}</span>
                    </li>
                }
            })
            .collect_view();
        view! {
            <section class="rel revision-collision">
                <h2>"Revised by"</h2>
                <ul class="rel-list">{rows}</ul>
            </section>
        }
    });
    // The changed field rows carry the quiet `changed` label that DESIGN.md and mockup 03
    // show. Only a revised page has rows to mark; a removal or merge hides the stat block.
    let changed_labels: Vec<String> = revision
        .as_ref()
        .filter(|page| page.active.is_revised())
        .map(|page| {
            page.changed
                .iter()
                .map(|field| field.to_lowercase())
                .collect()
        })
        .unwrap_or_default();
    let hide_body = revision
        .as_ref()
        .is_some_and(|page| !page.active.is_revised());
    // The printed spell `Level` row says `0: Class`; render it from the typed levels so the
    // reader sees `Cantrips`. Every other entry keeps its body as printed.
    let rendered_body = if hide_body {
        Vec::new()
    } else {
        let mut body = spell_level_body(&entry.body, &entry.fields);
        if kind == EntryKind::Spell
            && let Some(lists) = indexes.spell_lists.as_deref()
        {
            super::related::series_rows(
                &entry.id,
                &mut body,
                lists,
                library.manifest().corpus_tag.as_deref(),
            );
        }
        body
    };
    // A class page opens with its summary card. The printed paragraphs that the card replaces
    // leave the body, so no fact shows twice; every other paragraph stays.
    let is_class = matches!(kind, EntryKind::Class | EntryKind::PrestigeClass);
    let mut named = Vec::new();
    let mut class_page = None;
    let mut archetype_count = 0;
    let (class_head, rendered_body, class_sections, archetype_slot, class_inserts) = match is_class
        && !hide_body
    {
        true => {
            let list = indexes
                .spell_lists
                .as_deref()
                .and_then(|lists| {
                    let own = crate::graph::list_of_class_entry(lists, &entry.id);
                    let borrowed = || {
                        let words = crate::graph::printed_list(&entry.body)?;
                        crate::graph::list_of_words(lists, &words)
                    };
                    own.map(|list| (list, false))
                        .or_else(|| Some((borrowed()?, true)))
                })
                .filter(|(list, _)| !list.levels.is_empty());
            // The races with an option for the class (#942). The list takes the place of the
            // printed line that only says where to look.
            let race_list = indexes
                .favored
                .as_deref()
                .filter(|_| kind == EntryKind::Class)
                .and_then(|index| {
                    let discovery = library.discovery();
                    favored_options::listed(index, &entry.id, |race| {
                        discovery.is_eligible(race.as_str())
                    })
                });
            let rows = match kind == EntryKind::Class {
                true => archetype_rows(&library, &entry.id, &indexes),
                false => Vec::new(),
            };
            let ClassText {
                summary,
                body,
                bonus_at,
                spell_part,
                folded_key,
            } = class_text(
                &entry,
                &indexes.capstone_names,
                race_list.is_some(),
                !rows.is_empty(),
            );
            let has_list = list.is_some();
            // A base class with an option group has the Options section, before Archetypes (#739).
            let option_groups = match (kind == EntryKind::Class, indexes.option_groups.as_deref()) {
                (true, Some(index)) => option_view::groups_of(&library, index, &entry.id),
                _ => Vec::new(),
            };
            let sections = Sections::read(&body, has_list)
                .with_spell_table(spell_part.is_some())
                .with_options(!option_groups.is_empty())
                .with_race_list(race_list.is_some());
            let favored_at = favored_options::list_position(&body, sections.favored_key());
            let own_heading = sections.favored_key().is_none();
            let options_at = sections
                .archetypes_key()
                .and_then(|key| favored_options::heading_at(&body, key))
                .unwrap_or(body.len());
            if kind == EntryKind::PrestigeClass {
                named = bold_features::read(&body);
            }
            let index = index_rows(
                &entry.title,
                &body,
                &sections,
                entry.fields.features(),
                &named,
                &Drawn {
                    spell_table: spell_part.as_ref().map(|part| part.at),
                    options: options_row(&option_groups)
                        .map(|(name, count)| (options_at, name, count)),
                    archetypes: folded_key.is_some().then_some(rows.len()),
                    races: race_list
                        .as_ref()
                        .map(|listed| (favored_at, listed.races.len())),
                },
            );
            if folded_key.is_some() && !indexes.archetype_texts.is_empty() {
                class_page = Some(ClassPage::new(
                    &entry,
                    &rows,
                    &body,
                    &index,
                    std::mem::take(&mut indexes.archetype_texts),
                ));
            }
            let index = page_index::worth_an_index(&index).then(|| {
                let out = list.map(|(list, borrowed)| OutLink {
                    name: match borrowed {
                        true => format!("{} spell list", list.name),
                        false => "Spell list".to_string(),
                    },
                    count: fmt::count(crate::graph::list_total(list)),
                    href: Route::spell_list(list.name.clone(), None).href(),
                });
                let page = Page::Entry {
                    id: entry.id.clone(),
                    book: book.clone(),
                };
                match class_page {
                    Some(cart) => cart.side(page, index, out),
                    None => view! { <PageIndex page rows=index out /> }.into_any(),
                }
            });
            let mut inserts = match option_groups.is_empty() {
                false => options_inserts(&body, options_at, &entry, &book, option_groups),
                true => Vec::new(),
            };
            if let Some(part) = spell_part {
                let asked = route::use_route().get_untracked();
                let known = asked
                    .anchor()
                    .is_some_and(|anchor| part.old_key.as_deref() == Some(&*anchor));
                inserts.push((
                    part.at,
                    Callback::new(move |()| {
                        view! { <SpellTable part=part.clone() known /> }.into_any()
                    }),
                ));
            }
            // Table 1–3 is where a reader looks up the bonus spells of a high ability (#1160).
            if let Some(at) = bonus_at {
                let ability = class_summary::bonus_spells_ability(&body, &summary.casting);
                let line = class_summary::bonus_spells_line(ability);
                inserts.push((at, bonus_spells_link(line)));
            }
            if let Some(listed) = race_list {
                inserts.push((
                    favored_at,
                    Callback::new(move |()| {
                        view! { <FavoredOptions listed=listed.clone() own_heading /> }.into_any()
                    }),
                ));
            }
            let slot = folded_key.map(|key| {
                (
                    key,
                    archetype_list(&entry, &book, rows, &body, "class feature", class_page),
                )
            });
            let has_index = index.is_some();
            let head = view! {
                {class_page.map(ClassPage::mode)}
                {class_card(&summary)}
                {list.map(|(list, borrowed)| spell_box(list, borrowed))}
                {index}
            };
            indexes.archetypes_in_page = slot.is_some();
            (Some((head, has_index)), body, Some(sections), slot, inserts)
        }
        // The familiar and the animal companion have archetypes and are rules (#1064). Their pages
        // have no card: only the list takes the place of the blurbs.
        false => {
            let rows = match kind == EntryKind::Rule {
                true => archetype_rows(&library, &entry.id, &indexes),
                false => Vec::new(),
            };
            match fold_archetypes(!rows.is_empty(), &rendered_body) {
                Some((body, key)) => {
                    indexes.archetypes_in_page = true;
                    archetype_count = rows.len();
                    let list = archetype_list(&entry, &book, rows, &body, "feature", None);
                    let sections = Sections::with_archetypes_only(key.clone());
                    (None, body, Some(sections), Some((key, list)), Vec::new())
                }
                None => (None, rendered_body, None, None, Vec::new()),
            }
        }
    };
    // A race page opens with its card, and each standard trait has a heading of its own (#1084).
    let mut race_inserts = Vec::new();
    let mut race_page = None;
    let mut trait_headings = None;
    let (page_head, rendered_body, race_features) = match kind == EntryKind::Race && !hide_body {
        true => {
            let layout = race_sections::lay_out(&rendered_body, indexes.listed.as_ref());
            // With the facts of the race the reader can pick alternate traits (#1104).
            let interactive = indexes
                .race
                .as_ref()
                .and_then(|race| RacePage::new(&library, &entry, race, &layout, book.as_ref()));
            if let Some((page, headings)) = interactive {
                race_page = Some(page);
                trait_headings = Some(headings);
                let (body, inserts) = page.body();
                race_inserts = inserts;
                (Some((page.head(), true)), body, Some(Vec::new()))
            } else {
                let summary = race_summary::read(&layout.traits);
                let panel = race_traits::panel_traits(
                    &entry.id,
                    indexes.relations.as_deref(),
                    indexes.listed.as_ref(),
                );
                let rows = race_sections::index_rows(
                    &entry.title,
                    &layout.body,
                    (!panel.is_empty()).then_some((panel.len(), RACE_PANEL)),
                );
                let index = page_index::worth_an_index(&rows).then(|| {
                    view! { <PageIndex page=Page::Entry { id: entry.id.clone(), book: book.clone() } rows /> }
                });
                let has_index = index.is_some();
                let names: Vec<CardName> = summary
                    .others
                    .iter()
                    .filter_map(|at| layout.traits.get(*at))
                    .map(|item| CardName {
                        name: item.name.clone(),
                        anchor: item.anchor.clone(),
                        chosen: false,
                    })
                    .collect();
                let card = race_card(&summary, &[], &names, &entry.id, book.as_ref());
                let features = layout.features();
                let head = view! { {card}{index} }.into_any();
                (Some((head, has_index)), layout.body, Some(features))
            }
        }
        false => {
            let head = class_head.map(|(head, has_index)| (head.into_any(), has_index));
            (head, rendered_body, None)
        }
    };
    // Share and Star offer the same rendered headings. Only Star adds personal picks.
    let destinations =
        Shared::new(trait_headings.unwrap_or_else(|| entry_contents::destinations(&rendered_body)));
    // Classes and races build their own index. Every other kind uses the visible headings.
    let has_own_head = is_class || kind == EntryKind::Race;
    let page_head = match page_head {
        None if !has_own_head && !hide_body => {
            let list = class_sections
                .as_ref()
                .and_then(Sections::archetypes_key)
                .map(|key| (key, archetype_count));
            let index = entry_contents::index_rows(&library, &entry, &rendered_body, list).map(
                |rows| view! { <PageIndex page=Page::Entry { id: entry.id.clone(), book: book.clone() } rows /> },
            );
            let card = (kind == EntryKind::Archetype)
                .then(|| {
                    let heads = feature_heads(&rendered_body, entry.fields.features());
                    trade_card(&entry, &indexes, &heads, book.as_ref())
                })
                .flatten();
            let has_index = index.is_some();
            (has_index || card.is_some()).then(|| (view! { {card}{index} }.into_any(), has_index))
        }
        head => head,
    };
    let combines = (kind == EntryKind::Archetype)
        .then(|| combines_line(&library, &entry, &indexes))
        .flatten();
    let mut body_inserts = class_inserts;
    body_inserts.append(&mut race_inserts);
    if entry.id.as_str() == animal_companion::OVERVIEW
        && !hide_body
        && crate::library::manifest_has_file(
            library.manifest(),
            cast_iron_schema::OPTION_GROUPS_FILE,
        )
    {
        let before = rendered_body
            .iter()
            .position(|block| matches!(block, Block::Heading { .. }))
            .unwrap_or(rendered_body.len());
        body_inserts.push((
            before,
            Callback::new(|()| {
                view! {
                    <p class="opt-link">
                        <a class="page-link" href=animal_companion::list_route().href()>
                            <span>"Browse animal companions"</span>
                            {icons::chevron_right_large()}
                        </a>
                    </p>
                }
                .into_any()
            }),
        ));
    }
    let companion_sheet = animal_companion::is_companion(&entry);
    // The class features that the entry lists print under their own heading (corpus format 4,
    // #540) and render as feature heads. Such an entry is converted: it has no power rows, so
    // the class-option layout stays out of its way.
    let features = match (hide_body, race_features) {
        (true, _) => Vec::new(),
        (false, Some(features)) => features,
        (false, None) => entry.fields.features().to_vec(),
    };
    // A class option's powers take the layout. On a one-power page the power's facts sit in the
    // entry head, and its name is the title.
    let (power_title, facts) =
        match kind == EntryKind::ClassOption && !hide_body && powers::layout_applies(&features) {
            true => {
                let facts = powers::entry_facts(&entry.title, &rendered_body);
                let facts = (!facts.is_empty()).then(|| muted_line("entry-facts", &facts));
                (Some(entry.title.clone()), facts)
            }
            false => {
                let facts = head_facts(&entry);
                let facts = (!facts.is_empty()).then(|| muted_line("entry-facts", &facts));
                (None, facts)
            }
        };
    // The lines of the statistics that explain their terms (#1155).
    let mut stat_lines = Vec::new();
    if !hide_body {
        let (lines, places) = stat_note::lines(&library, &entry);
        stat_lines = lines;
        named.extend(places.into_iter().map(|(at, key)| Named::place(at, key)));
    }
    let section_marks = class_sections
        .as_ref()
        .map(Sections::body_marks)
        .unwrap_or_default();
    let features_lead = class_sections.as_ref().and_then(Sections::features_lead);
    // A link to `?s=archetypes` opens at that section once the page has rendered. The page keys
    // on the route without its section, so the address is read from the live route.
    let live = route::use_route().get_untracked();
    let live_book = match &live {
        Route::Entry { book, .. } => book.clone(),
        _ => None,
    };
    // A search result that matched a class feature names it in the anchor (#540).
    let live_anchor = match &live {
        Route::Entry { anchor, .. } => anchor.clone(),
        _ => anchor.clone(),
    }
    .map(|anchor| resolve_anchor(&entry, &anchor));
    // What each alternate racial trait of the panel replaces (#985).
    if kind == EntryKind::Race && !hide_body {
        let at_place = live_anchor.is_some() || route::returns_below_top();
        let relations = indexes.relations.as_deref();
        if let (Some(page), Some(race)) = (race_page, &indexes.race) {
            let ids = race_cart::text_ids(race);
            let known = indexes.race_texts.take();
            page.set_texts(race_traits::load(&library, ids, known, at_place));
            indexes.race_list = Some(Callback::new(move |()| page.list().into_any()));
        } else {
            let ids = race_traits::panel_traits(&entry.id, relations, indexes.listed.as_ref());
            indexes.trait_texts = Some(race_traits::load(&library, ids, None, at_place));
        }
    }
    if let Some(section) = live.section()
        && live_anchor.is_none()
        && class_sections
            .as_ref()
            .is_some_and(|sections| sections.has(section))
    {
        // The frame moves focus to the section's heading, so it follows the same rules as the
        // move to <main> in `Reader` (#419): a newer navigation cancels it, and a control the
        // reader focused since keeps focus (the page still scrolls).
        let ticket = FocusTicket::take();
        request_animation_frame(move || match ticket.verdict() {
            Verdict::Stale => {}
            Verdict::ScrollOnly => route::arrive_at_section(section, false),
            Verdict::Proceed => route::arrive_at_section(section, true),
        });
    }
    // An address that names a section this page lacks (`?s=spells` on a fighter, `?s=features` on a spell) opens at the top, and the address stops claiming it, so
    // the address and the page agree. The effect follows the route, so an address typed into the
    // page that is on screen is dropped too, not only the one it was opened with.
    let present = class_sections
        .as_ref()
        .map(Sections::present)
        .unwrap_or_default();
    let (entry_id, entry_book) = (entry.id.clone(), book.clone());
    let current = route::use_route();
    crate::views::util::effect(move || {
        if let Route::Entry {
            id,
            anchor,
            book,
            chain,
            section: Some(section),
            arch,
        } = current.get()
            && id == entry_id
            && book == entry_book
            && !present.contains(&section)
        {
            route::replace(&Route::Entry {
                id,
                anchor,
                book,
                chain,
                section: None,
                arch,
            });
        }
    });
    // A creature that prints several stat sets lists them above the body (#166).
    let stat_sets = (!hide_body && stat_sets::listed(&entry)).then(|| {
        view! { <StatSetList sets=entry.stat_sets.clone() id=entry.id.clone() /> }
    });
    let has_index = page_head.as_ref().is_some_and(|(_, has_index)| *has_index);
    // The index names every heading that the contents would.
    let contents = (has_own_head && !has_index && !hide_body).then(|| {
        view! { <ArticleContents body=entry.body.clone() id=entry.id.clone() /> }
    });
    // A page with an index has no side panel: its rows stay folded at every width. Any other entry
    // folds them below 64 rem and shows them open in the side panel from there.
    let fold_refs = has_index || is_class || matches!(kind, EntryKind::Race | EntryKind::Feat);
    let wide = crate::views::util::at_least_64rem();
    let refs_open = Signal::derive(move || !fold_refs && wide.get());
    // The same feat can belong to several chains. A shared link may arrive
    // with different books or revisions, so validate its origin before using it.
    let chain_trail = live.chain().and_then(|head| {
        let followers = indexes.relations.as_ref()?.descendants(&head);
        if kind != EntryKind::Feat
            || followers.is_empty()
            || (entry.id != head && !followers.contains(&entry.id))
        {
            return None;
        }
        let title = library.stub(&head)?.title.clone();
        Some(vec![
            Crumb::new("Feat chains", Route::feat_chains()),
            Crumb::new(title, Route::FeatChains { open: Some(head) }),
        ])
    });
    let trail_facts = EntryFacts {
        kind,
        addon: is_addon && chain_trail.is_none(),
        kind_crumb: Crumb::new(kind.label(), Route::browse_kind(kind)),
        parents: chain_trail.unwrap_or(parent_crumbs),
    };
    // The printed ability tag of a single-power class option, which has no head of its own (owner
    // ruling 63, #540): after the title, in parentheses, in the muted italic of a feature head's
    // tag. It is part of the heading's accessible name ("Agony (Su)"), as the printed name is;
    // the title itself, the star's name, the page title and every link stay without it.
    let ability_tag = match &entry.fields {
        TypedFields::ClassOption(fields) => fields.ability_type.clone(),
        _ => None,
    }
    .map(|kind| {
        view! { " "<span class="ability-tag" data-testid="entry-ability-type">{format!("({kind})")}</span> }
    });
    let use_weapon = is_weapon.then(|| {
        view! {
            <p class="opt-link entry-use">
                <a class="page-link" href=route::attack_weapon_href(&entry.id)>
                    <span>"Use in Attack routine"</span>
                    {icons::chevron_right_large()}
                </a>
            </p>
        }
        .into_fresh()
    });
    // A class summary or companion sheet may remove or rearrange printed blocks.
    let original_body = printing.map_or(&entry.body, |page| &page.revision_entry.body);
    let paragraphs_aligned = translated_body.is_some()
        && !companion_sheet
        && rendered_body.len() == original_body.len()
        && rendered_body
            .iter()
            .zip(original_body)
            .all(|(current, original)| {
                current == original
                    || matches!(
                        (current, original),
                        (Block::StatBlock { .. }, Block::StatBlock { .. })
                    )
            });
    view! {
        <EntryCrumbs library=library.clone() id=entry.id.clone() book=book.clone() facts=trail_facts />
        <header class="entry-head">
            <div class="entry-title-row">
                <h1 data-testid="entry-title">{title}{ability_tag}</h1>
                {super::share_entry::control(&entry, revision.is_some(), destinations.clone())}
                {stars.button(None, entry.title.clone())}
            </div>
            <div class="entry-meta">
                {kind_meta}
                {first_source}
                {more_sources}
                {addon_base}
                {language_control}
            </div>
            {facts}
            {stars.heading_picker(&entry, destinations, race_page)}
            {combines}
            {use_weapon}
            {super::spells::versions(&library, &entry.id)}
            {super::forms::choose(&entry.id)}
            {crate::views::summon::opener(&entry)}
        </header>
        {disabled_book.then(|| off_notice(&library, &entry.id))}
        {revision_notice}
        {collision_block}
        {original_disclosure}
        {page_head.map(|(head, _)| head)}
        {stat_sets}
        {contents}
        {translated_fields}
        <RichBody paragraphs_aligned=paragraphs_aligned inline_spell=inline_spell reading=translated_body feat=kind == EntryKind::Feat body=rendered_body class_page anchor=live_anchor changed=changed_labels marks=section_marks features_lead named stat_lines entry=entry.id.clone() book=live_book power_title archetype_list=archetype_slot features inserts=body_inserts companion_sheet />
        {source_line(&body_sources, &library, None)}
        {expanded_line(&entry.expanded_in, &library)}
        {printings_line(&library, &entry.id, &indexes.printings)}
        {aon_line(entry.aon.as_deref())}
        <div id=RELATED_ANCHOR><Related library=library.clone() entry=entry.clone() indexes replaced=hide_body /></div>
        <BookPosition library=library.clone() id=entry.id.clone() book=book.clone() />
        <aside class=if fold_refs { "entry-refs entry-refs-fold" } else { "entry-refs" } aria-label="Entry links">
            <LinkPanel library=library.clone() id=entry.id.clone() way=Way::MentionedIn
                links=Some(references) headings=Default::default() open=refs_open />
            <LinkPanel library=library.clone() id=entry.id.clone() way=Way::Mentions
                links=None headings=headings open=refs_open />
        </aside>
        <footer class="entry-foot">
            {copyrights}
            <p class="muted">
                {licence_line}<a href=Route::Legal.href()>"Legal and attribution"</a>
            </p>
            {has_provenance.then(|| view! {
                <details class="provenance" data-keep="provenance">
                    <summary>{icons::chevron_right("disclosure-chevron")}"Provenance"</summary>
                    <dl class="facts">{provenance}</dl>
                </details>
            })}
        </footer>
    }
}

/// The class summary and the text left after its card and spell tables are extracted.
struct ClassText {
    summary: class_summary::ClassSummary,
    body: Vec<Block>,
    bonus_at: Option<usize>,
    spell_part: Option<spell_table::Part>,
    folded_key: Option<String>,
}

fn class_text(
    entry: &RuleEntry,
    capstone_names: &[String],
    has_race_list: bool,
    has_archetypes: bool,
) -> ClassText {
    let read = class_summary::read(&entry.fields, &entry.body);
    let body = class_summary::without(&entry.body, &read.consumed);
    let mut body =
        also_available::link_names(body, capstone_names, &also_available::capstones_id());
    if has_race_list {
        body.retain(|block| !is_favored_placeholder(block));
    }
    let bonus_at = class_summary::spells_per_day_table(&body).map(|table| table + 1);
    // The spell columns and the table of spells known get a part of their own (#1159).
    let (body, spell_part) = match spell_table::take(&body, entry.kind == EntryKind::PrestigeClass)
    {
        Some((body, part)) => (body, Some(part)),
        None => (body, None),
    };
    // The archetype list replaces printed blurbs and the matrix only if its
    // heading survives. Both the index and saved links need the remaining keys.
    let (body, folded_key) = match fold_archetypes(has_archetypes, &body) {
        Some((folded, key)) => (folded, Some(key)),
        None => (body, None),
    };
    ClassText {
        folded_key,
        summary: read.summary,
        body,
        bonus_at,
        spell_part,
    }
}

/// Home needs only the parts of an entry that determine its heading keys.
/// Match the reader's effective revision, class tables, archetypes and race traits
/// without loading unrelated panels or creating a page and its interactive state.
pub(super) async fn has_heading(
    library: &Library,
    id: &EntryId,
    anchor: &str,
    session: Option<race_cart::Session>,
) -> Result<bool, crate::library::LibraryError> {
    let mut entry = library.entry(id).await?;
    let revisions = if needs(entry.kind).relations {
        library.revisions().await?
    } else {
        None
    };
    let (revision, _) = resolve_revision(library, &mut entry, revisions.as_deref()).await?;
    if revision.is_some_and(|page| !page.active.is_revised()) {
        return Ok(false);
    }
    let body = match entry.kind {
        EntryKind::Race => {
            let listed = race_traits::listed_in(library.catalog(), &entry.body);
            let layout = race_sections::lay_out(&entry.body, listed.as_ref());
            if let Some(session) = session
                && let Some(facts) = library.race_facts().await?
                && let Some(record) = facts.of(id)
                && let Some(headings) =
                    race_cart::saved_headings(library, &entry, record, &layout, session, anchor)
                        .await
            {
                return Ok(headings.iter().any(|h| h.anchor == anchor));
            }
            layout.body
        }
        EntryKind::Class | EntryKind::PrestigeClass | EntryKind::Rule => {
            // Linking capstone names and dropping the favored paragraph change
            // no heading, so neither needs a second shard read on Home.
            let has_rows = entry.kind != EntryKind::PrestigeClass
                && revisions
                    .is_some_and(|r| !r.graph().sources_of(id, RelationKind::Archetype).is_empty());
            if entry.kind == EntryKind::Rule {
                fold_archetypes(has_rows, &entry.body).map_or(entry.body, |(folded, _)| folded)
            } else {
                class_text(&entry, &[], false, has_rows).body
            }
        }
        _ => entry.body,
    };
    Ok(entry_contents::destinations(&body)
        .iter()
        .any(|h| h.anchor == anchor))
}

/// The rows of the archetype list of the page `id`: none when nothing is an archetype of it.
fn archetype_rows(library: &Library, id: &EntryId, indexes: &Indexes) -> Vec<archetypes::Row> {
    indexes
        .relations
        .as_deref()
        .map(|relations| archetype_list::rows_of(library, id, relations, indexes.trades.as_deref()))
        .unwrap_or_default()
}

/// The body without its archetype blurbs, and the heading that the list goes under. `None` when the
/// page has no rows or no such heading: its text stays as it is.
fn fold_archetypes(has_rows: bool, body: &[Block]) -> Option<(Vec<Block>, String)> {
    if !has_rows {
        return None;
    }
    let folded = archetypes::fold_body(body)?;
    let key = Sections::read(&folded, false).archetypes_key()?.to_owned();
    Some((folded, key))
}

/// The archetype list that `RichBody` draws under the heading. `body` gives the names of the features,
/// and `feature` is the word for one.
fn archetype_list(
    entry: &RuleEntry,
    book: &Option<String>,
    rows: Vec<archetypes::Row>,
    body: &[Block],
    feature: &'static str,
    cart: Option<ClassPage>,
) -> Callback<(), AnyView> {
    let (of, book) = (entry.id.clone(), book.clone());
    let features = archetypes::feature_options(&rows, &archetypes::feature_headings(body));
    Callback::new(move |()| {
        view! {
            <ArchetypeList
                of=of.clone()
                book=book.clone()
                feature
                rows=rows.clone()
                cart
                features=features.clone()
            />
        }
        .into_any()
    })
}

/// The notice on an entry when every book of it is turned off, with the way to them. The first book
/// is the primary one. A topic page has none: the books of its topics are off, and the link names
/// no book to look for.
pub(super) fn off_notice(library: &Library, id: &EntryId) -> AnyView {
    let stub = library.stub(id);
    let books = stub.map_or(&[][..], crate::membership::members);
    let topic_page = stub.is_some_and(|stub| !stub.listed_books.is_empty());
    let first = books.first().map_or("", |id| {
        library
            .source(id)
            .map_or(id.as_str(), |source| source.title.as_str())
    });
    view! {
        <p class="notice disabled-book-notice">
            {off_sentence(first, books.len().saturating_sub(1), topic_page)}
            " "
            <a href=Route::BooksManage { group: None, find: first.to_string() }.href()>"Manage books"</a>
        </p>
    }
    .into_any()
}

/// The sentence of the turned-off notice: the entry's primary book by name, and how many
/// `others` print it (#917). A topic page is in no book, so its sentence is about its topics (#989).
fn off_sentence(first: &str, others: usize, topic_page: bool) -> String {
    if topic_page {
        return "Every topic on this page is in a book that is turned off.".to_string();
    }
    match others {
        0 => format!("This entry's book, {first}, is turned off."),
        n => format!(
            "This entry's books, {first} and {}, are turned off.",
            fmt::pluralize(n, "other", "others")
        ),
    }
}

/// The name of the Options section in the index and its number of options. One group gives its own
/// name; more give a number each, `95 + 43`.
fn options_row(groups: &[cast_iron_schema::OptionGroup]) -> Option<(String, String)> {
    let name = match groups {
        [] => return None,
        [only] => only.label.clone(),
        _ => "Options".to_string(),
    };
    let counts: Vec<String> = groups
        .iter()
        .map(|group| fmt::count(group.entries.len()))
        .collect();
    Some((name, counts.join(" + ")))
}

/// The views that a class page draws among the blocks of its body for the Options section (#739):
/// the row under each feature that grants a choice from a group, then the section itself at `at`,
/// before the Archetypes heading (at the end of the body when the page has none). A group that no feature
/// names has no row, and its chip in the section works all the same.
fn options_inserts(
    body: &[Block],
    at: usize,
    entry: &RuleEntry,
    book: &Option<String>,
    groups: Vec<cast_iron_schema::OptionGroup>,
) -> rich::Inserts {
    let named: Vec<&cast_iron_schema::OptionGroup> = groups.iter().collect();
    let mut inserts: rich::Inserts = Vec::new();
    for link in option_list::option_links(body, entry.id.as_str(), &entry.title, &named) {
        let Some(group) = groups.iter().find(|group| group.slug == link.group) else {
            continue;
        };
        let (class, book) = (entry.id.clone(), book.clone());
        let (slug, label, count) = (group.slug.clone(), group.label.clone(), group.entries.len());
        inserts.push((
            link.before,
            Callback::new(move |()| {
                view! {
                    <OptionsLink class=class.clone() book=book.clone() slug=slug.clone()
                        label=label.clone() count />
                }
                .into_any()
            }),
        ));
    }
    let (class, book) = (entry.id.clone(), book.clone());
    inserts.push((
        at,
        Callback::new(move |()| {
            view! { <OptionsSection class=class.clone() book=book.clone() groups=groups.clone() /> }
                .into_any()
        }),
    ));
    inserts
}

/// The line that opens the rule Determine Bonuses at its table.
fn bonus_spells_link(line: String) -> Callback<(), AnyView> {
    Callback::new(move |()| {
        let href = EntryId::parse(class_summary::BONUS_SPELLS_RULE)
            .ok()
            .map(|id| {
                Route::Entry {
                    id,
                    anchor: Some(class_summary::BONUS_SPELLS_ANCHOR.into()),
                    book: None,
                    chain: None,
                    section: None,
                    arch: Default::default(),
                }
                .href()
            });
        view! {
            <p class="bonus-spells"><a class="page-link" href=href>{line.clone()}</a></p>
        }
        .into_any()
    })
}

/// The kind in the metadata line: the list it opens and what it says. A trait names its
/// category and a racial trait whether it is standard or alternate; every other kind names itself.
/// No list holds the rules, so a rule has no route: `Rule` opened Books, which lists none (#976).
/// A rule that adds to another entry says how, as search does: `Mythic`, not `Rule` (#985).
fn kind_link(entry: &RuleEntry) -> (Option<Route>, String) {
    match &entry.fields {
        TypedFields::Feat(fields) if !fields.feat_types.is_empty() => (
            Some(Route::browse_kind(EntryKind::Feat)),
            format!("{} feat", fields.feat_types.join(", ")),
        ),
        TypedFields::Trait(fields) if !fields.category.trim().is_empty() => (
            Some(Route::browse_kind_facets(
                EntryKind::Trait,
                vec![("trait_category".into(), fields.category.to_lowercase())],
            )),
            format!("{} trait", facet_label("trait_category", &fields.category)),
        ),
        TypedFields::RacialTrait(fields) => (
            Some(Route::browse_kind(EntryKind::RacialTrait)),
            format!(
                "{} racial trait",
                if fields.alternate {
                    "Alternate"
                } else {
                    "Standard"
                }
            ),
        ),
        _ if entry.kind == EntryKind::Rule => {
            let addon = entry
                .relations
                .iter()
                .find(|relation| relation.kind == RelationKind::Addon)
                .and_then(|relation| relation.label);
            let label = addon.map_or_else(|| kind_name(entry.kind), addon_name);
            (None, label.to_string())
        }
        _ => (
            Some(Route::browse_kind(entry.kind)),
            kind_name(entry.kind).to_string(),
        ),
    }
}

/// A trait's detail, under the metadata line.
fn head_facts(entry: &RuleEntry) -> Vec<String> {
    match &entry.fields {
        TypedFields::Trait(fields) => fields.detail.iter().cloned().collect(),
        _ => Vec::new(),
    }
}

/// The footer's licence sentence for an entry's `license_refs`. Open Game License wins when the
/// entry names it (the line every entry carried before per-entry bases); an entry that names only
/// the Community Use Policy says so; an entry that names neither says nothing about a licence.
pub(super) fn licence_line(license_refs: &[String]) -> &'static str {
    let names = |wanted: &str| license_refs.iter().any(|reference| reference == wanted);
    if names("ogl-1.0a") {
        "Open Game License content. "
    } else if names("legal#community-use") {
        "Used under Paizo's Community Use Policy. "
    } else {
        ""
    }
}

/// The words of an entry id's last segment, for the `Search for it` link of an unknown entry.
fn search_words(id: &EntryId) -> String {
    id.as_str()
        .rsplit('/')
        .next()
        .unwrap_or_default()
        .replace('-', " ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use cast_iron_schema::{
        FeatFields, RacialTraitFields, Relation, RelationLabel, SpellFields, StatRow, TraitFields,
    };

    #[test]
    fn the_turned_off_notice_names_the_first_book_and_counts_the_others() {
        assert_eq!(
            off_sentence("Bestiary", 0, false),
            "This entry's book, Bestiary, is turned off."
        );
        assert_eq!(
            off_sentence("Bestiary", 1, false),
            "This entry's books, Bestiary and 1 other, are turned off."
        );
        assert_eq!(
            off_sentence("Bestiary", 3, false),
            "This entry's books, Bestiary and 3 others, are turned off."
        );
        assert_eq!(
            off_sentence("", 0, true),
            "Every topic on this page is in a book that is turned off."
        );
    }

    #[test]
    fn the_licence_line_follows_the_entry_license_refs() {
        let refs = |values: &[&str]| values.iter().map(|v| v.to_string()).collect::<Vec<_>>();
        assert_eq!(
            licence_line(&refs(&["ogl-1.0a", "legal#community-use"])),
            "Open Game License content. "
        );
        assert_eq!(
            licence_line(&refs(&["legal#community-use"])),
            "Used under Paizo's Community Use Policy. "
        );
        assert_eq!(licence_line(&refs(&[])), "");
    }

    fn text(value: &str) -> Inline {
        Inline::Text { v: value.into() }
    }

    fn level_row(value: Vec<Inline>) -> Block {
        Block::StatBlock {
            title: None,
            rows: vec![StatRow {
                label: "Level".into(),
                value,
            }],
        }
    }

    fn spell(levels: &[(&str, u8)]) -> TypedFields {
        TypedFields::Spell(SpellFields {
            levels: levels
                .iter()
                .map(|(class, level)| SpellLevel {
                    class: (*class).into(),
                    level: *level,
                })
                .collect(),
            ..Default::default()
        })
    }

    fn row_value(blocks: &[Block]) -> &[Inline] {
        match &blocks[0] {
            Block::StatBlock { rows, .. } => &rows[0].value,
            other => panic!("expected a stat block, got {other:?}"),
        }
    }

    #[test]
    fn a_spell_level_row_reads_cantrips_for_level_zero() {
        let body = vec![level_row(vec![text("0: Cleric, Wizard")])];
        let out = spell_level_body(&body, &spell(&[("Wizard", 0), ("Cleric", 0)]));
        // The typed list is the source; the printed row supplies the class order.
        assert_eq!(row_value(&out), [text("Cantrips: Cleric, Wizard")]);
        // The label stays.
        assert!(matches!(
            &out[0],
            Block::StatBlock { rows, .. } if rows[0].label == "Level"
        ));
    }

    #[test]
    fn levels_group_ascending_with_the_printed_class_order() {
        let body = vec![level_row(vec![
            text("2: Druid, Arcanist"),
            Inline::Break,
            text("3: Cleric"),
        ])];
        let out = spell_level_body(
            &body,
            &spell(&[("Arcanist", 2), ("Cleric", 3), ("Druid", 2)]),
        );
        assert_eq!(
            row_value(&out),
            [text("2: Druid, Arcanist"), Inline::Break, text("3: Cleric"),]
        );
    }

    #[test]
    fn a_row_that_disagrees_with_the_typed_levels_is_left_alone() {
        let body = vec![level_row(vec![text("0: Cleric, Wizard")])];
        assert_eq!(spell_level_body(&body, &spell(&[("Wizard", 0)])), body);
        // Case and spacing do not decide the comparison, as in the drift check.
        let cased = vec![level_row(vec![text("0:  wizard")])];
        assert_eq!(
            row_value(&spell_level_body(&cased, &spell(&[("Wizard", 0)]))),
            [text("Cantrips: Wizard")]
        );
    }

    #[test]
    fn nothing_is_rewritten_without_typed_levels_or_a_plain_row() {
        let body = vec![level_row(vec![text("0: Wizard")])];
        assert_eq!(spell_level_body(&body, &spell(&[])), body);
        assert_eq!(spell_level_body(&body, &TypedFields::None), body);
        // A styled or linked row would lose that content, so it stays as printed.
        let styled = vec![level_row(vec![Inline::Strong {
            c: vec![text("0: Wizard")],
        }])];
        assert_eq!(spell_level_body(&styled, &spell(&[("Wizard", 0)])), styled);
    }

    fn r(target: &str, anchor: Option<&str>) -> EntryReference {
        EntryReference {
            target: EntryId::parse(target).unwrap(),
            anchor: anchor.map(String::from),
        }
    }

    #[test]
    fn every_retirement_reason_has_its_own_reader_facing_label() {
        let reasons = [
            RetirementReason::Rights,
            RetirementReason::OutOfScope,
            RetirementReason::NoSource,
            RetirementReason::Unrepresentable,
        ];
        for language in [UiLanguage::English, UiLanguage::German] {
            let mut labels = reasons
                .map(|reason| retirement_reason_label(reason, language))
                .to_vec();
            assert!(labels.iter().all(|label| !label.is_empty()));
            labels.sort_unstable();
            labels.dedup();
            assert_eq!(labels.len(), reasons.len());
        }
    }

    #[test]
    fn references_dedupe_by_target() {
        let out = unique_targets(&[r("a/x", Some("one")), r("a/y", None), r("a/x", Some("two"))]);
        assert_eq!(out.len(), 2);
        assert_eq!(out[0].anchor, None);
        let single = unique_targets(&[r("a/x", Some("one"))]);
        assert_eq!(single[0].anchor.as_deref(), Some("one"));
    }

    fn of_kind(kind: EntryKind, fields: TypedFields) -> RuleEntry {
        RuleEntry {
            id: EntryId::parse("ref/x/y").unwrap(),
            kind,
            title: "Y".into(),
            aon: None,
            source_ids: vec!["c".into()],
            sources: vec![],
            expanded_in: vec![],
            stat_sets: vec![],
            stat_terms: vec![],
            section: vec![],
            parent: None,
            body: vec![],
            fields,
            tags: vec![],
            race_group: None,
            affliction: None,
            trap: None,
            weapon: None,
            armor: None,
            price_cp: None,
            links: vec![],
            provenance: vec![],
            license_refs: vec![],
            relations: vec![],
        }
    }

    #[test]
    fn a_feat_names_its_types_in_the_kind_link_and_a_trait_its_detail_in_the_facts_line() {
        let feat = |types: &[&str]| {
            of_kind(
                EntryKind::Feat,
                TypedFields::Feat(FeatFields {
                    feat_types: types.iter().map(|t| t.to_string()).collect(),
                    ..Default::default()
                }),
            )
        };
        assert_eq!(
            kind_link(&feat(&["Combat", "Teamwork"])).1,
            "Combat, Teamwork feat"
        );
        assert_eq!(kind_link(&feat(&[])).1, "Feat");
        let tr = |detail: Option<&str>| {
            of_kind(
                EntryKind::Trait,
                TypedFields::Trait(TraitFields {
                    category: "Race".into(),
                    detail: detail.map(str::to_string),
                }),
            )
        };
        assert_eq!(head_facts(&tr(Some("Half-Elf"))), ["Half-Elf"]);
        assert!(head_facts(&tr(None)).is_empty());
    }

    #[test]
    fn the_kind_link_names_a_trait_category_and_a_racial_trait_kind() {
        let tr = of_kind(
            EntryKind::Trait,
            TypedFields::Trait(TraitFields {
                category: "Combat".into(),
                detail: None,
            }),
        );
        let (route, label) = kind_link(&tr);
        assert_eq!(label, "Combat trait");
        let href = route.map(|route| route.href()).unwrap_or_default();
        assert!(href.contains("facet=trait_category:combat"));
        let uncategorised = of_kind(EntryKind::Trait, TypedFields::Trait(TraitFields::default()));
        assert_eq!(kind_link(&uncategorised).1, "Trait");
        let racial = |alternate| {
            of_kind(
                EntryKind::RacialTrait,
                // The workspace build turns on corpus-only fields; the client build has none.
                #[allow(clippy::needless_update)]
                TypedFields::RacialTrait(RacialTraitFields {
                    alternate,
                    ..Default::default()
                }),
            )
        };
        assert_eq!(kind_link(&racial(true)).1, "Alternate racial trait");
        assert_eq!(kind_link(&racial(false)).1, "Standard racial trait");
        // A rule has no list, so its kind is not a link (#976).
        let (route, label) = kind_link(&of_kind(EntryKind::Rule, TypedFields::None));
        assert_eq!((route.is_none(), label.as_str()), (true, "Rule"));
        // The mythic rules of a spell are a rule that adds to it (#985).
        let mut mythic = of_kind(EntryKind::Rule, TypedFields::None);
        mythic.relations = vec![Relation {
            kind: RelationKind::Addon,
            target: EntryId::parse("ref/spell/fireball").unwrap(),
            label: Some(RelationLabel::Mythic),
        }];
        let (route, label) = kind_link(&mythic);
        assert_eq!((route.is_none(), label.as_str()), (true, "Mythic"));
    }
}
