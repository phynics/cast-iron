//! Typed renderers for entry content. Every `Block` and `Inline` variant becomes a Leptos
//! node; nothing here builds markup from strings. Pure helpers sit at the top and have native
//! tests.

use super::class_cart::ClassPage;
use super::{footnotes, icons, progression, stat_note, translated};
use crate::bold_features::Named;
use crate::class_sections::Section;
use crate::library::Library;
use crate::outline::{self, Level};
use crate::powers::{self, Placed, Plan};
use crate::route::{self, Route};
use cast_iron_schema::power::{Effect, upgrade_lead};
use cast_iron_schema::stat_layout::{self, Layout, Line, LineKind, Pair, Part, Strip};
use cast_iron_schema::{
    Block, EntryId, EntryKind, FeatureFact, Inline, ParagraphStyle, Table, TableCell, TableRow,
};
use leptos::prelude::*;
use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;
use std::sync::atomic::{AtomicU32, Ordering};

// ---- pure helpers -----------------------------------------------------------------------

pub use cast_iron_schema::headings::{
    RELATED_ANCHOR, keyed_headings, plain_text, split_heading_tag,
};
#[cfg(test)]
use cast_iron_schema::headings::{RESERVED_ANCHOR_KEYS, heading_keys, headings_in_order, slugify};

/// Views that the page draws among the blocks of a body, each with the index of the block it goes
/// before.
pub type Inserts = Vec<(usize, Callback<(), AnyView>)>;

/// The DOM id for a heading key. The prefix keeps content ids away from app ids.
pub fn heading_dom_id(key: &str) -> String {
    format!("h-{key}")
}

/// The `scope` of a header cell. `section` is `"head"`, `"body"`, or `"foot"`.
pub fn th_scope(section: &str, cell: &TableCell, index_in_row: usize) -> &'static str {
    if section == "body" && index_in_row == 0 {
        if cell.rowspan > 1 { "rowgroup" } else { "row" }
    } else if cell.colspan > 1 {
        "colgroup"
    } else {
        "col"
    }
}

fn span_attr(value: u16) -> Option<String> {
    (value > 1).then(|| value.to_string())
}

/// How a cell of an ordinary table takes its width. A value of a few characters stays on one line,
/// prose keeps a readable width, and the text between them wraps as it must.
fn cell_class(cell: &TableCell) -> Option<&'static str> {
    if cell.colspan > 1 {
        return None;
    }
    match plain_text(&cell.content).trim().chars().count() {
        1..=12 => Some("cell-short"),
        0 | 13..=40 => None,
        _ => Some("cell-long"),
    }
}

/// Whether the first column of a table can stay in view while the others scroll: it must hold one
/// cell for each row.
fn pins_first(table: &Table) -> bool {
    table
        .body
        .iter()
        .all(|row| row.cells.first().is_none_or(|cell| cell.rowspan <= 1))
}

/// The rows of a class table with its column names again above every fifth level. The cells are
/// empty and the row is hidden from assistive technology: the stylesheet writes the names from
/// `data-label`, so the document holds each name once.
fn with_heads_again(rows: Vec<AnyView>, head: &[TableRow]) -> Vec<AnyView> {
    let mut out = Vec::with_capacity(rows.len());
    for (index, row) in rows.into_iter().enumerate() {
        if progression::names_again_before(index)
            && let Some(head) = head.last()
        {
            let names: Vec<AnyView> = head
                .cells
                .iter()
                .map(|cell| view! { <td data-label=plain_text(&cell.content)></td> }.into_any())
                .collect();
            out.push(view! { <tr class="head-again" aria-hidden="true">{names}</tr> }.into_any());
        }
        out.push(row);
    }
    out
}

// ---- inline -----------------------------------------------------------------------------

pub fn inlines(items: &[Inline]) -> Vec<AnyView> {
    items.iter().map(inline).collect()
}

/// A field label such as `Benefit:` reads as the typed field name `benefit`.
fn field_label(items: &[Inline]) -> String {
    plain_text(items)
        .trim()
        .trim_end_matches(':')
        .trim()
        .to_lowercase()
}

/// Inlines with the quiet `changed` label after a stat label that a revision changed. The
/// printed feat body puts its fields in one paragraph as bold labels, so this is where a
/// revised page attaches the marker.
fn inlines_with_changed(
    items: &[Inline],
    changed: &BTreeSet<String>,
    german_feat: bool,
) -> Vec<AnyView> {
    items
        .iter()
        .map(|item| {
            let node = match item {
                Inline::Strong { c } if german_feat => match c.as_slice() {
                    [Inline::Text { v }]
                        if matches!(
                            v.as_str(),
                            "Prerequisite:" | "Prerequisites:" | "Normal:" | "Special:"
                        ) =>
                    {
                        view! { <strong>{super::rules_labels::mechanic(v, true)}</strong> }
                            .into_any()
                    }
                    _ => inline(item),
                },
                _ => inline(item),
            };
            let marked = matches!(item, Inline::Strong { c } if changed.contains(&field_label(c)));
            if marked {
                view! {
                    {node}
                    <span class="tag changed-tag">"changed"</span>
                }
                .into_any()
            } else {
                node
            }
        })
        .collect()
}

fn inline(item: &Inline) -> AnyView {
    match item {
        Inline::Text { v } => v.clone().into_any(),
        Inline::Em { c } => view! { <em>{inlines(c)}</em> }.into_any(),
        Inline::Strong { c } => view! { <strong>{inlines(c)}</strong> }.into_any(),
        Inline::Sup { c } => view! { <sup>{inlines(c)}</sup> }.into_any(),
        Inline::Sub { c } => view! { <sub>{inlines(c)}</sub> }.into_any(),
        Inline::Break => view! { <br /> }.into_any(),
        Inline::Link { target, anchor, c } => {
            let href = Route::Entry {
                id: target.clone(),
                anchor: anchor.clone(),
                book: None,
                chain: None,
                section: None,
                arch: Default::default(),
            }
            .href();
            xref(href, inlines(c))
        }
    }
}

// ---- blocks -----------------------------------------------------------------------------

fn xref(href: String, label: Vec<AnyView>) -> AnyView {
    view! { <a class="xref" href=href>{label}</a> }.into_any()
}

fn digits(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit())
}

/// Split off a printed page or range, retaining the exact suffix for display.
fn trick_credit(credit: &str) -> Option<(&str, &str)> {
    let (title, page) = credit.split_once(" p")?;
    let valid = if let Some(page) = page.strip_prefix(". ") {
        digits(page)
    } else {
        let (first, last) = page.strip_prefix("p. ")?.split_once('–')?;
        digits(first) && digits(last)
    };
    (valid && !title.is_empty() && !title.contains('·')).then(|| (title, &credit[title.len()..]))
}

#[derive(Debug, PartialEq)]
struct TrickCredits<'a> {
    lead: &'a str,
    first: (&'a str, &'a str),
    alternate: Option<(&'a str, &'a str)>,
}

/// The alternate printing describes one trick and need not be among the entry's sources.
fn trick_credits(content: &[Inline]) -> Option<TrickCredits<'_>> {
    let [Inline::Strong { c }, Inline::Text { v }] = content else {
        return None;
    };
    let [Inline::Text { v: dc }] = c.as_slice() else {
        return None;
    };
    if !digits(dc.strip_prefix("DC ")?) {
        return None;
    }
    let mut credits = v.strip_prefix(" · ")?;
    if let Some((weeks, rest)) = credits.split_once(" weeks of training · ") {
        if !digits(weeks) {
            return None;
        }
        credits = rest;
    }
    let lead = &v[..v.len() - credits.len()];
    let (first, alternate) = match credits.split_once(" · Also in ") {
        Some((first, other)) => (first, Some(trick_credit(other)?)),
        None => (credits, None),
    };
    Some(TrickCredits {
        lead,
        first: trick_credit(first)?,
        alternate,
    })
}

fn trick_paragraph(content: &[Inline]) -> Option<Vec<AnyView>> {
    let credits = trick_credits(content)?;
    let library = use_context::<Library>()?;
    let mut nodes = vec![inline(&content[0])];
    let mut push = |lead: &str, (title, pages): (&str, &str)| {
        nodes.push(lead.to_owned().into_any());
        let label = title.to_owned().into_any();
        nodes.push(match super::sources::unique_book_href(&library, title) {
            Some(href) => xref(href, vec![label]),
            None => label,
        });
        nodes.push(pages.to_owned().into_any());
    };
    push(credits.lead, credits.first);
    if let Some(other) = credits.alternate {
        push(" · Also in ", other);
    }
    Some(nodes)
}

/// The general rules of favored class options.
const FAVORED_RULES: &str =
    "ref/carried/advanced-race-guide/rules/core-races/alternate-racial-rules";

fn favored_rules_href(rules: &EntryId) -> String {
    Route::Entry {
        id: rules.clone(),
        anchor: Some("favored-class-options".into()),
        book: None,
        chain: None,
        section: None,
        arch: Default::default(),
    }
    .href()
}

/// The paragraph that links the general rules, for a class page that lists the races itself
/// (#942). `None` for a library without that rule.
pub fn favored_rules_link(library: &Library) -> Option<AnyView> {
    let rules = EntryId::parse(FAVORED_RULES).ok()?;
    library.stub(&rules)?;
    let href = favored_rules_href(&rules);
    Some(
        view! {
            <p><a class="xref" href=href>"Read the general rules for favored class options"</a>"."</p>
        }
        .into_any(),
    )
}

/// Whether a block is the placeholder that [`favored_rules`] replaces.
pub fn is_favored_placeholder(block: &Block) -> bool {
    matches!(block, Block::Paragraph { style: ParagraphStyle::Normal, content }
        if favored_rules(content).is_some())
}

/// The imported class pages and their rule copies promise a separate list, but the
/// link leads to general rules. Match the entire placeholder, including its formatting.
/// The class token is sometimes wrong in the source, so never use it to infer a bonus.
fn favored_rules(items: &[Inline]) -> Option<&EntryId> {
    let [Inline::Em { c }] = items else {
        return None;
    };
    let [
        Inline::Text { v: lead },
        Inline::Link {
            target,
            anchor: Some(anchor),
            c,
        },
        Inline::Text { v: end },
    ] = c.as_slice()
    else {
        return None;
    };
    let class = lead
        .strip_prefix("The favored class options for ")?
        .strip_suffix(" are listed on the ")?;
    (!class.is_empty()
        && class
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b == b'_' || b == b' ')
        && target.as_str() == FAVORED_RULES
        && anchor == "favored-class-options"
        && matches!(c.as_slice(), [Inline::Text { v }] if v == "separate class options page")
        && end == ".")
        .then_some(target)
}

/// Renders blocks in order. Consecutive entry links share one list.
pub fn blocks(items: &[Block]) -> Vec<AnyView> {
    Renderer::new(items).blocks(items)
}

/// A class feature is entry prose even when it is redrawn after a pick. Direct
/// paragraphs can show rule previews. Lists and quotations keep their nested semantics.
pub(super) fn feature_prose(items: &[Block]) -> Vec<AnyView> {
    Renderer::new(items).blocks_of(items.iter(), true, None)
}

/// The spell columns of a class table, as printed.
pub fn spell_columns(table: &Table) -> AnyView {
    let (_, region) = progression::spells_labels(table);
    Renderer::new(&[]).rules_table(table, Some("progression-table"), Some(region))
}

enum ProseOverlay {
    Replace(Vec<Block>),
    Covered,
    Fallback,
}

struct BodyOverlay {
    locale: String,
    titles: BTreeMap<String, String>,
    prose: BTreeMap<*const Block, ProseOverlay>,
}

impl BodyOverlay {
    fn add_paragraphs(
        &mut self,
        body: &[Block],
        renderer: &Renderer,
        content: &cast_iron_schema::language_pack::Content,
    ) {
        let mut note = false;
        for (index, block) in body.iter().enumerate() {
            if matches!(block, Block::Heading { .. }) {
                note = footnotes::is_note_heading(block);
            }
            let ptr = std::ptr::from_ref(block);
            if !note
                && matches!(block, Block::Paragraph { .. })
                && !renderer.layouts.contains_key(&ptr)
                && !renderer.named.contains_key(&ptr)
                && let Some(paragraph) = content.paragraphs.get(&index.to_string())
            {
                self.prose
                    .insert(ptr, ProseOverlay::Replace(translated::blocks(paragraph)));
            }
        }
    }

    fn new(
        body: &[Block],
        renderer: &Renderer,
        content: &cast_iron_schema::language_pack::Content,
        locale: &str,
    ) -> Self {
        let titles = cast_iron_sort::map_of(
            content
                .sections
                .iter()
                .filter_map(|(key, section)| Some((key.clone(), section.title.clone()?))),
        );
        let mut prose = BTreeMap::new();
        let mut headings = body
            .iter()
            .filter(|block| matches!(block, Block::Heading { .. }));
        // The outer option distinguishes a keyless section from the entry's opening span.
        let mut section = Some(None);
        let mut note_span = false;
        for span in body.split(|block| matches!(block, Block::Heading { .. })) {
            let blocks = span
                .iter()
                .skip_while(|block| matches!(block, Block::StatBlock { .. }));
            // A note heading and its first paragraph move into the Notes group. Keep
            // that whole span in English so extraction cannot discard a replacement
            // or any paragraphs after the note.
            if note_span {
                let remaining = match span {
                    [Block::Paragraph { .. }, following @ ..] => following,
                    _ => span,
                };
                if let Some(first) = remaining
                    .iter()
                    .find(|block| translated::prose_block(block))
                {
                    prose.insert(std::ptr::from_ref(first), ProseOverlay::Fallback);
                }
            } else if let Some(key) = section
                && blocks.clone().all(|block| {
                    let ptr = std::ptr::from_ref(block);
                    translated::prose_block(block)
                        && !renderer.layouts.contains_key(&ptr)
                        && !renderer.named.contains_key(&ptr)
                })
            {
                let mut blocks = blocks;
                if let Some(first) = blocks.next() {
                    let first = std::ptr::from_ref(first);
                    if let Some(localized) = translated::body(content, key) {
                        prose.insert(first, ProseOverlay::Replace(translated::blocks(localized)));
                        prose.extend(
                            blocks.map(|block| (std::ptr::from_ref(block), ProseOverlay::Covered)),
                        );
                    } else {
                        prose.insert(first, ProseOverlay::Fallback);
                    }
                }
            }
            let Some(heading) = headings.next() else {
                break;
            };
            note_span = footnotes::is_note_heading(heading);
            section = renderer
                .keys
                .get(&std::ptr::from_ref(heading))
                .and_then(|key| key.as_deref().map(Some));
        }
        Self {
            locale: locale.to_owned(),
            titles,
            prose,
        }
    }
}

/// Renders a body. Each heading finds its key by identity in the table that [`keyed_headings`]
/// built from the same slice, so the ids cannot drift from the keys whatever order it renders in.
struct Renderer {
    overlay: Option<BodyOverlay>,
    german_labels: bool,
    spell_display: BTreeMap<String, String>,
    locale: Option<String>,
    keys: BTreeMap<*const Block, Option<String>>,
    /// The element each heading renders as, and the level whose look it keeps (#12, L3). A power
    /// name is keyed by the block that it starts at.
    levels: BTreeMap<*const Block, Level>,
    /// How each stat block draws, and the paragraphs whose text moved into one (#1013, #911).
    layouts: BTreeMap<*const Block, Layout>,
    /// The lines with a note, by the stat block that draws them (#1155), and those of the block
    /// that is drawn now.
    stat_lines: BTreeMap<*const Block, Vec<stat_note::Line>>,
    block_lines: Vec<stat_note::Line>,
    linked_attacks: Vec<EntryId>,
    /// Lowercase labels of the stat rows that a revision changed.
    changed: BTreeSet<String>,
    /// The headings where a class page's sections start, by heading key.
    marks: BTreeMap<String, Section>,
    /// How many class progressions have been drawn, to tell their disclosures apart.
    progressions: usize,
    /// The paragraph where a class page's Features section starts, when no heading does (#918).
    features_lead: Option<*const Block>,
    /// The paragraphs that a place of the address names, with its anchor (#1122).
    named: BTreeMap<*const Block, String>,
    /// The footnotes of an entry page, once its body is split (#507).
    notes: Option<NoteState>,
    /// A view that takes its place right after the class page's Archetypes heading, before the
    /// section's introduction, so the list is the first thing a reader finds there (#170, part D).
    slot: Option<(String, Callback<(), AnyView>)>,
    /// Views that go in before a top-level block of the body, by the block (#739: the Options
    /// section, and the row under a feature that grants a choice from a group).
    before: BTreeMap<*const Block, Vec<Callback<(), AnyView>>>,
    /// Views that go in after the last top-level block.
    at_end: Vec<Callback<(), AnyView>>,
    /// True when the Archetypes heading has just been rendered and the slot is next.
    slot_open: bool,
    /// The entry whose body this is. An `entry-link` row names the listed entry's book, unless
    /// that is this entry's own row book (#461).
    hub: Option<EntryId>,
    /// The book the reader came from (`?book=`). An `entry-link` row to an entry of that book
    /// keeps it, so the breadcrumb and previous/next stay with the book.
    book: Option<String>,
    /// The listed features (corpus format 4, #540). A heading that `feature_of` finds in them
    /// renders as a feature head.
    features: Vec<FeatureFact>,
    class_page: Option<ClassPage>,
    feat: bool,
    /// The chapter whose page prints this body between others.
    chapter: Option<String>,
}

/// What the renderer knows about the footnotes of the entry it renders: where each note stands,
/// how markers find it, and which markers cited it (for the way back).
struct NoteState {
    entry: EntryId,
    book: Option<String>,
    chain: Option<EntryId>,
    /// The chapter page that prints the entry, when that is the page.
    chapter: Option<String>,
    /// Per note, in order: the final heading key, the printed label, the anchor as written, and
    /// how many main blocks come before it.
    notes: Vec<NoteInfo>,
    /// The ids of the markers that cite each note, in the order they appear.
    cited_by: Vec<Vec<String>>,
    /// The index of the top-level main block being rendered.
    position: usize,
}

impl NoteState {
    /// The address of a note or a marker on the page.
    fn href(&self, anchor: &str) -> String {
        let anchor = Some(anchor.to_string());
        match (&self.chapter, &self.book) {
            (Some(chapter), Some(source)) => Route::BookChapter {
                source: source.clone(),
                chapter: chapter.clone(),
                anchor,
            },
            _ => Route::Entry {
                id: self.entry.clone(),
                anchor,
                book: self.book.clone(),
                chain: self.chain.clone(),
                section: None,
                arch: Default::default(),
            },
        }
        .href()
    }

    /// The note that a superscript cites, if it cites one of this entry, and the new id of the
    /// marker. The citation is recorded here, so the way back lists the markers in the order
    /// this is called: the order the page renders in, whether a marker stands in a paragraph, a
    /// table cell or a stat row (#534).
    fn cite(&mut self, previous: Option<&Inline>, content: &[Inline]) -> Option<(usize, String)> {
        let note = match footnotes::linked_anchor(content, &self.entry) {
            Some(anchor) => self.notes.iter().position(|note| note.anchor == anchor)?,
            None => {
                let label = footnotes::marker_label(previous, content)?;
                footnotes::resolve(
                    self.notes.iter().map(|note| (note.label.as_str(), note.at)),
                    &label,
                    self.position,
                )?
            }
        };
        let id = format!(
            "fnref-{}-{}",
            self.notes[note].key,
            self.cited_by[note].len() + 1
        );
        self.cited_by[note].push(id.clone());
        Some((note, id))
    }
}

struct NoteInfo {
    key: String,
    label: String,
    anchor: String,
    at: usize,
    /// The accessible name of a marker that links here (`Note 1`, `Bonus feat, note B`).
    name: String,
}

impl Renderer {
    fn new(body: &[Block]) -> Self {
        Self::planned(body, &Plan::default())
    }

    /// A renderer for a body whose class-option powers are laid out by `plan`: the power names
    /// are headings too, so they take part in the outline.
    fn planned(body: &[Block], plan: &Plan<'_>) -> Self {
        let keys = cast_iron_sort::map_of(
            keyed_headings(body)
                .into_iter()
                .map(|(block, key)| (std::ptr::from_ref(block), key)),
        );
        Self {
            overlay: None,
            german_labels: false,
            spell_display: BTreeMap::new(),
            locale: None,
            keys,
            levels: outline_of(body, plan),
            layouts: cast_iron_sort::map_of(
                stat_layout::layouts(body)
                    .into_iter()
                    .map(|(index, layout)| (std::ptr::from_ref(&body[index]), layout)),
            ),
            stat_lines: BTreeMap::new(),
            block_lines: Vec::new(),
            linked_attacks: Vec::new(),
            changed: BTreeSet::new(),
            marks: BTreeMap::new(),
            progressions: 0,
            features_lead: None,
            named: BTreeMap::new(),
            notes: None,
            slot: None,
            before: BTreeMap::new(),
            at_end: Vec::new(),
            slot_open: false,
            hub: None,
            book: None,
            features: Vec::new(),
            class_page: None,
            feat: false,
            chapter: None,
        }
    }

    /// Views that the page draws among the blocks of `body`: each goes before the block at its
    /// index, and one at `body.len()` goes after the last block.
    fn with_inserts(mut self, body: &[Block], inserts: Inserts) -> Self {
        for (index, view) in inserts {
            match body.get(index) {
                Some(block) => self
                    .before
                    .entry(std::ptr::from_ref(block))
                    .or_default()
                    .push(view),
                None => self.at_end.push(view),
            }
        }
        self
    }

    /// The level of the feature that a heading with this explicit anchor prints: `None` when the
    /// heading is no listed feature, `Some(None)` for a feature with no level. The rule is the
    /// schema's, shared with the search aliases.
    fn feature_of(&self, anchor: Option<&str>) -> Option<Option<u8>> {
        cast_iron_schema::headings::feature_of(anchor, &self.features).map(|fact| fact.level)
    }

    /// How the heading or power that starts at `block` renders. A block the outline does not know
    /// (a heading that the body split off) keeps the level it was stored with.
    fn level_of(&self, block: &Block, stored: u8) -> Level {
        self.levels
            .get(&std::ptr::from_ref(block))
            .copied()
            .unwrap_or_else(|| Level {
                element: outline::printed(stored),
                printed: outline::printed(stored),
            })
    }

    /// The headings of `features` render as feature heads. A fact with no heading in the body is
    /// ignored, so the data may run ahead of the text or the other way round.
    fn with_features(mut self, features: &[FeatureFact]) -> Self {
        self.features = features.to_vec();
        self
    }

    fn with_slot(mut self, slot: Option<(String, Callback<(), AnyView>)>) -> Self {
        self.slot = slot;
        self
    }

    fn with_marks(mut self, marks: Vec<(String, Section)>) -> Self {
        self.marks = cast_iron_sort::map_of(marks);
        self
    }

    fn with_features_lead(mut self, body: &[Block], lead: Option<usize>) -> Self {
        self.features_lead = lead.and_then(|at| body.get(at)).map(std::ptr::from_ref);
        self
    }

    fn with_named(mut self, body: &[Block], named: &[Named]) -> Self {
        self.named = cast_iron_sort::map_of(named.iter().filter_map(|named| {
            Some((std::ptr::from_ref(body.get(named.at)?), named.key.clone()))
        }));
        self
    }

    fn with_stat_lines(mut self, body: &[Block], lines: Vec<stat_note::Line>) -> Self {
        for line in lines {
            if let Some(block) = body.get(line.block) {
                self.stat_lines
                    .entry(std::ptr::from_ref(block))
                    .or_default()
                    .push(line);
            }
        }
        self
    }

    fn with_changed(mut self, changed: BTreeSet<String>) -> Self {
        self.changed = changed;
        self
    }
}

impl Renderer {
    fn blocks(&mut self, items: &[Block]) -> Vec<AnyView> {
        self.blocks_of(items.iter(), false, None)
    }

    /// The body of an entry page: the rules text, then its footnotes as one quiet group (#507).
    /// A body without notes renders as [`Self::blocks`] does.
    fn entry_body(
        &mut self,
        body: &[Block],
        entry: EntryId,
        book: Option<String>,
        plan: &Plan<'_>,
    ) -> Vec<AnyView> {
        self.hub = Some(entry.clone());
        self.book = book.clone();
        let split = footnotes::split(body);
        if split.notes.is_empty() {
            return self.blocks_of(body.iter(), true, Some(plan));
        }
        let notes = split
            .notes
            .iter()
            .map(|note| {
                let key = self
                    .keys
                    .get(&std::ptr::from_ref(note.heading))
                    .cloned()
                    .flatten()
                    .unwrap_or_default();
                let anchor = match note.heading {
                    Block::Heading {
                        anchor: Some(anchor),
                        ..
                    } => anchor.clone(),
                    _ => key.clone(),
                };
                NoteInfo {
                    key,
                    label: note.label.to_string(),
                    anchor,
                    at: note.at,
                    name: footnotes::marker_name(note.label, note.text),
                }
            })
            .collect::<Vec<_>>();
        self.notes = Some(NoteState {
            entry,
            book,
            chain: self
                .feat
                .then(|| route::use_route().with_untracked(Route::chain))
                .flatten(),
            chapter: self.chapter.clone(),
            cited_by: vec![Vec::new(); notes.len()],
            notes,
            position: 0,
        });
        let mut out = self.blocks_of(split.main.iter().copied(), true, Some(plan));
        out.push(self.notes_group(&split.notes));
        out
    }

    /// `top` marks the blocks of the entry body itself, so a marker knows which notes follow it.
    /// A block nested in a list or a quote has the position of the block that holds it. A power
    /// of the `plan` takes the place of its blocks.
    fn blocks_of<'a>(
        &mut self,
        items: impl Iterator<Item = &'a Block>,
        top: bool,
        plan: Option<&Plan<'_>>,
    ) -> Vec<AnyView> {
        let mut out = Vec::new();
        let mut run: Vec<AnyView> = Vec::new();
        // The outer renderer still owns complex features, including tables, footnotes
        // and subheadings. Their additions follow the entire original section.
        let mut gains: Vec<(u8, AnyView)> = Vec::new();
        let mut covered = 0;
        for (index, item) in items.enumerate() {
            if top && let Some(state) = self.notes.as_mut() {
                state.position = index;
            }
            if covered > 0 {
                covered -= 1;
                continue;
            }
            if !gains.is_empty()
                && let Block::Heading { level, .. } = item
            {
                if !run.is_empty() {
                    let list = std::mem::take(&mut run);
                    out.push(view! { <ul class="entry-links">{list}</ul> }.into_any());
                }
                while let Some((_, view)) = gains.pop_if(|(parent, _)| *parent >= *level) {
                    out.push(view);
                }
            }
            if top && let Some(views) = self.before.remove(&std::ptr::from_ref(item)) {
                if !run.is_empty() {
                    let list = std::mem::take(&mut run);
                    out.push(view! { <ul class="entry-links">{list}</ul> }.into_any());
                }
                out.extend(views.into_iter().map(|view| view.run(())));
            }
            if let Some(placed) = plan.and_then(|plan| plan.at(item)) {
                if !run.is_empty() {
                    let list = std::mem::take(&mut run);
                    out.push(view! { <ul class="entry-links">{list}</ul> }.into_any());
                }
                covered = placed.len - 1;
                out.push(self.power(placed, self.level_of(item, placed.heading)));
                continue;
            }
            if let Block::EntryLink { target, title } = item {
                run.push(self.entry_link_row(target, title));
                continue;
            }
            if !run.is_empty() {
                let list = std::mem::take(&mut run);
                out.push(view! { <ul class="entry-links">{list}</ul> }.into_any());
            }
            if top
                && let Some(page) = self.class_page
                && let Block::Heading { level, anchor, .. } = item
                && let Some((count, view, after)) = page.feature(
                    item,
                    self.level_of(item, *level),
                    self.feature_of(anchor.as_deref()),
                )
            {
                covered = count;
                gains.push((*level, after));
                out.push(view);
                continue;
            }
            let translation = self.overlay.as_mut().and_then(|overlay| {
                overlay
                    .prose
                    .remove(&std::ptr::from_ref(item))
                    .map(|prose| (prose, &overlay.locale))
            });
            match translation {
                Some((ProseOverlay::Replace(body), locale)) => {
                    let mut renderer = Renderer::new(&body);
                    renderer.locale = Some(locale.clone());
                    out.extend(renderer.blocks_of(body.iter(), true, None));
                }
                Some((ProseOverlay::Covered, _)) => {}
                Some((ProseOverlay::Fallback, _)) => {
                    out.push(translated::fallback("English fallback · Text"));
                    out.push(self.block(item, top));
                }
                None => out.push(self.block(item, top)),
            }
            if top && self.slot_open {
                out.extend(self.take_slot());
            }
        }
        if !run.is_empty() {
            out.push(view! { <ul class="entry-links">{run}</ul> }.into_any());
        }
        out.extend(gains.into_iter().rev().map(|(_, view)| view));
        if top {
            out.extend(
                std::mem::take(&mut self.at_end)
                    .into_iter()
                    .map(|view| view.run(())),
            );
        }
        out
    }

    /// The slot's view, once: the section it ends is over.
    fn take_slot(&mut self) -> Option<AnyView> {
        self.slot_open = false;
        self.slot.take().map(|(_, slot)| slot.run(()))
    }

    fn block(&mut self, item: &Block, top: bool) -> AnyView {
        match item {
            // All its rows stand in the strip of the block above. Its address stays.
            Block::Heading { .. } if self.layouts.contains_key(&std::ptr::from_ref(item)) => {
                let key = self.keys.get(&std::ptr::from_ref(item)).cloned().flatten();
                view! { <div class="section-moved" id=key.as_deref().map(heading_dom_id)></div> }
                    .into_any()
            }
            Block::Heading {
                level,
                content,
                anchor: explicit,
            } => {
                let key = self.keys.get(&std::ptr::from_ref(item)).cloned().flatten();
                debug_assert!(
                    self.keys.contains_key(&std::ptr::from_ref(item)),
                    "a rendered heading is missing from the heading traversal"
                );
                let id = key.as_deref().map(heading_dom_id);
                let section = key.as_ref().and_then(|key| self.marks.get(key)).copied();
                if self
                    .slot
                    .as_ref()
                    .is_some_and(|(wanted, _)| key.as_ref() == Some(wanted))
                {
                    self.slot_open = true;
                }
                let level = self.level_of(item, *level);
                let title = self.overlay.as_ref().and_then(|overlay| {
                    Some((overlay.titles.get(key.as_ref()?)?, overlay.locale.clone()))
                });
                let nodes = match title.as_ref() {
                    Some((title, locale)) => {
                        vec![
                            view! { <span lang=locale.clone()>{(*title).clone()}</span> }
                                .into_any(),
                        ]
                    }
                    None => inlines(content),
                };
                let head = match self.feature_of(explicit.as_deref()) {
                    Some(gained) => {
                        let localized = title
                            .as_ref()
                            .map(|(title, locale)| ((*title).as_str(), locale.as_str()));
                        feature_head(level, id, section, gained, content, localized)
                    }
                    None => heading(level, id, section, None, nodes),
                };
                if self.overlay.is_some() && key.is_some() && title.is_none() {
                    let fallback = translated::fallback("English fallback · Section name");
                    view! { {head}{fallback} }.into_any()
                } else {
                    head
                }
            }
            // Its text stands in the stat block beside it.
            Block::Paragraph { .. } if self.layouts.contains_key(&std::ptr::from_ref(item)) => {
                ().into_any()
            }
            Block::Paragraph { style, content } => {
                if self.feat
                    && top
                    && *style == ParagraphStyle::Normal
                    && let Some(view) = self.feat_paragraph(content)
                {
                    return view;
                }
                if *style == ParagraphStyle::Normal
                    && let Some(target) = favored_rules(content)
                {
                    let rules = favored_rules_href(target);
                    return view! {
                        <p>
                            <a class="xref" href=Route::browse_kind(EntryKind::Race).href()>"Browse races"</a>
                            " and open your race’s entry. Look for your class under Favored Class Options. Some race and class combinations have no listed bonus. "
                            <a class="xref" href=rules>"Read the general rules for favored class options"</a>"."
                        </p>
                    }.into_any();
                }
                let class = match style {
                    ParagraphStyle::Normal => None,
                    ParagraphStyle::StatLine => Some("stat-line"),
                    ParagraphStyle::Indented => Some("indented"),
                };
                let nodes = if *style == ParagraphStyle::Normal
                    && self.hub.as_ref().map(EntryId::as_str) == Some("ref/ability/animal-tricks")
                    && let Some(nodes) = trick_paragraph(content)
                {
                    nodes
                } else {
                    self.paragraph_content(content)
                };
                let prose = top && *style == ParagraphStyle::Normal;
                let section = (self.features_lead == Some(std::ptr::from_ref(item)))
                    .then_some(Section::Features);
                let id = self
                    .named
                    .get(&std::ptr::from_ref(item))
                    .map(|key| heading_dom_id(key));
                view! {
                    <p
                        id=id
                        class=class
                        lang=self.locale.clone()
                        data-rule-prose=prose.then_some("")
                        data-class-section=section.map(Section::slug)
                        tabindex=section.map(|_| "-1")
                    >{nodes}</p>
                }
                .into_any()
            }
            Block::List { ordered, items } => {
                let rows: Vec<AnyView> = items
                    .iter()
                    .map(|cell| view! { <li>{self.blocks(cell)}</li> }.into_any())
                    .collect();
                if *ordered {
                    view! { <ol lang=self.locale.clone()>{rows}</ol> }.into_any()
                } else {
                    view! { <ul lang=self.locale.clone()>{rows}</ul> }.into_any()
                }
            }
            Block::Table(table) => match progression::split(table) {
                Some(split) => self.progression_tables(split),
                None => self.rules_table(table, None, None),
            },
            Block::Quote { content } => {
                view! { <blockquote>{self.blocks(content)}</blockquote> }.into_any()
            }
            Block::StatBlock { rows, .. } => {
                let mut layout = self
                    .layouts
                    .remove(&std::ptr::from_ref(item))
                    .unwrap_or_else(|| stat_layout::plain(rows));
                self.block_lines = self
                    .stat_lines
                    .remove(&std::ptr::from_ref(item))
                    .unwrap_or_default();
                super::stat_links::apply(&mut layout, &self.block_lines, &mut self.linked_attacks);
                let block = self.stat_block(&layout);
                // Later blocks describe other rules, not the spell itself.
                self.spell_display.clear();
                block
            }
            Block::EntryLink { target, title } => {
                let row = self.entry_link_row(target, title);
                view! { <ul class="entry-links">{row}</ul> }.into_any()
            }
        }
    }

    /// One `entry-link` row: the link, then the muted book of the listed entry, then `Inactive`
    /// when every book of that entry is turned off (#461). The book and the label sit after the
    /// link and not inside it, so the link's name stays the entry title. Without a library in
    /// context, or for an entry the catalog does not know, the row is the bare link.
    fn entry_link_row(&self, target: &EntryId, title: &str) -> AnyView {
        let library = use_context::<Library>();
        let route = match (&library, &self.book) {
            (Some(library), Some(book))
                if library
                    .stub(target)
                    .is_some_and(|stub| library.stub_is_in_source(stub, book)) =>
            {
                Route::entry_in_book(target.clone(), book.clone())
            }
            _ => Route::entry(target.clone()),
        };
        let href = route.href();
        let credit = library.and_then(|library| {
            let stub = library.stub(target)?;
            let listed = library.row_book(stub);
            let hub = self
                .hub
                .as_ref()
                .and_then(|hub| library.entry_row_book(hub));
            let label = listed.and_then(|listed| {
                let name = library
                    .source(listed)
                    .map_or(listed, |source| source.title.as_str());
                listed_book_label(listed, name, hub)
            });
            Some((label, !library.is_entry_active(target)))
        });
        let (book, inactive) = credit.unwrap_or((None, false));
        let book = book.map(|book| {
            view! {
                <span class="entry-link-book" data-testid="entry-link-book">
                    <span aria-hidden="true">"· "</span>{book}
                </span>
            }
        });
        let label = inactive.then(|| view! { <span class="tag">"Inactive"</span> });
        view! {
            <li data-inactive=inactive.then_some("true")>
                <a href=href>{title.to_string()}</a>
                {book}
                {label}
            </li>
        }
        .into_any()
    }
}

/// The book an `entry-link` row names after its link (#461): the listed entry's row book, by its
/// display title. A row never repeats the book of the page it stands on, so a hub that lists
/// entries of its own book shows no label there. `hub_book` is the page's own row book, when
/// known. A topic page is in no book, so each of its rows shows one.
fn listed_book_label(listed: &str, title: &str, hub_book: Option<&str>) -> Option<String> {
    (hub_book != Some(listed)).then(|| title.to_string())
}

impl Renderer {
    /// A power of a class option (decision `2026-11-20-class-option-power-layout`): the head and
    /// the meta line, then the rows in the order the corpus wrote them. The renderer never
    /// reorders and never changes the case of the corpus text. A folded power (a one-power page)
    /// has no head and no meta line: the entry head carries the name and the facts.
    fn power(&mut self, placed: &Placed<'_>, level: Level) -> AnyView {
        let power = &placed.power;
        let mut parts: Vec<AnyView> = Vec::new();
        if !placed.folded {
            parts.push(power_head(placed, level));
            let meta = powers::meta_parts(power);
            if !meta.is_empty() {
                parts.push(muted_line("power-meta", &meta));
            }
        }
        if let Some(flavor) = power.flavor {
            parts.push(self.power_line(flavor));
        }
        for row in &power.preface {
            parts.push(self.labeled_line(&row.label, row.content));
        }
        for effect in std::iter::once(&power.effect).chain(power.second_effect.as_ref()) {
            parts.push(self.effect_line(effect));
            for paragraph in &effect.continuation {
                parts.push(self.power_line(paragraph));
            }
        }
        for upgrade in &power.upgrades {
            let text = self.paragraph_content(&powers::trimmed(upgrade.text));
            parts.push(
                view! {
                    <p class="power-upgrade"><strong>{upgrade_lead(upgrade.level)}</strong>" "{text}</p>
                }
                .into_any(),
            );
        }
        if let Some(prereq) = power.prereq {
            parts.push(self.labeled_line("Prereq", prereq));
        }
        if let Some(replaces) = power.replaces {
            parts.push(self.labeled_line("Replaces", replaces));
        }
        for row in &power.other {
            parts.push(self.labeled_line(&row.label, row.content));
            for paragraph in &row.continuation {
                parts.push(self.power_line(paragraph));
            }
        }
        view! { <div class="power">{parts}</div> }.into_any()
    }

    /// A paragraph of the power: the base text of a row, or a continuation.
    fn power_line(&mut self, content: &[Inline]) -> AnyView {
        let content = self.paragraph_content(&powers::trimmed(content));
        view! { <p>{content}</p> }.into_any()
    }

    /// A row that keeps its bold label, as it renders on a page without the layout.
    fn labeled_line(&mut self, label: &str, content: &[Inline]) -> AnyView {
        let content = self.paragraph_content(&powers::trimmed(content));
        view! { <p><strong>{format!("{label}:")}</strong>" "{content}</p> }.into_any()
    }

    /// An effect row. `Passive`, `Ability` and an action label show no label: the meta line says
    /// the action. `Benefit` keeps its label, which nothing else carries.
    fn effect_line(&mut self, effect: &Effect<'_>) -> AnyView {
        let quiet = effect.is_action() || matches!(effect.label.as_str(), "Passive" | "Ability");
        if quiet {
            self.power_line(effect.content)
        } else {
            self.labeled_line(&effect.label, effect.content)
        }
    }
}

/// The head of a power: the name as a heading, a dotted leader, and `Level N` from `Gained`.
fn power_head(placed: &Placed<'_>, level: Level) -> AnyView {
    let name = placed.power.name.clone();
    let heading = heading(level, None, None, Some("power-name"), vec![name.into_any()]);
    view! { <div class="power-head">{heading}{level_tail(placed.power.gained)}</div> }.into_any()
}

/// The head of a class feature that the entry lists (corpus format 4, #540): the printed name as
/// the body's own heading, so its anchor and its place in `On this page` stay, in the look of a
/// class-option power head (DESIGN.md, "Class-option powers"). With a level, a dotted leader and
/// `Level N` follow on the right. Without one there is no leader and no right side.
fn feature_head(
    level: Level,
    id: Option<String>,
    section: Option<Section>,
    gained: Option<u8>,
    content: &[Inline],
    localized: Option<(&str, &str)>,
) -> AnyView {
    // The printed text is unchanged: the name, one space and the tag read as the heading did.
    let (name, tag) = split_heading_tag(content);
    let name = match localized {
        Some((title, locale)) => {
            vec![view! { <span lang=locale.to_owned()>{title.to_owned()}</span> }.into_any()]
        }
        None => inlines(&name),
    };
    let content = match tag {
        Some(tag) => vec![
            view! { <span class="feature-name">{name}</span> }.into_any(),
            " ".into_any(),
            view! { <span class="ability-tag">{tag}</span> }.into_any(),
        ],
        None => name,
    };
    let heading = heading(level, id, section, Some("power-name"), content);
    view! { <div class="power-head feature-head">{heading}{level_tail(gained)}</div> }.into_any()
}

pub(super) fn class_head(
    level: Level,
    anchor: &str,
    gained: Option<Option<u8>>,
    content: &[Inline],
    replaced: bool,
) -> AnyView {
    if replaced {
        return trait_head(anchor, content, true, None);
    }
    let id = Some(heading_dom_id(anchor));
    match gained {
        Some(level_gained) => feature_head(level, id, None, level_gained, content, None),
        None => heading(level, id, None, None, inlines(content)),
    }
}

/// The head of a racial trait that the page draws itself (#1104), as [`feature_head`] draws it.
/// `tail` is what stands at the right. A trait that another one replaces is struck out.
pub fn trait_head(
    anchor: &str,
    content: &[Inline],
    replaced: bool,
    tail: Option<AnyView>,
) -> AnyView {
    let (name, tag) = split_heading_tag(content);
    let mut content = match replaced {
        true => vec![
            view! { <s>{plain_text(&name)}</s><span class="sr-only">" (replaced)"</span> }
                .into_any(),
        ],
        false => vec![view! { <span class="feature-name">{inlines(&name)}</span> }.into_any()],
    };
    if let Some(tag) = tag {
        content.push(" ".into_any());
        content.push(view! { <span class="ability-tag">{tag}</span> }.into_any());
    }
    let level = Level {
        element: 3,
        printed: 3,
    };
    let heading = heading(
        level,
        Some(heading_dom_id(anchor)),
        None,
        Some("power-name"),
        content,
    );
    let tail = tail.map(|tail| {
        view! { <span class="power-leader" aria-hidden="true"></span>{tail} }
    });
    view! { <div class="power-head feature-head" class:is-replaced=replaced>{heading}{tail}</div> }
        .into_any()
}

/// The leader and `Level N` at the right of a head. Nothing when there is no level.
fn level_tail(level: Option<u8>) -> Option<AnyView> {
    level.map(|level| {
        view! {
            <span class="power-leader" aria-hidden="true"></span>
            <span class="power-level">
                <span class="sr-only">"Gained at "</span>{powers::level_text(level)}
            </span>
        }
        .into_any()
    })
}

/// A muted line of facts joined by `·`. The dots are hidden from assistive technology and a
/// visually hidden comma stands in for them.
pub fn muted_line(class: &'static str, parts: &[String]) -> AnyView {
    let items = parts
        .iter()
        .enumerate()
        .map(|(index, part)| {
            // The dot is decorative; a screen reader gets a comma between the facts.
            let sep = (index > 0).then(|| {
                view! {
                    <span class="meta-sep" aria-hidden="true">"·"</span>
                    <span class="sr-only">", "</span>
                }
            });
            view! { {sep}<span>{part.clone()}</span> }
        })
        .collect_view();
    view! { <p class=class>{items}</p> }.into_any()
}

/// Resolving a citation changes the note's back links. Do it once, in document
/// order, even when the cart will draw the same marker many times.
struct Marker {
    id: String,
    href: String,
    name: String,
    shown: Vec<Inline>,
}

impl Marker {
    fn view(&self) -> AnyView {
        view! {
            <sup class="fn-ref" id=self.id.clone()>
                <a href=self.href.clone() aria-label=self.name.clone()>{inlines(&self.shown)}</a>
            </sup>
        }
        .into_any()
    }
}

/// A projection for matching, paired with the original inlines for display. The
/// positions are byte offsets so even a separator across two nodes is unambiguous.
pub(super) struct SpecialCell {
    pub text: String,
    spans: Vec<(Range<usize>, Inline, Option<Marker>)>,
}

impl Renderer {
    fn special_cell(&mut self, items: &[Inline]) -> SpecialCell {
        let mut text = String::new();
        let mut spans = Vec::new();
        for (i, item) in items.iter().enumerate() {
            let start = text.len();
            let marker = self.marker(i.checked_sub(1).map(|j| &items[j]), item);
            if marker.is_some() {
                text.push(crate::class_build::CITATION);
            } else {
                matching_text(item, &mut text);
            }
            spans.push((start..text.len(), item.clone(), marker));
        }
        SpecialCell { text, spans }
    }
}

// Links and scripts are indivisible. A comma in a link label cannot divide
// the link into two features. Preserve byte positions for the slices below.
fn matching_text(item: &Inline, text: &mut String) {
    match item {
        Inline::Em { c } | Inline::Strong { c } => {
            for child in c {
                matching_text(child, text);
            }
        }
        Inline::Text { v } => text.push_str(v),
        Inline::Break => text.push(' '),
        Inline::Link { c, .. } | Inline::Sup { c } | Inline::Sub { c } => {
            text.push_str(&plain_text(c).replace(',', "\x1f"));
        }
    }
}

/// Keep every complete node. Only text and emphasis spanning a boundary
/// need to be sliced, as in the Inquisitor's italic "detect alignment,".
fn portion(item: &Inline, range: Range<usize>) -> Inline {
    match item {
        Inline::Text { v } => Inline::text(&v[range]),
        Inline::Em { c } | Inline::Strong { c } => {
            let mut start = 0;
            let mut children = Vec::new();
            for child in c {
                let end = start + plain_text(std::slice::from_ref(child)).len();
                if start < range.end && end > range.start {
                    children.push(portion(
                        child,
                        range.start.saturating_sub(start)..range.end.min(end) - start,
                    ));
                }
                start = end;
            }
            if matches!(item, Inline::Em { .. }) {
                Inline::Em { c: children }
            } else {
                Inline::Strong { c: children }
            }
        }
        _ => item.clone(),
    }
}

impl SpecialCell {
    pub fn render(&self, range: Range<usize>) -> Vec<AnyView> {
        let mut out = Vec::new();
        if range.is_empty() && !self.text.is_empty() {
            return out;
        }
        for (span, item, marker) in &self.spans {
            if range.start <= span.start && range.end >= span.end {
                out.push(marker.as_ref().map_or_else(|| inline(item), Marker::view));
            } else if span.start < range.end && span.end > range.start {
                let part =
                    range.start.saturating_sub(span.start)..range.end.min(span.end) - span.start;
                out.push(inline(&portion(item, part)));
            }
        }
        out
    }
}

impl Renderer {
    /// Only split at printed field boundaries. Keep every inline (including
    /// citations, links and revision marks) in the original block position.
    fn feat_paragraph(&mut self, items: &[Inline]) -> Option<AnyView> {
        let mut parts = Vec::new();
        let mut start = 0;
        let mut class = None;
        for (at, item) in items.iter().enumerate() {
            let Inline::Strong { c } = item else { continue };
            if at != 0 && !matches!(items[at - 1], Inline::Break) {
                continue;
            }
            let [Inline::Text { v }] = c.as_slice() else {
                continue;
            };
            let benefit = v == "Benefit:";
            if !benefit && v != "Prerequisites:" && v != "Prerequisite:" {
                continue;
            }
            let end = at.saturating_sub(1);
            if start < end {
                let text = self.paragraph_content(&items[start..end]);
                let class = class.unwrap_or("feat-flavour");
                parts.push(view! { <p class=class data-rule-prose="">{text}</p> }.into_any());
            }
            if benefit {
                let changed = self.changed.contains("benefit").then(|| {
                    view! {
                        <span class="tag changed-tag">"changed"</span>
                    }
                });
                parts.push(view! { <h2 class="feat-benefit">{super::rules_labels::mechanic("Benefit", self.german_labels)}{changed}</h2> }.into_any());
                start = at + 1;
                class = Some("feat-rules");
            } else {
                start = at;
                class = Some("feat-prereq");
            }
        }
        let class = class?;
        if start < items.len() {
            let text = self.paragraph_content(&items[start..]);
            parts.push(view! { <p class=class data-rule-prose="">{text}</p> }.into_any());
        }
        Some(parts.into_any())
    }

    /// Paragraph inlines. On an entry page, a footnote marker that cites a note of this entry
    /// becomes a link to it, and gets an id so the note can link back.
    fn paragraph_content(&mut self, items: &[Inline]) -> Vec<AnyView> {
        self.marked_inlines(items, true)
    }

    /// Inlines where a marker becomes a link to its note, in a table cell or a stat row as well
    /// as in a paragraph (#534). `label_changes` adds the `changed` tag after a stat label that
    /// a revision changed, which only the paragraphs of a feat body use. Every marker records
    /// its citation as it renders, so the back links follow the order the page renders in.
    fn marked_inlines(&mut self, items: &[Inline], label_changes: bool) -> Vec<AnyView> {
        let mut out = Vec::with_capacity(items.len());
        for (index, item) in items.iter().enumerate() {
            let previous = index.checked_sub(1).and_then(|before| items.get(before));
            match self.marker(previous, item) {
                Some(marker) => out.push(marker.view()),
                None if label_changes => out.extend(inlines_with_changed(
                    std::slice::from_ref(item),
                    &self.changed,
                    self.german_labels && self.feat,
                )),
                None => out.push(inline(item)),
            }
        }
        out
    }

    fn marker(&mut self, previous: Option<&Inline>, item: &Inline) -> Option<Marker> {
        let Inline::Sup { c } = item else {
            return None;
        };
        let state = self.notes.as_mut()?;
        let (note, id) = state.cite(previous, c)?;
        let info = &state.notes[note];
        // Both forms render as one link to the note with one accessible name. The corpus's own
        // link (`^[5](ref/...#footnote-h)^`) keeps its text and loses its generic name.
        let shown = match c.as_slice() {
            [Inline::Link { c: inner, .. }] => inner.as_slice(),
            _ => c.as_slice(),
        };
        Some(Marker {
            id,
            href: state.href(&info.key),
            name: info.name.clone(),
            shown: shown.to_vec(),
        })
    }

    /// The notes of the entry as one `<aside>`, after the rules text. The note keeps the DOM id
    /// that its heading would have had, so a link to `#footnote-1` still lands on it.
    fn notes_group(&mut self, notes: &[footnotes::Note<'_>]) -> AnyView {
        let title_id = unique("notes");
        let rows: Vec<AnyView> = notes
            .iter()
            .enumerate()
            .map(|(index, note)| {
                let state = self.notes.as_ref().expect("notes are set before the group");
                let info = &state.notes[index];
                let id = heading_dom_id(&info.key);
                let text = match note.text {
                    Block::Paragraph { content, .. } => inlines(content),
                    _ => Vec::new(),
                };
                let cited = &state.cited_by[index];
                let back: Vec<AnyView> = cited
                    .iter()
                    .enumerate()
                    .map(|(n, marker)| {
                        let href = state.href(marker);
                        let name = match cited.len() {
                            1 => format!("Back to note {} in the text", info.label),
                            many => format!(
                                "Back to note {} in the text, mention {} of {many}",
                                info.label,
                                n + 1
                            ),
                        };
                        view! {
                            <a class="note-back" href=href aria-label=name>
                                {icons::note_back()}
                            </a>
                        }
                        .into_any()
                    })
                    .collect();
                let label = info.label.clone();
                view! {
                    <li class="note" id=id>
                        <span class="note-label"><span class="sr-only">"Note "</span>{label}</span>
                        <div class="note-body">
                            <p>{text}{back}</p>
                        </div>
                    </li>
                }
                .into_any()
            })
            .collect();
        view! {
            <aside class="notes" aria-labelledby=title_id.clone()>
                <h2 class="notes-title" id=title_id.clone()>"Notes"</h2>
                {self.overlay.is_some().then(|| translated::fallback("English fallback · Notes"))}
                <ul class="notes-list">{rows}</ul>
            </aside>
        }
        .into_any()
    }
}

/// A heading where a class page section starts is the target of a link of the index: it carries
/// `data-class-section` and can take focus (`tabindex="-1"`), and no other heading does.
///
/// The element is the outline's (`level.element`), so an entry never skips a level below the
/// page's `h1`. `data-printed-level` carries the level the corpus stored, which is what the
/// styles key on, so a shifted heading looks as it always did (#12, L3).
fn heading(
    level: Level,
    id: Option<String>,
    section: Option<Section>,
    class: Option<&'static str>,
    content: Vec<AnyView>,
) -> AnyView {
    let slug = section.map(Section::slug);
    let tabindex = section.map(|_| "-1");
    let printed = level.printed.to_string();
    match level.element {
        0..=2 => view! {
            <h2 id=id class=class data-class-section=slug data-printed-level=printed tabindex=tabindex>{content}</h2>
        }
        .into_any(),
        3 => view! {
            <h3 id=id class=class data-class-section=slug data-printed-level=printed tabindex=tabindex>{content}</h3>
        }
        .into_any(),
        4 => view! {
            <h4 id=id class=class data-class-section=slug data-printed-level=printed tabindex=tabindex>{content}</h4>
        }
        .into_any(),
        5 => view! {
            <h5 id=id class=class data-class-section=slug data-printed-level=printed tabindex=tabindex>{content}</h5>
        }
        .into_any(),
        _ => view! {
            <h6 id=id class=class data-class-section=slug data-printed-level=printed tabindex=tabindex>{content}</h6>
        }
        .into_any(),
    }
}

/// The outline of a body: the level of each heading, and of each power name that `plan` lays
/// out, in document order. A footnote heading is no part of it, because the notes render as
/// their own group. A folded power has no head, so it is no part of it either.
fn outline_of(body: &[Block], plan: &Plan<'_>) -> BTreeMap<*const Block, Level> {
    fn walk(blocks: &[Block], top: bool, plan: &Plan<'_>, out: &mut Vec<(*const Block, u8, bool)>) {
        for block in blocks {
            match block {
                Block::Heading { .. } if footnotes::is_note_heading(block) => {}
                Block::Heading { level, .. } => out.push((std::ptr::from_ref(block), *level, true)),
                Block::List { items, .. } => {
                    for item in items {
                        walk(item, false, plan, out);
                    }
                }
                Block::Quote { content } => walk(content, false, plan, out),
                _ => {
                    if top
                        && let Some(placed) = plan.at(block)
                        && !placed.folded
                    {
                        out.push((std::ptr::from_ref(block), placed.heading, false));
                    }
                }
            }
        }
    }
    let mut found = Vec::new();
    walk(body, true, plan, &mut found);
    let stored: Vec<(u8, bool)> = found
        .iter()
        .map(|(_, level, sets)| (*level, *sets))
        .collect();
    cast_iron_sort::map_of(
        found
            .iter()
            .map(|(block, _, _)| *block)
            .zip(outline::levels_among(&stored)),
    )
}

static UNIQUE: AtomicU32 = AtomicU32::new(0);

fn unique(prefix: &str) -> String {
    format!("{prefix}-{}", UNIQUE.fetch_add(1, Ordering::Relaxed))
}

/// Stat blocks and tables (#534). Their cells and values go through the same marker logic as a
/// paragraph, so a footnote marker in one is the same link, and the note links back to it.
impl Renderer {
    /// Printed statistics as `stat_layout` arranged them: the lines and the strip are two
    /// label-and-value lists, in the order of the screen. The parts are built in that order too,
    /// so the markers of a note count in it.
    fn stat_block(&mut self, layout: &Layout) -> AnyView {
        if layout.draws_nothing() {
            return ().into_any();
        }
        let title_id = layout.title.as_ref().map(|_| unique("stat"));
        let heading = layout.title.clone().map(|title| {
            view! { <p class="stat-title" id=title_id.clone()>{super::rules_labels::mechanic(&title, self.german_labels)}</p> }
        });
        let parts = self.stat_parts(&layout.parts, title_id);
        let below = self.stat_parts(&layout.below, None);
        let framed = match layout.framed {
            true => view! { <div class="stat-frame">{parts}</div> }.into_any(),
            false => parts.into_any(),
        };
        view! { <div class="stat-block">{heading}{framed}{below}</div> }.into_any()
    }

    /// `title_id` names the first list.
    fn stat_parts(&mut self, parts: &[Part], mut title_id: Option<String>) -> Vec<AnyView> {
        parts
            .iter()
            .map(|part| match part {
                Part::Section(name) => {
                    let id = unique("stat");
                    title_id = Some(id.clone());
                    view! { <p class="stat-section" id=id>{super::rules_labels::mechanic(name, self.german_labels)}</p> }.into_any()
                }
                Part::Lines(lines) => {
                    let lines: Vec<AnyView> =
                        lines.iter().map(|line| self.stat_line(line)).collect();
                    view! { <dl class="stat-lines" aria-labelledby=title_id.take()>{lines}</dl> }
                        .into_any()
                }
                Part::Strip(kind, cells) => {
                    let narrow = cells.iter().filter(|cell| !cell.wide).count();
                    let class = match (kind, narrow) {
                        (Strip::Vitals, _) => "stat-strip strip-vitals",
                        (Strip::Abilities, _) => "stat-strip strip-abilities",
                        (Strip::Play, 4..) => "stat-strip strip-4",
                        (Strip::Play, 3) => "stat-strip strip-3",
                        (Strip::Play, _) => "stat-strip",
                    };
                    let cells: Vec<AnyView> = cells
                        .iter()
                        .enumerate()
                        .map(|(index, cell)| {
                            // The last value of an uneven strip fills its row of two.
                            let alone = !cell.wide && index + 1 == narrow && narrow % 2 == 1;
                            self.stat_cell(cell, alone)
                        })
                        .collect();
                    view! { <dl class=class aria-labelledby=title_id.take()>{cells}</dl> }
                        .into_any()
                }
            })
            .collect()
    }

    fn spell_key(&self, pair: &Pair) -> Option<&'static str> {
        if self.spell_display.is_empty() {
            return None;
        }
        translated::SPELL_FIELDS
            .iter()
            .find_map(|&(key, label)| pair.label.eq_ignore_ascii_case(label).then_some(key))
    }

    fn stat_value(&mut self, pair: &Pair) -> AnyView {
        let key = self.spell_key(pair);
        if let Some(value) = key.and_then(|key| self.spell_display.get(key))
            && let Some(overlay) = &self.overlay
        {
            return view! { <span lang=overlay.locale.clone()>{value.clone()}</span> }.into_any();
        }
        let label = if pair.label.is_empty()
            && pair
                .rows
                .iter()
                .any(|row| row.eq_ignore_ascii_case("Range"))
        {
            "Range"
        } else {
            &pair.label
        };
        if self.german_labels
            && let Some(value) = super::german_stats::localize(pair, label)
        {
            let original = cast_iron_schema::headings::plain_text(&pair.value);
            let shown = self.marked_inlines(&value, false);
            return view! { <span lang="de" title=original>{shown}</span> }.into_any();
        }
        let original = self.marked_inlines(&pair.value, false);
        if key.is_some() {
            view! { <span lang="en">{original}</span>" "{translated::field_fallback()} }.into_any()
        } else {
            original.into_any()
        }
    }

    fn stat_line(&mut self, line: &Line) -> AnyView {
        let class = match line.kind {
            LineKind::Plain => "stat-row",
            LineKind::Run => "stat-row stat-run",
            LineKind::Sub => "stat-row stat-sub",
        };
        let pairs: Vec<AnyView> = line
            .pairs
            .iter()
            .map(|pair| {
                view! { {self.stat_term(pair)}" "<dd>{self.stat_value(pair)}</dd>" " }.into_any()
            })
            .collect();
        view! { <div class=class>{pairs}</div> }.into_any()
    }

    fn stat_cell(&mut self, cell: &Pair, alone: bool) -> AnyView {
        let class = match (cell.wide, alone) {
            (true, _) => "stat-cell stat-wide",
            (_, true) => "stat-cell stat-alone",
            _ => "stat-cell",
        };
        let term = self.stat_term(cell);
        let value = (!cell.value.is_empty() || cell.under.is_empty())
            .then(|| view! { <dd>{self.stat_value(cell)}</dd> }.into_any());
        // A translated value includes its parenthetical notes. Named subrows
        // such as Spell resistance are independent fields.
        let replaced = self
            .spell_key(cell)
            .is_some_and(|key| self.spell_display.contains_key(key));
        let under: Vec<AnyView> = cell
            .under
            .iter()
            .filter(|under| !replaced || !under.label.is_empty())
            .map(|under| {
                let label = (!under.label.is_empty()).then(|| {
                    let shown = super::rules_labels::mechanic(&under.label, self.german_labels);
                    view! { {shown}" " }
                });
                let changed = self.changed_tag(under);
                view! {
                    <dd class="stat-under">{label}{changed}{self.stat_value(under)}</dd>
                }
                .into_any()
            })
            .collect();
        view! { <div class=class>{term}{value}{under}</div> }.into_any()
    }

    fn stat_term(&self, pair: &Pair) -> AnyView {
        let class = pair.hidden.then_some("sr-only");
        let changed = self.changed_tag(pair);
        let line = self
            .block_lines
            .iter()
            .find(|line| line.label == pair.label);
        let shown = super::rules_labels::mechanic(&pair.label, self.german_labels);
        let label = match line.filter(|_| !pair.hidden) {
            Some(line) => stat_note::label(line.clone(), unique("note"), shown),
            None => shown,
        };
        view! { <dt class=class>{label}{changed}</dt> }.into_any()
    }

    /// The quiet `changed` label, when a revision changed a row that `pair` draws.
    fn changed_tag(&self, pair: &Pair) -> Option<AnyView> {
        pair.rows
            .iter()
            .any(|row| self.changed.contains(&row.to_lowercase()))
            .then(|| view! { <span class="tag changed-tag">"changed"</span> }.into_any())
    }

    /// A class progression: the core columns, then any spell columns in a native disclosure. The
    /// core table pins its Level column and fits a phone; the disclosure keeps the slots one tap
    /// away without widening the page. The core columns render before the spell columns, so a
    /// marker in a spell column counts after the markers of every row of the core columns.
    fn progression_tables(&mut self, split: progression::Progression) -> AnyView {
        let core = self.rules_table(
            &split.core,
            Some("progression-table"),
            Some("Class progression"),
        );
        let spells = split.spells.map(|spells| {
            let (summary, region) = progression::spells_labels(&spells);
            let table = self.rules_table(&spells, Some("progression-table"), Some(region));
            self.progressions += 1;
            view! {
                <details class="progression-spells" data-keep=format!("spells {}", self.progressions)>
                    <summary>{summary}</summary>
                    {table}
                </details>
            }
        });
        view! { {core}{spells} }.into_any()
    }

    /// `class` adds a modifier class to the table. `label` names the region of a table without a
    /// caption; the default is `Table`.
    fn rules_table(
        &mut self,
        table: &Table,
        class: Option<&'static str>,
        label: Option<&'static str>,
    ) -> AnyView {
        let caption_id = unique("cap");
        let has_caption = !table.caption.is_empty();
        let caption = has_caption.then(|| {
            view! { <caption id=caption_id.clone()>{inlines(&table.caption)}</caption> }
        });
        let label = (!has_caption).then_some(label.unwrap_or("Table"));
        let labelled_by = has_caption.then(|| caption_id.clone());
        let breakable = class.is_some();
        // The sections render in document order, so the citations record in that order.
        let head = (!table.head.is_empty()).then(|| {
            view! { <thead>{self.table_rows(&table.head, "head", breakable,None)}</thead> }
        });
        let special = breakable
            .then(|| {
                table
                    .head
                    .first()?
                    .cells
                    .iter()
                    .position(|cell| plain_text(&cell.content) == "Special")
            })
            .flatten();
        let mut rows = self.table_rows(&table.body, "body", breakable, special);
        if breakable {
            rows = with_heads_again(rows, &table.head);
        }
        let body = view! { <tbody>{rows}</tbody> };
        let foot = (!table.foot.is_empty()).then(|| {
            view! { <tfoot>{self.table_rows(&table.foot, "foot", breakable,None)}</tfoot> }
        });
        let table_class = match class {
            Some(extra) => format!("rules-table {extra}"),
            None if pins_first(table) => "rules-table pin-first".to_string(),
            None => "rules-table".to_string(),
        };
        view! {
            <div class="table-wrap" lang=self.locale.clone() role="region" tabindex="0" aria-labelledby=labelled_by aria-label=label>
                <table class=table_class>{caption}{head}{body}{foot}</table>
            </div>
        }
        .into_any()
    }

    /// A cell's content. In a progression table an iterative attack bonus gets a break
    /// opportunity after each slash, so the column can narrow and leave room for Special. Each
    /// part is its own `.atk` span. A bonus of three or more parts is stacked, one per line, on a
    /// phone (`atk-stack`); a two-part bonus such as `+6/+1` stays on one line while it fits.
    fn cell_content(&mut self, content: &[Inline], breakable: bool) -> Vec<AnyView> {
        if breakable
            && let [Inline::Text { v }] = content
            && let Some(parts) = progression::attack_bonus_parts(v)
        {
            let span_class = if parts.len() > 2 {
                "atk atk-stack"
            } else {
                "atk"
            };
            return parts
                .into_iter()
                .map(|part| {
                    view! { <span class=span_class>{part.to_string()}</span><wbr /> }.into_any()
                })
                .collect();
        }
        self.marked_inlines(content, false)
    }

    fn table_rows(
        &mut self,
        rows: &[TableRow],
        section: &'static str,
        breakable: bool,
        special: Option<usize>,
    ) -> Vec<AnyView> {
        rows.iter()
            .map(|row| {
                let cells: Vec<AnyView> = row
                    .cells
                    .iter()
                    .enumerate()
                    .map(|(i, cell)| {
                        let colspan = span_attr(cell.colspan);
                        let rowspan = span_attr(cell.rowspan);
                        let class = if breakable { None } else { cell_class(cell) };
                        if cell.header {
                            let scope = th_scope(section, cell, i);
                            view! {
                                <th class=class scope=scope colspan=colspan rowspan=rowspan>
                                    {self.cell_content(&cell.content, breakable)}
                                </th>
                            }
                            .into_any()
                        } else {
                            let content = if special == Some(i)
                                && let Some(page) = self.class_page
                                && let Some(level) = crate::class_build::level(row)
                            {
                                vec![page.special(level, self.special_cell(&cell.content))]
                            } else {
                                self.cell_content(&cell.content, breakable)
                            };
                            view! {
                                <td class=class colspan=colspan rowspan=rowspan>{content}</td>
                            }
                            .into_any()
                        }
                    })
                    .collect();
                view! { <tr>{cells}</tr> }.into_any()
            })
            .collect()
    }
}

// ---- chapter ------------------------------------------------------------------------------

/// The section of a chapter page that a body stands under.
pub struct InChapter<'a> {
    pub source: &'a str,
    pub chapter: &'a str,
    /// The id of the section's heading. The ids of the body start with it, because two sections
    /// can each have a heading or a note of the same name.
    pub id: &'a str,
    /// The level of the section's heading.
    pub level: u8,
}

/// The text of `entry` as a section of a chapter page prints it: the same blocks as on the entry's
/// own page, with their headings under the heading of the section.
pub fn chapter_text(body: &[Block], entry: &EntryId, place: &InChapter<'_>) -> Vec<AnyView> {
    let mut renderer = Renderer::new(body);
    for key in renderer.keys.values_mut().flatten() {
        *key = format!("{}~{key}", place.id);
    }
    for level in renderer.levels.values_mut() {
        level.element = outline::printed(level.element + place.level - 1);
        // The look follows the outline too: a heading of the text stands under the section's.
        level.printed = level.element;
    }
    renderer.chapter = Some(place.chapter.to_string());
    let book = Some(place.source.to_string());
    renderer.entry_body(body, entry.clone(), book, &Plan::default())
}

// ---- body ---------------------------------------------------------------------------------

/// The body of an entry. The longest entry in the POC library (about 420 blocks, with a table
/// of 340 cells) renders in under 40 ms, and 60 ms with the CPU throttled 4x, so the whole body
/// renders at once. With an anchor, the view scrolls to it after the first frame.
#[component]
pub(super) fn RichBody(
    #[prop(optional_no_strip)] reading: Option<translated::Reading>,
    body: Vec<Block>,
    anchor: Option<String>,
    /// Lowercase labels of stat rows that a revision changed.
    #[prop(optional)]
    changed: Vec<String>,
    /// The headings where a class page's sections start, by heading key.
    #[prop(optional)]
    marks: Vec<(String, Section)>,
    /// The index of the paragraph where the Features section starts, when no heading does (#918).
    #[prop(optional_no_strip)]
    features_lead: Option<usize>,
    /// The paragraphs that print a feature of a prestige class (#1122).
    #[prop(optional)]
    named: Vec<Named>,
    /// The lines of a creature's stat block that have a note (#1155).
    #[prop(optional)]
    stat_lines: Vec<stat_note::Line>,
    /// The entry this body belongs to, and the book the reader came from. With an entry, the
    /// body's footnotes become one Notes group after the text (#507), and markers link to them.
    #[prop(optional)]
    entry: Option<EntryId>,
    #[prop(into)] book: Option<String>,
    /// The entry's title, set on a class option only: its powers take the layout of decision
    /// `2026-11-20-class-option-power-layout`. Any other entry renders its body as printed.
    #[prop(optional_no_strip)]
    power_title: Option<String>,
    /// A class page's archetype list and the key of the heading it follows.
    #[prop(optional_no_strip)]
    archetype_list: Option<(String, Callback<(), AnyView>)>,
    /// The class features the entry lists (corpus format 4, #540). Their headings render as
    /// feature heads.
    #[prop(optional)]
    features: Vec<FeatureFact>,
    /// Views that the page draws among the top-level blocks: each goes before the block at its
    /// index, and one at `body.len()` goes at the end (#739).
    #[prop(optional_no_strip)]
    inserts: Inserts,
    #[prop(optional_no_strip)] class_page: Option<ClassPage>,
    #[prop(optional)] companion_sheet: bool,
    #[prop(optional)] feat: bool,
    #[prop(optional)] inline_spell: bool,
    #[prop(optional)] paragraphs_aligned: bool,
) -> impl IntoView {
    let body = if companion_sheet {
        crate::animal_companion::stat_sheet(&body)
    } else {
        body
    };
    let changed: BTreeSet<_> = cast_iron_sort::set_of(changed);
    let creature = entry.as_ref().is_some_and(|id| {
        use_context::<Library>().and_then(|lib| lib.stub(id).map(|stub| stub.kind))
            == Some(EntryKind::Creature)
    });
    let render =
        move |german_labels, overlay: Option<(&cast_iron_schema::language_pack::Content, &str)>| {
            let plan = power_title
                .as_ref()
                .map(|title| powers::plan_for(title, &body, &features))
                .unwrap_or_default();
            let mut renderer = Renderer::planned(&body, &plan)
                .with_changed(changed.clone())
                .with_marks(marks.clone())
                .with_features_lead(&body, features_lead)
                .with_named(&body, &named)
                .with_stat_lines(&body, stat_lines.clone())
                .with_features(&features)
                .with_inserts(&body, inserts.clone())
                .with_slot(archetype_list.clone());
            renderer.class_page = class_page;
            renderer.feat = feat;
            renderer.german_labels = german_labels;
            if let Some((content, locale)) = overlay {
                if inline_spell {
                    renderer.spell_display = content.display.clone();
                }
                let mut localized = BodyOverlay::new(&body, &renderer, content, locale);
                if paragraphs_aligned && !content.paragraphs.is_empty() {
                    localized.add_paragraphs(&body, &renderer, content);
                }
                renderer.overlay = Some(localized);
            }
            match &entry {
                Some(entry) => renderer.entry_body(&body, entry.clone(), book.clone(), &plan),
                None => renderer.blocks(&body),
            }
        };
    let content = match reading {
        Some(reading) => {
            // Keep the preview container and render the visible blocks directly into it. The
            // reading-place code measures those blocks and expects their actual geometry.
            let overlay = Memo::new(move |_| (reading.german(), reading.snapshot()));
            let render = StoredValue::new_local(render);
            (move || {
                overlay.with(|(german, value)| {
                    render.with_value(|render| {
                        untrack(|| {
                            render(
                                *german,
                                value.as_ref().and_then(translated::Snapshot::content),
                            )
                        })
                    })
                })
            })
            .into_any()
        }
        None => render(false, None).into_any(),
    };
    if let Some(anchor) = anchor {
        let ticket = crate::focus_guard::FocusTicket::take();
        request_animation_frame(move || {
            // The new entry arrives after the route frame. A keyboard jump should
            // start here too, unless the reader moved on or Back restores a place.
            if !route::restores_offset() && ticket.verdict() != crate::focus_guard::Verdict::Stale {
                let focus = document()
                    .active_element()
                    .is_none_or(|node| node.id() == "main" || node.tag_name() == "BODY");
                route::scroll_to_anchor_with(&anchor, focus);
            }
        });
    }
    super::link_preview::prose(content, companion_sheet, creature)
}

#[cfg(test)]
mod tests {
    use super::*;
    use cast_iron_schema::{EntryId, StatRow};

    fn text(s: &str) -> Inline {
        Inline::text(s)
    }

    #[test]
    fn the_span_of_an_extracted_note_keeps_the_note_and_following_paragraphs() {
        let paragraph = |text| Block::Paragraph {
            style: ParagraphStyle::Normal,
            content: vec![Inline::text(text)],
        };
        let heading = |level, anchor: &str| Block::Heading {
            level,
            anchor: Some(anchor.to_owned()),
            content: vec![Inline::text(anchor)],
        };
        let body = [
            heading(6, "footnote-1"),
            paragraph("Printed note."),
            paragraph("English prose after the note."),
            heading(2, "later"),
            paragraph("Later section."),
        ];
        let content = serde_json::from_value(serde_json::json!({
            "sections": {
                "footnote-1": { "body": [{ "type": "paragraph", "content": [{ "type": "text", "text": "Anmerkung." }] }] },
                "later": { "body": [{ "type": "paragraph", "content": [{ "type": "text", "text": "Später." }] }] },
            }
        })).unwrap();
        let renderer = Renderer::new(&body);
        let overlay = BodyOverlay::new(&body, &renderer, &content, "de");
        let split = footnotes::split(&body);
        assert_eq!(split.notes[0].text, &body[1]);
        assert_eq!(split.main[0], &body[2]);
        assert!(!overlay.prose.contains_key(&std::ptr::from_ref(&body[1])));
        assert!(matches!(
            overlay.prose.get(&std::ptr::from_ref(&body[2])),
            Some(ProseOverlay::Fallback)
        ));
        assert!(matches!(
            overlay.prose.get(&std::ptr::from_ref(&body[4])),
            Some(ProseOverlay::Replace(_))
        ));
    }

    #[test]
    fn an_unkeyed_heading_does_not_reuse_a_span_or_skip_a_later_key() {
        let head = |title: &str, key: Option<&str>| Block::Heading {
            level: 2,
            anchor: key.map(str::to_owned),
            content: vec![Inline::text(title)],
        };
        let paragraph = || Block::Paragraph {
            style: ParagraphStyle::Normal,
            content: vec![Inline::text("English.")],
        };
        let body = [
            paragraph(),
            head("First", Some("first")),
            paragraph(),
            head("—", None),
            paragraph(),
            head("Last", Some("last")),
            paragraph(),
        ];
        let content = serde_json::from_value(serde_json::json!({
            "sections": {
                "first": { "body": [{ "type": "paragraph", "content": [{ "type": "text", "text": "Erster Absatz." }] }] },
                "last": { "body": [{ "type": "paragraph", "content": [{ "type": "text", "text": "Letzter Absatz." }] }] },
            }
        })).unwrap();
        let renderer = Renderer::new(&body);
        let overlay = BodyOverlay::new(&body, &renderer, &content, "de");
        assert!(matches!(
            overlay.prose.get(&std::ptr::from_ref(&body[0])),
            Some(ProseOverlay::Fallback)
        ));
        assert!(matches!(
            overlay.prose.get(&std::ptr::from_ref(&body[2])),
            Some(ProseOverlay::Replace(_))
        ));
        assert!(!overlay.prose.contains_key(&std::ptr::from_ref(&body[4])));
        assert!(matches!(
            overlay.prose.get(&std::ptr::from_ref(&body[6])),
            Some(ProseOverlay::Replace(_))
        ));
    }

    #[test]
    fn trick_credits_require_the_complete_dc_line() {
        let line = |dc: &str, tail: &str| [Inline::Strong { c: vec![text(dc)] }, text(tail)];
        assert_eq!(
            trick_credits(&line(
                "DC 20",
                " · Animal Archive pp. 8–9 · Also in Ultimate Wilderness p. 215"
            )),
            Some(TrickCredits {
                lead: " · ",
                first: ("Animal Archive", " pp. 8–9"),
                alternate: Some(("Ultimate Wilderness", " p. 215"))
            })
        );
        assert_eq!(
            trick_credits(&line(
                "DC 15",
                " · 3 weeks of training · Core Rulebook p. 98"
            )),
            Some(TrickCredits {
                lead: " · 3 weeks of training · ",
                first: ("Core Rulebook", " p. 98"),
                alternate: None
            })
        );
        for (dc, tail) in [
            ("DC ?", " · Core Rulebook p. 97"),
            ("DC 20", " · Animal Archive p. 8 in combat"),
            (
                "DC 20",
                " · Animal Archive p. 8 · Also in Ultimate Wilderness",
            ),
            ("DC 20", " · Animal Archive pp. 8–"),
            (
                "DC 20",
                " · several weeks of training · Core Rulebook p. 98",
            ),
        ] {
            assert_eq!(trick_credits(&line(dc, tail)), None);
        }
        assert_eq!(trick_credits(&[text("DC 20 · Animal Archive p. 8")]), None);
        assert_eq!(trick_credits(&[text("DC 20"), Inline::Break]), None);
    }

    #[test]
    fn an_entry_link_row_names_the_listed_entrys_book() {
        assert_eq!(
            listed_book_label(
                "horror-adventures",
                "Horror Adventures",
                Some("aquatic-adventures")
            ),
            Some("Horror Adventures".to_string())
        );
        assert_eq!(
            listed_book_label("horror-adventures", "Horror Adventures", None),
            Some("Horror Adventures".to_string())
        );
    }

    #[test]
    fn an_entry_link_row_never_repeats_the_book_of_its_page() {
        assert_eq!(
            listed_book_label(
                "horror-adventures",
                "Horror Adventures",
                Some("horror-adventures")
            ),
            None
        );
    }

    #[test]
    fn only_the_complete_favored_class_placeholder_gets_directions() {
        let id = "ref/carried/advanced-race-guide/rules/core-races/alternate-racial-rules";
        let of_class = |class: &str, label: Inline| {
            vec![Inline::Em {
                c: vec![
                    text(&format!(
                        "The favored class options for {class} are listed on the "
                    )),
                    Inline::Link {
                        target: EntryId::parse(id).unwrap(),
                        anchor: Some("favored-class-options".into()),
                        c: vec![label],
                    },
                    text("."),
                ],
            }]
        };
        let paragraph = |label: Inline| of_class("samurai", label);
        let label = text("separate class options page");
        for class in ["unchained_rogue", "the unchained rogue"] {
            assert!(
                favored_rules(&of_class(class, label.clone())).is_some(),
                "{class}"
            );
        }
        let mut complete = paragraph(label.clone());
        assert!(favored_rules(&complete).is_some());
        complete.push(text(" More."));
        assert!(favored_rules(&complete).is_none());
        assert!(favored_rules(&paragraph(text("Read the rules"))).is_none());
        assert!(favored_rules(&paragraph(Inline::Strong { c: vec![label] })).is_none());
    }

    #[test]
    fn plain_text_flattens_every_inline() {
        let items = vec![
            text("A "),
            Inline::Em {
                c: vec![text("fire")],
            },
            Inline::Break,
            Inline::Strong {
                c: vec![text("ball")],
            },
            Inline::Sup { c: vec![text("2")] },
            Inline::Sub { c: vec![text("x")] },
            Inline::Link {
                target: EntryId::parse("a/b").unwrap(),
                anchor: None,
                c: vec![text("!")],
            },
        ];
        assert_eq!(plain_text(&items), "A fire ball2x!");
    }

    #[test]
    fn slugify_keeps_words() {
        assert_eq!(slugify("Spell Resistance (SR)"), "spell-resistance-sr");
        assert_eq!(slugify("  --  "), "");
        assert_eq!(slugify("Élan 5"), "lan-5");
    }

    fn h(anchor: Option<&str>, title: &str) -> Block {
        Block::Heading {
            level: 2,
            anchor: anchor.map(String::from),
            content: vec![text(title)],
        }
    }

    #[test]
    fn only_a_listed_feature_heading_is_a_feature_head_and_it_carries_its_level() {
        let body = vec![
            h(Some("class-skills"), "Class Skills"),
            h(Some("shattering-strike"), "Shattering Strike (Ex)"),
            h(Some("weapon-training"), "Weapon Training"),
            h(None, "Piledriver"),
        ];
        let fact = |anchor: &str, level| FeatureFact {
            anchor: anchor.into(),
            level,
        };
        let renderer = Renderer::new(&body).with_features(&[
            fact("shattering-strike", Some(2)),
            fact("weapon-training", None),
            // A fact whose heading is not in the body does nothing.
            fact("missing", Some(9)),
        ]);
        let heads: Vec<Option<Option<u8>>> = keyed_headings(&body)
            .into_iter()
            .map(|(block, _)| match block {
                Block::Heading { anchor, .. } => renderer.feature_of(anchor.as_deref()),
                _ => None,
            })
            .collect();
        // A heading that is no feature renders as before; a level-less feature has a head but
        // no level, so no leader and no right side.
        assert_eq!(heads, [None, Some(Some(2)), Some(None), None]);
        // An entry with no features renders every heading as before.
        let plain = Renderer::new(&body);
        assert!(
            keyed_headings(&body)
                .into_iter()
                .all(|(block, _)| match block {
                    Block::Heading { anchor, .. } => plain.feature_of(anchor.as_deref()).is_none(),
                    _ => true,
                })
        );
    }

    #[test]
    fn heading_dom_ids_are_namespaced_away_from_app_ids() {
        let body = vec![h(Some("main"), "Main")];
        let keys = heading_keys(&body);
        assert_eq!(keys, vec![Some("main".to_string())]);
        assert_eq!(heading_dom_id(keys[0].as_deref().unwrap()), "h-main");
    }

    #[test]
    fn empty_anchor_falls_back_to_the_slug_and_an_empty_slug_has_no_key() {
        let body = vec![h(Some(""), "Big Table"), h(None, "!!")];
        assert_eq!(
            heading_keys(&body),
            vec![Some("sec-big-table".to_string()), None]
        );
    }

    #[test]
    fn heading_keys_follow_nested_blocks_in_document_order() {
        let body = vec![
            h(None, "X"),
            Block::List {
                ordered: false,
                items: vec![vec![h(None, "X")]],
            },
            Block::Quote {
                content: vec![h(Some("q"), "Q")],
            },
        ];
        assert_eq!(
            heading_keys(&body),
            vec![
                Some("sec-x".to_string()),
                Some("sec-x-2".to_string()),
                Some("q".to_string()),
            ]
        );
    }

    #[test]
    fn a_content_heading_never_takes_a_reserved_app_anchor() {
        let body = vec![
            h(Some(RELATED_ANCHOR), "Related"),
            h(Some(RELATED_ANCHOR), "Related again"),
            h(None, "Entry Related"),
        ];
        assert_eq!(
            heading_keys(&body),
            vec![
                Some("entry-related-2".to_string()),
                Some("entry-related-3".to_string()),
                Some("sec-entry-related".to_string()),
            ]
        );
        assert!(RESERVED_ANCHOR_KEYS.contains(&RELATED_ANCHOR));
    }

    #[test]
    fn a_reserved_anchor_suffix_skips_a_literal_key_in_the_body() {
        let body = vec![
            h(Some(RELATED_ANCHOR), "A"),
            h(Some("entry-related-2"), "B"),
        ];
        assert_eq!(
            heading_keys(&body),
            vec![
                Some("entry-related-3".to_string()),
                Some("entry-related-2".to_string()),
            ]
        );
    }

    #[test]
    fn the_traversal_visits_nested_headings_and_the_renderer_table_matches_it() {
        let body = vec![
            h(None, "A"),
            Block::List {
                ordered: true,
                items: vec![
                    vec![h(None, "B")],
                    vec![Block::Quote {
                        content: vec![h(None, "C")],
                    }],
                ],
            },
            Block::Quote {
                content: vec![h(None, "D")],
            },
            h(None, "A"),
        ];
        let visited = headings_in_order(&body);
        let titles: Vec<String> = visited
            .iter()
            .map(|block| match block {
                Block::Heading { content, .. } => plain_text(content),
                _ => unreachable!(),
            })
            .collect();
        assert_eq!(titles, ["A", "B", "C", "D", "A"]);
        // The renderer looks each heading up by identity in this table.
        let renderer = Renderer::new(&body);
        assert_eq!(renderer.keys.len(), 5);
        for (block, key) in keyed_headings(&body) {
            assert_eq!(renderer.keys.get(&std::ptr::from_ref(block)), Some(&key));
        }
        let last = visited[4];
        assert_eq!(
            renderer.keys[&std::ptr::from_ref(last)].as_deref(),
            Some("sec-a-2")
        );
    }

    #[test]
    fn th_scope_follows_position_and_span() {
        let cell = |colspan, rowspan| TableCell {
            header: true,
            colspan,
            rowspan,
            content: vec![],
        };
        assert_eq!(th_scope("head", &cell(1, 1), 0), "col");
        assert_eq!(th_scope("head", &cell(3, 1), 1), "colgroup");
        assert_eq!(th_scope("body", &cell(1, 1), 0), "row");
        assert_eq!(th_scope("body", &cell(1, 2), 0), "rowgroup");
        assert_eq!(th_scope("body", &cell(1, 1), 2), "col");
    }

    #[test]
    fn a_table_cell_takes_its_width_from_its_text() {
        let cell = |content: &str, colspan| TableCell {
            header: false,
            colspan,
            rowspan: 1,
            content: vec![text(content)],
        };
        assert_eq!(cell_class(&cell("10 ft.", 1)), Some("cell-short"));
        assert_eq!(cell_class(&cell("+0 (see Concealment)", 1)), None);
        assert_eq!(
            cell_class(&cell(
                "The target gains one of these mutations for good.",
                1
            )),
            Some("cell-long")
        );
        assert_eq!(cell_class(&cell("", 1)), None);
        assert_eq!(cell_class(&cell("Spells", 3)), None);
    }

    #[test]
    fn a_first_column_with_a_cell_over_two_rows_is_not_pinned() {
        let table = |rowspan| Table {
            body: vec![TableRow {
                cells: vec![TableCell {
                    header: false,
                    colspan: 1,
                    rowspan,
                    content: vec![text("Prone")],
                }],
            }],
            ..Table::default()
        };
        assert!(pins_first(&table(1)));
        assert!(!pins_first(&table(2)));
    }

    fn note(key: &str, label: &str, at: usize) -> NoteInfo {
        NoteInfo {
            key: key.to_string(),
            label: label.to_string(),
            anchor: format!("footnote-{label}").to_lowercase(),
            at,
            name: format!("Note {label}"),
        }
    }

    fn note_state(notes: Vec<NoteInfo>) -> NoteState {
        NoteState {
            entry: EntryId::parse("ref/spell/nightmare").unwrap(),
            book: None,
            chain: None,
            chapter: None,
            cited_by: vec![Vec::new(); notes.len()],
            notes,
            position: 0,
        }
    }

    fn linked_marker(label: &str, anchor: &str) -> Vec<Inline> {
        vec![Inline::Link {
            target: EntryId::parse("ref/spell/nightmare").unwrap(),
            anchor: Some(anchor.to_string()),
            c: vec![text(label)],
        }]
    }

    #[test]
    fn special_matches_across_formatting_and_preserves_the_original_links() {
        let link = Inline::Link {
            target: EntryId::parse("ref/spell/discern-lies").unwrap(),
            anchor: None,
            c: vec![text("discern lies")],
        };
        let italic = Inline::Em {
            c: vec![
                text("initiative, "),
                Inline::Strong {
                    c: vec![link.clone()],
                },
                text(","),
            ],
        };
        let cell =
            Renderer::new(&[]).special_cell(&[text("Cunning "), italic.clone(), text(" track")]);
        assert_eq!(cell.text, "Cunning initiative, discern lies, track");
        assert_eq!(
            portion(&italic, 0..10),
            Inline::Em {
                c: vec![text("initiative")]
            }
        );
        assert_eq!(
            portion(&italic, 12..24),
            Inline::Em {
                c: vec![Inline::Strong { c: vec![link] }]
            }
        );
        assert_eq!(portion(&italic, 24..25), Inline::Em { c: vec![text(",")] });
        assert_eq!(cell.spans[1].1, italic);
    }

    #[test]
    fn special_records_each_citation_once_and_keeps_the_original_exponent() {
        let mut renderer = Renderer::new(&[]);
        renderer.notes = Some(note_state(vec![note("footnote-1", "1", 2)]));
        let cell = renderer.special_cell(&[
            text("Track"),
            Inline::Sup { c: vec![text("1")] },
            text(", 10"),
            Inline::Sup { c: vec![text("1")] },
            text(", Bane"),
            Inline::Sup {
                c: linked_marker("1", "footnote-1"),
            },
        ]);
        let mark = crate::class_build::CITATION;
        assert_eq!(cell.text, format!("Track{mark}, 101, Bane{mark}"));
        assert!(cell.spans[3].2.is_none());
        let first = cell.spans[1].2.as_ref().unwrap();
        let last = cell.spans[5].2.as_ref().unwrap();
        assert_eq!(first.id, "fnref-footnote-1-1");
        assert_eq!(last.id, "fnref-footnote-1-2");
        assert_eq!(last.shown, [text("1")]);
        assert_eq!(first.href, last.href);
        assert_eq!(last.name, "Note 1");
        assert_eq!(
            renderer.notes.unwrap().cited_by[0],
            [first.id.clone(), last.id.clone()]
        );
    }

    #[test]
    fn a_cell_marker_cites_its_note_like_a_paragraph_marker() {
        let mut state = note_state(vec![note("footnote-1", "1", 2)]);
        // A paragraph marker, then a linked marker and a bare marker in table cells.
        let paragraph = state.cite(Some(&text("word")), &[text("1")]);
        let linked = state.cite(None, &linked_marker("1", "footnote-1"));
        let bare = state.cite(Some(&text("Yes")), &[text("1")]);
        assert_eq!(paragraph, Some((0, "fnref-footnote-1-1".to_string())));
        assert_eq!(linked, Some((0, "fnref-footnote-1-2".to_string())));
        assert_eq!(bare, Some((0, "fnref-footnote-1-3".to_string())));
        // The way back lists the three citations in the order they were met.
        assert_eq!(
            state.cited_by[0],
            [
                "fnref-footnote-1-1",
                "fnref-footnote-1-2",
                "fnref-footnote-1-3"
            ]
        );
    }

    #[test]
    fn a_cell_marker_that_cites_no_note_of_the_entry_stays_plain() {
        let mut state = note_state(vec![note("footnote-1", "1", 2)]);
        // An exponent, a marker with no such note, and a link into another entry.
        assert_eq!(state.cite(Some(&text("10")), &[text("2")]), None);
        assert_eq!(state.cite(None, &[text("7")]), None);
        let other = vec![Inline::Link {
            target: EntryId::parse("ref/spell/other").unwrap(),
            anchor: Some("footnote-1".to_string()),
            c: vec![text("1")],
        }];
        assert_eq!(state.cite(None, &other), None);
        assert!(state.cited_by[0].is_empty());
    }

    fn heading_block(level: u8, anchor: &str) -> Block {
        Block::Heading {
            level,
            anchor: Some(anchor.to_string()),
            content: vec![text(anchor)],
        }
    }

    #[test]
    fn the_outline_of_a_body_starts_at_h2_and_leaves_the_notes_out() {
        let body = vec![
            heading_block(3, "defense"),
            heading_block(4, "hp"),
            // A list holds a heading too: it is part of the outline.
            Block::List {
                ordered: false,
                items: vec![vec![heading_block(4, "nested")]],
            },
            heading_block(3, "offense"),
            // The footnote heading is level six with a `footnote-` anchor and no part of it.
            heading_block(6, "footnote-1"),
        ];
        let renderer = Renderer::new(&body);
        let outline = outline_of(&body, &Plan::default());
        let elements = |block: &Block| outline.get(&std::ptr::from_ref(block)).map(|l| l.element);
        assert_eq!(elements(&body[0]), Some(2));
        assert_eq!(elements(&body[1]), Some(3));
        assert_eq!(elements(&body[3]), Some(2));
        assert_eq!(elements(&body[4]), None);
        let Block::List { items, .. } = &body[2] else {
            unreachable!()
        };
        assert_eq!(elements(&items[0][0]), Some(3));
        // The look stays the stored level.
        assert_eq!(renderer.level_of(&body[1], 4).printed, 4);
        assert_eq!(renderer.level_of(&body[1], 4).element, 3);
        // A heading the outline does not know keeps its stored level.
        assert_eq!(renderer.level_of(&body[4], 6).element, 6);
    }

    fn paragraph(items: Vec<Inline>) -> Block {
        Block::Paragraph {
            style: ParagraphStyle::Normal,
            content: items,
        }
    }

    fn marker_cell(label: &str) -> TableCell {
        TableCell {
            header: false,
            colspan: 1,
            rowspan: 1,
            content: vec![
                text("Yes"),
                Inline::Sup {
                    c: vec![text(label)],
                },
            ],
        }
    }

    fn note_blocks(label: &str, note: &str) -> [Block; 2] {
        [
            Block::Heading {
                level: 6,
                anchor: Some(format!("footnote-{}", label.to_lowercase())),
                content: vec![text(label)],
            },
            paragraph(vec![text(note)]),
        ]
    }

    /// The real entry render path, not a hand-set position: a paragraph and a table cite the
    /// first note, a stat row cites the second note, which has the same label.
    #[test]
    fn markers_in_paragraphs_tables_and_stat_rows_cite_by_the_position_of_their_block() {
        let [first_heading, first_text] = note_blocks("B", "First.");
        let [second_heading, second_text] = note_blocks("B", "Second.");
        let body = vec![
            paragraph(vec![text("Feats"), Inline::Sup { c: vec![text("B")] }]),
            Block::Table(Table {
                caption: Vec::new(),
                head: Vec::new(),
                body: vec![TableRow {
                    cells: vec![marker_cell("B"), marker_cell("B")],
                }],
                foot: Vec::new(),
            }),
            first_heading,
            first_text,
            Block::StatBlock {
                title: None,
                rows: vec![StatRow {
                    label: "Feats".to_string(),
                    value: vec![text("Cleave"), Inline::Sup { c: vec![text("B")] }],
                }],
            },
            second_heading,
            second_text,
        ];
        let entry = EntryId::parse("ref/monster/example").unwrap();
        let mut renderer = Renderer::new(&body);
        let owner = Owner::new();
        owner.with(|| {
            renderer.entry_body(&body, entry, None, &Plan::default());
        });
        let state = renderer.notes.as_ref().expect("the entry has notes");
        assert_eq!(state.notes.len(), 2);
        assert_eq!(state.notes[0].key, "footnote-b");
        assert_eq!(state.notes[1].key, "footnote-b-2");
        // Paragraph, then the two cells of the table, in document order, for the first note;
        // the stat row, which stands after the first note, for the second.
        assert_eq!(
            state.cited_by,
            [
                vec![
                    "fnref-footnote-b-1".to_string(),
                    "fnref-footnote-b-2".to_string(),
                    "fnref-footnote-b-3".to_string(),
                ],
                vec!["fnref-footnote-b-2-1".to_string()],
            ]
        );
    }

    #[test]
    fn bare_cell_markers_pick_the_note_by_the_position_of_the_block() {
        // Two stat blocks with a note `B` each: notes stand after blocks 1 and 3.
        let mut state = note_state(vec![
            note("footnote-b", "B", 1),
            note("footnote-b-2", "B", 3),
        ]);
        state.position = 0;
        assert_eq!(state.cite(None, &[text("B")]).map(|c| c.0), Some(0));
        state.position = 2;
        assert_eq!(state.cite(None, &[text("B")]).map(|c| c.0), Some(1));
        state.position = 4;
        assert_eq!(state.cite(None, &[text("B")]).map(|c| c.0), Some(1));
        assert_eq!(state.cited_by[0].len(), 1);
        assert_eq!(
            state.cited_by[1],
            ["fnref-footnote-b-2-1", "fnref-footnote-b-2-2"]
        );
    }
}
